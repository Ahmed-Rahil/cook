# Contributing to `cook`

Thanks for helping make `cook` faster, sharper, and less cooked.

## Core Design Rule

**Zero external crates.** `cook` compiles purely with the Rust standard library (`[dependencies]` in `Cargo.toml` stays empty). This keeps builds fast, offline-friendly, and standalone across all targets.

## Local Setup

- **Rust** (stable, 2021 edition) via [rustup](https://rustup.rs)
- **Python 3.12+** (only needed to rebuild the static docs site)
- **Optional WASM target** (for the browser playground VM):
  ```sh
  rustup target add wasm32-unknown-unknown
  ```

## Build, Test & Verify

Run the same checks CI enforces:

```sh
# Tests and native release binary
cargo test --all-targets --locked
cargo build --release --locked

# Lint
cargo clippy --all-targets --locked

# WebAssembly playground VM
cargo build --release --target wasm32-unknown-unknown --lib --locked

# Static docs site + internal link verifier
python3 site/build.py
```

If you change VM, parser, stdlib, or diagnostic code that affects the playground, Pages CI automatically recompiles `site/assets/cook.wasm` on push to `main`.

## Repository Layout

| Path | What lives here |
|---|---|
| `src/` | Lexer, parser, checker, compiler, bytecode, formatter, VM, CLI, `pkg.rs`, `wasm.rs`, and `stdlib/` |
| `tests/` | End-to-end integration tests |
| `docs/` | Markdown language, stdlib, CLI, and VM docs |
| `site/` | Static docs generator (`build.py`), templates, playground UI, and `assets/cook.wasm` |
| `editors/vscode/` | TextMate grammar and editor config |
| `packaging/` | Homebrew formula and npm wrapper |
| `.github/workflows/` | `ci.yml`, `pages.yml`, and `release.yml` |

## Pull Request Checklist

- Keep changes focused and minimal; include tests in `tests/` or unit tests in `src/` for behavior changes.
- Preserve **zero external dependencies** in `Cargo.toml` and `Cargo.lock`.
- For new or changed errors, follow the existing diagnostic style: clear code, accurate span/caret, and an actionable `try:` hint.
- Run `cargo test --all-targets --locked` and `cargo clippy --all-targets --locked`.
- Run `python3 site/build.py` if you touched `docs/` or `site/`.
- For security bugs, do **not** open a public issue — see [SECURITY.md](SECURITY.md).
