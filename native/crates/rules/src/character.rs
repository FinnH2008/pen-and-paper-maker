//! Die Figur: `Draft` ist das Rezept (alle Wahlen), `Stats` die daraus berechneten Werte,
//! `Sheet` der fertige Bogen samt Spielstand.
use crate::catalog::Catalog;
use crate::creation::{self, Problem};
use crate::forge::SpellSpec;
use crate::model::*;
use crate::play::{prof_bonus, Conditions};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// Wahlen einer Stufe.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct LevelChoice {
    pub ancestry_feat: Option<String>,
    pub class_feat: Option<String>,
    pub skill_feat: Option<String>,
    pub general_feat: Option<String>,
    pub skill_increase: Option<String>,
    /// vier verschiedene Attribute auf Stufe 5, 10, 15, 20
    pub boosts: Vec<Attr>,
    /// Fertigkeiten aus Talenten mit „wahlfertigkeit“
    pub extra_skills: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Draft {
    pub name: String,
    /// Idee in einem Satz
    pub concept: String,
    pub level: u8,
    pub ancestry: String,
    pub heritage: String,
    /// freie Stärken des Volkes (eine, ohne feste Volksstärke zwei)
    pub ancestry_boosts: Vec<Attr>,
    pub background: String,
    /// eine der beiden Stärken des Hintergrunds
    pub background_boost: Option<Attr>,
    pub background_free: Option<Attr>,
    pub class: String,
    pub key_attr: Option<Attr>,
    /// vier freie Stärken zum Start
    pub free_boosts: Vec<Attr>,
    /// frei gewählte Fertigkeiten
    pub skills: Vec<String>,
    pub choices: BTreeMap<u8, LevelChoice>,
    pub spells: Vec<SpellSpec>,
    /// Ausrüstungs-ids (Waffen, Rüstung, Sachen)
    pub equipment: Vec<String>,
    pub appearance: String,
    pub story: String,
    /// frei eingetragene Attribute (6 Werte); leer = aus den Stärken berechnet
    pub attr_fix: Vec<i32>,
    /// Avatar-Einstellungen; Format gehört der App
    pub avatar: serde_json::Value,
}

/// Höchster Übungsgrad, der auf dieser Stufe durch Steigern erreichbar ist.
pub fn max_skill_rank(level: u8) -> u8 {
    match level {
        0..=2 => 1,
        3..=6 => 2,
        7..=14 => 3,
        _ => 4,
    }
}

/// Höchster Zauberrang der Stufe (1..=10).
pub fn max_spell_rank(level: u8) -> u8 {
    level.div_ceil(2).clamp(1, 10)
}

/// Zauberplätze eines vollen Zauberwirkers; Index 0 = Kniffe (immer verfügbar).
pub fn spell_slots(level: u8) -> [u8; 11] {
    let mut s = [0u8; 11];
    s[0] = 5;
    for (rank, slot) in s.iter_mut().enumerate().skip(1) {
        let start = 2 * rank as u8 - 1;
        if level >= start {
            *slot = if rank == 10 {
                1
            } else if level > start {
                3
            } else {
                2
            };
        }
    }
    s
}

impl Draft {
    pub fn choice(&self, level: u8) -> Option<&LevelChoice> {
        self.choices.get(&level)
    }

    /// Gewählte (und geschenkte) Talente bis zur Stufe `upto`.
    pub fn feat_ids(&self, cat: &Catalog, upto: u8) -> Vec<String> {
        let mut out: Vec<String> = cat
            .backgrounds
            .get(&self.background)
            .map(|b| b.feat.clone())
            .into_iter()
            .filter(|f| !f.is_empty())
            .collect();
        for (_, c) in self.choices.range(..=upto) {
            out.extend(
                [&c.ancestry_feat, &c.class_feat, &c.skill_feat, &c.general_feat].into_iter().flatten().cloned(),
            );
        }
        out
    }

    /// Attributsboni auf der angegebenen Stufe. Über +4 braucht es zwei Stärken für einen Punkt.
    pub fn attributes(&self, cat: &Catalog, level: u8) -> [i32; 6] {
        if let Ok(fix) = <[i32; 6]>::try_from(self.attr_fix.as_slice()) {
            return fix.map(|v| v.clamp(-5, 10));
        }
        let mut n = [0i32; 6];
        let mut add = |a: Attr, v: i32| n[a as usize] += v;
        let parse = |s: &str| Attr::ALL.into_iter().find(|a| a.key() == s);
        if let Some(anc) = cat.ancestries.get(&self.ancestry) {
            if let Some(a) = parse(&anc.boost) {
                add(a, 1);
            }
            if let Some(a) = parse(&anc.flaw) {
                add(a, -1);
            }
        }
        let single = [self.background_boost, self.background_free, self.key_attr];
        let level_boosts = self.choices.range(..=level).flat_map(|(_, c)| &c.boosts);
        for &a in
            self.ancestry_boosts.iter().chain(single.iter().flatten()).chain(&self.free_boosts).chain(level_boosts)
        {
            add(a, 1);
        }
        n.map(|v| if v > 4 { 4 + (v - 4) / 2 } else { v })
    }

    /// Übungsgrade aller Fertigkeiten auf der angegebenen Stufe.
    pub fn skill_ranks(&self, cat: &Catalog, level: u8) -> IndexMap<String, u8> {
        let mut ranks: IndexMap<String, u8> = cat.skills.keys().map(|k| (k.clone(), 0)).collect();
        let mut train = |id: &str| {
            if let Some(r) = ranks.get_mut(id) {
                *r = (*r).max(1);
            }
        };
        if let Some(c) = cat.classes.get(&self.class) {
            c.skills.iter().for_each(|s| train(s));
        }
        if let Some(b) = cat.backgrounds.get(&self.background) {
            train(&b.skill);
        }
        self.skills.iter().for_each(|s| train(s));
        if let Some(h) = self.heritage(cat) {
            h.effects.iter().filter_map(|e| e.target.strip_prefix("ueben:")).for_each(&mut train);
        }
        for id in self.feat_ids(cat, level) {
            if let Some(f) = cat.feats.get(&id) {
                f.effects.iter().filter_map(|e| e.target.strip_prefix("ueben:")).for_each(&mut train);
            }
        }
        for (_, c) in self.choices.range(..=level) {
            c.extra_skills.iter().for_each(|s| train(s));
        }
        for (_, c) in self.choices.range(..=level) {
            if let Some(r) = c.skill_increase.as_ref().and_then(|s| ranks.get_mut(s)) {
                *r = (*r + 1).min(4);
            }
        }
        ranks
    }

    pub fn heritage<'a>(&self, cat: &'a Catalog) -> Option<&'a Heritage> {
        cat.ancestries.get(&self.ancestry)?.heritages.iter().find(|h| h.id == self.heritage)
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stat {
    /// Übungsgrad 0..=4
    pub rank: u8,
    /// Bonus aus Talenten und Gegenständen
    pub bonus: i32,
    pub total: i32,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Strike {
    pub name: String,
    pub attack: i32,
    pub damage: String,
    pub damage_type: String,
    pub range: u16,
    pub agile: bool,
    pub traits: Vec<String>,
}

/// Alle abgeleiteten Werte (ohne Zustände; die kommen beim Würfeln dazu).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Stats {
    pub attrs: [i32; 6],
    pub hp_max: i32,
    pub speed: i32,
    pub ac: i32,
    /// Geschick-Grenze der Rüstung und deren Bonus
    pub dex_cap: i32,
    pub armor_ac: i32,
    pub armor_rank: Stat,
    pub perception: Stat,
    pub initiative: i32,
    pub fortitude: Stat,
    pub reflex: Stat,
    pub will: Stat,
    pub attack: Stat,
    pub class_dc: Stat,
    /// nur bei Zauberkundigen sinnvoll (rank > 0)
    pub spell: Stat,
    pub spell_attack: i32,
    pub spell_dc: i32,
    pub slots: [u8; 11],
    pub focus: u8,
    pub skills: IndexMap<String, Stat>,
    pub resistances: IndexMap<String, i32>,
    /// woher die Boni kommen: Ziel -> (Name, Wert)
    pub sources: IndexMap<String, Vec<(String, i32)>>,
    /// Zuschlag auf eigene Heilung
    pub heal_bonus: i32,
    pub strikes: Vec<Strike>,
    pub senses: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct InvItem {
    /// Katalog-id oder "" bei eigenen Gegenständen
    pub id: String,
    pub name: String,
    pub qty: u32,
    pub equipped: bool,
    pub custom: Option<CustomItem>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct PlayState {
    pub hp: i32,
    pub temp_hp: i32,
    pub conditions: Conditions,
    /// verbrauchte Zauberplätze je Rang
    pub slots_used: [u8; 11],
    pub focus_used: u8,
    pub hero_points: u8,
    pub silver: u32,
    pub inventory: Vec<InvItem>,
    /// private Notizen (nur Besitzer)
    pub notes: String,
    /// von der Spielleitung genehmigte Zusatztalente
    pub granted_feats: Vec<Feat>,
    /// verbrauchte Anwendungen und laufende Boni der Fähigkeiten
    #[serde(skip_serializing_if = "crate::talent::TalentState::is_default")]
    pub talente: crate::talent::TalentState,
    /// was Gegenstände gerade bewirken
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub dinge: Vec<crate::power::Lasting>,
}

/// Der fertige Charakterbogen.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Sheet {
    pub build: Draft,
    pub stats: Stats,
    pub play: PlayState,
}

/// Startgeld in Silber.
pub const START_SILVER: u32 = 150;

/// Berechnet alle Werte. `play` liefert angelegte Gegenstände und geschenkte Talente.
pub fn derive(d: &Draft, cat: &Catalog, play: &PlayState) -> Stats {
    let level = d.level.clamp(1, 20);
    let lv = i32::from(level);
    let attrs = d.attributes(cat, level);
    let attr = |a: Attr| attrs[a as usize];
    let anc = cat.ancestries.get(&d.ancestry).cloned().unwrap_or_default();
    let class = cat.classes.get(&d.class).cloned().unwrap_or_default();

    // Talente und Erbe stapeln (je Ziel höchstens +3 bei Proben), Gegenstände nur der beste.
    let mut own: IndexMap<String, i32> = IndexMap::new();
    let mut from_items: IndexMap<String, i32> = IndexMap::new();
    let feats: Vec<&Feat> =
        d.feat_ids(cat, level).iter().filter_map(|id| cat.feats.get(id)).chain(&play.granted_feats).collect();
    let mut sources: IndexMap<String, Vec<(String, i32)>> = IndexMap::new();
    let mut note = |sources: &mut IndexMap<String, Vec<(String, i32)>>, name: &str, t: &str, v: i32| {
        *own.entry(t.to_string()).or_insert(0) += v;
        sources.entry(t.to_string()).or_default().push((name.to_string(), v));
    };
    if let Some(h) = d.heritage(cat) {
        h.effects.iter().for_each(|e| note(&mut sources, &h.name, &e.target, e.value));
    }
    let features = class.features.iter().filter(|f| f.level <= level).map(|f| (&f.name, None, &f.wirkungen));
    for (name, effects, wirkungen) in feats.iter().map(|f| (&f.name, Some(&f.effects), &f.wirkungen)).chain(features) {
        effects.into_iter().flatten().for_each(|e| note(&mut sources, name, &e.target, e.value));
        for w in wirkungen {
            if let crate::talent::Wirkung::Bonus { z, w } = w {
                note(&mut sources, name, z, *w);
            }
        }
    }
    let mut weapons: Vec<Weapon> = vec![cat.weapons.get("faust").cloned().unwrap_or_default()];
    let mut armor: Option<&Armor> = None;
    let mut shield: Option<&Armor> = None;
    for it in play.inventory.iter().filter(|i| i.equipped) {
        let mut effects: &[Effect] = &[];
        // Katalogwaffen behalten ihre Merkmale, solange der Schaden nicht geändert ist
        let custom = it.custom.as_ref().filter(|c| match cat.weapons.get(&it.id) {
            Some(w) => c.kind == "waffe" && !c.damage.trim().is_empty() && c.damage != w.damage,
            None => !cat.armors.contains_key(&it.id),
        });
        if let Some(c) = &it.custom {
            effects = &c.effects;
        }
        if let Some(c) = custom {
            if c.kind == "waffe" {
                weapons.push(Weapon {
                    name: c.name.clone(),
                    damage: c.damage.clone(),
                    category: "einfach".into(),
                    ..Weapon::default()
                });
            }
        } else if let Some(w) = cat.weapons.get(&it.id) {
            weapons.push(w.clone());
        } else if let Some(a) = cat.armors.get(&it.id) {
            if a.category == "schild" {
                shield = Some(a);
            } else {
                armor = Some(a);
            }
        } else if let Some(g) = cat.gear.get(&it.id) {
            effects = &g.effects;
        }
        
        for e in effects {
            sources.entry(e.target.clone()).or_default().push((it.name.clone(), e.value));
            let v = from_items.entry(e.target.clone()).or_insert(e.value);
            *v = (*v).max(e.value);
        }
    }
    let flat = |t: &str| own.get(t).copied().unwrap_or(0) + from_items.get(t).copied().unwrap_or(0);
    let bonus = |t: &str| own.get(t).copied().unwrap_or(0).min(3) + from_items.get(t).copied().unwrap_or(0).min(3);

    let prof = |key: &str| {
        class.prof.get(key).and_then(|v| v.iter().filter(|p| p[0] <= level).map(|p| p[1]).next_back()).unwrap_or(0)
    };
    let stat = |rank: u8, a: i32, b: i32| Stat { rank, bonus: b, total: a + prof_bonus(rank, level) + b };

    let (armor_ac, dex_cap, str_req, penalty) =
        armor.map_or((0, 9, 0, 0), |a| (a.ac, a.dex_cap, a.str_req, a.speed_penalty));
    let order = ["keine", "leicht", "mittel", "schwer"];
    let grade = |c: &str| order.iter().position(|o| *o == c).unwrap_or(0);
    // ungeübte Rüstung: kein Übungsbonus
    let armor_rank = if armor.is_some_and(|a| grade(&a.category) > grade(&class.armor)) { 0 } else { prof("ruestung") };
    let ac_stat = stat(armor_rank, armor_ac, bonus("rk"));
    let _ = shield; // Schilde zählen erst mit der Aktion „Schild heben“

    let perception = stat(prof("wahr"), attr(Attr::Gsp), bonus("wahrnehmung"));
    let skills: IndexMap<String, Stat> = d
        .skill_ranks(cat, level)
        .into_iter()
        .map(|(id, rank)| {
            let a = cat.skills.get(&id).map_or(Attr::Kra, |s| s.attr);
            let s = stat(rank, attr(a), bonus(&id));
            (id, s)
        })
        .collect();
    let key = d.key_attr.unwrap_or_default();
    let attack = stat(prof("angriff"), 0, bonus("angriff"));
    let casting = class.casting.as_ref();
    let spell_attr = casting.map_or(0, |c| attr(c.attr));
    let spell = stat(if casting.is_some() { prof("zauber") } else { 0 }, spell_attr, bonus("zauber"));

    let striking = match level {
        0..=3 => 1,
        4..=11 => 2,
        12..=18 => 3,
        _ => 4,
    };
    let fist = own.get("faust").copied().unwrap_or(0);
    if fist > 0 {
        if let Some(w) = weapons.first_mut() {
            w.damage = format!("1d{}", fist.clamp(4, 12));
            w.traits.push("flink".into());
        }
    }
    let (far, near) = (flat("reichweite_prozent").clamp(0, 300), flat("reichweite_nah").clamp(0, 3));
    let strikes = weapons
        .iter()
        .map(|w| {
            let has = |t: &str| w.traits.iter().any(|x| x == t);
            let finesse = has("wendig") && attr(Attr::Ges) > attr(Attr::Kra);
            let atk_attr = if w.range > 0 || finesse { attr(Attr::Ges) } else { attr(Attr::Kra) };
            // Kriegswaffen ohne passende Übung: kein Übungsbonus
            let trained = w.category != "krieg" || class.weapons == "krieg";
            let rank = if trained { attack.rank } else { 0 };
            let dmg_mod = bonus("schaden") + if w.range == 0 { attr(Attr::Kra) } else { 0 };
            let mut damage = multiply_dice(&w.damage, striking);
            if dmg_mod != 0 && !damage.is_empty() {
                damage = format!("{damage}{dmg_mod:+}");
            }
            Strike {
                name: w.name.clone(),
                attack: atk_attr + prof_bonus(rank, level) + attack.bonus,
                damage,
                damage_type: w.damage_type.clone(),
                range: match w.range {
                    0 if near > 0 => 1 + near as u16,
                    0 => 0,
                    r => r.saturating_add((u32::from(r) * far as u32 / 100) as u16),
                },
                agile: has("flink"),
                traits: w.traits.clone(),
            }
        })
        .collect();

    let resistances = own
        .iter()
        .chain(&from_items)
        .filter_map(|(k, v)| Some((k.strip_prefix("resistenz:")?.to_string(), *v)))
        .collect();
    let speed_penalty = if attr(Attr::Kra) >= str_req { (penalty - 1).max(0) } else { penalty };
    Stats {
        hp_max: (anc.hp + (class.hp + attr(Attr::Zae)).max(1) * lv + flat("lp") + flat("lp_stufe") * lv).max(1),
        speed: (anc.speed + flat("tempo") - speed_penalty).max(1),
        ac: 10 + attr(Attr::Ges).min(dex_cap) + ac_stat.total + if armor.is_none() { flat("rk_ohne_ruestung") } else { 0 },
        dex_cap,
        armor_ac,
        armor_rank: ac_stat,
        initiative: perception.total + bonus("initiative"),
        perception,
        fortitude: stat(prof("zaeh"), attr(Attr::Zae), bonus("zaeh")),
        reflex: stat(prof("reflex"), attr(Attr::Ges), bonus("reflex")),
        will: stat(prof("wille"), attr(Attr::Gsp), bonus("wille")),
        attack,
        class_dc: stat(prof("sg"), 10 + attr(key), 0),
        spell_attack: if casting.is_some() { spell.total } else { 0 },
        spell_dc: if casting.is_some() { 10 + spell.total } else { 0 },
        spell,
        slots: if casting.is_some_and(|c| c.slots) { spell_slots(level) } else { [0; 11] },
        focus: casting.map_or(0, |c| c.focus),
        skills,
        resistances,
        heal_bonus: flat("heilbonus"),
        sources,
        strikes,
        attrs,
        senses: anc.senses,
    }
}

/// "1d8" mal `n` Würfel; andere Formeln werden geklammert addiert.
fn multiply_dice(formula: &str, n: u32) -> String {
    match formula.split_once(['d', 'W', 'w']) {
        Some((count, sides)) if sides.chars().all(|c| c.is_ascii_digit()) && !sides.is_empty() => {
            let count: u32 = count.parse().unwrap_or(1);
            format!("{}d{sides}", count.max(n))
        }
        _ => formula.to_string(),
    }
}

impl Sheet {
    /// Fertiger Bogen aus einem vollständigen Entwurf; bei offenen Pflichtwahlen die Problemliste.
    pub fn from_draft(build: Draft, cat: &Catalog) -> Result<Sheet, Vec<Problem>> {
        let problems: Vec<Problem> = creation::validate(&build, cat).into_iter().filter(|p| p.blocking).collect();
        if !problems.is_empty() {
            return Err(problems);
        }
        let mut play = PlayState { hero_points: 1, silver: START_SILVER, ..PlayState::default() };
        for id in &build.equipment {
            let name = cat
                .weapons
                .get(id)
                .map(|w| &w.name)
                .or_else(|| cat.armors.get(id).map(|a| &a.name))
                .or_else(|| cat.gear.get(id).map(|g| &g.name));
            let Some(name) = name else { continue };
            match play.inventory.iter_mut().find(|i| i.id == *id) {
                Some(i) => i.qty += 1,
                None => play.inventory.push(InvItem {
                    id: id.clone(),
                    name: name.clone(),
                    qty: 1,
                    equipped: true,
                    custom: None,
                }),
            }
        }
        let mut sheet = Sheet { stats: derive(&build, cat, &play), build, play };
        sheet.play.hp = sheet.stats.hp_max;
        Ok(sheet)
    }

    /// Werte neu berechnen (nach Änderungen an Ausrüstung oder Talenten); Spielstand bleibt.
    pub fn refresh(&mut self, cat: &Catalog) {
        self.stats = derive(&self.build, cat, &self.play);
        self.play.hp = self.play.hp.min(self.stats.hp_max);
    }

    /// Eine Stufe aufsteigen. Schlägt fehl (und ändert nichts), wenn Wahlen fehlen oder unzulässig sind.
    pub fn level_up(&mut self, choice: LevelChoice, cat: &Catalog) -> Result<(), Vec<Problem>> {
        let level = self.build.level + 1;
        if level > 20 {
            return Err(vec![Problem::blocking(creation::Step::Talente, "Stufe 20 ist das Höchste.")]);
        }
        let mut next = self.build.clone();
        next.level = level;
        next.choices.insert(level, choice);
        let problems: Vec<Problem> = creation::validate(&next, cat).into_iter().filter(|p| p.blocking).collect();
        if !problems.is_empty() {
            return Err(problems);
        }
        let before = self.stats.hp_max;
        self.build = next;
        self.stats = derive(&self.build, cat, &self.play);
        self.play.hp = (self.play.hp + self.stats.hp_max - before).min(self.stats.hp_max);
        Ok(())
    }

    /// Ausgeschlafen: Lebenspunkte, Plätze und Fokus zurück, flüchtige Zustände weg.
    pub fn rest(&mut self) {
        self.play.hp = self.stats.hp_max;
        self.play.temp_hp = 0;
        self.play.slots_used = [0; 11];
        self.play.focus_used = 0;
        self.play.talente = Default::default();
        self.play.conditions.retain(|k, _| matches!(k.as_str(), "gezeichnet" | "verzaubert"));
    }
}
