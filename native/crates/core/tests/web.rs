//! Ein Stand aus der Web-Version (tools/export-data.mjs) lädt unverändert und ergibt dieselben Spielersichten.
use pnp_core::{migrate, view_for, Campaign};
use serde_json::{json, Value};

fn empty(v: &Value) -> bool {
    matches!(v, Value::Null | Value::Bool(false)) || v == "" || v == &json!({}) || v == &json!([])
}

/// Unterschiede als Pfade; 1 und 1.0 gelten als gleich.
fn differences(a: &Value, b: &Value, path: &str, out: &mut Vec<String>) {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) if x.as_f64() == y.as_f64() => {}
        (Value::Object(x), Value::Object(y)) => {
            for k in x.keys().chain(y.keys().filter(|k| !x.contains_key(*k))) {
                differences(x.get(k).unwrap_or(&json!("<fehlt>")), y.get(k).unwrap_or(&json!("<fehlt>")), &format!("{path}.{k}"), out);
            }
        }
        (Value::Array(x), Value::Array(y)) if x.len() == y.len() => {
            for (i, (x, y)) in x.iter().zip(y).enumerate() {
                differences(x, y, &format!("{path}[{i}]"), out);
            }
        }
        _ if a == b => {}
        // leere Vorgaben darf die eine Seite weglassen
        _ if (a == "<fehlt>" && empty(b)) || (b == "<fehlt>" && empty(a)) => {}
        _ => out.push(format!("{path}: web {a} / rust {b}")),
    }
}

fn same(web: &Value, rust: &Campaign, label: &str) {
    let mut out = vec![];
    differences(web, &serde_json::to_value(rust).unwrap(), label, &mut out);
    out.truncate(15);
    assert!(out.is_empty(), "{}", out.join("\n").chars().take(3000).collect::<String>());
}

#[test]
fn web_kampagne_und_sichten() {
    let data: Value = serde_json::from_str(include_str!("data/web_state.json")).unwrap();
    let loaded = migrate(&data["state"]).unwrap();
    same(&data["state"], &loaded, "state");
    // ohne migrate (Stand mit verbundenen Spielern) muss es ebenso lesbar sein
    let raw: Campaign = serde_json::from_value(data["state"].clone()).unwrap();
    for (pid, view) in data["views"].as_object().unwrap() {
        same(view, &view_for(&raw, pid), pid);
    }
}
