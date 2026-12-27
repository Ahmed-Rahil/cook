# Changelog

All notable changes to `cook` are documented in this file.

The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [1.0.1] - Stabilization Pass

### Added
- **CI workflow** (`.github/workflows/ci.yml`): runs `cargo test --all-targets --locked`, `cargo build --release --locked`, `wasm32-unknown-unknown` library build, `cargo clippy --all-targets --locked`, and `python3 site/build.py` link verification on pushes to `main` and pull requests.
- **Static Linux `musl` release target** (`x86_64-unknown-linux-musl`): ships a fully static Linux x86_64 binary with no `glibc` version requirement (runs on Ubuntu 22.04, Debian 12, RHEL 9, Alpine, etc.).
- **Repository docs**: added `CHANGELOG.md`, `CONTRIBUTING.md`, and `SECURITY.md`.

### Changed
- **Browser Playground**: replaced the legacy JS transpiler with the real Rust `cook.wasm` bytecode VM running in linear memory (zero `eval` / `new Function`, WebCrypto entropy, 10M-op step cap `E309`).
- **Release workflow**: scoped `permissions: contents: write` strictly to the `release` job (top-level `contents: read`), built `--bin cook --locked`, and removed hardcoded `v1.0.0` tag fallbacks so missing tags fail loudly.
- **Pages workflow**: compiles `cook.wasm` fresh from `src/` with `--locked` into `site/assets/cook.wasm` before running `python3 site/build.py`.
- **README**: replaced local `site/index.html` link with the live docs URL (`https://ahmed-rahil.github.io/cook/`), clarified compressed archive vs. standalone binary sizes, and documented static `musl` builds and `SHA256SUMS.txt` verification.

### Fixed
- **WASM sandbox hardening**: prevented channel deadlocks, parse-depth traps, unbounded memory growth, and output flooding in the browser VM sandbox.

## [1.0.0] - 2026-12-26

### Added
- Pure-Rust bytecode compiler and stack VM with **zero external crates** (lexer with `${}` interpolation, Pratt/recursive-descent parser, static checker, closures with mutable upvalues, `.cooked` bytecode serialization, and `cook dis` disassembler).
- Standalone executable bundling via `COOKBIN!` trailer (`cook build app.cook -o my-app`).
- 12-module standard library: `http` (HTTP/1.1 client & server), `fs`, `path`, `json`, `regex`, `crypto` (SHA-256, HMAC, Base64, UUID v4), `math`, `time`, `env`, `os`, `testing`, and `collections`.
- 70/30 roasted diagnostics with line/column spans, caret underlines, truncated trace call stacks, and Levenshtein *"did you mean?"* hints.
- Full CLI toolchain: Kitchen REPL, `init`, `run`, `build`, `check`, `fmt`, `test`, `add`/`install`/`remove` (`cook.toml` + `cook.lock`), `dis`, and `doc`.
- VS Code TextMate syntax extension (`editors/vscode/`), 17-page static docs site (`site/`), one-line installers (`install.sh`, `install.ps1`), Homebrew formula, and cross-platform release archives with `SHA256SUMS.txt`.
