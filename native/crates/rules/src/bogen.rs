//! Der Charakterbogen als Daten (`Char.sheet`): Rezept, Spielstand und die Übersetzung in Werte und
//! Einträge für den Spieltisch. Gemeinsam für die App und die Prüfung beim Gastgeber ([`crate::guard`]).
use crate::character::derive;
use crate::core_map::to_core_char;
use crate::{Catalog, Content, CustomItem, Draft, Effect, Homebrew, InvItem, PlayState, Proposal, Sheet};
use pnp_core::state::{Char, Field, Item, System};
use pnp_core::{field_value, Campaign, FieldValue};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// Einträge, die der Bogen selbst aus den Werten erzeugt (und wieder ersetzen darf).
pub const GENERATED: [&str; 3] = ["Angriff: ", "Schaden: ", "Zauber: "];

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

    /// Wie [`Bogen::effective`], am Spieltisch: Sachen, die die Figur nicht benutzen darf, zählen nicht.
    pub fn effective_in(&self, state: &Campaign, ch: Option<&Char>, grants: &[Proposal], cat: &Catalog) -> Sheet {
        let worn = ch.map(|c| crate::usable::worn(state, c));
        self.effective(worn.as_ref(), grants, cat)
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
pub fn core_parts(state: &Campaign, cid: &str, sheet: &Sheet, cat: &Catalog, hp: i32) -> (serde_json::Map<String, Value>, Vec<Item>) {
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
pub fn describe(d: &Draft, cat: &Catalog) -> String {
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

