use crate::value::Value;
#[cfg(not(target_arch = "wasm32"))]
use std::fs;
#[cfg(not(target_arch = "wasm32"))]
use std::path::Path;

#[cfg(not(target_arch = "wasm32"))]
fn expect_str(args: &[Value], idx: usize, fn_name: &str) -> Result<String, String> {
    match args.get(idx) {
        Some(Value::Str(s)) => Ok(s.clone()),
        Some(other) => Err(format!("fs.{fn_name}: expected str for arg {idx}, got {}", other.type_name())),
        None => Err(format!("fs.{fn_name}: missing argument {idx}")),
    }
}

#[cfg(target_arch = "wasm32")]
pub fn build_module() -> Value {
    let fns = ["read", "write", "append", "exists", "is_file", "is_dir", "rm", "mkdir", "ls", "size", "copy", "rename", "cwd", "temp_dir"];
    let exports = fns
        .into_iter()
        .map(|name| {
            let full = format!("fs.{name}");
            (
                name.to_string(),
                Value::new_native(full.clone(), move |_vm, _args| {
                    Err(format!("{full} is disabled in the browser WASM sandbox — use the native cook CLI"))
                }),
            )
        })
        .collect();
    Value::new_module("fs", exports)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn build_module() -> Value {
    Value::new_module(
        "fs",
        vec![
            (
                "read".to_string(),
                Value::new_native("fs.read", |_vm, args| {
                    let p = expect_str(&args, 0, "read")?;
                    fs::read_to_string(&p)
                        .map(Value::Str)
                        .map_err(|e| format!("fs.read '{p}': {e}"))
                }),
            ),
            (
                "write".to_string(),
                Value::new_native("fs.write", |_vm, args| {
                    let p = expect_str(&args, 0, "write")?;
                    let content = match args.get(1) {
                        Some(v) => v.display_str(),
                        None => return Err("fs.write: missing content argument".to_string()),
                    };
                    if let Some(parent) = Path::new(&p).parent() {
                        if !parent.as_os_str().is_empty() && !parent.exists() {
                            let _ = fs::create_dir_all(parent);
                        }
                    }
                    fs::write(&p, content)
                        .map(|_| Value::Bool(true))
                        .map_err(|e| format!("fs.write '{p}': {e}"))
                }),
            ),
            (
                "append".to_string(),
                Value::new_native("fs.append", |_vm, args| {
                    use std::io::Write;
                    let p = expect_str(&args, 0, "append")?;
                    let content = match args.get(1) {
                        Some(v) => v.display_str(),
                        None => return Err("fs.append: missing content argument".to_string()),
                    };
                    let mut file = fs::OpenOptions::new()
                        .create(true)
                        .append(true)
                        .open(&p)
                        .map_err(|e| format!("fs.append '{p}': {e}"))?;
                    file.write_all(content.as_bytes())
                        .map(|_| Value::Bool(true))
                        .map_err(|e| format!("fs.append '{p}': {e}"))
                }),
            ),
            (
                "exists".to_string(),
                Value::new_native("fs.exists", |_vm, args| {
                    let p = expect_str(&args, 0, "exists")?;
                    Ok(Value::Bool(Path::new(&p).exists()))
                }),
            ),
            (
                "is_file".to_string(),
                Value::new_native("fs.is_file", |_vm, args| {
                    let p = expect_str(&args, 0, "is_file")?;
                    Ok(Value::Bool(Path::new(&p).is_file()))
                }),
            ),
            (
                "is_dir".to_string(),
                Value::new_native("fs.is_dir", |_vm, args| {
                    let p = expect_str(&args, 0, "is_dir")?;
                    Ok(Value::Bool(Path::new(&p).is_dir()))
                }),
            ),
            (
                "rm".to_string(),
                Value::new_native("fs.rm", |_vm, args| {
                    let p = expect_str(&args, 0, "rm")?;
                    let path = Path::new(&p);
                    if !path.exists() {
                        return Ok(Value::Bool(false));
                    }
                    if path.is_dir() {
                        fs::remove_dir_all(path).map_err(|e| format!("fs.rm '{p}': {e}"))?;
                    } else {
                        fs::remove_file(path).map_err(|e| format!("fs.rm '{p}': {e}"))?;
                    }
                    Ok(Value::Bool(true))
                }),
            ),
            (
                "mkdir".to_string(),
                Value::new_native("fs.mkdir", |_vm, args| {
                    let p = expect_str(&args, 0, "mkdir")?;
                    fs::create_dir_all(&p)
                        .map(|_| Value::Bool(true))
                        .map_err(|e| format!("fs.mkdir '{p}': {e}"))
                }),
            ),
            (
                "ls".to_string(),
                Value::new_native("fs.ls", |_vm, args| {
                    let p = args
                        .first()
                        .and_then(|v| match v {
                            Value::Str(s) => Some(s.clone()),
                            _ => None,
                        })
                        .unwrap_or_else(|| ".".to_string());
                    let mut names = Vec::new();
                    for entry in fs::read_dir(&p).map_err(|e| format!("fs.ls '{p}': {e}"))? {
                        let entry = entry.map_err(|e| format!("fs.ls '{p}': {e}"))?;
                        names.push(entry.file_name().to_string_lossy().into_owned());
                    }
                    names.sort();
                    Ok(Value::new_list(names.into_iter().map(Value::Str).collect()))
                }),
            ),
            (
                "size".to_string(),
                Value::new_native("fs.size", |_vm, args| {
                    let p = expect_str(&args, 0, "size")?;
                    let meta = fs::metadata(&p).map_err(|e| format!("fs.size '{p}': {e}"))?;
                    Ok(Value::Int(meta.len() as i64))
                }),
            ),
            (
                "copy".to_string(),
                Value::new_native("fs.copy", |_vm, args| {
                    let src = expect_str(&args, 0, "copy")?;
                    let dst = expect_str(&args, 1, "copy")?;
                    fs::copy(&src, &dst)
                        .map(|n| Value::Int(n as i64))
                        .map_err(|e| format!("fs.copy '{src}' -> '{dst}': {e}"))
                }),
            ),
            (
                "rename".to_string(),
                Value::new_native("fs.rename", |_vm, args| {
                    let src = expect_str(&args, 0, "rename")?;
                    let dst = expect_str(&args, 1, "rename")?;
                    fs::rename(&src, &dst)
                        .map(|_| Value::Bool(true))
                        .map_err(|e| format!("fs.rename '{src}' -> '{dst}': {e}"))
                }),
            ),
            (
                "cwd".to_string(),
                Value::new_native("fs.cwd", |_vm, _args| {
                    std::env::current_dir()
                        .map(|p| Value::Str(p.to_string_lossy().into_owned()))
                        .map_err(|e| format!("fs.cwd: {e}"))
                }),
            ),
            (
                "temp_dir".to_string(),
                Value::new_native("fs.temp_dir", |_vm, _args| {
                    Ok(Value::Str(std::env::temp_dir().to_string_lossy().into_owned()))
                }),
            ),
        ],
    )
}
