use crate::value::Value;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

/// Convert Unix seconds to ISO-8601 UTC string (Howard Hinnant civil-from-days algorithm).
pub fn unix_to_iso(secs: i64, millis: u32) -> String {
    let days = secs.div_euclid(86_400);
    let secs_of_day = secs.rem_euclid(86_400);
    let hour = secs_of_day / 3600;
    let min = (secs_of_day % 3600) / 60;
    let sec = secs_of_day % 60;

    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let mut y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    if m <= 2 {
        y += 1;
    }
    format!("{y:04}-{m:02}-{d:02}T{hour:02}:{min:02}:{sec:02}.{millis:03}Z")
}

pub fn format_duration(ms: f64) -> String {
    if ms < 1.0 {
        format!("{:.2}us", ms * 1000.0)
    } else if ms < 1000.0 {
        format!("{:.2}ms", ms)
    } else if ms < 60_000.0 {
        format!("{:.2}s", ms / 1000.0)
    } else {
        let total_s = (ms / 1000.0).round() as u64;
        format!("{}m {}s", total_s / 60, total_s % 60)
    }
}

pub fn build_module() -> Value {
    Value::new_module(
        "time",
        vec![
            (
                "now".to_string(),
                Value::new_native("time.now", |_vm, _args| {
                    let s = SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .map(|d| d.as_secs_f64())
                        .unwrap_or(0.0);
                    Ok(Value::Float(s))
                }),
            ),
            (
                "now_ms".to_string(),
                Value::new_native("time.now_ms", |_vm, _args| {
                    let ms = SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .map(|d| d.as_millis() as i64)
                        .unwrap_or(0);
                    Ok(Value::Int(ms))
                }),
            ),
            (
                "now_ns".to_string(),
                Value::new_native("time.now_ns", |_vm, _args| {
                    let ns = SystemTime::now()
                        .duration_since(UNIX_EPOCH)
                        .map(|d| d.as_nanos() as i64)
                        .unwrap_or(0);
                    Ok(Value::Int(ns))
                }),
            ),
            (
                "iso".to_string(),
                Value::new_native("time.iso", |_vm, args| {
                    let (secs, millis) = if let Some(v) = args.first().and_then(|x| x.as_f64()) {
                        let s = v.floor() as i64;
                        let ms = ((v - v.floor()) * 1000.0).round() as u32;
                        (s, ms)
                    } else {
                        let d = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
                        (d.as_secs() as i64, d.subsec_millis())
                    };
                    Ok(Value::Str(unix_to_iso(secs, millis)))
                }),
            ),
            (
                "sleep".to_string(),
                Value::new_native("time.sleep", |_vm, args| {
                    let ms = args.first().and_then(|v| v.as_f64()).unwrap_or(0.0).max(0.0);
                    std::thread::sleep(Duration::from_secs_f64(ms / 1000.0));
                    Ok(Value::Ghost)
                }),
            ),
            (
                "measure".to_string(),
                Value::new_native("time.measure", |vm, args| {
                    let func = args.into_iter().next().ok_or("time.measure: expected function")?;
                    let start = Instant::now();
                    let result = vm.call_value(func, Vec::new())?;
                    let ms = start.elapsed().as_secs_f64() * 1000.0;
                    Ok(Value::new_map(vec![
                        ("ms".to_string(), Value::Float(ms)),
                        ("formatted".to_string(), Value::Str(format_duration(ms))),
                        ("result".to_string(), result),
                    ]))
                }),
            ),
            (
                "format_duration".to_string(),
                Value::new_native("time.format_duration", |_vm, args| {
                    let ms = args.first().and_then(|v| v.as_f64()).ok_or("time.format_duration: expected ms number")?;
                    Ok(Value::Str(format_duration(ms)))
                }),
            ),
        ],
    )
}
