use crate::value::Value;
use std::cell::RefCell;

thread_local! {
    static TEST_RESULTS: RefCell<Vec<TestEntry>> = RefCell::new(Vec::new());
    static CURRENT_SUITE: RefCell<Vec<String>> = RefCell::new(Vec::new());
}

#[derive(Debug, Clone)]
pub struct TestEntry {
    pub name: String,
    pub passed: bool,
    pub skipped: bool,
    pub message: Option<String>,
    pub ms: f64,
}

pub fn reset_results() {
    TEST_RESULTS.with(|r| r.borrow_mut().clear());
    CURRENT_SUITE.with(|s| s.borrow_mut().clear());
}

pub fn take_results() -> Vec<TestEntry> {
    TEST_RESULTS.with(|r| std::mem::take(&mut *r.borrow_mut()))
}

fn full_name(name: &str) -> String {
    CURRENT_SUITE.with(|s| {
        let parts = s.borrow();
        if parts.is_empty() {
            name.to_string()
        } else {
            format!("{} > {}", parts.join(" > "), name)
        }
    })
}

fn make_expect(actual: Value) -> Value {
    let a1 = actual.clone();
    let a2 = actual.clone();
    let a3 = actual.clone();
    let a4 = actual.clone();
    let a5 = actual.clone();
    let a6 = actual.clone();
    let a7 = actual.clone();
    let a8 = actual.clone();
    let a9 = actual.clone();
    Value::new_map(vec![
        (
            "to_be".to_string(),
            Value::new_native("expect.to_be", move |_vm, args| {
                let expected = args.first().cloned().unwrap_or(Value::Ghost);
                if !a1.equals(&expected) {
                    return Err(format!("expected {} to be {}, no cap", a1.repr_str(), expected.repr_str()));
                }
                Ok(Value::Bool(true))
            }),
        ),
        (
            "to_equal".to_string(),
            Value::new_native("expect.to_equal", move |_vm, args| {
                let expected = args.first().cloned().unwrap_or(Value::Ghost);
                if !a2.equals(&expected) {
                    return Err(format!("expected {} to equal {}", a2.repr_str(), expected.repr_str()));
                }
                Ok(Value::Bool(true))
            }),
        ),
        (
            "to_contain".to_string(),
            Value::new_native("expect.to_contain", move |_vm, args| {
                let item = args.first().cloned().unwrap_or(Value::Ghost);
                let found = match &a3 {
                    Value::List(l) => l.borrow().iter().any(|x| x.equals(&item)),
                    Value::Str(s) => s.contains(&item.display_str()),
                    Value::Map(m) => m.borrow().iter().any(|(k, _)| k == &item.display_str()),
                    _ => false,
                };
                if !found {
                    return Err(format!("expected {} to contain {}", a3.repr_str(), item.repr_str()));
                }
                Ok(Value::Bool(true))
            }),
        ),
        (
            "to_be_truthy".to_string(),
            Value::new_native("expect.to_be_truthy", move |_vm, _| {
                if !a4.is_truthy() {
                    return Err(format!("expected {} to be truthy", a4.repr_str()));
                }
                Ok(Value::Bool(true))
            }),
        ),
        (
            "to_be_falsy".to_string(),
            Value::new_native("expect.to_be_falsy", move |_vm, _| {
                if a5.is_truthy() {
                    return Err(format!("expected {} to be falsy", a5.repr_str()));
                }
                Ok(Value::Bool(true))
            }),
        ),
        (
            "to_be_ghost".to_string(),
            Value::new_native("expect.to_be_ghost", move |_vm, _| {
                if !matches!(a6, Value::Ghost) {
                    return Err(format!("expected ghost, got {}", a6.repr_str()));
                }
                Ok(Value::Bool(true))
            }),
        ),
        (
            "to_be_gt".to_string(),
            Value::new_native("expect.to_be_gt", move |_vm, args| {
                let x = a7.as_f64().ok_or("expect.to_be_gt: actual is not a number")?;
                let y = args.first().and_then(|v| v.as_f64()).ok_or("expect.to_be_gt: expected number")?;
                if !(x > y) {
                    return Err(format!("expected {x} to be > {y}"));
                }
                Ok(Value::Bool(true))
            }),
        ),
        (
            "to_be_lt".to_string(),
            Value::new_native("expect.to_be_lt", move |_vm, args| {
                let x = a8.as_f64().ok_or("expect.to_be_lt: actual is not a number")?;
                let y = args.first().and_then(|v| v.as_f64()).ok_or("expect.to_be_lt: expected number")?;
                if !(x < y) {
                    return Err(format!("expected {x} to be < {y}"));
                }
                Ok(Value::Bool(true))
            }),
        ),
        (
            "to_throw".to_string(),
            Value::new_native("expect.to_throw", move |vm, args| {
                let needle = args.first().map(|v| v.display_str());
                match vm.call_value(a9.clone(), Vec::new()) {
                    Ok(_) => Err("expected function to crashout, but it ate instead".to_string()),
                    Err(e) => {
                        if let Some(sub) = needle {
                            if !e.contains(&sub) {
                                return Err(format!("expected error containing {sub:?}, got {e:?}"));
                            }
                        }
                        Ok(Value::Bool(true))
                    }
                }
            }),
        ),
    ])
}

pub fn build_module() -> Value {
    Value::new_module(
        "testing",
        vec![
            (
                "describe".to_string(),
                Value::new_native("testing.describe", |vm, args| {
                    let name = args.first().map(|v| v.display_str()).ok_or("testing.describe: missing name")?;
                    let f = args.get(1).cloned().ok_or("testing.describe: missing function")?;
                    CURRENT_SUITE.with(|s| s.borrow_mut().push(name));
                    let res = vm.call_value(f, Vec::new());
                    CURRENT_SUITE.with(|s| { s.borrow_mut().pop(); });
                    res?;
                    Ok(Value::Ghost)
                }),
            ),
            (
                "test".to_string(),
                Value::new_native("testing.test", |vm, args| {
                    let name = args.first().map(|v| v.display_str()).ok_or("testing.test: missing name")?;
                    let f = args.get(1).cloned().ok_or("testing.test: missing function")?;
                    #[cfg(target_arch = "wasm32")]
                    let (res, ms) = {
                        let start = crate::wasm::now_ms();
                        let r = vm.call_value(f, Vec::new());
                        let elapsed = (crate::wasm::now_ms() - start).max(0.0);
                        (r, elapsed)
                    };
                    #[cfg(not(target_arch = "wasm32"))]
                    let (res, ms) = {
                        let start = std::time::Instant::now();
                        let r = vm.call_value(f, Vec::new());
                        let elapsed = start.elapsed().as_secs_f64() * 1000.0;
                        (r, elapsed)
                    };
                    let entry = match res {
                        Ok(_) => TestEntry { name: full_name(&name), passed: true, skipped: false, message: None, ms },
                        Err(e) => TestEntry { name: full_name(&name), passed: false, skipped: false, message: Some(e), ms },
                    };
                    TEST_RESULTS.with(|r| r.borrow_mut().push(entry));
                    Ok(Value::Ghost)
                }),
            ),
            (
                "skip".to_string(),
                Value::new_native("testing.skip", |_vm, args| {
                    let name = args.first().map(|v| v.display_str()).unwrap_or_else(|| "unnamed".to_string());
                    let reason = args.get(1).map(|v| v.display_str());
                    TEST_RESULTS.with(|r| {
                        r.borrow_mut().push(TestEntry {
                            name: full_name(&name),
                            passed: true,
                            skipped: true,
                            message: reason,
                            ms: 0.0,
                        });
                    });
                    Ok(Value::Ghost)
                }),
            ),
            (
                "expect".to_string(),
                Value::new_native("testing.expect", |_vm, args| {
                    let val = args.into_iter().next().unwrap_or(Value::Ghost);
                    Ok(make_expect(val))
                }),
            ),
        ],
    )
}
