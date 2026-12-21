# CLAUDE.md

This file provides guidance to Claude Code (claude.ai/code) when working with code in this repository.

# pliego

Pizarra de trazo a mano nativa para la terminal, en Rust. El agente escribe líneas en un archivo `.pliego` y el tablero se redibuja al lado. Plan, specs y estado: `odd/tasks/pliego.md` (gitignored, solo local); leerlo antes de explorar.

## Comandos

- `cargo test --workspace` · `cargo clippy --workspace --all-targets -- -D warnings` · `cargo fmt --all` (el CI exige los tres).
- Una prueba: `cargo test -p pliego <nombre>` (app), `-p pliego-core`, `-p pliego-render`.
- WebAssembly (job `wasm` del CI): `cargo check -p pliego-core -p pliego-render --target wasm32-unknown-unknown`.
- Binario: `cargo build --release` → `target/release/pliego`. En esta Mac `~/.local/bin/pliego` es un enlace a ese binario: la skill y `pliego open` usan lo último compilado (sin auto-update).
- Al cambiar dependencias: `cargo about generate --fail --locked --offline about.hbs -o THIRD_PARTY_LICENSES.md` y commit del archivo (cargo-about 0.9.3; el CI falla si no está al día).
- Rust vive en `~/.cargo/bin`; si `cargo` no aparece: `. "$HOME/.cargo/env"`.

## Arquitectura

Workspace de tres crates; las dependencias van en un solo sentido: `term` → `render` → `core`.

- `crates/core` (`pliego-core`): modelo (`model.rs`), formato `.pliego` (`format.rs`), posición relativa `right-of=`/`below=`/`around=` (`layout.rs`), cambios del editor como operaciones (`edit.rs`) y `.excalidraw` (`excalidraw.rs`). Sin entrada/salida ni terminal.
- `crates/render` (`pliego-render`): geometría por elemento en coordenadas del mundo (`shapes.rs`, se calcula una vez; zoom y desplazamiento solo repintan), estilos boceto (roughr), tinta (perfect_freehand) y limpio, texto con fontdue (`glyphs.rs`, Kalam e Inter recortadas a latín), hit-test (`hit.rs`) y SVG (`svg.rs`).
- `crates/term` (binario `pliego`):
  - `main.rs`: subcomandos y bucle de eventos **bloqueante** (teclas, mouse y `notify` del archivo); sin eventos no hay CPU.
  - `app.rs`: estado (tablero, vista, editor, interfaz) y respuesta a teclas y mouse. `editor.rs`: herramientas; cambia el tablero en memoria durante el gesto y al soltar devuelve un `Change`.
  - `cli.rs`: `add`, `png`, `open`, `export`, `import`, portapapeles, hosts (Rex/cmux/herdr) y `commit()`, el único camino para guardar.
  - `tiles.rs` + `kitty.rs`: capa Kitty en mosaicos de 256 px fijos al tablero; solo se suben los que cambian. La interfaz (`ui.rs`) va en imágenes chicas aparte, dibujadas por región con `ui::draw_part`.
  - `braille.rs`: respaldo sin gráficos Kitty (tmux, Terminal.app) o con `PLIEGO_BRAILLE=1`.
  - `update.rs`: una vez al día lanza el `pliego-update` que deja el instalador, desacoplado. Se apaga con `PLIEGO_NO_UPDATE=1`.

**El canal con el agente es el archivo**, no hay servidor:
- `commit()` relee el archivo, aplica el cambio sobre el texto actual y renombra; un lock de la carpeta (si el sistema de archivos lo da) evita perder un guardado simultáneo.
- Nunca reemplazar el tablero entero con una copia vieja: el agente puede haber escrito mientras tanto.
- Un archivo con error no se sobrescribe; se muestra el error y queda el último tablero bueno.

**Hosts:**
- `Host::detect` usa `REX_BLOCK` (Rex) o `CMUX_SURFACE_ID` (cmux). Si llegan las dos (una app abierta desde la otra), manda `TERM_PROGRAM`: `rex` es Rex; otro valor es cmux.
- herdr: `HERDR_PANE_ID` con `TERM_PROGRAM=herdr`. Divide y después corre el tablero (dos comandos). Estira cada imagen a las celdas que toca: ahí los mosaicos llevan una celda de margen y se recortan a celdas enteras (`whole_cells`).
- `@` escribe en el panel del agente con `rex send`, `cmux send --force` o `herdr pane run`. Sin `--force`, cmux toma el texto de ejemplo de Claude por un borrador y no envía.
- Rex: `pliego rex install` agrega a la paleta el script `hosts/rex/pliego.lua`.

## Reglas

- **Rendimiento primero:** CPU 0 % en reposo (sin timers ni sondeo), RAM < 30 MB con 200 elementos, binario < 5 MB. Medir contra `leaf board` antes de dar por hecha una tarea de render o terminal. Cómo medir y probar en una terminal real: `docs/pruebas.md`.
- **Nunca copiar código de tldraw** (su licencia no permite uso en producción). Solo ideas y el algoritmo MIT de perfect-freehand.
- **El formato `.pliego` es lo que escribe el agente:** cada atributo nuevo con un valor por defecto que no se escribe. Un cambio de formato va en un solo PR: core, terminal y `skills/pliego/SKILL.md` (la skill documenta cada atributo).
- **`crates/core` no depende de nada de terminal ni de render:** también compila a WebAssembly.
- **Teclas por sistema:** ⌘ en macOS, Ctrl en Linux/Windows (`editor.mac`). Las pruebas que dependen de esto fijan `editor.mac` para pasar en el CI de Linux.
- **Licencias:** todo es MIT, sin CLA; las fuentes son OFL. El nombre «pliego» está protegido en `TRADEMARKS.md`. Solo la 0.1.1 fue AGPL.
- Al tocar la web, la nube o el reparto de repos, leer `docs/arquitectura.md`.

## GitHub y releases

- `main` protegida (ruleset): solo PR con rebase, historia lineal, rama al día, y checks `test (ubuntu-latest)`, `test (macos-latest)` y `wasm`. Cada commit debe compilar y pasar las pruebas por sí solo.
- **Releases:**
  - se publica con el merge del PR «release» que abre release-plz; no crear tags a mano;
  - el tag `vX.Y.Z` dispara dist: 6 binarios (macOS y Linux gnu/musl, arm64 y x86_64), el instalador de shell y los updaters;
  - dist publica la fórmula en `Andss-ye/homebrew-tap` con el secret `HOMEBREW_TAP_TOKEN` (PAT fino, solo ese repo); si falta, el release sale sin fórmula. Con brew no hay `pliego-update`: se actualiza con `brew upgrade`;
  - cambiar `dist-workspace.toml` y después `dist generate`.
- **El CHANGELOG del PR de release solo recoge `feat`/`fix` que tocan `crates/`.** Los cambios de licencia, docs o CI que el usuario deba saber se agregan a mano en ese PR, antes del merge.
- El secret `RELEASE_TOKEN` (PAT fino `pliego-release`) lo usan los dos jobs de release-plz.
