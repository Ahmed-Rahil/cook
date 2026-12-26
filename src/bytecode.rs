use std::fmt;

/// Opcodes for the `cook` stack-based bytecode VM.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[repr(u8)]
pub enum OpCode {
    Constant = 0,     // u16 const_idx
    Pop = 1,          // pop top
    Dup = 2,          // dup top
    Swap = 3,         // swap top two
    Ghost = 4,        // push Ghost
    True = 5,         // push Bool(true)
    False = 6,        // push Bool(false)

    // Variables & upvalues
    GetLocal = 10,    // u16 slot
    SetLocal = 11,    // u16 slot
    GetUpvalue = 12,  // u16 upvalue_idx
    SetUpvalue = 13,  // u16 upvalue_idx
    CloseUpvalue = 14,
    GetGlobal = 15,   // u16 name_const_idx
    DefineGlobal = 16,// u16 name_const_idx, u8 is_const
    SetGlobal = 17,   // u16 name_const_idx

    // Arithmetic & logic
    Add = 20,
    Sub = 21,
    Mul = 22,
    Div = 23,
    Mod = 24,
    Neg = 25,
    Not = 26,
    Eq = 27,
    Neq = 28,
    Lt = 29,
    Lte = 30,
    Gt = 31,
    Gte = 32,
    In = 33,
    MakeRange = 34,   // u8 inclusive (0 or 1)
    Nullish = 35,     // unused if compiled via jump, kept for clarity

    // Control flow
    Jump = 40,        // u32 target_ip
    JumpIfFalse = 41, // u32 target_ip (pops condition)
    JumpIfTrue = 42,  // u32 target_ip (pops condition)
    JumpIfGhost = 43, // u32 target_ip (peeks! if Ghost, jumps; else keeps)
    JumpIfFalsePeek = 44, // u32 target_ip (peeks without popping)
    JumpIfTruePeek = 45,  // u32 target_ip (peeks without popping)

    // Functions & calls
    Closure = 50,     // u16 fn_const_idx, followed by upvalue pairs (u8 is_local, u16 idx)
    Call = 51,        // u16 arg_count
    CallSpread = 52,  // args list on stack (callee, list_of_args)
    Return = 53,
    CallMethod = 54,  // u16 name_const_idx, u16 arg_count
    CallMethodOpt = 55, // u16 name_const_idx, u16 arg_count

    // Collections & strings
    BuildList = 60,   // u16 count
    BuildMap = 61,    // u16 pair_count
    ListAppend = 62,  // pops val, appends to list under it
    ListExtend = 63,  // pops iterable, extends list under it
    MapInsert = 64,   // pops val, pops key, inserts into map under it
    MapExtend = 65,   // pops map, merges into map under it
    ConcatStr = 66,   // u16 count — converts top N values to strings and joins
    GetIndex = 67,    // optional=0
    GetIndexOpt = 68, // optional=1
    SetIndex = 69,
    GetProp = 70,     // u16 name_const_idx
    GetPropOpt = 71,  // u16 name_const_idx
    SetProp = 72,     // u16 name_const_idx

    // Iteration
    ToIter = 75,      // converts iterable to List on stack
    IterLen = 76,     // pushes len of list at peek

    // Exceptions
    PushHandler = 80, // u32 catch_ip (0xFFFFFFFF if none), u32 finally_ip (0xFFFFFFFF if none)
    PopHandler = 81,
    Throw = 82,
    Rethrow = 83,

    // Blueprints (classes)
    BuildBlueprint = 90, // u16 name_const, u16 field_count, u16 method_count, u8 has_parent
    // expects on stack: [parent if has_parent], [field_names...], [method_name, is_static, closure]...

    // Modules
    ImportModule = 95,   // u16 source_const_idx
    ExportValue = 96,    // u16 name_const_idx (pops value)
}

#[derive(Debug, Clone)]
pub enum Constant {
    Int(i64),
    Float(f64),
    Str(String),
    Fn(FnProto),
}

#[derive(Debug, Clone)]
pub struct UpvalueDesc {
    pub is_local: bool,
    pub index: u16,
}

#[derive(Debug, Clone)]
pub struct FnProto {
    pub name: String,
    pub arity: usize,
    pub required_arity: usize,
    pub has_rest: bool,
    pub defaults_count: usize,
    pub is_async: bool,
    pub param_names: Vec<String>,
    pub upvalues: Vec<UpvalueDesc>,
    pub chunk: Chunk,
}

#[derive(Debug, Clone)]
pub struct Chunk {
    pub code: Vec<u8>,
    pub constants: Vec<Constant>,
    pub lines: Vec<u32>,
    pub name: String,
}

impl Chunk {
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            code: Vec::new(),
            constants: Vec::new(),
            lines: Vec::new(),
            name: name.into(),
        }
    }

    pub fn emit_op(&mut self, op: OpCode, line: usize) {
        self.code.push(op as u8);
        self.lines.push(line as u32);
    }

    pub fn emit_u8(&mut self, b: u8, line: usize) {
        self.code.push(b);
        self.lines.push(line as u32);
    }

    pub fn emit_u16(&mut self, v: u16, line: usize) {
        let bytes = v.to_le_bytes();
        self.code.push(bytes[0]);
        self.code.push(bytes[1]);
        self.lines.push(line as u32);
        self.lines.push(line as u32);
    }

    pub fn emit_u32(&mut self, v: u32, line: usize) {
        let bytes = v.to_le_bytes();
        for b in bytes {
            self.code.push(b);
            self.lines.push(line as u32);
        }
    }

    pub fn emit_jump(&mut self, op: OpCode, line: usize) -> usize {
        self.emit_op(op, line);
        let patch_pos = self.code.len();
        self.emit_u32(0xFFFF_FFFF, line);
        patch_pos
    }

    pub fn patch_jump(&mut self, patch_pos: usize, target_ip: usize) {
        let bytes = (target_ip as u32).to_le_bytes();
        self.code[patch_pos..patch_pos + 4].copy_from_slice(&bytes);
    }

    pub fn patch_jump_here(&mut self, patch_pos: usize) {
        let target = self.code.len();
        self.patch_jump(patch_pos, target);
    }

    pub fn add_const(&mut self, c: Constant) -> u16 {
        // Deduplicate simple constants
        for (i, existing) in self.constants.iter().enumerate() {
            let same = match (existing, &c) {
                (Constant::Int(a), Constant::Int(b)) => a == b,
                (Constant::Float(a), Constant::Float(b)) => a.to_bits() == b.to_bits(),
                (Constant::Str(a), Constant::Str(b)) => a == b,
                _ => false,
            };
            if same {
                return i as u16;
            }
        }
        let idx = self.constants.len();
        assert!(idx <= u16::MAX as usize, "too many constants in chunk");
        self.constants.push(c);
        idx as u16
    }

    pub fn read_u16(&self, offset: usize) -> u16 {
        u16::from_le_bytes([self.code[offset], self.code[offset + 1]])
    }

    pub fn read_u32(&self, offset: usize) -> u32 {
        u32::from_le_bytes([
            self.code[offset],
            self.code[offset + 1],
            self.code[offset + 2],
            self.code[offset + 3],
        ])
    }

    pub fn line_at(&self, ip: usize) -> usize {
        self.lines.get(ip).copied().unwrap_or(1) as usize
    }

    /// Pretty bytecode disassembler for `cook dis`.
    pub fn disassemble(&self) -> String {
        let mut out = String::new();
        self.disassemble_into(&mut out, 0);
        out
    }

    fn disassemble_into(&self, out: &mut String, indent: usize) {
        let pad = "  ".repeat(indent);
        out.push_str(&format!("{pad}=== chunk: {} ({} bytes, {} consts) ===\n", self.name, self.code.len(), self.constants.len()));
        let mut ip = 0;
        while ip < self.code.len() {
            let line = self.line_at(ip);
            let op_byte = self.code[ip];
            let Some(op) = byte_to_op(op_byte) else {
                out.push_str(&format!("{pad}{ip:04}  L{line:<4} UNKNOWN({op_byte})\n"));
                ip += 1;
                continue;
            };
            out.push_str(&format!("{pad}{ip:04}  L{line:<4} {:?}", op));
            ip += 1;
            match op {
                OpCode::Constant | OpCode::GetGlobal | OpCode::SetGlobal | OpCode::GetProp | OpCode::GetPropOpt | OpCode::SetProp | OpCode::ImportModule | OpCode::ExportValue => {
                    let idx = self.read_u16(ip);
                    ip += 2;
                    let desc = match self.constants.get(idx as usize) {
                        Some(Constant::Int(v)) => format!("{v}"),
                        Some(Constant::Float(v)) => format!("{v}"),
                        Some(Constant::Str(s)) => format!("{s:?}"),
                        Some(Constant::Fn(f)) => format!("<cook {}>", f.name),
                        None => "?".to_string(),
                    };
                    out.push_str(&format!("  [{idx}] {desc}"));
                }
                OpCode::DefineGlobal => {
                    let idx = self.read_u16(ip);
                    let is_const = self.code[ip + 2];
                    ip += 3;
                    let name = match self.constants.get(idx as usize) {
                        Some(Constant::Str(s)) => s.as_str(),
                        _ => "?",
                    };
                    out.push_str(&format!("  [{idx}] {name} ({})", if is_const != 0 { "deadass" } else { "lowkey" }));
                }
                OpCode::GetLocal | OpCode::SetLocal | OpCode::GetUpvalue | OpCode::SetUpvalue | OpCode::Call | OpCode::BuildList | OpCode::BuildMap | OpCode::ConcatStr => {
                    let arg = self.read_u16(ip);
                    ip += 2;
                    out.push_str(&format!("  {arg}"));
                }
                OpCode::CallMethod | OpCode::CallMethodOpt => {
                    let name_idx = self.read_u16(ip);
                    let argc = self.read_u16(ip + 2);
                    ip += 4;
                    let name = match self.constants.get(name_idx as usize) {
                        Some(Constant::Str(s)) => s.as_str(),
                        _ => "?",
                    };
                    out.push_str(&format!("  .{name}({argc})"));
                }
                OpCode::MakeRange => {
                    let inc = self.code[ip];
                    ip += 1;
                    out.push_str(&format!("  inclusive={}", inc != 0));
                }
                OpCode::Jump | OpCode::JumpIfFalse | OpCode::JumpIfTrue | OpCode::JumpIfGhost | OpCode::JumpIfFalsePeek | OpCode::JumpIfTruePeek => {
                    let target = self.read_u32(ip);
                    ip += 4;
                    out.push_str(&format!("  -> {target:04}"));
                }
                OpCode::PushHandler => {
                    let catch_ip = self.read_u32(ip);
                    let finally_ip = self.read_u32(ip + 4);
                    ip += 8;
                    out.push_str(&format!("  catch={catch_ip} finally={finally_ip}"));
                }
                OpCode::Closure => {
                    let fn_idx = self.read_u16(ip);
                    ip += 2;
                    if let Some(Constant::Fn(f)) = self.constants.get(fn_idx as usize) {
                        out.push_str(&format!("  [{fn_idx}] <cook {}> ({} upvals)", f.name, f.upvalues.len()));
                        ip += f.upvalues.len() * 3;
                    }
                }
                OpCode::BuildBlueprint => {
                    let name_idx = self.read_u16(ip);
                    let fields = self.read_u16(ip + 2);
                    let methods = self.read_u16(ip + 4);
                    let has_parent = self.code[ip + 6];
                    ip += 7;
                    let name = match self.constants.get(name_idx as usize) {
                        Some(Constant::Str(s)) => s.as_str(),
                        _ => "?",
                    };
                    out.push_str(&format!("  {name} (fields={fields}, methods={methods}, parent={})", has_parent != 0));
                }
                _ => {}
            }
            out.push('\n');
        }
        // Disassemble nested function prototypes
        for c in &self.constants {
            if let Constant::Fn(f) = c {
                f.chunk.disassemble_into(out, indent + 1);
            }
        }
    }

    /// Serialize to binary `.cooked` bytes with magic header.
    pub fn encode(&self) -> Vec<u8> {
        let mut buf = Vec::new();
        buf.extend_from_slice(COOKED_MAGIC);
        encode_chunk(self, &mut buf);
        buf
    }

    /// Deserialize from binary `.cooked` bytes.
    pub fn decode(bytes: &[u8]) -> Result<Self, String> {
        if bytes.len() < COOKED_MAGIC.len() || &bytes[..COOKED_MAGIC.len()] != COOKED_MAGIC {
            return Err("invalid .cooked bytecode magic header".to_string());
        }
        let mut pos = COOKED_MAGIC.len();
        decode_chunk(bytes, &mut pos)
    }
}

pub const COOKED_MAGIC: &[u8; 8] = b"COOK\x01\x00\x00\x00";
pub const STANDALONE_MAGIC: &[u8; 8] = b"COOKBIN!";

fn write_str(buf: &mut Vec<u8>, s: &str) {
    buf.extend_from_slice(&(s.len() as u32).to_le_bytes());
    buf.extend_from_slice(s.as_bytes());
}

fn read_str(bytes: &[u8], pos: &mut usize) -> Result<String, String> {
    let len = read_u32_buf(bytes, pos)? as usize;
    if *pos + len > bytes.len() {
        return Err("truncated string in bytecode".to_string());
    }
    let s = String::from_utf8(bytes[*pos..*pos + len].to_vec())
        .map_err(|_| "invalid UTF-8 in bytecode".to_string())?;
    *pos += len;
    Ok(s)
}

fn read_u8_buf(bytes: &[u8], pos: &mut usize) -> Result<u8, String> {
    let b = *bytes.get(*pos).ok_or_else(|| "truncated bytecode".to_string())?;
    *pos += 1;
    Ok(b)
}

fn read_u16_buf(bytes: &[u8], pos: &mut usize) -> Result<u16, String> {
    if *pos + 2 > bytes.len() {
        return Err("truncated bytecode".to_string());
    }
    let v = u16::from_le_bytes([bytes[*pos], bytes[*pos + 1]]);
    *pos += 2;
    Ok(v)
}

fn read_u32_buf(bytes: &[u8], pos: &mut usize) -> Result<u32, String> {
    if *pos + 4 > bytes.len() {
        return Err("truncated bytecode".to_string());
    }
    let v = u32::from_le_bytes([bytes[*pos], bytes[*pos + 1], bytes[*pos + 2], bytes[*pos + 3]]);
    *pos += 4;
    Ok(v)
}

fn read_u64_buf(bytes: &[u8], pos: &mut usize) -> Result<u64, String> {
    if *pos + 8 > bytes.len() {
        return Err("truncated bytecode".to_string());
    }
    let mut arr = [0u8; 8];
    arr.copy_from_slice(&bytes[*pos..*pos + 8]);
    *pos += 8;
    Ok(u64::from_le_bytes(arr))
}

fn encode_chunk(chunk: &Chunk, buf: &mut Vec<u8>) {
    write_str(buf, &chunk.name);
    buf.extend_from_slice(&(chunk.code.len() as u32).to_le_bytes());
    buf.extend_from_slice(&chunk.code);
    buf.extend_from_slice(&(chunk.lines.len() as u32).to_le_bytes());
    for l in &chunk.lines {
        buf.extend_from_slice(&l.to_le_bytes());
    }
    buf.extend_from_slice(&(chunk.constants.len() as u32).to_le_bytes());
    for c in &chunk.constants {
        match c {
            Constant::Int(v) => {
                buf.push(0);
                buf.extend_from_slice(&v.to_le_bytes());
            }
            Constant::Float(v) => {
                buf.push(1);
                buf.extend_from_slice(&v.to_bits().to_le_bytes());
            }
            Constant::Str(s) => {
                buf.push(2);
                write_str(buf, s);
            }
            Constant::Fn(f) => {
                buf.push(3);
                write_str(buf, &f.name);
                buf.extend_from_slice(&(f.arity as u32).to_le_bytes());
                buf.extend_from_slice(&(f.required_arity as u32).to_le_bytes());
                buf.push(u8::from(f.has_rest));
                buf.extend_from_slice(&(f.defaults_count as u32).to_le_bytes());
                buf.push(u8::from(f.is_async));
                buf.extend_from_slice(&(f.param_names.len() as u32).to_le_bytes());
                for p in &f.param_names {
                    write_str(buf, p);
                }
                buf.extend_from_slice(&(f.upvalues.len() as u32).to_le_bytes());
                for u in &f.upvalues {
                    buf.push(u8::from(u.is_local));
                    buf.extend_from_slice(&u.index.to_le_bytes());
                }
                encode_chunk(&f.chunk, buf);
            }
        }
    }
}

fn decode_chunk(bytes: &[u8], pos: &mut usize) -> Result<Chunk, String> {
    let name = read_str(bytes, pos)?;
    let code_len = read_u32_buf(bytes, pos)? as usize;
    if *pos + code_len > bytes.len() {
        return Err("truncated code in bytecode".to_string());
    }
    let code = bytes[*pos..*pos + code_len].to_vec();
    *pos += code_len;

    let lines_len = read_u32_buf(bytes, pos)? as usize;
    let mut lines = Vec::with_capacity(lines_len);
    for _ in 0..lines_len {
        lines.push(read_u32_buf(bytes, pos)?);
    }

    let const_len = read_u32_buf(bytes, pos)? as usize;
    let mut constants = Vec::with_capacity(const_len);
    for _ in 0..const_len {
        let tag = read_u8_buf(bytes, pos)?;
        let c = match tag {
            0 => Constant::Int(read_u64_buf(bytes, pos)? as i64),
            1 => Constant::Float(f64::from_bits(read_u64_buf(bytes, pos)?)),
            2 => Constant::Str(read_str(bytes, pos)?),
            3 => {
                let fname = read_str(bytes, pos)?;
                let arity = read_u32_buf(bytes, pos)? as usize;
                let required_arity = read_u32_buf(bytes, pos)? as usize;
                let has_rest = read_u8_buf(bytes, pos)? != 0;
                let defaults_count = read_u32_buf(bytes, pos)? as usize;
                let is_async = read_u8_buf(bytes, pos)? != 0;
                let pcount = read_u32_buf(bytes, pos)? as usize;
                let mut param_names = Vec::with_capacity(pcount);
                for _ in 0..pcount {
                    param_names.push(read_str(bytes, pos)?);
                }
                let ucount = read_u32_buf(bytes, pos)? as usize;
                let mut upvalues = Vec::with_capacity(ucount);
                for _ in 0..ucount {
                    let is_local = read_u8_buf(bytes, pos)? != 0;
                    let index = read_u16_buf(bytes, pos)?;
                    upvalues.push(UpvalueDesc { is_local, index });
                }
                let chunk = decode_chunk(bytes, pos)?;
                Constant::Fn(FnProto {
                    name: fname,
                    arity,
                    required_arity,
                    has_rest,
                    defaults_count,
                    is_async,
                    param_names,
                    upvalues,
                    chunk,
                })
            }
            other => return Err(format!("unknown constant tag {other}")),
        };
        constants.push(c);
    }

    Ok(Chunk { code, constants, lines, name })
}

pub fn byte_to_op(b: u8) -> Option<OpCode> {
    use OpCode::*;
    match b {
        0 => Some(Constant),
        1 => Some(Pop),
        2 => Some(Dup),
        3 => Some(Swap),
        4 => Some(Ghost),
        5 => Some(True),
        6 => Some(False),
        10 => Some(GetLocal),
        11 => Some(SetLocal),
        12 => Some(GetUpvalue),
        13 => Some(SetUpvalue),
        14 => Some(CloseUpvalue),
        15 => Some(GetGlobal),
        16 => Some(DefineGlobal),
        17 => Some(SetGlobal),
        20 => Some(Add),
        21 => Some(Sub),
        22 => Some(Mul),
        23 => Some(Div),
        24 => Some(Mod),
        25 => Some(Neg),
        26 => Some(Not),
        27 => Some(Eq),
        28 => Some(Neq),
        29 => Some(Lt),
        30 => Some(Lte),
        31 => Some(Gt),
        32 => Some(Gte),
        33 => Some(In),
        34 => Some(MakeRange),
        35 => Some(Nullish),
        40 => Some(Jump),
        41 => Some(JumpIfFalse),
        42 => Some(JumpIfTrue),
        43 => Some(JumpIfGhost),
        44 => Some(JumpIfFalsePeek),
        45 => Some(JumpIfTruePeek),
        50 => Some(Closure),
        51 => Some(Call),
        52 => Some(CallSpread),
        53 => Some(Return),
        54 => Some(CallMethod),
        55 => Some(CallMethodOpt),
        60 => Some(BuildList),
        61 => Some(BuildMap),
        62 => Some(ListAppend),
        63 => Some(ListExtend),
        64 => Some(MapInsert),
        65 => Some(MapExtend),
        66 => Some(ConcatStr),
        67 => Some(GetIndex),
        68 => Some(GetIndexOpt),
        69 => Some(SetIndex),
        70 => Some(GetProp),
        71 => Some(GetPropOpt),
        72 => Some(SetProp),
        75 => Some(ToIter),
        76 => Some(IterLen),
        80 => Some(PushHandler),
        81 => Some(PopHandler),
        82 => Some(Throw),
        83 => Some(Rethrow),
        90 => Some(BuildBlueprint),
        95 => Some(ImportModule),
        96 => Some(ExportValue),
        _ => None,
    }
}

impl fmt::Display for Chunk {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.disassemble())
    }
}
