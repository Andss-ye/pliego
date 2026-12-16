# pliego

Pizarra nativa para la terminal (Rust). Plan y estado: `odd/tasks/pliego.md`.

## Comandos

- Releases: se publica con el merge del PR «release» que abre release-plz; no crear tags a mano. Cambiar `dist-workspace.toml` y después `dist generate`.
- `cargo test --workspace` · `cargo clippy --workspace --all-targets` · `cargo fmt --all`
- Al cambiar dependencias: `cargo about generate --fail --locked --offline about.hbs -o THIRD_PARTY_LICENSES.md` y commit del archivo (cargo-about 0.9.3; el CI lo comprueba).
- Rust vive en `~/.cargo/bin`; si `cargo` no aparece: `. "$HOME/.cargo/env"`.

## Reglas

- Rendimiento primero: CPU 0 % en reposo (sin timers ni sondeo), RAM < 30 MB con 200 elementos, binario < 5 MB. Medir contra `leaf board` antes de dar por hecha una tarea de render o terminal.
- Nunca copiar código de tldraw (licencia sin uso en producción). Solo ideas y el algoritmo MIT de perfect-freehand.
- El formato `.pliego` es lo que escribe el agente: cada atributo nuevo con valor por defecto que no se escribe.
- `crates/core` no depende de nada de terminal ni de render: también compila a WebAssembly.
- Licencias: `crates/core` es MIT; el resto es AGPL-3.0-or-later con CLA. Mover código de render o term a core lo vuelve MIT: solo con permiso del dueño.
- Al tocar la web, la nube o el reparto de repos, leer `docs/arquitectura.md`.
