//! Läden der Händler: Daten, Zugang und Spielersicht. Gekauft und gerechnet wird in `pnp_rules::shop`.
//! Sie stehen in `Campaign.extra` unter der Kennung der Händlerfigur.
use crate::state::{Campaign, Coll, Item};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// `extra`: Kennung der Händlerfigur → [`Shop`].
pub const KEY: &str = "laeden";

/// Nur, wer mit der Figur daneben steht.
pub const NEAR: &str = "";
/// Die Spielleitung hat den Laden für alle geöffnet.
pub const OPEN: &str = "offen";
/// Geschlossen.
pub const CLOSED: &str = "zu";

/// Ergebnis des Feilschens einer Figur.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Haggle {
    /// Nachlass in Prozent (negativ = verärgert: teurer)
    pub percent: i32,
    /// die Probe dazu; solange es sie gibt, zählt ihr Ergebnis (auch nach einem Wiederholen)
    pub probe: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Shop {
    /// "kraemer" | "schmied" | "alchemie" | "arkan" | "fahrend" | "wirt"
    pub art: String,
    pub name: String,
    /// Vorrat; `qty` ist die Stückzahl
    pub stock: Coll<Item>,
    /// eigene Preise der Spielleitung je Eintrag
    pub prices: IndexMap<String, u32>,
    /// Preisfaktor in Prozent
    pub factor: u32,
    /// Silber in der Kasse
    pub cash: u32,
    /// [`NEAR`], [`OPEN`] oder [`CLOSED`]
    pub mode: String,
    pub haggle: IndexMap<String, Haggle>,
    /// nur in Spielersichten: eigene Figuren, die gerade handeln können
    pub buyers: Vec<String>,
}

pub fn list(state: &Campaign) -> IndexMap<String, Shop> {
    state.extra.get(KEY).and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default()
}

pub fn get(state: &Campaign, merchant: &str) -> Option<Shop> {
    state.extra.get(KEY).and_then(|v| v.get(merchant)).and_then(|v| serde_json::from_value(v.clone()).ok())
}

pub fn save(state: &mut Campaign, shops: &IndexMap<String, Shop>) {
    if shops.is_empty() {
        state.extra.shift_remove(KEY);
    } else {
        state.extra.insert(KEY.into(), serde_json::to_value(shops).unwrap_or(Value::Null));
    }
}

/// Stehen die beiden Figuren auf der aktiven Szene nebeneinander?
pub fn near(state: &Campaign, a: &str, b: &str) -> bool {
    let Some(sc) = state.scenes.get(&state.scene) else { return false };
    let of = |id: &str| sc.tokens.values().filter(|t| t.char == id && !t.hidden).map(|t| (t.x, t.y, (t.size.max(1.0) - 1.0) / 2.0)).collect::<Vec<_>>();
    let theirs = of(b);
    of(a).iter().any(|p| theirs.iter().any(|q| (p.0 - q.0).hypot(p.1 - q.1) <= 1.6 + p.2 + q.2 + 1e-9))
}

/// Darf die Figur `cid` gerade bei diesem Händler handeln?
pub fn may_enter(state: &Campaign, shop: &Shop, merchant: &str, cid: &str) -> bool {
    if state.view {
        return shop.buyers.iter().any(|c| c == cid);
    }
    merchant != cid && state.chars.contains_key(merchant) && state.chars.contains_key(cid) && match shop.mode.as_str() {
        CLOSED => false,
        OPEN => true,
        _ => near(state, cid, merchant),
    }
}

/// Nachlass nach Erfolgsgrad (0 kritischer Fehlschlag … 3 kritischer Erfolg).
pub fn percent_for(degree: u8) -> i32 {
    match degree {
        3 => 20,
        2 => 10,
        1 => 0,
        _ => -10,
    }
}

/// Geltender Nachlass der Figur in Prozent.
pub fn discount(state: &Campaign, shop: &Shop, cid: &str) -> i32 {
    let Some(h) = shop.haggle.get(cid) else { return 0 };
    let live = crate::proben::list(state).into_iter().find(|p| !h.probe.is_empty() && p.id == h.probe);
    live.and_then(|p| p.results.get(cid).and_then(|o| o.degree)).map_or(h.percent, percent_for).clamp(-50, 50)
}

/// Was der Spieler `pid` von den Läden sieht: Waren nur, wenn er handeln kann; von sichtbaren Händlern
/// außerdem, dass es einen Laden gibt. `seen` sind die Kennungen der Spielsteine in seiner Sicht.
pub(crate) fn view(state: &Campaign, pid: &str, seen: &[&str]) -> Option<Value> {
    let shown = |cid: &str| state.scenes.get(&state.scene).is_some_and(|s| s.tokens.values().any(|t| t.char == cid && seen.contains(&t.id.as_str())));
    let mine: Vec<&str> = state.chars.values().filter(|c| c.owners.get(pid) == Some(&true)).map(|c| c.id.as_str()).collect();
    let mut out: IndexMap<String, Shop> = IndexMap::new();
    for (id, mut shop) in list(state) {
        let Some(merchant) = state.chars.get(&id) else { continue };
        if merchant.kind != "pc" && !merchant.shared {
            continue;
        }
        let buyers: Vec<String> = mine.iter().filter(|c| may_enter(state, &shop, &id, c)).map(|c| c.to_string()).collect();
        if buyers.is_empty() {
            if shown(&id) {
                out.insert(id, Shop { art: shop.art, name: shop.name, mode: shop.mode, ..Shop::default() });
            }
            continue;
        }
        let percents: IndexMap<String, Haggle> = buyers.iter().filter(|c| shop.haggle.contains_key(*c)).map(|c| (c.clone(), Haggle { percent: discount(state, &shop, c), probe: shop.haggle[c].probe.clone() })).collect();
        shop.haggle = percents;
        shop.stock.values_mut().for_each(|i| *i = i.without_secrets());
        shop.buyers = buyers;
        out.insert(id, shop);
    }
    (!out.is_empty()).then(|| serde_json::to_value(out).unwrap_or(Value::Null))
}
