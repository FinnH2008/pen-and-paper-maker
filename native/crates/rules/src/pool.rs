//! Der Pool: fertige Gegenstände für die Spielleitung (eigene Texte, `data/pool.json`) und die gewürfelte
//! Beute. Eigene Gegenstände aus dem Vorrat der Kampagne ergänzen ihn und ersetzen gleichnamige.
use crate::rng::Rng;
use pnp_core::state::{Item, ItemEffect, ItemProps, Loot, Need, Token};
use pnp_core::util::uid;
use pnp_core::{Actor, Applied, Campaign, Env};
use serde::Deserialize;
use serde_json::Value;
use std::sync::LazyLock;

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default)]
pub struct Entry {
    pub id: String,
    pub group: String,
    pub kind: String,
    pub name: String,
    pub icon: String,
    pub rarity: String,
    pub price: u32,
    pub text: String,
    pub roll: String,
    pub weight: Option<f64>,
    pub slots: Option<u32>,
    pub stack: u32,
    pub bag: u32,
    pub effects: Vec<ItemEffect>,
    pub need: Option<Need>,
    pub heal: bool,
    pub cures: Vec<String>,
    pub once: bool,
    #[serde(rename = "useAs")]
    pub use_as: String,
    pub powers: Vec<pnp_core::state::Power>,
}

impl Entry {
    pub fn item(&self) -> Item {
        Item {
            id: format!("pool-{}", self.id),
            name: self.name.clone(),
            qty: 1.0,
            art: format!("gi:{}", self.icon),
            text: self.text.clone(),
            roll: self.roll.clone(),
            cat: "item".into(),
            n: 0.0,
            props: Some(ItemProps {
                kind: self.kind.clone(),
                rarity: self.rarity.clone(),
                level: self.need.as_ref().map_or(1, |n| n.level.max(1)),
                price: self.price,
                effects: self.effects.clone(),
                weight: self.weight,
                slots: self.slots,
                stack: self.stack,
                bag: self.bag,
                need: self.need.clone(),
                heal: self.heal,
                cures: self.cures.clone(),
                once: self.once,
                use_as: self.use_as.clone(),
                powers: self.powers.clone(),
            }),
        }
    }
}

pub fn entries() -> &'static [Entry] {
    static ALL: LazyLock<Vec<Entry>> = LazyLock::new(|| serde_json::from_str(include_str!("../data/pool.json")).unwrap_or_default());
    &ALL
}

/// Gruppe eines Gegenstands für Filter und Untermenüs.
pub fn group_of(item: &Item) -> &str {
    if let Some(e) = entries().iter().find(|e| e.name == item.name) {
        return &e.group;
    }
    match item.props.as_ref().map(|p| p.kind.as_str()) {
        Some("waffe") => "Waffen",
        Some("ruestung") => "Rüstungen",
        Some("trank") => "Tränke",
        Some("wunder") => "Schmuck",
        _ => "Kurioses",
    }
}

pub const GROUPS: [&str; 11] = ["Waffen", "Rüstungen", "Schilde", "Stäbe und Foki", "Tränke", "Gifte", "Werkzeuge", "Schmuck", "Schriftrollen", "Proviant", "Kurioses"];

/// Alles, was die Spielleitung verteilen kann: zuerst ihr Vorrat, dann der mitgelieferte Pool.
pub fn all(state: &Campaign) -> Vec<Item> {
    let mut out: Vec<Item> = state.library.values().cloned().collect();
    out.extend(entries().iter().filter(|e| !state.library.values().any(|i| i.name == e.name)).map(Entry::item));
    out
}

const RARITY_WEIGHT: [(&str, usize); 4] = [("gewoehnlich", 60), ("ungewoehnlich", 25), ("selten", 12), ("einzigartig", 3)];

/// `count` Stücke, höchstens so selten wie `max`.
pub fn roll(state: &Campaign, count: u32, max: &str, rng: &mut Rng) -> Vec<Item> {
    let top = RARITY_WEIGHT.iter().position(|r| r.0 == max).unwrap_or(RARITY_WEIGHT.len() - 1);
    let pool = all(state);
    let tiers: Vec<(usize, Vec<&Item>)> = RARITY_WEIGHT[..=top]
        .iter()
        .map(|(id, w)| (*w, pool.iter().filter(|i| i.props.as_ref().map_or("gewoehnlich", |p| p.rarity.as_str()) == *id).collect::<Vec<_>>()))
        .filter(|(_, l)| !l.is_empty())
        .collect();
    let total: usize = tiers.iter().map(|t| t.0).sum();
    let mut out = Vec::new();
    for _ in 0..count.min(20) {
        if total == 0 {
            break;
        }
        let mut pick = rng.below(total);
        for (w, list) in &tiers {
            if pick < *w {
                out.push(list[rng.below(list.len())].clone());
                break;
            }
            pick -= w;
        }
    }
    out
}

/// `pool.loot` (nur Spielleitung): gewürfelte Beute in eine Kiste (`scene`, `token`), als Beutel an eine
/// Stelle (`scene`, `x`, `y`) oder in ein Inventar (`char`).
pub(crate) fn loot(state: &mut Campaign, action: &Value, actor: &Actor, env: &mut Env) -> Result<Applied, String> {
    if !actor.is_gm() {
        return Err("Beute verteilt die Spielleitung.".into());
    }
    let text = |k: &str| action.get(k).and_then(Value::as_str).unwrap_or("");
    let count = action.get("count").and_then(Value::as_u64).unwrap_or(1).clamp(1, 10) as u32;
    let mut rng = Rng::new(((env.rng)() * (1u64 << 53) as f64) as u64);
    let found = roll(state, count, text("max"), &mut rng);
    let mut next = state.clone();
    let names = found.iter().map(|i| i.name.as_str()).collect::<Vec<_>>().join(", ");
    let (line, show, secret) = if let Some(ch) = next.chars.get_mut(text("char")) {
        let line = format!("{} bekommt Beute: {names}.", ch.name);
        for i in found {
            pnp_core::put(ch, Item { id: uid("i", 10), ..i })?;
        }
        let cid = text("char");
        (line, pnp_core::char_place(&next, cid), !pnp_core::open_char(&next, cid))
    } else {
        let Some(scene) = next.scenes.get_mut(text("scene")) else { return Err("Diese Szene gibt es nicht.".into()) };
        let id = if scene.tokens.contains_key(text("token")) {
            text("token").to_string()
        } else {
            let at = |k: &str, max: usize| action.get(k).and_then(Value::as_f64).filter(|v| v.is_finite()).unwrap_or(0.5).clamp(0.0, max as f64);
            let mut bag = Token { layer: "prop".into(), name: "Beute".into(), art: "gi:knapsack".into(), color: "#b08d57".into(), x: at("x", scene.w), y: at("y", scene.h), size: 0.6, ..Token::new() };
            bag.extra.insert("bag".into(), true.into());
            bag.loot = Some(Loot { state: "open".into(), ..Loot::default() });
            let id = bag.id.clone();
            scene.tokens.insert(id.clone(), bag);
            id
        };
        let Some(t) = scene.tokens.get_mut(&id) else { return Err("Diese Kiste gibt es nicht.".into()) };
        let loot = t.loot.get_or_insert_with(|| Loot { state: "closed".into(), ..Loot::default() });
        for i in found {
            let key = uid("i", 10);
            loot.items.insert(key.clone(), Item { id: key, ..i });
        }
        let shut = loot.state != "open" || t.hidden;
        let (x, y) = (t.x, t.y);
        let title = if t.name.is_empty() { "Kiste" } else { &t.name };
        let line = if t.extra.contains_key("bag") { format!("Beute liegt auf der Karte (Feld {}/{}): {names}.", x.floor() + 1.0, y.floor() + 1.0) } else { format!("Beute liegt jetzt in: {title} – {names}.") };
        let show = pnp_core::state::Place { scene: text("scene").into(), token: id, x, y, ..Default::default() };
        let seen = pnp_core::open_spot(&next, text("scene"), x, y);
        (line, show, shut || !seen)
    };
    if !names.is_empty() {
        pnp_core::announce(&mut next, line, show, secret, env.now);
    }
    *state = next;
    Ok(Applied { events: Vec::new(), result: Some(names.into()), changed: true })
}
