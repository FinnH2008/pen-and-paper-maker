//! Story-Karte: Bedingungen, Effekte und Variablen im Text.
use crate::actions::{Event, EventKind};
use crate::state::*;
use crate::util::{cut, jnum, safe_key, to_num, to_text, uid};
use indexmap::IndexMap;
use serde_json::Value;

type Vars = IndexMap<String, Value>;

fn holds(vars: &Vars, c: &Cond) -> bool {
    if c.v.is_empty() {
        return true;
    }
    if !["=", "!=", ">=", "<=", ">", "<"].contains(&c.op.as_str()) {
        return false;
    }
    let b = to_num(&c.val).filter(|_| !c.val.is_boolean());
    let raw = vars.get(&c.v).cloned().unwrap_or_else(|| if b.is_none() { Value::from("") } else { Value::from(0) }); // unbekannt: 0 bzw. leer
    if let (Some(a), Some(b)) = (to_num(&raw), b) {
        return match c.op.as_str() {
            "=" => a == b,
            "!=" => a != b,
            ">=" => a >= b,
            "<=" => a <= b,
            ">" => a > b,
            _ => a < b,
        };
    }
    let same = to_text(&raw) == to_text(&c.val);
    (c.op == "=" && same) || (c.op == "!=" && !same)
}

/// Alle Bedingungen müssen erfüllt sein.
pub fn test_cond(vars: &Vars, conds: &[Cond]) -> bool {
    conds.iter().all(|c| holds(vars, c))
}

/// Setzt `{name}` durch den Wert der Variable ein; Unbekanntes bleibt stehen.
pub fn fill_vars(text: &str, vars: &Vars) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        let after = &rest[open + 1..];
        let found = after.find(['{', '}', '\n']).filter(|&i| i > 0 && after.as_bytes()[i] == b'}' && after[..i].chars().count() <= 60);
        match found.and_then(|i| vars.get(after[..i].trim()).map(|v| (i, v))) {
            Some((i, v)) => {
                out.push_str(&rest[..open]);
                out.push_str(&to_text(v));
                rest = &after[i + 1..];
            }
            None => {
                out.push_str(&rest[..=open]);
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

pub fn available_choices<'a>(state: &Campaign, node: &'a Node) -> Vec<&'a Choice> {
    node.choices.iter().filter(|c| test_cond(&state.story.vars, &c.cond)).collect()
}

fn give_item(state: &mut Campaign, name: &str, art: &str, char: Option<&str>) {
    let name = cut(name, 120);
    if name.is_empty() {
        return;
    }
    let pcs: Vec<&Char> = state.chars.values().filter(|c| c.kind == "pc").collect();
    let owned: Vec<String> = pcs.iter().filter(|c| c.owners.values().any(|o| *o)).map(|c| c.id.clone()).collect();
    let targets = match char.filter(|c| state.chars.contains_key(*c)) {
        Some(c) => vec![c.to_string()],
        None if !owned.is_empty() => owned,
        None => pcs.iter().map(|c| c.id.clone()).collect(),
    };
    for cid in targets {
        let Some(ch) = state.chars.get_mut(&cid) else { continue };
        if let Some(it) = ch.items.values_mut().find(|x| x.name == name) {
            it.qty += 1.0;
        } else {
            let id = uid("i", 10);
            let n = ch.items.values().fold(0.0f64, |m, x| m.max(x.n)) + 1.0;
            ch.items.insert(id.clone(), Item { id, name: name.clone(), art: art.to_string(), n, ..Item::default() });
        }
    }
}

/// Führt Effekte aus. `item` geht an `char`, sonst an alle gespielten PCs.
pub fn apply_fx(s: &mut Campaign, fx: &[Fx], now: i64, char: Option<&str>) -> Vec<Event> {
    let mut events = Vec::new();
    for e in fx {
        match e {
            Fx::Var { v, op, val } => {
                if !safe_key(v) {
                    continue;
                }
                let num = |x: &Value| to_num(x);
                let new = if op == "+" {
                    jnum(s.story.vars.get(v).and_then(num).unwrap_or(0.0) + num(val).unwrap_or(0.0))
                } else {
                    match val {
                        Value::String(t) if t.trim().is_empty() => val.clone(),
                        _ => num(val).map(jnum).unwrap_or_else(|| Value::from(to_text(val))),
                    }
                };
                s.story.vars.insert(v.clone(), new);
            }
            Fx::Scene { id } => {
                if s.scenes.contains_key(id) {
                    s.scene = id.clone();
                }
            }
            Fx::Handout { id } => {
                if let Some(h) = s.handouts.get_mut(id) {
                    h.to = Some(Audience::All);
                    events.push(Event { to: "all".into(), kind: EventKind::Handout { id: id.clone() } });
                }
            }
            Fx::Amb { id } => {
                let vol = s.audio.amb.get(id).copied().filter(|v| *v > 0.0).unwrap_or(0.6);
                s.audio.amb = if safe_key(id) { IndexMap::from([(id.clone(), vol)]) } else { IndexMap::new() };
            }
            Fx::Sfx { id } => {
                if !id.is_empty() {
                    events.push(Event { to: "all".into(), kind: EventKind::Sfx { id: id.clone() } });
                }
            }
            Fx::Item { name, art } => give_item(s, name, art, char),
            Fx::Log { text } => {
                let entry = LogEntry { kind: "story".into(), text: fill_vars(text, &s.story.vars), ..LogEntry::default() };
                add_log(s, entry, now);
            }
        }
    }
    events
}
