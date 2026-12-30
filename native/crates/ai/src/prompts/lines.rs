//! Zeilenformat `SCHLÜSSEL: a | b | c` – das halten auch kleine Modelle zuverlässiger ein als JSON.

use super::{clean_text, clip};

/// Klein, ohne Umlaute, nur Buchstaben und Ziffern – zum Vergleichen
pub(super) fn norm(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars().flat_map(char::to_lowercase) {
        match c {
            'ä' => out.push_str("ae"),
            'ö' => out.push_str("oe"),
            'ü' => out.push_str("ue"),
            'ß' => out.push_str("ss"),
            c if c.is_alphanumeric() => out.push(c),
            _ => {}
        }
    }
    out
}

/// Eine Zeile ohne Aufzählungszeichen und Markdown
pub(super) fn plain(line: &str) -> String {
    let mut s = line.replace("**", "").replace("__", "").replace('`', "");
    s = s.trim().trim_start_matches(['-', '*', '•', '#', '>']).trim().to_string();
    s
}

/// `TEXT: …` → ("text", "…"). Nur bekannte Schlüssel zählen, damit Doppelpunkte im Fließtext nicht stören.
pub(super) fn key_value<'a>(line: &'a str, keys: &[(&str, &'static str)]) -> Option<(&'static str, &'a str)> {
    let (head, rest) = line.split_once(':')?;
    let head = norm(head);
    let head = head.trim_end_matches(|c: char| c.is_ascii_digit());
    keys.iter().find(|(alias, _)| *alias == head).map(|&(_, key)| (key, rest.trim()))
}

/// Die Antwort als (Schlüssel, Wert); Zeilen ohne Schlüssel hängen am vorigen Wert.
/// `long`: Schlüssel, deren Werte über mehrere Zeilen gehen dürfen.
pub(super) fn entries(text: &str, keys: &[(&str, &'static str)], long: &[&str]) -> Vec<(&'static str, String)> {
    let mut out: Vec<(&'static str, String)> = Vec::new();
    let mut open = false;
    for raw in clean_text(text).lines() {
        let line = plain(raw);
        if line.is_empty() {
            continue;
        }
        if let Some((key, value)) = key_value(&line, keys) {
            out.push((key, value.to_string()));
            open = true;
        } else if let Some((key, value)) = out.last_mut().filter(|_| open) {
            // eine unbekannte Überschrift („HINWEIS: …“) beendet den Wert
            let heading = line.split_once(':').is_some_and(|(h, _)| h.len() > 2 && h.chars().all(|c| c.is_uppercase()));
            if heading {
                open = false;
            } else if value.is_empty() || long.contains(key) {
                if !value.is_empty() {
                    value.push(' ');
                }
                value.push_str(&line);
            }
        }
    }
    out
}

/// Durch `|` getrennte Felder, ohne Anführungszeichen; Platzhalter wie „-“ werden leer.
pub(super) fn fields(value: &str) -> Vec<String> {
    value.split('|').map(tidy).collect()
}

pub(super) fn tidy(s: &str) -> String {
    let s = s.trim().trim_matches(['"', '„', '“', '”']).trim();
    if matches!(norm(s).as_str(), "" | "keine" | "keins" | "nichts" | "none") {
        String::new()
    } else {
        s.to_string()
    }
}

pub(super) fn field(f: &[String], i: usize, max: usize) -> String {
    f.get(i).map(|s| clip(s, max)).unwrap_or_default()
}

/// Alle Zahlen in einem Text
pub(super) fn numbers(s: &str) -> Vec<usize> {
    s.split(|c: char| !c.is_ascii_digit()).filter_map(|n| n.parse().ok()).collect()
}

/// „3x Fass“, „Fass x3“, „30 Gold“, „Gold 30“, „Fass (3)“ → ("Fass", 3)
pub(super) fn counted(s: &str) -> (String, u32) {
    let s = tidy(s);
    let number = |w: &str| w.trim_matches(['(', ')', 'x', 'X', '×']).parse::<u32>().ok();
    let mut words: Vec<&str> = s.split_whitespace().filter(|w| !matches!(*w, "x" | "X" | "×")).collect();
    let mut qty = None;
    if words.len() > 1 {
        if let Some(n) = number(words[0]) {
            qty = Some(n);
            words.remove(0);
        } else if let Some(n) = number(words[words.len() - 1]) {
            qty = Some(n);
            words.pop();
        }
    }
    (words.join(" "), qty.unwrap_or(1).max(1))
}

/// Trennt an Kommas, aber nicht innerhalb von Klammern
pub(super) fn list(s: &str) -> Vec<String> {
    let (mut out, mut part, mut depth) = (Vec::new(), String::new(), 0i32);
    for c in s.chars() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            ',' | ';' if depth <= 0 => {
                out.push(std::mem::take(&mut part));
                continue;
            }
            _ => {}
        }
        part.push(c);
    }
    out.push(part);
    out.iter().map(|p| tidy(p)).filter(|p| !p.is_empty()).collect()
}

/// "f", "m" oder "" – `None`, wenn das Feld kein Geschlecht ist
pub(super) fn gender(s: &str) -> Option<&'static str> {
    match norm(s).as_str() {
        "w" | "f" | "weiblich" | "frau" => Some("f"),
        "m" | "maennlich" | "mann" => Some("m"),
        "d" | "divers" => Some(""),
        _ => None,
    }
}

/// `NPC: Name | Aussehen | Persönlichkeit | Wissen | Ziel | w/m/d` – spätere Felder dürfen fehlen.
pub(super) fn npc(value: &str) -> Option<super::NpcDraft> {
    let mut f = fields(value);
    let g = f.iter().skip(1).position(|x| gender(x).is_some()).map(|i| f.remove(i + 1));
    let name = field(&f, 0, 60);
    if name.is_empty() || f.len() < 2 {
        return None;
    }
    Some(super::NpcDraft {
        name,
        desc: field(&f, 1, 600),
        persona: field(&f, 2, 1200),
        knows: field(&f, 3, 1200),
        goal: field(&f, 4, 400),
        gender: g.and_then(|g| gender(&g)).unwrap_or(""),
    })
}
