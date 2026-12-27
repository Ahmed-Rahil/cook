//! Zero-dependency WebAssembly ABI for running the real `cook` compiler & bytecode VM
//! inside a true WASM linear-memory sandbox (no `eval`, no `new Function`, no JS transpiler).

use crate::checker::check_program;
use crate::formatter::format_source;
use crate::lexer::tokenize;
use crate::parser::parse;
use crate::span::SourceFile;
use crate::stdlib::json::stringify_json;
use crate::stdlib::BUILTIN_GLOBALS;
use crate::value::Value;
use crate::vm::VM;
use std::alloc::{alloc, dealloc, Layout};
use std::cell::RefCell;
use std::slice;

/// Sandbox execution budget: stops infinite loops (`grind nocap {}`) cleanly.
pub const SANDBOX_MAX_STEPS: u64 = 10_000_000;

#[link(wasm_import_module = "env")]
extern "C" {
    fn cook_host_now_ms() -> f64;
    fn cook_host_random_bytes(ptr: *mut u8, len: usize);
}

pub fn now_ms() -> f64 {
    unsafe { cook_host_now_ms() }
}

pub fn random_bytes(buf: &mut [u8]) {
    unsafe { cook_host_random_bytes(buf.as_mut_ptr(), buf.len()) }
}

thread_local! {
    static LAST_RESPONSE: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

fn pack_response(bytes: Vec<u8>) -> u64 {
    LAST_RESPONSE.with(|slot| {
        let mut guard = slot.borrow_mut();
        *guard = bytes;
        let ptr = guard.as_ptr() as u32 as u64;
        let len = guard.len() as u32 as u64;
        (ptr << 32) | len
    })
}

fn json_response(entries: Vec<(&str, Value)>) -> u64 {
    let map = Value::new_map(
        entries
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect(),
    );
    let text = stringify_json(&map, false).unwrap_or_else(|e| {
        format!(r#"{{"ok":false,"output":"","error":{:?}}}"#, e)
    });
    pack_response(text.into_bytes())
}

unsafe fn read_utf8(ptr: *const u8, len: usize) -> String {
    if ptr.is_null() || len == 0 {
        return String::new();
    }
    let bytes = slice::from_raw_parts(ptr, len);
    String::from_utf8_lossy(bytes).into_owned()
}

#[no_mangle]
pub extern "C" fn cook_alloc(len: usize) -> *mut u8 {
    if len == 0 {
        return std::ptr::null_mut();
    }
    let layout = match Layout::from_size_align(len, 1) {
        Ok(l) => l,
        Err(_) => return std::ptr::null_mut(),
    };
    unsafe { alloc(layout) }
}

#[no_mangle]
pub extern "C" fn cook_dealloc(ptr: *mut u8, len: usize) {
    if ptr.is_null() || len == 0 {
        return;
    }
    if let Ok(layout) = Layout::from_size_align(len, 1) {
        unsafe { dealloc(ptr, layout) };
    }
}

#[no_mangle]
pub extern "C" fn cook_version() -> u64 {
    pack_response(env!("CARGO_PKG_VERSION").as_bytes().to_vec())
}

/// Compile and execute `cook` source inside the real Rust VM sandbox.
#[no_mangle]
pub extern "C" fn cook_eval(ptr: *const u8, len: usize) -> u64 {
    let src = unsafe { read_utf8(ptr, len) };
    let t0 = now_ms();
    let sf = SourceFile::new("playground.cook", &src);

    let (_source, _program, chunk) = match crate::compile_source("playground.cook", &src) {
        Ok(r) => r,
        Err(diag) => {
            let dt = (now_ms() - t0).max(0.0);
            return json_response(vec![
                ("ok", Value::Bool(false)),
                ("output", Value::Str(String::new())),
                ("error", Value::Str(diag.render(Some(&sf), false))),
                ("time_ms", Value::Float(dt)),
                ("bytecode_bytes", Value::Int(0)),
            ]);
        }
    };

    let bytecode_bytes = chunk.code.len() as i64;
    let mut vm = VM::new();
    vm.set_source(sf.clone());
    vm.output_capture = Some(Vec::new());
    vm.max_steps = Some(SANDBOX_MAX_STEPS);

    let result = vm.run_chunk(chunk);
    let captured = vm.output_capture.take().unwrap_or_default().join("");
    let dt = (now_ms() - t0).max(0.0);

    match result {
        Ok(_) => json_response(vec![
            ("ok", Value::Bool(true)),
            ("output", Value::Str(captured)),
            ("error", Value::Str(String::new())),
            ("time_ms", Value::Float(dt)),
            ("bytecode_bytes", Value::Int(bytecode_bytes)),
        ]),
        Err(diag) => json_response(vec![
            ("ok", Value::Bool(false)),
            ("output", Value::Str(captured)),
            ("error", Value::Str(diag.render(Some(&sf), false))),
            ("time_ms", Value::Float(dt)),
            ("bytecode_bytes", Value::Int(bytecode_bytes)),
        ]),
    }
}

/// Compile and return the real VM bytecode disassembly (`cook dis`).
#[no_mangle]
pub extern "C" fn cook_dis(ptr: *const u8, len: usize) -> u64 {
    let src = unsafe { read_utf8(ptr, len) };
    let t0 = now_ms();
    let sf = SourceFile::new("playground.cook", &src);

    match crate::compile_source("playground.cook", &src) {
        Ok((_s, _p, chunk)) => {
            let dt = (now_ms() - t0).max(0.0);
            let dis = chunk.disassemble();
            json_response(vec![
                ("ok", Value::Bool(true)),
                ("output", Value::Str(dis)),
                ("error", Value::Str(String::new())),
                ("time_ms", Value::Float(dt)),
                ("bytecode_bytes", Value::Int(chunk.code.len() as i64)),
            ])
        }
        Err(diag) => {
            let dt = (now_ms() - t0).max(0.0);
            json_response(vec![
                ("ok", Value::Bool(false)),
                ("output", Value::Str(String::new())),
                ("error", Value::Str(diag.render(Some(&sf), false))),
                ("time_ms", Value::Float(dt)),
                ("bytecode_bytes", Value::Int(0)),
            ])
        }
    }
}

/// Format `cook` source using the real AST formatter (`cook fmt`).
#[no_mangle]
pub extern "C" fn cook_fmt(ptr: *const u8, len: usize) -> u64 {
    let src = unsafe { read_utf8(ptr, len) };
    let t0 = now_ms();
    let sf = SourceFile::new("playground.cook", &src);
    let tokens = match tokenize(&sf) {
        Ok(t) => t,
        Err(d) => {
            return json_response(vec![
                ("ok", Value::Bool(false)),
                ("output", Value::Str(String::new())),
                ("error", Value::Str(d.render(Some(&sf), false))),
                ("time_ms", Value::Float((now_ms() - t0).max(0.0))),
            ]);
        }
    };
    let program = match parse(&sf, tokens) {
        Ok(p) => p,
        Err(d) => {
            return json_response(vec![
                ("ok", Value::Bool(false)),
                ("output", Value::Str(String::new())),
                ("error", Value::Str(d.render(Some(&sf), false))),
                ("time_ms", Value::Float((now_ms() - t0).max(0.0))),
            ]);
        }
    };
    let formatted = format_source(&sf, &program);
    json_response(vec![
        ("ok", Value::Bool(true)),
        ("output", Value::Str(formatted)),
        ("error", Value::Str(String::new())),
        ("time_ms", Value::Float((now_ms() - t0).max(0.0))),
    ])
}

/// Run the real static semantic checker & gradual type linter (`cook check`).
#[no_mangle]
pub extern "C" fn cook_check(ptr: *const u8, len: usize) -> u64 {
    let src = unsafe { read_utf8(ptr, len) };
    let t0 = now_ms();
    let sf = SourceFile::new("playground.cook", &src);
    let tokens = match tokenize(&sf) {
        Ok(t) => t,
        Err(d) => {
            return json_response(vec![
                ("ok", Value::Bool(false)),
                ("output", Value::Str(String::new())),
                ("error", Value::Str(d.render(Some(&sf), false))),
                ("time_ms", Value::Float((now_ms() - t0).max(0.0))),
            ]);
        }
    };
    let program = match parse(&sf, tokens) {
        Ok(p) => p,
        Err(d) => {
            return json_response(vec![
                ("ok", Value::Bool(false)),
                ("output", Value::Str(String::new())),
                ("error", Value::Str(d.render(Some(&sf), false))),
                ("time_ms", Value::Float((now_ms() - t0).max(0.0))),
            ]);
        }
    };
    let res = check_program(&sf, &program, BUILTIN_GLOBALS);
    let mut text = String::new();
    for w in &res.warnings {
        text.push_str(&w.render(Some(&sf), false));
    }
    for e in &res.errors {
        text.push_str(&e.render(Some(&sf), false));
    }
    let ok = res.errors.is_empty();
    if res.errors.is_empty() && res.warnings.is_empty() {
        text = "checked playground.cook — zero L's, pure aura\n".to_string();
    } else if res.errors.is_empty() {
        text.push_str(&format!("\nchecked playground.cook: 0 errors, {} warning(s)\n", res.warnings.len()));
    } else {
        text.push_str(&format!("\nchecked playground.cook: {} error(s), {} warning(s)\n", res.errors.len(), res.warnings.len()));
    }
    json_response(vec![
        ("ok", Value::Bool(ok)),
        ("output", Value::Str(if ok { text.clone() } else { String::new() })),
        ("error", Value::Str(if ok { String::new() } else { text })),
        ("time_ms", Value::Float((now_ms() - t0).max(0.0))),
    ])
}
