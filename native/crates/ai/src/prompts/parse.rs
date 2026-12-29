//! JSON aus Modellantworten

use super::{clean_text, clip};
use serde_json::{Map, Value};
use std::collections::HashSet;

/// Flickt, was Modelle gern falsch machen: Zeilenumbrüche und nackte Anführungszeichen in Texten,
/// überzählige oder fehlende Kommas.
fn repair(s: &[char]) -> String {
    // Nächstes Zeichen nach Leerraum, und ob dazwischen ein Zeilenumbruch lag
    let next_at = |i: usize| {
        let rest = &s[i + 1..];
        let gap = rest.iter().take_while(|c| c.is_whitespace()).count();
        (rest.get(gap).copied(), rest[..gap].contains(&'\n'))
    };
    let mut out = String::new();
    let mut inside = false;
    let mut i = 0;
    while i < s.len() {
        let c = s[i];
        if !inside {
            inside = c == '"';
            if !(c == ',' && matches!(next_at(i).0, None | Some('}' | ']'))) {
                out.push(c);
            }
        } else if c == '\\' {
            out.push(c);
            i += 1;
            out.extend(s.get(i));
        } else if c == '"' {
            match next_at(i) {
                (None | Some(',' | '}' | ']' | ':'), _) => {
                    inside = false;
                    out.push(c);
                }
                (Some('"'), true) => {
                    inside = false;
                    out.push_str("\",");
                }
                _ => out.push_str("\\\""),
            }
        } else {
            match c {
                '\n' => out.push_str("\\n"),
                '\t' => out.push_str("\\t"),
                '\r' => {}
                _ => out.push(c),
            }
        }
        i += 1;
    }
    out
}

/// Alle vollständigen {…} in einem Text – auch aus einer abgeschnittenen Antwort.
pub fn json_objects(text: &str) -> Vec<Map<String, Value>> {
    let s = clean_text(text);
    let Some(start) = s.find(['{', '[']) else { return Vec::new() };
    let s = repair(&s[start..].chars().collect::<Vec<_>>());
    let (mut out, mut open) = (Vec::new(), Vec::new());
    let (mut inside, mut escaped) = (false, false);
    for (i, c) in s.bytes().enumerate() {
        if inside {
            match c {
                _ if escaped => escaped = false,
                b'\\' => escaped = true,
                b'"' => inside = false,
                _ => {}
            }
        } else if c == b'"' {
            inside = !open.is_empty();
        } else if c == b'{' {
            open.push(i);
        } else if c == b'}' {
            if let Some(from) = open.pop() {
                // Kaputte Stücke überspringen
                out.extend(serde_json::from_str::<Map<String, Value>>(&s[from..=i]).ok());
            }
        }
    }
    out
}

/// Erster vorhandene Schlüssel aus `names` (Groß/klein egal)
fn value<'a>(o: &'a Map<String, Value>, names: &[&str]) -> Option<&'a Value> {
    names.iter().find_map(|n| o.iter().find(|(k, _)| k.to_lowercase() == *n).map(|(_, v)| v))
}

fn field(o: &Map<String, Value>, names: &[&str], max: usize) -> String {
    let text = match value(o, names) {
        Some(Value::String(s)) => s.clone(),
        Some(Value::Number(n)) => n.to_string(),
        Some(Value::Array(a)) => a.iter().filter_map(Value::as_str).collect::<Vec<_>>().join(", "),
        _ => String::new(),
    };
    clip(&text, max)
}

/// Vorschlag für eine neue Figur
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NpcDraft {
    pub name: String,
    pub desc: String,
    pub persona: String,
    pub knows: String,
    pub goal: String,
    /// "f", "m" oder ""
    pub gender: &'static str,
}

pub fn parse_ensemble(text: &str, max: usize) -> Vec<NpcDraft> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    for o in json_objects(text) {
        let name = field(&o, &["name"], 60);
        let persona = field(&o, &["persoenlichkeit", "persönlichkeit", "personality", "persona", "charakter"], 1200);
        let desc = field(&o, &["beschreibung", "aussehen", "description", "desc"], 600);
        if name.is_empty() || (persona.is_empty() && desc.is_empty()) || !seen.insert(name.clone()) {
            continue;
        }
        let g = field(&o, &["geschlecht", "gender"], 20).to_lowercase();
        out.push(NpcDraft {
            name,
            desc,
            persona,
            knows: field(&o, &["wissen", "knows", "knowledge"], 1200),
            goal: field(&o, &["ziel", "goal", "motivation"], 400),
            gender: if g.starts_with(['w', 'f']) {
                "f"
            } else if g.starts_with('m') {
                "m"
            } else {
                ""
            },
        });
    }
    out.truncate(max);
    out
}

/// Vorschlag für eine Story-Szene
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StoryDraft {
    pub title: String,
    pub text: String,
    /// "scene", "choice", "fight", "secret" oder "end"
    pub kind: &'static str,
    /// Notiz für die Spielleitung
    pub gm: String,
    pub choices: Vec<String>,
}

pub fn parse_story(text: &str, max: usize) -> Vec<StoryDraft> {
    let mut out = Vec::new();
    for o in json_objects(text) {
        let title = field(&o, &["titel", "title"], 200);
        let body = field(&o, &["text", "beschreibung"], 2000);
        if title.is_empty() || body.is_empty() {
            continue;
        }
        let kind = field(&o, &["art", "kind"], 20).to_lowercase();
        let options = value(&o, &["optionen", "choices", "entscheidungen"]).and_then(Value::as_array);
        let choices = options
            .into_iter()
            .flatten()
            .filter_map(|c| c.as_str().or_else(|| c.get("text")?.as_str()))
            .map(|c| clip(c, 200))
            .filter(|c| !c.is_empty())
            .take(6)
            .collect();
        out.push(StoryDraft {
            title,
            text: body,
            kind: ["scene", "choice", "fight", "secret", "end"].into_iter().find(|k| *k == kind).unwrap_or("scene"),
            gm: field(&o, &["notiz", "geheim", "gm", "notes"], 1500),
            choices,
        });
    }
    out.truncate(max);
    out
}
