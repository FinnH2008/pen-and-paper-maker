//! Patches auf `serde_json::Value`, gleiches Format wie js/core/patch.js:
//! Liste aus `[pfad, wert]` (setzen) oder `[pfad]` (löschen); Pfad = Schlüssel und Array-Indizes.
use serde_json::{json, Map, Value};

const BAD: [&str; 3] = ["__proto__", "prototype", "constructor"];

pub fn safe_path(path: &[Value]) -> bool {
    !path.is_empty()
        && path.len() < 16
        && path.iter().all(|k| match k {
            Value::String(s) => !BAD.contains(&s.as_str()),
            Value::Number(n) => n.is_i64() || n.is_u64(),
            _ => false,
        })
}

fn key(k: &Value) -> String {
    match k {
        Value::String(s) => s.clone(),
        other => other.to_string(),
    }
}

fn index(k: &Value) -> Option<usize> {
    k.as_u64().map(|i| i as usize).or_else(|| k.as_str().and_then(|s| s.parse().ok()))
}

pub fn get_in<'a>(mut v: &'a Value, path: &[Value]) -> Option<&'a Value> {
    for k in path {
        v = match v {
            Value::Object(o) => o.get(&key(k))?,
            Value::Array(a) => a.get(index(k)?)?,
            _ => return None,
        };
    }
    Some(v)
}

pub fn set_in(target: &mut Value, path: &[Value], value: Value) {
    let Some((k, rest)) = path.split_first() else {
        *target = value;
        return;
    };
    if let Value::Array(a) = target {
        match index(k) {
            Some(i) if i < 100_000 => {
                if i >= a.len() {
                    a.resize(i + 1, Value::Null);
                }
                set_in(&mut a[i], rest, value);
            }
            _ => {}
        }
        return;
    }
    let k = key(k);
    if BAD.contains(&k.as_str()) {
        return;
    }
    if !target.is_object() {
        *target = Value::Object(Map::new());
    }
    if let Value::Object(o) = target {
        set_in(o.entry(k).or_insert(Value::Null), rest, value);
    }
}

pub fn del_in(target: &mut Value, path: &[Value]) {
    let Some((k, rest)) = path.split_first() else { return };
    match target {
        Value::Object(o) => {
            if rest.is_empty() {
                o.shift_remove(&key(k));
            } else if let Some(v) = o.get_mut(&key(k)) {
                del_in(v, rest);
            }
        }
        Value::Array(a) => {
            if let Some(i) = index(k).filter(|i| *i < a.len()) {
                if rest.is_empty() {
                    a.remove(i);
                } else {
                    del_in(&mut a[i], rest);
                }
            }
        }
        _ => {}
    }
}

/// Unterschied von `a` nach `b`.
pub fn diff(a: &Value, b: &Value) -> Vec<Value> {
    let mut out = Vec::new();
    walk(a, b, &mut Vec::new(), &mut out);
    out
}

fn walk(a: &Value, b: &Value, path: &mut Vec<Value>, out: &mut Vec<Value>) {
    if a == b {
        return;
    }
    match (a, b) {
        (Value::Object(x), Value::Object(y)) => {
            for k in x.keys().filter(|k| !y.contains_key(*k)) {
                path.push(json!(k));
                out.push(json!([path]));
                path.pop();
            }
            for (k, v) in y {
                path.push(json!(k));
                match x.get(k) {
                    Some(old) => walk(old, v, path, out),
                    None => out.push(json!([path, v])),
                }
                path.pop();
            }
        }
        (Value::Array(x), Value::Array(y)) if x.len() == y.len() => {
            for (i, (old, v)) in x.iter().zip(y).enumerate() {
                path.push(json!(i));
                walk(old, v, path, out);
                path.pop();
            }
        }
        _ => out.push(json!([path, b])),
    }
}

/// Wendet einen Patch an; ungültige Einträge und Pfade werden übersprungen.
pub fn apply(target: &mut Value, patch: &[Value]) {
    for p in patch {
        let Some(p) = p.as_array() else { continue };
        let Some(path) = p.first().and_then(Value::as_array) else { continue };
        if !path.is_empty() && !safe_path(path) {
            continue;
        }
        match p.get(1) {
            Some(v) => set_in(target, path, v.clone()),
            None => del_in(target, path),
        }
    }
}
