//! Händler (`shop.*`), beim Gastgeber gerechnet. Die Spielleitung stellt Läden auf und ändert sie
//! (`shop.add/set/stock/restock/reset/del`); Figuren kaufen, verkaufen und feilschen (`shop.buy/sell/haggle`).
//! Daten und Zugang: `pnp_core::shop`. Spieler-Nachrichten sind feindlich.
use crate::consume::{helpless, HELPLESS};
use crate::fight::Run;
use crate::pool;
use crate::rng::Rng;
use crate::trade::{set_silver, silver};
use pnp_core::persona;
use pnp_core::shop::{self, Shop, CLOSED, NEAR, OPEN};
use pnp_core::state::{Ai, Char, Item, Token};
use pnp_core::util::{fmt_num, uid};
use pnp_core::{carry, proben, put, take, Campaign, LogEntry};
use serde_json::Value;

type R<T = ()> = Result<T, String>;

const MAX_SHOPS: usize = 60;
const MAX_STOCK: usize = 80;
const MAX_QTY: u64 = 999;
const MIN_FACTOR: u32 = 75;
const MAX_FACTOR: u32 = 300;

/// Eine Art von Händler.
pub struct Kind {
    pub id: &'static str,
    pub name: &'static str,
    pub icon: &'static str,
    cash: u32,
    /// (Gruppe im Pool, wie viele Sorten höchstens)
    goods: &'static [(&'static str, usize)],
    /// (Name, weiblich)
    people: &'static [(&'static str, bool)],
    desc: &'static str,
    persona: &'static str,
}

pub const KINDS: [Kind; 6] = [
    Kind {
        id: "kraemer",
        name: "Krämer",
        icon: "gi:knapsack",
        cash: 150,
        goods: &[("Werkzeuge", 7), ("Proviant", 5), ("Kurioses", 3)],
        people: &[("Alwin Krume", false), ("Berta Pfennig", true), ("Hanno Schrot", false), ("Mina Kordel", true)],
        desc: "Steht zwischen vollgestopften Regalen und zählt Münzen.",
        persona: "Geschwätzig, freundlich und geschäftstüchtig; kennt jeden Klatsch im Ort.",
    },
    Kind {
        id: "schmied",
        name: "Schmied",
        icon: "gi:anvil",
        cash: 300,
        goods: &[("Waffen", 7), ("Rüstungen", 4), ("Schilde", 3), ("Werkzeuge", 2)],
        people: &[("Brunhild Amboss", true), ("Torvin Glutfaust", false), ("Gerda Eisenhand", true), ("Rurik Funke", false)],
        desc: "Rußverschmiert, mit Lederschürze und kräftigen Armen.",
        persona: "Wortkarg und direkt, stolz auf gute Arbeit, verachtet Pfusch.",
    },
    Kind {
        id: "alchemie",
        name: "Alchemistin",
        icon: "gi:potion-ball",
        cash: 200,
        goods: &[("Tränke", 7), ("Gifte", 3), ("Schriftrollen", 2)],
        people: &[("Mutter Salbei", true), ("Ysolde Dampf", true), ("Nessa Moorkraut", true)],
        desc: "Riecht nach Kräutern; hinter ihr blubbern Flaschen.",
        persona: "Zerstreut und neugierig, redet über Zutaten, als wären es alte Freunde.",
    },
    Kind {
        id: "arkan",
        name: "Zauberkrämer",
        icon: "gi:crystal-ball",
        cash: 350,
        goods: &[("Stäbe und Foki", 4), ("Schriftrollen", 4), ("Schmuck", 4), ("Kurioses", 2)],
        people: &[("Meister Quirin", false), ("Selinde Sternfeder", true), ("Orlo Runenbart", false)],
        desc: "Trägt zu viele Ringe und flüstert mit seinen Waren.",
        persona: "Geheimnisvoll, spricht in Andeutungen, verkauft ungern an Ungeduldige.",
    },
    Kind {
        id: "fahrend",
        name: "Fahrender Händler",
        icon: "gi:old-wagon",
        cash: 250,
        goods: &[("Waffen", 2), ("Rüstungen", 1), ("Tränke", 2), ("Werkzeuge", 3), ("Schmuck", 2), ("Proviant", 2), ("Kurioses", 4)],
        people: &[("Jaro Weitweg", false), ("Zilla Staubfuß", true), ("Pinko Tausendsack", false)],
        desc: "Ein voll behängter Karren und ein Grinsen für jeden Kunden.",
        persona: "Weit gereist, erzählt gern und übertreibt maßlos, feilscht mit Lust.",
    },
    Kind {
        id: "wirt",
        name: "Schankwirtin",
        icon: "gi:beer-stein",
        cash: 80,
        goods: &[("Proviant", 6), ("Tränke", 1)],
        people: &[("Olga Brotzeit", true), ("Wenzel Zapfhahn", false)],
        desc: "Wischt die Theke und hat alles schon gesehen.",
        persona: "Herzlich und resolut, gibt Ratschläge, ob man will oder nicht.",
    },
];

pub fn kind(id: &str) -> &'static Kind {
    KINDS.iter().find(|k| k.id == id).unwrap_or(&KINDS[0])
}

/// Passt der Name zu einer Art („Schmiede“, „Alchemistin“, „fahrender Händler“ …)?
pub fn kind_from(text: &str) -> &'static str {
    let t = text.to_lowercase();
    let has = |words: &[&str]| words.iter().any(|w| t.contains(w));
    if has(&["schmied", "waffen", "rüst"]) {
        "schmied"
    } else if has(&["alchem", "apothek", "kräuter", "trank", "heiler"]) {
        "alchemie"
    } else if has(&["zauber", "magi", "arkan", "runen"]) {
        "arkan"
    } else if has(&["fahrend", "reisend", "wander", "hausierer", "karawane"]) {
        "fahrend"
    } else if has(&["wirt", "schank", "bäck", "taverne", "gasthaus"]) {
        "wirt"
    } else {
        "kraemer"
    }
}

/// Welche Händler ein neuer Ort bekommt: etwa 8 von 10 Dörfern und Stadtvierteln haben welche.
pub fn merchants_for(map_kind: &str, seed: u64) -> Vec<&'static str> {
    let city = match map_kind {
        "village" => false,
        "city" => true,
        _ => return Vec::new(),
    };
    let mut rng = Rng::new(seed ^ 0x05ee_d0f5_a1e5);
    if rng.below(10) >= 8 {
        return Vec::new();
    }
    let mut pool: Vec<&str> = if city { vec!["kraemer", "schmied", "alchemie", "arkan", "wirt"] } else { vec!["kraemer", "kraemer", "schmied", "alchemie", "fahrend"] };
    let count = if city { 2 + rng.below(2) } else { 1 + usize::from(rng.below(10) < 3) };
    let mut out = Vec::new();
    while out.len() < count && !pool.is_empty() {
        let k = pool[rng.below(pool.len())];
        pool.retain(|p| *p != k);
        out.push(k);
    }
    out
}

/// Preis aus dem Regelwerk (Startausrüstung trägt keine eigenen Werte).
fn listed(name: &str) -> Option<u32> {
    let cat = crate::fight::base_catalog();
    let weapon = cat.weapons.values().find(|x| x.name == name).map(|x| x.price);
    let armor = || cat.armors.values().find(|x| x.name == name).map(|x| x.price);
    let gear = || cat.gear.values().find(|x| x.name == name).map(|x| x.price);
    weapon.or_else(armor).or_else(gear).filter(|p| *p > 0)
}

/// Grundpreis eines Stücks in Silber: der eigene Preis, der aus Pool oder Regelwerk oder nach Seltenheit.
pub fn base_price(item: &Item) -> u32 {
    if let Some(p) = item.props.as_ref().filter(|p| p.price > 0) {
        return p.price.min(1_000_000);
    }
    if let Some(e) = pool::entries().iter().find(|e| e.name == item.name && e.price > 0) {
        return e.price;
    }
    if let Some(price) = listed(&item.name) {
        return price;
    }
    match item.props.as_ref().map_or("", |p| p.rarity.as_str()) {
        "ungewoehnlich" => 40,
        "selten" => 200,
        "einzigartig" => 800,
        _ => 1,
    }
}

fn scaled(price: u64) -> u32 {
    u32::try_from(price).unwrap_or(u32::MAX).max(1)
}

/// Preis je Stück, wenn die Figur den Eintrag `iid` kauft.
pub fn buy_price(shop: &Shop, iid: &str, item: &Item, percent: i32) -> u32 {
    let p = (100 - percent.clamp(-50, 50)) as u64;
    match shop.prices.get(iid) {
        Some(&own) => scaled((u64::from(own) * p).div_ceil(100)),
        None => scaled((u64::from(base_price(item)) * u64::from(shop.factor.max(MIN_FACTOR)) * p).div_ceil(10_000)),
    }
}

fn same(a: &Item, b: &Item) -> bool {
    a.name == b.name && a.art == b.art && a.text == b.text && a.cat == b.cat && a.roll == b.roll && a.props == b.props
}

/// Was der Händler je Stück zahlt: die Hälfte des Grundpreises, nie mehr, als er selbst dafür verlangt.
pub fn sell_price(shop: &Shop, item: &Item, percent: i32) -> u32 {
    let paid = scaled(u64::from(base_price(item)) * (100 + percent.clamp(-50, 50)) as u64 / 200);
    let own = shop.stock.iter().filter(|(_, i)| same(i, item)).map(|(id, i)| buy_price(shop, id, i, percent)).min();
    own.map_or(paid, |o| paid.min(o))
}

/// Lässt sich das überhaupt verkaufen (Angriffe und Zauber nicht)?
pub fn sellable(item: &Item) -> bool {
    item.cat != "skill" && item.qty >= 1.0
}

/// Ein Vorrat passend zur Art, aus dem Pool der Spielleitung.
fn stock(state: &Campaign, art: &str, rng: &mut Rng) -> pnp_core::state::Coll<Item> {
    let k = kind(art);
    let all = pool::all(state);
    let mut out = pnp_core::state::Coll::new();
    for (group, count) in k.goods {
        let mut list: Vec<&Item> = all.iter().filter(|i| pool::group_of(i) == *group).collect();
        let mut taken = 0;
        while taken < *count && !list.is_empty() {
            let item = list.swap_remove(rng.below(list.len()));
            let rarity = item.props.as_ref().map_or("", |p| p.rarity.as_str());
            let chance = match rarity {
                "ungewoehnlich" => 45,
                "selten" => 15,
                "einzigartig" => 3 + 3 * usize::from(art == "fahrend"),
                _ => 100,
            };
            if rng.below(100) >= chance {
                continue;
            }
            let plenty = matches!(*group, "Proviant" | "Tränke") || item.props.as_ref().is_some_and(|p| p.stack > 1);
            let qty = match rarity {
                "selten" | "einzigartig" => 1,
                "ungewoehnlich" => 1 + rng.below(2),
                _ if plenty => 3 + rng.below(6),
                _ => 1 + rng.below(3),
            };
            let id = uid("i", 10);
            out.insert(id.clone(), Item { id, qty: qty as f64, n: out.len() as f64 + 1.0, ..item.clone() });
            taken += 1;
        }
    }
    out
}

/// Was die KI-Figur über ihren Laden weiß (an `knows` angehängt).
pub fn knows(state: &Campaign, merchant: &str, base: &str) -> String {
    let Some(s) = shop::get(state, merchant) else { return base.to_string() };
    let goods: Vec<String> = s.stock.iter().take(30).map(|(id, i)| format!("{} ({} Silber, {} da)", i.name, buy_price(&s, id, i, 0), fmt_num(i.qty))).collect();
    let goods = if goods.is_empty() { "gerade nichts".into() } else { goods.join("; ") };
    format!("{base}\nDu führst den Laden „{}“ ({}). Du verkaufst: {goods}. In deiner Kasse liegen {} Silber. Verkaufen und Bezahlen läuft über den Ladentisch, nicht im Gespräch.", s.name, kind(&s.art).name, s.cash).trim().to_string()
}

fn text<'a>(a: &'a Value, key: &str) -> &'a str {
    a.get(key).and_then(Value::as_str).unwrap_or("")
}

fn line(a: &Value, key: &str, max: usize) -> String {
    text(a, key).chars().filter(|c| !c.is_control() || *c == '\n').take(max).collect::<String>().trim().to_string()
}

fn whole(a: &Value, key: &str) -> Option<u64> {
    let v = a.get(key)?;
    v.as_u64().or_else(|| v.as_f64().filter(|f| f.fract() == 0.0 && *f >= 0.0).map(|f| f as u64))
}

/// Freies, begehbares Feld möglichst nah bei (x, y).
fn free_spot(state: &Campaign, scene: &str, x: f64, y: f64) -> Option<(f64, f64)> {
    let sc = state.scenes.get(scene)?;
    let (x0, y0) = (x.clamp(0.0, sc.w as f64 - 1.0) as i64, y.clamp(0.0, sc.h as f64 - 1.0) as i64);
    let used: Vec<(i64, i64)> = sc.tokens.values().map(|t| (t.x.floor() as i64, t.y.floor() as i64)).collect();
    for r in 0..=(sc.w.max(sc.h) as i64) {
        for cy in y0 - r..=y0 + r {
            for cx in x0 - r..=x0 + r {
                let ring = (cx - x0).abs().max((cy - y0).abs()) == r;
                if ring && !used.contains(&(cx, cy)) && pnp_core::vision::cell(&sc.rows, cx, cy).is_some_and(pnp_core::data::is_walkable) {
                    return Some((cx as f64 + 0.5, cy as f64 + 0.5));
                }
            }
        }
    }
    None
}

fn counted(qty: u64, name: &str) -> String {
    if qty == 1 {
        name.to_string()
    } else {
        format!("{qty}× {name}")
    }
}

impl Run<'_, '_, '_> {
    pub(crate) fn shop(&mut self, what: &str, a: &Value) -> R {
        match what {
            "shop.buy" | "shop.sell" | "shop.haggle" => self.deal_at_shop(what, a),
            _ => self.run_shop(what, a),
        }
    }

    fn shop_rng(&mut self) -> Rng {
        Rng::new(((self.env.rng)() * (1u64 << 53) as f64) as u64)
    }

    /// Alles, was nur die Spielleitung darf.
    fn run_shop(&mut self, what: &str, a: &Value) -> R {
        self.gm()?;
        let mut shops = shop::list(&self.state);
        if what == "shop.add" {
            let id = self.add_shop(a, &mut shops)?;
            shop::save(&mut self.state, &shops);
            self.result = Some(id.into());
            return Ok(());
        }
        let id = text(a, "shop").to_string();
        let Some(mut s) = shops.get(&id).cloned() else { return Err("Diesen Laden gibt es nicht.".into()) };
        match what {
            "shop.set" => {
                let name = line(a, "name", 80);
                if !name.is_empty() {
                    s.name = name;
                }
                if let Some(f) = whole(a, "factor") {
                    s.factor = (f.min(u64::from(MAX_FACTOR)) as u32).max(MIN_FACTOR);
                }
                if let Some(c) = whole(a, "cash") {
                    s.cash = c.min(1_000_000) as u32;
                }
                if let Some(m) = a.get("mode").and_then(Value::as_str) {
                    if ![NEAR, OPEN, CLOSED].contains(&m) {
                        return Err("Das gibt es nicht.".into());
                    }
                    if m == OPEN && s.mode != OPEN {
                        self.sys(format!("{} ist jetzt für alle geöffnet.", s.name), false);
                    }
                    s.mode = m.into();
                }
                let art = text(a, "art");
                if KINDS.iter().any(|k| k.id == art) {
                    s.art = art.into();
                }
            }
            "shop.stock" => {
                let pooled = text(a, "pool");
                if !pooled.is_empty() {
                    let Some(item) = pool::all(&self.state).into_iter().find(|i| i.id == pooled) else { return Err("Diesen Gegenstand gibt es nicht.".into()) };
                    match s.stock.values_mut().find(|i| same(i, &item)) {
                        Some(i) => i.qty = (i.qty + 1.0).min(MAX_QTY as f64),
                        None => {
                            if s.stock.len() >= MAX_STOCK {
                                return Err("Das Sortiment ist voll.".into());
                            }
                            let key = uid("i", 10);
                            let n = s.stock.values().fold(0.0f64, |m, i| m.max(i.n)) + 1.0;
                            s.stock.insert(key.clone(), Item { id: key, qty: 1.0, n, ..item });
                        }
                    }
                } else {
                    let iid = text(a, "item");
                    if !s.stock.contains_key(iid) {
                        return Err("Das führt der Laden nicht.".into());
                    }
                    if let Some(p) = whole(a, "price") {
                        if p == 0 {
                            s.prices.shift_remove(iid);
                        } else {
                            s.prices.insert(iid.into(), p.min(1_000_000) as u32);
                        }
                    }
                    match whole(a, "qty") {
                        Some(0) => {
                            s.stock.shift_remove(iid);
                            s.prices.shift_remove(iid);
                        }
                        Some(q) => s.stock[iid].qty = q.min(MAX_QTY) as f64,
                        None => {}
                    }
                }
            }
            "shop.restock" => {
                let mut rng = self.shop_rng();
                s.stock = stock(&self.state, &s.art, &mut rng);
                s.prices.clear();
                s.cash = kind(&s.art).cash;
                s.haggle.clear();
            }
            "shop.reset" => s.haggle.clear(),
            "shop.del" => {
                shops.shift_remove(&id);
                if a["figure"] == true && self.state.chars.get(&id).is_some_and(|c| c.kind != "pc") {
                    self.state.chars.shift_remove(&id);
                    for sc in self.state.scenes.values_mut() {
                        sc.tokens.retain(|_, t| t.char != id);
                    }
                }
                shop::save(&mut self.state, &shops);
                return Ok(());
            }
            _ => return Err("Unbekannte Aktion.".into()),
        }
        shops.insert(id, s);
        shop::save(&mut self.state, &shops);
        Ok(())
    }

    /// Ein neuer Laden: an einer vorhandenen Figur (`char`) oder mit neuer Händlerfigur auf der Karte.
    fn add_shop(&mut self, a: &Value, shops: &mut indexmap::IndexMap<String, Shop>) -> R<String> {
        if shops.len() >= MAX_SHOPS {
            return Err("So viele Läden sind genug.".into());
        }
        let art = text(a, "art");
        if !KINDS.iter().any(|k| k.id == art) {
            return Err("Diese Art von Händler gibt es nicht.".into());
        }
        let k = kind(art);
        let mut rng = self.shop_rng();
        let taken: Vec<String> = self.state.chars.values().map(|c| c.name.clone()).collect();
        let fresh: Vec<&(&str, bool)> = k.people.iter().filter(|p| !taken.iter().any(|t| t == p.0)).collect();
        let person = if fresh.is_empty() { k.people[rng.below(k.people.len())] } else { *fresh[rng.below(fresh.len())] };
        let (given, desc, persona) = (line(a, "name", 80), line(a, "desc", 600), line(a, "persona", 1200));
        let or = |given: String, fallback: &str| if given.is_empty() { fallback.to_string() } else { given };
        // Geschlecht: was am Händler zu sehen ist; ohne Angaben das der vorgeschlagenen Person
        let said = line(a, "gender", 4);
        let seen = persona::resolve_gender(&said, &given, &desc, &persona);
        let fallback = if given.is_empty() && desc.is_empty() { if person.1 { "f" } else { "m" } } else { "" };
        let gender = if said == "x" { "x" } else if seen.is_empty() { fallback } else { seen };
        let voice = or(line(a, "voice", 30), if person.1 { ["f1", "f2"][rng.below(2)] } else { ["m1", "m2"][rng.below(2)] });
        let voice = persona::voice_for(&voice, gender);
        let age = ["kind", "jung", "alt"].into_iter().find(|x| line(a, "age", 4) == *x).unwrap_or_else(|| persona::guess_age(&[&given, &desc]));
        let ai = Ai {
            on: true,
            persona: or(persona, k.persona),
            knows: or(line(a, "knows", 1200), "Was man im Ort so redet, und was deine Waren taugen."),
            goal: or(line(a, "goal", 400), "Gute Geschäfte machen."),
            voice,
            voice_fx: line(a, "voiceFx", 30),
            gender: gender.into(),
            age: age.into(),
            ..Ai::default()
        };
        let existing = text(a, "char");
        let id = if existing.is_empty() {
            let scene = text(a, "scene");
            if !self.state.scenes.contains_key(scene) {
                return Err("Diese Szene gibt es nicht.".into());
            }
            let at = |k: &str| a.get(k).and_then(Value::as_f64).filter(|v| v.is_finite()).unwrap_or(0.0);
            let Some((x, y)) = free_spot(&self.state, scene, at("x"), at("y")) else { return Err("Hier ist kein Platz für einen Händler.".into()) };
            let mut ch = Char::new();
            ch.id = uid("c", 10);
            ch.name = or(given.clone(), person.0);
            ch.kind = "npc".into();
            ch.art = k.icon.into();
            ch.color = "#c9a227".into();
            ch.desc = or(desc, k.desc);
            ch.shared = true;
            ch.ai = Some(ai);
            if let Some(f) = crate::fight::health_field(&self.state) {
                ch.values.insert(f.id.clone(), serde_json::json!({ "cur": 16, "max": 16 }));
            }
            let token = Token { name: ch.name.clone(), art: ch.art.clone(), color: ch.color.clone(), char: ch.id.clone(), x, y, ..Token::new() };
            let id = ch.id.clone();
            self.state.chars.insert(id.clone(), ch);
            if let Some(sc) = self.state.scenes.get_mut(scene) {
                sc.tokens.insert(token.id.clone(), token);
            }
            id
        } else {
            let Some(ch) = self.state.chars.get_mut(existing).filter(|c| c.kind != "pc") else { return Err("Diese Figur kann keinen Laden führen.".into()) };
            if shops.contains_key(existing) {
                return Err("Diese Figur hat schon einen Laden.".into());
            }
            ch.shared = true;
            if ch.ai.is_none() {
                ch.ai = Some(ai);
            }
            existing.to_string()
        };
        let who = self.state.chars.get(&id).map_or_else(String::new, |c| c.name.clone());
        let name = match art {
            "schmied" => format!("Schmiede von {who}"),
            "alchemie" => format!("Kräuterstube von {who}"),
            "arkan" => format!("Kuriositäten von {who}"),
            "fahrend" => format!("Karren von {who}"),
            "wirt" => format!("Theke von {who}"),
            _ => format!("Kramladen von {who}"),
        };
        let shop = Shop { art: art.into(), name, stock: stock(&self.state, art, &mut rng), factor: 90 + 5 * rng.below(7) as u32, cash: k.cash, ..Shop::default() };
        shops.insert(id.clone(), shop);
        Ok(id)
    }

    /// Kaufen, verkaufen, feilschen.
    fn deal_at_shop(&mut self, what: &str, a: &Value) -> R {
        let gm = self.actor.is_gm();
        let (id, cid) = (text(a, "shop").to_string(), text(a, "char").to_string());
        let mut shops = shop::list(&self.state);
        let Some(mut s) = shops.get(&id).cloned() else { return Err("Diesen Laden gibt es nicht.".into()) };
        if !pnp_core::can_control(&self.state, self.actor, &cid) {
            return Err("Diese Figur gehört dir nicht.".into());
        }
        let Some(ch) = self.state.chars.get(&cid).cloned() else { return Err("Diese Figur gibt es nicht.".into()) };
        if ch.sheet.is_empty() {
            return Err(format!("{} hat keinen Bogen für Silber.", ch.name));
        }
        if !gm {
            if helpless(&self.state, &cid) {
                return Err(HELPLESS.into());
            }
            if !shop::may_enter(&self.state, &s, &id, &cid) {
                return Err(if s.mode == CLOSED { "Der Laden ist geschlossen.".into() } else { "Du stehst nicht beim Händler.".into() });
            }
            if self.state.combat.on && self.entry(&cid).is_some() {
                return Err("Mitten im Kampf wird nicht gehandelt.".into());
            }
        }
        if what == "shop.haggle" {
            return self.haggle(shops, s, &id, &cid);
        }
        let percent = shop::discount(&self.state, &s, &cid);
        let iid = text(a, "item");
        let qty = if a.get("qty").is_none() { 1 } else { whole(a, "qty").filter(|q| (1..=MAX_QTY).contains(q)).ok_or("Das ist keine gültige Anzahl.")? };
        let buying = what == "shop.buy";
        let source = if buying { s.stock.get(iid) } else { ch.items.get(iid) };
        let Some(item) = source.cloned() else { return Err(if buying { "Das ist ausverkauft." } else { "Diesen Gegenstand gibt es nicht mehr." }.into()) };
        if !buying && !sellable(&item) {
            return Err("Das lässt sich nicht verkaufen.".into());
        }
        if qty as f64 > item.qty {
            return Err(if buying { "So viele sind nicht da." } else { "So viele davon hast du nicht." }.into());
        }
        let unit = if buying { buy_price(&s, iid, &item, percent) } else { sell_price(&s, &item, percent) };
        let total = u32::try_from(u64::from(unit) * qty).map_err(|_| "Das ist zu viel auf einmal.")?;
        // der Preis, den man gesehen hat, muss noch gelten
        if a.get("price").is_some() && whole(a, "price") != Some(u64::from(total)) {
            return Err("Der Preis hat sich geändert, sieh noch einmal hin.".into());
        }
        let mut next = ch.clone();
        if buying {
            let Some(left) = silver(&ch).checked_sub(total) else { return Err("So viel Silber hast du nicht.".into()) };
            put(&mut next, Item { qty: qty as f64, n: 0.0, ..item.clone() })?;
            if !gm {
                carry::check(&self.state, &cid, &ch, &next)?;
            }
            set_silver(&mut next, left);
            s.cash = s.cash.saturating_add(total);
            if (qty as f64) < item.qty {
                s.stock[iid].qty -= qty as f64;
            } else {
                s.stock.shift_remove(iid);
                s.prices.shift_remove(iid);
            }
        } else {
            let Some(left) = s.cash.checked_sub(total) else { return Err("So viel hat der Händler nicht in der Kasse.".into()) };
            let moved = take(&mut next, iid, Some(qty as f64))?;
            match s.stock.values_mut().find(|i| same(i, &moved)) {
                Some(i) => i.qty = (i.qty + moved.qty).min(MAX_QTY as f64),
                None => {
                    if s.stock.len() >= MAX_STOCK {
                        return Err("Der Händler hat keinen Platz mehr.".into());
                    }
                    let key = uid("i", 10);
                    let n = s.stock.values().fold(0.0f64, |m, i| m.max(i.n)) + 1.0;
                    s.stock.insert(key.clone(), Item { id: key, n, ..moved });
                }
            }
            s.cash = left;
            let now = silver(&ch).saturating_add(total);
            set_silver(&mut next, now);
        }
        let verb = if buying { "kauft" } else { "verkauft" };
        let end = if buying { "bei" } else { "an" };
        let merchant = self.name(&id);
        let text = format!("{} {verb} {} {end} {merchant} für {total} Silber.", ch.name, counted(qty, &item.name));
        self.state.chars.insert(cid.clone(), next);
        crate::guard::refresh(&mut self.state, &cid);
        shops.insert(id, s);
        shop::save(&mut self.state, &shops);
        pnp_core::add_log(&mut self.state, LogEntry { kind: "sys".into(), text, ..LogEntry::default() }, self.env.now);
        Ok(())
    }

    /// Eine Probe in Diplomatie, je Figur und Laden einmal.
    fn haggle(&mut self, mut shops: indexmap::IndexMap<String, Shop>, mut s: Shop, id: &str, cid: &str) -> R {
        if s.haggle.contains_key(cid) {
            return Err("Ihr habt schon gefeilscht.".into());
        }
        let dc = 15 + (i32::try_from(s.factor).unwrap_or(100) - 100).div_euclid(10).clamp(-2, 5);
        let mut probe = proben::Probe {
            id: uid("pr", 8),
            reason: format!("Feilschen mit {}", self.name(id)),
            kind: "fertigkeit".into(),
            what: "diplomatie".into(),
            tag: "handel".into(),
            dc: Some(dc),
            chars: vec![cid.to_string()],
            by: self.actor.key().into(),
            ..proben::Probe::default()
        };
        self.roll_probe(&mut probe, cid, &[], false)?;
        let percent = probe.results.get(cid).and_then(|o| o.degree).map_or(0, shop::percent_for);
        s.haggle.insert(cid.into(), shop::Haggle { percent, probe: probe.id.clone() });
        let mut list = proben::list(&self.state);
        list.push(probe);
        crate::probe::save(&mut self.state, list);
        shops.insert(id.to_string(), s);
        shop::save(&mut self.state, &shops);
        Ok(())
    }
}
