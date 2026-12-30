//! Zauberschmiede: aus Tradition, Element, Form, Wirkungen und Stellschrauben wird ein Zauber
//! mit Rang (Punkteformel), Würfelformel, Beschreibung, Namensvorschlag, Farbe und Effektkennung.
//!
//! Punkte = Σ(Wirkung · Stärke) · Form · Fläche · Dauer · Aktionen · Rettung + Reichweite,
//! verringert um Zutaten und Nebenwirkungen (höchstens 40 %).
//! Rang = ⌈(Punkte − 5) / 10⌉, mindestens 1; Kniff (Rang 0), wenn alle Stärken 0 sind.
use crate::catalog::Catalog;
use crate::rng::Rng;
use serde::{Deserialize, Serialize};

pub const TRADITIONS: [(&str, &str); 4] =
    [("arkan", "Arkan"), ("heilig", "Heilig"), ("seele", "Verborgen"), ("natur", "Wildwuchs")];
/// (Kennung, Name, Felder, Punkte)
pub const RANGES: [(&str, &str, u16, u32); 6] = [
    ("selbst", "selbst", 0, 0),
    ("beruehrung", "Berührung", 1, 0),
    ("nah", "6 Felder", 6, 0),
    ("mittel", "12 Felder", 12, 1),
    ("weit", "24 Felder", 24, 2),
    ("sehrweit", "100 Felder", 100, 5),
];
/// (Kennung, Text, Faktor in Prozent)
pub const DURATIONS: [(&str, &str, u32); 7] = [
    ("sofort", "augenblicklich", 100),
    ("runde", "1 Runde", 100),
    ("gehalten", "solange du dich konzentrierst", 130),
    ("minute", "1 Minute", 120),
    ("minuten", "10 Minuten", 140),
    ("stunde", "1 Stunde", 170),
    ("tag", "1 Tag", 220),
];
/// (Kennung, Text, Faktor in Prozent)
pub const ACTIONS: [(&str, &str, u32); 5] = [
    ("1", "1 Aktion", 135),
    ("2", "2 Aktionen", 100),
    ("3", "3 Aktionen", 85),
    ("R", "Reaktion", 150),
    ("ritual", "Ritual (10 Minuten)", 60),
];
pub const SAVES: [(&str, &str); 5] =
    [("keine", ""), ("angriff", "Zauberangriff"), ("zaeh", "Zähigkeit"), ("reflex", "Reflex"), ("wille", "Wille")];
/// (Kennung, Text, Rabatt in Prozent)
pub const COMPONENTS: [(&str, &str, u32); 5] = [
    ("wort", "Wort", 0),
    ("geste", "Geste", 0),
    ("fokus", "Fokusgegenstand", 5),
    ("kostbarkeit", "wertvolle Zutat", 15),
    ("blut", "eigenes Blut", 10),
];
/// (Kennung, Text, Rabatt in Prozent)
pub const SIDE_EFFECTS: [(&str, &str, u32); 6] = [
    ("laerm", "Er ist weithin zu hören.", 5),
    ("leuchten", "Du leuchtest danach eine Weile.", 5),
    ("vergessen", "Du vergisst etwas Kleines.", 10),
    ("eigenschaden", "Du erleidest selbst Schaden in Höhe des Rangs.", 15),
    ("erschoepfung", "Danach bist du erschöpft.", 15),
    ("chaos", "Die Spielleitung darf etwas Unerwartetes hinzufügen.", 20),
];

/// Stimmzauber der Wirkung „Verhexen“: (Stimmfilter aus pnp-audio, Name)
pub const VOICES: [(&str, &str); 10] = [
    ("hex", "Verhext"),
    ("demon", "Dämon"),
    ("fairy", "Fee"),
    ("ghost", "Geist"),
    ("robot", "Roboter"),
    ("giant", "Riese"),
    ("water", "Unter Wasser"),
    ("radio", "Funkgerät"),
    ("cave", "Höhle"),
    ("silence", "Stille"),
];

pub const MAX_STRENGTH: u8 = 10;
pub const MAX_AREA: u8 = 10;

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SpellEffect {
    pub kind: String,
    /// 0 (Kniff) bis 10
    pub strength: u8,
}

/// Das Rezept eines Zaubers. Alle Kennungen siehe die Konstanten oben bzw. den Katalog.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct SpellSpec {
    /// leer = Vorschlagsname
    pub name: String,
    pub tradition: String,
    pub element: String,
    pub form: String,
    pub effects: Vec<SpellEffect>,
    pub range: String,
    /// Größe in Feldern (0..=10), nur bei Formen mit Fläche
    pub area: u8,
    pub duration: String,
    pub actions: String,
    pub save: String,
    pub components: Vec<String>,
    pub side_effects: Vec<String>,
    pub flavor: String,
    /// Stimmfilter der Wirkung „Verhexen“, sonst leer
    pub voice: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Spell {
    pub name: String,
    /// bereinigtes Rezept
    pub spec: SpellSpec,
    /// 0 = Kniff, sonst 1..=10
    pub rank: u8,
    pub points: u32,
    /// sprengt selbst Rang 10
    pub overloaded: bool,
    /// Hauptwurf (pnp-core-Syntax), leer wenn nichts gewürfelt wird
    pub formula: String,
    /// (Wirkungsname, Formel)
    pub formulas: Vec<(String, String)>,
    pub description: String,
    pub color: String,
    /// Effektkennung für die Karte, z. B. "fx:feuer:kugel"
    pub effect_id: String,
    pub hints: Vec<String>,
}

fn pick<T: Copy>(list: &[T], id: impl Fn(&T) -> &str, want: &str, fallback: usize) -> T {
    list.iter().find(|x| id(x) == want).copied().unwrap_or(list[fallback])
}

/// Ersetzt die Platzhalter einer Wirkungsvorlage.
pub(crate) fn fill(template: &str, s: u32, w: &str, element: &str) -> String {
    let mut out = template.to_string();
    for (key, val) in [
        ("{2s}", 2 * s),
        ("{4s}", 4 * s),
        ("{5s}", 5 * s),
        ("{8s}", 8 * s),
        ("{10s}", 10 * s),
        ("{s+3}", s + 3),
        ("{s}", s),
        ("{v}", 1 + s.saturating_sub(1) / 3),
    ] {
        out = out.replace(key, &val.to_string());
    }
    out.replace("{W}", w).replace("{E}", element)
}

/// Unbekannte Kennungen auf sinnvolle Vorgaben setzen, Zahlen begrenzen.
fn normalize(spec: &SpellSpec, cat: &Catalog, hints: &mut Vec<String>) -> SpellSpec {
    let mut s = spec.clone();
    if !cat.elements.contains_key(&s.element) {
        s.element = "kraft".into();
    }
    if !cat.forms.contains_key(&s.form) {
        s.form = "strahl".into();
    }
    if !TRADITIONS.iter().any(|t| t.0 == s.tradition) {
        s.tradition = "arkan".into();
    }
    s.effects.retain(|e| cat.effects.contains_key(&e.kind));
    s.effects.truncate(4);
    if s.effects.is_empty() {
        s.effects.push(SpellEffect { kind: "wunder".into(), strength: 1 });
        hints.push("Ohne Wirkung: als freie Wirkung gewertet.".into());
    }
    s.effects.iter_mut().for_each(|e| e.strength = e.strength.min(MAX_STRENGTH));
    if !s.effects.iter().any(|e| e.kind == "verhexen") {
        s.voice.clear();
    } else if !VOICES.iter().any(|v| v.0 == s.voice) {
        s.voice = "hex".into();
    }
    s.range = pick(&RANGES, |r| r.0, &s.range, 3).0.into();
    s.duration = pick(&DURATIONS, |r| r.0, &s.duration, 0).0.into();
    s.actions = pick(&ACTIONS, |r| r.0, &s.actions, 1).0.into();
    s.save = pick(&SAVES, |r| r.0, &s.save, 0).0.into();
    s.components.retain(|c| COMPONENTS.iter().any(|x| x.0 == c));
    s.side_effects.retain(|c| SIDE_EFFECTS.iter().any(|x| x.0 == c));
    s.components.dedup();
    s.side_effects.sort();
    s.side_effects.dedup();
    let form = &cat.forms[&s.form];
    if !form.fixed_range.is_empty() && s.range != form.fixed_range {
        s.range = form.fixed_range.clone();
        hints.push(format!("Die Form „{}“ legt die Reichweite fest.", form.name));
    }
    s.area = if form.area { s.area.clamp(1, MAX_AREA) } else { 0 };
    let lasting = s.effects.iter().any(|e| cat.effects[&e.kind].lasting);
    if lasting && s.duration == "sofort" {
        s.duration = "runde".into();
    }
    s
}

fn points(s: &SpellSpec, cat: &Catalog) -> u32 {
    let form = &cat.forms[&s.form];
    let element = &cat.elements[&s.element];
    let lasting = s.effects.iter().any(|e| cat.effects[&e.kind].lasting);
    let needs_save = s.effects.iter().any(|e| cat.effects[&e.kind].save);
    // Stärke 0 zählt halb (Kniff)
    let base: f64 =
        s.effects.iter().map(|e| f64::from(cat.effects[&e.kind].cost) * f64::from(e.strength).max(0.5)).sum();
    let mut p = base * f64::from(form.factor) / 100.0;
    if form.area {
        p *= 1.0 + 0.05 * (f64::from(s.area) - 2.0).max(-1.0);
    }
    if lasting || s.duration == "gehalten" {
        p *= f64::from(pick(&DURATIONS, |r| r.0, &s.duration, 0).2) / 100.0;
    }
    p *= f64::from(pick(&ACTIONS, |r| r.0, &s.actions, 1).2) / 100.0;
    if needs_save && s.save == "keine" {
        p *= 1.2;
    }
    p += f64::from(pick(&RANGES, |r| r.0, &s.range, 3).3);
    let mut discount: u32 = COMPONENTS.iter().filter(|c| s.components.iter().any(|x| x == c.0)).map(|c| c.2).sum();
    discount += SIDE_EFFECTS.iter().filter(|c| s.side_effects.iter().any(|x| x == c.0)).map(|c| c.2).sum::<u32>();
    p *= 1.0 - f64::from(discount.min(40)) / 100.0;
    // ohne Wort und Geste (lautlos und reglos) kostet es mehr
    if !s.components.iter().any(|c| c == "wort" || c == "geste") {
        p *= 1.1;
    }
    if !element.traditions.contains(&s.tradition) {
        p *= 1.1;
    }
    p.round() as u32
}

/// Vorschlagsname aus Element und Form; `variant` liefert Alternativen.
pub fn suggest_name(spec: &SpellSpec, cat: &Catalog, variant: u64) -> String {
    let seed = spec.effects.iter().fold(variant, |h, e| {
        e.kind.bytes().fold(h.wrapping_mul(31) + u64::from(e.strength), |h, b| h.wrapping_mul(131) + u64::from(b))
    });
    let mut rng = Rng::new(spec.tradition.bytes().fold(seed, |h, b| h.wrapping_mul(131) + u64::from(b)));
    let pre =
        cat.elements.get(&spec.element).and_then(|e| rng.pick(&e.prefixes)).cloned().unwrap_or_else(|| "Zauber".into());
    let suf = cat.forms.get(&spec.form).and_then(|f| rng.pick(&f.suffixes)).cloned().unwrap_or_else(|| "werk".into());
    if pre.ends_with('-') {
        format!("{pre}{suf}")
    } else {
        format!("{pre}{}", suf.to_lowercase())
    }
}

/// Schmiedet den Zauber. Schlägt nie fehl: Ungültiges wird bereinigt und in `hints` erklärt.
pub fn forge(spec: &SpellSpec, cat: &Catalog) -> Spell {
    let mut hints = Vec::new();
    let s = normalize(spec, cat, &mut hints);
    let form = &cat.forms[&s.form];
    let element = &cat.elements[&s.element];
    let pts = points(&s, cat);
    let cantrip = s.effects.iter().all(|e| e.strength == 0) && pts <= 14;
    let rank = if cantrip { 0 } else { (pts.saturating_sub(5)).div_ceil(10).clamp(1, 10) as u8 };
    let overloaded = pts > 105;
    if overloaded {
        hints.push("Zu gewaltig selbst für Rang 10 – Stärke, Fläche oder Dauer senken.".into());
    }

    let mut formulas = Vec::new();
    let mut sentences = Vec::new();
    for e in &s.effects {
        let k = &cat.effects[&e.kind];
        let strength = u32::from(e.strength);
        let formula = match (k.formula.is_empty(), e.strength) {
            (true, _) => String::new(),
            (false, 0) => "(floor((@stufe+1)/2))d4".to_string(),
            _ => fill(&k.formula, strength, "", ""),
        };
        let shown = if e.strength == 0 && !formula.is_empty() {
            "je zwei Stufen 1W4".to_string()
        } else {
            pnp_core::dice::pretty(&formula)
        };
        let mut sentence = fill(&k.text, strength.max(1), &shown, &element.name);
        if e.kind == "verhexen" {
            sentence = format!("{sentence} ({})", pick(&VOICES, |v| v.0, &s.voice, 0).1);
        }
        sentences.push(sentence);
        if !formula.is_empty() {
            formulas.push((k.name.clone(), formula));
        }
    }

    let range = pick(&RANGES, |r| r.0, &s.range, 3);
    let action = pick(&ACTIONS, |r| r.0, &s.actions, 1);
    let duration = pick(&DURATIONS, |r| r.0, &s.duration, 0);
    let save = pick(&SAVES, |r| r.0, &s.save, 0);
    let rank_text = if rank == 0 { "Kniff".to_string() } else { format!("Rang {rank}") };
    let mut head = vec![format!("{rank_text} · {}", action.1), format!("Reichweite: {}", range.1)];
    if form.area {
        head.push(format!("Größe: {} Felder", s.area));
    }
    head.push(format!("Dauer: {}", duration.1));
    match save.0 {
        "keine" => {}
        "angriff" => head.push("Wurf: Zauberangriff".into()),
        _ => head.push(format!("Rettung: {}", save.1)),
    }
    let mut desc = format!("{}.\nDer Zauber {} und {}.", head.join(" · "), form.text, sentences.join(", außerdem "));
    let list = |ids: &[String], table: &[(&str, &str, u32)]| {
        ids.iter().filter_map(|i| table.iter().find(|x| x.0 == i)).map(|x| x.1.to_string()).collect::<Vec<_>>()
    };
    let comps = list(&s.components, &COMPONENTS);
    if !comps.is_empty() {
        desc.push_str(&format!("\nZutaten: {}.", comps.join(", ")));
    }
    let sides = list(&s.side_effects, &SIDE_EFFECTS);
    if !sides.is_empty() {
        desc.push_str(&format!("\nNebenwirkung: {}", sides.join(" ")));
    }
    if !s.flavor.is_empty() {
        desc.push('\n');
        desc.push_str(&s.flavor);
    }
    let name = if s.name.trim().is_empty() { suggest_name(&s, cat, 0) } else { s.name.trim().to_string() };
    Spell {
        name,
        rank,
        points: pts,
        overloaded,
        formula: formulas.first().map(|f| f.1.clone()).unwrap_or_default(),
        formulas,
        description: desc,
        color: element.color.clone(),
        effect_id: format!("fx:{}:{}", s.element, s.form),
        hints,
        spec: s,
    }
}

/// Senkt Stellschrauben, bis der Zauber höchstens `max_rank` hat.
pub fn limit_rank(spec: &SpellSpec, cat: &Catalog, max_rank: u8) -> SpellSpec {
    let mut s = forge(spec, cat).spec;
    for _ in 0..80 {
        let spell = forge(&s, cat);
        if spell.rank <= max_rank && !spell.overloaded {
            break;
        }
        let strongest = s.effects.iter().map(|e| e.strength).max().unwrap_or(0);
        if strongest > 1 {
            if let Some(e) = s.effects.iter_mut().find(|e| e.strength == strongest) {
                e.strength -= 1;
            }
        } else if s.duration != "sofort" && s.duration != "runde" {
            s.duration = "runde".into();
        } else if s.area > 1 {
            s.area -= 1;
        } else if s.effects.len() > 1 {
            s.effects.pop();
        } else if s.actions != "3" {
            s.actions = "3".into();
        } else if max_rank == 0 {
            s.effects.iter_mut().for_each(|e| e.strength = 0);
            s.range = "nah".into();
        } else {
            s.actions = "ritual".into();
        }
    }
    s
}

/// Zufallszauber, reproduzierbar über `seed`, höchstens `max_rank`.
pub fn random_spec(cat: &Catalog, seed: u64, max_rank: u8, tradition: Option<&str>) -> SpellSpec {
    let mut rng = Rng::new(seed);
    let tradition =
        tradition.map(str::to_string).unwrap_or_else(|| rng.pick(&TRADITIONS).map_or("arkan", |t| t.0).to_string());
    let elements: Vec<&String> =
        cat.elements.values().filter(|e| e.traditions.contains(&tradition)).map(|e| &e.id).collect();
    let forms: Vec<&String> = cat.forms.keys().collect();
    let form = rng.pick(&forms).map(|s| s.to_string()).unwrap_or_default();
    // Passende Wirkungen zur Form: kein Schaden an sich selbst, Wände sperren, Beschwörungen rufen.
    const HARMFUL: [&str; 6] = ["schaden", "schwaechung", "fesseln", "kontrolle", "nachbrennen", "bewegen"];
    let kinds: Vec<&String> = cat
        .effects
        .keys()
        .filter(|k| match form.as_str() {
            "selbst" => !HARMFUL.contains(&k.as_str()) && *k != "wunder" && *k != "beschwoeren",
            "beschwoerung" => *k == "beschwoeren",
            "wand" => *k == "barriere",
            _ => *k != "wunder" && *k != "beschwoeren",
        })
        .collect();
    let strength = (1 + rng.below(usize::from(max_rank.clamp(1, 10)))) as u8;
    let mut effects = vec![SpellEffect { kind: rng.pick(&kinds).map(|s| s.to_string()).unwrap_or_default(), strength }];
    if rng.below(3) == 0 {
        let kind = rng.pick(&kinds).map(|s| s.to_string()).unwrap_or_default();
        if kind != effects[0].kind {
            effects.push(SpellEffect { kind, strength: 1 });
        }
    }
    let save = if form != "selbst" && cat.effects.get(&effects[0].kind).is_some_and(|k| k.save) {
        SAVES[1 + rng.below(4)].0
    } else {
        "keine"
    };
    let side =
        if rng.below(4) == 0 { vec![SIDE_EFFECTS[rng.below(SIDE_EFFECTS.len())].0.to_string()] } else { Vec::new() };
    let spec = SpellSpec {
        name: String::new(),
        tradition,
        element: rng.pick(&elements).map(|s| s.to_string()).unwrap_or_default(),
        form,
        effects,
        range: RANGES[2 + rng.below(3)].0.into(),
        area: 1 + rng.below(4) as u8,
        duration: DURATIONS[rng.below(4)].0.into(),
        actions: ["2", "2", "2", "1", "3"][rng.below(5)].into(),
        save: save.into(),
        components: vec!["wort".into(), "geste".into()],
        side_effects: side,
        flavor: String::new(),
        voice: VOICES[rng.below(VOICES.len())].0.into(),
    };
    let mut spec = limit_rank(&spec, cat, max_rank);
    spec.name = suggest_name(&spec, cat, seed);
    spec
}
