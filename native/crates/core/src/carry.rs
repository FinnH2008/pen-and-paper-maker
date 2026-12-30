//! Tragkraft: Jeder Gegenstand braucht Plätze und wiegt etwas, Kraft und Taschen geben mehr Raum.
//! Spieler können nicht mehr aufnehmen, als sie tragen; die Spielleitung darf – dann ist die Figur überladen.
use crate::state::{Campaign, Char, Item};
use crate::util::fmt_num;
use crate::{field_value, FieldValue};

/// Spielregel (`settings`): "slots" (Standard) | "weight" | "none"
pub const MODE_KEY: &str = "inventory";
/// So viele Felder weniger Tempo, wenn eine Figur überladen ist.
pub const OVERLOAD_PENALTY: u8 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    Slots,
    Weight,
    Free,
}

pub fn mode(state: &Campaign) -> Mode {
    match state.settings.extra.get(MODE_KEY).and_then(|v| v.as_str()) {
        Some("weight") => Mode::Weight,
        Some("none") => Mode::Free,
        _ => Mode::Slots,
    }
}

/// Maße eines Gegenstands: Gewicht je Stück (kg), Plätze je Stapel, Stück je Stapel.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Size {
    pub weight: f64,
    pub slots: u32,
    pub stack: u32,
}

const fn size(weight: f64, slots: u32, stack: u32) -> Size {
    Size { weight, slots, stack }
}

/// Vorgaben nach Namensteilen; der erste Treffer zählt.
const SIZES: &[(&[&str], Size)] = &[
    (&["münze", "silberstück", "goldstück", "edelstein"], size(0.02, 1, 100)),
    (&["pfeil", "bolzen", "kugeln"], size(0.05, 1, 20)),
    (&["trank", "gegengift", "phiole", "fläschchen"], size(0.3, 1, 5)),
    (&["ring", "amulett", "talisman", "schlüssel", "brief", "karte", "symbol", "würfel", "zunder", "kerze"], size(0.1, 1, 10)),
    (&["fackel", "ration", "proviant", "verband"], size(0.4, 1, 5)),
    (&["dolch", "messer"], size(0.4, 1, 4)),
    (&["vollrüstung", "schienenpanzer", "plattenrüstung"], size(20.0, 5, 1)),
    (&["kettenhemd", "schuppenpanzer"], size(12.0, 3, 1)),
    (&["robe", "gewand", "kleidung", "mantel", "umhang"], size(1.5, 1, 1)),
    (&["wams", "leder", "rüstung", "panzer"], size(6.0, 2, 1)),
    (&["turmschild"], size(8.0, 3, 1)),
    (&["schild"], size(3.0, 2, 1)),
    (&["zweihänder", "großaxt", "hellebarde", "langbogen", "kampfstab", "speer", "armbrust", "stange", "leiter"], size(3.5, 2, 1)),
    (&["zelt"], size(8.0, 3, 1)),
    (&["seil"], size(3.0, 1, 1)),
    (&["schwert", "axt", "hammer", "keule", "kolben", "bogen", "säbel", "rapier", "peitsche", "sichel"], size(1.5, 1, 1)),
];

pub fn size_of(item: &Item) -> Size {
    let name = item.name.to_lowercase();
    let mut s = SIZES.iter().find(|(words, _)| words.iter().any(|w| name.contains(w))).map(|(_, s)| *s).unwrap_or_else(|| {
        match item.props.as_ref().map(|p| p.kind.as_str()) {
            Some("waffe") => size(1.5, 1, 1),
            Some("ruestung") => size(8.0, 2, 1),
            Some("trank") => size(0.3, 1, 5),
            _ => size(1.0, 1, 1),
        }
    });
    if let Some(p) = &item.props {
        if let Some(w) = p.weight {
            s.weight = w.clamp(0.0, 1000.0);
        }
        if let Some(n) = p.slots {
            s.slots = n.min(100);
        }
        if p.stack > 0 {
            s.stack = p.stack.min(1000);
        }
    }
    s
}

/// Tasche: zusätzliche (Plätze, kg). Art 0 = auf dem Rücken, 1 = am Gürtel.
fn bag(item: &Item) -> Option<(usize, u32, f64)> {
    let name = item.name.to_lowercase();
    let own = item.props.as_ref().map_or(0, |p| p.bag.min(20));
    if name.contains("rucksack") {
        let n = if own > 0 { own } else { 6 };
        Some((0, n, f64::from(n) * 2.5))
    } else if own > 0 || (name.contains("tasche") && !name.contains("heil")) || (name.contains("beutel") && !name.contains("kräuter")) {
        let n = if own > 0 { own } else { 3 };
        Some((1, n, f64::from(n) * 2.0))
    } else {
        None
    }
}

/// Die wirksamen Taschen: je Art nur die größte. (Gegenstands-id, Plätze, kg)
fn worn_bags(ch: &Char) -> Vec<(&str, u32, f64)> {
    let mut best: [Option<(&str, u32, f64)>; 2] = [None, None];
    for (id, i) in ch.items.iter().filter(|(_, i)| i.cat != "skill" && i.qty >= 1.0) {
        if let Some((kind, slots, kg)) = bag(i) {
            if best[kind].is_none_or(|b| slots > b.1) {
                best[kind] = Some((id.as_str(), slots, kg));
            }
        }
    }
    best.into_iter().flatten().collect()
}

/// Plätze bzw. Gewicht eines Stapels.
pub fn cost(item: &Item, mode: Mode) -> f64 {
    let s = size_of(item);
    match mode {
        Mode::Slots => f64::from(s.slots) * (item.qty.max(0.0) / f64::from(s.stack.max(1))).ceil(),
        Mode::Weight => s.weight * item.qty.max(0.0),
        Mode::Free => 0.0,
    }
}

/// Was die Figur gerade belegt. Die getragene Tasche selbst braucht keinen Platz.
pub fn load(ch: &Char, mode: Mode) -> f64 {
    let bags = worn_bags(ch);
    ch.items
        .iter()
        .filter(|(_, i)| i.cat != "skill")
        .map(|(id, i)| {
            let worn = mode == Mode::Slots && bags.iter().any(|b| b.0 == id);
            let mut c = cost(i, mode);
            if worn {
                c -= f64::from(size_of(i).slots);
            }
            c.max(0.0)
        })
        .sum()
}

/// Kraft als Bonus (Werte im Bereich 3 bis 20 werden wie üblich umgerechnet).
fn strength(state: &Campaign, cid: &str) -> f64 {
    let fields = &state.system.fields;
    let found = ["kra", "kraft", "str", "staerke", "stärke"].iter().find_map(|k| fields.iter().find(|f| f.key.to_lowercase() == *k));
    let v = match found.and_then(|f| field_value(state, cid, &f.id)) {
        Some(FieldValue::Num(n)) => n,
        _ => 0.0,
    };
    let v = if v > 8.0 { ((v - 10.0) / 2.0).floor() } else { v };
    v.clamp(-4.0, 10.0)
}

/// So viel kann die Figur tragen.
pub fn capacity(state: &Campaign, cid: &str, ch: &Char, mode: Mode) -> f64 {
    let bags = worn_bags(ch);
    match mode {
        Mode::Slots => 12.0 + strength(state, cid) + bags.iter().map(|b| f64::from(b.1)).sum::<f64>(),
        Mode::Weight => 25.0 + 5.0 * strength(state, cid) + bags.iter().map(|b| b.2).sum::<f64>(),
        Mode::Free => f64::INFINITY,
    }
}

/// (belegt, höchstens); None ohne Grenze.
pub fn usage(state: &Campaign, cid: &str) -> Option<(f64, f64)> {
    let mode = mode(state);
    let ch = state.chars.get(cid)?;
    (mode != Mode::Free).then(|| (load(ch, mode), capacity(state, cid, ch, mode)))
}

pub fn overloaded(state: &Campaign, cid: &str) -> bool {
    usage(state, cid).is_some_and(|(used, max)| used > max + 1e-9)
}

/// Darf die Figur von `before` zu `after` wechseln? Weniger tragen geht immer.
pub fn check(state: &Campaign, cid: &str, before: &Char, after: &Char) -> Result<(), String> {
    let mode = mode(state);
    if mode == Mode::Free {
        return Ok(());
    }
    let (old, new, max) = (load(before, mode), load(after, mode), capacity(state, cid, after, mode));
    if new <= max + 1e-9 || new <= old + 1e-9 {
        return Ok(());
    }
    let round = |v: f64| fmt_num((v * 10.0).round() / 10.0).replace('.', ",");
    let unit = if mode == Mode::Slots { "Plätze" } else { "kg" };
    let what = if mode == Mode::Slots { "Kein Platz" } else { "Zu schwer" };
    Err(format!("{what}: {} käme auf {} von {} {unit}. Erst etwas ablegen oder weitergeben.", after.name, round(new), round(max)))
}
