# Contributing to pliego

Issues and pull requests are welcome.

## License of contributions

No agreement to sign. By opening a pull request, you agree that your contribution is licensed under the [MIT license](LICENSE), like the rest of the project.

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
