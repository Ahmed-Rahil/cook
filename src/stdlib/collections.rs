use crate::value::{map_get, map_set, Value};

fn get_list(args: &[Value], idx: usize, name: &str) -> Result<Vec<Value>, String> {
    match args.get(idx) {
        Some(Value::List(l)) => Ok(l.borrow().clone()),
        Some(other) => Err(format!("collections.{name}: expected list, got {}", other.type_name())),
        None => Err(format!("collections.{name}: missing argument {idx}")),
    }
}

pub fn build_module() -> Value {
    Value::new_module(
        "collections",
        vec![
            (
                "unique".to_string(),
                Value::new_native("collections.unique", |_vm, args| {
                    let list = get_list(&args, 0, "unique")?;
                    let mut out: Vec<Value> = Vec::new();
                    for item in list {
                        if !out.iter().any(|x| x.equals(&item)) {
                            out.push(item);
                        }
                    }
                    Ok(Value::new_list(out))
                }),
            ),
            (
                "flatten".to_string(),
                Value::new_native("collections.flatten", |_vm, args| {
                    let list = get_list(&args, 0, "flatten")?;
                    let mut out = Vec::new();
                    for item in list {
                        if let Value::List(inner) = item {
                            out.extend(inner.borrow().iter().cloned());
                        } else {
                            out.push(item);
                        }
                    }
                    Ok(Value::new_list(out))
                }),
            ),
            (
                "chunk".to_string(),
                Value::new_native("collections.chunk", |_vm, args| {
                    let list = get_list(&args, 0, "chunk")?;
                    let size = match args.get(1) {
                        Some(Value::Int(i)) if *i > 0 => *i as usize,
                        _ => return Err("collections.chunk: size must be positive int".to_string()),
                    };
                    let chunks: Vec<Value> = list.chunks(size).map(|c| Value::new_list(c.to_vec())).collect();
                    Ok(Value::new_list(chunks))
                }),
            ),
            (
                "zip".to_string(),
                Value::new_native("collections.zip", |_vm, args| {
                    let a = get_list(&args, 0, "zip")?;
                    let b = get_list(&args, 1, "zip")?;
                    let pairs = a
                        .into_iter()
                        .zip(b.into_iter())
                        .map(|(x, y)| Value::new_list(vec![x, y]))
                        .collect();
                    Ok(Value::new_list(pairs))
                }),
            ),
            (
                "group_by".to_string(),
                Value::new_native("collections.group_by", |vm, args| {
                    let list = get_list(&args, 0, "group_by")?;
                    let func = args.get(1).cloned().ok_or("collections.group_by: missing key function")?;
                    let mut groups: Vec<(String, Value)> = Vec::new();
                    for item in list {
                        let key = vm.call_value(func.clone(), vec![item.clone()])?.display_str();
                        if let Some(Value::List(bucket)) = map_get(&groups, &key) {
                            bucket.borrow_mut().push(item);
                        } else {
                            groups.push((key, Value::new_list(vec![item])));
                        }
                    }
                    Ok(Value::new_map(groups))
                }),
            ),
            (
                "sort_by".to_string(),
                Value::new_native("collections.sort_by", |vm, args| {
                    let list = get_list(&args, 0, "sort_by")?;
                    let func = args.get(1).cloned().ok_or("collections.sort_by: missing key function")?;
                    let mut keyed = Vec::with_capacity(list.len());
                    for item in list {
                        let key = vm.call_value(func.clone(), vec![item.clone()])?;
                        keyed.push((key, item));
                    }
                    keyed.sort_by(|(ka, _), (kb, _)| match (ka.as_f64(), kb.as_f64()) {
                        (Some(x), Some(y)) => x.partial_cmp(&y).unwrap_or(std::cmp::Ordering::Equal),
                        _ => ka.display_str().cmp(&kb.display_str()),
                    });
                    Ok(Value::new_list(keyed.into_iter().map(|(_, v)| v).collect()))
                }),
            ),
            (
                "count_by".to_string(),
                Value::new_native("collections.count_by", |vm, args| {
                    let list = get_list(&args, 0, "count_by")?;
                    let func = args.get(1).cloned().ok_or("collections.count_by: missing key function")?;
                    let mut counts: Vec<(String, Value)> = Vec::new();
                    for item in list {
                        let key = vm.call_value(func.clone(), vec![item])?.display_str();
                        let prev = match map_get(&counts, &key) {
                            Some(Value::Int(i)) => i,
                            _ => 0,
                        };
                        map_set(&mut counts, key, Value::Int(prev + 1));
                    }
                    Ok(Value::new_map(counts))
                }),
            ),
            (
                "freq".to_string(),
                Value::new_native("collections.freq", |_vm, args| {
                    let list = get_list(&args, 0, "freq")?;
                    let mut counts: Vec<(String, Value)> = Vec::new();
                    for item in list {
                        let key = item.display_str();
                        let prev = match map_get(&counts, &key) {
                            Some(Value::Int(i)) => i,
                            _ => 0,
                        };
                        map_set(&mut counts, key, Value::Int(prev + 1));
                    }
                    Ok(Value::new_map(counts))
                }),
            ),
            (
                "merge".to_string(),
                Value::new_native("collections.merge", |_vm, args| {
                    let mut out: Vec<(String, Value)> = Vec::new();
                    for a in args {
                        if let Value::Map(m) = a {
                            for (k, v) in m.borrow().iter() {
                                map_set(&mut out, k.clone(), v.clone());
                            }
                        } else {
                            return Err("collections.merge: expected maps".to_string());
                        }
                    }
                    Ok(Value::new_map(out))
                }),
            ),
            (
                "pick".to_string(),
                Value::new_native("collections.pick", |_vm, args| {
                    let m = match args.first() {
                        Some(Value::Map(m)) => m.borrow().clone(),
                        _ => return Err("collections.pick: expected map".to_string()),
                    };
                    let keys = get_list(&args, 1, "pick")?;
                    let mut out = Vec::new();
                    for k in keys {
                        let ks = k.display_str();
                        if let Some(v) = map_get(&m, &ks) {
                            out.push((ks, v));
                        }
                    }
                    Ok(Value::new_map(out))
                }),
            ),
            (
                "omit".to_string(),
                Value::new_native("collections.omit", |_vm, args| {
                    let m = match args.first() {
                        Some(Value::Map(m)) => m.borrow().clone(),
                        _ => return Err("collections.omit: expected map".to_string()),
                    };
                    let keys: Vec<String> = get_list(&args, 1, "omit")?.into_iter().map(|v| v.display_str()).collect();
                    let out = m.into_iter().filter(|(k, _)| !keys.contains(k)).collect();
                    Ok(Value::new_map(out))
                }),
            ),
            (
                "from_entries".to_string(),
                Value::new_native("collections.from_entries", |_vm, args| {
                    let list = get_list(&args, 0, "from_entries")?;
                    let mut out = Vec::new();
                    for item in list {
                        if let Value::List(pair) = item {
                            let pb = pair.borrow();
                            if pb.len() >= 2 {
                                map_set(&mut out, pb[0].display_str(), pb[1].clone());
                            }
                        }
                    }
                    Ok(Value::new_map(out))
                }),
            ),
        ],
    )
}
