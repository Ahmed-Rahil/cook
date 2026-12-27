use crate::bytecode::{Chunk, STANDALONE_MAGIC};
use crate::checker::check_program;
use crate::diagnostic::{supports_color, Diagnostic};
use crate::formatter::format_source;
use crate::pkg;
use crate::span::SourceFile;
use crate::stdlib::testing;
use crate::stdlib::BUILTIN_GLOBALS;
use crate::vm::VM;
use std::fs;
use std::io::{self, BufRead, IsTerminal, Write};
use std::path::{Path, PathBuf};

pub const VERSION: &str = env!("CARGO_PKG_VERSION");

const BANNER: &str = r#"
   ██████╗ ██████╗  ██████╗ ██╗  ██╗
  ██╔════╝██╔═══██╗██╔═══██╗██║ ██╔╝
  ██║     ██║   ██║██║   ██║█████╔╝
  ██║     ██║   ██║██║   ██║██╔═██╗
  ╚██████╗╚██████╔╝╚██████╔╝██║  ██╗
   ╚═════╝ ╚═════╝  ╚═════╝ ╚═╝  ╚═╝
"#;

pub fn run_cli(args: Vec<String>) -> i32 {
    let color = supports_color();
    if args.is_empty() {
        return run_repl(color);
    }

    let mut strict = false;
    let mut rest = Vec::new();
    let mut parsing_flags = true;
    for a in args {
        if parsing_flags && a == "--strict" {
            strict = true;
        } else {
            if parsing_flags && !a.starts_with('-') {
                parsing_flags = false;
            }
            rest.push(a);
        }
    }

    if rest.is_empty() {
        return run_repl(color);
    }

    match rest[0].as_str() {
        "-h" | "--help" | "help" => {
            print_help();
            0
        }
        "-V" | "--version" | "version" => {
            println!("cook {VERSION} (standalone Rust bytecode VM, zero dependencies)");
            0
        }
        "repl" => run_repl(color),
        "run" => {
            if rest.len() < 2 {
                eprintln!("cooked: missing file for `cook run` — try `cook run main.cook`");
                return 1;
            }
            run_file(&rest[1], &rest[2..], strict, color)
        }
        "eval" | "-e" => {
            if rest.len() < 2 {
                eprintln!("cooked: missing code for `cook eval` — try `cook -e \"yap('yo')\"`");
                return 1;
            }
            run_eval(&rest[1], strict, color)
        }
        "init" => {
            let name = rest.get(1).map(|s| s.as_str()).unwrap_or("my-cook-app");
            let dir = if rest.len() >= 2 {
                PathBuf::from(name)
            } else {
                std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
            };
            let pkg_name = Path::new(name)
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("my-cook-app");
            match pkg::init_project(&dir, pkg_name) {
                Ok(()) => {
                    println!("ate and left no crumbs! initialized `{pkg_name}` in {}", dir.display());
                    println!("  next steps:");
                    if rest.len() >= 2 {
                        println!("    cd {name}");
                    }
                    println!("    cook run src/main.cook");
                    println!("    cook test");
                    0
                }
                Err(e) => {
                    eprintln!("cooked: init failed: {e}");
                    1
                }
            }
        }
        "build" => cmd_build(&rest[1..], color),
        "check" => cmd_check(&rest[1..], color),
        "fmt" => cmd_fmt(&rest[1..], color),
        "test" => cmd_test(&rest[1..], color),
        "dis" => cmd_dis(&rest[1..], color),
        "add" => {
            if rest.len() < 2 {
                eprintln!("cooked: missing package spec — try `cook add <path-or-git-url>`");
                return 1;
            }
            let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
            match pkg::add_package(&cwd, &rest[1]) {
                Ok((name, spec)) => {
                    println!("yoinked `{name}` ({spec}) into cook_modules/");
                    0
                }
                Err(e) => {
                    eprintln!("cooked: add failed: {e}");
                    1
                }
            }
        }
        "install" => {
            let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
            match pkg::install_all(&cwd) {
                Ok(list) => {
                    println!("installed {} package(s): {}", list.len(), list.join(", "));
                    0
                }
                Err(e) => {
                    eprintln!("cooked: install failed: {e}");
                    1
                }
            }
        }
        "remove" => {
            if rest.len() < 2 {
                eprintln!("cooked: missing package name — try `cook remove <name>`");
                return 1;
            }
            let cwd = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
            match pkg::remove_package(&cwd, &rest[1]) {
                Ok(()) => {
                    println!("dropped `{}` from cook.toml and cook_modules/", rest[1]);
                    0
                }
                Err(e) => {
                    eprintln!("cooked: remove failed: {e}");
                    1
                }
            }
        }
        "doc" => {
            cmd_doc(rest.get(1).map(|s| s.as_str()));
            0
        }
        path => {
            if Path::new(path).exists() || path.ends_with(".cook") || path.ends_with(".cooked") {
                run_file(path, &rest[1..], strict, color)
            } else {
                eprintln!("cooked: unknown command or missing file `{path}`");
                eprintln!("  try: cook --help");
                1
            }
        }
    }
}

fn print_help() {
    println!(
        "{BANNER}  cook v{VERSION} — the standalone Gen-Z programming language\n\
\n\
USAGE:\n\
    cook                        Launch interactive REPL (the Kitchen)\n\
    cook <file.cook> [args...]  Run a .cook script or .cooked bytecode\n\
    cook run <file> [args...]   Run a .cook script explicitly\n\
    cook -e | eval \"<code>\"     Evaluate inline cook code\n\
    cook init [name]            Scaffold a new cook project\n\
    cook build <file> [flags]   Compile to standalone executable (-o <out>, --bytecode)\n\
    cook check <path>           Static semantic check & gradual type lint\n\
    cook fmt [--check] <path>   Auto-format .cook source files\n\
    cook test [path]            Discover and run *.test.cook files\n\
    cook add <path|git-url>     Install a package into cook_modules/\n\
    cook install                Install dependencies from cook.toml\n\
    cook remove <name>          Remove a dependency\n\
    cook dis <file.cook>        Disassemble VM bytecode\n\
    cook doc [topic]            Quick reference docs (keywords, stdlib, cli)\n\
    cook --strict <file>        Fail on static checker errors & warnings\n\
    cook -V | --version         Show version\n\
    cook -h | --help            Show this help message\n"
    );
}

fn print_diag(d: &Diagnostic, src: Option<&SourceFile>, color: bool) {
    eprint!("{}", d.render(src, color));
}

fn run_file(path: &str, script_args: &[String], strict: bool, color: bool) -> i32 {
    if path.ends_with(".cooked") {
        let bytes = match fs::read(path) {
            Ok(b) => b,
            Err(e) => {
                eprintln!("cooked: cannot read `{path}`: {e}");
                return 1;
            }
        };
        let chunk = match Chunk::decode(&bytes) {
            Ok(c) => c,
            Err(e) => {
                eprintln!("cooked: bad bytecode `{path}`: {e}");
                return 1;
            }
        };
        let mut vm = VM::new();
        vm.script_args = script_args.to_vec();
        if let Some(parent) = Path::new(path).parent() {
            if !parent.as_os_str().is_empty() {
                vm.set_base_dir(parent);
            }
        }
        return match vm.run_chunk(chunk) {
            Ok(_) => 0,
            Err(d) => {
                print_diag(&d, None, color);
                1
            }
        };
    }

    let src = match fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("cooked: cannot read `{path}`: {e}");
            return 1;
        }
    };
    let (source, program, chunk) = match crate::compile_source(path, &src) {
        Ok(r) => r,
        Err(d) => {
            print_diag(&d, Some(&SourceFile::new(path, &src)), color);
            return 1;
        }
    };
    if strict {
        let check = check_program(&source, &program, BUILTIN_GLOBALS);
        let mut failed = false;
        for w in &check.warnings {
            print_diag(w, Some(&source), color);
            failed = true;
        }
        for e in &check.errors {
            print_diag(e, Some(&source), color);
            failed = true;
        }
        if failed {
            return 1;
        }
    }

    let mut vm = VM::new();
    vm.set_source(source.clone());
    vm.strict = strict;
    vm.script_args = script_args.to_vec();
    if let Some(parent) = Path::new(path).canonicalize().ok().and_then(|p| p.parent().map(|d| d.to_path_buf())) {
        vm.set_base_dir(parent);
    } else if let Some(parent) = Path::new(path).parent() {
        if !parent.as_os_str().is_empty() {
            vm.set_base_dir(parent);
        }
    }
    match vm.run_chunk(chunk) {
        Ok(_) => 0,
        Err(d) => {
            print_diag(&d, Some(&source), color);
            1
        }
    }
}

fn run_eval(code: &str, strict: bool, color: bool) -> i32 {
    let (source, program, chunk) = match crate::compile_source("<eval>", code) {
        Ok(r) => r,
        Err(d) => {
            print_diag(&d, Some(&SourceFile::new("<eval>", code)), color);
            return 1;
        }
    };
    if strict {
        let check = check_program(&source, &program, BUILTIN_GLOBALS);
        if !check.errors.is_empty() || !check.warnings.is_empty() {
            for d in check.errors.iter().chain(check.warnings.iter()) {
                print_diag(d, Some(&source), color);
            }
            return 1;
        }
    }
    let mut vm = VM::new();
    vm.set_source(source.clone());
    match vm.run_chunk(chunk) {
        Ok(_) => 0,
        Err(d) => {
            print_diag(&d, Some(&source), color);
            1
        }
    }
}

fn cmd_build(args: &[String], color: bool) -> i32 {
    if args.is_empty() {
        eprintln!("cooked: missing source file — try `cook build main.cook -o my-app`");
        return 1;
    }
    let input = &args[0];
    let mut output: Option<String> = None;
    let mut bytecode_only = false;
    let mut i = 1;
    while i < args.len() {
        match args[i].as_str() {
            "-o" | "--out" => {
                if let Some(o) = args.get(i + 1) {
                    output = Some(o.clone());
                    i += 1;
                }
            }
            "--bytecode" => bytecode_only = true,
            _ => {}
        }
        i += 1;
    }

    let src = match fs::read_to_string(input) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("cooked: cannot read `{input}`: {e}");
            return 1;
        }
    };
    let (_source, _program, chunk) = match crate::compile_source(input, &src) {
        Ok(r) => r,
        Err(d) => {
            print_diag(&d, Some(&SourceFile::new(input, &src)), color);
            return 1;
        }
    };
    let payload = chunk.encode();
    let stem = Path::new(input)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("app");

    if bytecode_only {
        let out_path = output.unwrap_or_else(|| format!("{stem}.cooked"));
        if let Err(e) = fs::write(&out_path, &payload) {
            eprintln!("cooked: failed to write `{out_path}`: {e}");
            return 1;
        }
        println!("compiled bytecode -> {out_path} ({} bytes)", payload.len());
        return 0;
    }

    let out_path = output.unwrap_or_else(|| {
        if cfg!(target_os = "windows") {
            format!("{stem}.exe")
        } else {
            stem.to_string()
        }
    });
    let exe_path = match std::env::current_exe() {
        Ok(p) => p,
        Err(e) => {
            eprintln!("cooked: cannot locate cook runtime binary: {e}");
            return 1;
        }
    };
    let mut bin = match fs::read(&exe_path) {
        Ok(b) => b,
        Err(e) => {
            eprintln!("cooked: cannot read cook runtime binary: {e}");
            return 1;
        }
    };
    bin.extend_from_slice(&payload);
    bin.extend_from_slice(&(payload.len() as u64).to_le_bytes());
    bin.extend_from_slice(STANDALONE_MAGIC);

    if let Err(e) = fs::write(&out_path, &bin) {
        eprintln!("cooked: failed to write `{out_path}`: {e}");
        return 1;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if let Ok(meta) = fs::metadata(&out_path) {
            let mut perms = meta.permissions();
            perms.set_mode(perms.mode() | 0o111);
            let _ = fs::set_permissions(&out_path, perms);
        }
    }
    println!(
        "served standalone binary -> {out_path} ({:.2} MB, bytecode {} bytes)",
        bin.len() as f64 / (1024.0 * 1024.0),
        payload.len()
    );
    0
}

fn collect_cook_files(target: &Path, suffix: &str, out: &mut Vec<PathBuf>) {
    if target.is_file() {
        if target.to_string_lossy().ends_with(suffix) {
            out.push(target.to_path_buf());
        }
        return;
    }
    if let Ok(entries) = fs::read_dir(target) {
        let mut paths: Vec<PathBuf> = entries.filter_map(|e| e.ok().map(|x| x.path())).collect();
        paths.sort();
        for p in paths {
            let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
            if name == "cook_modules" || name == ".git" || name == "target" {
                continue;
            }
            if p.is_dir() {
                collect_cook_files(&p, suffix, out);
            } else if name.ends_with(suffix) {
                out.push(p);
            }
        }
    }
}

fn cmd_check(args: &[String], color: bool) -> i32 {
    let target = args.first().map(|s| s.as_str()).unwrap_or(".");
    let mut files = Vec::new();
    collect_cook_files(Path::new(target), ".cook", &mut files);
    if files.is_empty() {
        println!("no .cook files found at `{target}`");
        return 0;
    }
    let mut total_errors = 0;
    let mut total_warnings = 0;
    for file in &files {
        let display = file.display().to_string();
        let src = match fs::read_to_string(file) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("cooked: cannot read `{display}`: {e}");
                total_errors += 1;
                continue;
            }
        };
        let source = SourceFile::new(&display, &src);
        let tokens = match crate::lexer::tokenize(&source) {
            Ok(t) => t,
            Err(d) => {
                print_diag(&d, Some(&source), color);
                total_errors += 1;
                continue;
            }
        };
        let program = match crate::parser::parse(&source, tokens) {
            Ok(p) => p,
            Err(d) => {
                print_diag(&d, Some(&source), color);
                total_errors += 1;
                continue;
            }
        };
        let res = check_program(&source, &program, BUILTIN_GLOBALS);
        for w in &res.warnings {
            print_diag(w, Some(&source), color);
            total_warnings += 1;
        }
        for e in &res.errors {
            print_diag(e, Some(&source), color);
            total_errors += 1;
        }
    }
    if total_errors == 0 && total_warnings == 0 {
        println!("checked {} file(s) — zero L's, pure aura", files.len());
        0
    } else if total_errors == 0 {
        println!("checked {} file(s): 0 errors, {total_warnings} warning(s)", files.len());
        0
    } else {
        eprintln!("checked {} file(s): {total_errors} error(s), {total_warnings} warning(s)", files.len());
        1
    }
}

fn cmd_fmt(args: &[String], color: bool) -> i32 {
    let check_only = args.iter().any(|a| a == "--check");
    let target = args.iter().find(|a| !a.starts_with('-')).map(|s| s.as_str()).unwrap_or(".");
    let mut files = Vec::new();
    collect_cook_files(Path::new(target), ".cook", &mut files);
    if files.is_empty() {
        println!("no .cook files found at `{target}`");
        return 0;
    }
    let mut unformatted = 0;
    for file in &files {
        let display = file.display().to_string();
        let src = match fs::read_to_string(file) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("cooked: cannot read `{display}`: {e}");
                return 1;
            }
        };
        let source = SourceFile::new(&display, &src);
        let tokens = match crate::lexer::tokenize(&source) {
            Ok(t) => t,
            Err(d) => {
                print_diag(&d, Some(&source), color);
                return 1;
            }
        };
        let program = match crate::parser::parse(&source, tokens) {
            Ok(p) => p,
            Err(d) => {
                print_diag(&d, Some(&source), color);
                return 1;
            }
        };
        let formatted = format_source(&source, &program);
        if formatted != src {
            if check_only {
                println!("needs plating: {display}");
                unformatted += 1;
            } else if let Err(e) = fs::write(file, formatted) {
                eprintln!("cooked: failed to write `{display}`: {e}");
                return 1;
            } else {
                println!("plated: {display}");
            }
        }
    }
    if check_only && unformatted > 0 {
        eprintln!("{unformatted} file(s) need formatting — run `cook fmt`");
        1
    } else {
        0
    }
}

fn cmd_test(args: &[String], color: bool) -> i32 {
    let target = args.first().map(|s| s.as_str()).unwrap_or(".");
    let mut files = Vec::new();
    collect_cook_files(Path::new(target), ".test.cook", &mut files);
    if files.is_empty() {
        println!("no *.test.cook files found at `{target}`");
        return 0;
    }
    let (green, red, yellow, reset) = if color {
        ("\x1b[1;32m", "\x1b[1;31m", "\x1b[1;33m", "\x1b[0m")
    } else {
        ("", "", "", "")
    };

    let mut passed = 0usize;
    let mut failed = 0usize;
    let mut skipped = 0usize;

    for file in &files {
        let display = file.display().to_string();
        let src = match fs::read_to_string(file) {
            Ok(s) => s,
            Err(e) => {
                eprintln!("cooked: cannot read `{display}`: {e}");
                failed += 1;
                continue;
            }
        };
        testing::reset_results();
        let (source, _program, chunk) = match crate::compile_source(&display, &src) {
            Ok(r) => r,
            Err(d) => {
                print_diag(&d, Some(&SourceFile::new(&display, &src)), color);
                failed += 1;
                continue;
            }
        };
        let mut vm = VM::new();
        vm.set_source(source.clone());
        if let Some(parent) = file.canonicalize().ok().and_then(|p| p.parent().map(|d| d.to_path_buf())) {
            vm.set_base_dir(parent);
        }
        println!("\n{display}");
        match vm.run_chunk(chunk) {
            Ok(_) => {
                let entries = testing::take_results();
                if entries.is_empty() {
                    println!("  {green}PASS{reset} (top-level assertions passed)");
                    passed += 1;
                } else {
                    for e in entries {
                        if e.skipped {
                            println!("  {yellow}SKIP{reset} {} ({})", e.name, e.message.unwrap_or_default());
                            skipped += 1;
                        } else if e.passed {
                            println!("  {green}PASS{reset} {} ({:.2}ms)", e.name, e.ms);
                            passed += 1;
                        } else {
                            println!("  {red}FAIL{reset} {} ({:.2}ms)", e.name, e.ms);
                            if let Some(msg) = e.message {
                                println!("       {msg}");
                            }
                            failed += 1;
                        }
                    }
                }
            }
            Err(d) => {
                print_diag(&d, Some(&source), color);
                failed += 1;
            }
        }
    }

    println!("\nresults: {passed} passed, {failed} failed, {skipped} skipped");
    if failed == 0 {
        println!("{green}no cap, all tests ate!{reset}");
        0
    } else {
        println!("{red}cooked: {failed} test(s) took an L.{reset}");
        1
    }
}

fn cmd_dis(args: &[String], color: bool) -> i32 {
    let Some(path) = args.first() else {
        eprintln!("cooked: missing file — try `cook dis main.cook`");
        return 1;
    };
    let src = match fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("cooked: cannot read `{path}`: {e}");
            return 1;
        }
    };
    match crate::compile_source(path, &src) {
        Ok((_s, _p, chunk)) => {
            print!("{}", chunk.disassemble());
            0
        }
        Err(d) => {
            print_diag(&d, Some(&SourceFile::new(path, &src)), color);
            1
        }
    }
}

fn cmd_doc(topic: Option<&str>) {
    match topic.unwrap_or("all") {
        "keywords" => {
            println!("cook v{VERSION} — keywords\n");
            println!("  lowkey x = 1      mutable variable        deadass X = 1     constant");
            println!("  nocap / cap       true / false            ghost             null");
            println!("  cook f(a) {{}}      function                yeet val          return");
            println!("  fr cond {{}}        if                      nah fr / nah      else if / else");
            println!("  clock x {{ era }}   match                   whatever          default arm");
            println!("  spin x in xs {{}}   for loop                grind cond {{}}     while loop");
            println!("  dip / skip        break / continue        crashout err      throw");
            println!("  risk/flop/periodt try/catch/finally       blueprint B {{}}    class (me = self)");
            println!("  yoink / drop      import / export         chill / holup     async / await");
            println!("  aint / and / or   ! / && / ||             is / isnt         == / !=");
        }
        "stdlib" => {
            println!("cook v{VERSION} — standard library modules (use `yoink \"name\"`)\n");
            println!("  fs           read, write, append, exists, rm, mkdir, ls, copy, rename, size");
            println!("  path         join, dirname, basename, stem, ext, is_abs, normalize");
            println!("  json         parse, stringify, pretty");
            println!("  http         get, post, put, delete, request, serve(port, handler)");
            println!("  math         PI, E, TAU, abs, floor, ceil, round, sqrt, pow, trig, rand");
            println!("  time         now, now_ms, now_ns, iso, sleep, measure, format_duration");
            println!("  env          get, set, remove, has, all");
            println!("  os           platform, arch, args, cwd, chdir, home, exec, exit, pid, cpus");
            println!("  regex        is_match, find, find_all, replace, replace_all, split, captures");
            println!("  crypto       sha256, hmac_sha256, fnv1a, base64_*, hex_*, uuid, url_*");
            println!("  testing      describe, test, skip, expect");
            println!("  collections  unique, flatten, chunk, zip, group_by, sort_by, merge, pick, omit");
        }
        "cli" => {
            println!("cook v{VERSION} — CLI commands & flags\n");
            println!("  cook                         launch interactive REPL (the Kitchen)");
            println!("  cook <file.cook> [args...]   run a .cook script or .cooked bytecode");
            println!("  cook run <file> [args...]    run a .cook script explicitly");
            println!("  cook -e | eval \"<code>\"      evaluate inline cook code");
            println!("  cook init [name]             scaffold a new cook project");
            println!("  cook build <file> [flags]    compile standalone binary (-o <out>, --bytecode)");
            println!("  cook check [path]            static semantic check & gradual type lint");
            println!("  cook fmt [--check] [path]    auto-format .cook source files");
            println!("  cook test [path]             discover and run *.test.cook files");
            println!("  cook add <path|git-url>      install a package into cook_modules/");
            println!("  cook install                 install dependencies from cook.toml");
            println!("  cook remove <name>           remove a dependency");
            println!("  cook dis <file.cook>         disassemble VM bytecode");
            println!("  cook doc [topic]             quick reference (keywords, stdlib, cli)");
            println!("  cook --strict <cmd|file>     fail on static checker errors & warnings");
            println!("  cook -V | --version          show version");
            println!("  cook -h | --help             show help message");
        }
        _ => {
            cmd_doc(Some("keywords"));
            println!();
            cmd_doc(Some("stdlib"));
            println!();
            cmd_doc(Some("cli"));
        }
    }
}

fn run_repl(color: bool) -> i32 {
    let (cyan, dim, reset) = if color {
        ("\x1b[1;36m", "\x1b[2m", "\x1b[0m")
    } else {
        ("", "", "")
    };
    let stdin = io::stdin();
    let is_tty = stdin.is_terminal();
    if is_tty {
        println!("{cyan}{BANNER}{reset}  cook v{VERSION} — the Kitchen REPL {dim}(type :help or :quit){reset}\n");
    }

    let mut vm = VM::new();
    let mut buffer = String::new();
    let mut brace_depth: i32 = 0;

    loop {
        if is_tty {
            let prompt = if buffer.is_empty() { "cook> " } else { " ...> " };
            print!("{cyan}{prompt}{reset}");
            let _ = io::stdout().flush();
        }

        let mut line = String::new();
        match stdin.lock().read_line(&mut line) {
            Ok(0) => {
                if is_tty {
                    println!();
                }
                break;
            }
            Ok(_) => {}
            Err(e) => {
                eprintln!("cooked: stdin error: {e}");
                break;
            }
        }

        let trimmed = line.trim();
        if buffer.is_empty() {
            match trimmed {
                ":quit" | ":exit" | ":q" => {
                    println!("peace out");
                    break;
                }
                ":help" | ":h" => {
                    println!("  :help        show REPL commands");
                    println!("  :env         list user globals");
                    println!("  :clear       reset REPL environment");
                    println!("  :dis <code>  disassemble bytecode for snippet");
                    println!("  :quit        exit REPL");
                    continue;
                }
                ":env" => {
                    for (name, val, is_const) in &vm.globals {
                        if !BUILTIN_GLOBALS.contains(&name.as_str()) {
                            let kw = if *is_const { "deadass" } else { "lowkey" };
                            println!("  {kw} {name} = {}", val.repr_str());
                        }
                    }
                    continue;
                }
                ":clear" => {
                    vm = VM::new();
                    println!("kitchen wiped clean.");
                    continue;
                }
                _ if trimmed.starts_with(":dis ") => {
                    let snippet = &trimmed[5..];
                    match crate::compile_source("<repl>", snippet) {
                        Ok((_s, _p, chunk)) => print!("{}", chunk.disassemble()),
                        Err(d) => print_diag(&d, Some(&SourceFile::new("<repl>", snippet)), color),
                    }
                    continue;
                }
                "" => continue,
                _ => {}
            }
        }

        for ch in line.chars() {
            match ch {
                '{' | '(' | '[' => brace_depth += 1,
                '}' | ')' | ']' => brace_depth -= 1,
                _ => {}
            }
        }
        buffer.push_str(&line);
        if brace_depth > 0 {
            continue;
        }
        brace_depth = 0;

        let code = std::mem::take(&mut buffer);
        let source = SourceFile::new("<repl>", &code);
        match crate::compile_source("<repl>", &code) {
            Ok((_s, _p, chunk)) => {
                vm.set_source(source.clone());
                match vm.run_chunk(chunk) {
                    Ok(val) => {
                        if !matches!(val, crate::value::Value::Ghost) {
                            println!("{dim}=> {}{reset}", val.repr_str());
                        }
                    }
                    Err(d) => print_diag(&d, Some(&source), color),
                }
            }
            Err(d) => print_diag(&d, Some(&source), color),
        }
    }
    0
}
