# pliego

A hand-drawn whiteboard that runs natively in your terminal. Sketch, ink and clean styles, mouse and keyboard, and a plain-text file format that coding agents can write.

- **Native and light:** Rust, no browser. 0 % CPU at rest, under 30 MB of RAM with 200 shapes, a binary under 2 MB.
- **Graphics in the terminal:** Kitty graphics protocol (Ghostty, kitty, Rex, cmux), with a Braille fallback for terminals without images.
- **Agent friendly:** the agent writes lines of text to a `.pliego` file and you see the drawing appear next to it.
- **Interop:** import and export `.excalidraw`, export SVG and PNG.

## Install

macOS and Linux (arm64 and x86_64; any glibc, or musl):

```sh
curl --proto '=https' --tlsv1.2 -LsSf https://github.com/Andss-ye/pliego/releases/latest/download/pliego-installer.sh | sh
```

It installs `pliego` and `pliego-update` in `~/.local/bin`. Once a day, when you open a board, pliego runs `pliego-update` in the background; the new version is ready the next time you open it. Set `PLIEGO_NO_UPDATE=1` to turn it off.

From source: `cargo install --path crates/term` (no automatic updates).

## Use

```sh
pliego board.pliego          # open the board in this pane
pliego open board.pliego     # open it in a pane on the right (Rex or cmux)
pliego add board.pliego <<'END'
box web "Web app" color=blue fill=semi
box api "API" right-of=web
arrow web -> api "HTTPS"
END
pliego export board.pliego board.svg
```

Tools are on the number keys (1–0), `H` is the hand, `F` fits the drawing, `@` sends a request with the selection to the agent next to the board.

## Format

One line per element. Values that are the default are not written.

```
pliego 1 style=draw
box api "API" 300 40 160 80 color=violet fill=hachure
ellipse db "Postgres" below=api color=green
arrow api -> db "SQL" dash=dashed
```

The agent skill in `skills/pliego/SKILL.md` documents every attribute.

## Layout

- `crates/core`: model, format, editing, relative layout, `.excalidraw`. No terminal or render code; it also builds for WebAssembly.
- `crates/render`: drawing with tiny-skia (rough.js-style sketch via `roughr`, ink via `perfect_freehand`), SVG export.
- `crates/term`: the terminal app.

## License

pliego is licensed under the [GNU Affero General Public License v3.0 or later](LICENSE) (AGPL-3.0-or-later). You can use, study, change and share it. If you distribute a modified version, or run one as a network service, you must publish its complete source code under the same license.

- **The `.pliego` format is MIT:** `crates/core` (model, format, editing, layout, `.excalidraw`) is under the [MIT license](crates/core/LICENSE), so any app or agent can read and write `.pliego` boards.
- **Commercial license:** to build pliego into a product without the AGPL obligations, open an issue or contact [@Andss-ye](https://github.com/Andss-ye).
- **Contributing:** welcome; see [CONTRIBUTING.md](CONTRIBUTING.md). Contributors sign the [CLA](CLA.md) once.
- **Name and logo:** not covered by the AGPL; see [TRADEMARKS.md](TRADEMARKS.md).
- **Earlier versions:** 0.1.0 and earlier were released under the MIT license.
- **Fonts:** Kalam and Inter in `crates/render/fonts` are under the SIL Open Font License; see the license files next to them.
