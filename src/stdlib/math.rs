use crate::value::Value;
use std::sync::atomic::{AtomicU64, Ordering};
#[cfg(not(target_arch = "wasm32"))]
use std::time::{SystemTime, UNIX_EPOCH};

static RNG_STATE: AtomicU64 = AtomicU64::new(0x9E37_79B9_7F4A_7C15);

fn next_u64() -> u64 {
    let mut s = RNG_STATE.load(Ordering::Relaxed);
    if s == 0x9E37_79B9_7F4A_7C15 {
        #[cfg(target_arch = "wasm32")]
        {
            let mut buf = [0u8; 8];
            crate::wasm::random_bytes(&mut buf);
            s ^= u64::from_le_bytes(buf) ^ (crate::wasm::now_ms().to_bits());
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .map(|d| d.as_nanos() as u64)
                .unwrap_or(1234567);
            s ^= nanos ^ (std::process::id() as u64).rotate_left(17);
        }
    }
    // xorshift64*
    s ^= s >> 12;
    s ^= s << 25;
    s ^= s >> 27;
    RNG_STATE.store(s, Ordering::Relaxed);
    s.wrapping_mul(0x2545_F491_4F6C_DD1D)
}

fn num(args: &[Value], idx: usize, name: &str) -> Result<f64, String> {
    args.get(idx)
        .and_then(|v| v.as_f64())
        .ok_or_else(|| format!("math.{name}: expected number for arg {idx}"))
}

fn wrap_num(f: f64) -> Value {
    if f.is_finite() && f.fract() == 0.0 && f >= i64::MIN as f64 && f <= i64::MAX as f64 {
        Value::Int(f as i64)
    } else {
        Value::Float(f)
    }
}

pub fn build_module() -> Value {
    Value::new_module(
        "math",
        vec![
            ("PI".to_string(), Value::Float(std::f64::consts::PI)),
            ("E".to_string(), Value::Float(std::f64::consts::E)),
            ("TAU".to_string(), Value::Float(std::f64::consts::TAU)),
            ("INF".to_string(), Value::Float(f64::INFINITY)),
            (
                "abs".to_string(),
                Value::new_native("math.abs", |_vm, args| match args.first() {
                    Some(Value::Int(i)) => Ok(Value::Int(i.wrapping_abs())),
                    Some(Value::Float(f)) => Ok(Value::Float(f.abs())),
                    _ => Err("math.abs: expected number".to_string()),
                }),
            ),
            (
                "floor".to_string(),
                Value::new_native("math.floor", |_vm, args| Ok(Value::Int(num(&args, 0, "floor")?.floor() as i64))),
            ),
            (
                "ceil".to_string(),
                Value::new_native("math.ceil", |_vm, args| Ok(Value::Int(num(&args, 0, "ceil")?.ceil() as i64))),
            ),
            (
                "round".to_string(),
                Value::new_native("math.round", |_vm, args| {
                    let x = num(&args, 0, "round")?;
                    if let Some(d) = args.get(1).and_then(|v| v.as_f64()) {
                        let factor = 10f64.powi(d as i32);
                        Ok(Value::Float((x * factor).round() / factor))
                    } else {
                        Ok(Value::Int(x.round() as i64))
                    }
                }),
            ),
            ("sqrt".to_string(), Value::new_native("math.sqrt", |_vm, a| Ok(Value::Float(num(&a, 0, "sqrt")?.sqrt())))),
            ("cbrt".to_string(), Value::new_native("math.cbrt", |_vm, a| Ok(Value::Float(num(&a, 0, "cbrt")?.cbrt())))),
            ("pow".to_string(), Value::new_native("math.pow", |_vm, a| Ok(wrap_num(num(&a, 0, "pow")?.powf(num(&a, 1, "pow")?))))),
            ("log".to_string(), Value::new_native("math.log", |_vm, a| Ok(Value::Float(num(&a, 0, "log")?.ln())))),
            ("log10".to_string(), Value::new_native("math.log10", |_vm, a| Ok(Value::Float(num(&a, 0, "log10")?.log10())))),
            ("exp".to_string(), Value::new_native("math.exp", |_vm, a| Ok(Value::Float(num(&a, 0, "exp")?.exp())))),
            ("sin".to_string(), Value::new_native("math.sin", |_vm, a| Ok(Value::Float(num(&a, 0, "sin")?.sin())))),
            ("cos".to_string(), Value::new_native("math.cos", |_vm, a| Ok(Value::Float(num(&a, 0, "cos")?.cos())))),
            ("tan".to_string(), Value::new_native("math.tan", |_vm, a| Ok(Value::Float(num(&a, 0, "tan")?.tan())))),
            ("asin".to_string(), Value::new_native("math.asin", |_vm, a| Ok(Value::Float(num(&a, 0, "asin")?.asin())))),
            ("acos".to_string(), Value::new_native("math.acos", |_vm, a| Ok(Value::Float(num(&a, 0, "acos")?.acos())))),
            ("atan".to_string(), Value::new_native("math.atan", |_vm, a| Ok(Value::Float(num(&a, 0, "atan")?.atan())))),
            ("atan2".to_string(), Value::new_native("math.atan2", |_vm, a| Ok(Value::Float(num(&a, 0, "atan2")?.atan2(num(&a, 1, "atan2")?))))),
            (
                "min".to_string(),
                Value::new_native("math.min", |_vm, args| {
                    let vals: Vec<Value> = if args.len() == 1 {
                        if let Value::List(l) = &args[0] { l.borrow().clone() } else { args }
                    } else { args };
                    if vals.is_empty() { return Err("math.min: empty input".to_string()); }
                    let mut best = vals[0].clone();
                    let mut best_f = best.as_f64().ok_or("math.min: expected numbers")?;
                    for v in &vals[1..] {
                        let f = v.as_f64().ok_or("math.min: expected numbers")?;
                        if f < best_f { best_f = f; best = v.clone(); }
                    }
                    Ok(best)
                }),
            ),
            (
                "max".to_string(),
                Value::new_native("math.max", |_vm, args| {
                    let vals: Vec<Value> = if args.len() == 1 {
                        if let Value::List(l) = &args[0] { l.borrow().clone() } else { args }
                    } else { args };
                    if vals.is_empty() { return Err("math.max: empty input".to_string()); }
                    let mut best = vals[0].clone();
                    let mut best_f = best.as_f64().ok_or("math.max: expected numbers")?;
                    for v in &vals[1..] {
                        let f = v.as_f64().ok_or("math.max: expected numbers")?;
                        if f > best_f { best_f = f; best = v.clone(); }
                    }
                    Ok(best)
                }),
            ),
            (
                "clamp".to_string(),
                Value::new_native("math.clamp", |_vm, args| {
                    let x = num(&args, 0, "clamp")?;
                    let lo = num(&args, 1, "clamp")?;
                    let hi = num(&args, 2, "clamp")?;
                    Ok(wrap_num(x.max(lo).min(hi)))
                }),
            ),
            (
                "sum".to_string(),
                Value::new_native("math.sum", |_vm, args| {
                    let list = match args.first() {
                        Some(Value::List(l)) => l.borrow().clone(),
                        _ => args,
                    };
                    let mut total = 0.0;
                    let mut all_int = true;
                    for v in list {
                        match v {
                            Value::Int(i) => total += i as f64,
                            Value::Float(f) => { all_int = false; total += f; }
                            _ => return Err("math.sum: expected numbers".to_string()),
                        }
                    }
                    if all_int { Ok(Value::Int(total as i64)) } else { Ok(Value::Float(total)) }
                }),
            ),
            (
                "avg".to_string(),
                Value::new_native("math.avg", |_vm, args| {
                    let list = match args.first() {
                        Some(Value::List(l)) => l.borrow().clone(),
                        _ => args,
                    };
                    if list.is_empty() { return Ok(Value::Float(0.0)); }
                    let mut total = 0.0;
                    for v in &list {
                        total += v.as_f64().ok_or("math.avg: expected numbers")?;
                    }
                    Ok(Value::Float(total / list.len() as f64))
                }),
            ),
            (
                "rand".to_string(),
                Value::new_native("math.rand", |_vm, _args| {
                    let f = (next_u64() >> 11) as f64 / ((1u64 << 53) as f64);
                    Ok(Value::Float(f))
                }),
            ),
            (
                "rand_int".to_string(),
                Value::new_native("math.rand_int", |_vm, args| {
                    let lo = args.first().and_then(|v| match v { Value::Int(i) => Some(*i), _ => None }).ok_or("math.rand_int: expected min int")?;
                    let hi = args.get(1).and_then(|v| match v { Value::Int(i) => Some(*i), _ => None }).ok_or("math.rand_int: expected max int")?;
                    if hi < lo { return Err("math.rand_int: max must be >= min".to_string()); }
                    let span = (hi - lo + 1) as u64;
                    let r = (next_u64() % span) as i64;
                    Ok(Value::Int(lo + r))
                }),
            ),
            (
                "seed".to_string(),
                Value::new_native("math.seed", |_vm, args| {
                    let s = args.first().and_then(|v| match v { Value::Int(i) => Some(*i as u64), _ => None }).ok_or("math.seed: expected int")?;
                    RNG_STATE.store(if s == 0 { 1 } else { s }, Ordering::Relaxed);
                    Ok(Value::Ghost)
                }),
            ),
            ("is_nan".to_string(), Value::new_native("math.is_nan", |_vm, a| Ok(Value::Bool(a.first().and_then(|v| v.as_f64()).map_or(false, |f| f.is_nan()))))),
            ("is_inf".to_string(), Value::new_native("math.is_inf", |_vm, a| Ok(Value::Bool(a.first().and_then(|v| v.as_f64()).map_or(false, |f| f.is_infinite()))))),
        ],
    )
}
