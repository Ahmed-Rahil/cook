# `cook`

> **The standalone Gen-Z programming language with a real bytecode VM, built-in HTTP server, package manager, formatter, and zero dependencies.**

*Stop writing regex transpilers. Let him cook.*

```cook
yoink "http"

blueprint Chef(name, aura) {
    cook roast() {
        fr me.aura >= 100 {
            yeet "${me.name} ate and left no crumbs"
        } nah fr me.aura > 0 {
            yeet "${me.name} is lowkey mid tbh"
        } nah {
            crashout "${me.name} is completely cooked"
        }
    }
}

http.serve(8080, cook(req, res) {
    risk {
        deadass chef = Chef(req.query.name ?? "chat", 150)
        res.json({ msg: chef.roast(), status: "valid" })
    } flop (err) {
        res.status(500).json({ error: err })
    }
})
```

---

## Install & Verify

**macOS / Linux:**
```sh
curl -fsSL https://ahmed-rahil.github.io/cook/install.sh | sh
```

**Windows (PowerShell):**
```powershell
irm https://ahmed-rahil.github.io/cook/install.ps1 | iex
```

**Static Linux (`musl`) & prebuilt archives:**
Release builds ship compressed archives at **~723–886 KB** (extracting to a stripped standalone binary ~1.8 MB on Linux x86_64 with zero runtime dependencies). On Linux x86_64, prefer the fully static `x86_64-unknown-linux-musl` tarball when targeting older `glibc` distros or Alpine.

Verify any downloaded archive against the release `SHA256SUMS.txt`:
```sh
curl -fsSLO https://github.com/Ahmed-Rahil/cook/releases/latest/download/SHA256SUMS.txt
sha256sum -c SHA256SUMS.txt --ignore-missing
```

**From local source (requires Rust):**
```sh
git clone https://github.com/Ahmed-Rahil/cook.git && cd cook
./install.sh
```

**Verify:**
```sh
cook --version
cook -e "yap('ate and left no crumbs')"
```

---

## Why `cook` Doesn't Fizzle Out Like Meme Languages

Most joke languages are 40-line Python `str.replace()` scripts. `cook` is engineered from scratch in **pure Rust with zero external crates** (compressed release archives ~723–886 KB; ~1.8 MB stripped standalone binary on disk):

- **Real Bytecode VM** — Lexer (brace-depth `${}` interpolation), Pratt/recursive-descent parser, static checker, bytecode compiler, stack VM, closures with mutable upvalues, `.cooked` serialization, and `cook dis` disassembler.
- **Standalone Compiled Binaries** — `cook build app.cook -o my-app` bundles your compiled bytecode directly onto the runtime with a `COOKBIN!` trailer so your app runs standalone with zero dependencies.
- **70/30 Roasted Diagnostics** — Hilarious headers paired with Rust/Gleam-grade line/column spans, caret underlines, `cook trace` call stacks, and Levenshtein *"did you mean?"* hints.
- **Batteries-Included Stdlib** — `http` (real HTTP/1.1 client & server!), `fs`, `path`, `json`, `regex`, `crypto` (FIPS SHA-256, HMAC, Base64, UUID v4), `math`, `time`, `env`, `os`, `testing`, `collections`.
- **Full Modern Toolchain** — REPL, `init`, `run`, `build`, `check`, `fmt`, `test`, `add`/`install`/`remove` (`cook.toml` + `cook.lock`), `dis`, `doc`, and a VS Code TextMate syntax extension.

---

## Rosetta Stone: JS vs Python vs `cook`

| Feature | JavaScript | Python | `cook` |
|---|---|---|---|
| Mutable / Const | `let x = 1; const Y = 2` | `x = 1` | `lowkey x = 1` / `deadass Y = 2` |
| Booleans / Null | `true / false / null` | `True / False / None` | `nocap / cap / ghost` |
| Function / Return | `function f(a) { return a }` | `def f(a): return a` | `cook f(a) { yeet a }` |
| Conditionals | `if / else if / else` | `if / elif / else` | `fr / nah fr / nah` |
| Match | `switch` | `match / case / _` | `clock / era / whatever` |
| Loops | `for / while / break / continue` | `for / while / break / continue` | `spin / grind / dip / skip` |
| Errors | `try / catch / finally / throw` | `try / except / finally / raise` | `risk / flop / periodt / crashout` |
| Classes | `class A { this.x }` | `class A: self.x` | `blueprint A { me.x }` |
| Modules | `import / export` | `import` | `yoink / drop` |
| Async / Await | `async / await` | `async / await` | `chill / holup` |
| Print | `console.log()` | `print()` | `yap()` / `spill()` |
| Assert | `assert()` | `assert` | `bet(cond, msg)` |

---

## CLI Cheat Sheet

```sh
cook                        # Launch the Kitchen REPL
cook hello.cook             # Run a script
cook -e "yap(2 + 2)"        # Eval inline code
cook init my-app            # Scaffold a new project
cook build app.cook -o app  # Compile standalone executable
cook build app.cook --bytecode  # Compile to app.cooked
cook check .                # Static analysis & gradual type checks
cook fmt .                  # Auto-format code
cook test                   # Run *.test.cook suite
cook add <path|git-url>     # Install dependency into cook_modules/
cook dis hello.cook         # Disassemble VM bytecode
cook doc [keywords|stdlib]  # Terminal quick-reference
```

---

## Roasted Error Diagnostics

```text
cooked[E201]: undefined variable 'rizz' — chat, we never met this guy
  --> main.cook:4:5
   |
 4 | yap(rizz)
   |     ^^^^
  try: did you mean 'fizz'? declare it with `lowkey rizz = ...`
```

---

## Documentation & Links

- **[Live Docs, Downloads & WASM Playground](https://ahmed-rahil.github.io/cook/)**
- [Language Specification](SPEC.md)
- [Getting Started](docs/getting-started.md)
- [Language Guide](docs/language-guide.md)
- [Standard Library Reference](docs/stdlib.md)
- [CLI & Package Manager](docs/cli.md)
- [Bytecode VM Internals](docs/bytecode-vm.md)
- [VS Code Extension](editors/vscode/package.json)
- [Changelog](CHANGELOG.md) · [Contributing](CONTRIBUTING.md) · [Security](SECURITY.md)

---

## License

MIT — cook freely, ship recklessly, cite responsibly.
