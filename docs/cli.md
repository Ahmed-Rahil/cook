# CLI, Toolchain & Package Manager

## Commands

| Command | Description |
|---|---|
| `cook` | Launch interactive REPL (the Kitchen) |
| `cook <file.cook> [args...]` | Execute a `.cook` source file or `.cooked` bytecode file |
| `cook run <file.cook> [args...]` | Explicitly execute a script |
| `cook -e "<code>"` / `cook eval "<code>"` | Run inline `cook` code |
| `cook init [name]` | Scaffold `cook.toml`, `src/main.cook`, `tests/main.test.cook` |
| `cook build <file> [-o <out>]` | Produce a standalone zero-dependency native executable |
| `cook build <file> --bytecode [-o <out>]` | Produce a compact `.cooked` bytecode file |
| `cook check <path>` | Static semantic check & gradual type lint |
| `cook fmt [--check] <path>` | Auto-format `.cook` files (4-space, idempotent) |
| `cook test [path]` | Discover and execute `*.test.cook` files |
| `cook add <path\|git-url>` | Install package into `cook_modules/` and update `cook.toml` + `cook.lock` |
| `cook install` | Install all dependencies listed in `cook.toml` |
| `cook remove <name>` | Remove a dependency from `cook.toml`, `cook.lock`, and `cook_modules/` |
| `cook dis <file.cook>` | Disassemble compiled VM bytecode |
| `cook doc [keywords\|stdlib]` | Quick reference directly in your terminal |
| `cook --strict <file.cook>` | Fail on static warnings and errors before executing |

## `cook.toml` Manifest

```toml
[package]
name = "my-app"
version = "0.1.0"
entry = "src/main.cook"
description = "cooked up with the cook programming language"

[dependencies]
my_utils = "path:../my_utils"
cool_pkg = "git:https://github.com/user/cool_pkg.git"
```

## Bytecode VM Internals

`cook` compiles source through 5 clean stages:
1. **Lexer** (`src/lexer.rs`): brace-depth `${}` interpolation, nested block comments, exact byte spans.
2. **Parser** (`src/parser.rs`): recursive-descent + precedence climbing, optional parens with required `{`.
3. **Checker** (`src/checker.rs`): lexical scope analysis, gradual types, unused/unreachable warnings, Levenshtein hints.
4. **Compiler** (`src/compiler.rs`): emits compact stack-based bytecode (`OpCode`), upvalue descriptors, exception handlers.
5. **VM** (`src/vm.rs`): executes chunks directly, manages closures/blueprints/modules/exceptions/tasks, and reads `COOKBIN!` trailers for standalone binaries.
