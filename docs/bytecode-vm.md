# Bytecode VM Internals

`cook` compiles directly to a compact, serializable stack-based bytecode format (`.cooked`).

## File Formats

- **`.cooked` bytecode chunk**:
  - 8-byte magic header: `COOK\x01\x00\x00\x00`
  - Chunk name, raw opcode stream, per-byte line table, deduplicated constant pool (`Int`, `Float`, `Str`, nested `FnProto`)
- **Standalone executable (`COOKBIN!`)**:
  - `[cook runtime binary][encoded .cooked payload][u64 LE payload_len][COOKBIN!]`
  - At startup, `src/main.rs` inspects the trailing 16 bytes; if `COOKBIN!` is present, it decodes and runs the embedded payload directly with zero external runtime required!

## Instruction Set Highlights

- **Stack & Constants:** `Constant`, `Pop`, `Dup`, `Swap`, `Ghost`, `True`, `False`
- **Lexical Scoping & Closures:** `GetLocal`, `SetLocal`, `GetUpvalue`, `SetUpvalue`, `CloseUpvalue`, `GetGlobal`, `DefineGlobal`, `SetGlobal`, `Closure`
- **Arithmetic & Logic:** `Add`, `Sub`, `Mul`, `Div`, `Mod`, `Neg`, `Not`, `Eq`, `Neq`, `Lt`, `Lte`, `Gt`, `Gte`, `In`, `MakeRange`
- **Control Flow:** `Jump`, `JumpIfFalse`, `JumpIfTrue`, `JumpIfGhost`, `JumpIfFalsePeek`, `JumpIfTruePeek`
- **Calls & Methods:** `Call`, `CallSpread`, `CallMethod`, `CallMethodOpt`, `Return`
- **Collections & Interpolation:** `BuildList`, `ListAppend`, `ListExtend`, `BuildMap`, `MapInsert`, `MapExtend`, `ConcatStr`, `GetIndex`, `GetIndexOpt`, `SetIndex`, `GetProp`, `GetPropOpt`, `SetProp`
- **Exceptions:** `PushHandler`, `PopHandler`, `Throw`, `Rethrow` (guarantees `periodt` cleanup across call frames!)
- **Blueprints & Modules:** `BuildBlueprint`, `ImportModule`, `ExportValue`

Inspect any program's bytecode live:
```sh
cook dis examples/fizzbuzz.cook
```
