# Standard Library Reference

Import any built-in module with `yoink "<name>"` or `yoink { fn1, fn2 } from "<name>"`.

## Core Globals (Always Available)

| Function | Description |
|---|---|
| `yap(...args)` | Print values separated by spaces with newline |
| `spill(...args)` | Print without trailing newline |
| `listen(prompt?)` | Read a line from stdin |
| `bet(cond, msg?)` / `assert(...)` | Fail loudly if condition is falsy |
| `type_of(val)` | Returns type name (`"int"`, `"str"`, `"list"`, etc.) |
| `len(x)` | Length of string, list, map, or range |
| `str(x)` / `int(x)` / `float(x)` / `bool(x)` | Type conversions |
| `repr(x)` / `format(tpl, ...args)` | Debug string and `{}` formatting |
| `range(end)` / `range(start, end, step?)` | Generate int list |
| `keys`, `values`, `entries`, `clone` | Container helpers |
| `push`, `pop`, `shift`, `slice`, `join`, `split`, `sort`, `reverse` | Sequence helpers |
| `map`, `filter`, `reduce`, `each`, `find`, `some`, `every`, `contains` | Functional helpers (pipe-friendly!) |
| `spawn(fn, ...args)` | Run task on OS thread (when pure/sendable) returning Task |
| `channel()` | Create thread-safe MPSC channel (`.send`, `.recv`, `.try_recv`, `.close`) |
| `sleep(ms)` / `exit(code)` / `panic(msg)` / `Error(msg, kind?)` | Process & error helpers |

## Modules

- **`fs`**: `read`, `write`, `append`, `exists`, `is_file`, `is_dir`, `rm`, `mkdir`, `ls`, `size`, `copy`, `rename`, `cwd`, `temp_dir`
- **`path`**: `join`, `dirname`, `basename`, `stem`, `ext`, `is_abs`, `normalize`
- **`json`**: `parse`, `stringify`, `pretty(val, indent?)`
- **`http`**: `get`, `post`, `put`, `delete`, `request`, `serve(port, handler, opts?)`, `status_text(code)`
- **`math`**: `PI`, `E`, `TAU`, `INF`, `abs`, `floor`, `ceil`, `round`, `sqrt`, `cbrt`, `pow`, `log`, `log10`, `exp`, `sin`, `cos`, `tan`, `asin`, `acos`, `atan`, `atan2`, `min`, `max`, `clamp`, `sum`, `avg`, `rand`, `rand_int`, `seed`, `is_nan`, `is_inf`
- **`time`**: `now`, `now_ms`, `now_ns`, `iso`, `sleep`, `measure(fn)`, `format_duration(ms)`
- **`env`**: `get`, `set`, `remove`, `has`, `all`
- **`os`**: `platform`, `arch`, `pid`, `cpus`, `args`, `cwd`, `chdir`, `home`, `hostname`, `exec(cmd)`, `exit(code)`
- **`regex`**: `is_match`, `find`, `find_all`, `replace`, `replace_all`, `split`, `captures`
- **`crypto`**: `sha256`, `hmac_sha256`, `fnv1a`, `base64_encode`, `base64_decode`, `hex_encode`, `hex_decode`, `uuid`, `url_encode`, `url_decode`
- **`testing`**: `describe`, `test`, `skip`, `expect(val)` (`.to_be`, `.to_equal`, `.to_contain`, `.to_be_truthy`, `.to_be_falsy`, `.to_be_ghost`, `.to_be_gt`, `.to_be_lt`, `.to_throw`)
- **`collections`**: `unique`, `flatten`, `chunk`, `zip`, `group_by`, `sort_by`, `count_by`, `freq`, `merge`, `pick`, `omit`, `from_entries`
