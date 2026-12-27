//! Bytecode compiler for the `cook` programming language.
//!
//! # Calling Convention (must match `vm.rs`)
//!
//! - **Ordinary functions** (`FnDecl`, `ExprKind::Fn`, static blueprint methods):
//!   Local slots `0..arity` hold parameters (when `has_rest` is true, slot
//!   `arity - 1` holds the rest `List`).
//! - **Non-static blueprint methods**:
//!   `"me"` is prepended to `proto.param_names` (`param_names.insert(0, "me")`),
//!   `proto.arity = 1 + params.len()`, and `proto.required_arity = 1 + req`.
//!   Slot `0` is always `me` (`ExprKind::Me` compiles to `GetLocal 0`, or a
//!   captured upvalue when referenced inside a nested closure). When invoking a
//!   `BoundMethod`, the VM simply prepends `receiver` to the argument list.
//!   No extra fields are required in `FnProto`, and closures inside methods
//!   capture `me` automatically as a regular upvalue.
//! - **Implicit return**:
//!   Every chunk and function body ends with `Ghost; Return`.
//!
//! # Stack Effect Convention (must match `vm.rs`)
//!
//! - `SetLocal`, `SetUpvalue`, `SetGlobal`: leave the assigned value on top of
//!   the stack (peek, do not pop) so chained assignments `a = b = 1` work.
//!   Callers emit `Pop` when discarding the result.
//! - `DefineGlobal`: pops the value from the stack.
//! - `SetProp`: `[..., obj, val]` -> pops both, pushes `val`.
//! - `SetIndex`: `[..., obj, idx, val]` -> pops all 3, pushes `val`.
//! - `ExportValue`: pops the value from the stack.
//! - `ListAppend`: `[..., list, val]` -> pops `val`, appends to `list`, leaves `list`.
//! - `ListExtend`: `[..., list, iter]` -> pops `iter`, extends `list`, leaves `list`.
//! - `MapInsert`: `[..., map, key, val]` -> pops `val` and `key`, inserts into `map`, leaves `map`.
//! - `MapExtend`: `[..., map, other]` -> pops `other`, merges into `map`, leaves `map`.
//! - `ToIter`: pops iterable, pushes `List`.
//! - `IterLen`: peeks list at top of stack, pushes its length as `Int`.
//! - `JumpIfGhost`: peeks top; jumps if `Ghost`, otherwise falls through leaving value on stack.
//! - `JumpIfFalse` / `JumpIfTrue`: pops top; jumps if falsy / truthy.
//! - `JumpIfFalsePeek` / `JumpIfTruePeek`: peeks top without popping; jumps if falsy / truthy.
//! - `CallSpread`: `[..., callee, args_list]` -> pops both, invokes `callee`, pushes result.
//! - `CallMethod` / `CallMethodOpt`: `[..., receiver, arg0..argN]` -> pops receiver and args, pushes result.
//! - `BuildBlueprint`: `[parent?, field_name_strs..., (method_name_str, is_static_bool, closure)...]` -> pushes `Blueprint`.
//! - `ImportModule`: pushes `Module`.
//! - `PushHandler(catch_ip, finally_ip)`: `u32::MAX` marks an absent handler.
//!   - For `catch`: VM unwinds stack to handler height, pushes the thrown error value, and jumps to `catch_ip`.
//!   - For `finally` (emitted as a separate outer handler with `catch_ip = u32::MAX`): VM saves the
//!     pending exception, unwinds stack to handler height without pushing the error, and jumps to
//!     `finally_ip`, which runs `finally_body` and executes `Rethrow`.
//!   - Normal exit emits `PopHandler`.
//! - `CloseUpvalue`: hoists top stack slot into a closed upvalue and pops it.

use crate::ast::{
    AssignOp, BinaryOp, BindingPattern, ExportKind, Expr, ExprKind, ImportKind, InterpPart,
    ListItem, MapEntry, MatchArm, MatchBody, MatchPattern, MethodDef, Param, Program, Stmt,
    StmtKind, UnaryOp,
};
use crate::bytecode::{Chunk, Constant, FnProto, OpCode, UpvalueDesc};
use crate::diagnostic::Diagnostic;
use crate::span::{SourceFile, Span};
use std::collections::HashMap;

const NO_HANDLER: u32 = u32::MAX;

/// Compile a parsed `Program` into executable bytecode `Chunk`.
pub fn compile(source: &SourceFile, program: &Program) -> Result<Chunk, Diagnostic> {
    let mut compiler = Compiler::new(source);
    for stmt in &program.stmts {
        compiler.compile_stmt(stmt)?;
    }
    compiler.emit_implicit_return(Span::dummy());
    let root = compiler.frames.pop().expect("root frame missing");
    Ok(root.chunk)
}

#[derive(Debug, Clone)]
struct Local {
    name: String,
    depth: usize,
    slot: u16,
    is_const: bool,
    is_captured: bool,
}

#[derive(Debug, Clone)]
struct Upvalue {
    is_local: bool,
    index: u16,
}

#[derive(Debug, Clone)]
struct LoopCtx {
    locals_len: usize,
    try_depth: usize,
    break_jumps: Vec<usize>,
    continue_jumps: Vec<usize>,
}

#[derive(Debug, Clone)]
struct TryCtx {
    handler_count: usize,
    locals_len: usize,
    finally_body: Option<Vec<Stmt>>,
}

struct FnCompiler {
    chunk: Chunk,
    locals: Vec<Local>,
    upvalues: Vec<Upvalue>,
    scope_depth: usize,
    stack_depth: usize,
    loops: Vec<LoopCtx>,
    tries: Vec<TryCtx>,
    is_script: bool,
}

impl FnCompiler {
    fn new(name: impl Into<String>, is_script: bool) -> Self {
        Self {
            chunk: Chunk::new(name),
            locals: Vec::new(),
            upvalues: Vec::new(),
            scope_depth: 0,
            stack_depth: 0,
            loops: Vec::new(),
            tries: Vec::new(),
            is_script,
        }
    }
}

struct Compiler<'a> {
    source: &'a SourceFile,
    frames: Vec<FnCompiler>,
    globals: HashMap<String, bool>, // name -> is_const
}

impl<'a> Compiler<'a> {
    fn new(source: &'a SourceFile) -> Self {
        let root_name = if source.name.is_empty() {
            "<script>".to_string()
        } else {
            source.name.clone()
        };
        Self {
            source,
            frames: vec![FnCompiler::new(root_name, true)],
            globals: HashMap::new(),
        }
    }

    fn err(&self, code: &'static str, msg: impl Into<String>, span: Span) -> Diagnostic {
        Diagnostic::error(code, msg, span, self.source.name.clone())
    }

    fn cur(&self) -> &FnCompiler {
        self.frames.last().expect("no active compiler frame")
    }

    fn cur_mut(&mut self) -> &mut FnCompiler {
        self.frames.last_mut().expect("no active compiler frame")
    }

    fn line_of(span: Span) -> usize {
        span.line.max(1)
    }

    fn emit_op(&mut self, op: OpCode, line: usize) {
        self.cur_mut().chunk.emit_op(op, line);
    }

    fn emit_u8(&mut self, v: u8, line: usize) {
        self.cur_mut().chunk.emit_u8(v, line);
    }

    fn emit_u16(&mut self, v: u16, line: usize) {
        self.cur_mut().chunk.emit_u16(v, line);
    }

    fn emit_u32(&mut self, v: u32, line: usize) {
        self.cur_mut().chunk.emit_u32(v, line);
    }

    fn emit_jump(&mut self, op: OpCode, line: usize) -> usize {
        self.cur_mut().chunk.emit_jump(op, line)
    }

    fn patch_jump(&mut self, patch_pos: usize, target_ip: usize) {
        self.cur_mut().chunk.patch_jump(patch_pos, target_ip);
    }

    fn patch_jump_here(&mut self, patch_pos: usize) {
        self.cur_mut().chunk.patch_jump_here(patch_pos);
    }

    fn current_ip(&self) -> usize {
        self.cur().chunk.code.len()
    }

    fn add_const(&mut self, c: Constant, span: Span) -> Result<u16, Diagnostic> {
        let frame = self.cur_mut();
        // Check deduplication first for simple constants so we only reject truly overflowing tables.
        for (i, existing) in frame.chunk.constants.iter().enumerate() {
            let same = match (existing, &c) {
                (Constant::Int(a), Constant::Int(b)) => a == b,
                (Constant::Float(a), Constant::Float(b)) => a.to_bits() == b.to_bits(),
                (Constant::Str(a), Constant::Str(b)) => a == b,
                _ => false,
            };
            if same {
                return Ok(i as u16);
            }
        }
        if frame.chunk.constants.len() >= u16::MAX as usize {
            return Err(self.err("E210", "too many constants in a single chunk", span));
        }
        Ok(frame.chunk.add_const(c))
    }

    fn add_str_const(&mut self, s: &str, span: Span) -> Result<u16, Diagnostic> {
        self.add_const(Constant::Str(s.to_string()), span)
    }

    fn emit_const(&mut self, c: Constant, span: Span) -> Result<(), Diagnostic> {
        let line = Self::line_of(span);
        let idx = self.add_const(c, span)?;
        self.emit_op(OpCode::Constant, line);
        self.emit_u16(idx, line);
        self.cur_mut().stack_depth += 1;
        Ok(())
    }

    fn emit_pop(&mut self, line: usize) {
        self.emit_op(OpCode::Pop, line);
        self.cur_mut().stack_depth = self.cur().stack_depth.saturating_sub(1);
    }

    fn emit_ghost(&mut self, line: usize) {
        self.emit_op(OpCode::Ghost, line);
        self.cur_mut().stack_depth += 1;
    }

    fn emit_implicit_return(&mut self, span: Span) {
        let line = Self::line_of(span);
        self.emit_ghost(line);
        self.emit_op(OpCode::Return, line);
        self.cur_mut().stack_depth = self.cur().stack_depth.saturating_sub(1);
    }

    fn is_global_scope(&self) -> bool {
        self.cur().is_script && self.cur().scope_depth == 0
    }

    fn begin_scope(&mut self) {
        self.cur_mut().scope_depth += 1;
    }

    fn end_scope(&mut self, line: usize) {
        let depth = self.cur().scope_depth;
        while let Some(last) = self.cur().locals.last() {
            if last.depth < depth {
                break;
            }
            let local = self.cur_mut().locals.pop().unwrap();
            if local.is_captured {
                self.emit_op(OpCode::CloseUpvalue, line);
            } else {
                self.emit_op(OpCode::Pop, line);
            }
            self.cur_mut().stack_depth = self.cur().stack_depth.saturating_sub(1);
        }
        self.cur_mut().scope_depth = depth.saturating_sub(1);
    }

    /// Emit `CloseUpvalue` or `Pop` for locals in `slice` in reverse order without
    /// modifying `self.cur().locals` (used for control-flow exit paths like `dip`/`skip`/`yeet`).
    fn emit_close_or_pop_slice(&mut self, slice: &[Local], line: usize) {
        for local in slice.iter().rev() {
            if local.is_captured {
                self.emit_op(OpCode::CloseUpvalue, line);
            } else {
                self.emit_op(OpCode::Pop, line);
            }
        }
    }

    /// Claim the value currently on top of the stack as a named (or hidden unnamed) local.
    fn add_local(&mut self, name: String, is_const: bool, span: Span) -> Result<u16, Diagnostic> {
        let depth = self.cur().scope_depth;
        if !name.is_empty() {
            for local in self.cur().locals.iter().rev() {
                if local.depth < depth {
                    break;
                }
                if local.name == name {
                    return Err(self.err(
                        "E203",
                        format!("variable `{name}` is already declared in this scope"),
                        span,
                    ));
                }
            }
        }
        let stack_depth = self.cur().stack_depth;
        debug_assert!(stack_depth > 0, "add_local called with empty operand stack");
        let slot_usize = stack_depth - 1;
        if slot_usize > u16::MAX as usize {
            return Err(self.err("E210", "too many local variables in function", span));
        }
        let slot = slot_usize as u16;
        self.cur_mut().locals.push(Local {
            name,
            depth,
            slot,
            is_const,
            is_captured: false,
        });
        Ok(slot)
    }

    fn resolve_local(&self, frame_idx: usize, name: &str) -> Option<(u16, bool)> {
        for local in self.frames[frame_idx].locals.iter().rev() {
            if !local.name.is_empty() && local.name == name {
                return Some((local.slot, local.is_const));
            }
        }
        None
    }

    fn add_upvalue(
        &mut self,
        frame_idx: usize,
        is_local: bool,
        index: u16,
        span: Span,
    ) -> Result<u16, Diagnostic> {
        let frame = &mut self.frames[frame_idx];
        for (i, uv) in frame.upvalues.iter().enumerate() {
            if uv.is_local == is_local && uv.index == index {
                return Ok(i as u16);
            }
        }
        if frame.upvalues.len() >= u16::MAX as usize {
            return Err(self.err("E210", "too many captured variables in closure", span));
        }
        let idx = frame.upvalues.len() as u16;
        frame.upvalues.push(Upvalue { is_local, index });
        Ok(idx)
    }

    fn resolve_upvalue(
        &mut self,
        frame_idx: usize,
        name: &str,
        span: Span,
    ) -> Result<Option<(u16, bool)>, Diagnostic> {
        if frame_idx == 0 {
            return Ok(None);
        }
        let parent = frame_idx - 1;
        // Check if variable is a local in the immediately enclosing frame.
        let found_local = self.frames[parent]
            .locals
            .iter()
            .enumerate()
            .rev()
            .find(|(_, l)| !l.name.is_empty() && l.name == name)
            .map(|(i, l)| (i, l.slot, l.is_const));
        if let Some((local_vec_idx, slot, is_const)) = found_local {
            self.frames[parent].locals[local_vec_idx].is_captured = true;
            let uv_idx = self.add_upvalue(frame_idx, true, slot, span)?;
            return Ok(Some((uv_idx, is_const)));
        }
        // Otherwise recursively resolve from an outer frame.
        if let Some((parent_uv, is_const)) = self.resolve_upvalue(parent, name, span)? {
            let uv_idx = self.add_upvalue(frame_idx, false, parent_uv, span)?;
            return Ok(Some((uv_idx, is_const)));
        }
        Ok(None)
    }

    fn emit_get_var(&mut self, name: &str, span: Span) -> Result<(), Diagnostic> {
        let line = Self::line_of(span);
        let frame_idx = self.frames.len() - 1;
        if let Some((slot, _)) = self.resolve_local(frame_idx, name) {
            self.emit_op(OpCode::GetLocal, line);
            self.emit_u16(slot, line);
            self.cur_mut().stack_depth += 1;
            return Ok(());
        }
        if let Some((uv_idx, _)) = self.resolve_upvalue(frame_idx, name, span)? {
            self.emit_op(OpCode::GetUpvalue, line);
            self.emit_u16(uv_idx, line);
            self.cur_mut().stack_depth += 1;
            return Ok(());
        }
        let name_idx = self.add_str_const(name, span)?;
        self.emit_op(OpCode::GetGlobal, line);
        self.emit_u16(name_idx, line);
        self.cur_mut().stack_depth += 1;
        Ok(())
    }

    fn emit_define_global(&mut self, name: &str, is_const: bool, span: Span) -> Result<(), Diagnostic> {
        let line = Self::line_of(span);
        let name_idx = self.add_str_const(name, span)?;
        self.emit_op(OpCode::DefineGlobal, line);
        self.emit_u16(name_idx, line);
        self.emit_u8(u8::from(is_const), line);
        self.cur_mut().stack_depth = self.cur().stack_depth.saturating_sub(1);
        self.globals.insert(name.to_string(), is_const);
        Ok(())
    }

    /// Define the value currently on top of the stack as either a global or local binding.
    fn define_top_var(&mut self, name: &str, is_const: bool, span: Span) -> Result<(), Diagnostic> {
        if self.is_global_scope() {
            self.emit_define_global(name, is_const, span)
        } else {
            self.add_local(name.to_string(), is_const, span)?;
            Ok(())
        }
    }

    // -----------------------------------------------------------------------
    // Statements
    // -----------------------------------------------------------------------

    fn compile_stmt(&mut self, stmt: &Stmt) -> Result<(), Diagnostic> {
        let span = stmt.span;
        let line = Self::line_of(span);
        match &stmt.kind {
            StmtKind::VarDecl {
                pattern,
                is_const,
                init,
                ..
            } => {
                self.compile_var_decl(pattern, *is_const, init, span)?;
            }

            StmtKind::FnDecl {
                name,
                params,
                is_async,
                body,
                ..
            } => {
                self.compile_fn_decl(name, params, *is_async, body, span)?;
            }

            StmtKind::BlueprintDecl {
                name,
                fields,
                parent,
                methods,
            } => {
                self.compile_blueprint(name, fields, parent.as_deref(), methods, span)?;
            }

            StmtKind::If {
                cond,
                then_body,
                else_ifs,
                else_body,
            } => {
                self.compile_if(cond, then_body, else_ifs, else_body.as_deref(), span)?;
            }

            StmtKind::ForIn {
                index_var,
                item_var,
                iterable,
                body,
            } => {
                self.compile_for_in(index_var.as_deref(), item_var, iterable, body, span)?;
            }

            StmtKind::While { cond, body } => {
                self.compile_while(cond, body, span)?;
            }

            StmtKind::Return(expr_opt) => {
                self.compile_return(expr_opt.as_ref(), span)?;
            }

            StmtKind::Break => {
                self.compile_break(span)?;
            }

            StmtKind::Continue => {
                self.compile_continue(span)?;
            }

            StmtKind::Throw(expr) => {
                self.compile_expr(expr)?;
                self.emit_op(OpCode::Throw, line);
                self.cur_mut().stack_depth = self.cur().stack_depth.saturating_sub(1);
            }

            StmtKind::TryCatch {
                try_body,
                catch_var,
                catch_body,
                finally_body,
            } => {
                self.compile_try_catch(
                    try_body,
                    catch_var.as_deref(),
                    catch_body.as_deref(),
                    finally_body.as_deref(),
                    span,
                )?;
            }

            StmtKind::Import { source, kind } => {
                self.compile_import(source, kind, span)?;
            }

            StmtKind::Export(kind) => {
                self.compile_export(kind, span)?;
            }

            StmtKind::Block(stmts) => {
                self.begin_scope();
                for s in stmts {
                    self.compile_stmt(s)?;
                }
                self.end_scope(line);
            }

            StmtKind::Expr(expr) => {
                self.compile_expr(expr)?;
                self.emit_pop(line);
            }
        }
        Ok(())
    }

    fn compile_block_stmts(&mut self, stmts: &[Stmt], line: usize) -> Result<(), Diagnostic> {
        self.begin_scope();
        for s in stmts {
            self.compile_stmt(s)?;
        }
        self.end_scope(line);
        Ok(())
    }

    fn compile_var_decl(
        &mut self,
        pattern: &BindingPattern,
        is_const: bool,
        init: &Expr,
        span: Span,
    ) -> Result<(), Diagnostic> {
        let line = Self::line_of(span);
        match pattern {
            BindingPattern::Ident(name) => {
                self.compile_expr(init)?;
                self.define_top_var(name, is_const, span)?;
            }

            BindingPattern::List(names) => {
                self.compile_expr(init)?;
                let tmp_slot = self.add_local(String::new(), true, span)?;
                for (i, name) in names.iter().enumerate() {
                    self.emit_op(OpCode::GetLocal, line);
                    self.emit_u16(tmp_slot, line);
                    self.cur_mut().stack_depth += 1;
                    self.emit_const(Constant::Int(i as i64), span)?;
                    self.emit_op(OpCode::GetIndexOpt, line);
                    self.cur_mut().stack_depth -= 1;
                    self.define_top_var(name, is_const, span)?;
                }
                if self.is_global_scope() {
                    // Remove the temporary `$destr` value now that all globals are defined.
                    self.cur_mut().locals.pop();
                    self.emit_pop(line);
                }
            }

            BindingPattern::Map(entries) => {
                self.compile_expr(init)?;
                let tmp_slot = self.add_local(String::new(), true, span)?;
                for (key, local_name) in entries {
                    let key_idx = self.add_str_const(key, span)?;
                    self.emit_op(OpCode::GetLocal, line);
                    self.emit_u16(tmp_slot, line);
                    self.cur_mut().stack_depth += 1;
                    self.emit_op(OpCode::GetPropOpt, line);
                    self.emit_u16(key_idx, line);
                    self.define_top_var(local_name, is_const, span)?;
                }
                if self.is_global_scope() {
                    self.cur_mut().locals.pop();
                    self.emit_pop(line);
                }
            }
        }
        Ok(())
    }

    fn compile_fn_decl(
        &mut self,
        name: &str,
        params: &[Param],
        is_async: bool,
        body: &[Stmt],
        span: Span,
    ) -> Result<(), Diagnostic> {
        let line = Self::line_of(span);
        if self.is_global_scope() {
            self.compile_closure(name, params, is_async, false, body, span)?;
            self.emit_define_global(name, false, span)?;
        } else {
            // Pre-declare the local slot so recursive calls inside `body` capture it as an upvalue.
            self.emit_ghost(line);
            let slot = self.add_local(name.to_string(), false, span)?;
            self.compile_closure(name, params, is_async, false, body, span)?;
            self.emit_op(OpCode::SetLocal, line);
            self.emit_u16(slot, line);
            self.emit_pop(line);
        }
        Ok(())
    }

    fn compile_closure(
        &mut self,
        name: &str,
        params: &[Param],
        is_async: bool,
        is_method: bool,
        body: &[Stmt],
        span: Span,
    ) -> Result<(), Diagnostic> {
        // Validate rest parameter placement and gather metadata.
        let mut has_rest = false;
        let mut required_params = 0usize;
        let mut defaults_count = 0usize;
        for (i, p) in params.iter().enumerate() {
            if p.rest {
                if i + 1 != params.len() {
                    return Err(self.err(
                        "E205",
                        "rest parameter must be the last parameter",
                        p.span,
                    ));
                }
                has_rest = true;
            } else if p.default.is_some() {
                defaults_count += 1;
            } else if defaults_count == 0 {
                required_params += 1;
            }
        }

        let me_offset = usize::from(is_method);
        let mut param_names = Vec::with_capacity(me_offset + params.len());
        if is_method {
            param_names.push("me".to_string());
        }
        for p in params {
            param_names.push(p.name.clone());
        }
        let arity = param_names.len();
        let required_arity = me_offset + required_params;

        // Push a fresh compiler frame for the function body.
        self.frames.push(FnCompiler::new(name, false));
        self.begin_scope();

        if is_method {
            // Slot 0 is always `me` for non-static blueprint methods.
            self.cur_mut().stack_depth += 1;
            self.add_local("me".to_string(), true, span)?;
        }

        for p in params {
            self.cur_mut().stack_depth += 1;
            self.add_local(p.name.clone(), false, p.span)?;
        }

        // Emit default parameter guards (if parameter slot holds Ghost, evaluate default).
        for (i, p) in params.iter().enumerate() {
            if let Some(ref default_expr) = p.default {
                let slot = (me_offset + i) as u16;
                let pline = Self::line_of(p.span);
                self.emit_op(OpCode::GetLocal, pline);
                self.emit_u16(slot, pline);
                self.cur_mut().stack_depth += 1;

                let set_jump = self.emit_jump(OpCode::JumpIfGhost, pline);
                let ok_jump = self.emit_jump(OpCode::Jump, pline);

                self.patch_jump_here(set_jump);
                self.emit_pop(pline); // pop peeked Ghost
                self.compile_expr(default_expr)?;
                self.emit_op(OpCode::SetLocal, pline);
                self.emit_u16(slot, pline);

                self.patch_jump_here(ok_jump);
                self.emit_pop(pline); // pop non-ghost or assigned default
            }
        }

        for stmt in body {
            self.compile_stmt(stmt)?;
        }
        self.emit_implicit_return(span);

        let fn_frame = self.frames.pop().expect("function frame missing");
        let upvalues_meta: Vec<UpvalueDesc> = fn_frame
            .upvalues
            .iter()
            .map(|u| UpvalueDesc {
                is_local: u.is_local,
                index: u.index,
            })
            .collect();

        let proto = FnProto {
            name: name.to_string(),
            arity,
            required_arity,
            has_rest,
            defaults_count,
            is_async,
            param_names,
            upvalues: upvalues_meta.clone(),
            chunk: fn_frame.chunk,
        };

        let line = Self::line_of(span);
        let fn_idx = self.add_const(Constant::Fn(proto), span)?;
        self.emit_op(OpCode::Closure, line);
        self.emit_u16(fn_idx, line);
        for uv in &upvalues_meta {
            self.emit_u8(u8::from(uv.is_local), line);
            self.emit_u16(uv.index, line);
        }
        self.cur_mut().stack_depth += 1;
        Ok(())
    }

    fn compile_blueprint(
        &mut self,
        name: &str,
        fields: &[Param],
        parent: Option<&str>,
        methods: &[MethodDef],
        span: Span,
    ) -> Result<(), Diagnostic> {
        let line = Self::line_of(span);
        let has_parent = u8::from(parent.is_some());
        if let Some(parent_name) = parent {
            self.emit_get_var(parent_name, span)?;
        }

        for field in fields {
            self.emit_const(Constant::Str(field.name.clone()), field.span)?;
        }

        for method in methods {
            let mline = Self::line_of(method.span);
            self.emit_const(Constant::Str(method.name.clone()), method.span)?;
            if method.is_static {
                self.emit_op(OpCode::True, mline);
            } else {
                self.emit_op(OpCode::False, mline);
            }
            self.cur_mut().stack_depth += 1;

            let full_name = format!("{}.{}", name, method.name);
            self.compile_closure(
                &full_name,
                &method.params,
                method.is_async,
                !method.is_static,
                &method.body,
                method.span,
            )?;
        }

        let name_idx = self.add_str_const(name, span)?;
        if fields.len() > u16::MAX as usize || methods.len() > u16::MAX as usize {
            return Err(self.err("E210", "too many fields or methods in blueprint", span));
        }
        self.emit_op(OpCode::BuildBlueprint, line);
        self.emit_u16(name_idx, line);
        self.emit_u16(fields.len() as u16, line);
        self.emit_u16(methods.len() as u16, line);
        self.emit_u8(has_parent, line);

        let popped = usize::from(has_parent != 0) + fields.len() + methods.len() * 3;
        self.cur_mut().stack_depth = self.cur().stack_depth.saturating_sub(popped) + 1;

        self.define_top_var(name, false, span)?;
        Ok(())
    }

    fn compile_if(
        &mut self,
        cond: &Expr,
        then_body: &[Stmt],
        else_ifs: &[(Expr, Vec<Stmt>)],
        else_body: Option<&[Stmt]>,
        span: Span,
    ) -> Result<(), Diagnostic> {
        let line = Self::line_of(span);
        self.compile_expr(cond)?;
        let mut false_jump = self.emit_jump(OpCode::JumpIfFalse, Self::line_of(cond.span));
        self.cur_mut().stack_depth = self.cur().stack_depth.saturating_sub(1);

        let mut end_jumps = Vec::new();
        self.compile_block_stmts(then_body, line)?;
        end_jumps.push(self.emit_jump(OpCode::Jump, line));

        self.patch_jump_here(false_jump);
        for (ei_cond, ei_body) in else_ifs {
            let ei_line = Self::line_of(ei_cond.span);
            self.compile_expr(ei_cond)?;
            false_jump = self.emit_jump(OpCode::JumpIfFalse, ei_line);
            self.cur_mut().stack_depth = self.cur().stack_depth.saturating_sub(1);

            self.compile_block_stmts(ei_body, ei_line)?;
            end_jumps.push(self.emit_jump(OpCode::Jump, ei_line));
            self.patch_jump_here(false_jump);
        }

        if let Some(eb) = else_body {
            self.compile_block_stmts(eb, line)?;
        }

        for ej in end_jumps {
            self.patch_jump_here(ej);
        }
        Ok(())
    }

    fn compile_while(&mut self, cond: &Expr, body: &[Stmt], span: Span) -> Result<(), Diagnostic> {
        let line = Self::line_of(span);
        let loop_start = self.current_ip();

        self.compile_expr(cond)?;
        let exit_jump = self.emit_jump(OpCode::JumpIfFalse, Self::line_of(cond.span));
        self.cur_mut().stack_depth = self.cur().stack_depth.saturating_sub(1);

        let locals_len = self.cur().locals.len();
        let try_depth = self.cur().tries.len();
        self.cur_mut().loops.push(LoopCtx {
            locals_len,
            try_depth,
            break_jumps: Vec::new(),
            continue_jumps: Vec::new(),
        });

        self.compile_block_stmts(body, line)?;

        let loop_ctx = self.cur_mut().loops.pop().expect("loop ctx missing");
        for cj in loop_ctx.continue_jumps {
            self.patch_jump(cj, loop_start);
        }

        self.emit_op(OpCode::Jump, line);
        self.emit_u32(loop_start as u32, line);

        let end_ip = self.current_ip();
        self.patch_jump(exit_jump, end_ip);
        for bj in loop_ctx.break_jumps {
            self.patch_jump(bj, end_ip);
        }
        Ok(())
    }

    fn compile_for_in(
        &mut self,
        index_var: Option<&str>,
        item_var: &str,
        iterable: &Expr,
        body: &[Stmt],
        span: Span,
    ) -> Result<(), Diagnostic> {
        let line = Self::line_of(span);
        self.begin_scope();

        // Hidden iteration state locals: `$iter`, `$idx`, `$len`.
        self.compile_expr(iterable)?;
        self.emit_op(OpCode::ToIter, Self::line_of(iterable.span));
        let iter_slot = self.add_local(String::new(), true, span)?;

        self.emit_const(Constant::Int(0), span)?;
        let idx_slot = self.add_local(String::new(), false, span)?;

        self.emit_op(OpCode::GetLocal, line);
        self.emit_u16(iter_slot, line);
        self.cur_mut().stack_depth += 1;
        self.emit_op(OpCode::IterLen, line);
        self.cur_mut().stack_depth += 1;
        // `IterLen` peeks the list and leaves it underneath the pushed length.
        self.emit_op(OpCode::Swap, line);
        self.emit_pop(line);
        let len_slot = self.add_local(String::new(), true, span)?;

        let loop_start = self.current_ip();
        self.emit_op(OpCode::GetLocal, line);
        self.emit_u16(idx_slot, line);
        self.cur_mut().stack_depth += 1;
        self.emit_op(OpCode::GetLocal, line);
        self.emit_u16(len_slot, line);
        self.cur_mut().stack_depth += 1;
        self.emit_op(OpCode::Lt, line);
        self.cur_mut().stack_depth -= 1;
        let exit_jump = self.emit_jump(OpCode::JumpIfFalse, line);
        self.cur_mut().stack_depth = self.cur().stack_depth.saturating_sub(1);

        let locals_len = self.cur().locals.len();
        let try_depth = self.cur().tries.len();
        self.cur_mut().loops.push(LoopCtx {
            locals_len,
            try_depth,
            break_jumps: Vec::new(),
            continue_jumps: Vec::new(),
        });

        // Per-iteration scope gives closures inside the loop a fresh binding per iteration.
        self.begin_scope();
        if let Some(idx_name) = index_var {
            self.emit_op(OpCode::GetLocal, line);
            self.emit_u16(idx_slot, line);
            self.cur_mut().stack_depth += 1;
            self.add_local(idx_name.to_string(), false, span)?;
        }

        self.emit_op(OpCode::GetLocal, line);
        self.emit_u16(iter_slot, line);
        self.cur_mut().stack_depth += 1;
        self.emit_op(OpCode::GetLocal, line);
        self.emit_u16(idx_slot, line);
        self.cur_mut().stack_depth += 1;
        self.emit_op(OpCode::GetIndex, line);
        self.cur_mut().stack_depth -= 1;
        self.add_local(item_var.to_string(), false, span)?;

        for stmt in body {
            self.compile_stmt(stmt)?;
        }
        self.end_scope(line);

        let loop_ctx = self.cur_mut().loops.pop().expect("loop ctx missing");
        let continue_ip = self.current_ip();
        for cj in loop_ctx.continue_jumps {
            self.patch_jump(cj, continue_ip);
        }

        // Increment `$idx`.
        self.emit_op(OpCode::GetLocal, line);
        self.emit_u16(idx_slot, line);
        self.cur_mut().stack_depth += 1;
        self.emit_const(Constant::Int(1), span)?;
        self.emit_op(OpCode::Add, line);
        self.cur_mut().stack_depth -= 1;
        self.emit_op(OpCode::SetLocal, line);
        self.emit_u16(idx_slot, line);
        self.emit_pop(line);

        self.emit_op(OpCode::Jump, line);
        self.emit_u32(loop_start as u32, line);

        let end_ip = self.current_ip();
        self.patch_jump(exit_jump, end_ip);
        for bj in loop_ctx.break_jumps {
            self.patch_jump(bj, end_ip);
        }

        self.end_scope(line);
        Ok(())
    }

    fn unwind_tries_and_locals_to(
        &mut self,
        target_try_depth: usize,
        target_locals_len: usize,
        line: usize,
    ) -> Result<(), Diagnostic> {
        let saved_tries = self.cur().tries.clone();
        let saved_locals = self.cur().locals.clone();
        let saved_stack_depth = self.cur().stack_depth;
        let saved_scope_depth = self.cur().scope_depth;

        let mut cur_locals_len = saved_locals.len();
        let mut try_idx = saved_tries.len();
        while try_idx > target_try_depth {
            try_idx -= 1;
            let try_ctx = &saved_tries[try_idx];
            if cur_locals_len > try_ctx.locals_len {
                self.emit_close_or_pop_slice(&saved_locals[try_ctx.locals_len..cur_locals_len], line);
                cur_locals_len = try_ctx.locals_len;
            }
            for _ in 0..try_ctx.handler_count {
                self.emit_op(OpCode::PopHandler, line);
            }
            if let Some(ref fb) = try_ctx.finally_body {
                // Temporarily expose only tries strictly outside `try_idx` while compiling `finally`.
                self.cur_mut().tries.truncate(try_idx);
                self.cur_mut().locals.truncate(cur_locals_len);
                self.cur_mut().stack_depth = saved_stack_depth;
                self.compile_block_stmts(fb, line)?;
            }
        }

        if cur_locals_len > target_locals_len {
            self.emit_close_or_pop_slice(&saved_locals[target_locals_len..cur_locals_len], line);
        }

        // Restore compiler tracking state for subsequent code after this jump.
        self.cur_mut().tries = saved_tries;
        self.cur_mut().locals = saved_locals;
        self.cur_mut().stack_depth = saved_stack_depth;
        self.cur_mut().scope_depth = saved_scope_depth;
        Ok(())
    }

    fn compile_return(&mut self, expr_opt: Option<&Expr>, span: Span) -> Result<(), Diagnostic> {
        let line = Self::line_of(span);
        if self.cur().is_script {
            return Err(self.err("E207", "cannot `yeet` outside a `cook` function", span));
        }
        match expr_opt {
            Some(expr) => self.compile_expr(expr)?,
            None => self.emit_ghost(line),
        }

        let has_finally = self.cur().tries.iter().any(|t| t.finally_body.is_some());
        if has_finally {
            // Preserve the return value across finally cleanup blocks.
            let ret_slot = (self.cur().stack_depth - 1) as u16;
            let depth = self.cur().scope_depth;
            self.cur_mut().locals.push(Local {
                name: String::new(),
                depth,
                slot: ret_slot,
                is_const: true,
                is_captured: false,
            });
            let saved_tries = self.cur().tries.clone();
            let saved_locals = self.cur().locals.clone();
            let saved_stack_depth = self.cur().stack_depth;
            let saved_scope_depth = self.cur().scope_depth;

            for try_idx in (0..saved_tries.len()).rev() {
                let try_ctx = &saved_tries[try_idx];
                for _ in 0..try_ctx.handler_count {
                    self.emit_op(OpCode::PopHandler, line);
                }
                if let Some(ref fb) = try_ctx.finally_body {
                    self.cur_mut().tries.truncate(try_idx);
                    self.compile_block_stmts(fb, line)?;
                }
            }

            self.cur_mut().tries = saved_tries;
            self.cur_mut().locals = saved_locals;
            self.cur_mut().stack_depth = saved_stack_depth;
            self.cur_mut().scope_depth = saved_scope_depth;

            self.emit_op(OpCode::GetLocal, line);
            self.emit_u16(ret_slot, line);
            self.cur_mut().locals.pop();
            self.cur_mut().stack_depth = self.cur().stack_depth.saturating_sub(1);
        } else {
            let active_handlers: usize = self.cur().tries.iter().map(|t| t.handler_count).sum();
            for _ in 0..active_handlers {
                self.emit_op(OpCode::PopHandler, line);
            }
            self.cur_mut().stack_depth = self.cur().stack_depth.saturating_sub(1);
        }

        self.emit_op(OpCode::Return, line);
        Ok(())
    }

    fn compile_break(&mut self, span: Span) -> Result<(), Diagnostic> {
        let line = Self::line_of(span);
        let Some((target_try_depth, target_locals_len)) =
            self.cur().loops.last().map(|l| (l.try_depth, l.locals_len))
        else {
            return Err(self.err("E208", "cannot `dip` outside a loop", span));
        };
        self.unwind_tries_and_locals_to(target_try_depth, target_locals_len, line)?;
        let patch = self.emit_jump(OpCode::Jump, line);
        self.cur_mut()
            .loops
            .last_mut()
            .unwrap()
            .break_jumps
            .push(patch);
        Ok(())
    }

    fn compile_continue(&mut self, span: Span) -> Result<(), Diagnostic> {
        let line = Self::line_of(span);
        let Some((target_try_depth, target_locals_len)) =
            self.cur().loops.last().map(|l| (l.try_depth, l.locals_len))
        else {
            return Err(self.err("E209", "cannot `skip` outside a loop", span));
        };
        self.unwind_tries_and_locals_to(target_try_depth, target_locals_len, line)?;
        let patch = self.emit_jump(OpCode::Jump, line);
        self.cur_mut()
            .loops
            .last_mut()
            .unwrap()
            .continue_jumps
            .push(patch);
        Ok(())
    }

    fn compile_try_catch(
        &mut self,
        try_body: &[Stmt],
        catch_var: Option<&str>,
        catch_body: Option<&[Stmt]>,
        finally_body: Option<&[Stmt]>,
        span: Span,
    ) -> Result<(), Diagnostic> {
        let line = Self::line_of(span);
        let locals_len = self.cur().locals.len();

        match (catch_body, finally_body) {
            (None, None) => {
                self.compile_block_stmts(try_body, line)?;
            }

            (Some(cb), None) => {
                self.emit_op(OpCode::PushHandler, line);
                let catch_patch = self.current_ip();
                self.emit_u32(NO_HANDLER, line);
                self.emit_u32(NO_HANDLER, line);

                self.cur_mut().tries.push(TryCtx {
                    handler_count: 1,
                    locals_len,
                    finally_body: None,
                });
                self.compile_block_stmts(try_body, line)?;
                self.cur_mut().tries.pop();

                self.emit_op(OpCode::PopHandler, line);
                let end_jump = self.emit_jump(OpCode::Jump, line);

                // Catch target: VM unwinds to handler height and pushes error value.
                let catch_ip = self.current_ip();
                self.patch_jump(catch_patch, catch_ip);
                self.compile_catch_body(catch_var, cb, span)?;

                self.patch_jump_here(end_jump);
            }

            (None, Some(fb)) => {
                self.emit_op(OpCode::PushHandler, line);
                self.emit_u32(NO_HANDLER, line);
                let finally_patch = self.current_ip();
                self.emit_u32(NO_HANDLER, line);

                self.cur_mut().tries.push(TryCtx {
                    handler_count: 1,
                    locals_len,
                    finally_body: Some(fb.to_vec()),
                });
                self.compile_block_stmts(try_body, line)?;
                self.cur_mut().tries.pop();

                self.emit_op(OpCode::PopHandler, line);
                self.compile_block_stmts(fb, line)?;
                let end_jump = self.emit_jump(OpCode::Jump, line);

                // Exception path: run finally body then rethrow.
                let finally_ip = self.current_ip();
                self.patch_jump(finally_patch, finally_ip);
                self.compile_block_stmts(fb, line)?;
                self.emit_op(OpCode::Rethrow, line);

                self.patch_jump_here(end_jump);
            }

            (Some(cb), Some(fb)) => {
                // Outer handler catches exceptions escaping either `try` or `catch` so `finally` always runs.
                self.emit_op(OpCode::PushHandler, line);
                self.emit_u32(NO_HANDLER, line);
                let finally_patch = self.current_ip();
                self.emit_u32(NO_HANDLER, line);

                self.emit_op(OpCode::PushHandler, line);
                let catch_patch = self.current_ip();
                self.emit_u32(NO_HANDLER, line);
                self.emit_u32(NO_HANDLER, line);

                self.cur_mut().tries.push(TryCtx {
                    handler_count: 2,
                    locals_len,
                    finally_body: Some(fb.to_vec()),
                });
                self.compile_block_stmts(try_body, line)?;
                self.cur_mut().tries.pop();

                // Normal exit from `try`: pop inner catch handler and skip catch block.
                self.emit_op(OpCode::PopHandler, line);
                let after_catch_jump = self.emit_jump(OpCode::Jump, line);

                // Catch handler: only outer finally handler remains active while `cb` runs.
                let catch_ip = self.current_ip();
                self.patch_jump(catch_patch, catch_ip);
                self.cur_mut().tries.push(TryCtx {
                    handler_count: 1,
                    locals_len,
                    finally_body: Some(fb.to_vec()),
                });
                self.compile_catch_body(catch_var, cb, span)?;
                self.cur_mut().tries.pop();

                // Both normal `try` exit and completed `catch` converge here.
                self.patch_jump_here(after_catch_jump);
                self.emit_op(OpCode::PopHandler, line);
                self.compile_block_stmts(fb, line)?;
                let end_jump = self.emit_jump(OpCode::Jump, line);

                // Uncaught exception path (from `catch` throwing or rethrowing): run `finally` then `Rethrow`.
                let finally_ip = self.current_ip();
                self.patch_jump(finally_patch, finally_ip);
                self.compile_block_stmts(fb, line)?;
                self.emit_op(OpCode::Rethrow, line);

                self.patch_jump_here(end_jump);
            }
        }
        Ok(())
    }

    fn compile_catch_body(
        &mut self,
        catch_var: Option<&str>,
        body: &[Stmt],
        span: Span,
    ) -> Result<(), Diagnostic> {
        let line = Self::line_of(span);
        self.begin_scope();
        // VM pushed the thrown error value onto the stack.
        self.cur_mut().stack_depth += 1;
        if let Some(var_name) = catch_var {
            self.add_local(var_name.to_string(), false, span)?;
        } else {
            self.emit_pop(line);
        }
        for stmt in body {
            self.compile_stmt(stmt)?;
        }
        self.end_scope(line);
        Ok(())
    }

    fn compile_import(&mut self, source: &str, kind: &ImportKind, span: Span) -> Result<(), Diagnostic> {
        let line = Self::line_of(span);
        let src_idx = self.add_str_const(source, span)?;
        self.emit_op(OpCode::ImportModule, line);
        self.emit_u16(src_idx, line);
        self.cur_mut().stack_depth += 1;

        match kind {
            ImportKind::Default { alias } => {
                let name = match alias {
                    Some(a) => a.clone(),
                    None => module_stem(source),
                };
                self.define_top_var(&name, false, span)?;
            }

            ImportKind::Named { items } => {
                let mod_slot = self.add_local(String::new(), true, span)?;
                for (orig, alias) in items {
                    let local_name = alias.as_deref().unwrap_or(orig);
                    let orig_idx = self.add_str_const(orig, span)?;
                    self.emit_op(OpCode::GetLocal, line);
                    self.emit_u16(mod_slot, line);
                    self.cur_mut().stack_depth += 1;
                    self.emit_op(OpCode::GetProp, line);
                    self.emit_u16(orig_idx, line);
                    self.define_top_var(local_name, false, span)?;
                }
                if self.is_global_scope() {
                    self.cur_mut().locals.pop();
                    self.emit_pop(line);
                }
            }
        }
        Ok(())
    }

    fn compile_export(&mut self, kind: &ExportKind, span: Span) -> Result<(), Diagnostic> {
        let line = Self::line_of(span);
        match kind {
            ExportKind::Stmt(inner) => {
                self.compile_stmt(inner)?;
                let mut names = Vec::new();
                match &inner.kind {
                    StmtKind::VarDecl { pattern, .. } => match pattern {
                        BindingPattern::Ident(n) => names.push(n.clone()),
                        BindingPattern::List(ns) => names.extend(ns.iter().cloned()),
                        BindingPattern::Map(entries) => {
                            for (_, local) in entries {
                                names.push(local.clone());
                            }
                        }
                    },
                    StmtKind::FnDecl { name, .. } | StmtKind::BlueprintDecl { name, .. } => {
                        names.push(name.clone());
                    }
                    _ => {
                        return Err(self.err(
                            "E206",
                            "only `lowkey`, `deadass`, `cook`, and `blueprint` declarations can be exported",
                            inner.span,
                        ));
                    }
                }
                for name in names {
                    self.emit_get_var(&name, span)?;
                    let name_idx = self.add_str_const(&name, span)?;
                    self.emit_op(OpCode::ExportValue, line);
                    self.emit_u16(name_idx, line);
                    self.cur_mut().stack_depth = self.cur().stack_depth.saturating_sub(1);
                }
            }

            ExportKind::Names(names) => {
                for name in names {
                    self.emit_get_var(name, span)?;
                    let name_idx = self.add_str_const(name, span)?;
                    self.emit_op(OpCode::ExportValue, line);
                    self.emit_u16(name_idx, line);
                    self.cur_mut().stack_depth = self.cur().stack_depth.saturating_sub(1);
                }
            }
        }
        Ok(())
    }

    // -----------------------------------------------------------------------
    // Expressions
    // -----------------------------------------------------------------------

    fn compile_expr(&mut self, expr: &Expr) -> Result<(), Diagnostic> {
        let span = expr.span;
        let line = Self::line_of(span);
        match &expr.kind {
            ExprKind::Int(v) => self.emit_const(Constant::Int(*v), span)?,
            ExprKind::Float(v) => self.emit_const(Constant::Float(*v), span)?,
            ExprKind::Bool(true) => {
                self.emit_op(OpCode::True, line);
                self.cur_mut().stack_depth += 1;
            }
            ExprKind::Bool(false) => {
                self.emit_op(OpCode::False, line);
                self.cur_mut().stack_depth += 1;
            }
            ExprKind::Ghost => self.emit_ghost(line),
            ExprKind::Str(s) => self.emit_const(Constant::Str(s.clone()), span)?,

            ExprKind::InterpStr(parts) => {
                if parts.is_empty() {
                    self.emit_const(Constant::Str(String::new()), span)?;
                } else if parts.len() == 1 {
                    match &parts[0] {
                        InterpPart::Literal(s) => {
                            self.emit_const(Constant::Str(s.clone()), span)?;
                        }
                        InterpPart::Expr(e) => {
                            self.compile_expr(e)?;
                            self.emit_op(OpCode::ConcatStr, line);
                            self.emit_u16(1, line);
                        }
                    }
                } else {
                    if parts.len() > u16::MAX as usize {
                        return Err(self.err("E210", "too many interpolation parts in string", span));
                    }
                    for part in parts {
                        match part {
                            InterpPart::Literal(s) => {
                                self.emit_const(Constant::Str(s.clone()), span)?;
                            }
                            InterpPart::Expr(e) => self.compile_expr(e)?,
                        }
                    }
                    self.emit_op(OpCode::ConcatStr, line);
                    self.emit_u16(parts.len() as u16, line);
                    self.cur_mut().stack_depth =
                        self.cur().stack_depth.saturating_sub(parts.len()) + 1;
                }
            }

            ExprKind::Ident(name) => self.emit_get_var(name, span)?,

            ExprKind::Me => {
                let frame_idx = self.frames.len() - 1;
                if let Some((slot, _)) = self.resolve_local(frame_idx, "me") {
                    self.emit_op(OpCode::GetLocal, line);
                    self.emit_u16(slot, line);
                    self.cur_mut().stack_depth += 1;
                } else if let Some((uv_idx, _)) = self.resolve_upvalue(frame_idx, "me", span)? {
                    self.emit_op(OpCode::GetUpvalue, line);
                    self.emit_u16(uv_idx, line);
                    self.cur_mut().stack_depth += 1;
                } else {
                    return Err(self.err(
                        "E201",
                        "`me` can only be used inside a non-static blueprint method",
                        span,
                    ));
                }
            }

            ExprKind::List(items) => self.compile_list(items, span)?,
            ExprKind::Map(entries) => self.compile_map(entries, span)?,

            ExprKind::Range {
                start,
                end,
                inclusive,
            } => {
                self.compile_expr(start)?;
                self.compile_expr(end)?;
                self.emit_op(OpCode::MakeRange, line);
                self.emit_u8(u8::from(*inclusive), line);
                self.cur_mut().stack_depth -= 1;
            }

            ExprKind::Unary { op, expr: inner } => {
                self.compile_expr(inner)?;
                match op {
                    UnaryOp::Neg => self.emit_op(OpCode::Neg, line),
                    UnaryOp::Not => self.emit_op(OpCode::Not, line),
                    UnaryOp::Await => {
                        let await_idx = self.add_str_const("await", span)?;
                        self.emit_op(OpCode::CallMethod, line);
                        self.emit_u16(await_idx, line);
                        self.emit_u16(0, line);
                    }
                }
            }

            ExprKind::Binary { op, left, right } => {
                self.compile_binary(*op, left, right, span)?;
            }

            ExprKind::Ternary {
                cond,
                then_expr,
                else_expr,
            } => {
                self.compile_expr(cond)?;
                let else_jump = self.emit_jump(OpCode::JumpIfFalse, line);
                self.cur_mut().stack_depth = self.cur().stack_depth.saturating_sub(1);

                self.compile_expr(then_expr)?;
                let end_jump = self.emit_jump(OpCode::Jump, line);

                self.patch_jump_here(else_jump);
                // Rewind stack height for the mutually exclusive branch.
                self.cur_mut().stack_depth = self.cur().stack_depth.saturating_sub(1);
                self.compile_expr(else_expr)?;
                self.patch_jump_here(end_jump);
            }

            ExprKind::Assign { target, op, value } => {
                self.compile_assign(target, *op, value, span)?;
            }

            ExprKind::Call { callee, args } => {
                self.compile_call(callee, args, span)?;
            }

            ExprKind::Member {
                object,
                name,
                optional,
            } => {
                self.compile_expr(object)?;
                let name_idx = self.add_str_const(name, span)?;
                let op = if *optional {
                    OpCode::GetPropOpt
                } else {
                    OpCode::GetProp
                };
                self.emit_op(op, line);
                self.emit_u16(name_idx, line);
            }

            ExprKind::Index {
                object,
                index,
                optional,
            } => {
                self.compile_expr(object)?;
                self.compile_expr(index)?;
                let op = if *optional {
                    OpCode::GetIndexOpt
                } else {
                    OpCode::GetIndex
                };
                self.emit_op(op, line);
                self.cur_mut().stack_depth -= 1;
            }

            ExprKind::Fn {
                params,
                is_async,
                body,
                ..
            } => {
                self.compile_closure("<anon>", params, *is_async, false, body, span)?;
            }

            ExprKind::Match { subject, arms } => {
                self.compile_match(subject, arms, span)?;
            }
        }
        Ok(())
    }

    fn compile_list(&mut self, items: &[ListItem], span: Span) -> Result<(), Diagnostic> {
        let line = Self::line_of(span);
        let has_spread = items.iter().any(|it| matches!(it, ListItem::Spread(_)));
        if !has_spread {
            if items.len() > u16::MAX as usize {
                return Err(self.err("E210", "list literal has too many items", span));
            }
            for item in items {
                if let ListItem::Expr(e) = item {
                    self.compile_expr(e)?;
                }
            }
            self.emit_op(OpCode::BuildList, line);
            self.emit_u16(items.len() as u16, line);
            self.cur_mut().stack_depth = self.cur().stack_depth.saturating_sub(items.len()) + 1;
        } else {
            self.emit_op(OpCode::BuildList, line);
            self.emit_u16(0, line);
            self.cur_mut().stack_depth += 1;
            for item in items {
                match item {
                    ListItem::Expr(e) => {
                        self.compile_expr(e)?;
                        self.emit_op(OpCode::ListAppend, Self::line_of(e.span));
                        self.cur_mut().stack_depth = self.cur().stack_depth.saturating_sub(1);
                    }
                    ListItem::Spread(e) => {
                        self.compile_expr(e)?;
                        self.emit_op(OpCode::ListExtend, Self::line_of(e.span));
                        self.cur_mut().stack_depth = self.cur().stack_depth.saturating_sub(1);
                    }
                }
            }
        }
        Ok(())
    }

    fn compile_map(&mut self, entries: &[MapEntry], span: Span) -> Result<(), Diagnostic> {
        let line = Self::line_of(span);
        let has_spread = entries.iter().any(|e| matches!(e, MapEntry::Spread(_)));
        if !has_spread {
            if entries.len() > u16::MAX as usize {
                return Err(self.err("E210", "map literal has too many entries", span));
            }
            for entry in entries {
                if let MapEntry::Pair { key, value } = entry {
                    self.emit_const(Constant::Str(key.clone()), value.span)?;
                    self.compile_expr(value)?;
                }
            }
            self.emit_op(OpCode::BuildMap, line);
            self.emit_u16(entries.len() as u16, line);
            self.cur_mut().stack_depth =
                self.cur().stack_depth.saturating_sub(entries.len() * 2) + 1;
        } else {
            self.emit_op(OpCode::BuildMap, line);
            self.emit_u16(0, line);
            self.cur_mut().stack_depth += 1;
            for entry in entries {
                match entry {
                    MapEntry::Pair { key, value } => {
                        self.emit_const(Constant::Str(key.clone()), value.span)?;
                        self.compile_expr(value)?;
                        self.emit_op(OpCode::MapInsert, Self::line_of(value.span));
                        self.cur_mut().stack_depth = self.cur().stack_depth.saturating_sub(2);
                    }
                    MapEntry::Spread(e) => {
                        self.compile_expr(e)?;
                        self.emit_op(OpCode::MapExtend, Self::line_of(e.span));
                        self.cur_mut().stack_depth = self.cur().stack_depth.saturating_sub(1);
                    }
                }
            }
        }
        Ok(())
    }

    fn emit_assign_op(&mut self, op: AssignOp, line: usize) {
        match op {
            AssignOp::Set => {}
            AssignOp::AddSet => {
                self.emit_op(OpCode::Add, line);
                self.cur_mut().stack_depth -= 1;
            }
            AssignOp::SubSet => {
                self.emit_op(OpCode::Sub, line);
                self.cur_mut().stack_depth -= 1;
            }
            AssignOp::MulSet => {
                self.emit_op(OpCode::Mul, line);
                self.cur_mut().stack_depth -= 1;
            }
            AssignOp::DivSet => {
                self.emit_op(OpCode::Div, line);
                self.cur_mut().stack_depth -= 1;
            }
            AssignOp::ModSet => {
                self.emit_op(OpCode::Mod, line);
                self.cur_mut().stack_depth -= 1;
            }
        }
    }

    fn compile_assign(
        &mut self,
        target: &Expr,
        op: AssignOp,
        value: &Expr,
        span: Span,
    ) -> Result<(), Diagnostic> {
        let line = Self::line_of(span);
        match &target.kind {
            ExprKind::Ident(name) => {
                let frame_idx = self.frames.len() - 1;
                if let Some((slot, is_const)) = self.resolve_local(frame_idx, name) {
                    if is_const {
                        return Err(self.err(
                            "E202",
                            format!("cannot reassign `deadass` constant `{name}`"),
                            target.span,
                        ));
                    }
                    if op != AssignOp::Set {
                        self.emit_op(OpCode::GetLocal, line);
                        self.emit_u16(slot, line);
                        self.cur_mut().stack_depth += 1;
                        self.compile_expr(value)?;
                        self.emit_assign_op(op, line);
                    } else {
                        self.compile_expr(value)?;
                    }
                    self.emit_op(OpCode::SetLocal, line);
                    self.emit_u16(slot, line);
                } else if let Some((uv_idx, is_const)) =
                    self.resolve_upvalue(frame_idx, name, target.span)?
                {
                    if is_const {
                        return Err(self.err(
                            "E202",
                            format!("cannot reassign `deadass` constant `{name}`"),
                            target.span,
                        ));
                    }
                    if op != AssignOp::Set {
                        self.emit_op(OpCode::GetUpvalue, line);
                        self.emit_u16(uv_idx, line);
                        self.cur_mut().stack_depth += 1;
                        self.compile_expr(value)?;
                        self.emit_assign_op(op, line);
                    } else {
                        self.compile_expr(value)?;
                    }
                    self.emit_op(OpCode::SetUpvalue, line);
                    self.emit_u16(uv_idx, line);
                } else {
                    if self.globals.get(name) == Some(&true) {
                        return Err(self.err(
                            "E202",
                            format!("cannot reassign `deadass` constant `{name}`"),
                            target.span,
                        ));
                    }
                    let name_idx = self.add_str_const(name, target.span)?;
                    if op != AssignOp::Set {
                        self.emit_op(OpCode::GetGlobal, line);
                        self.emit_u16(name_idx, line);
                        self.cur_mut().stack_depth += 1;
                        self.compile_expr(value)?;
                        self.emit_assign_op(op, line);
                    } else {
                        self.compile_expr(value)?;
                    }
                    self.emit_op(OpCode::SetGlobal, line);
                    self.emit_u16(name_idx, line);
                }
            }

            ExprKind::Member {
                object,
                name,
                optional,
            } => {
                if *optional {
                    return Err(self.err(
                        "E204",
                        "cannot assign through optional chaining `?.`",
                        target.span,
                    ));
                }
                let name_idx = self.add_str_const(name, target.span)?;
                self.compile_expr(object)?;
                if op != AssignOp::Set {
                    self.emit_op(OpCode::Dup, line);
                    self.cur_mut().stack_depth += 1;
                    self.emit_op(OpCode::GetProp, line);
                    self.emit_u16(name_idx, line);
                    self.compile_expr(value)?;
                    self.emit_assign_op(op, line);
                } else {
                    self.compile_expr(value)?;
                }
                self.emit_op(OpCode::SetProp, line);
                self.emit_u16(name_idx, line);
                self.cur_mut().stack_depth = self.cur().stack_depth.saturating_sub(1);
            }

            ExprKind::Index {
                object,
                index,
                optional,
            } => {
                if *optional {
                    return Err(self.err(
                        "E204",
                        "cannot assign through optional indexing `?.[`",
                        target.span,
                    ));
                }
                if op == AssignOp::Set {
                    self.compile_expr(object)?;
                    self.compile_expr(index)?;
                    self.compile_expr(value)?;
                    self.emit_op(OpCode::SetIndex, line);
                    self.cur_mut().stack_depth = self.cur().stack_depth.saturating_sub(2);
                } else {
                    // Evaluate `object` and `index` once into hidden slots.
                    self.compile_expr(object)?;
                    let obj_slot = self.add_local(String::new(), true, target.span)?;
                    self.compile_expr(index)?;
                    let idx_slot = self.add_local(String::new(), true, target.span)?;

                    self.emit_op(OpCode::GetLocal, line);
                    self.emit_u16(obj_slot, line);
                    self.cur_mut().stack_depth += 1;
                    self.emit_op(OpCode::GetLocal, line);
                    self.emit_u16(idx_slot, line);
                    self.cur_mut().stack_depth += 1;

                    self.emit_op(OpCode::GetLocal, line);
                    self.emit_u16(obj_slot, line);
                    self.cur_mut().stack_depth += 1;
                    self.emit_op(OpCode::GetLocal, line);
                    self.emit_u16(idx_slot, line);
                    self.cur_mut().stack_depth += 1;
                    self.emit_op(OpCode::GetIndex, line);
                    self.cur_mut().stack_depth -= 1;

                    self.compile_expr(value)?;
                    self.emit_assign_op(op, line);
                    self.emit_op(OpCode::SetIndex, line);
                    self.cur_mut().stack_depth = self.cur().stack_depth.saturating_sub(2);

                    // Remove temporary `idx_slot` and `obj_slot` under the assigned value.
                    self.emit_op(OpCode::Swap, line);
                    self.emit_pop(line);
                    self.emit_op(OpCode::Swap, line);
                    self.emit_pop(line);
                    self.cur_mut().locals.pop();
                    self.cur_mut().locals.pop();
                }
            }

            ExprKind::Me => {
                return Err(self.err("E202", "cannot reassign `me`", target.span));
            }

            _ => {
                return Err(self.err("E204", "invalid assignment target", target.span));
            }
        }
        Ok(())
    }

    fn compile_binary(
        &mut self,
        op: BinaryOp,
        left: &Expr,
        right: &Expr,
        span: Span,
    ) -> Result<(), Diagnostic> {
        let line = Self::line_of(span);
        match op {
            BinaryOp::And => {
                self.compile_expr(left)?;
                let end_jump = self.emit_jump(OpCode::JumpIfFalsePeek, line);
                self.emit_pop(line);
                self.compile_expr(right)?;
                self.patch_jump_here(end_jump);
                return Ok(());
            }
            BinaryOp::Or => {
                self.compile_expr(left)?;
                let end_jump = self.emit_jump(OpCode::JumpIfTruePeek, line);
                self.emit_pop(line);
                self.compile_expr(right)?;
                self.patch_jump_here(end_jump);
                return Ok(());
            }
            BinaryOp::Nullish => {
                self.compile_expr(left)?;
                let rhs_jump = self.emit_jump(OpCode::JumpIfGhost, line);
                let end_jump = self.emit_jump(OpCode::Jump, line);
                self.patch_jump_here(rhs_jump);
                self.emit_pop(line); // pop peeked Ghost
                self.compile_expr(right)?;
                self.patch_jump_here(end_jump);
                return Ok(());
            }
            BinaryOp::Pipe => {
                return self.compile_pipe(left, right, span);
            }
            _ => {}
        }

        self.compile_expr(left)?;
        self.compile_expr(right)?;
        let opcode = match op {
            BinaryOp::Add => OpCode::Add,
            BinaryOp::Sub => OpCode::Sub,
            BinaryOp::Mul => OpCode::Mul,
            BinaryOp::Div => OpCode::Div,
            BinaryOp::Mod => OpCode::Mod,
            BinaryOp::Eq => OpCode::Eq,
            BinaryOp::Neq => OpCode::Neq,
            BinaryOp::Lt => OpCode::Lt,
            BinaryOp::Lte => OpCode::Lte,
            BinaryOp::Gt => OpCode::Gt,
            BinaryOp::Gte => OpCode::Gte,
            BinaryOp::In => OpCode::In,
            BinaryOp::And | BinaryOp::Or | BinaryOp::Nullish | BinaryOp::Pipe => unreachable!(),
        };
        self.emit_op(opcode, line);
        self.cur_mut().stack_depth -= 1;
        Ok(())
    }

    fn compile_pipe(&mut self, left: &Expr, right: &Expr, span: Span) -> Result<(), Diagnostic> {
        let line = Self::line_of(span);
        if let ExprKind::Call { callee, args } = &right.kind {
            // Preserve strict left-to-right evaluation by holding `left` in a hidden local.
            self.compile_expr(left)?;
            let val_slot = self.add_local(String::new(), true, left.span)?;

            let has_spread = args.iter().any(|a| matches!(a, ListItem::Spread(_)));
            if has_spread {
                self.compile_expr(callee)?;
                let opt_skip = if matches!(
                    callee.kind,
                    ExprKind::Member { optional: true, .. }
                ) {
                    Some(self.emit_jump(OpCode::JumpIfGhost, line))
                } else {
                    None
                };
                self.emit_op(OpCode::BuildList, line);
                self.emit_u16(0, line);
                self.cur_mut().stack_depth += 1;

                self.emit_op(OpCode::GetLocal, line);
                self.emit_u16(val_slot, line);
                self.cur_mut().stack_depth += 1;
                self.emit_op(OpCode::ListAppend, line);
                self.cur_mut().stack_depth -= 1;

                self.append_args_to_list(args)?;
                self.emit_op(OpCode::CallSpread, line);
                self.cur_mut().stack_depth -= 1;
                if let Some(skip) = opt_skip {
                    self.patch_jump_here(skip);
                }
            } else if let ExprKind::Member {
                object,
                name,
                optional,
            } = &callee.kind
            {
                let total_args = 1 + args.len();
                if total_args > u16::MAX as usize {
                    return Err(self.err("E210", "too many arguments in function call", span));
                }
                self.compile_expr(object)?;
                self.emit_op(OpCode::GetLocal, line);
                self.emit_u16(val_slot, line);
                self.cur_mut().stack_depth += 1;
                for arg in args {
                    if let ListItem::Expr(e) = arg {
                        self.compile_expr(e)?;
                    }
                }
                let name_idx = self.add_str_const(name, callee.span)?;
                let op = if *optional {
                    OpCode::CallMethodOpt
                } else {
                    OpCode::CallMethod
                };
                self.emit_op(op, line);
                self.emit_u16(name_idx, line);
                self.emit_u16(total_args as u16, line);
                self.cur_mut().stack_depth = self.cur().stack_depth.saturating_sub(total_args);
            } else {
                let total_args = 1 + args.len();
                if total_args > u16::MAX as usize {
                    return Err(self.err("E210", "too many arguments in function call", span));
                }
                self.compile_expr(callee)?;
                self.emit_op(OpCode::GetLocal, line);
                self.emit_u16(val_slot, line);
                self.cur_mut().stack_depth += 1;
                for arg in args {
                    if let ListItem::Expr(e) = arg {
                        self.compile_expr(e)?;
                    }
                }
                self.emit_op(OpCode::Call, line);
                self.emit_u16(total_args as u16, line);
                self.cur_mut().stack_depth = self.cur().stack_depth.saturating_sub(total_args);
            }

            // Drop the temporary `val_slot` underneath the call result.
            self.emit_op(OpCode::Swap, line);
            self.emit_pop(line);
            self.cur_mut().locals.pop();
        } else {
            // `x |> f` -> evaluate `x`, evaluate `f`, swap to `[f, x]`, `Call 1`.
            self.compile_expr(left)?;
            self.compile_expr(right)?;
            self.emit_op(OpCode::Swap, line);
            self.emit_op(OpCode::Call, line);
            self.emit_u16(1, line);
            self.cur_mut().stack_depth -= 1;
        }
        Ok(())
    }

    fn append_args_to_list(&mut self, args: &[ListItem]) -> Result<(), Diagnostic> {
        for arg in args {
            match arg {
                ListItem::Expr(e) => {
                    self.compile_expr(e)?;
                    self.emit_op(OpCode::ListAppend, Self::line_of(e.span));
                    self.cur_mut().stack_depth = self.cur().stack_depth.saturating_sub(1);
                }
                ListItem::Spread(e) => {
                    self.compile_expr(e)?;
                    self.emit_op(OpCode::ListExtend, Self::line_of(e.span));
                    self.cur_mut().stack_depth = self.cur().stack_depth.saturating_sub(1);
                }
            }
        }
        Ok(())
    }

    fn compile_call(&mut self, callee: &Expr, args: &[ListItem], span: Span) -> Result<(), Diagnostic> {
        let line = Self::line_of(span);
        let has_spread = args.iter().any(|a| matches!(a, ListItem::Spread(_)));
        if has_spread {
            self.compile_expr(callee)?;
            let opt_skip = if matches!(
                callee.kind,
                ExprKind::Member { optional: true, .. }
            ) {
                Some(self.emit_jump(OpCode::JumpIfGhost, line))
            } else {
                None
            };
            self.emit_op(OpCode::BuildList, line);
            self.emit_u16(0, line);
            self.cur_mut().stack_depth += 1;
            self.append_args_to_list(args)?;
            self.emit_op(OpCode::CallSpread, line);
            self.cur_mut().stack_depth = self.cur().stack_depth.saturating_sub(1);
            if let Some(skip) = opt_skip {
                self.patch_jump_here(skip);
            }
        } else if let ExprKind::Member {
            object,
            name,
            optional,
        } = &callee.kind
        {
            if args.len() > u16::MAX as usize {
                return Err(self.err("E210", "too many arguments in method call", span));
            }
            self.compile_expr(object)?;
            for arg in args {
                if let ListItem::Expr(e) = arg {
                    self.compile_expr(e)?;
                }
            }
            let name_idx = self.add_str_const(name, callee.span)?;
            let op = if *optional {
                OpCode::CallMethodOpt
            } else {
                OpCode::CallMethod
            };
            self.emit_op(op, line);
            self.emit_u16(name_idx, line);
            self.emit_u16(args.len() as u16, line);
            self.cur_mut().stack_depth = self.cur().stack_depth.saturating_sub(args.len());
        } else {
            if args.len() > u16::MAX as usize {
                return Err(self.err("E210", "too many arguments in function call", span));
            }
            self.compile_expr(callee)?;
            for arg in args {
                if let ListItem::Expr(e) = arg {
                    self.compile_expr(e)?;
                }
            }
            self.emit_op(OpCode::Call, line);
            self.emit_u16(args.len() as u16, line);
            self.cur_mut().stack_depth = self.cur().stack_depth.saturating_sub(args.len());
        }
        Ok(())
    }

    fn compile_match(
        &mut self,
        subject: &Expr,
        arms: &[MatchArm],
        span: Span,
    ) -> Result<(), Diagnostic> {
        let line = Self::line_of(span);

        // Reserve a `$result` slot initialized to `Ghost` beneath the temporary `$subject`.
        let result_slot = self.cur().stack_depth as u16;
        self.emit_ghost(line);

        self.begin_scope();
        self.compile_expr(subject)?;
        let subject_slot = self.add_local(String::new(), true, subject.span)?;

        let mut end_jumps = Vec::new();

        for arm in arms {
            let aline = Self::line_of(arm.span);
            let mut match_jumps = Vec::new();
            let mut bind_name: Option<&str> = None;

            for pat in &arm.patterns {
                match pat {
                    MatchPattern::Wildcard => {
                        match_jumps.push(self.emit_jump(OpCode::Jump, aline));
                    }
                    MatchPattern::Bind(name) => {
                        bind_name = Some(name.as_str());
                        match_jumps.push(self.emit_jump(OpCode::Jump, aline));
                    }
                    MatchPattern::Literal(lit_expr) => {
                        self.emit_op(OpCode::GetLocal, aline);
                        self.emit_u16(subject_slot, aline);
                        self.cur_mut().stack_depth += 1;
                        self.compile_expr(lit_expr)?;
                        self.emit_op(OpCode::Eq, aline);
                        self.cur_mut().stack_depth -= 1;
                        match_jumps.push(self.emit_jump(OpCode::JumpIfTrue, aline));
                        self.cur_mut().stack_depth = self.cur().stack_depth.saturating_sub(1);
                    }
                    MatchPattern::Range {
                        start,
                        end,
                        inclusive,
                    } => {
                        self.emit_op(OpCode::GetLocal, aline);
                        self.emit_u16(subject_slot, aline);
                        self.cur_mut().stack_depth += 1;
                        self.compile_expr(start)?;
                        self.emit_safe_cmp(OpCode::Gte, aline);

                        let fail_lo = self.emit_jump(OpCode::JumpIfFalsePeek, aline);
                        self.emit_pop(aline);
                        self.emit_op(OpCode::GetLocal, aline);
                        self.emit_u16(subject_slot, aline);
                        self.cur_mut().stack_depth += 1;
                        self.compile_expr(end)?;
                        self.emit_safe_cmp(if *inclusive { OpCode::Lte } else { OpCode::Lt }, aline);
                        self.patch_jump_here(fail_lo);

                        match_jumps.push(self.emit_jump(OpCode::JumpIfTrue, aline));
                        self.cur_mut().stack_depth = self.cur().stack_depth.saturating_sub(1);
                    }
                }
            }

            let next_arm_jump = self.emit_jump(OpCode::Jump, aline);
            for mj in match_jumps {
                self.patch_jump_here(mj);
            }

            // Arm matched scope (holds optional `Bind` local).
            let arm_base_locals = self.cur().locals.len();
            self.begin_scope();
            if let Some(name) = bind_name {
                self.emit_op(OpCode::GetLocal, aline);
                self.emit_u16(subject_slot, aline);
                self.cur_mut().stack_depth += 1;
                self.add_local(name.to_string(), false, arm.span)?;
            }

            let guard_fail_jump = if let Some(ref guard) = arm.guard {
                self.compile_expr(guard)?;
                let gj = self.emit_jump(OpCode::JumpIfFalse, Self::line_of(guard.span));
                self.cur_mut().stack_depth = self.cur().stack_depth.saturating_sub(1);
                Some(gj)
            } else {
                None
            };

            match &arm.body {
                MatchBody::Expr(e) => {
                    self.compile_expr(e)?;
                }
                MatchBody::Block(stmts) => {
                    self.begin_scope();
                    if stmts.is_empty() {
                        self.emit_ghost(aline);
                    } else {
                        for s in &stmts[..stmts.len() - 1] {
                            self.compile_stmt(s)?;
                        }
                        let last = &stmts[stmts.len() - 1];
                        if let StmtKind::Expr(e) = &last.kind {
                            self.compile_expr(e)?;
                        } else {
                            self.compile_stmt(last)?;
                            self.emit_ghost(Self::line_of(last.span));
                        }
                    }
                    // Store result into `$result` before leaving the block so locals pop cleanly.
                    self.emit_op(OpCode::SetLocal, aline);
                    self.emit_u16(result_slot, aline);
                    self.emit_pop(aline);
                    self.end_scope(aline);
                }
            }

            if matches!(arm.body, MatchBody::Expr(_)) {
                self.emit_op(OpCode::SetLocal, aline);
                self.emit_u16(result_slot, aline);
                self.emit_pop(aline);
            }

            let arm_locals = self.cur().locals[arm_base_locals..].to_vec();
            self.emit_close_or_pop_slice(&arm_locals, aline);
            end_jumps.push(self.emit_jump(OpCode::Jump, aline));

            if let Some(gj) = guard_fail_jump {
                self.patch_jump_here(gj);
                self.emit_close_or_pop_slice(&arm_locals, aline);
            }

            // Now finalize the arm scope bookkeeping.
            self.cur_mut().locals.truncate(arm_base_locals);
            self.cur_mut().stack_depth = self.cur().stack_depth.saturating_sub(arm_locals.len());
            self.cur_mut().scope_depth = self.cur().scope_depth.saturating_sub(1);

            self.patch_jump_here(next_arm_jump);
        }

        for ej in end_jumps {
            self.patch_jump_here(ej);
        }

        // Pop `$subject`; `$result` remains on top of the stack as the match value.
        self.end_scope(line);
        Ok(())
    }

    /// Compare the top two stack values with an ordering opcode, yielding `false`
    /// if their types are incompatible without swallowing errors from operand evaluation.
    fn emit_safe_cmp(&mut self, op: OpCode, line: usize) {
        self.emit_op(OpCode::PushHandler, line);
        let catch_patch = self.current_ip();
        self.emit_u32(NO_HANDLER, line);
        self.emit_u32(NO_HANDLER, line);

        self.emit_op(op, line);
        self.cur_mut().stack_depth -= 1;

        self.emit_op(OpCode::PopHandler, line);
        let ok_jump = self.emit_jump(OpCode::Jump, line);

        // `op` already popped both operands before raising TypeError, so truncate
        // leaves the caller's stack at `H` and the VM pushes only the error value.
        let catch_ip = self.current_ip();
        self.patch_jump(catch_patch, catch_ip);
        self.emit_op(OpCode::Pop, line); // err
        self.emit_op(OpCode::False, line);

        self.patch_jump_here(ok_jump);
    }
}

/// Derive a default variable binding name from an import path such as `"./helper.cook"`.
fn module_stem(source: &str) -> String {
    let base = source
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(source);
    let stem = base.strip_suffix(".cook").unwrap_or(base);
    let cleaned: String = stem
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '_' })
        .collect();
    if cleaned.is_empty() {
        "module".to_string()
    } else {
        cleaned
    }
}
