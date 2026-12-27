use crate::value::Value;
#[cfg(not(target_arch = "wasm32"))]
use std::process::Command;

#[cfg(target_arch = "wasm32")]
pub fn build_env_module() -> Value {
    let fns = ["get", "set", "remove", "has", "all"];
    Value::new_module(
        "env",
        fns.into_iter()
            .map(|name| {
                let full = format!("env.{name}");
                (
                    name.to_string(),
                    Value::new_native(full.clone(), move |_vm, _args| {
                        Err(format!("{full} is disabled in the browser WASM sandbox"))
                    }),
                )
            })
            .collect(),
    )
}

#[cfg(target_arch = "wasm32")]
pub fn build_os_module() -> Value {
    Value::new_module(
        "os",
        vec![
            ("platform".to_string(), Value::new_native("os.platform", |_vm, _| Ok(Value::Str("wasm32".to_string())))),
            ("arch".to_string(), Value::new_native("os.arch", |_vm, _| Ok(Value::Str("wasm32".to_string())))),
            ("args".to_string(), Value::new_native("os.args", |_vm, _| Ok(Value::new_list(vec![])))),
            ("exec".to_string(), Value::new_native("os.exec", |_vm, _| Err("os.exec is disabled in the browser WASM sandbox".to_string()))),
            ("exit".to_string(), Value::new_native("os.exit", |_vm, args| {
                let code = args.first().and_then(|v| match v { Value::Int(i) => Some(*i), _ => None }).unwrap_or(0);
                Err(format!("sandbox exited with status {code}"))
            })),
        ],
    )
}

#[cfg(not(target_arch = "wasm32"))]
pub fn build_env_module() -> Value {
    Value::new_module(
        "env",
        vec![
            (
                "get".to_string(),
                Value::new_native("env.get", |_vm, args| {
                    let key = args.first().map(|v| v.display_str()).ok_or("env.get: missing key")?;
                    let fallback = args.get(1).cloned().unwrap_or(Value::Ghost);
                    match std::env::var(&key) {
                        Ok(val) => Ok(Value::Str(val)),
                        Err(_) => Ok(fallback),
                    }
                }),
            ),
            (
                "set".to_string(),
                Value::new_native("env.set", |_vm, args| {
                    let key = args.first().map(|v| v.display_str()).ok_or("env.set: missing key")?;
                    let val = args.get(1).map(|v| v.display_str()).ok_or("env.set: missing value")?;
                    std::env::set_var(&key, &val);
                    Ok(Value::Bool(true))
                }),
            ),
            (
                "remove".to_string(),
                Value::new_native("env.remove", |_vm, args| {
                    let key = args.first().map(|v| v.display_str()).ok_or("env.remove: missing key")?;
                    std::env::remove_var(&key);
                    Ok(Value::Bool(true))
                }),
            ),
            (
                "has".to_string(),
                Value::new_native("env.has", |_vm, args| {
                    let key = args.first().map(|v| v.display_str()).ok_or("env.has: missing key")?;
                    Ok(Value::Bool(std::env::var_os(&key).is_some()))
                }),
            ),
            (
                "all".to_string(),
                Value::new_native("env.all", |_vm, _args| {
                    let entries = std::env::vars().map(|(k, v)| (k, Value::Str(v))).collect();
                    Ok(Value::new_map(entries))
                }),
            ),
        ],
    )
}

#[cfg(not(target_arch = "wasm32"))]
pub fn build_os_module() -> Value {
    Value::new_module(
        "os",
        vec![
            ("platform".to_string(), Value::new_native("os.platform", |_vm, _| Ok(Value::Str(std::env::consts::OS.to_string())))),
            ("arch".to_string(), Value::new_native("os.arch", |_vm, _| Ok(Value::Str(std::env::consts::ARCH.to_string())))),
            ("pid".to_string(), Value::new_native("os.pid", |_vm, _| Ok(Value::Int(std::process::id() as i64)))),
            (
                "cpus".to_string(),
                Value::new_native("os.cpus", |_vm, _| {
                    let n = std::thread::available_parallelism().map(|p| p.get()).unwrap_or(1);
                    Ok(Value::Int(n as i64))
                }),
            ),
            (
                "args".to_string(),
                Value::new_native("os.args", |vm, _| {
                    Ok(Value::new_list(vm.script_args.iter().cloned().map(Value::Str).collect()))
                }),
            ),
            (
                "cwd".to_string(),
                Value::new_native("os.cwd", |_vm, _| {
                    std::env::current_dir()
                        .map(|p| Value::Str(p.to_string_lossy().into_owned()))
                        .map_err(|e| format!("os.cwd: {e}"))
                }),
            ),
            (
                "chdir".to_string(),
                Value::new_native("os.chdir", |_vm, args| {
                    let dir = args.first().map(|v| v.display_str()).ok_or("os.chdir: missing directory")?;
                    std::env::set_current_dir(&dir)
                        .map(|_| Value::Bool(true))
                        .map_err(|e| format!("os.chdir '{dir}': {e}"))
                }),
            ),
            (
                "home".to_string(),
                Value::new_native("os.home", |_vm, _| {
                    let h = std::env::var("HOME")
                        .or_else(|_| std::env::var("USERPROFILE"))
                        .unwrap_or_default();
                    Ok(Value::Str(h))
                }),
            ),
            (
                "hostname".to_string(),
                Value::new_native("os.hostname", |_vm, _| {
                    let h = std::env::var("HOSTNAME")
                        .or_else(|_| {
                            Command::new("hostname")
                                .output()
                                .ok()
                                .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
                                .ok_or(())
                        })
                        .unwrap_or_else(|_| "localhost".to_string());
                    Ok(Value::Str(h))
                }),
            ),
            (
                "exec".to_string(),
                Value::new_native("os.exec", |_vm, args| {
                    let cmd = args.first().map(|v| v.display_str()).ok_or("os.exec: missing command")?;
                    let output = if cfg!(target_os = "windows") {
                        Command::new("cmd").args(["/C", &cmd]).output()
                    } else {
                        Command::new("sh").args(["-c", &cmd]).output()
                    }
                    .map_err(|e| format!("os.exec: {e}"))?;
                    Ok(Value::new_map(vec![
                        ("status".to_string(), Value::Int(output.status.code().unwrap_or(-1) as i64)),
                        ("ok".to_string(), Value::Bool(output.status.success())),
                        ("stdout".to_string(), Value::Str(String::from_utf8_lossy(&output.stdout).into_owned())),
                        ("stderr".to_string(), Value::Str(String::from_utf8_lossy(&output.stderr).into_owned())),
                    ]))
                }),
            ),
            (
                "exit".to_string(),
                Value::new_native("os.exit", |_vm, args| {
                    let code = args.first().and_then(|v| match v { Value::Int(i) => Some(*i as i32), _ => None }).unwrap_or(0);
                    std::process::exit(code);
                }),
            ),
        ],
    )
}
