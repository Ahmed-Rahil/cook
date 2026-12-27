pub mod ast;
pub mod bytecode;
pub mod checker;
#[cfg(not(target_arch = "wasm32"))]
pub mod cli;
pub mod compiler;
pub mod diagnostic;
pub mod formatter;
pub mod lexer;
pub mod parser;
#[cfg(not(target_arch = "wasm32"))]
pub mod pkg;
pub mod span;
pub mod stdlib;
pub mod token;
pub mod value;
pub mod vm;
#[cfg(target_arch = "wasm32")]
pub mod wasm;

use crate::bytecode::Chunk;
use crate::diagnostic::Diagnostic;
use crate::span::SourceFile;
use crate::value::Value;
use crate::vm::VM;

/// Full compile pipeline: source -> tokens -> AST -> bytecode Chunk.
pub fn compile_source(name: &str, src: &str) -> Result<(SourceFile, ast::Program, Chunk), Diagnostic> {
    let source = SourceFile::new(name, src);
    let tokens = lexer::tokenize(&source)?;
    let program = parser::parse(&source, tokens)?;
    let chunk = compiler::compile(&source, &program)?;
    Ok((source, program, chunk))
}

/// Compile and execute source code on a fresh VM, returning the final value and VM instance.
pub fn eval_source(name: &str, src: &str) -> Result<(Value, VM), Diagnostic> {
    let (source, _program, chunk) = compile_source(name, src)?;
    let mut vm = VM::new();
    vm.set_source(source);
    let val = vm.run_chunk(chunk)?;
    Ok((val, vm))
}

/// Helper for tests: compile & run while capturing stdout (`yap`/`spill`).
pub fn run_captured(src: &str) -> Result<(Value, String), Diagnostic> {
    let (source, _program, chunk) = compile_source("<test>", src)?;
    let mut vm = VM::new();
    vm.set_source(source);
    vm.output_capture = Some(Vec::new());
    let val = vm.run_chunk(chunk)?;
    let out = vm.output_capture.take().unwrap_or_default().join("");
    Ok((val, out))
}
