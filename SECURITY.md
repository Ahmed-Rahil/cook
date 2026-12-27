# Security Policy

## Supported Versions

| Version | Supported |
|---|---|
| `1.0.x` | Yes |
| `< 1.0.0` | No |

## Reporting a Vulnerability

Please do **not** report security vulnerabilities through public GitHub issues or pull requests.

Instead, open a private advisory via GitHub Security Advisories:
https://github.com/Ahmed-Rahil/cook/security/advisories/new

Include as much of the following as you can:
- Affected `cook` version (`cook --version`) and OS/architecture
- Component involved (VM, parser, `pkg.rs`, `cook.wasm` sandbox, stdlib, CLI, or installer)
- Minimal `.cook` snippet, manifest, or command that reproduces the issue
- Impact summary and any suggested fix

You should receive an initial acknowledgment on a best-effort basis once the advisory is triaged.

## Scope & Threat Model

### In Scope
- **Package manager (`src/pkg.rs`)**: `cook add` / `cook install` copies local paths or runs `git clone --depth 1` into `cook_modules/` and writes a lockfile (`cook.lock`). Issues involving path traversal outside `cook_modules/`, unsafe package names, symlink escapes, or manifest parsing bugs are in scope.
- **Browser WASM playground (`src/wasm.rs`)**: runs the real Rust `cook` bytecode VM in WebAssembly linear memory with no `eval` / `new Function`, OS-bound APIs disabled (`fs`, `env`, `os.exec`, `http.serve`, OS threads), WebCrypto-backed entropy, a 10M-op step limit (`E309`), and parse-depth, memory, and output-flood guards. Sandbox escapes, host-binding bugs, infinite-loop bypasses, or unhandled trap/OOM DoS vectors are in scope.
- **Compiler, VM, `COOKBIN!` loader & stdlib**: memory safety bugs (especially in any `unsafe` block), panics or stack overflows on crafted `.cook` / `.cooked` input, `COOKBIN!` trailer parsing bugs, and severe DoS in `http`, `json`, or `regex`.

### Out of Scope
- **Running untrusted `.cook` scripts natively**: like Python, Node.js, or Ruby, the native `cook` CLI executes scripts with the invoking user's OS permissions (`fs`, `os.exec`, `http`, `env`). Arbitrary code execution from running an untrusted script locally is expected behavior.
- **Third-party packages**: `cook add` installs code from whatever local path or git URL you pass; only install dependencies you trust.

## Verifying Downloads

Every tagged GitHub Release publishes a `SHA256SUMS.txt` alongside its archives. Verify checksums before running prebuilt binaries:

```sh
# macOS / Linux
curl -fsSLO https://github.com/Ahmed-Rahil/cook/releases/latest/download/SHA256SUMS.txt
sha256sum -c SHA256SUMS.txt --ignore-missing
```

On Windows PowerShell, compare `Get-FileHash <archive> -Algorithm SHA256` against the matching line in `SHA256SUMS.txt`.
