//! Der Charakterbogen als Daten: Rezept und Spielstand (`Char.sheet`), Entscheidungen der Spielleitung
//! (`Char.grants`) und die Übersetzung in Aktionen für den Spieltisch. Ohne Oberfläche.
use pnp_core::state::{Char, Field, Item, System};
use pnp_core::util::uid;
use pnp_core::{field_value, Campaign, FieldValue};
use pnp_rules::character::{derive, START_SILVER};
use pnp_rules::core_map::{to_core_char, key as field_key};
use pnp_rules::{Catalog, Content, CustomItem, Draft, Effect, Homebrew, InvItem, PlayState, Proposal, Sheet};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// Einträge, die der Bogen selbst aus den Werten erzeugt (und wieder ersetzen darf).
const GENERATED: [&str; 3] = ["Angriff: ", "Schaden: ", "Zauber: "];

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Bogen {
    pub build: Draft,
    /// Lebenspunkte, Zustände, Plätze, Notizen; das Inventar steht in `Char.items`
    pub play: PlayState,
    /// selbst eingetragene Völker, Klassen, Fertigkeiten …
    pub own: Homebrew,
    /// abgelegte (nicht angelegte) Gegenstände
    pub off: Vec<String>,
    /// bei der Spielleitung eingereichte eigene Zauber und Talente
    pub requests: Vec<Proposal>,
}

impl Bogen {
    pub fn parse(text: &str) -> Option<Bogen> {
        if text.is_empty() {
            return None;
        }
        serde_json::from_str(text).ok()
    }

    pub fn text(&self) -> String {
        serde_json::to_string(self).unwrap_or_default()
    }

    pub fn catalog(&self) -> Catalog {
        let mut cat = Catalog::builtin();
        cat.add(self.own.clone());
        cat
    }

    /// Entscheidung zu einer Anfrage, falls es schon eine gibt.
    pub fn decision<'a>(grants: &'a [Proposal], id: &str) -> Option<&'a Proposal> {
        grants.iter().find(|g| g.id == id)
    }

    /// Anfragen, über die noch niemand entschieden hat.
    pub fn open_requests<'a>(&'a self, grants: &'a [Proposal]) -> impl Iterator<Item = &'a Proposal> {
        self.requests.iter().filter(|r| Self::decision(grants, &r.id).is_none())
    }

    /// Ausrüstung aus dem Inventar der Figur.
    fn inventory(&self, ch: Option<&Char>, cat: &Catalog) -> Vec<InvItem> {
        let Some(ch) = ch else { return Vec::new() };
        ch.items
            .values()
            .filter(|i| i.cat != "skill")
            .map(|i| {
                let id = catalog_id(cat, &i.name).unwrap_or_default();
                let custom = i.props.as_ref().map(|p| CustomItem {
                    name: i.name.clone(),
                    kind: p.kind.clone(),
                    text: i.text.clone(),
                    damage: i.roll.clone(),
                    effects: p.effects.iter().map(|e| Effect::new(&e.z, e.w)).collect(),
                    ..CustomItem::default()
                });
                InvItem { id, name: i.name.clone(), qty: i.qty.max(0.0) as u32, equipped: i.qty >= 1.0 && !self.off.contains(&i.name), custom }
            })
            .collect()
    }

    /// Der spielbare Bogen: Rezept + Inventar + genehmigte Extras, alle Werte berechnet.
    pub fn effective(&self, ch: Option<&Char>, grants: &[Proposal], cat: &Catalog) -> Sheet {
        let mut sheet = Sheet { build: self.build.clone(), play: self.play.clone(), ..Sheet::default() };
        sheet.play.inventory = match ch {
            Some(_) => self.inventory(ch, cat),
            None => starting_inventory(&self.build, cat),
        };
        sheet.play.granted_feats.clear();
        for g in grants.iter().filter(|g| g.accepted() && !matches!(g.content, Content::Item(_))) {
            let _ = g.apply(&mut sheet, cat);
        }
        sheet.stats = derive(&sheet.build, cat, &sheet.play);
        sheet
    }
}

fn catalog_id(cat: &Catalog, name: &str) -> Option<String> {
    let n = name.to_lowercase();
    cat.weapons
        .values()
        .find(|w| w.name.to_lowercase() == n)
        .map(|w| w.id.clone())
        .or_else(|| cat.armors.values().find(|a| a.name.to_lowercase() == n).map(|a| a.id.clone()))
        .or_else(|| cat.gear.values().find(|a| a.name.to_lowercase() == n).map(|a| a.id.clone()))
}

pub fn item_name(cat: &Catalog, id: &str) -> Option<String> {
    cat.weapons.get(id).map(|w| w.name.clone()).or_else(|| cat.armors.get(id).map(|a| a.name.clone())).or_else(|| cat.gear.get(id).map(|a| a.name.clone()))
}

fn starting_inventory(d: &Draft, cat: &Catalog) -> Vec<InvItem> {
    let mut out: Vec<InvItem> = Vec::new();
    for id in &d.equipment {
        // Unbekanntes ist selbst eingetragen und behält seinen Namen
        let (id, name) = item_name(cat, id).map_or_else(|| (String::new(), id.clone()), |n| (id.clone(), n));
        match out.iter_mut().find(|i| i.name == name) {
            Some(i) => i.qty += 1,
            None => out.push(InvItem { id, name, qty: 1, equipped: true, custom: None }),
        }
    }
    out
}

/// Das Lebenspunkte-Feld des Regelwerks dieser Kampagne.
pub fn health_field(system: &System) -> Option<&Field> {
    let bars = || system.fields.iter().filter(|f| f.kind == "bar");
    bars().find(|f| ["lp", "hp", "tp", "leben", "health"].iter().any(|k| f.key.to_lowercase().starts_with(k))).or_else(|| bars().next())
}

/// Aktuelle Lebenspunkte: was auf der Karte steht, sonst der Bogen.
pub fn health(state: &Campaign, cid: &str, sheet: &Sheet) -> i32 {
    let field = health_field(&state.system).filter(|f| state.chars.get(cid).is_some_and(|c| c.values.contains_key(&f.id)));
    match field.and_then(|f| field_value(state, cid, &f.id)) {
        Some(FieldValue::Bar { cur, .. }) => cur.round() as i32,
        _ => sheet.play.hp,
    }
}

/// Werte und Einträge, wie sie auf dem Spieltisch stehen sollen.
fn core_parts(state: &Campaign, cid: &str, sheet: &Sheet, cat: &Catalog, hp: i32) -> (serde_json::Map<String, Value>, Vec<Item>) {
    let mut s = sheet.clone();
    s.play.hp = hp.min(s.stats.hp_max);
    let c = to_core_char(&s, cat, cid);
    let mut values = serde_json::Map::new();
    let health = health_field(&state.system);
    for f in &state.system.fields {
        if f.kind == "calc" || f.kind == "dice" {
            continue;
        }
        if health.is_some_and(|h| h.id == f.id) {
            values.insert(f.id.clone(), json!({ "cur": s.play.hp, "max": s.stats.hp_max }));
        } else if let Some(v) = c.values.get(&f.id) {
            values.insert(f.id.clone(), v.clone());
        }
    }
    let items = c.items.into_values().map(|i| Item { roll: concrete(&i.roll, s.build.level), ..i }).collect();
    (values, items)
}

/// Volltext, den andere als Beschreibung sehen.
fn describe(d: &Draft, cat: &Catalog) -> String {
    let who = [cat.ancestries.get(&d.ancestry).map(|a| a.name.as_str()), cat.classes.get(&d.class).map(|c| c.name.as_str())];
    let line = who.into_iter().flatten().collect::<Vec<_>>().join(" · ");
    [line, d.concept.clone(), d.appearance.clone()].into_iter().filter(|t| !t.trim().is_empty()).collect::<Vec<_>>().join("\n")
}

/// Was über die geschenkte Ausrüstung der Klasse hinaus gekauft wurde.
pub fn extra_cost(d: &Draft, cat: &Catalog) -> u32 {
    let mut kit = cat.classes.get(&d.class).map(|c| c.kit.clone()).unwrap_or_default();
    let mut cost = 0;
    for id in &d.equipment {
        match kit.iter().position(|k| k == id) {
            Some(i) => {
                kit.remove(i);
            }
            None => cost += cat.weapons.get(id).map(|w| w.price).or_else(|| cat.armors.get(id).map(|a| a.price)).or_else(|| cat.gear.get(id).map(|g| g.price)).unwrap_or(0),
        }
    }
    cost
}

/// Würfelformel mit eingesetzter Stufe (Kniffe), damit sie in jedem Regelwerk rollt.
pub fn concrete(formula: &str, level: u8) -> String {
    formula.replace("(floor((@stufe+1)/2))", &u32::from(level).div_ceil(2).to_string())
}

/// Alles für eine neue Figur (`char.create`). `gm`: die Spielleitung spielt sie selbst.
pub fn create_action(state: &Campaign, cid: &str, bogen: &Bogen, art: &str, color: &str, gm: bool) -> Value {
    let cat = bogen.catalog();
    let mut sheet = bogen.effective(None, &[], &cat);
    sheet.play.hp = sheet.stats.hp_max;
    let mut saved = bogen.clone();
    saved.play.hp = sheet.stats.hp_max;
    saved.play.hero_points = 1;
    saved.play.silver = START_SILVER.saturating_sub(extra_cost(&bogen.build, &cat));
    let (values, items) = core_parts(state, cid, &sheet, &cat, sheet.stats.hp_max);
    let items: serde_json::Map<String, Value> = items.into_iter().map(|i| (i.id.clone(), item_json(&i))).collect();
    let mut c = json!({
        "id": cid, "name": bogen.build.name.trim(), "art": art, "color": color, "desc": describe(&bogen.build, &cat),
        "values": values, "items": items, "sheet": saved.text(),
    });
    if gm {
        c["kind"] = "pc".into();
        c["owners"] = json!({ "gm": true });
    }
    json!({ "type": "char.create", "char": c })
}

fn item_json(i: &Item) -> Value {
    json!({ "name": i.name, "qty": i.qty, "text": i.text, "roll": i.roll, "cat": i.cat, "n": i.n })
}

/// Aktionen, die eine bestehende Figur auf den Stand des Bogens bringen (nur, was sich unterscheidet).
pub fn sync_actions(state: &Campaign, ch: &Char, bogen: &Bogen, sheet: &Sheet, cat: &Catalog, hp: i32) -> Vec<Value> {
    let cid = &ch.id;
    let mut out = Vec::new();
    let set = |path: Value, value: Value| json!({ "type": "char.set", "id": cid, "path": path, "value": value });
    let text = bogen.text();
    if text != ch.sheet {
        out.push(set(json!(["sheet"]), text.into()));
    }
    let name = bogen.build.name.trim();
    if !name.is_empty() && name != ch.name {
        out.push(set(json!(["name"]), name.into()));
    }
    let (values, items) = core_parts(state, cid, sheet, cat, hp);
    for (k, v) in values {
        let same = ch.values.get(&k).is_some_and(|old| same_value(old, &v));
        if !same {
            out.push(set(json!(["values", k]), v));
        }
    }
    let wanted: Vec<Item> = items.into_iter().filter(|i| i.cat == "skill").collect();
    let generated: Vec<&Item> = ch.items.values().filter(|i| i.cat == "skill" && GENERATED.iter().any(|p| i.name.starts_with(p))).collect();
    let equal = |a: &Item, b: &Item| a.name == b.name && a.roll == b.roll && a.text == b.text;
    for old in generated.iter().filter(|o| !wanted.iter().any(|w| equal(w, o))) {
        out.push(json!({ "type": "char.del", "id": cid, "path": ["items", old.id] }));
    }
    for new in wanted.iter().filter(|w| !generated.iter().any(|o| equal(w, o))) {
        out.push(set(json!(["items", uid("i", 10)]), item_json(new)));
    }
    out
}

/// Zahlen dürfen als 3 oder 3.0 gespeichert sein.
fn same_value(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(a), Value::Number(b)) => a.as_f64() == b.as_f64(),
        (Value::Object(a), Value::Object(b)) => a.len() == b.len() && a.iter().all(|(k, v)| b.get(k).is_some_and(|w| same_value(v, w))),
        _ => a == b,
    }
}

/// Fertigkeits-id → Feldschlüssel (für Zustands-Ziele).
pub fn skill_key(id: &str) -> String {
    field_key(id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use pnp_core::{apply_json, view_for, Actor, Env, Player};
    use pnp_rules::{autobuild, core_map::core_system, forge};

    fn made(seed: u64) -> Bogen {
        let cat = Catalog::builtin();
        let build = autobuild(Draft { level: 1, ..Draft::default() }, &cat, seed);
        Bogen { build, ..Bogen::default() }
    }

    #[test]
    fn spieler_legt_an_und_der_bogen_bleibt_erhalten() {
        let cat = Catalog::builtin();
        let mut c = pnp_core::new_campaign("t", Some(core_system(&cat)));
        c.players.insert("p1".into(), Player { id: "p1".into(), name: "A".into(), ..Player::default() });
        let actor = Actor::player("p1");
        let bogen = made(3);
        let art = crate::sheet::avatar::encode(&pnp_avatar::Appearance::random(1));
        let a = create_action(&c, "cbogen1", &bogen, &art, "#5b9bd5", false);
        apply_json(&mut c, &a, &actor, &mut Env::new()).unwrap();
        let ch = view_for(&c, "p1").chars["cbogen1"].clone();
        assert_eq!(ch.art, art);
        let back = Bogen::parse(&ch.sheet).unwrap();
        assert_eq!(back.build, bogen.build);
        assert!(ch.items.values().any(|i| i.cat == "skill") && ch.items.values().any(|i| i.cat == "item"));
        let cat = back.catalog();
        let sheet = back.effective(Some(&ch), &[], &cat);
        assert_eq!(health(&c, "cbogen1", &sheet), sheet.stats.hp_max);
        // nach dem Anlegen gibt es nichts nachzuziehen
        let mut back2 = back.clone();
        back2.play.hp = sheet.play.hp;
        assert_eq!(sync_actions(&c, &ch, &back2, &sheet, &cat, sheet.stats.hp_max), Vec::<Value>::new());
        // Spieler kann sich nichts selbst genehmigen
        let bad = json!({ "type": "char.set", "id": "cbogen1", "path": ["grants"], "value": "[]" });
        assert!(apply_json(&mut c, &bad, &actor, &mut Env::new()).is_err());
    }

    #[test]
    fn genehmigter_zauber_zaehlt() {
        let mut b = made(1);
        let cat = b.catalog();
        let spec = pnp_rules::random_spec(&cat, 5, 1, Some("arkan"));
        let mut p = Proposal::new("v1", "p1", "c", 1, Content::Spell(spec.clone()), "");
        b.requests.push(p.clone());
        assert_eq!(b.open_requests(&[]).count(), 1);
        let before = b.effective(None, &[], &cat).build.spells.len();
        p.approve("gut").unwrap();
        let after = b.effective(None, std::slice::from_ref(&p), &cat);
        assert_eq!(after.build.spells.len(), before + 1);
        assert_eq!(after.build.spells.last(), Some(&forge(&spec, &cat).spec));
        assert_eq!(b.open_requests(std::slice::from_ref(&p)).count(), 0);
    }
}
