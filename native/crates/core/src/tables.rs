//! Zufallstabellen. Eine Zeile = ein Eintrag: `3x Text`, `{Name}` (andere Tabelle), `{2d6}`, `[a|b|c]`.
use crate::dice;
use crate::state::Table;
use indexmap::IndexMap;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    pub w: u32,
    pub text: String,
}

pub fn parse_entries(text: &str) -> Vec<Entry> {
    text.split('\n')
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .map(|l| {
            let digits = l.len() - l.trim_start_matches(|c: char| c.is_ascii_digit()).len();
            if (1..=3).contains(&digits) {
                if let Some(rest) = l[digits..].trim_start().strip_prefix(['x', 'X', '×']) {
                    if rest.starts_with(char::is_whitespace) {
                        let w = l[..digits].parse::<u32>().unwrap_or(1).max(1);
                        return Entry { w, text: rest.trim_start().to_string() };
                    }
                }
            }
            Entry { w: 1, text: l.to_string() }
        })
        .collect()
}

/// Sucht nach id, sonst nach Name (Groß-/Kleinschreibung egal).
pub fn find_table<'a>(tables: &'a IndexMap<String, Table>, name: &str) -> Option<&'a Table> {
    tables.get(name).or_else(|| {
        let key = name.trim().to_lowercase();
        tables.values().find(|t| t.name.trim().to_lowercase() == key)
    })
}

/// Eigene Tabellen der Kampagne und dahinter die mitgelieferten Vorlagen (gleiche id oder gleicher Name: die eigene zählt).
pub fn with_builtin(own: &IndexMap<String, Table>) -> IndexMap<String, Table> {
    let mut all = own.clone();
    for t in crate::data::tables() {
        all.entry(t.id.clone()).or_insert_with(|| t.clone());
    }
    all
}

struct Roller<'a> {
    tables: &'a IndexMap<String, Table>,
    rng: &'a mut dyn FnMut() -> f64,
    budget: u32, // gegen Tabellen, die sich vervielfachen
}

impl Roller<'_> {
    fn table(&mut self, name: &str, depth: u32) -> String {
        let Some(t) = find_table(self.tables, name) else { return format!("{{{name}?}}") };
        let entries = parse_entries(&t.entries);
        if entries.is_empty() {
            return String::new();
        }
        let total: u32 = entries.iter().map(|e| e.w).sum();
        let mut r = (self.rng)() * f64::from(total);
        let e = entries
            .iter()
            .find(|e| {
                r -= f64::from(e.w);
                r < 0.0
            })
            .unwrap_or(&entries[entries.len() - 1]);
        self.expand(&e.text, depth + 1)
    }

    fn expand(&mut self, text: &str, depth: u32) -> String {
        if depth > 12 || self.budget == 0 {
            return "…".into();
        }
        self.budget -= 1;
        let mut s = text.to_string();
        for _ in 0..20 {
            let (next, changed) = self.choices(&s);
            s = next;
            if !changed {
                break;
            }
        }
        let mut out = String::new();
        let mut rest = s.as_str();
        while let Some(open) = rest.find('{') {
            let after = &rest[open + 1..];
            match after.find(['{', '}']) {
                Some(i) if i > 0 && after.as_bytes()[i] == b'}' => {
                    out.push_str(&rest[..open]);
                    let name = &after[..i];
                    out.push_str(&self.reference(name, depth));
                    rest = &after[i + 1..];
                }
                _ => {
                    out.push_str(&rest[..=open]);
                    rest = after;
                }
            }
            if out.len() > 20_000 {
                return out;
            }
        }
        out.push_str(rest);
        out
    }

    fn reference(&mut self, name: &str, depth: u32) -> String {
        if find_table(self.tables, name).is_some() {
            return self.table(name, depth);
        }
        if dice::has_dice(name) {
            if let Ok(r) = dice::roll(name, &mut |_| 0.0, self.rng) {
                return crate::util::fmt_num(r.total);
            }
        }
        format!("{{{name}?}}")
    }

    /// Ersetzt alle innersten `[a|b]`.
    fn choices(&mut self, s: &str) -> (String, bool) {
        let mut out = String::new();
        let mut rest = s;
        let mut changed = false;
        while let Some(open) = rest.find('[') {
            let after = &rest[open + 1..];
            match after.find(['[', ']']) {
                Some(i) if after.as_bytes()[i] == b']' && after[..i].contains('|') => {
                    out.push_str(&rest[..open]);
                    let opts: Vec<&str> = after[..i].split('|').collect();
                    let k = (((self.rng)() * opts.len() as f64).floor() as usize).min(opts.len() - 1);
                    out.push_str(opts[k]);
                    rest = &after[i + 1..];
                    changed = true;
                }
                _ => {
                    out.push_str(&rest[..=open]);
                    rest = after;
                }
            }
        }
        out.push_str(rest);
        (out, changed)
    }
}

pub fn roll_table(tables: &IndexMap<String, Table>, name: &str, rng: &mut dyn FnMut() -> f64) -> String {
    Roller { tables, rng, budget: 2000 }.table(name, 0)
}

pub fn expand(tables: &IndexMap<String, Table>, text: &str, rng: &mut dyn FnMut() -> f64) -> String {
    Roller { tables, rng, budget: 2000 }.expand(text, 0)
}
