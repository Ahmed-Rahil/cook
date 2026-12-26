use cook::bytecode::{Chunk, STANDALONE_MAGIC};
use cook::diagnostic::supports_color;
use cook::vm::VM;
use std::env;
use std::fs;
use std::io::{Read, Seek, SeekFrom};

fn try_run_embedded_binary() -> Option<i32> {
    let exe = env::current_exe().ok()?;
    let mut file = fs::File::open(exe).ok()?;
    let file_len = file.metadata().ok()?.len();
    if file_len < 16 {
        return None;
    }
    file.seek(SeekFrom::End(-16)).ok()?;
    let mut footer = [0u8; 16];
    file.read_exact(&mut footer).ok()?;
    if &footer[8..16] != STANDALONE_MAGIC {
        return None;
    }
    let payload_len = u64::from_le_bytes(footer[0..8].try_into().ok()?);
    if payload_len + 16 > file_len {
        return None;
    }
    file.seek(SeekFrom::End(-(16 + payload_len as i64))).ok()?;
    let mut payload = vec![0u8; payload_len as usize];
    file.read_exact(&mut payload).ok()?;
    let chunk = match Chunk::decode(&payload) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("cooked [E399]: corrupted embedded bytecode: {e}");
            return Some(1);
        }
    };
    let mut vm = VM::new();
    vm.script_args = env::args().skip(1).collect();
    match vm.run_chunk(chunk) {
        Ok(_) => Some(0),
        Err(diag) => {
            eprint!("{}", diag.render(None, supports_color()));
            Some(1)
        }
    }
}

fn main() {
    if let Some(code) = try_run_embedded_binary() {
        std::process::exit(code);
    }
    let args: Vec<String> = env::args().skip(1).collect();
    let code = cook::cli::run_cli(args);
    std::process::exit(code);
}
