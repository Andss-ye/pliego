# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.1.4](https://github.com/Andss-ye/pliego/compare/v0.1.3...v0.1.4) - 2026-12-21

### Added

- instalación con Homebrew

### Fixed

- la paleta de Rex sigue abriendo pliego tras brew upgrade

## [0.1.3](https://github.com/Andss-ye/pliego/compare/v0.1.2...v0.1.3) - 2026-12-17

### Added

- el tablero se encuadra solo mientras el agente dibuja
- soporte de herdr
- mosaicos recortados a celdas enteras
- interfaz, mensajes al agente y skill en inglés

## [0.1.2](https://github.com/Andss-ye/pliego/compare/v0.1.1...v0.1.2) - 2026-12-17

### Changed

- licencia: todo pliego pasa a MIT y se quita el CLA; la 0.1.1 fue la única versión AGPL-3.0-or-later.

### Fixed

- un pedido de @ que no se pudo enviar queda escrito
- avisos y pedidos largos se recortan para caber en pantalla
- @ en cmux envía aunque cmux crea que hay un borrador
- pliego open usa el host de la terminal en uso

## [0.1.1](https://github.com/Andss-ye/pliego/compare/v0.1.0...v0.1.1) - 2026-12-16

### Changed

- licencia: la app y el render pasan a AGPL-3.0-or-later; el formato `.pliego` (pliego-core) sigue en MIT. La 0.1.0 queda en MIT.

### Fixed

- lock al guardar para no perder un cambio simultáneo
- avisos de licencia de terceros (`THIRD_PARTY_LICENSES.md`, OFL de las fuentes) en cada archivo del release

## [0.1.0](https://github.com/Andss-ye/pliego/releases/tag/v0.1.0) - 2026-12-14

### Added

- actualización automática en segundo plano
- pliego --version
- PLIEGO_TRACE escribe los tiempos de cada cuadro
- elegir el color y la posición del texto en el panel
- mover el texto de una figura dentro de ella
- resaltar la figura bajo el mouse
- pedir un dibujo al agente con @
- menú del clic derecho con copiar, duplicar y borrar
- píldora de zoom abajo a la izquierda
- menú ☰ para encajar, exportar y salir
- avisos en una burbuja y confirmar q con cambios sin guardar
- panel de estilo para la figura y para lo que se dibuje
- elegir herramienta con un clic en la barra
- barra de herramientas sobre el tablero en Kitty
- mover el tablero arrastrando con la mano o el botón del medio
- pliego rex install agrega una acción a la paleta de Rex
- pliego open abre el tablero en un panel a la derecha
- pliego png, export e import convierten el tablero
- redibujar solo la punta de un trazo a mano que crece
- liberar los mosaicos lejanos de la vista
- dibujar las marcas de selección sobre los mosaicos
- mostrar el tablero con gráficos Kitty en mosaicos
- escribir el texto de las figuras y crear texto libre
- mover la selección con las flechas del teclado
- duplicar la selección con Ctrl+D
- deshacer y rehacer cambios
- cambiar el tamaño de una figura desde sus esquinas
- borrador que quita figuras al pasar sobre ellas
- dibujar líneas rectas y trazos a mano alzada
- flechas unidas a sus figuras
- dibujar cajas, rombos, elipses y notas arrastrando
- seleccionar y mover figuras con el mouse
- borrar la selección y guardarla en el archivo
- seleccionar todo con Ctrl+A y marcar lo seleccionado
- mover y acercar el tablero con la rueda y el teclado
- pliego add agrega líneas al tablero sin pisar cambios ajenos
- recargar el tablero cuando el archivo cambia
- abrir un tablero y verlo en caracteres Braille

### Other

- PR de versión con release-plz
- binarios e instalador con cargo-dist
- botones, textos y atajos de la interfaz
- la capa de interfaz sube solo lo que cambia
- qué mosaicos se redibujan al mover figuras, flechas y la vista
