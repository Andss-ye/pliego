# Arquitectura de repos

## Repos

- **`pliego`** (público, AGPL-3.0-or-later, con CLA): el motor y las apps. `crates/core` (el formato) es MIT, para que cualquier app o agente lo use. El CLA permite usar el motor en `pliego-cloud` y vender licencias comerciales.
  - `crates/core`: formato `.pliego`, modelo, edición, posición relativa y `.excalidraw`. Sin entrada ni salida y sin terminal.
  - `crates/render`: dibujo con tiny-skia, estilos y SVG.
  - `crates/term`: la app de terminal.
  - Editor web, más adelante: `crates/wasm` (enlaces con `wasm-bindgen`) y `web/`. Usa el mismo core y el mismo render compilados a WebAssembly, con mosaicos sobre un canvas.
- **`pliego-cloud`** (privado, se crea cuando empiece la web): API, cuentas, tableros guardados por cuenta, compartir, marketplace e infraestructura.
  - Guarda el texto `.pliego` (pocos KB por tablero).
  - Usa `pliego-core` como dependencia git para validar y `pliego-render` para miniaturas. En Rust, para usar el core sin capa extra.

## Reglas

- Un cambio de formato va en un solo PR de `pliego`: core, terminal, web y skill cambian juntos.
- `core` y `render` compilan a `wasm32-unknown-unknown`; el job `wasm` del CI lo comprueba.
- Nada de cuentas, red ni almacenamiento entra en `pliego`: eso vive en `pliego-cloud`.
