# The `cook` Language Specification (v1.0)

> Standalone, zero-dependency, bytecode-compiled Gen-Z programming language implemented in pure Rust.

## 1. Philosophy & Design Rules

1. **Intuitive first, hilarious second.** Every keyword is a single unambiguous token. Standard math/logic operators always work alongside optional slang aliases (`aint`, `is`, `isnt`, `and`, `or`).
2. **Real language semantics.** Lexical scoping, first-class closures with mutable upvalues, gradual type annotations, OOP blueprints with inheritance, structured error handling with guaranteed `periodt` cleanup, pattern matching, module caching, real OS-thread tasks & channels, and a native HTTP/1.1 server.
3. **Helpful roasted diagnostics.** Every compile/runtime error uses code `E001`–`E999`, exact line/column span, source line with caret underline, Levenshtein "did you mean?" suggestions, and concise Gen-Z framing.
4. **Semicolons are optional.** Newlines never surprise inside `()`, `[]`, `{}`; statement boundaries are cleanly terminated by `;` or newline (when not continuing an expression/binary op).

## 2. File Extensions & Binary Formats

- Source files: `.cook`
- Test files: `*.test.cook`
- Project manifest: `cook.toml`
- Lockfile: `cook.lock`
- Compiled bytecode chunk: `.cooked` (magic: `b"COOK\x01\x00\x00\x00"`)
- Standalone executable trailer: `[host cook binary][bytecode bytes][u64 LE bytecode_len][b"COOKBIN!"]` (last 16 bytes)

## 3. Keywords

| Keyword | Meaning | Example |
|---|---|---|
| `lowkey` | mutable variable declaration | `lowkey aura = 10` |
| `deadass` | immutable constant declaration | `deadass PI = 3.14159` |
| `nocap` | boolean `true` | `lowkey real = nocap` |
| `cap` | boolean `false` | `lowkey fake = cap` |
| `ghost` | null/nil literal | `lowkey nothing = ghost` |
| `cook` | function declaration or expression | `cook add(a, b) { yeet a + b }` |
| `yeet` | return from function | `yeet result` |
| `fr` | `if` | `fr (x > 0) { ... }` or `fr x > 0 { ... }` |
| `nah` | `else` (and `nah fr` for `else if`) | `nah fr (x == 0) { ... } nah { ... }` |
| `clock` | `match` expression/statement | `clock status { era 200 => "ok", whatever => "L" }` |
| `era` | match arm | `era 1..=5 => "low"` |
| `whatever` | default/wildcard match arm | `whatever => "mid"` |
| `spin` | `for ... in` loop | `spin x in 0..10 { ... }` / `spin i, x in arr { ... }` |
| `in` | membership / loop iterable | `x in arr` |
| `grind` | `while` loop | `grind (n > 0) { n -= 1 }` |
| `dip` | `break` | `dip` |
| `skip` | `continue` | `skip` |
| `risk` | `try` block | `risk { ... }` |
| `flop` | `catch` block | `flop (err) { ... }` or `flop { ... }` |
| `periodt` | `finally` block (always executes) | `periodt { cleanup() }` |
| `crashout` | `throw` error | `crashout "we're cooked"` |
| `blueprint` | class/struct definition | `blueprint User(name, aura) { ... }` |
| `me` | `self`/`this` inside blueprint methods | `me.name` |
| `yoink` | import module | `yoink "http"` / `yoink { a, b } from "./mod.cook"` |
| `from` | module path source | `yoink { read } from "fs"` |
| `as` | alias in import | `yoink "http" as h` |
| `drop` | export declaration | `drop cook greet() { ... }` / `drop { a, b }` |
| `chill` | async function modifier (returns Task) | `chill cook fetchIt() { yeet 42 }` |
| `holup` | await a Task | `lowkey v = holup fetchIt()` |
| `aint` | logical NOT alias (`!`) | `fr (aint ready) { dip }` |
| `and` | logical AND alias (`&&`) | `a and b` |
| `or` | logical OR alias (`||`) | `a or b` |
| `is` | equality alias (`==`) | `a is b` |
| `isnt` | inequality alias (`!=`) | `a isnt b` |
| `spawn` | stdlib/keyword-compatible helper to run fn in background thread returning Task | `lowkey t = spawn(cook() => work())` |

Note: `bet`, `yap`, `spill`, `listen`, `range`, `len`, etc. are **built-in globals** (not reserved keywords) so users can still shadow or inspect them cleanly.

## 4. Operators & Precedence (lowest to highest)

1. Assignment: `=`, `+=`, `-=`, `*=`, `/=`, `%=` (right-assoc)
2. Pipe: `|>` (`x |> f` calls `f(x)`, `x |> f(a, b)` calls `f(x, a, b)`) (left-assoc)
3. Ternary: `cond ? a : b` (right-assoc)
4. Nullish coalescing: `??` (left-assoc)
5. Logical OR: `||`, `or` (left-assoc)
6. Logical AND: `&&`, `and` (left-assoc)
7. Equality: `==`, `!=`, `is`, `isnt` (left-assoc)
8. Comparison / Membership: `<`, `<=`, `>`, `>=`, `in` (left-assoc)
9. Range: `..` (exclusive), `..=` (inclusive) (non-assoc)
10. Term: `+`, `-` (left-assoc)
11. Factor: `*`, `/`, `%` (left-assoc)
12. Unary: `!`, `aint`, `-`, `holup` (right-assoc)
13. Postfix: call `f(...)`, index `a[i]`, member `a.b`, optional member `a?.b`, optional index `a?.[i]`
14. Primary: literals, interpolated strings, identifiers, `me`, `(expr)`, arrow fn `(a, b) => expr`, `cook` expr, `clock` expr, `[list]`, `{map}`

## 5. Types & Values

Runtime value variants:
- `Int(i64)`
- `Float(f64)`
- `Bool(bool)`
- `Ghost` (null)
- `Str(String)`
- `List(Rc<RefCell<Vec<Value>>>)`
- `Map(Rc<RefCell<Vec<(String, Value)>>>)` — insertion-ordered map
- `Range { start: i64, end: i64, inclusive: bool }`
- `Closure(Rc<Closure>)` — bytecode function + captured upvalues
- `NativeFn(Rc<NativeFn>)` — Rust built-in function
- `Blueprint(Rc<Blueprint>)` — class with fields, methods, static methods, optional parent
- `Instance(Rc<RefCell<Instance>>)` — blueprint instance with field map
- `BoundMethod { receiver: Value, method: Value }`
- `Module { name: String, exports: Rc<RefCell<Vec<(String, Value)>>> }`
- `Task(Rc<TaskHandle>)` — background thread handle resolvable with `holup`
- `Channel(Rc<ChannelHandle>)` — thread-safe MPSC channel
- `Error { message: String, kind: String, stack: Vec<String> }`

**Truthiness:** `cap`, `ghost`, `0`, `0.0`, `""`, empty list `[]`, empty map `{}` are falsy; wait — keep numbers/strings intuitive: `cap`, `ghost`, `0`, `""` are falsy, everything else truthy (Wait: let's check: empty list `[]` falsy? Actually JS makes `[]` truthy while Python makes `[]` falsy. Let's make `cap`, `ghost`, `0`, `0.0`, `""` falsy and non-empty / containers truthy? Or Python-style? Actually Python-style is super intuitive for Gen-Z scripts like `fr arr { ... }`; let's document it clearly: falsy = `cap`, `ghost`, `0`, `0.0`, `""`, `[]`, `{}`. Everything else is truthy.)

**String Interpolation:** `"yo ${name}, 2+2=${2 + 2}"` (double quotes and triple-double quotes interpolate `${...}`; single quotes `'literal ${no}'` are raw literal strings with standard escapes). Escape `\${` to print literal `${`.

## 6. Blueprints (Classes)

```cook
blueprint Animal(name) {
    cook speak() {
        yeet "${me.name} makes noise"
    }
}

blueprint Dog(name, breed) : Animal {
    cook init(name, breed) {
        me.name = name
        me.breed = breed
    }
    cook speak() {
        yeet "${me.name} (${me.breed}) barks no cap"
    }
}
```
- Calling `Dog("Rex", "Shiba")` allocates an `Instance`, auto-assigns positional parameters to fields (`name`, `breed`), then calls `init(...)` if defined.
- Inheritance resolves methods up the parent chain (`super` not strictly required if parent methods can be overridden).

## 7. Pattern Matching (`clock`)

```cook
lowkey label = clock code {
    era 200..=299 => "ate",
    era 404 => "ghosted",
    era 500 | 502 | 503 => "cooked",
    era n fr n > 400 => "client L: ${n}",
    whatever => "idk bro"
}
```
Supports literal patterns, OR patterns (`a | b`), range patterns (`a..b`, `a..=b`), binding identifiers (`n`), optional guard (`fr cond`), and `whatever` wildcard. Works as both statement and expression.

## 8. Modules & Imports

- `yoink "fs"` → binds module object to `fs`
- `yoink "http" as web` → binds module object to `web`
- `yoink { read, write } from "fs"` → destructured import
- `yoink "./helper.cook"` → binds module to stem (`helper`)
- `yoink { add } from "./helper.cook"` → relative file import (checks `.cook` extension automatically)
- `yoink { util } from "pkg_name"` → resolves from `cook_modules/<pkg_name>/`
- `drop cook fn_name(...) {}`, `drop deadass X = ...`, `drop lowkey y = ...`, `drop blueprint B {}`, `drop { a, b }`

## 9. Standard Library Modules

- **Core globals:** `yap`, `spill`, `listen`, `bet`, `assert`, `type_of`, `len`, `str`, `int`, `float`, `bool`, `range`, `keys`, `values`, `entries`, `push`, `pop`, `shift`, `slice`, `join`, `split`, `sort`, `reverse`, `map`, `filter`, `reduce`, `each`, `find`, `some`, `every`, `contains`, `clone`, `exit`, `spawn`, `sleep`, `channel`, `panic`, `Error`, `repr`, `format`
- **`fs`:** `read`, `write`, `append`, `exists`, `rm`, `mkdir`, `ls`, `is_file`, `is_dir`, `size`, `copy`, `rename`, `cwd`, `temp_dir`
- **`path`:** `join`, `dirname`, `basename`, `ext`, `stem`, `is_abs`, `normalize`
- **`json`:** `parse`, `stringify`, `pretty`
- **`http`:** `get`, `post`, `put`, `delete`, `request`, `serve(port, handler)` (real multi-threaded HTTP/1.1 server with `req.{method, path, query, headers, body, json()}` and `res.{status, header, send, json, html}`), `status_text(code)`
- **`math`:** `PI`, `E`, `TAU`, `INF`, `abs`, `floor`, `ceil`, `round`, `sqrt`, `cbrt`, `pow`, `log`, `log10`, `exp`, `sin`, `cos`, `tan`, `asin`, `acos`, `atan`, `atan2`, `min`, `max`, `clamp`, `sum`, `avg`, `rand`, `rand_int`, `seed`, `is_nan`, `is_inf`
- **`time`:** `now`, `now_ms`, `now_ns`, `iso`, `sleep`, `measure(fn)`, `format_duration(ms)`
- **`env`:** `get`, `set`, `remove`, `all`, `has`
- **`os`:** `platform`, `arch`, `args`, `cwd`, `chdir`, `home`, `exec(cmd)`, `exit(code)`, `pid`, `hostname`, `cpus`
- **`regex`:** `is_match`, `find`, `find_all`, `replace`, `replace_all`, `split`, `captures`
- **`crypto`:** `sha256`, `fnv1a`, `hmac_sha256`, `base64_encode`, `base64_decode`, `hex_encode`, `hex_decode`, `uuid`, `url_encode`, `url_decode`
- **`testing`:** `test(name, fn)`, `describe(name, fn)`, `expect(val)` (with `.to_be`, `.to_equal`, `.to_contain`, `.to_throw`, `.to_be_truthy`, `.to_be_falsy`, `.to_be_ghost`, `.to_be_gt`, `.to_be_lt`), `skip(name, reason)`
- **`collections`:** `unique`, `flatten`, `chunk`, `zip`, `group_by`, `sort_by`, `count_by`, `merge`, `pick`, `omit`, `from_entries`, `freq`

## 10. Built-in Type Methods

- **Str:** `len`, `upper`, `lower`, `trim`, `trim_start`, `trim_end`, `split`, `replace`, `replace_all`, `contains`, `starts_with`, `ends_with`, `index_of`, `slice`, `chars`, `repeat`, `pad_start`, `pad_end`, `reverse`, `to_int`, `to_float`, `lines`, `words`
- **List:** `len`, `push`, `pop`, `shift`, `unshift`, `insert`, `remove`, `clear`, `slice`, `join`, `reverse`, `sort`, `map`, `filter`, `reduce`, `each`, `find`, `find_index`, `some`, `every`, `contains`, `index_of`, `first`, `last`, `clone`, `concat`, `flat`, `unique`, `is_empty`
- **Map:** `len`, `keys`, `values`, `entries`, `has`, `get`, `set`, `remove`, `clear`, `merge`, `clone`, `is_empty`
- **Int / Float:** `abs`, `round`, `floor`, `ceil`, `sqrt`, `pow`, `to_str`, `to_int`, `to_float`, `clamp`, `times(fn)`
- **Channel:** `send(val)`, `recv()`, `try_recv()`, `close()`
- **Task:** `await()` (same as `holup task`), `is_done()`

## 11. CLI Commands

- `cook` — launch interactive REPL (`:help`, `:env`, `:clear`, `:dis <expr>`, `:quit`)
- `cook <file.cook> [args...]` / `cook run <file.cook> [args...]`
- `cook eval "<code>"` / `cook -e "<code>"`
- `cook init [name]` — scaffold new project (`cook.toml`, `src/main.cook`, `tests/main.test.cook`, `README.md`, `.gitignore`)
- `cook build <file.cook> [-o <out>] [--bytecode]` — build standalone executable (or `.cooked` bytecode)
- `cook check <path>` — run static analyzer & gradual type checker
- `cook fmt [--check] <path>` — format `.cook` files
- `cook test [path]` — discover and run `*.test.cook` files
- `cook add <spec>` / `cook install` / `cook remove <name>` — package manager (`cook.toml`, `cook.lock`, `cook_modules/`)
- `cook dis <file.cook>` — disassemble bytecode
- `cook doc [topic]` — terminal reference docs
- `cook --strict <file.cook>` — fail on static warnings/type mismatches
- `cook --version` / `cook -V`
- `cook --help` / `cook -h`

## 12. Error Codes

- `E001`–`E099`: Lexer errors (unterminated string, bad escape, invalid number, unexpected char)
- `E100`–`E199`: Parser errors (unexpected token, missing delimiter, invalid assignment target, bad pattern)
- `E200`–`E299`: Compiler/Static errors (undefined variable, const reassignment, duplicate declaration, dip/skip outside loop, yeet outside function, type mismatch)
- `E300`–`E399`: Runtime errors (type error, division by zero, index out of bounds, arity mismatch, missing property, unhandled crashout, stack overflow, import error)
- `E400`–`E499`: Stdlib / I/O / Network errors
