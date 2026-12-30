//! Kleine Helfer. Zufall und Rundung bilden die JavaScript-Fassung nach, damit Seeds dieselben Karten ergeben.
use serde_json::Value;

pub const COLORS: [&str; 10] = ["#e5533d", "#e9b949", "#6fbf73", "#4aa8a0", "#5b9bd5", "#8f7ae5", "#d56bb0", "#c98a5a", "#d9dfe0", "#7d8c8a"];
const ABC: &[u8] = b"abcdefghijkmnpqrstuvwxyz23456789";

/// Zufalls-Kennung aus dem Betriebssystem-Zufall.
pub fn uid(prefix: &str, len: usize) -> String {
    let mut buf = vec![0u8; len];
    getrandom::fill(&mut buf).expect("kein Zufall verfügbar");
    let mut s = String::from(prefix);
    s.extend(buf.iter().map(|b| ABC[*b as usize % ABC.len()] as char));
    s
}

pub fn room_code() -> String {
    uid("", 6).to_uppercase()
}

/// Zufallszahl in [0, 1).
pub fn random() -> f64 {
    let mut b = [0u8; 8];
    getrandom::fill(&mut b).expect("kein Zufall verfügbar");
    (u64::from_le_bytes(b) >> 11) as f64 / (1u64 << 53) as f64
}

pub fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

/// Reproduzierbarer Zufall (mulberry32) wie `seeded()` in util.js.
pub fn seeded(seed: u32) -> impl FnMut() -> f64 {
    let mut a = seed;
    move || {
        a = a.wrapping_add(0x6d2b_79f5);
        let mut t = (a ^ (a >> 15)).wrapping_mul(1 | a);
        t = t.wrapping_add((t ^ (t >> 7)).wrapping_mul(61 | t)) ^ t;
        f64::from(t ^ (t >> 14)) / 4_294_967_296.0
    }
}

/// FNV-1a über UTF-16, wie `hashStr()`.
pub fn hash_str(s: &str) -> u32 {
    s.encode_utf16().fold(2_166_136_261u32, |h, c| (h ^ u32::from(c)).wrapping_mul(16_777_619))
}

/// Math.round: halbe Werte Richtung +∞.
pub fn js_round(v: f64) -> f64 {
    (v + 0.5).floor()
}

/// Math.hypot in der Rechenweise von V8 (auf allen Systemen gleich).
pub fn hypot(a: f64, b: f64) -> f64 {
    let (a, b) = (a.abs(), b.abs());
    let max = a.max(b);
    if max == 0.0 || max.is_infinite() {
        return max;
    }
    let (mut sum, mut comp) = (0.0f64, 0.0f64);
    for v in [a, b] {
        let n = v / max;
        let summand = n * n - comp;
        let next = sum + summand;
        comp = (next - sum) - summand;
        sum = next;
    }
    sum.sqrt() * max
}

/// Zahl wie `String(zahl)` in JavaScript (ganze Zahlen ohne „.0“).
pub fn fmt_num(v: f64) -> String {
    if v == 0.0 {
        "0".into()
    } else if v.is_infinite() {
        if v > 0.0 { "Infinity".into() } else { "-Infinity".into() }
    } else {
        format!("{v}")
    }
}

/// JSON-Zahl; ganze Werte bleiben ganze Zahlen.
pub fn jnum(v: f64) -> Value {
    if v.fract() == 0.0 && v.abs() < 9e15 {
        Value::from(v as i64)
    } else {
        Value::from(v) // nicht endlich → null
    }
}

/// Wie `toNum()`: Zahl, Bool oder Zahl-Text; sonst None.
pub fn to_num(v: &Value) -> Option<f64> {
    match v {
        Value::Bool(b) => Some(f64::from(u8::from(*b))),
        Value::Number(n) => n.as_f64().filter(|x| x.is_finite()),
        Value::String(s) => s.trim().parse::<f64>().ok().filter(|x| x.is_finite()),
        _ => None,
    }
}

/// Wert als Text, wie `String(v)` für einfache Werte.
pub fn to_text(v: &Value) -> String {
    match v {
        Value::String(s) => s.clone(),
        Value::Null => String::new(),
        Value::Number(n) => n.as_f64().map(fmt_num).unwrap_or_default(),
        other => other.to_string(),
    }
}

/// Höchstens `max` Zeichen.
pub fn cut(s: &str, max: usize) -> String {
    match s.char_indices().nth(max) {
        Some((i, _)) => s[..i].to_string(),
        None => s.to_string(),
    }
}

const RESERVED: [&str; 13] = ["__proto__", "prototype", "constructor", "toString", "valueOf", "toLocaleString", "hasOwnProperty", "isPrototypeOf", "propertyIsEnumerable", "__defineGetter__", "__defineSetter__", "__lookupGetter__", "__lookupSetter__"];

/// Taugt der Text als Schlüssel in einer Sammlung (auch für die Web-Version)?
pub fn safe_key(k: &str) -> bool {
    !k.is_empty() && k.chars().count() <= 100 && !RESERVED.contains(&k)
}

/// Strengere Regel für ids, die von Spielern kommen.
pub fn valid_id(k: &str) -> bool {
    safe_key(k) && k.chars().count() <= 40 && k.chars().all(|c| c.is_alphanumeric() || c == '_' || c == '-')
}

pub fn is_color(c: &str) -> bool {
    c.strip_prefix('#').is_some_and(|h| matches!(h.len(), 3 | 4 | 6 | 8) && h.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// Erlaubte `art`-Angaben: Symbol, mitgeliefertes Bild (`ui:portraits/magier`), Upload, https-Adresse, Initialen oder leer.
pub fn is_art(a: &str) -> bool {
    if a.is_empty() {
        return true;
    }
    let bad = |c: char| matches!(c, '"' | '\'' | '<' | '>' | '`' | '\\');
    if let Some(rest) = a.strip_prefix("url:") {
        return rest.strip_prefix("https://").is_some_and(|u| {
            (1..=2000).contains(&u.chars().count()) && !u.chars().any(|c| c.is_whitespace() || bad(c))
        });
    }
    if let Some(rest) = a.strip_prefix("tx:") {
        return rest.chars().count() <= 8 && !rest.chars().any(|c| c == '\n' || bad(c));
    }
    if let Some(rest) = a.strip_prefix("ui:portraits/").or_else(|| a.strip_prefix("ui:props/")) {
        return (1..=60).contains(&rest.len()) && rest.bytes().all(|b| b.is_ascii_lowercase() || b == b'_');
    }
    // gemalter Avatar: gepackte Einstellungen, jeder Rechner zeichnet ihn selbst
    if let Some(rest) = a.strip_prefix("av:") {
        return (1..=1500).contains(&rest.len()) && rest.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-');
    }
    ["gi:", "em:", "up:"].iter().any(|p| {
        a.strip_prefix(p).is_some_and(|r| (1..=120).contains(&r.len()) && r.bytes().all(|b| b.is_ascii_alphanumeric() || b"_.-".contains(&b)))
    })
}
