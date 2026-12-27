pub mod collections;
pub mod crypto;
pub mod env_os;
pub mod fs;
pub mod http;
pub mod json;
pub mod math;
pub mod path;
pub mod regex_mod;
pub mod testing;
pub mod time;

#[cfg(not(target_arch = "wasm32"))]
use crate::bytecode::Chunk;
use crate::value::{map_get, map_set, ChannelHandle, SendValue, TaskHandle, Value};
use crate::vm::VM;
#[cfg(not(target_arch = "wasm32"))]
use std::io::{self, BufRead, Write};
use std::rc::Rc;
#[cfg(not(target_arch = "wasm32"))]
use std::time::Duration;

pub const BUILTIN_GLOBALS: &[&str] = &[
    "yap", "spill", "listen", "bet", "assert", "type_of", "len", "str", "int", "float", "bool",
    "range", "keys", "values", "entries", "push", "pop", "shift", "slice", "join", "split",
    "sort", "reverse", "map", "filter", "reduce", "each", "find", "some", "every", "contains",
    "clone", "exit", "spawn", "sleep", "channel", "panic", "Error", "repr", "format",
];

pub fn get_builtin_module(name: &str) -> Option<Value> {
    match name {
        "fs" => Some(fs::build_module()),
        "path" => Some(path::build_module()),
        "json" => Some(json::build_module()),
        "http" => Some(http::build_module()),
        "math" => Some(math::build_module()),
        "time" => Some(time::build_module()),
        "env" => Some(env_os::build_env_module()),
        "os" => Some(env_os::build_os_module()),
        "regex" => Some(regex_mod::build_module()),
        "crypto" => Some(crypto::build_module()),
        "testing" => Some(testing::build_module()),
        "collections" => Some(collections::build_module()),
        _ => None,
    }
}

pub fn register_all(vm: &mut VM) {
    // I/O
    vm.define_global(
        "yap",
        Value::new_native("yap", |vm, args| {
            let line = args.iter().map(|v| v.display_str()).collect::<Vec<_>>().join(" ");
            vm.emit_print(&line, true);
            Ok(Value::Ghost)
        }),
        true,
    );
    vm.define_global(
        "spill",
        Value::new_native("spill", |vm, args| {
            let line = args.iter().map(|v| v.display_str()).collect::<Vec<_>>().join(" ");
            vm.emit_print(&line, false);
            Ok(Value::Ghost)
        }),
        true,
    );
    vm.define_global(
        "listen",
        Value::new_native("listen", |vm, args| {
            #[cfg(target_arch = "wasm32")]
            {
                let _ = (vm, args);
                Err("listen() (stdin) is unavailable in the browser WASM sandbox".to_string())
            }
            #[cfg(not(target_arch = "wasm32"))]
            {
                if let Some(prompt) = args.first() {
                    vm.emit_print(&prompt.display_str(), false);
                    let _ = io::stdout().flush();
                }
                let mut line = String::new();
                io::stdin()
                    .lock()
                    .read_line(&mut line)
                    .map_err(|e| format!("listen failed: {e}"))?;
                Ok(Value::Str(line.trim_end_matches(&['\r', '\n'][..]).to_string()))
            }
        }),
        true,
    );

    // Assertions & errors
    let assert_impl = Value::new_native("bet", |_vm, args| {
        let cond = args.first().map(|v| v.is_truthy()).unwrap_or(false);
        if !cond {
            let msg = args
                .get(1)
                .map(|v| v.display_str())
                .unwrap_or_else(|| "assertion failed — math ain't mathing".to_string());
            return Err(msg);
        }
        Ok(Value::Bool(true))
    });
    vm.define_global("bet", assert_impl.clone(), true);
    vm.define_global("assert", assert_impl, true);
    vm.define_global(
        "panic",
        Value::new_native("panic", |_vm, args| {
            let msg = args
                .first()
                .map(|v| v.display_str())
                .unwrap_or_else(|| "we are completely cooked".to_string());
            Err(msg)
        }),
        true,
    );
    vm.define_global(
        "Error",
        Value::new_native("Error", |vm, args| {
            let message = args.first().map(|v| v.display_str()).unwrap_or_default();
            let kind = args
                .get(1)
                .map(|v| v.display_str())
                .unwrap_or_else(|| "CrashoutError".to_string());
            Ok(Value::Error {
                message,
                kind,
                stack: vm.format_stack(),
            })
        }),
        true,
    );

    // Type & conversion helpers
    vm.define_global(
        "type_of",
        Value::new_native("type_of", |_vm, args| {
            let t = args.first().map(|v| v.type_name()).unwrap_or("ghost");
            Ok(Value::Str(t.to_string()))
        }),
        true,
    );
    vm.define_global(
        "len",
        Value::new_native("len", |_vm, args| match args.first() {
            Some(Value::Str(s)) => Ok(Value::Int(s.chars().count() as i64)),
            Some(Value::List(l)) => Ok(Value::Int(l.borrow().len() as i64)),
            Some(Value::Map(m)) => Ok(Value::Int(m.borrow().len() as i64)),
            Some(Value::Range { start, end, inclusive }) => {
                let n = if *inclusive { (end - start + 1).max(0) } else { (end - start).max(0) };
                Ok(Value::Int(n))
            }
            Some(other) => Err(format!("len: cannot take length of `{}`", other.type_name())),
            None => Err("len: missing argument".to_string()),
        }),
        true,
    );
    vm.define_global(
        "str",
        Value::new_native("str", |_vm, args| {
            Ok(Value::Str(args.first().map(|v| v.display_str()).unwrap_or_default()))
        }),
        true,
    );
    vm.define_global(
        "repr",
        Value::new_native("repr", |_vm, args| {
            Ok(Value::Str(args.first().map(|v| v.repr_str()).unwrap_or_else(|| "ghost".to_string())))
        }),
        true,
    );
    vm.define_global(
        "int",
        Value::new_native("int", |_vm, args| match args.first() {
            Some(Value::Int(i)) => Ok(Value::Int(*i)),
            Some(Value::Float(f)) => Ok(Value::Int(*f as i64)),
            Some(Value::Bool(b)) => Ok(Value::Int(if *b { 1 } else { 0 })),
            Some(Value::Str(s)) => s
                .trim()
                .parse::<i64>()
                .or_else(|_| s.trim().parse::<f64>().map(|f| f as i64))
                .map(Value::Int)
                .map_err(|_| format!("int: cannot parse {s:?} as int")),
            Some(other) => Err(format!("int: cannot convert `{}` to int", other.type_name())),
            None => Ok(Value::Int(0)),
        }),
        true,
    );
    vm.define_global(
        "float",
        Value::new_native("float", |_vm, args| match args.first() {
            Some(Value::Int(i)) => Ok(Value::Float(*i as f64)),
            Some(Value::Float(f)) => Ok(Value::Float(*f)),
            Some(Value::Bool(b)) => Ok(Value::Float(if *b { 1.0 } else { 0.0 })),
            Some(Value::Str(s)) => s
                .trim()
                .parse::<f64>()
                .map(Value::Float)
                .map_err(|_| format!("float: cannot parse {s:?} as float")),
            Some(other) => Err(format!("float: cannot convert `{}` to float", other.type_name())),
            None => Ok(Value::Float(0.0)),
        }),
        true,
    );
    vm.define_global(
        "bool",
        Value::new_native("bool", |_vm, args| {
            Ok(Value::Bool(args.first().map(|v| v.is_truthy()).unwrap_or(false)))
        }),
        true,
    );
    vm.define_global(
        "range",
        Value::new_native("range", |_vm, args| {
            let (start, end, step) = match args.len() {
                1 => (0, as_int(&args[0], "range")?, 1),
                2 => (as_int(&args[0], "range")?, as_int(&args[1], "range")?, 1),
                3 => (
                    as_int(&args[0], "range")?,
                    as_int(&args[1], "range")?,
                    as_int(&args[2], "range")?,
                ),
                _ => return Err("range: expected 1..3 arguments".to_string()),
            };
            if step == 0 {
                return Err("range: step cannot be 0".to_string());
            }
            let mut out = Vec::new();
            let mut cur = start;
            if step > 0 {
                while cur < end {
                    if out.len() > 1_000_000 {
                        return Err("range: too huge (> 1M items)".to_string());
                    }
                    out.push(Value::Int(cur));
                    cur += step;
                }
            } else {
                while cur > end {
                    if out.len() > 1_000_000 {
                        return Err("range: too huge (> 1M items)".to_string());
                    }
                    out.push(Value::Int(cur));
                    cur += step;
                }
            }
            Ok(Value::new_list(out))
        }),
        true,
    );
    vm.define_global(
        "format",
        Value::new_native("format", |_vm, args| {
            let mut template = args.first().map(|v| v.display_str()).unwrap_or_default();
            for val in args.iter().skip(1) {
                if let Some(pos) = template.find("{}") {
                    template.replace_range(pos..pos + 2, &val.display_str());
                }
            }
            Ok(Value::Str(template))
        }),
        true,
    );
    vm.define_global(
        "clone",
        Value::new_native("clone", |_vm, args| {
            Ok(args.first().map(|v| v.deep_clone()).unwrap_or(Value::Ghost))
        }),
        true,
    );

    // Collection globals
    vm.define_global("keys", Value::new_native("keys", |vm, args| {
        let obj = args.into_iter().next().ok_or("keys: missing map")?;
        call_builtin_method(vm, &obj, "keys", vec![])
    }), true);
    vm.define_global("values", Value::new_native("values", |vm, args| {
        let obj = args.into_iter().next().ok_or("values: missing map")?;
        call_builtin_method(vm, &obj, "values", vec![])
    }), true);
    vm.define_global("entries", Value::new_native("entries", |vm, args| {
        let obj = args.into_iter().next().ok_or("entries: missing map")?;
        call_builtin_method(vm, &obj, "entries", vec![])
    }), true);
    vm.define_global("push", Value::new_native("push", |vm, mut args| {
        if args.len() < 2 { return Err("push: expected (list, value)".to_string()); }
        let obj = args.remove(0);
        call_builtin_method(vm, &obj, "push", args)
    }), true);
    vm.define_global("pop", Value::new_native("pop", |vm, args| {
        let obj = args.into_iter().next().ok_or("pop: missing list")?;
        call_builtin_method(vm, &obj, "pop", vec![])
    }), true);
    vm.define_global("shift", Value::new_native("shift", |vm, args| {
        let obj = args.into_iter().next().ok_or("shift: missing list")?;
        call_builtin_method(vm, &obj, "shift", vec![])
    }), true);
    vm.define_global("slice", Value::new_native("slice", |vm, mut args| {
        if args.is_empty() { return Err("slice: missing target".to_string()); }
        let obj = args.remove(0);
        call_builtin_method(vm, &obj, "slice", args)
    }), true);
    vm.define_global("join", Value::new_native("join", |vm, mut args| {
        if args.is_empty() { return Err("join: missing list".to_string()); }
        let obj = args.remove(0);
        call_builtin_method(vm, &obj, "join", args)
    }), true);
    vm.define_global("split", Value::new_native("split", |vm, mut args| {
        if args.is_empty() { return Err("split: missing string".to_string()); }
        let obj = args.remove(0);
        call_builtin_method(vm, &obj, "split", args)
    }), true);
    vm.define_global("sort", Value::new_native("sort", |vm, mut args| {
        if args.is_empty() { return Err("sort: missing list".to_string()); }
        let obj = args.remove(0);
        call_builtin_method(vm, &obj, "sort", args)
    }), true);
    vm.define_global("reverse", Value::new_native("reverse", |vm, args| {
        let obj = args.into_iter().next().ok_or("reverse: missing target")?;
        call_builtin_method(vm, &obj, "reverse", vec![])
    }), true);
    vm.define_global("map", Value::new_native("map", |vm, mut args| {
        if args.len() < 2 { return Err("map: expected (list, fn)".to_string()); }
        let obj = args.remove(0);
        call_builtin_method(vm, &obj, "map", args)
    }), true);
    vm.define_global("filter", Value::new_native("filter", |vm, mut args| {
        if args.len() < 2 { return Err("filter: expected (list, fn)".to_string()); }
        let obj = args.remove(0);
        call_builtin_method(vm, &obj, "filter", args)
    }), true);
    vm.define_global("reduce", Value::new_native("reduce", |vm, mut args| {
        if args.len() < 2 { return Err("reduce: expected (list, fn, init?)".to_string()); }
        let obj = args.remove(0);
        call_builtin_method(vm, &obj, "reduce", args)
    }), true);
    vm.define_global("each", Value::new_native("each", |vm, mut args| {
        if args.len() < 2 { return Err("each: expected (list, fn)".to_string()); }
        let obj = args.remove(0);
        call_builtin_method(vm, &obj, "each", args)
    }), true);
    vm.define_global("find", Value::new_native("find", |vm, mut args| {
        if args.len() < 2 { return Err("find: expected (list, fn)".to_string()); }
        let obj = args.remove(0);
        call_builtin_method(vm, &obj, "find", args)
    }), true);
    vm.define_global("some", Value::new_native("some", |vm, mut args| {
        if args.len() < 2 { return Err("some: expected (list, fn)".to_string()); }
        let obj = args.remove(0);
        call_builtin_method(vm, &obj, "some", args)
    }), true);
    vm.define_global("every", Value::new_native("every", |vm, mut args| {
        if args.len() < 2 { return Err("every: expected (list, fn)".to_string()); }
        let obj = args.remove(0);
        call_builtin_method(vm, &obj, "every", args)
    }), true);
    vm.define_global("contains", Value::new_native("contains", |vm, mut args| {
        if args.len() < 2 { return Err("contains: expected (container, item)".to_string()); }
        let obj = args.remove(0);
        call_builtin_method(vm, &obj, "contains", args)
    }), true);

    // Concurrency & process
    vm.define_global(
        "sleep",
        Value::new_native("sleep", |_vm, args| {
            #[cfg(target_arch = "wasm32")]
            {
                let _ = args;
                Err("sleep() is disabled in the browser WASM sandbox (blocking the UI thread is disallowed)".to_string())
            }
            #[cfg(not(target_arch = "wasm32"))]
            {
                let ms = args.first().and_then(|v| v.as_f64()).unwrap_or(0.0).max(0.0);
                std::thread::sleep(Duration::from_secs_f64(ms / 1000.0));
                Ok(Value::Ghost)
            }
        }),
        true,
    );
    vm.define_global(
        "channel",
        Value::new_native("channel", |_vm, _args| {
            Ok(Value::Channel(ChannelHandle::new()))
        }),
        true,
    );
    vm.define_global(
        "spawn",
        Value::new_native("spawn", |vm, mut args| {
            if args.is_empty() {
                return Err("spawn: expected a function to run".to_string());
            }
            let func = args.remove(0);
            // If zero-upvalue bytecode closure AND all args are sendable, run on a real OS thread (native only)!
            #[cfg(not(target_arch = "wasm32"))]
            if let Value::Closure(ref c) = func {
                if c.proto.upvalues.is_empty() && !chunk_uses_user_globals(&c.proto.chunk) {
                    let mut send_args = Vec::with_capacity(args.len());
                    let mut all_sendable = true;
                    for a in &args {
                        match SendValue::from_value(a) {
                            Ok(sv) => send_args.push(sv),
                            Err(_) => {
                                all_sendable = false;
                                break;
                            }
                        }
                    }
                    if all_sendable {
                        let proto_bytes = c.proto.chunk.encode();
                        let proto = (*c.proto).clone();
                        let base_dir = vm.base_dir.clone();
                        let handle = std::thread::spawn(move || {
                            let mut child_vm = VM::new();
                            child_vm.set_base_dir(base_dir);
                            let decoded_chunk = Chunk::decode(&proto_bytes)?;
                            let mut child_proto = proto;
                            child_proto.chunk = decoded_chunk;
                            let child_closure = Value::Closure(Rc::new(crate::value::Closure {
                                proto: Rc::new(child_proto),
                                upvalues: Vec::new(),
                            }));
                            let real_args = send_args.into_iter().map(|s| s.into_value()).collect();
                            let result = child_vm.call_value(child_closure, real_args)?;
                            SendValue::from_value(&result)
                        });
                        return Ok(Value::Task(Rc::new(TaskHandle::from_handle(handle))));
                    }
                }
            }
            // Fallback for closures with captured upvalues/channels/non-sendable state (and single-threaded WASM sandbox):
            let res = vm.call_value(func, args);
            Ok(Value::Task(Rc::new(TaskHandle::from_resolved(res))))
        }),
        true,
    );
    vm.define_global(
        "exit",
        Value::new_native("exit", |_vm, args| {
            let code = args.first().and_then(|v| match v { Value::Int(i) => Some(*i as i32), _ => None }).unwrap_or(0);
            #[cfg(target_arch = "wasm32")]
            {
                Err(format!("sandbox exited with status {code}"))
            }
            #[cfg(not(target_arch = "wasm32"))]
            {
                std::process::exit(code);
            }
        }),
        true,
    );
}

#[cfg(not(target_arch = "wasm32"))]
fn chunk_uses_user_globals(chunk: &Chunk) -> bool {
    use crate::bytecode::{byte_to_op, Constant, OpCode};
    let mut ip = 0;
    while ip < chunk.code.len() {
        let Some(op) = byte_to_op(chunk.code[ip]) else { break };
        ip += 1;
        match op {
            OpCode::GetGlobal | OpCode::SetGlobal => {
                if ip + 2 <= chunk.code.len() {
                    let idx = chunk.read_u16(ip) as usize;
                    if let Some(Constant::Str(name)) = chunk.constants.get(idx) {
                        if !BUILTIN_GLOBALS.contains(&name.as_str()) {
                            return true;
                        }
                    }
                    ip += 2;
                }
            }
            OpCode::DefineGlobal => ip += 3,
            OpCode::Constant
            | OpCode::GetLocal
            | OpCode::SetLocal
            | OpCode::GetUpvalue
            | OpCode::SetUpvalue
            | OpCode::Call
            | OpCode::BuildList
            | OpCode::BuildMap
            | OpCode::ConcatStr
            | OpCode::GetProp
            | OpCode::GetPropOpt
            | OpCode::SetProp
            | OpCode::ImportModule
            | OpCode::ExportValue => ip += 2,
            OpCode::CallMethod | OpCode::CallMethodOpt => ip += 4,
            OpCode::MakeRange => ip += 1,
            OpCode::Jump
            | OpCode::JumpIfFalse
            | OpCode::JumpIfTrue
            | OpCode::JumpIfGhost
            | OpCode::JumpIfFalsePeek
            | OpCode::JumpIfTruePeek => ip += 4,
            OpCode::PushHandler => ip += 8,
            OpCode::Closure => {
                if ip + 2 <= chunk.code.len() {
                    let fn_idx = chunk.read_u16(ip) as usize;
                    ip += 2;
                    if let Some(Constant::Fn(f)) = chunk.constants.get(fn_idx) {
                        ip += f.upvalues.len() * 3;
                        if chunk_uses_user_globals(&f.chunk) {
                            return true;
                        }
                    }
                }
            }
            OpCode::BuildBlueprint => ip += 7,
            _ => {}
        }
    }
    false
}

fn as_int(v: &Value, ctx: &str) -> Result<i64, String> {
    match v {
        Value::Int(i) => Ok(*i),
        Value::Float(f) => Ok(*f as i64),
        other => Err(format!("{ctx}: expected int, got {}", other.type_name())),
    }
}

pub fn call_builtin_method(vm: &mut VM, obj: &Value, name: &str, args: Vec<Value>) -> Result<Value, String> {
    match obj {
        Value::Str(s) => call_str_method(s, name, args),
        Value::List(l) => call_list_method(vm, l, name, args),
        Value::Map(m) => call_map_method(m, name, args),
        Value::Int(i) => call_num_method(*i as f64, true, name, args),
        Value::Float(f) => call_num_method(*f, false, name, args),
        Value::Task(t) => match name {
            "await" => t.join(),
            "is_done" => Ok(Value::Bool(t.is_done())),
            _ => Err(format!("task has no method `{name}`")),
        },
        Value::Channel(ch) => match name {
            "send" => {
                let val = args.first().cloned().unwrap_or(Value::Ghost);
                let sv = SendValue::from_value(&val)?;
                ch.send(sv)?;
                Ok(Value::Bool(true))
            }
            "recv" => Ok(ch.recv()?.into_value()),
            "try_recv" => Ok(ch.try_recv().map(|s| s.into_value()).unwrap_or(Value::Ghost)),
            "close" => {
                ch.close();
                Ok(Value::Bool(true))
            }
            _ => Err(format!("channel has no method `{name}`")),
        },
        Value::Error { message, kind, stack } => match name {
            "message" => Ok(Value::Str(message.clone())),
            "kind" => Ok(Value::Str(kind.clone())),
            "stack" => Ok(Value::new_list(stack.iter().cloned().map(Value::Str).collect())),
            "to_str" => Ok(Value::Str(format!("{kind}: {message}"))),
            _ => Err(format!("error has no method `{name}`")),
        },
        other => Err(format!("type `{}` has no method `{name}`", other.type_name())),
    }
}

fn call_str_method(s: &str, name: &str, args: Vec<Value>) -> Result<Value, String> {
    match name {
        "len" => Ok(Value::Int(s.chars().count() as i64)),
        "upper" => Ok(Value::Str(s.to_uppercase())),
        "lower" => Ok(Value::Str(s.to_lowercase())),
        "trim" => Ok(Value::Str(s.trim().to_string())),
        "trim_start" => Ok(Value::Str(s.trim_start().to_string())),
        "trim_end" => Ok(Value::Str(s.trim_end().to_string())),
        "is_empty" => Ok(Value::Bool(s.is_empty())),
        "split" => {
            let sep = args.first().map(|v| v.display_str()).unwrap_or_else(|| " ".to_string());
            let parts = if sep.is_empty() {
                s.chars().map(|c| Value::Str(c.to_string())).collect()
            } else {
                s.split(&sep).map(|p| Value::Str(p.to_string())).collect()
            };
            Ok(Value::new_list(parts))
        }
        "lines" => Ok(Value::new_list(s.lines().map(|l| Value::Str(l.to_string())).collect())),
        "words" => Ok(Value::new_list(s.split_whitespace().map(|w| Value::Str(w.to_string())).collect())),
        "chars" => Ok(Value::new_list(s.chars().map(|c| Value::Str(c.to_string())).collect())),
        "replace" => {
            let from = args.first().map(|v| v.display_str()).ok_or("str.replace: missing pattern")?;
            let to = args.get(1).map(|v| v.display_str()).unwrap_or_default();
            Ok(Value::Str(s.replacen(&from, &to, 1)))
        }
        "replace_all" => {
            let from = args.first().map(|v| v.display_str()).ok_or("str.replace_all: missing pattern")?;
            let to = args.get(1).map(|v| v.display_str()).unwrap_or_default();
            Ok(Value::Str(s.replace(&from, &to)))
        }
        "contains" => {
            let sub = args.first().map(|v| v.display_str()).ok_or("str.contains: missing substr")?;
            Ok(Value::Bool(s.contains(&sub)))
        }
        "starts_with" => {
            let pre = args.first().map(|v| v.display_str()).ok_or("str.starts_with: missing prefix")?;
            Ok(Value::Bool(s.starts_with(&pre)))
        }
        "ends_with" => {
            let suf = args.first().map(|v| v.display_str()).ok_or("str.ends_with: missing suffix")?;
            Ok(Value::Bool(s.ends_with(&suf)))
        }
        "index_of" => {
            let sub = args.first().map(|v| v.display_str()).ok_or("str.index_of: missing substr")?;
            Ok(Value::Int(s.find(&sub).map(|b| s[..b].chars().count() as i64).unwrap_or(-1)))
        }
        "slice" => {
            let chars: Vec<char> = s.chars().collect();
            let len = chars.len() as i64;
            let mut start = args.first().and_then(|v| v.as_f64()).unwrap_or(0.0) as i64;
            let mut end = args.get(1).and_then(|v| v.as_f64()).map(|x| x as i64).unwrap_or(len);
            if start < 0 { start = (len + start).max(0); }
            if end < 0 { end = (len + end).max(0); }
            let start = (start as usize).min(chars.len());
            let end = (end as usize).min(chars.len()).max(start);
            Ok(Value::Str(chars[start..end].iter().collect()))
        }
        "repeat" => {
            let n = args.first().and_then(|v| v.as_f64()).unwrap_or(1.0).max(0.0) as usize;
            Ok(Value::Str(s.repeat(n.min(100_000))))
        }
        "pad_start" => {
            let target = args.first().and_then(|v| v.as_f64()).unwrap_or(0.0) as usize;
            let fill = args.get(1).map(|v| v.display_str()).unwrap_or_else(|| " ".to_string());
            let cur = s.chars().count();
            if cur >= target || fill.is_empty() {
                return Ok(Value::Str(s.to_string()));
            }
            let pad: String = fill.chars().cycle().take(target - cur).collect();
            Ok(Value::Str(format!("{pad}{s}")))
        }
        "pad_end" => {
            let target = args.first().and_then(|v| v.as_f64()).unwrap_or(0.0) as usize;
            let fill = args.get(1).map(|v| v.display_str()).unwrap_or_else(|| " ".to_string());
            let cur = s.chars().count();
            if cur >= target || fill.is_empty() {
                return Ok(Value::Str(s.to_string()));
            }
            let pad: String = fill.chars().cycle().take(target - cur).collect();
            Ok(Value::Str(format!("{s}{pad}")))
        }
        "reverse" => Ok(Value::Str(s.chars().rev().collect())),
        "to_int" => s.trim().parse::<i64>().map(Value::Int).map_err(|_| format!("str.to_int: invalid int {s:?}")),
        "to_float" => s.trim().parse::<f64>().map(Value::Float).map_err(|_| format!("str.to_float: invalid float {s:?}")),
        _ => Err(format!("str has no method `{name}`")),
    }
}

fn call_list_method(
    vm: &mut VM,
    list: &std::rc::Rc<std::cell::RefCell<Vec<Value>>>,
    name: &str,
    args: Vec<Value>,
) -> Result<Value, String> {
    match name {
        "len" => Ok(Value::Int(list.borrow().len() as i64)),
        "is_empty" => Ok(Value::Bool(list.borrow().is_empty())),
        "push" => {
            let mut b = list.borrow_mut();
            for v in args {
                b.push(v);
            }
            Ok(Value::Int(b.len() as i64))
        }
        "pop" => Ok(list.borrow_mut().pop().unwrap_or(Value::Ghost)),
        "shift" => {
            let mut b = list.borrow_mut();
            if b.is_empty() { Ok(Value::Ghost) } else { Ok(b.remove(0)) }
        }
        "unshift" => {
            let mut b = list.borrow_mut();
            for v in args.into_iter().rev() {
                b.insert(0, v);
            }
            Ok(Value::Int(b.len() as i64))
        }
        "insert" => {
            let idx = args.first().and_then(|v| v.as_f64()).ok_or("list.insert: missing index")? as usize;
            let val = args.get(1).cloned().unwrap_or(Value::Ghost);
            let mut b = list.borrow_mut();
            let pos = idx.min(b.len());
            b.insert(pos, val);
            Ok(Value::Int(b.len() as i64))
        }
        "remove" => {
            let idx = args.first().and_then(|v| v.as_f64()).ok_or("list.remove: missing index")? as isize;
            let mut b = list.borrow_mut();
            let actual = if idx < 0 { b.len() as isize + idx } else { idx };
            if actual < 0 || actual as usize >= b.len() {
                return Err(format!("list.remove: index {idx} out of bounds"));
            }
            Ok(b.remove(actual as usize))
        }
        "clear" => {
            list.borrow_mut().clear();
            Ok(Value::Ghost)
        }
        "first" => Ok(list.borrow().first().cloned().unwrap_or(Value::Ghost)),
        "last" => Ok(list.borrow().last().cloned().unwrap_or(Value::Ghost)),
        "clone" => Ok(Value::new_list(list.borrow().clone())),
        "concat" => {
            let mut out = list.borrow().clone();
            for a in args {
                if let Value::List(other) = a {
                    out.extend(other.borrow().iter().cloned());
                } else {
                    out.push(a);
                }
            }
            Ok(Value::new_list(out))
        }
        "flat" => {
            let mut out = Vec::new();
            for item in list.borrow().iter() {
                if let Value::List(inner) = item {
                    out.extend(inner.borrow().iter().cloned());
                } else {
                    out.push(item.clone());
                }
            }
            Ok(Value::new_list(out))
        }
        "unique" => {
            let mut out: Vec<Value> = Vec::new();
            for item in list.borrow().iter() {
                if !out.iter().any(|x| x.equals(item)) {
                    out.push(item.clone());
                }
            }
            Ok(Value::new_list(out))
        }
        "slice" => {
            let b = list.borrow();
            let len = b.len() as i64;
            let mut start = args.first().and_then(|v| v.as_f64()).unwrap_or(0.0) as i64;
            let mut end = args.get(1).and_then(|v| v.as_f64()).map(|x| x as i64).unwrap_or(len);
            if start < 0 { start = (len + start).max(0); }
            if end < 0 { end = (len + end).max(0); }
            let start = (start as usize).min(b.len());
            let end = (end as usize).min(b.len()).max(start);
            Ok(Value::new_list(b[start..end].to_vec()))
        }
        "join" => {
            let sep = args.first().map(|v| v.display_str()).unwrap_or_else(|| ",".to_string());
            let joined = list.borrow().iter().map(|v| v.display_str()).collect::<Vec<_>>().join(&sep);
            Ok(Value::Str(joined))
        }
        "reverse" => {
            let mut out = list.borrow().clone();
            out.reverse();
            Ok(Value::new_list(out))
        }
        "contains" => {
            let target = args.first().cloned().unwrap_or(Value::Ghost);
            Ok(Value::Bool(list.borrow().iter().any(|x| x.equals(&target))))
        }
        "index_of" => {
            let target = args.first().cloned().unwrap_or(Value::Ghost);
            let idx = list.borrow().iter().position(|x| x.equals(&target)).map(|i| i as i64).unwrap_or(-1);
            Ok(Value::Int(idx))
        }
        "sort" => {
            let mut out = list.borrow().clone();
            if let Some(cmp_fn) = args.first().cloned() {
                // Insertion sort supporting custom VM comparator returning <0, 0, >0
                for i in 1..out.len() {
                    let mut j = i;
                    while j > 0 {
                        let cmp = vm.call_value(cmp_fn.clone(), vec![out[j - 1].clone(), out[j].clone()])?;
                        if cmp.as_f64().unwrap_or(0.0) > 0.0 {
                            out.swap(j - 1, j);
                            j -= 1;
                        } else {
                            break;
                        }
                    }
                }
            } else {
                out.sort_by(|a, b| match (a.as_f64(), b.as_f64()) {
                    (Some(x), Some(y)) => x.partial_cmp(&y).unwrap_or(std::cmp::Ordering::Equal),
                    _ => a.display_str().cmp(&b.display_str()),
                });
            }
            Ok(Value::new_list(out))
        }
        "map" => {
            let func = args.first().cloned().ok_or("list.map: missing callback")?;
            let items = list.borrow().clone();
            let mut out = Vec::with_capacity(items.len());
            for (i, item) in items.into_iter().enumerate() {
                let res = call_cb_1_or_2(vm, func.clone(), item, i)?;
                out.push(res);
            }
            Ok(Value::new_list(out))
        }
        "filter" => {
            let func = args.first().cloned().ok_or("list.filter: missing callback")?;
            let items = list.borrow().clone();
            let mut out = Vec::new();
            for (i, item) in items.into_iter().enumerate() {
                if call_cb_1_or_2(vm, func.clone(), item.clone(), i)?.is_truthy() {
                    out.push(item);
                }
            }
            Ok(Value::new_list(out))
        }
        "each" => {
            let func = args.first().cloned().ok_or("list.each: missing callback")?;
            let items = list.borrow().clone();
            for (i, item) in items.into_iter().enumerate() {
                call_cb_1_or_2(vm, func.clone(), item, i)?;
            }
            Ok(Value::Ghost)
        }
        "reduce" => {
            let func = args.first().cloned().ok_or("list.reduce: missing callback")?;
            let items = list.borrow().clone();
            let (mut acc, start) = if let Some(init) = args.get(1) {
                (init.clone(), 0)
            } else if !items.is_empty() {
                (items[0].clone(), 1)
            } else {
                return Err("list.reduce: empty list with no initial value".to_string());
            };
            for item in items.into_iter().skip(start) {
                acc = vm.call_value(func.clone(), vec![acc, item])?;
            }
            Ok(acc)
        }
        "find" => {
            let func = args.first().cloned().ok_or("list.find: missing callback")?;
            let items = list.borrow().clone();
            for (i, item) in items.into_iter().enumerate() {
                if call_cb_1_or_2(vm, func.clone(), item.clone(), i)?.is_truthy() {
                    return Ok(item);
                }
            }
            Ok(Value::Ghost)
        }
        "find_index" => {
            let func = args.first().cloned().ok_or("list.find_index: missing callback")?;
            let items = list.borrow().clone();
            for (i, item) in items.into_iter().enumerate() {
                if call_cb_1_or_2(vm, func.clone(), item, i)?.is_truthy() {
                    return Ok(Value::Int(i as i64));
                }
            }
            Ok(Value::Int(-1))
        }
        "some" => {
            let func = args.first().cloned().ok_or("list.some: missing callback")?;
            let items = list.borrow().clone();
            for (i, item) in items.into_iter().enumerate() {
                if call_cb_1_or_2(vm, func.clone(), item, i)?.is_truthy() {
                    return Ok(Value::Bool(true));
                }
            }
            Ok(Value::Bool(false))
        }
        "every" => {
            let func = args.first().cloned().ok_or("list.every: missing callback")?;
            let items = list.borrow().clone();
            for (i, item) in items.into_iter().enumerate() {
                if !call_cb_1_or_2(vm, func.clone(), item, i)?.is_truthy() {
                    return Ok(Value::Bool(false));
                }
            }
            Ok(Value::Bool(true))
        }
        _ => Err(format!("list has no method `{name}`")),
    }
}

fn call_cb_1_or_2(vm: &mut VM, func: Value, item: Value, idx: usize) -> Result<Value, String> {
    if let Value::Closure(ref c) = func {
        if c.proto.arity >= 2 {
            return vm.call_value(func, vec![item, Value::Int(idx as i64)]);
        }
    }
    vm.call_value(func, vec![item])
}

fn call_map_method(
    map: &std::rc::Rc<std::cell::RefCell<Vec<(String, Value)>>>,
    name: &str,
    args: Vec<Value>,
) -> Result<Value, String> {
    match name {
        "len" => Ok(Value::Int(map.borrow().len() as i64)),
        "is_empty" => Ok(Value::Bool(map.borrow().is_empty())),
        "keys" => Ok(Value::new_list(map.borrow().iter().map(|(k, _)| Value::Str(k.clone())).collect())),
        "values" => Ok(Value::new_list(map.borrow().iter().map(|(_, v)| v.clone()).collect())),
        "entries" => Ok(Value::new_list(
            map.borrow()
                .iter()
                .map(|(k, v)| Value::new_list(vec![Value::Str(k.clone()), v.clone()]))
                .collect(),
        )),
        "has" => {
            let key = args.first().map(|v| v.display_str()).ok_or("map.has: missing key")?;
            Ok(Value::Bool(map.borrow().iter().any(|(k, _)| k == &key)))
        }
        "get" => {
            let key = args.first().map(|v| v.display_str()).ok_or("map.get: missing key")?;
            let default = args.get(1).cloned().unwrap_or(Value::Ghost);
            Ok(map_get(&map.borrow(), &key).unwrap_or(default))
        }
        "set" => {
            let key = args.first().map(|v| v.display_str()).ok_or("map.set: missing key")?;
            let val = args.get(1).cloned().unwrap_or(Value::Ghost);
            map_set(&mut map.borrow_mut(), key, val.clone());
            Ok(val)
        }
        "remove" => {
            let key = args.first().map(|v| v.display_str()).ok_or("map.remove: missing key")?;
            let mut b = map.borrow_mut();
            if let Some(pos) = b.iter().position(|(k, _)| k == &key) {
                Ok(b.remove(pos).1)
            } else {
                Ok(Value::Ghost)
            }
        }
        "clear" => {
            map.borrow_mut().clear();
            Ok(Value::Ghost)
        }
        "merge" => {
            let mut out = map.borrow().clone();
            for a in args {
                if let Value::Map(other) = a {
                    for (k, v) in other.borrow().iter() {
                        map_set(&mut out, k.clone(), v.clone());
                    }
                }
            }
            Ok(Value::new_map(out))
        }
        "clone" => Ok(Value::new_map(map.borrow().clone())),
        _ => Err(format!("map has no method `{name}`")),
    }
}

fn call_num_method(n: f64, is_int: bool, name: &str, args: Vec<Value>) -> Result<Value, String> {
    match name {
        "abs" => Ok(if is_int { Value::Int((n as i64).abs()) } else { Value::Float(n.abs()) }),
        "round" => Ok(Value::Int(n.round() as i64)),
        "floor" => Ok(Value::Int(n.floor() as i64)),
        "ceil" => Ok(Value::Int(n.ceil() as i64)),
        "sqrt" => Ok(Value::Float(n.sqrt())),
        "pow" => {
            let exp = args.first().and_then(|v| v.as_f64()).ok_or("num.pow: missing exponent")?;
            Ok(Value::Float(n.powf(exp)))
        }
        "clamp" => {
            let lo = args.first().and_then(|v| v.as_f64()).ok_or("num.clamp: missing min")?;
            let hi = args.get(1).and_then(|v| v.as_f64()).ok_or("num.clamp: missing max")?;
            let r = n.max(lo).min(hi);
            Ok(if is_int && r.fract() == 0.0 { Value::Int(r as i64) } else { Value::Float(r) })
        }
        "to_str" => Ok(Value::Str(if is_int { (n as i64).to_string() } else { n.to_string() })),
        "to_int" => Ok(Value::Int(n as i64)),
        "to_float" => Ok(Value::Float(n)),
        _ => Err(format!("{} has no method `{name}`", if is_int { "int" } else { "float" })),
    }
}
