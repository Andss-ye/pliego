# Contributing to pliego

Issues and pull requests are welcome.

## Before your first pull request

Sign the [Contributor License Agreement](CLA.md). When you open your first pull request, the CLA Assistant bot posts a link; signing takes one click with your GitHub account and covers all your future contributions. A pull request cannot be merged until the CLA is signed.

You keep the copyright of your work. The CLA lets the project use it under the AGPL and under other licenses, such as commercial licenses.

## Pull requests

- One change per commit, with its tests. Every commit must build and pass:

  ```sh
  cargo fmt --all --check
  cargo clippy --workspace --all-targets -- -D warnings
  cargo test --workspace
  ```

- Commit titles follow `type: what changes` (`feat`, `fix`, `refactor`, `test`, `docs`, `ci`, `chore`).
- Performance is a feature: 0 % CPU at rest, under 30 MB of RAM with 200 shapes, a binary under 5 MB.
- `crates/core` must not depend on terminal or render code; it also builds for WebAssembly.
- Do not copy code from tldraw: its license does not allow it.
