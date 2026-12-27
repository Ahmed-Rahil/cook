# Frequently Asked Questions

### Is `cook` just a Python/JS regex transpiler?
No. `cook` is a standalone programming language written from scratch in pure Rust with **zero external crate dependencies**, featuring its own lexer, recursive-descent/Pratt parser, static semantic checker, formatter, bytecode compiler, stack VM, package manager, and standalone binary bundler.

### Can I actually build real apps with it?
Yes — it includes a native HTTP/1.1 client and server (`yoink "http"`), JSON, regex, FIPS SHA-256/HMAC/Base64/UUID v4 (`yoink "crypto"`), filesystem/path/env/os modules, closures, OOP blueprints with inheritance, structured exception handling (`risk`/`flop`/`periodt`), pattern matching (`clock`), OS-thread tasks, and channels.

### Why are the errors funny?
Following the 70/30 rule: 30% Gen-Z personality so compiler errors are fun to screenshot, 70% Rust/Gleam-grade diagnostics with error codes, exact line/column spans, caret underlines, `cook trace` call stacks, and Levenshtein *"did you mean?"* fixes.

### Does it support gradual typing?
Yes. Annotate variables or functions (`lowkey x: int = 5`, `cook add(a: int, b: int) -> int { ... }`) and run `cook check .` (or `cook --strict app.cook`) to catch type mismatches, unused variables, dead code, and `deadass` reassignments.

### How do standalone binaries work?
`cook build app.cook -o my-app` compiles your code to `.cooked` bytecode and appends it to the runtime binary with a 16-byte `COOKBIN!` trailer. Run `./my-app` anywhere on the same OS/arch without needing `cook` installed.

### Is the browser Playground real or a JS transpiler?
It is the **real Rust `cook` compiler, checker, formatter, disassembler, and stack VM** compiled to WebAssembly (`cook.wasm`, ~695 KB gzipped) with zero external crates, zero `eval` / `new Function`, WebCrypto entropy, and an uncatchable 10M-op step limit (`E309`). OS-bound APIs (`fs`, `env`, `os.exec`, `http.serve`, OS threads) are cleanly disabled in the browser sandbox.
