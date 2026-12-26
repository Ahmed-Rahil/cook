use crate::value::Value;
use std::path::{Component, Path, PathBuf};

fn arg_str(args: &[Value], idx: usize, name: &str) -> Result<String, String> {
    match args.get(idx) {
        Some(Value::Str(s)) => Ok(s.clone()),
        Some(other) => Err(format!("path.{name}: expected str, got {}", other.type_name())),
        None => Err(format!("path.{name}: missing argument {idx}")),
    }
}

pub fn build_module() -> Value {
    Value::new_module(
        "path",
        vec![
            (
                "join".to_string(),
                Value::new_native("path.join", |_vm, args| {
                    let mut buf = PathBuf::new();
                    for a in args {
                        buf.push(a.display_str());
                    }
                    Ok(Value::Str(buf.to_string_lossy().into_owned()))
                }),
            ),
            (
                "dirname".to_string(),
                Value::new_native("path.dirname", |_vm, args| {
                    let p = arg_str(&args, 0, "dirname")?;
                    let dir = Path::new(&p)
                        .parent()
                        .map(|d| d.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    Ok(Value::Str(if dir.is_empty() { ".".to_string() } else { dir }))
                }),
            ),
            (
                "basename".to_string(),
                Value::new_native("path.basename", |_vm, args| {
                    let p = arg_str(&args, 0, "basename")?;
                    let base = Path::new(&p)
                        .file_name()
                        .map(|d| d.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    Ok(Value::Str(base))
                }),
            ),
            (
                "stem".to_string(),
                Value::new_native("path.stem", |_vm, args| {
                    let p = arg_str(&args, 0, "stem")?;
                    let stem = Path::new(&p)
                        .file_stem()
                        .map(|d| d.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    Ok(Value::Str(stem))
                }),
            ),
            (
                "ext".to_string(),
                Value::new_native("path.ext", |_vm, args| {
                    let p = arg_str(&args, 0, "ext")?;
                    let ext = Path::new(&p)
                        .extension()
                        .map(|d| format!(".{}", d.to_string_lossy()))
                        .unwrap_or_default();
                    Ok(Value::Str(ext))
                }),
            ),
            (
                "is_abs".to_string(),
                Value::new_native("path.is_abs", |_vm, args| {
                    let p = arg_str(&args, 0, "is_abs")?;
                    Ok(Value::Bool(Path::new(&p).is_absolute()))
                }),
            ),
            (
                "normalize".to_string(),
                Value::new_native("path.normalize", |_vm, args| {
                    let p = arg_str(&args, 0, "normalize")?;
                    let mut out = PathBuf::new();
                    for comp in Path::new(&p).components() {
                        match comp {
                            Component::CurDir => {}
                            Component::ParentDir => {
                                if !out.pop() {
                                    out.push("..");
                                }
                            }
                            other => out.push(other),
                        }
                    }
                    let s = out.to_string_lossy().into_owned();
                    Ok(Value::Str(if s.is_empty() { ".".to_string() } else { s }))
                }),
            ),
        ],
    )
}
