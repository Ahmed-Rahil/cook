use crate::bytecode::{byte_to_op, Chunk, Constant, OpCode};
use crate::diagnostic::{suggest_similar, Diagnostic};
use crate::span::{SourceFile, Span};
use crate::value::{
    map_get, map_set, Blueprint, Closure, Instance, TaskHandle, UpvalueObj, Value,
};
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::io::Write;
#[cfg(not(target_arch = "wasm32"))]
use std::path::Path;
use std::path::PathBuf;
use std::rc::Rc;

const MAX_FRAMES: usize = 512;
#[cfg(target_arch = "wasm32")]
const MAX_RANGE_LEN: i64 = 500_000;
#[cfg(not(target_arch = "wasm32"))]
const MAX_RANGE_LEN: i64 = 10_000_000;
#[cfg(target_arch = "wasm32")]
const MAX_REPEAT_LEN: usize = 1_000_000;
#[cfg(not(target_arch = "wasm32"))]
const MAX_REPEAT_LEN: usize = 100_000_000;
#[cfg(target_arch = "wasm32")]
const MAX_LIST_REPEAT_LEN: usize = 100_000;
#[cfg(not(target_arch = "wasm32"))]
const MAX_LIST_REPEAT_LEN: usize = 10_000_000;
#[cfg(target_arch = "wasm32")]
const MAX_CAPTURE_BYTES: usize = 256 * 1024;
const NO_HANDLER_IP: u32 = 0xFFFF_FFFF;

enum FrameCode {
    TopLevel(Rc<Chunk>),
    Closure(Rc<Closure>),
}

impl FrameCode {
    fn chunk(&self) -> &Chunk {
        match self {
            FrameCode::TopLevel(c) => c,
            FrameCode::Closure(cl) => &cl.proto.chunk,
        }
    }

    fn upvalue(&self, idx: usize) -> Option<Rc<RefCell<UpvalueObj>>> {
        match self {
            FrameCode::TopLevel(_) => None,
            FrameCode::Closure(cl) => cl.upvalues.get(idx).cloned(),
        }
    }
}

struct CallFrame {
    code: FrameCode,
    ip: usize,
    base: usize,
    source_name: String,
}

impl CallFrame {
    fn chunk(&self) -> &Chunk {
        self.code.chunk()
    }

    fn current_line(&self) -> usize {
        let ip = self.ip.saturating_sub(1);
        self.chunk().line_at(ip)
    }

    fn name(&self) -> &str {
        &self.chunk().name
    }
}

#[derive(Debug, Clone)]
struct ExceptionHandler {
    frame_idx: usize,
    stack_height: usize,
    catch_ip: Option<usize>,
    finally_ip: Option<usize>,
}

struct VmError {
    code: &'static str,
    value: Value,
    diagnostic: Diagnostic,
}

enum UnwindOutcome {
    Handled,
    Uncaught(VmError),
}

enum InvokeResult {
    /// Pushed a new CallFrame onto `self.frames`; caller loop should continue running.
    PushedFrame,
    /// Produced a value synchronously (native fn, async task, blueprint init, etc.).
    Value(Value),
}

pub struct VM {
    pub globals: Vec<(String, Value, bool)>,
    pub output_capture: Option<Vec<String>>,
    pub base_dir: PathBuf,
    pub strict: bool,
    pub module_cache: HashMap<String, Value>,
    pub active_imports: HashSet<String>,
    pub exports: Vec<(String, Value)>,
    pub script_args: Vec<String>,
    pub max_steps: Option<u64>,

    global_index: HashMap<String, usize>,
    frames: Vec<CallFrame>,
    stack: Vec<Value>,
    open_upvalues: Vec<Rc<RefCell<UpvalueObj>>>,
    handlers: Vec<ExceptionHandler>,
    pending_error: Option<Value>,
    source_file: Option<SourceFile>,
    steps: u64,
}

impl Default for VM {
    fn default() -> Self {
        Self::new()
    }
}

impl VM {
    pub fn new() -> Self {
        #[cfg(target_arch = "wasm32")]
        let base_dir = PathBuf::from(".");
        #[cfg(not(target_arch = "wasm32"))]
        let base_dir = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        let mut vm = Self {
            globals: Vec::new(),
            output_capture: None,
            base_dir,
            strict: false,
            module_cache: HashMap::new(),
            active_imports: HashSet::new(),
            exports: Vec::new(),
            script_args: Vec::new(),
            max_steps: None,
            global_index: HashMap::new(),
            frames: Vec::new(),
            stack: Vec::with_capacity(256),
            open_upvalues: Vec::new(),
            handlers: Vec::new(),
            pending_error: None,
            source_file: None,
            steps: 0,
        };
        crate::stdlib::register_all(&mut vm);
        vm
    }

    pub fn set_source(&mut self, source: SourceFile) {
        self.source_file = Some(source);
    }

    pub fn set_base_dir(&mut self, dir: impl Into<PathBuf>) {
        self.base_dir = dir.into();
    }

    pub fn define_global(&mut self, name: impl Into<String>, value: Value, is_const: bool) {
        let name = name.into();
        if let Some(idx) = self.find_global_idx(&name) {
            self.globals[idx].1 = value;
            self.globals[idx].2 = is_const;
        } else {
            let idx = self.globals.len();
            self.global_index.insert(name.clone(), idx);
            self.globals.push((name, value, is_const));
        }
    }

    pub fn get_global(&self, name: &str) -> Option<Value> {
        self.find_global_idx(name).map(|i| self.globals[i].1.clone())
    }

    pub fn global_names(&self) -> Vec<String> {
        self.globals.iter().map(|(k, _, _)| k.clone()).collect()
    }

    pub fn emit_print(&mut self, text: &str, newline: bool) {
        if let Some(ref mut buf) = self.output_capture {
            #[cfg(target_arch = "wasm32")]
            {
                let cur_len: usize = buf.iter().map(|s| s.len()).sum();
                if cur_len >= MAX_CAPTURE_BYTES {
                    return;
                }
                let addition = if newline {
                    format!("{text}\n")
                } else {
                    text.to_string()
                };
                if cur_len + addition.len() > MAX_CAPTURE_BYTES {
                    let remain = MAX_CAPTURE_BYTES - cur_len;
                    let mut end = remain.min(addition.len());
                    while end > 0 && !addition.is_char_boundary(end) {
                        end -= 1;
                    }
                    buf.push(addition[..end].to_string());
                    buf.push("\n... [output truncated at 256 KB in browser sandbox]\n".to_string());
                } else {
                    buf.push(addition);
                }
                return;
            }
            #[cfg(not(target_arch = "wasm32"))]
            {
                if newline {
                    buf.push(format!("{text}\n"));
                } else {
                    buf.push(text.to_string());
                }
            }
        } else if newline {
            println!("{text}");
        } else {
            print!("{text}");
            let _ = std::io::stdout().flush();
        }
    }

    pub fn format_stack(&self) -> Vec<String> {
        self.frames
            .iter()
            .rev()
            .map(|frame| {
                let line = frame.current_line();
                let name = frame.name();
                let file = &frame.source_name;
                if name.is_empty() || name == "<script>" {
                    format!("<script> ({file}:{line})")
                } else {
                    format!("{name} ({file}:{line})")
                }
            })
            .collect()
    }

    pub fn run_chunk(&mut self, chunk: Chunk) -> Result<Value, Diagnostic> {
        let stop_depth = self.frames.len();
        let saved_stack_len = self.stack.len();
        let saved_handlers_len = self.handlers.len();
        let source_name = self
            .source_file
            .as_ref()
            .map(|s| s.name.clone())
            .unwrap_or_else(|| chunk.name.clone());

        self.frames.push(CallFrame {
            code: FrameCode::TopLevel(Rc::new(chunk)),
            ip: 0,
            base: saved_stack_len,
            source_name,
        });

        match self.execute_until(stop_depth) {
            Ok(val) => Ok(val),
            Err(err) => {
                self.restore_to_depth(stop_depth, saved_stack_len, saved_handlers_len);
                Err(err.diagnostic)
            }
        }
    }

    pub fn call_value(&mut self, callee: Value, args: Vec<Value>) -> Result<Value, String> {
        self.call_value_inner(callee, args, false)
    }

    fn call_value_inner(
        &mut self,
        callee: Value,
        args: Vec<Value>,
        implicit_me: bool,
    ) -> Result<Value, String> {
        match callee {
            Value::NativeFn(native) => (native.func)(self, args),
            Value::BoundMethod { receiver, method } => {
                let mut full_args = Vec::with_capacity(args.len() + 1);
                full_args.push(*receiver);
                full_args.extend(args);
                self.call_value_inner(*method, full_args, true)
            }
            Value::Closure(closure) => {
                let prepared = self
                    .prepare_closure_args(&closure, args, implicit_me)
                    .map_err(|e| self.error_message(&e.value))?;
                if closure.proto.is_async {
                    let res = self.exec_closure_sync(closure, prepared);
                    Ok(Value::Task(Rc::new(TaskHandle::from_resolved(res))))
                } else {
                    self.exec_closure_sync(closure, prepared)
                }
            }
            Value::Blueprint(bp) => self
                .instantiate_blueprint(bp, args)
                .map_err(|e| self.error_message(&e.value)),
            other => Err(format!(
                "type `{}` is not callable",
                other.type_name()
            )),
        }
    }

    pub fn call_method_on(
        &mut self,
        obj: &Value,
        name: &str,
        args: Vec<Value>,
    ) -> Result<Value, String> {
        match obj {
            Value::Instance(inst) => {
                let field_val = inst.borrow().get_field(name);
                if let Some(fv) = field_val {
                    return self.call_value(fv, args);
                }
                let method = inst.borrow().blueprint.find_method(name);
                let bp_name = inst.borrow().blueprint.name.clone();
                if let Some(m) = method {
                    let mut full_args = Vec::with_capacity(args.len() + 1);
                    full_args.push(obj.clone());
                    full_args.extend(args);
                    self.call_value_inner(m, full_args, true)
                } else {
                    Err(format!(
                        "blueprint `{bp_name}` has no method `{name}`"
                    ))
                }
            }
            Value::Blueprint(bp) => {
                if let Some(m) = bp.find_static_method(name) {
                    self.call_value(m, args)
                } else {
                    Err(format!(
                        "blueprint `{}` has no static method `{name}`",
                        bp.name
                    ))
                }
            }
            Value::Module {
                exports,
                name: mod_name,
            } => {
                let entry = map_get(&exports.borrow(), name);
                if let Some(val) = entry {
                    self.call_value(val, args)
                } else {
                    Err(format!(
                        "module `{mod_name}` has no export `{name}`"
                    ))
                }
            }
            Value::Map(entries) => {
                let own = map_get(&entries.borrow(), name);
                if let Some(val) = own {
                    self.call_value(val, args)
                } else {
                    crate::stdlib::call_builtin_method(self, obj, name, args)
                }
            }
            _ => crate::stdlib::call_builtin_method(self, obj, name, args),
        }
    }

    pub fn load_module(&mut self, spec: &str) -> Result<Value, String> {
        self.load_module_vm(spec)
            .map_err(|e| e.diagnostic.message)
    }

    fn load_module_vm(&mut self, spec: &str) -> Result<Value, VmError> {
        // 1. Check built-in stdlib modules first.
        if let Some(builtin) = crate::stdlib::get_builtin_module(spec) {
            return Ok(builtin);
        }

        #[cfg(target_arch = "wasm32")]
        {
            return Err(self.make_vm_error(
                "E308",
                "ImportError",
                format!(
                    "cannot import `{spec}` in the browser WASM sandbox (only built-in stdlib modules are available here)"
                ),
                None,
            ));
        }

        #[cfg(not(target_arch = "wasm32"))]
        {
            // 2. Resolve filesystem path.
            let resolved = self.resolve_module_path(spec).ok_or_else(|| {
                self.make_vm_error(
                    "E308",
                    "ImportError",
                    format!("cannot find module `{spec}`"),
                    None,
                )
            })?;

            let canonical = std::fs::canonicalize(&resolved).unwrap_or_else(|_| resolved.clone());
            let cache_key = canonical.to_string_lossy().to_string();

            // 3. Return cached module if already loaded.
            if let Some(cached) = self.module_cache.get(&cache_key) {
                return Ok(cached.clone());
            }

            // 4. Guard against circular imports.
            if self.active_imports.contains(&cache_key) {
                return Err(self.make_vm_error(
                    "E308",
                    "ImportError",
                    format!("circular import detected for `{spec}`"),
                    None,
                ));
            }

            // 5. Read, lex, parse, compile.
            let src = std::fs::read_to_string(&resolved).map_err(|e| {
                self.make_vm_error(
                    "E308",
                    "ImportError",
                    format!("failed to read module `{spec}` ({}): {e}", resolved.display()),
                    None,
                )
            })?;
            let source = SourceFile::new(cache_key.clone(), src);
            let wrap_compile_diag = |vm: &VM, diag: Diagnostic| VmError {
                code: diag.code,
                value: Value::Error {
                    kind: "ImportError".to_string(),
                    message: diag.message.clone(),
                    stack: vm.format_stack(),
                },
                diagnostic: diag,
            };
            let tokens = crate::lexer::tokenize(&source)
                .map_err(|d| wrap_compile_diag(self, d))?;
            let program = crate::parser::parse(&source, tokens)
                .map_err(|d| wrap_compile_diag(self, d))?;
            let chunk = crate::compiler::compile(&source, &program)
                .map_err(|d| wrap_compile_diag(self, d))?;

            // 6. Execute module while tracking active_imports and saving caller context.
            self.active_imports.insert(cache_key.clone());
            let saved_base_dir = self.base_dir.clone();
            let saved_source = self.source_file.clone();
            let saved_exports = std::mem::take(&mut self.exports);

            if let Some(parent) = canonical.parent() {
                self.base_dir = parent.to_path_buf();
            }
            self.source_file = Some(source.clone());

            let run_res = self.run_chunk(chunk);

            let module_exports = std::mem::replace(&mut self.exports, saved_exports);
            self.base_dir = saved_base_dir;
            self.source_file = saved_source;
            self.active_imports.remove(&cache_key);

            match run_res {
                Ok(_) => {
                    let mod_name = resolved
                        .file_stem()
                        .and_then(|s| s.to_str())
                        .unwrap_or(spec)
                        .to_string();
                    let module_val = Value::new_module(mod_name, module_exports);
                    self.module_cache.insert(cache_key, module_val.clone());
                    Ok(module_val)
                }
                Err(diag) => {
                    let kind = if diag.code == "E308" {
                        "ImportError"
                    } else {
                        "CrashoutError"
                    };
                    let value = Value::Error {
                        kind: kind.to_string(),
                        message: diag.message.clone(),
                        stack: diag.stack.clone(),
                    };
                    Err(VmError {
                        code: diag.code,
                        value,
                        diagnostic: diag,
                    })
                }
            }
        }
    }

    // -------------------------------------------------------------------------
    // Internal helpers
    // -------------------------------------------------------------------------

    fn find_global_idx(&self, name: &str) -> Option<usize> {
        if let Some(&idx) = self.global_index.get(name) {
            if let Some(entry) = self.globals.get(idx) {
                if entry.0 == name {
                    return Some(idx);
                }
            }
        }
        self.globals.iter().position(|(k, _, _)| k == name)
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn resolve_module_path(&self, spec: &str) -> Option<PathBuf> {
        let base = &self.base_dir;

        // Direct / relative path attempts.
        let candidates = [
            base.join(spec),
            base.join(format!("{spec}.cook")),
            base.join(spec).join("src").join("main.cook"),
            base.join(spec).join("index.cook"),
            base.join(spec).join("main.cook"),
        ];
        for p in &candidates {
            if p.is_file() {
                return Some(p.clone());
            }
        }

        // Package lookup in `cook_modules/<spec>` walking up ancestor dirs.
        let mut dir: Option<&Path> = Some(base.as_path());
        while let Some(d) = dir {
            let pkg_root = d.join("cook_modules").join(spec);
            let pkg_candidates = [
                pkg_root.join("src").join("main.cook"),
                pkg_root.join("index.cook"),
                pkg_root.join("main.cook"),
                d.join("cook_modules").join(format!("{spec}.cook")),
            ];
            for p in &pkg_candidates {
                if p.is_file() {
                    return Some(p.clone());
                }
            }
            dir = d.parent();
        }

        None
    }

    fn error_message(&self, val: &Value) -> String {
        match val {
            Value::Error { message, .. } => message.clone(),
            other => other.display_str(),
        }
    }

    fn current_span_and_file(&self) -> (Span, String) {
        if let Some(frame) = self.frames.last() {
            let line = frame.current_line().max(1);
            let col = if let Some(ref sf) = self.source_file {
                if sf.name == frame.source_name {
                    let text = sf.line_text(line);
                    text.chars().take_while(|c| c.is_whitespace()).count() + 1
                } else {
                    1
                }
            } else {
                1
            };
            (Span::new(0, 0, line, col), frame.source_name.clone())
        } else {
            let file = self
                .source_file
                .as_ref()
                .map(|s| s.name.clone())
                .unwrap_or_else(|| "<script>".to_string());
            (Span::dummy(), file)
        }
    }

    fn make_vm_error(
        &self,
        code: &'static str,
        kind: &str,
        message: impl Into<String>,
        hint: Option<String>,
    ) -> VmError {
        let message = message.into();
        let stack = self.format_stack();
        let (span, file) = self.current_span_and_file();
        let mut diag = Diagnostic::error(code, message.clone(), span, file).with_stack(stack.clone());
        if let Some(h) = hint {
            diag = diag.with_hint(h);
        }
        let value = Value::Error {
            kind: kind.to_string(),
            message,
            stack,
        };
        VmError {
            code,
            value,
            diagnostic: diag,
        }
    }

    fn wrap_thrown_value(&self, val: Value) -> VmError {
        let (code, value, message) = match val {
            Value::Error {
                kind,
                message,
                mut stack,
            } => {
                if stack.is_empty() {
                    stack = self.format_stack();
                }
                let msg = message.clone();
                (
                    "E306",
                    Value::Error {
                        kind,
                        message,
                        stack,
                    },
                    msg,
                )
            }
            other => {
                let message = other.display_str();
                let stack = self.format_stack();
                let err_val = Value::Error {
                    kind: "CrashoutError".to_string(),
                    message: message.clone(),
                    stack,
                };
                ("E306", err_val, message)
            }
        };
        let (span, file) = self.current_span_and_file();
        let stack = match &value {
            Value::Error { stack, .. } => stack.clone(),
            _ => self.format_stack(),
        };
        let diagnostic = Diagnostic::error(code, message, span, file).with_stack(stack);
        VmError {
            code,
            value,
            diagnostic,
        }
    }

    fn restore_to_depth(&mut self, stop_depth: usize, stack_len: usize, handlers_len: usize) {
        self.handlers.truncate(handlers_len);
        self.close_upvalues(stack_len);
        self.frames.truncate(stop_depth);
        self.stack.truncate(stack_len);
    }

    fn capture_upvalue(&mut self, stack_idx: usize) -> Rc<RefCell<UpvalueObj>> {
        for uv in &self.open_upvalues {
            if uv.borrow().location == Some(stack_idx) {
                return Rc::clone(uv);
            }
        }
        let uv = Rc::new(RefCell::new(UpvalueObj {
            location: Some(stack_idx),
            closed: Value::Ghost,
        }));
        self.open_upvalues.push(Rc::clone(&uv));
        uv
    }

    fn close_upvalues(&mut self, last_idx: usize) {
        let stack = &self.stack;
        self.open_upvalues.retain(|uv| {
            let mut uv_mut = uv.borrow_mut();
            if let Some(loc) = uv_mut.location {
                if loc >= last_idx {
                    uv_mut.closed = stack.get(loc).cloned().unwrap_or(Value::Ghost);
                    uv_mut.location = None;
                    return false;
                }
                true
            } else {
                false
            }
        });
    }

    fn prepare_closure_args(
        &self,
        closure: &Closure,
        mut args: Vec<Value>,
        implicit_me: bool,
    ) -> Result<Vec<Value>, VmError> {
        let proto = &closure.proto;
        let offset = usize::from(implicit_me);
        if proto.has_rest {
            if args.len() < proto.required_arity {
                return Err(self.make_vm_error(
                    "E304",
                    "ArityError",
                    format!(
                        "`{}` expects at least {} arg(s), got {}",
                        proto.name,
                        proto.required_arity.saturating_sub(offset),
                        args.len().saturating_sub(offset)
                    ),
                    None,
                ));
            }
            let fixed = proto.arity.saturating_sub(1);
            let mut slots = Vec::with_capacity(proto.arity);
            if args.len() >= fixed {
                let rest = args.split_off(fixed);
                slots.extend(args);
                slots.push(Value::new_list(rest));
            } else {
                slots.extend(args);
                while slots.len() < fixed {
                    slots.push(Value::Ghost);
                }
                slots.push(Value::new_list(Vec::new()));
            }
            Ok(slots)
        } else {
            if args.len() < proto.required_arity {
                return Err(self.make_vm_error(
                    "E304",
                    "ArityError",
                    format!(
                        "`{}` expects at least {} arg(s), got {}",
                        proto.name,
                        proto.required_arity.saturating_sub(offset),
                        args.len().saturating_sub(offset)
                    ),
                    None,
                ));
            }
            if args.len() > proto.arity {
                return Err(self.make_vm_error(
                    "E304",
                    "ArityError",
                    format!(
                        "`{}` expects at most {} arg(s), got {}",
                        proto.name,
                        proto.arity.saturating_sub(offset),
                        args.len().saturating_sub(offset)
                    ),
                    None,
                ));
            }
            while args.len() < proto.arity {
                args.push(Value::Ghost);
            }
            Ok(args)
        }
    }

    fn exec_closure_sync(
        &mut self,
        closure: Rc<Closure>,
        prepared_args: Vec<Value>,
    ) -> Result<Value, String> {
        if self.frames.len() >= MAX_FRAMES {
            return Err("stack overflow — recursion went too deep (max 512 frames)".to_string());
        }
        let stop_depth = self.frames.len();
        let saved_stack_len = self.stack.len();
        let saved_handlers_len = self.handlers.len();
        let source_name = self
            .frames
            .last()
            .map(|f| f.source_name.clone())
            .or_else(|| self.source_file.as_ref().map(|s| s.name.clone()))
            .unwrap_or_else(|| closure.proto.chunk.name.clone());

        self.frames.push(CallFrame {
            code: FrameCode::Closure(closure),
            ip: 0,
            base: saved_stack_len,
            source_name,
        });
        self.stack.extend(prepared_args);

        match self.execute_until(stop_depth) {
            Ok(val) => Ok(val),
            Err(err) => {
                self.restore_to_depth(stop_depth, saved_stack_len, saved_handlers_len);
                Err(self.error_message(&err.value))
            }
        }
    }

    fn instantiate_blueprint(
        &mut self,
        bp: Rc<Blueprint>,
        args: Vec<Value>,
    ) -> Result<Value, VmError> {
        let mut fields = Vec::with_capacity(bp.fields.len());
        for (i, fname) in bp.fields.iter().enumerate() {
            let val = args.get(i).cloned().unwrap_or(Value::Ghost);
            fields.push((fname.clone(), val));
        }
        let instance = Value::Instance(Rc::new(RefCell::new(Instance {
            blueprint: Rc::clone(&bp),
            fields,
        })));

        if let Some(init) = bp.find_method("init") {
            let mut full_args = Vec::with_capacity(args.len() + 1);
            full_args.push(instance.clone());
            full_args.extend(args);
            match init {
                Value::Closure(closure) => {
                    let prepared = self.prepare_closure_args(&closure, full_args, true)?;
                    self.exec_closure_sync(closure, prepared)
                        .map_err(|msg| self.make_vm_error("E306", "CrashoutError", msg, None))?;
                }
                other => {
                    self.call_value_inner(other, full_args, true)
                        .map_err(|msg| self.make_vm_error("E306", "CrashoutError", msg, None))?;
                }
            }
        }

        Ok(instance)
    }

    fn invoke_in_loop(&mut self, callee: Value, args: Vec<Value>) -> Result<InvokeResult, VmError> {
        self.invoke_in_loop_inner(callee, args, false)
    }

    fn invoke_in_loop_inner(
        &mut self,
        callee: Value,
        args: Vec<Value>,
        implicit_me: bool,
    ) -> Result<InvokeResult, VmError> {
        match callee {
            Value::Closure(closure) => {
                let prepared = self.prepare_closure_args(&closure, args, implicit_me)?;
                if closure.proto.is_async {
                    let res = self.exec_closure_sync(closure, prepared);
                    Ok(InvokeResult::Value(Value::Task(Rc::new(
                        TaskHandle::from_resolved(res),
                    ))))
                } else {
                    if self.frames.len() >= MAX_FRAMES {
                        return Err(self.make_vm_error(
                            "E307",
                            "StackOverflowError",
                            "stack overflow — recursion went too deep (max 512 frames)",
                            Some("check for infinite recursion or missing base case".to_string()),
                        ));
                    }
                    let base = self.stack.len();
                    let source_name = self
                        .frames
                        .last()
                        .map(|f| f.source_name.clone())
                        .or_else(|| self.source_file.as_ref().map(|s| s.name.clone()))
                        .unwrap_or_else(|| closure.proto.chunk.name.clone());
                    self.frames.push(CallFrame {
                        code: FrameCode::Closure(closure),
                        ip: 0,
                        base,
                        source_name,
                    });
                    self.stack.extend(prepared);
                    Ok(InvokeResult::PushedFrame)
                }
            }
            Value::BoundMethod { receiver, method } => {
                let mut full_args = Vec::with_capacity(args.len() + 1);
                full_args.push(*receiver);
                full_args.extend(args);
                self.invoke_in_loop_inner(*method, full_args, true)
            }
            Value::NativeFn(native) => {
                let res = (native.func)(self, args)
                    .map_err(|msg| self.make_vm_error("E300", "RuntimeError", msg, None))?;
                Ok(InvokeResult::Value(res))
            }
            Value::Blueprint(bp) => {
                let inst = self.instantiate_blueprint(bp, args)?;
                Ok(InvokeResult::Value(inst))
            }
            other => Err(self.make_vm_error(
                "E300",
                "TypeError",
                format!("type `{}` is not callable", other.type_name()),
                None,
            )),
        }
    }

    fn invoke_method_in_loop(
        &mut self,
        receiver: Value,
        name: &str,
        args: Vec<Value>,
    ) -> Result<InvokeResult, VmError> {
        match &receiver {
            Value::Instance(inst) => {
                let field_val = inst.borrow().get_field(name);
                if let Some(fv) = field_val {
                    return self.invoke_in_loop(fv, args);
                }
                let method = inst.borrow().blueprint.find_method(name);
                let bp_name = inst.borrow().blueprint.name.clone();
                if let Some(m) = method {
                    let mut full_args = Vec::with_capacity(args.len() + 1);
                    full_args.push(receiver);
                    full_args.extend(args);
                    self.invoke_in_loop_inner(m, full_args, true)
                } else {
                    Err(self.make_vm_error(
                        "E305",
                        "PropertyError",
                        format!("blueprint `{bp_name}` has no method `{name}`"),
                        None,
                    ))
                }
            }
            Value::Blueprint(bp) => {
                let method = bp.find_static_method(name);
                if let Some(m) = method {
                    self.invoke_in_loop(m, args)
                } else {
                    Err(self.make_vm_error(
                        "E305",
                        "PropertyError",
                        format!("blueprint `{}` has no static method `{name}`", bp.name),
                        None,
                    ))
                }
            }
            Value::Module {
                exports,
                name: mod_name,
            } => {
                let entry = map_get(&exports.borrow(), name);
                if let Some(val) = entry {
                    self.invoke_in_loop(val, args)
                } else {
                    Err(self.make_vm_error(
                        "E305",
                        "PropertyError",
                        format!("module `{mod_name}` has no export `{name}`"),
                        None,
                    ))
                }
            }
            Value::Map(entries) => {
                let own = map_get(&entries.borrow(), name);
                if let Some(val) = own {
                    self.invoke_in_loop(val, args)
                } else {
                    let res = crate::stdlib::call_builtin_method(self, &receiver, name, args)
                        .map_err(|msg| self.make_vm_error("E300", "RuntimeError", msg, None))?;
                    Ok(InvokeResult::Value(res))
                }
            }
            _ => {
                let res = crate::stdlib::call_builtin_method(self, &receiver, name, args)
                    .map_err(|msg| self.make_vm_error("E300", "RuntimeError", msg, None))?;
                Ok(InvokeResult::Value(res))
            }
        }
    }

    fn unwind_exception(&mut self, err: VmError, stop_depth: usize) -> UnwindOutcome {
        // Find innermost handler belonging to frames at or above stop_depth.
        while let Some(top) = self.handlers.last() {
            if top.frame_idx < stop_depth {
                break;
            }
            let handler = self.handlers.pop().expect("checked last()");
            if handler.frame_idx >= self.frames.len() {
                continue;
            }
            if let Some(catch_ip) = handler.catch_ip {
                self.close_upvalues(handler.stack_height);
                self.frames.truncate(handler.frame_idx + 1);
                self.stack.truncate(handler.stack_height);
                self.stack.push(err.value);
                self.frames[handler.frame_idx].ip = catch_ip;
                return UnwindOutcome::Handled;
            } else if let Some(finally_ip) = handler.finally_ip {
                self.pending_error = Some(err.value);
                self.close_upvalues(handler.stack_height);
                self.frames.truncate(handler.frame_idx + 1);
                self.stack.truncate(handler.stack_height);
                self.frames[handler.frame_idx].ip = finally_ip;
                return UnwindOutcome::Handled;
            }
        }
        let _ = err.code;
        UnwindOutcome::Uncaught(err)
    }

    fn pop(&mut self) -> Result<Value, VmError> {
        self.stack
            .pop()
            .ok_or_else(|| self.make_vm_error("E300", "RuntimeError", "VM stack underflow", None))
    }

    fn pop_n(&mut self, n: usize) -> Result<Vec<Value>, VmError> {
        if self.stack.len() < n {
            return Err(self.make_vm_error("E300", "RuntimeError", "VM stack underflow", None));
        }
        let start = self.stack.len() - n;
        Ok(self.stack.drain(start..).collect())
    }

    fn read_u8(&mut self) -> Result<u8, VmError> {
        let Some(frame) = self.frames.last() else {
            return Err(self.make_vm_error("E300", "RuntimeError", "no active call frame", None));
        };
        let ip = frame.ip;
        let Some(&b) = frame.chunk().code.get(ip) else {
            return Err(self.make_vm_error("E300", "RuntimeError", "bytecode ended unexpectedly", None));
        };
        self.frames.last_mut().unwrap().ip = ip + 1;
        Ok(b)
    }

    fn read_u16(&mut self) -> Result<u16, VmError> {
        let Some(frame) = self.frames.last() else {
            return Err(self.make_vm_error("E300", "RuntimeError", "no active call frame", None));
        };
        let ip = frame.ip;
        if ip + 2 > frame.chunk().code.len() {
            return Err(self.make_vm_error(
                "E300",
                "RuntimeError",
                "bytecode ended unexpectedly reading u16",
                None,
            ));
        }
        let v = frame.chunk().read_u16(ip);
        self.frames.last_mut().unwrap().ip = ip + 2;
        Ok(v)
    }

    fn read_u32(&mut self) -> Result<u32, VmError> {
        let Some(frame) = self.frames.last() else {
            return Err(self.make_vm_error("E300", "RuntimeError", "no active call frame", None));
        };
        let ip = frame.ip;
        if ip + 4 > frame.chunk().code.len() {
            return Err(self.make_vm_error(
                "E300",
                "RuntimeError",
                "bytecode ended unexpectedly reading u32",
                None,
            ));
        }
        let v = frame.chunk().read_u32(ip);
        self.frames.last_mut().unwrap().ip = ip + 4;
        Ok(v)
    }

    fn read_const_str(&self, idx: u16) -> Result<String, VmError> {
        let frame = self
            .frames
            .last()
            .ok_or_else(|| self.make_vm_error("E300", "RuntimeError", "no active call frame", None))?;
        match frame.chunk().constants.get(idx as usize) {
            Some(Constant::Str(s)) => Ok(s.clone()),
            _ => Err(self.make_vm_error(
                "E300",
                "RuntimeError",
                format!("expected string constant at index {idx}"),
                None,
            )),
        }
    }

    fn value_to_iter_vec(&self, val: Value) -> Result<Vec<Value>, VmError> {
        match val {
            Value::List(l) => Ok(l.borrow().clone()),
            Value::Range {
                start,
                end,
                inclusive,
            } => {
                let len = if inclusive {
                    (end as i128) - (start as i128) + 1
                } else {
                    (end as i128) - (start as i128)
                };
                if len <= 0 {
                    return Ok(Vec::new());
                }
                if len > MAX_RANGE_LEN as i128 {
                    return Err(self.make_vm_error(
                        "E300",
                        "RuntimeError",
                        format!("range too large to iterate ({len} items, max {MAX_RANGE_LEN})"),
                        None,
                    ));
                }
                let mut out = Vec::with_capacity(len as usize);
                if inclusive {
                    let mut i = start;
                    loop {
                        out.push(Value::Int(i));
                        if i == end {
                            break;
                        }
                        i += 1;
                    }
                } else {
                    let mut i = start;
                    while i < end {
                        out.push(Value::Int(i));
                        i += 1;
                    }
                }
                Ok(out)
            }
            Value::Str(s) => Ok(s.chars().map(|c| Value::Str(c.to_string())).collect()),
            Value::Map(m) => Ok(m
                .borrow()
                .iter()
                .map(|(k, _)| Value::Str(k.clone()))
                .collect()),
            other => Err(self.make_vm_error(
                "E300",
                "TypeError",
                format!("type `{}` is not iterable", other.type_name()),
                None,
            )),
        }
    }

    fn execute_until(&mut self, stop_depth: usize) -> Result<Value, VmError> {
        loop {
            if self.frames.len() <= stop_depth {
                return Ok(Value::Ghost);
            }

            if let Some(limit) = self.max_steps {
                self.steps += 1;
                if self.steps > limit {
                    let frame = &self.frames[self.frames.len() - 1];
                    let line = frame.current_line();
                    let file = frame.source_name.clone();
                    let diag = Diagnostic::error(
                        "E309",
                        format!("execution step limit reached ({limit} ops) — sandbox stopped this loop"),
                        Span::new(0, 0, line, 1),
                        file,
                    )
                    .with_hint("check for an infinite loop (`grind nocap {}`) or run locally in the native `cook` CLI")
                    .with_stack(self.format_stack());
                    let value = Value::Error {
                        kind: "SandboxLimitError".to_string(),
                        message: diag.message.clone(),
                        stack: diag.stack.clone(),
                    };
                    return Err(VmError {
                        code: "E309",
                        value,
                        diagnostic: diag,
                    });
                }
            }

            let step = self.step_op(stop_depth);
            match step {
                StepOutcome::Continue => {}
                StepOutcome::Return(val) => return Ok(val),
                StepOutcome::Throw(err) => match self.unwind_exception(err, stop_depth) {
                    UnwindOutcome::Handled => {}
                    UnwindOutcome::Uncaught(uncaught) => return Err(uncaught),
                },
            }
        }
    }

    fn step_op(&mut self, stop_depth: usize) -> StepOutcome {
        let res = self.dispatch_one(stop_depth);
        match res {
            Ok(outcome) => outcome,
            Err(err) => StepOutcome::Throw(err),
        }
    }

    fn dispatch_one(&mut self, stop_depth: usize) -> Result<StepOutcome, VmError> {
        let frame_idx = self.frames.len() - 1;
        let op_byte = {
            let frame = &mut self.frames[frame_idx];
            let code_len = frame.chunk().code.len();
            if frame.ip >= code_len {
                // Implicit return ghost at end of chunk.
                let base = frame.base;
                self.handlers.retain(|h| h.frame_idx < frame_idx);
                self.close_upvalues(base);
                self.frames.pop();
                self.stack.truncate(base);
                if self.frames.len() <= stop_depth {
                    return Ok(StepOutcome::Return(Value::Ghost));
                }
                self.stack.push(Value::Ghost);
                return Ok(StepOutcome::Continue);
            }
            let b = frame.chunk().code[frame.ip];
            frame.ip += 1;
            b
        };

        let Some(op) = byte_to_op(op_byte) else {
            return Err(self.make_vm_error(
                "E300",
                "RuntimeError",
                format!("unknown opcode byte {op_byte}"),
                None,
            ));
        };

        match op {
            OpCode::Constant => {
                let idx = self.read_u16()?;
                let val = {
                    let frame = self.frames.last().unwrap();
                    match frame.chunk().constants.get(idx as usize) {
                        Some(Constant::Int(v)) => Value::Int(*v),
                        Some(Constant::Float(v)) => Value::Float(*v),
                        Some(Constant::Str(s)) => Value::Str(s.clone()),
                        Some(Constant::Fn(f)) => Value::Closure(Rc::new(Closure {
                            proto: Rc::new(f.clone()),
                            upvalues: Vec::new(),
                        })),
                        None => {
                            return Err(self.make_vm_error(
                                "E300",
                                "RuntimeError",
                                format!("constant index {idx} out of bounds"),
                                None,
                            ));
                        }
                    }
                };
                self.stack.push(val);
            }
            OpCode::Pop => {
                let _ = self.pop()?;
            }
            OpCode::Dup => {
                let val = self.stack.last().cloned().ok_or_else(|| {
                    self.make_vm_error("E300", "RuntimeError", "VM stack underflow", None)
                })?;
                self.stack.push(val);
            }
            OpCode::Swap => {
                let len = self.stack.len();
                if len < 2 {
                    return Err(self.make_vm_error(
                        "E300",
                        "RuntimeError",
                        "VM stack underflow",
                        None,
                    ));
                }
                self.stack.swap(len - 1, len - 2);
            }
            OpCode::Ghost => self.stack.push(Value::Ghost),
            OpCode::True => self.stack.push(Value::Bool(true)),
            OpCode::False => self.stack.push(Value::Bool(false)),

            OpCode::GetLocal => {
                let slot = self.read_u16()? as usize;
                let base = self.frames.last().unwrap().base;
                let idx = base + slot;
                let val = self.stack.get(idx).cloned().ok_or_else(|| {
                    self.make_vm_error(
                        "E300",
                        "RuntimeError",
                        format!("local slot {slot} out of bounds"),
                        None,
                    )
                })?;
                self.stack.push(val);
            }
            OpCode::SetLocal => {
                let slot = self.read_u16()? as usize;
                let base = self.frames.last().unwrap().base;
                let idx = base + slot;
                let val = self.stack.last().cloned().ok_or_else(|| {
                    self.make_vm_error("E300", "RuntimeError", "VM stack underflow", None)
                })?;
                if idx >= self.stack.len() {
                    return Err(self.make_vm_error(
                        "E300",
                        "RuntimeError",
                        format!("local slot {slot} out of bounds"),
                        None,
                    ));
                }
                self.stack[idx] = val;
            }
            OpCode::GetUpvalue => {
                let idx = self.read_u16()? as usize;
                let uv = self
                    .frames
                    .last()
                    .unwrap()
                    .code
                    .upvalue(idx)
                    .ok_or_else(|| {
                        self.make_vm_error(
                            "E300",
                            "RuntimeError",
                            format!("upvalue index {idx} out of bounds"),
                            None,
                        )
                    })?;
                let val = {
                    let uv_ref = uv.borrow();
                    if let Some(loc) = uv_ref.location {
                        self.stack.get(loc).cloned().unwrap_or(Value::Ghost)
                    } else {
                        uv_ref.closed.clone()
                    }
                };
                self.stack.push(val);
            }
            OpCode::SetUpvalue => {
                let idx = self.read_u16()? as usize;
                let val = self.stack.last().cloned().ok_or_else(|| {
                    self.make_vm_error("E300", "RuntimeError", "VM stack underflow", None)
                })?;
                let uv = self
                    .frames
                    .last()
                    .unwrap()
                    .code
                    .upvalue(idx)
                    .ok_or_else(|| {
                        self.make_vm_error(
                            "E300",
                            "RuntimeError",
                            format!("upvalue index {idx} out of bounds"),
                            None,
                        )
                    })?;
                let mut uv_mut = uv.borrow_mut();
                if let Some(loc) = uv_mut.location {
                    if let Some(slot) = self.stack.get_mut(loc) {
                        *slot = val;
                    }
                } else {
                    uv_mut.closed = val;
                }
            }
            OpCode::CloseUpvalue => {
                if !self.stack.is_empty() {
                    let top_idx = self.stack.len() - 1;
                    self.close_upvalues(top_idx);
                    self.stack.pop();
                }
            }
            OpCode::GetGlobal => {
                let name_idx = self.read_u16()?;
                let name = self.read_const_str(name_idx)?;
                if let Some(val) = self.get_global(&name) {
                    self.stack.push(val);
                } else {
                    let names: Vec<&str> = self.globals.iter().map(|(k, _, _)| k.as_str()).collect();
                    let hint = suggest_similar(&name, names).map(|s| format!("did you mean `{s}`?"));
                    return Err(self.make_vm_error(
                        "E301",
                        "ReferenceError",
                        format!("undefined variable `{name}`"),
                        hint,
                    ));
                }
            }
            OpCode::DefineGlobal => {
                let name_idx = self.read_u16()?;
                let is_const = self.read_u8()? != 0;
                let name = self.read_const_str(name_idx)?;
                let val = self.pop()?;
                self.define_global(name, val, is_const);
            }
            OpCode::SetGlobal => {
                let name_idx = self.read_u16()?;
                let name = self.read_const_str(name_idx)?;
                let val = self.stack.last().cloned().ok_or_else(|| {
                    self.make_vm_error("E300", "RuntimeError", "VM stack underflow", None)
                })?;
                if let Some(idx) = self.find_global_idx(&name) {
                    if self.globals[idx].2 {
                        return Err(self.make_vm_error(
                            "E306",
                            "TypeError",
                            format!("cannot reassign constant `{name}` (deadass means deadass)"),
                            Some("declare it with `lowkey` if it needs to mutate".to_string()),
                        ));
                    }
                    self.globals[idx].1 = val;
                } else {
                    let names: Vec<&str> = self.globals.iter().map(|(k, _, _)| k.as_str()).collect();
                    let hint = suggest_similar(&name, names).map(|s| format!("did you mean `{s}`?"));
                    return Err(self.make_vm_error(
                        "E301",
                        "ReferenceError",
                        format!("undefined variable `{name}`"),
                        hint,
                    ));
                }
            }

            OpCode::Add => {
                let b = self.pop()?;
                let a = self.pop()?;
                let out = match (a, b) {
                    (Value::Int(x), Value::Int(y)) => x
                        .checked_add(y)
                        .map(Value::Int)
                        .unwrap_or_else(|| Value::Float(x as f64 + y as f64)),
                    (Value::Int(x), Value::Float(y)) => Value::Float(x as f64 + y),
                    (Value::Float(x), Value::Int(y)) => Value::Float(x + y as f64),
                    (Value::Float(x), Value::Float(y)) => Value::Float(x + y),
                    (Value::Str(x), other) => Value::Str(format!("{x}{}", other.display_str())),
                    (other, Value::Str(y)) => Value::Str(format!("{}{y}", other.display_str())),
                    (Value::List(l1), Value::List(l2)) => {
                        let mut combined = l1.borrow().clone();
                        combined.extend(l2.borrow().iter().cloned());
                        Value::new_list(combined)
                    }
                    (lhs, rhs) => {
                        return Err(self.make_vm_error(
                            "E300",
                            "TypeError",
                            format!(
                                "cannot add `{}` and `{}`",
                                lhs.type_name(),
                                rhs.type_name()
                            ),
                            None,
                        ));
                    }
                };
                self.stack.push(out);
            }
            OpCode::Sub => {
                let b = self.pop()?;
                let a = self.pop()?;
                let out = match (a, b) {
                    (Value::Int(x), Value::Int(y)) => x
                        .checked_sub(y)
                        .map(Value::Int)
                        .unwrap_or_else(|| Value::Float(x as f64 - y as f64)),
                    (lhs, rhs) => match (lhs.as_f64(), rhs.as_f64()) {
                        (Some(x), Some(y)) => Value::Float(x - y),
                        _ => {
                            return Err(self.make_vm_error(
                                "E300",
                                "TypeError",
                                format!(
                                    "cannot subtract `{}` from `{}`",
                                    rhs.type_name(),
                                    lhs.type_name()
                                ),
                                None,
                            ));
                        }
                    },
                };
                self.stack.push(out);
            }
            OpCode::Mul => {
                let b = self.pop()?;
                let a = self.pop()?;
                let out = match (a, b) {
                    (Value::Int(x), Value::Int(y)) => x
                        .checked_mul(y)
                        .map(Value::Int)
                        .unwrap_or_else(|| Value::Float(x as f64 * y as f64)),
                    (Value::Str(s), Value::Int(n)) | (Value::Int(n), Value::Str(s)) => {
                        let times = n.max(0) as usize;
                        if s.len().saturating_mul(times) > MAX_REPEAT_LEN {
                            return Err(self.make_vm_error(
                                "E300",
                                "RuntimeError",
                                "string repetition result exceeds maximum allowed size",
                                None,
                            ));
                        }
                        Value::Str(s.repeat(times))
                    }
                    (Value::List(l), Value::Int(n)) | (Value::Int(n), Value::List(l)) => {
                        let times = n.max(0) as usize;
                        let src = l.borrow();
                        if src.len().saturating_mul(times) > MAX_LIST_REPEAT_LEN {
                            return Err(self.make_vm_error(
                                "E300",
                                "RuntimeError",
                                "list repetition result exceeds maximum allowed size",
                                None,
                            ));
                        }
                        let mut out = Vec::with_capacity(src.len() * times);
                        for _ in 0..times {
                            out.extend(src.iter().cloned());
                        }
                        Value::new_list(out)
                    }
                    (lhs, rhs) => match (lhs.as_f64(), rhs.as_f64()) {
                        (Some(x), Some(y)) => Value::Float(x * y),
                        _ => {
                            return Err(self.make_vm_error(
                                "E300",
                                "TypeError",
                                format!(
                                    "cannot multiply `{}` and `{}`",
                                    lhs.type_name(),
                                    rhs.type_name()
                                ),
                                None,
                            ));
                        }
                    },
                };
                self.stack.push(out);
            }
            OpCode::Div => {
                let b = self.pop()?;
                let a = self.pop()?;
                let out = match (a, b) {
                    (Value::Int(x), Value::Int(y)) => {
                        if y == 0 {
                            return Err(self.make_vm_error(
                                "E302",
                                "DivisionByZeroError",
                                "division by zero — mathematically cooked",
                                None,
                            ));
                        }
                        x.checked_div(y)
                            .map(Value::Int)
                            .unwrap_or_else(|| Value::Float(x as f64 / y as f64))
                    }
                    (lhs, rhs) => match (lhs.as_f64(), rhs.as_f64()) {
                        (Some(x), Some(y)) => {
                            if y == 0.0 {
                                return Err(self.make_vm_error(
                                    "E302",
                                    "DivisionByZeroError",
                                    "division by zero — mathematically cooked",
                                    None,
                                ));
                            }
                            Value::Float(x / y)
                        }
                        _ => {
                            return Err(self.make_vm_error(
                                "E300",
                                "TypeError",
                                format!(
                                    "cannot divide `{}` by `{}`",
                                    lhs.type_name(),
                                    rhs.type_name()
                                ),
                                None,
                            ));
                        }
                    },
                };
                self.stack.push(out);
            }
            OpCode::Mod => {
                let b = self.pop()?;
                let a = self.pop()?;
                let out = match (a, b) {
                    (Value::Int(x), Value::Int(y)) => {
                        if y == 0 {
                            return Err(self.make_vm_error(
                                "E302",
                                "DivisionByZeroError",
                                "modulo by zero — mathematically cooked",
                                None,
                            ));
                        }
                        if x == i64::MIN && y == -1 {
                            Value::Int(0)
                        } else {
                            Value::Int(x % y)
                        }
                    }
                    (lhs, rhs) => match (lhs.as_f64(), rhs.as_f64()) {
                        (Some(x), Some(y)) => {
                            if y == 0.0 {
                                return Err(self.make_vm_error(
                                    "E302",
                                    "DivisionByZeroError",
                                    "modulo by zero — mathematically cooked",
                                    None,
                                ));
                            }
                            Value::Float(x % y)
                        }
                        _ => {
                            return Err(self.make_vm_error(
                                "E300",
                                "TypeError",
                                format!(
                                    "cannot compute modulo on `{}` and `{}`",
                                    lhs.type_name(),
                                    rhs.type_name()
                                ),
                                None,
                            ));
                        }
                    },
                };
                self.stack.push(out);
            }
            OpCode::Neg => {
                let a = self.pop()?;
                let out = match a {
                    Value::Int(x) => x
                        .checked_neg()
                        .map(Value::Int)
                        .unwrap_or_else(|| Value::Float(-(x as f64))),
                    Value::Float(x) => Value::Float(-x),
                    other => {
                        return Err(self.make_vm_error(
                            "E300",
                            "TypeError",
                            format!("cannot negate value of type `{}`", other.type_name()),
                            None,
                        ));
                    }
                };
                self.stack.push(out);
            }
            OpCode::Not => {
                let a = self.pop()?;
                self.stack.push(Value::Bool(!a.is_truthy()));
            }
            OpCode::Eq => {
                let b = self.pop()?;
                let a = self.pop()?;
                self.stack.push(Value::Bool(a.equals(&b)));
            }
            OpCode::Neq => {
                let b = self.pop()?;
                let a = self.pop()?;
                self.stack.push(Value::Bool(!a.equals(&b)));
            }
            OpCode::Lt | OpCode::Lte | OpCode::Gt | OpCode::Gte => {
                let b = self.pop()?;
                let a = self.pop()?;
                let ord_res = match (&a, &b) {
                    (Value::Int(x), Value::Int(y)) => match op {
                        OpCode::Lt => x < y,
                        OpCode::Lte => x <= y,
                        OpCode::Gt => x > y,
                        OpCode::Gte => x >= y,
                        _ => unreachable!(),
                    },
                    (Value::Str(x), Value::Str(y)) => match op {
                        OpCode::Lt => x < y,
                        OpCode::Lte => x <= y,
                        OpCode::Gt => x > y,
                        OpCode::Gte => x >= y,
                        _ => unreachable!(),
                    },
                    _ => match (a.as_f64(), b.as_f64()) {
                        (Some(x), Some(y)) => match op {
                            OpCode::Lt => x < y,
                            OpCode::Lte => x <= y,
                            OpCode::Gt => x > y,
                            OpCode::Gte => x >= y,
                            _ => unreachable!(),
                        },
                        _ => {
                            return Err(self.make_vm_error(
                                "E300",
                                "TypeError",
                                format!(
                                    "cannot compare `{}` and `{}`",
                                    a.type_name(),
                                    b.type_name()
                                ),
                                None,
                            ));
                        }
                    },
                };
                self.stack.push(Value::Bool(ord_res));
            }
            OpCode::In => {
                let container = self.pop()?;
                let needle = self.pop()?;
                let found = match container {
                    Value::List(items) => items.borrow().iter().any(|x| x.equals(&needle)),
                    Value::Map(entries) => match &needle {
                        Value::Str(k) => entries.borrow().iter().any(|(ek, _)| ek == k),
                        _ => false,
                    },
                    Value::Str(haystack) => match &needle {
                        Value::Str(sub) => haystack.contains(sub.as_str()),
                        _ => {
                            return Err(self.make_vm_error(
                                "E300",
                                "TypeError",
                                format!(
                                    "left side of `in` for string must be `str`, got `{}`",
                                    needle.type_name()
                                ),
                                None,
                            ));
                        }
                    },
                    Value::Range {
                        start,
                        end,
                        inclusive,
                    } => match needle {
                        Value::Int(n) => {
                            if inclusive {
                                n >= start && n <= end
                            } else {
                                n >= start && n < end
                            }
                        }
                        Value::Float(f) => {
                            if inclusive {
                                f >= start as f64 && f <= end as f64
                            } else {
                                f >= start as f64 && f < end as f64
                            }
                        }
                        _ => false,
                    },
                    Value::Module { exports, .. } => match &needle {
                        Value::Str(k) => exports.borrow().iter().any(|(ek, _)| ek == k),
                        _ => false,
                    },
                    other => {
                        return Err(self.make_vm_error(
                            "E300",
                            "TypeError",
                            format!("cannot use `in` on type `{}`", other.type_name()),
                            None,
                        ));
                    }
                };
                self.stack.push(Value::Bool(found));
            }
            OpCode::MakeRange => {
                let inclusive = self.read_u8()? != 0;
                let end = self.pop()?;
                let start = self.pop()?;
                match (start, end) {
                    (Value::Int(s), Value::Int(e)) => {
                        self.stack.push(Value::Range {
                            start: s,
                            end: e,
                            inclusive,
                        });
                    }
                    (s, e) => {
                        return Err(self.make_vm_error(
                            "E300",
                            "TypeError",
                            format!(
                                "range bounds must be `int`, got `{}` and `{}`",
                                s.type_name(),
                                e.type_name()
                            ),
                            None,
                        ));
                    }
                }
            }
            OpCode::Nullish => {
                let rhs = self.pop()?;
                let lhs = self.pop()?;
                if matches!(lhs, Value::Ghost) {
                    self.stack.push(rhs);
                } else {
                    self.stack.push(lhs);
                }
            }

            OpCode::Jump => {
                let target = self.read_u32()? as usize;
                self.frames.last_mut().unwrap().ip = target;
            }
            OpCode::JumpIfFalse => {
                let target = self.read_u32()? as usize;
                let cond = self.pop()?;
                if !cond.is_truthy() {
                    self.frames.last_mut().unwrap().ip = target;
                }
            }
            OpCode::JumpIfTrue => {
                let target = self.read_u32()? as usize;
                let cond = self.pop()?;
                if cond.is_truthy() {
                    self.frames.last_mut().unwrap().ip = target;
                }
            }
            OpCode::JumpIfGhost => {
                let target = self.read_u32()? as usize;
                let top = self.stack.last().ok_or_else(|| {
                    self.make_vm_error("E300", "RuntimeError", "VM stack underflow", None)
                })?;
                if matches!(top, Value::Ghost) {
                    self.frames.last_mut().unwrap().ip = target;
                }
            }
            OpCode::JumpIfFalsePeek => {
                let target = self.read_u32()? as usize;
                let top = self.stack.last().ok_or_else(|| {
                    self.make_vm_error("E300", "RuntimeError", "VM stack underflow", None)
                })?;
                if !top.is_truthy() {
                    self.frames.last_mut().unwrap().ip = target;
                }
            }
            OpCode::JumpIfTruePeek => {
                let target = self.read_u32()? as usize;
                let top = self.stack.last().ok_or_else(|| {
                    self.make_vm_error("E300", "RuntimeError", "VM stack underflow", None)
                })?;
                if top.is_truthy() {
                    self.frames.last_mut().unwrap().ip = target;
                }
            }

            OpCode::Closure => {
                let fn_idx = self.read_u16()?;
                let (proto, upvalue_count, frame_base) = {
                    let frame = self.frames.last().unwrap();
                    match frame.chunk().constants.get(fn_idx as usize) {
                        Some(Constant::Fn(f)) => (Rc::new(f.clone()), f.upvalues.len(), frame.base),
                        _ => {
                            return Err(self.make_vm_error(
                                "E300",
                                "RuntimeError",
                                format!("expected function constant at index {fn_idx}"),
                                None,
                            ));
                        }
                    }
                };
                let mut upvalues = Vec::with_capacity(upvalue_count);
                for _ in 0..upvalue_count {
                    let is_local = self.read_u8()? != 0;
                    let index = self.read_u16()? as usize;
                    if is_local {
                        upvalues.push(self.capture_upvalue(frame_base + index));
                    } else {
                        let uv = self
                            .frames
                            .last()
                            .unwrap()
                            .code
                            .upvalue(index)
                            .ok_or_else(|| {
                                self.make_vm_error(
                                    "E300",
                                    "RuntimeError",
                                    format!("parent upvalue index {index} out of bounds"),
                                    None,
                                )
                            })?;
                        upvalues.push(uv);
                    }
                }
                self.stack.push(Value::Closure(Rc::new(Closure { proto, upvalues })));
            }
            OpCode::Call => {
                let argc = self.read_u16()? as usize;
                let args = self.pop_n(argc)?;
                let callee = self.pop()?;
                if let InvokeResult::Value(val) = self.invoke_in_loop(callee, args)? {
                    self.stack.push(val);
                }
            }
            OpCode::CallSpread => {
                let args_val = self.pop()?;
                let callee = self.pop()?;
                let args = match args_val {
                    Value::List(l) => l.borrow().clone(),
                    other => {
                        return Err(self.make_vm_error(
                            "E300",
                            "TypeError",
                            format!(
                                "spread call requires a `list`, got `{}`",
                                other.type_name()
                            ),
                            None,
                        ));
                    }
                };
                if let InvokeResult::Value(val) = self.invoke_in_loop(callee, args)? {
                    self.stack.push(val);
                }
            }
            OpCode::Return => {
                let result = self.pop()?;
                let frame_idx = self.frames.len() - 1;
                let base = self.frames[frame_idx].base;
                self.handlers.retain(|h| h.frame_idx < frame_idx);
                self.close_upvalues(base);
                self.frames.pop();
                self.stack.truncate(base);
                if self.frames.len() <= stop_depth {
                    return Ok(StepOutcome::Return(result));
                }
                self.stack.push(result);
            }
            OpCode::CallMethod => {
                let name_idx = self.read_u16()?;
                let argc = self.read_u16()? as usize;
                let name = self.read_const_str(name_idx)?;
                let args = self.pop_n(argc)?;
                let receiver = self.pop()?;
                if let InvokeResult::Value(val) = self.invoke_method_in_loop(receiver, &name, args)?
                {
                    self.stack.push(val);
                }
            }
            OpCode::CallMethodOpt => {
                let name_idx = self.read_u16()?;
                let argc = self.read_u16()? as usize;
                let name = self.read_const_str(name_idx)?;
                let args = self.pop_n(argc)?;
                let receiver = self.pop()?;
                if matches!(receiver, Value::Ghost) {
                    self.stack.push(Value::Ghost);
                } else if let InvokeResult::Value(val) =
                    self.invoke_method_in_loop(receiver, &name, args)?
                {
                    self.stack.push(val);
                }
            }

            OpCode::BuildList => {
                let count = self.read_u16()? as usize;
                let items = self.pop_n(count)?;
                self.stack.push(Value::new_list(items));
            }
            OpCode::BuildMap => {
                let pair_count = self.read_u16()? as usize;
                let raw = self.pop_n(pair_count * 2)?;
                let mut entries = Vec::with_capacity(pair_count);
                let mut iter = raw.into_iter();
                while let (Some(k), Some(v)) = (iter.next(), iter.next()) {
                    map_set(&mut entries, k.display_str(), v);
                }
                self.stack.push(Value::new_map(entries));
            }
            OpCode::ListAppend => {
                let val = self.pop()?;
                let list_val = self.stack.last().ok_or_else(|| {
                    self.make_vm_error("E300", "RuntimeError", "VM stack underflow", None)
                })?;
                match list_val {
                    Value::List(l) => l.borrow_mut().push(val),
                    other => {
                        return Err(self.make_vm_error(
                            "E300",
                            "TypeError",
                            format!("ListAppend expected `list`, got `{}`", other.type_name()),
                            None,
                        ));
                    }
                }
            }
            OpCode::ListExtend => {
                let iter_val = self.pop()?;
                let items = self.value_to_iter_vec(iter_val)?;
                let list_val = self.stack.last().ok_or_else(|| {
                    self.make_vm_error("E300", "RuntimeError", "VM stack underflow", None)
                })?;
                match list_val {
                    Value::List(l) => l.borrow_mut().extend(items),
                    other => {
                        return Err(self.make_vm_error(
                            "E300",
                            "TypeError",
                            format!("ListExtend expected `list`, got `{}`", other.type_name()),
                            None,
                        ));
                    }
                }
            }
            OpCode::MapInsert => {
                let val = self.pop()?;
                let key = self.pop()?;
                let map_val = self.stack.last().ok_or_else(|| {
                    self.make_vm_error("E300", "RuntimeError", "VM stack underflow", None)
                })?;
                match map_val {
                    Value::Map(m) => map_set(&mut m.borrow_mut(), key.display_str(), val),
                    other => {
                        return Err(self.make_vm_error(
                            "E300",
                            "TypeError",
                            format!("MapInsert expected `map`, got `{}`", other.type_name()),
                            None,
                        ));
                    }
                }
            }
            OpCode::MapExtend => {
                let other_val = self.pop()?;
                let pairs: Vec<(String, Value)> = match other_val {
                    Value::Map(src) => src.borrow().clone(),
                    Value::Module { exports, .. } => exports.borrow().clone(),
                    other => {
                        return Err(self.make_vm_error(
                            "E300",
                            "TypeError",
                            format!(
                                "cannot spread type `{}` into a map",
                                other.type_name()
                            ),
                            None,
                        ));
                    }
                };
                let map_val = self.stack.last().ok_or_else(|| {
                    self.make_vm_error("E300", "RuntimeError", "VM stack underflow", None)
                })?;
                match map_val {
                    Value::Map(dst) => {
                        let mut dm = dst.borrow_mut();
                        for (k, v) in pairs {
                            map_set(&mut dm, k, v);
                        }
                    }
                    other => {
                        return Err(self.make_vm_error(
                            "E300",
                            "TypeError",
                            format!("MapExtend expected `map`, got `{}`", other.type_name()),
                            None,
                        ));
                    }
                }
            }
            OpCode::ConcatStr => {
                let count = self.read_u16()? as usize;
                let parts = self.pop_n(count)?;
                let mut out = String::new();
                for p in parts {
                    out.push_str(&p.display_str());
                }
                self.stack.push(Value::Str(out));
            }
            OpCode::GetIndex | OpCode::GetIndexOpt => {
                let optional = op == OpCode::GetIndexOpt;
                let index = self.pop()?;
                let obj = self.pop()?;
                let val = self.eval_get_index(obj, index, optional)?;
                self.stack.push(val);
            }
            OpCode::SetIndex => {
                let val = self.pop()?;
                let index = self.pop()?;
                let obj = self.pop()?;
                match obj {
                    Value::List(l) => {
                        let i = match index {
                            Value::Int(i) => i,
                            other => {
                                return Err(self.make_vm_error(
                                    "E300",
                                    "TypeError",
                                    format!(
                                        "list index must be `int`, got `{}`",
                                        other.type_name()
                                    ),
                                    None,
                                ));
                            }
                        };
                        let mut items = l.borrow_mut();
                        let len = items.len() as i64;
                        let resolved = if i < 0 { len + i } else { i };
                        if resolved < 0 || resolved >= len {
                            return Err(self.make_vm_error(
                                "E303",
                                "IndexError",
                                format!("index {i} out of bounds for list of length {len}"),
                                None,
                            ));
                        }
                        items[resolved as usize] = val.clone();
                    }
                    Value::Map(m) => {
                        map_set(&mut m.borrow_mut(), index.display_str(), val.clone());
                    }
                    Value::Instance(inst) => {
                        inst.borrow_mut()
                            .set_field(index.display_str(), val.clone());
                    }
                    other => {
                        return Err(self.make_vm_error(
                            "E300",
                            "TypeError",
                            format!("cannot index-assign value of type `{}`", other.type_name()),
                            None,
                        ));
                    }
                }
                self.stack.push(val);
            }
            OpCode::GetProp | OpCode::GetPropOpt => {
                let optional = op == OpCode::GetPropOpt;
                let name_idx = self.read_u16()?;
                let name = self.read_const_str(name_idx)?;
                let obj = self.pop()?;
                let val = self.eval_get_prop(obj, &name, optional)?;
                self.stack.push(val);
            }
            OpCode::SetProp => {
                let name_idx = self.read_u16()?;
                let name = self.read_const_str(name_idx)?;
                let val = self.pop()?;
                let obj = self.pop()?;
                match obj {
                    Value::Instance(inst) => {
                        inst.borrow_mut().set_field(name, val.clone());
                    }
                    Value::Map(entries) => {
                        map_set(&mut entries.borrow_mut(), name, val.clone());
                    }
                    Value::Module { exports, .. } => {
                        map_set(&mut exports.borrow_mut(), name, val.clone());
                    }
                    other => {
                        return Err(self.make_vm_error(
                            "E305",
                            "PropertyError",
                            format!(
                                "cannot set property `{name}` on type `{}`",
                                other.type_name()
                            ),
                            None,
                        ));
                    }
                }
                self.stack.push(val);
            }

            OpCode::ToIter => {
                let val = self.pop()?;
                let items = self.value_to_iter_vec(val)?;
                self.stack.push(Value::new_list(items));
            }
            OpCode::IterLen => {
                let top = self.stack.last().ok_or_else(|| {
                    self.make_vm_error("E300", "RuntimeError", "VM stack underflow", None)
                })?;
                let len = match top {
                    Value::List(l) => l.borrow().len() as i64,
                    other => {
                        return Err(self.make_vm_error(
                            "E300",
                            "TypeError",
                            format!("IterLen expected `list`, got `{}`", other.type_name()),
                            None,
                        ));
                    }
                };
                self.stack.push(Value::Int(len));
            }

            OpCode::PushHandler => {
                let catch_raw = self.read_u32()?;
                let finally_raw = self.read_u32()?;
                let frame_idx = self.frames.len() - 1;
                let stack_height = self.stack.len();
                self.handlers.push(ExceptionHandler {
                    frame_idx,
                    stack_height,
                    catch_ip: (catch_raw != NO_HANDLER_IP).then_some(catch_raw as usize),
                    finally_ip: (finally_raw != NO_HANDLER_IP).then_some(finally_raw as usize),
                });
            }
            OpCode::PopHandler => {
                if let Some(top) = self.handlers.last() {
                    let frame_idx = self.frames.len() - 1;
                    if top.frame_idx == frame_idx {
                        self.handlers.pop();
                    }
                }
            }
            OpCode::Throw => {
                let val = self.pop()?;
                return Err(self.wrap_thrown_value(val));
            }
            OpCode::Rethrow => {
                if let Some(err_val) = self.pending_error.take() {
                    return Err(self.wrap_thrown_value(err_val));
                }
            }

            OpCode::BuildBlueprint => {
                let name_idx = self.read_u16()?;
                let field_count = self.read_u16()? as usize;
                let method_count = self.read_u16()? as usize;
                let has_parent = self.read_u8()? != 0;
                let name = self.read_const_str(name_idx)?;

                let mut methods = Vec::new();
                let mut static_methods = Vec::new();
                for _ in 0..method_count {
                    let closure = self.pop()?;
                    let is_static = self.pop()?.is_truthy();
                    let mname = self.pop()?.display_str();
                    if is_static {
                        static_methods.push((mname, closure));
                    } else {
                        methods.push((mname, closure));
                    }
                }
                methods.reverse();
                static_methods.reverse();

                let mut fields = Vec::with_capacity(field_count);
                for _ in 0..field_count {
                    fields.push(self.pop()?.display_str());
                }
                fields.reverse();

                let parent = if has_parent {
                    let pval = self.pop()?;
                    match pval {
                        Value::Blueprint(bp) => Some(bp),
                        other => {
                            return Err(self.make_vm_error(
                                "E300",
                                "TypeError",
                                format!(
                                    "blueprint `{name}` parent must be a blueprint, got `{}`",
                                    other.type_name()
                                ),
                                None,
                            ));
                        }
                    }
                } else {
                    None
                };

                let bp = Blueprint {
                    name,
                    fields,
                    parent,
                    methods: Rc::new(RefCell::new(methods)),
                    static_methods: Rc::new(RefCell::new(static_methods)),
                };
                self.stack.push(Value::Blueprint(Rc::new(bp)));
            }

            OpCode::ImportModule => {
                let source_idx = self.read_u16()?;
                let source = self.read_const_str(source_idx)?;
                let mod_val = self.load_module_vm(&source)?;
                self.stack.push(mod_val);
            }
            OpCode::ExportValue => {
                let name_idx = self.read_u16()?;
                let name = self.read_const_str(name_idx)?;
                let val = self.pop()?;
                map_set(&mut self.exports, name, val);
            }
        }

        Ok(StepOutcome::Continue)
    }

    fn eval_get_index(
        &self,
        obj: Value,
        index: Value,
        optional: bool,
    ) -> Result<Value, VmError> {
        if optional && matches!(obj, Value::Ghost) {
            return Ok(Value::Ghost);
        }
        match obj {
            Value::List(l) => {
                let items = l.borrow();
                match index {
                    Value::Int(i) => {
                        let len = items.len() as i64;
                        let resolved = if i < 0 { len + i } else { i };
                        if resolved < 0 || resolved >= len {
                            if optional {
                                Ok(Value::Ghost)
                            } else {
                                Err(self.make_vm_error(
                                    "E303",
                                    "IndexError",
                                    format!("index {i} out of bounds for list of length {len}"),
                                    None,
                                ))
                            }
                        } else {
                            Ok(items[resolved as usize].clone())
                        }
                    }
                    Value::Range {
                        start,
                        end,
                        inclusive,
                    } => {
                        let (s, e) = resolve_slice_bounds(items.len(), start, end, inclusive);
                        Ok(Value::new_list(items[s..e].to_vec()))
                    }
                    other => Err(self.make_vm_error(
                        "E300",
                        "TypeError",
                        format!(
                            "list index must be `int` or `range`, got `{}`",
                            other.type_name()
                        ),
                        None,
                    )),
                }
            }
            Value::Str(s) => {
                let chars: Vec<char> = s.chars().collect();
                match index {
                    Value::Int(i) => {
                        let len = chars.len() as i64;
                        let resolved = if i < 0 { len + i } else { i };
                        if resolved < 0 || resolved >= len {
                            if optional {
                                Ok(Value::Ghost)
                            } else {
                                Err(self.make_vm_error(
                                    "E303",
                                    "IndexError",
                                    format!("index {i} out of bounds for string of length {len}"),
                                    None,
                                ))
                            }
                        } else {
                            Ok(Value::Str(chars[resolved as usize].to_string()))
                        }
                    }
                    Value::Range {
                        start,
                        end,
                        inclusive,
                    } => {
                        let (st, en) = resolve_slice_bounds(chars.len(), start, end, inclusive);
                        Ok(Value::Str(chars[st..en].iter().collect()))
                    }
                    other => Err(self.make_vm_error(
                        "E300",
                        "TypeError",
                        format!(
                            "string index must be `int` or `range`, got `{}`",
                            other.type_name()
                        ),
                        None,
                    )),
                }
            }
            Value::Map(m) => {
                let key = index.display_str();
                Ok(map_get(&m.borrow(), &key).unwrap_or(Value::Ghost))
            }
            Value::Module { exports, name } => {
                let key = index.display_str();
                if let Some(v) = map_get(&exports.borrow(), &key) {
                    Ok(v)
                } else if optional {
                    Ok(Value::Ghost)
                } else {
                    Err(self.make_vm_error(
                        "E305",
                        "PropertyError",
                        format!("module `{name}` has no export `{key}`"),
                        None,
                    ))
                }
            }
            Value::Instance(inst) => {
                let key = index.display_str();
                Ok(inst.borrow().get_field(&key).unwrap_or(Value::Ghost))
            }
            other => {
                if optional {
                    Ok(Value::Ghost)
                } else {
                    Err(self.make_vm_error(
                        "E300",
                        "TypeError",
                        format!("cannot index value of type `{}`", other.type_name()),
                        None,
                    ))
                }
            }
        }
    }

    fn eval_get_prop(&self, obj: Value, name: &str, optional: bool) -> Result<Value, VmError> {
        if optional && matches!(obj, Value::Ghost) {
            return Ok(Value::Ghost);
        }
        match &obj {
            Value::Instance(inst) => {
                if let Some(v) = inst.borrow().get_field(name) {
                    return Ok(v);
                }
                let method = inst.borrow().blueprint.find_method(name);
                let bp_name = inst.borrow().blueprint.name.clone();
                if let Some(m) = method {
                    Ok(Value::BoundMethod {
                        receiver: Box::new(obj),
                        method: Box::new(m),
                    })
                } else if optional {
                    Ok(Value::Ghost)
                } else {
                    Err(self.make_vm_error(
                        "E305",
                        "PropertyError",
                        format!("blueprint `{bp_name}` has no property `{name}`"),
                        None,
                    ))
                }
            }
            Value::Blueprint(bp) => {
                if let Some(m) = bp.find_static_method(name) {
                    Ok(m)
                } else if optional {
                    Ok(Value::Ghost)
                } else {
                    Err(self.make_vm_error(
                        "E305",
                        "PropertyError",
                        format!("blueprint `{}` has no static property `{name}`", bp.name),
                        None,
                    ))
                }
            }
            Value::Module {
                exports,
                name: mod_name,
            } => {
                if let Some(v) = map_get(&exports.borrow(), name) {
                    Ok(v)
                } else if optional {
                    Ok(Value::Ghost)
                } else {
                    Err(self.make_vm_error(
                        "E305",
                        "PropertyError",
                        format!("module `{mod_name}` has no export `{name}`"),
                        None,
                    ))
                }
            }
            Value::Map(entries) => Ok(map_get(&entries.borrow(), name).unwrap_or(Value::Ghost)),
            Value::Error {
                kind,
                message,
                stack,
            } => match name {
                "kind" => Ok(Value::Str(kind.clone())),
                "message" => Ok(Value::Str(message.clone())),
                "stack" => Ok(Value::new_list(
                    stack.iter().map(|s| Value::Str(s.clone())).collect(),
                )),
                _ if optional => Ok(Value::Ghost),
                _ => Err(self.make_vm_error(
                    "E305",
                    "PropertyError",
                    format!("error has no property `{name}`"),
                    None,
                )),
            },
            Value::Range {
                start,
                end,
                inclusive,
            } => match name {
                "start" => Ok(Value::Int(*start)),
                "end" => Ok(Value::Int(*end)),
                "inclusive" => Ok(Value::Bool(*inclusive)),
                _ if optional => Ok(Value::Ghost),
                _ => Err(self.make_vm_error(
                    "E305",
                    "PropertyError",
                    format!("range has no property `{name}`"),
                    None,
                )),
            },
            other => {
                if optional {
                    Ok(Value::Ghost)
                } else {
                    Err(self.make_vm_error(
                        "E305",
                        "PropertyError",
                        format!(
                            "cannot read property `{name}` on type `{}`",
                            other.type_name()
                        ),
                        None,
                    ))
                }
            }
        }
    }
}

enum StepOutcome {
    Continue,
    Return(Value),
    Throw(VmError),
}

fn resolve_slice_bounds(len: usize, start: i64, end: i64, inclusive: bool) -> (usize, usize) {
    let l = len as i64;
    let s = if start < 0 {
        (l + start).max(0)
    } else {
        start.min(l)
    };
    let raw_end = if end < 0 { l + end } else { end };
    let e = if inclusive {
        (raw_end + 1).clamp(0, l)
    } else {
        raw_end.clamp(0, l)
    };
    let su = s as usize;
    let eu = e as usize;
    if su >= eu {
        (0, 0)
    } else {
        (su, eu)
    }
}
