# pliego

![An agent draws a checkout flow on a pliego board, then the mouse drags a box and its arrows follow](docs/demo.gif)

> **Early development.** Things change and break. Feedback, issues and ideas are welcome.

A hand-drawn whiteboard that runs natively in your terminal. Sketch, ink and clean styles, mouse and keyboard, and a plain-text file format that coding agents can write.

- **Native and light:** Rust, no browser. 0 % CPU at rest, under 30 MB of RAM with 200 shapes, a binary under 2 MB.
- **Graphics in the terminal:** Kitty graphics protocol (Ghostty, kitty, Rex, cmux, herdr), with a Braille fallback for terminals without images. If herdr itself runs inside one of those, set `PLIEGO_BRAILLE=1`.
- **Agent friendly:** the agent writes lines of text to a `.pliego` file and you see the drawing appear next to it.
- **Interop:** import and export `.excalidraw`, export SVG and PNG.

## Install

**1. The app** (macOS and Linux, arm64 and x86_64; any glibc, or musl):

```sh
curl --proto '=https' --tlsv1.2 -LsSf https://github.com/Andss-ye/pliego/releases/latest/download/pliego-installer.sh | sh
```

Or with [Homebrew](https://brew.sh); update it with `brew upgrade pliego`. On Linux it needs glibc 2.35 or later; on older systems use the script above:

```sh
brew install andss-ye/tap/pliego
```

The script installs `pliego` and `pliego-update` in `~/.local/bin`. Once a day, when you open a board, pliego runs `pliego-update` in the background; the new version is ready the next time you open it. Set `PLIEGO_NO_UPDATE=1` to turn it off. From source: `cargo install --path crates/term` (no automatic updates).

**2. The agent skill**, so your agent knows how to draw (Claude Code, Cursor, Codex and [other agents](https://skills.sh)):

```sh
npx skills add Andss-ye/pliego
```

**3. Your terminal:**

- **Rex:** `pliego rex install` adds **Pliego: open board** to the command palette.
- **cmux and herdr:** nothing to set up; `pliego open` splits the pane for you.

## Use

Ask your agent: *"draw our checkout flow in pliego"*. The board opens next to it and fills in as the agent writes.

Then work on it together: move boxes with the mouse (arrows follow), sketch a box, select it and press `@` to ask the agent for a change right there.

Tools are on the number keys (1–0), `H` is the hand, `F` fits the drawing.

From the shell:

```sh
pliego board.pliego          # open the board in this pane
pliego open board.pliego     # open it in a pane on the right (Rex, cmux or herdr)
pliego add board.pliego <<'END'
box web "Web app" color=blue fill=semi
box api "API" right-of=web
arrow web -> api "HTTPS"
END
pliego export board.pliego board.svg
```

## Next

- A pliego board inside [leaf](https://github.com/Andss-ye/leaf), the terminal reader.
- pliego on the web, from the same core built for WebAssembly.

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

pliego is licensed under the [MIT license](LICENSE): you can use, change, share and sell it, in open or closed projects.

- **Contributing:** welcome, with nothing to sign; see [CONTRIBUTING.md](CONTRIBUTING.md).
- **Name and logo:** not covered by the MIT license; see [TRADEMARKS.md](TRADEMARKS.md).
- **Fonts:** Kalam and Inter in `crates/render/fonts` are under the SIL Open Font License; see the license files next to them.
- **Earlier versions:** 0.1.1 was released under AGPL-3.0-or-later; 0.1.0 and every version from 0.1.2 on are MIT.
