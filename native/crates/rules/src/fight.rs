//! Kampf und Zauber: Der Gastgeber rechnet alles. Spieler schicken nur, *wer* *was* auf *wen* anwendet;
//! Werte, Würfe, Reichweiten, Aktionen und Vorräte werden hier geprüft und gebucht.
//!
//! Eigene Aktionen (`fight.*`) und die um Zugbeginn/-ende erweiterten `combat.*`/`turn.end` aus pnp-core.
use crate::catalog::Catalog;
use crate::talent::{owned, Buff, Owned, TalentState, Wirkung};
use crate::character::{max_spell_rank, Sheet};
use crate::forge::{fill, forge, Spell, RANGES};
use crate::monsters::{self, Monster};
use crate::play::{condition_modifier, degree, knock_out, multiple_attack_penalty, recovery_check, Conditions, Degree, Turn};
use indexmap::IndexMap;
use pnp_core::dice::{self, RollResult};
use pnp_core::util::uid;
use pnp_core::{apply_action, apply_json, turn_order, view_for, Action, Actor, Applied, Campaign, Char, Combatant, Env, Event, EventKind, Field, FxHit, LogEntry, Token};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// Liefert zu einer Figur mit Charakterbogen den fertig berechneten Bogen (kommt aus der App).
pub type Sheets<'a> = dyn Fn(&Campaign, &Char) -> Option<(Sheet, Catalog)> + 'a;

const UNDO_KEY: &str = "fight_undo";
const MONSTER_KEY: &str = "fight_monsters";
/// Kampfwerte und Zustände von Figuren ohne Bogen (nur die Spielleitung sieht `extra`).
pub(crate) const BLOCK_KEY: &str = "kampf";
const UNDO_MAX: usize = 12;

type R<T = ()> = Result<T, String>;

fn fail<T>(msg: &str) -> R<T> {
    Err(msg.into())
}

// ───────────── Formen und Flächen (auch für die Vorschau) ─────────────

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Area {
    /// einzelnes Ziel
    None,
    /// Kreis um den Zielpunkt
    Burst(f64),
    /// Kreis um den Zauberer
    Aura(f64),
    /// Kegel (90°) vom Zauberer zum Zielpunkt
    Cone(f64),
    /// ein Feld breiter Strahl vom Zauberer in Richtung Zielpunkt
    Line(f64),
    /// Mauer quer zur Blickrichtung am Zielpunkt
    Wall(f64),
}

pub fn area_of(form: &str, size: u8) -> Area {
    let n = f64::from(size.max(1));
    match form {
        "kugel" | "feld" => Area::Burst(n + 0.5),
        "aura" => Area::Aura(n + 0.5),
        "kegel" => Area::Cone(n * 1.5 + 1.0),
        "linie" => Area::Line(n * 3.0),
        "wand" => Area::Wall(n * 2.0),
        _ => Area::None,
    }
}

/// Liegt der Punkt `p` in der Fläche? `from` = Zauberer, `aim` = gewählter Punkt (Felder).
pub fn area_hits(area: Area, from: (f64, f64), aim: (f64, f64), p: (f64, f64)) -> bool {
    let d = (aim.0 - from.0, aim.1 - from.1);
    let len = d.0.hypot(d.1);
    let dir = if len < 1e-6 { (1.0, 0.0) } else { (d.0 / len, d.1 / len) };
    let rel = |o: (f64, f64)| {
        let v = (p.0 - o.0, p.1 - o.1);
        (v.0 * dir.0 + v.1 * dir.1, (v.1 * dir.0 - v.0 * dir.1).abs())
    };
    match area {
        Area::None => false,
        Area::Burst(r) => (p.0 - aim.0).hypot(p.1 - aim.1) <= r,
        Area::Aura(r) => (p.0 - from.0).hypot(p.1 - from.1) <= r,
        Area::Cone(l) => {
            let (along, across) = rel(from);
            along > 0.3 && across <= along + 0.01 && along.hypot(across) <= l + 0.5
        }
        Area::Line(l) => {
            let (along, across) = rel(from);
            along > 0.3 && along <= l + 0.5 && across <= 0.7
        }
        Area::Wall(l) => {
            let (along, across) = rel(aim);
            along.abs() <= 0.7 && across <= l / 2.0 + 0.3
        }
    }
}

/// Entfernung zwischen zwei Figuren in Feldern, von Rand zu Rand, Diagonalen zählen anderthalb.
pub fn distance(a: (f64, f64, f64), b: (f64, f64, f64)) -> f64 {
    let extra = (a.2.max(1.0) - 1.0) / 2.0 + (b.2.max(1.0) - 1.0) / 2.0;
    let dx = ((a.0 - b.0).abs() - extra).max(0.0);
    let dy = ((a.1 - b.1).abs() - extra).max(0.0);
    dx.max(dy) + dx.min(dy) / 2.0
}

/// Reicht `range` Felder weit? Nahkampf (1) schließt die Diagonale ein.
pub fn in_range(dist: f64, range: u16) -> bool {
    dist <= f64::from(range.max(1)) + 0.6
}

/// Geschlossener Schaden nach Erfolgsgrad eines Angriffs bzw. einer Rettung.
pub fn scaled(amount: i32, percent: u32) -> i32 {
    (i64::from(amount) * i64::from(percent) / 100).clamp(0, 100_000) as i32
}

// ───────────── Figurenwerte ─────────────

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Attack {
    pub name: String,
    pub bonus: i32,
    pub damage: String,
    pub dtype: String,
    pub range: u16,
    pub agile: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Power {
    pub spell: Spell,
    /// (Wirkung, Stärke, Formel, braucht Gegenwehr)
    pub effects: Vec<(String, u8, String, bool)>,
    pub range: u16,
    /// noch übrige Anwendungen; None = beliebig (Kniff)
    pub left: Option<u32>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Fighter {
    pub level: i32,
    pub hp: i32,
    pub hp_max: i32,
    pub temp: i32,
    pub ac: i32,
    pub fort: i32,
    pub reflex: i32,
    pub will: i32,
    pub perception: i32,
    pub speed: i32,
    pub shield: i32,
    pub attacks: Vec<Attack>,
    pub powers: Vec<Power>,
    pub spell_attack: i32,
    pub spell_dc: i32,
    pub conds: Conditions,
    pub resist: IndexMap<String, i32>,
    pub pc: bool,
    /// Klassen- bzw. Zauber-SG für Fähigkeiten
    pub dc: i32,
    pub heal_bonus: i32,
    /// laufende Boni aus Fähigkeiten
    pub buffs: Vec<Buff>,
    /// Talente und Klassenmerkmale (nur mit Charakterbogen)
    pub talents: Vec<Owned>,
}

/// Verbrauchte Zauberplätze und Fokus bzw. Anwendungen von Gegnern.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
struct Used {
    slots_used: Vec<u8>,
    focus_used: u8,
    uses: Vec<u8>,
    talente: TalentState,
}

pub(crate) fn health_field(state: &Campaign) -> Option<&Field> {
    let bars = || state.system.fields.iter().filter(|f| f.kind == "bar");
    bars().find(|f| ["lp", "hp", "tp", "leben", "health"].iter().any(|k| f.key.to_lowercase().starts_with(k))).or_else(|| bars().next())
}

fn num(v: Option<&Value>) -> Option<i32> {
    v.and_then(|v| v.as_f64().or_else(|| v.as_str().and_then(|s| s.parse().ok()))).map(|n| n.clamp(-1e6, 1e6) as i32)
}

fn block(ch: &Char) -> Option<Monster> {
    serde_json::from_value(ch.extra.get(BLOCK_KEY)?.get("monster")?.clone()).ok()
}

fn has_sheet(ch: &Char) -> bool {
    ch.sheet.starts_with('{')
}

/// Laufende Boni und verbrauchte Fähigkeiten einer Figur.
pub(crate) fn talent_state(ch: &Char) -> TalentState {
    used(ch).talente
}

/// Was einen Angriff über die Waffe hinaus verändert.
#[derive(Debug, Clone, Default)]
pub(crate) struct Swing {
    /// Mehrfachangriffs-Abzug
    pub(crate) penalty: i32,
    pub(crate) w: i32,
    /// zusätzliche Schadensformeln
    pub(crate) damage: Vec<String>,
    /// Schaden in Prozent (0 = 100)
    pub(crate) percent: u32,
    pub(crate) only_helpless: bool,
    /// (Zustand, Stufe) bei einem Treffer
    pub(crate) condition: (String, u8),
}

/// Zustände mit Stufe: im Bogen (Spielstand) bzw. bei Gegnern im Kampfblock.
pub fn conditions(ch: &Char) -> Conditions {
    let v = if has_sheet(ch) {
        serde_json::from_str::<Value>(&ch.sheet).ok().and_then(|s| s.pointer("/play/conditions").cloned())
    } else {
        ch.extra.get(BLOCK_KEY).and_then(|b| b.get("conds")).cloned()
    };
    v.and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default()
}

fn used(ch: &Char) -> Used {
    let v = if has_sheet(ch) {
        serde_json::from_str::<Value>(&ch.sheet).ok().and_then(|s| s.get("play").cloned())
    } else {
        ch.extra.get(BLOCK_KEY).cloned()
    };
    v.and_then(|v| serde_json::from_value(v).ok()).unwrap_or_default()
}

/// Ändert den Spielstand im Bogen bzw. im Kampfblock, ohne Unbekanntes zu verlieren.
pub(crate) fn edit_play(ch: &mut Char, f: impl FnOnce(&mut serde_json::Map<String, Value>)) {
    if has_sheet(ch) {
        let Ok(mut v) = serde_json::from_str::<Value>(&ch.sheet) else { return };
        let Some(root) = v.as_object_mut() else { return };
        let play = root.entry("play").or_insert_with(|| json!({}));
        if let Some(map) = play.as_object_mut() {
            f(map);
            ch.sheet = v.to_string();
        }
    } else {
        let b = ch.extra.entry(BLOCK_KEY).or_insert_with(|| json!({}));
        if let Some(map) = b.as_object_mut() {
            f(map);
        }
    }
}

/// (aktuell, höchstens, vorläufig)
pub fn health(state: &Campaign, cid: &str) -> Option<(i32, i32, i32)> {
    let ch = state.chars.get(cid)?;
    let field = health_field(state);
    let bar = field.and_then(|f| ch.values.get(&f.id)).or_else(|| ch.extra.get(BLOCK_KEY).and_then(|b| b.get("hp")))?;
    let (cur, max) = match bar {
        Value::Object(o) => (num(o.get("cur")), num(o.get("max"))),
        v => (num(Some(v)), field.and_then(|f| f.max).map(|m| m as i32)),
    };
    let max = max.or(cur).unwrap_or(0);
    let temp = num(ch.values.get("vorl")).unwrap_or(0).max(0);
    Some((cur.unwrap_or(max), max, temp))
}

pub(crate) fn set_health(state: &mut Campaign, cid: &str, cur: i32, temp: i32) {
    let field = health_field(state).map(|f| f.id.clone());
    let max = health(state, cid).map_or(cur.max(1), |h| h.1);
    let Some(ch) = state.chars.get_mut(cid) else { return };
    let bar = json!({ "cur": cur, "max": max });
    match field {
        Some(f) => {
            ch.values.insert(f, bar);
        }
        None => edit_play(ch, |p| {
            p.insert("hp".into(), bar);
        }),
    }
    if temp > 0 || ch.values.contains_key("vorl") {
        ch.values.insert("vorl".into(), json!(temp));
    }
}

pub(crate) fn set_conditions(state: &mut Campaign, cid: &str, conds: &Conditions) {
    let Some(ch) = state.chars.get_mut(cid) else { return };
    let old = conditions(ch);
    if old == *conds {
        return;
    }
    let key = if has_sheet(ch) { "conditions" } else { "conds" };
    edit_play(ch, |p| {
        p.insert(key.into(), json!(conds));
    });
    // Symbole auf der Karte nachziehen
    for t in state.scenes.values_mut().flat_map(|s| s.tokens.values_mut()).filter(|t| t.char == cid) {
        for id in old.keys().filter(|k| !conds.contains_key(*k)) {
            t.conds.shift_remove(id);
        }
        for id in conds.keys() {
            t.conds.insert(id.clone(), true);
        }
    }
}

/// Heilt; wer wieder auf den Beinen ist, hört auf zu sterben.
pub(crate) fn mend(state: &mut Campaign, cid: &str, amount: i32) {
    let Some((hp, max, temp)) = health(state, cid) else { return };
    set_health(state, cid, (hp + amount.max(0)).min(max), temp);
    if hp <= 0 && amount > 0 {
        if let Some(mut c) = state.chars.get(cid).map(conditions) {
            if c.shift_remove("sterbend").is_some() {
                *c.entry("verwundet".into()).or_insert(0) += 1;
            }
            c.shift_remove("bewusstlos");
            set_conditions(state, cid, &c);
        }
    }
}

pub(crate) fn base_catalog() -> &'static Catalog {
    static CAT: std::sync::LazyLock<Catalog> = std::sync::LazyLock::new(Catalog::builtin);
    &CAT
}

fn power(cat: &Catalog, spell: Spell, left: Option<u32>) -> Power {
    let effects = spell
        .spec
        .effects
        .iter()
        .filter_map(|e| {
            let k = cat.effects.get(&e.kind)?;
            let formula = match (k.formula.is_empty(), e.strength) {
                (true, _) => String::new(),
                (false, 0) => "(floor((@stufe+1)/2))d4".to_string(),
                (false, s) => fill(&k.formula, u32::from(s), "", ""),
            };
            Some((e.kind.clone(), e.strength, formula, k.save))
        })
        .collect();
    let range = RANGES.iter().find(|r| r.0 == spell.spec.range).map_or(12, |r| r.2);
    Power { spell, effects, range, left }
}

/// Alle Kampfwerte einer Figur: aus dem Charakterbogen, dem Gegnerblock oder notfalls den Tischwerten.
pub fn fighter(state: &Campaign, cid: &str, sheets: &Sheets) -> Option<Fighter> {
    let ch = state.chars.get(cid)?;
    let conds = conditions(ch);
    let spent = used(ch);
    let mut f = Fighter { pc: ch.kind == "pc", conds, ..Fighter::default() };
    if let Some((sheet, cat)) = has_sheet(ch).then(|| sheets(state, ch)).flatten() {
        let s = &sheet.stats;
        f.level = i32::from(sheet.build.level.clamp(1, 20));
        (f.hp, f.hp_max) = (s.hp_max, s.hp_max);
        (f.ac, f.fort, f.reflex, f.will) = (s.ac, s.fortitude.total, s.reflex.total, s.will.total);
        (f.perception, f.speed) = (s.initiative, s.speed);
        (f.spell_attack, f.spell_dc) = (s.spell_attack, s.spell_dc);
        f.resist = s.resistances.clone();
        f.dc = s.class_dc.total.max(s.spell_dc).max(10);
        f.heal_bonus = s.heal_bonus;
        f.talents = owned(&sheet.build, &cat, &sheet.play);
        f.shield = sheet.play.inventory.iter().filter(|i| i.equipped).filter_map(|i| cat.armors.get(&i.id)).filter(|a| a.category == "schild").map(|a| a.ac).max().unwrap_or(0);
        f.attacks = s
            .strikes
            .iter()
            .map(|a| Attack { name: a.name.clone(), bonus: a.attack, damage: a.damage.clone(), dtype: a.damage_type.clone(), range: a.range.max(1), agile: a.agile })
            .collect();
        for spec in sheet.build.spells.iter().take(60) {
            let spell = forge(spec, &cat);
            let left = match spell.rank {
                0 => None,
                r => Some(if s.slots.iter().any(|&n| n > 0) {
                    (r..=10).map(|i| u32::from(s.slots[usize::from(i)].saturating_sub(spent.slots_used.get(usize::from(i)).copied().unwrap_or(0)))).sum()
                } else if r <= max_spell_rank(sheet.build.level) {
                    u32::from(s.focus.max(1).saturating_sub(spent.focus_used))
                } else {
                    0
                }),
            };
            f.powers.push(power(&cat, spell, left));
        }
    } else if let Some(m) = block(ch) {
        f.level = m.level;
        (f.hp, f.hp_max) = (m.hp, m.hp);
        (f.ac, f.fort, f.reflex, f.will) = (m.ac, m.fort, m.reflex, m.will);
        (f.perception, f.speed, f.shield) = (m.perception, m.speed, m.shield);
        (f.spell_attack, f.spell_dc) = (m.spell_attack, m.spell_dc);
        f.resist = m.resist.clone();
        f.dc = m.spell_dc.max(14 + m.level);
        f.attacks = m.attacks.iter().map(|a| Attack { name: a.name.clone(), bonus: a.bonus, damage: a.damage.clone(), dtype: a.dtype.clone(), range: a.range.max(1), agile: a.agile }).collect();
        for (i, s) in m.spells.iter().enumerate() {
            let left = (s.uses > 0).then(|| u32::from(s.uses.saturating_sub(spent.uses.get(i).copied().unwrap_or(0))));
            f.powers.push(power(base_catalog(), forge(&s.spec, base_catalog()), left));
        }
    } else {
        // Figur ohne Bogen: was auf dem Tisch steht, sonst Durchschnitt
        let value = |k: &str, d: i32| num(ch.values.get(k)).unwrap_or(d);
        f.level = value("stufe", 1);
        (f.ac, f.fort, f.reflex, f.will) = (value("rk", value("ac", 14)), value("zaeh", 4), value("reflex", 4), value("wille", 4));
        (f.perception, f.speed) = (value("wahrnehmung", 3), value("tempo", 6));
        f.attacks = vec![Attack { name: "Faust".into(), bonus: 5, damage: "1d4+2".into(), dtype: "Wucht".into(), range: 1, agile: true }];
    }
    if let Some((cur, max, temp)) = health(state, cid) {
        (f.hp, f.hp_max, f.temp) = (cur, max, temp);
    }
    f.buffs = spent.talente.buffs;
    f.buffs.extend(crate::power::buffs(ch));
    f.dc = f.dc.max(10);
    Some(f)
}

impl Fighter {
    pub(crate) fn modifier(&self, target: &str) -> i32 {
        condition_modifier(&self.conds, base_catalog(), target, None) + self.buffed(target)
    }
    /// Summe der laufenden Boni auf ein Ziel.
    pub(crate) fn buffed(&self, target: &str) -> i32 {
        let save = matches!(target, "zaeh" | "reflex" | "wille");
        self.buffs.iter().filter(|b| b.z == target || (b.z == "alles" && (save || matches!(target, "angriff" | "initiative" | "wahrnehmung"))) || (b.z == "wurf" && (save || matches!(target, "angriff" | "initiative"))) || (b.z == "rettung" && save)).map(|b| b.w).sum()
    }
    /// Rüstungsklasse mit Zuständen und gehobenem Schild.
    pub fn armor(&self, shield_up: bool) -> i32 {
        self.ac + self.modifier("rk") + if shield_up { self.shield } else { 0 }
    }
    pub(crate) fn save(&self, kind: &str) -> i32 {
        let base = match kind {
            "zaeh" => self.fort,
            "reflex" => self.reflex,
            _ => self.will,
        };
        base + self.modifier(kind)
    }
    pub fn is_down(&self) -> bool {
        self.hp <= 0 && self.hp_max > 0
    }
}

// ───────────── Rückgängig ─────────────

#[derive(Serialize, Deserialize)]
struct Vitals {
    cid: String,
    hp: Option<(i32, i32)>,
    conds: Conditions,
    used: Used,
}

#[derive(Serialize, Deserialize)]
struct Mark {
    scene: String,
    id: String,
    x: f64,
    y: f64,
    light: f64,
}

#[derive(Serialize, Deserialize)]
struct Step {
    label: String,
    combat: pnp_core::Combat,
    chars: Vec<Vitals>,
    tokens: Vec<Mark>,
    /// Stimmfilter davor: (Person, Filter, Ablauf in ms)
    #[serde(default)]
    voices: Vec<(String, String, Option<i64>)>,
}

fn vitals(state: &Campaign, cid: &str) -> Option<Vitals> {
    let ch = state.chars.get(cid)?;
    Some(Vitals { cid: cid.into(), hp: health(state, cid).map(|h| (h.0, h.2)), conds: conditions(ch), used: used(ch) })
}

/// Beschriftungen der rücknehmbaren Schritte, neueste zuletzt (nur beim Gastgeber gefüllt).
pub fn undo_labels(state: &Campaign) -> Vec<String> {
    state.extra.get(UNDO_KEY).and_then(Value::as_array).map(|a| a.iter().filter_map(|s| Some(s.get("label")?.as_str()?.to_string())).collect()).unwrap_or_default()
}

pub(crate) fn remember(state: &mut Campaign, before: &Campaign, label: &str) {
    let chars: Vec<Vitals> = before.chars.keys().filter(|id| before.chars.get(*id) != state.chars.get(*id)).filter_map(|id| vitals(before, id)).collect();
    let mut tokens = Vec::new();
    for (sid, scene) in &before.scenes {
        for (id, t) in &scene.tokens {
            if state.scenes.get(sid).and_then(|s| s.tokens.get(id)).is_some_and(|n| (n.x, n.y, n.light) != (t.x, t.y, t.light)) {
                tokens.push(Mark { scene: sid.clone(), id: id.clone(), x: t.x, y: t.y, light: t.light });
            }
        }
    }
    let voices = before
        .voice_fx
        .keys()
        .chain(state.voice_fx.keys().filter(|k| !before.voice_fx.contains_key(*k)))
        .filter(|k| (before.voice_fx.get(*k), pnp_core::voice_until(before, k)) != (state.voice_fx.get(*k), pnp_core::voice_until(state, k)))
        .map(|k| (k.clone(), before.voice_fx.get(k).cloned().unwrap_or_default(), pnp_core::voice_until(before, k)))
        .collect();
    let step = Step { label: label.chars().take(120).collect(), combat: before.combat.clone(), chars, tokens, voices };
    let list = state.extra.entry(UNDO_KEY).or_insert_with(|| json!([]));
    if let (Some(list), Ok(v)) = (list.as_array_mut(), serde_json::to_value(step)) {
        list.push(v);
        let n = list.len();
        list.drain(..n.saturating_sub(UNDO_MAX));
    }
}

fn undo(state: &mut Campaign) -> R<String> {
    let step = state.extra.get_mut(UNDO_KEY).and_then(Value::as_array_mut).and_then(Vec::pop);
    let step: Step = step.and_then(|v| serde_json::from_value(v).ok()).ok_or("Es gibt nichts zurückzunehmen.")?;
    state.combat = step.combat;
    for v in step.chars {
        if let Some((hp, temp)) = v.hp {
            set_health(state, &v.cid, hp, temp);
        }
        set_conditions(state, &v.cid, &v.conds);
        if let Some(ch) = state.chars.get_mut(&v.cid) {
            if used(ch) != v.used {
                edit_play(ch, |p| {
                    p.insert("slots_used".into(), json!(v.used.slots_used));
                    p.insert("focus_used".into(), json!(v.used.focus_used));
                    p.insert("uses".into(), json!(v.used.uses));
                    p.insert("talente".into(), json!(v.used.talente));
                });
            }
        }
    }
    for m in step.tokens {
        if let Some(t) = state.scenes.get_mut(&m.scene).and_then(|s| s.tokens.get_mut(&m.id)) {
            (t.x, t.y, t.light) = (m.x, m.y, m.light);
        }
    }
    for (pid, fx, until) in step.voices {
        // `jetzt + 1 s` ergibt genau den alten Ablauf
        pnp_core::set_voice_fx(state, &pid, &fx, u32::from(until.is_some()), until.map_or(0, |t| t - 1000));
    }
    Ok(step.label)
}

// ───────────── Gegner ─────────────

/// Mitgelieferte und selbst angelegte Gegner.
pub fn bestiary(state: &Campaign) -> Vec<Monster> {
    let own = state.extra.get(MONSTER_KEY).and_then(Value::as_object);
    let mut list: Vec<Monster> = own.into_iter().flatten().filter_map(|(_, v)| serde_json::from_value(v.clone()).ok()).collect();
    list.extend(monsters::builtin().iter().cloned());
    list
}

pub fn is_own_monster(state: &Campaign, id: &str) -> bool {
    state.extra.get(MONSTER_KEY).is_some_and(|m| m.get(id).is_some())
}

// ───────────── Ausführung ─────────────

/// Gehört die Aktion hierher (statt nur zu pnp-core)?
pub fn handles(kind: &str) -> bool {
    ["fight.", "probe.", "talent.", "shop.", "wish."].iter().any(|p| kind.starts_with(p)) || matches!(kind, "combat.start" | "combat.next" | "combat.prev" | "combat.add" | "combat.end" | "turn.end" | "init.roll")
}

pub(crate) struct Run<'a, 'e, 's> {
    pub(crate) state: Campaign,
    pub(crate) actor: &'a Actor,
    pub(crate) env: &'a mut Env<'e>,
    pub(crate) sheets: &'a Sheets<'s>,
    pub(crate) events: Vec<Event>,
    pub(crate) result: Option<Value>,
}

/// Wie `pnp_core::apply_json`, mit den Kampfaktionen.
pub fn apply(state: &mut Campaign, action: &Value, actor: &Actor, env: &mut Env, sheets: &Sheets) -> R<Applied> {
    let kind = action.get("type").and_then(Value::as_str).unwrap_or("");
    let applied = if kind == "item.use" { crate::power::use_item(state, action, actor, env, sheets)? } else { run_action(state, action, actor, env, sheets)? };
    // Angelegtes und Getragenes wirkt, sobald es bei der Figur ist
    if applied.changed && crate::power::watching(state) {
        crate::power::sync(state, env, sheets);
    }
    Ok(applied)
}

fn run_action(state: &mut Campaign, action: &Value, actor: &Actor, env: &mut Env, sheets: &Sheets) -> R<Applied> {
    let kind = action.get("type").and_then(Value::as_str).unwrap_or("");
    if kind == "token.move" {
        // Heldenfiguren können dabei in eine Falle treten
        return crate::trap::walk(state, action, actor, env, sheets);
    }
    if !handles(kind) {
        // Spieler-Änderungen an Figuren werden gegen die Regeln geprüft
        return crate::guard::apply(state, action, actor, env);
    }
    if let Actor::Player(p) = actor {
        if p == "gm" || !state.players.contains_key(p) {
            return fail("Du gehörst nicht zu diesem Tisch.");
        }
    }
    let mut run = Run { state: state.clone(), actor, env, sheets, events: Vec::new(), result: None };
    if kind.starts_with("fight.") {
        run.fight(kind, action)?;
    } else if kind.starts_with("probe.") {
        run.probe(kind, action)?;
    } else if kind.starts_with("shop.") {
        run.shop(kind, action)?;
    } else if kind.starts_with("wish.") {
        run.wish(kind, action)?;
    } else if kind == "talent.use" {
        run.talent(action)?;
    } else {
        run.turns(kind, action)?;
    }
    let changed = run.state != *state;
    if changed {
        run.state.updated = run.env.now;
        *state = run.state;
    }
    Ok(Applied { events: run.events, result: run.result, changed })
}

fn text<'v>(a: &'v Value, key: &str) -> &'v str {
    a.get(key).and_then(Value::as_str).unwrap_or("")
}

fn index(a: &Value, key: &str) -> usize {
    a.get(key).and_then(Value::as_u64).map_or(usize::MAX, |n| n as usize)
}

fn point(a: &Value) -> Option<(f64, f64)> {
    let p = a.get("point")?.as_array()?;
    let (x, y) = (p.first()?.as_f64()?, p.get(1)?.as_f64()?);
    (x.is_finite() && y.is_finite()).then_some((x.clamp(-500.0, 5000.0), y.clamp(-500.0, 5000.0)))
}

#[derive(Clone)]
pub(crate) struct Spot {
    pub(crate) token: String,
    pub(crate) cid: String,
    pub(crate) x: f64,
    pub(crate) y: f64,
    pub(crate) size: f64,
    pub(crate) hidden: bool,
    pub(crate) name: String,
}

pub(crate) fn spot(t: &Token, state: &Campaign) -> Spot {
    let name = if t.name.is_empty() { state.chars.get(&t.char).map_or_else(|| "Ziel".into(), |c| c.name.clone()) } else { t.name.clone() };
    Spot { token: t.id.clone(), cid: t.char.clone(), x: t.x, y: t.y, size: t.size, hidden: t.hidden, name }
}

struct Outcome {
    hits: Vec<FxHit>,
    lines: Vec<String>,
    /// Betroffene, die nur die Spielleitung sehen darf
    unseen: Vec<String>,
}

impl Run<'_, '_, '_> {
    pub(crate) fn gm(&self) -> R {
        if self.actor.is_gm() { Ok(()) } else { fail("Das darf nur die Spielleitung.") }
    }

    pub(crate) fn d20(&mut self) -> u8 {
        (((self.env.rng)() * 20.0).floor() as u8).min(19) + 1
    }

    pub(crate) fn fighter(&self, cid: &str) -> R<Fighter> {
        fighter(&self.state, cid, self.sheets).ok_or_else(|| "Diese Figur gibt es nicht.".into())
    }

    pub(crate) fn roll(&mut self, formula: &str, level: i32) -> R<RollResult> {
        dice::roll(formula, &mut |n| if n == "stufe" { f64::from(level) } else { 0.0 }, &mut *self.env.rng).map_err(|e| e.0)
    }

    pub(crate) fn entry(&self, cid: &str) -> Option<&Combatant> {
        self.state.combat.list.values().find(|e| !e.char.is_empty() && e.char == cid)
    }

    pub(crate) fn name(&self, cid: &str) -> String {
        self.entry(cid).map(|e| e.name.clone()).or_else(|| self.state.chars.get(cid).map(|c| c.name.clone())).unwrap_or_else(|| "Unbekannt".into())
    }

    pub(crate) fn sys(&mut self, text: String, hidden: bool) {
        pnp_core::add_log(&mut self.state, LogEntry { kind: "sys".into(), text, hidden, ..LogEntry::default() }, self.env.now);
    }

    fn log_roll(&mut self, cid: &str, text: String, roll: RollResult, hidden: bool) {
        let color = self.state.chars.get(cid).map_or_else(String::new, |c| c.color.clone());
        let from = self.actor.key().to_string();
        let announce = roll.formula.starts_with("1d20");
        let e = LogEntry { kind: "roll".into(), from: from.clone(), name: self.name(cid), color, as_char: cid.into(), text, hidden, roll: Some(roll), ..LogEntry::default() };
        let (id, _) = pnp_core::add_log(&mut self.state, e, self.env.now);
        // Nur der W20 rollt über den Tisch; große Schadenshaufen würden den Zaubereffekt verdecken.
        if announce {
            let to = if hidden { if self.actor.is_gm() { "gm".into() } else { from.clone() } } else { "all".into() };
            self.events.push(Event { to, kind: EventKind::Roll { id, from } });
        }
    }

    /// Darf der Handelnde diese Figur jetzt für `cost` Aktionen benutzen? Bucht die Kosten.
    pub(crate) fn pay(&mut self, cid: &str, cost: &str) -> R {
        if !pnp_core::can_control(&self.state, self.actor, cid) {
            return fail("Diese Figur gehört dir nicht.");
        }
        let gm = self.actor.is_gm();
        let f = self.fighter(cid)?;
        if !gm && (f.is_down() || f.conds.contains_key("bewusstlos")) {
            return fail("Du liegst am Boden.");
        }
        if !self.state.combat.on {
            return Ok(());
        }
        if cost == "ritual" {
            return if gm { Ok(()) } else { fail("Rituale brauchen Ruhe – nicht mitten im Kampf.") };
        }
        let turn_id = self.state.combat.turn.clone();
        let Some(e) = self.state.combat.list.values_mut().find(|e| e.char == cid) else {
            return if gm { Ok(()) } else { fail("Du bist nicht im Kampf. Würfle erst Initiative.") };
        };
        if !gm && cost != "R" && cost != "F" && e.id != turn_id {
            return fail("Du bist gerade nicht am Zug.");
        }
        let mut t = Turn { actions: e.actions, reaction: e.reaction, attacks: e.attacks };
        match t.spend(cost) {
            Ok(()) => (e.actions, e.reaction) = (t.actions, t.reaction),
            // die Spielleitung darf alles, die Anzeige bleibt bei null
            Err(err) if !gm => return Err(err),
            Err(_) => (e.actions, e.reaction) = (0, e.reaction && cost != "R"),
        }
        Ok(())
    }

    /// Figur des Handelnden auf der Karte.
    pub(crate) fn origin(&self, scene: &str, cid: &str) -> Option<Spot> {
        let sc = self.state.scenes.get(scene)?;
        let linked = self.entry(cid).and_then(|e| sc.tokens.get(&e.token));
        linked.or_else(|| sc.tokens.values().find(|t| t.char == cid)).map(|t| spot(t, &self.state))
    }

    /// Ein gewähltes Ziel; Spieler nur, was sie selbst sehen.
    pub(crate) fn target(&self, scene: &str, token: &str) -> R<Spot> {
        let gone = "Dieses Ziel gibt es nicht.";
        if let Actor::Player(p) = self.actor {
            let view = view_for(&self.state, p);
            if !view.scenes.get(scene).is_some_and(|s| s.tokens.contains_key(token)) {
                return fail(gone);
            }
        }
        let t = self.state.scenes.get(scene).and_then(|s| s.tokens.get(token)).ok_or(gone)?;
        if t.char.is_empty() || !self.state.chars.contains_key(&t.char) {
            return fail("Das kann man nicht treffen (ohne Figur).");
        }
        Ok(spot(t, &self.state))
    }

    /// Schaden verteilen: Widerstand, vorläufige Punkte, Lebenspunkte, Umfallen.
    pub(crate) fn damage(&mut self, cid: &str, amount: i32, dtype: &str, crit: bool) -> R<i32> {
        let f = self.fighter(cid)?;
        let resist = f.resist.iter().filter(|r| r.0.eq_ignore_ascii_case(dtype)).map(|r| *r.1).max().unwrap_or(0);
        // Korrekturen der Spielleitung (ohne Art) gehen an Fähigkeiten vorbei
        let resist = resist + if dtype.is_empty() { 0 } else { f.buffed("resist") };
        let amount = (amount - resist).max(0);
        if !dtype.is_empty() {
            self.drop_buffs(cid, |b| b.z == "resist" && b.bis == "wurf");
        }
        if amount == 0 {
            return Ok(0);
        }
        let Some((hp, _, temp)) = health(&self.state, cid) else { return Ok(amount) };
        let soak = temp.min(amount);
        let left = amount - soak;
        let after = (hp - left).max(0);
        set_health(&mut self.state, cid, after, temp - soak);
        if after == 0 && left > 0 {
            let mut c = f.conds.clone();
            if f.pc {
                knock_out(&mut c, crit);
                c.insert("liegend".into(), 1);
            } else {
                c.insert("bewusstlos".into(), 1);
                c.insert("liegend".into(), 1);
            }
            set_conditions(&mut self.state, cid, &c);
            self.trigger(cid, "null", None)?;
        }
        Ok(amount)
    }

    pub(crate) fn heal(&mut self, cid: &str, amount: i32) {
        mend(&mut self.state, cid, amount);
    }

    pub(crate) fn add_condition(&mut self, cid: &str, id: &str, stage: u8) {
        let Some(mut c) = self.state.chars.get(cid).map(conditions) else { return };
        let v = c.entry(id.into()).or_insert(0);
        *v = (*v).max(stage.clamp(1, 10));
        set_conditions(&mut self.state, cid, &c);
    }

    #[allow(clippy::too_many_arguments)]
    fn fx(&mut self, scene: &str, style: (&str, &str, &str), from: (f64, f64), to: (f64, f64), size: f64, hits: Vec<FxHit>, secret: bool) {
        let (element, form, color) = style;
        let kind = EventKind::Fx { scene: scene.into(), element: element.into(), form: form.into(), color: color.into(), from: [from.0, from.1], to: [to.0, to.1], size, hits };
        self.events.push(Event { to: if secret { "gm".into() } else { "all".into() }, kind });
    }

    /// Ein Punkt, den Spieler sehen dürfen?
    fn lit(&self, scene: &str, p: (f64, f64)) -> bool {
        self.state.scenes.get(scene).is_none_or(|s| s.fog.mode == "off" || pnp_core::vision::cell(&s.fog.rows, p.0.floor() as i64, p.1.floor() as i64) == Some('1'))
    }

    #[allow(clippy::too_many_arguments)]
    /// Was davon alle sehen dürfen: verdeckte Ziele fallen weg, ein unsichtbarer Ursprung wandert ans Ziel.
    pub(crate) fn show_fx(&mut self, scene: &str, style: (&str, &str, &str), mut from: (f64, f64), to: (f64, f64), size: f64, hits: Vec<(FxHit, bool)>, from_hidden: bool) {
        let visible: Vec<FxHit> = hits.iter().filter(|(h, hidden)| !hidden && self.lit(scene, (h.x, h.y))).map(|h| h.0.clone()).collect();
        let all: Vec<FxHit> = hits.into_iter().map(|h| h.0).collect();
        let secret = from_hidden && visible.is_empty();
        if from_hidden || !self.lit(scene, from) {
            from = to;
        }
        if secret || (visible.len() == all.len() && self.lit(scene, to)) {
            self.fx(scene, style, from, to, size, all, secret);
            return;
        }
        // Gastgeber sieht alles, die anderen nur das Sichtbare
        let kind = |hits| EventKind::Fx { scene: scene.into(), element: style.0.into(), form: style.1.into(), color: style.2.into(), from: [from.0, from.1], to: [to.0, to.1], size, hits };
        let players: Vec<String> = self.state.players.keys().filter(|p| *p != "gm").cloned().collect();
        self.events.push(Event { to: "gm".into(), kind: kind(all) });
        if self.lit(scene, to) || !visible.is_empty() {
            self.events.extend(players.into_iter().map(|to| Event { to, kind: kind(visible.clone()) }));
        }
    }

    fn strike(&mut self, a: &Value) -> R {
        let (cid, scene) = (text(a, "who").to_string(), text(a, "scene").to_string());
        if !pnp_core::can_control(&self.state, self.actor, &cid) {
            return fail("Diese Figur gehört dir nicht.");
        }
        let f = self.fighter(&cid)?;
        let attack = f.attacks.get(index(a, "attack")).cloned().ok_or("Diesen Angriff gibt es nicht.")?;
        let target = self.target(&scene, text(a, "target"))?;
        let from = self.origin(&scene, &cid);
        if !self.actor.is_gm() {
            let from = from.as_ref().ok_or("Deine Figur steht nicht auf dieser Karte.")?;
            if from.token == target.token {
                return fail("Du kannst dich nicht selbst angreifen.");
            }
            if !in_range(distance((from.x, from.y, from.size), (target.x, target.y, target.size)), attack.range) {
                return fail("Das Ziel ist zu weit weg.");
            }
        }
        let reaction = a.get("reaction").and_then(Value::as_bool).unwrap_or(false);
        let attacks = self.entry(&cid).map_or(0, |e| e.attacks);
        self.pay(&cid, if reaction { "R" } else { "1" })?;
        let penalty = if reaction || !self.state.combat.on { 0 } else { multiple_attack_penalty(attacks, attack.agile) };
        if !reaction {
            if let Some(e) = self.state.combat.list.values_mut().find(|e| e.char == cid) {
                e.attacks = e.attacks.saturating_add(1);
            }
        }
        self.swing(&cid, &f, &attack, &scene, &target, &Swing { penalty, ..Swing::default() })
    }

    /// Ein Angriffswurf samt Schaden, mit allem, was Talente und laufende Boni beitragen.
    pub(crate) fn swing(&mut self, cid: &str, f: &Fighter, attack: &Attack, scene: &str, target: &Spot, with: &Swing) -> R {
        let from = self.origin(scene, cid);
        let defender = self.fighter(&target.cid)?;
        let helpless = ["liegend", "ueberrumpelt", "gepackt", "gefesselt", "bewusstlos", "verwirrt", "fasziniert", "geblendet"].iter().any(|c| defender.conds.contains_key(*c))
            || ["unsichtbar", "verborgen"].iter().any(|c| f.conds.contains_key(*c));
        let marked: Vec<&Buff> = defender.buffs.iter().filter(|b| b.z == "markiert" && b.von == cid).collect();
        let mut bonus = attack.bonus + with.penalty + with.w + f.modifier("angriff") + marked.iter().map(|b| b.w).sum::<i32>();
        let mut extra: Vec<String> = with.damage.clone();
        for o in &f.talents {
            for w in &o.wirkungen {
                let Wirkung::Angriff { w, schaden, wenn } = w else { continue };
                let applies = match wenn.as_str() {
                    "wehrlos" => helpless,
                    "fern" => attack.range > 1,
                    "angeschlagen" => defender.hp < defender.hp_max,
                    "zorn" => f.buffs.iter().any(|b| b.z == "zorn"),
                    "markiert" => !marked.is_empty(),
                    _ => true,
                };
                if applies {
                    bonus += w;
                    if !schaden.is_empty() {
                        extra.push(schaden.clone());
                    }
                }
            }
        }
        extra.extend(f.buffs.iter().filter(|b| b.z == "schaden" && !b.wuerfel.is_empty()).map(|b| b.wuerfel.clone()));
        let shield = self.entry(&target.cid).is_some_and(|e| e.shield);
        let d = self.d20();
        let total = i32::from(d) + bonus;
        let deg = degree(d, total, defender.armor(shield));
        let mut roll = self.roll(&format!("0{bonus:+}"), f.level)?;
        roll.formula = format!("1d20{bonus:+}");
        roll.total = f64::from(total);
        roll.groups = d20_group(d);
        roll.crit = match deg {
            Degree::KritErfolg => Some("hit".into()),
            Degree::KritFehlschlag => Some("miss".into()),
            _ => None,
        };
        roll.ok = Some(deg >= Degree::Erfolg);
        self.drop_buffs(cid, |b| b.z == "wurf" || (b.z == "angriff" && b.bis == "wurf"));
        self.drop_buffs(&target.cid, |b| b.z == "rk" && b.bis == "wurf");
        let mut amount = 0;
        if deg >= Degree::Erfolg {
            let mut dmg = self.roll(&attack.damage, f.level)?.total as i32 + f.modifier("schaden");
            for formula in &extra {
                dmg += self.roll(formula, f.level)?.total as i32;
            }
            let percent = if with.percent > 0 && (!with.only_helpless || helpless) { with.percent } else { 100 };
            let dmg = scaled(dmg.max(1), percent);
            amount = self.damage(&target.cid, scaled(dmg, if deg == Degree::KritErfolg { 200 } else { 100 }), &attack.dtype, deg == Degree::KritErfolg)?;
            self.drop_buffs(cid, |b| b.z == "schaden" && b.bis == "wurf");
            if !with.condition.0.is_empty() {
                self.add_condition(&target.cid, &with.condition.0, with.condition.1.max(1));
            }
        }
        let verdict = match deg {
            Degree::KritErfolg => format!("kritischer Treffer, {amount} Schaden"),
            Degree::Erfolg => format!("Treffer, {amount} Schaden"),
            Degree::Fehlschlag => "daneben".into(),
            Degree::KritFehlschlag => "kläglich daneben".into(),
        };
        let down = if amount > 0 && self.fighter(&target.cid)?.is_down() { " – am Boden!" } else { "" };
        let line = format!("{} » {}: {verdict}{down}", attack.name, target.name);
        let from_hidden = from.as_ref().is_some_and(|s| s.hidden);
        self.publish(cid, &line, roll, from_hidden || target.hidden);
        let at = (target.x, target.y);
        let start = from.map_or(at, |s| (s.x, s.y));
        let hit = if deg >= Degree::Erfolg {
            FxHit { x: at.0, y: at.1, text: format!("−{amount}{}", if deg == Degree::KritErfolg { "!" } else { "" }), kind: "dmg".into() }
        } else {
            FxHit { x: at.0, y: at.1, text: "daneben".into(), kind: "miss".into() }
        };
        let form = if attack.range > 1 { "schuss" } else { "hieb" };
        self.show_fx(scene, ("waffe", form, "#f2e6c4"), start, at, 1.0, vec![(hit, target.hidden)], from_hidden);
        if deg >= Degree::Erfolg {
            // Dornen stechen zurück, getroffene Talente lösen aus
            let thorns = defender.buffed("dornen");
            if thorns > 0 && attack.range <= 1 {
                self.damage(cid, thorns, "Stich", false)?;
            }
            self.trigger(&target.cid, "getroffen", Some((scene, cid)))?;
            if deg == Degree::KritErfolg {
                self.trigger(cid, "krit", Some((scene, &target.cid)))?;
            }
        }
        Ok(())
    }

    /// Wurf der handelnden Figur ins Protokoll; Geheimes bleibt geheim, verdeckte SL-Würfe zeigen nur das Ergebnis.
    fn publish(&mut self, cid: &str, line: &str, roll: RollResult, secret: bool) {
        let gm_secret = self.actor.is_gm() && self.state.settings.gm_rolls_hidden && self.state.chars.get(cid).is_some_and(|c| c.kind != "pc");
        self.log_roll(cid, line.to_string(), roll, secret || gm_secret);
        if gm_secret && !secret {
            self.sys(format!("{}: {line}", self.name(cid)), false);
        }
    }

    fn cast(&mut self, a: &Value) -> R {
        let (cid, scene) = (text(a, "who").to_string(), text(a, "scene").to_string());
        if !pnp_core::can_control(&self.state, self.actor, &cid) {
            return fail("Diese Figur gehört dir nicht.");
        }
        let gm = self.actor.is_gm();
        let f = self.fighter(&cid)?;
        let i = index(a, "spell");
        let mut p = f.powers.get(i).cloned().ok_or("Diesen Zauber kennt die Figur nicht.")?;
        if f.buffs.iter().any(|b| b.z == "zauberweite") {
            p.range = p.range.saturating_mul(2);
        }
        if f.buffs.iter().any(|b| b.z == "zauberflaeche") {
            p.spell.spec.area = p.spell.spec.area.saturating_add(1);
        }
        let spec = p.spell.spec.clone();
        if !gm && p.spell.overloaded {
            return fail("Dieser Zauber sprengt jede Grenze – nur die Spielleitung kann ihn wirken.");
        }
        if !gm && p.left == Some(0) {
            return fail("Dafür hast du keine Zauberkraft mehr. Ruhe dich aus.");
        }
        let form = spec.form.as_str();
        let area = area_of(form, spec.area);
        let from = self.origin(&scene, &cid);
        let chosen = text(a, "target");
        let target = if form == "selbst" || (form == "aura" && chosen.is_empty()) {
            from.clone()
        } else if chosen.is_empty() {
            None
        } else {
            Some(self.target(&scene, chosen)?)
        };
        let aim = match (&target, point(a)) {
            (_, Some(pt)) if area != Area::None => pt,
            (Some(t), _) => (t.x, t.y),
            (None, Some(pt)) => pt,
            (None, None) => from.as_ref().map(|s| (s.x, s.y)).ok_or("Wähle ein Ziel auf der Karte.")?,
        };
        let needs_target = area == Area::None && !matches!(form, "beschwoerung") && !p.effects.iter().any(|e| e.0 == "teleport");
        if needs_target && target.is_none() {
            return fail("Wähle eine Figur als Ziel.");
        }
        if !gm {
            let me = from.as_ref().ok_or("Deine Figur steht nicht auf dieser Karte.")?;
            let to = target.as_ref().filter(|_| area == Area::None).map_or((aim.0, aim.1, 1.0), |t| (t.x, t.y, t.size));
            let reach = match area {
                Area::Cone(_) | Area::Line(_) | Area::Aura(_) => u16::MAX,
                _ if form == "beruehrung" => 1,
                _ => p.range,
            };
            if !in_range(distance((me.x, me.y, me.size), to), reach) {
                return fail("Das ist außerhalb der Reichweite.");
            }
        }
        self.pay(&cid, &spec.actions)?;
        self.spend_power(&cid, i, &p)?;
        let origin = from.as_ref().map_or(aim, |s| (s.x, s.y));
        let friendly = |s: &Campaign, other: &str| {
            let pc = |id: &str| s.chars.get(id).is_some_and(|c| c.kind == "pc");
            pc(&cid) == pc(other)
        };
        let hostile_spell = p.effects.iter().any(|e| e.3);
        // Betroffene
        let mut spots: Vec<Spot> = Vec::new();
        if let Some(sc) = self.state.scenes.get(&scene) {
            let creatures = || sc.tokens.values().filter(|t| t.layer != "prop" && self.state.chars.contains_key(&t.char));
            if area != Area::None {
                for t in creatures() {
                    let own = from.as_ref().is_some_and(|s| s.token == t.id);
                    let skip_self = own && hostile_spell && matches!(area, Area::Aura(_) | Area::Cone(_) | Area::Line(_));
                    if !skip_self && area_hits(area, origin, aim, (t.x, t.y)) && (hostile_spell || friendly(&self.state, &t.char)) {
                        spots.push(spot(t, &self.state));
                    }
                }
            } else if let Some(t) = &target {
                spots.push(t.clone());
                if form == "kette" {
                    let mut near: Vec<(f64, Spot)> = creatures()
                        .filter(|o| o.id != t.token && from.as_ref().is_none_or(|s| s.token != o.id) && friendly(&self.state, &o.char) == friendly(&self.state, &t.cid))
                        .map(|o| ((o.x - t.x).hypot(o.y - t.y), spot(o, &self.state)))
                        .filter(|o| o.0 <= 4.5)
                        .collect();
                    near.sort_by(|a, b| a.0.total_cmp(&b.0).then_with(|| a.1.token.cmp(&b.1.token)));
                    spots.extend(near.into_iter().take(2).map(|o| o.1));
                }
            }
        }
        let (out, roll) = self.resolve(&cid, &f, &p, &scene, &spots, origin, aim)?;
        let from_hidden = from.as_ref().is_some_and(|s| s.hidden);
        let mut line = p.spell.name.clone();
        if !out.lines.is_empty() {
            line = format!("{line} » {}", out.lines.join(" · "));
        }
        let open: Vec<&str> = p.effects.iter().filter(|e| !MECHANIC.contains(&e.0.as_str())).filter_map(|e| base_catalog().effects.get(&e.0)).map(|e| e.name.as_str()).collect();
        if !open.is_empty() {
            line = format!("{line} ({}: die Spielleitung entscheidet)", open.join(", "));
        }
        match roll {
            Some(r) => self.publish(&cid, &line, r, from_hidden),
            None => self.sys(format!("{}: {line}", self.name(&cid)), from_hidden),
        }
        if !out.unseen.is_empty() {
            self.sys(format!("Verdeckt getroffen – {}", out.unseen.join(" · ")), true);
        }
        let hits = out.hits.into_iter().map(|h| {
            let hidden = spots.iter().any(|s| s.hidden && s.x == h.x && s.y == h.y);
            (h, hidden)
        });
        let size = match area {
            Area::Burst(r) | Area::Aura(r) | Area::Cone(r) | Area::Line(r) | Area::Wall(r) => r,
            Area::None => 1.0,
        };
        let hits: Vec<(FxHit, bool)> = hits.collect();
        self.show_fx(&scene, (&spec.element, form, &p.spell.color), origin, aim, size, hits, from_hidden);
        Ok(())
    }

    fn spend_power(&mut self, cid: &str, i: usize, p: &Power) -> R {
        if p.left.is_none() || p.left == Some(0) {
            return Ok(());
        }
        let Some(ch) = self.state.chars.get(cid) else { return Ok(()) };
        let mut u = used(ch);
        if has_sheet(ch) {
            let (sheet, _) = (self.sheets)(&self.state, ch).ok_or("Der Bogen ist nicht lesbar.")?;
            let slots = sheet.stats.slots;
            if slots.iter().any(|&n| n > 0) {
                u.slots_used.resize(11, 0);
                if let Some(r) = (usize::from(p.spell.rank)..11).find(|&r| u.slots_used[r] < slots[r]) {
                    u.slots_used[r] += 1;
                }
            } else {
                u.focus_used = u.focus_used.saturating_add(1);
            }
        } else {
            u.uses.resize(u.uses.len().max(i + 1), 0);
            u.uses[i] = u.uses[i].saturating_add(1);
        }
        let sheet = has_sheet(ch);
        if let Some(ch) = self.state.chars.get_mut(cid) {
            edit_play(ch, |m| {
                if sheet {
                    m.insert("slots_used".into(), json!(u.slots_used));
                    m.insert("focus_used".into(), json!(u.focus_used));
                } else {
                    m.insert("uses".into(), json!(u.uses));
                }
            });
        }
        Ok(())
    }

    /// Wirkungen auf alle Betroffenen; liefert auch den Wurf, der angezeigt wird.
    #[allow(clippy::too_many_arguments)]
    fn resolve(&mut self, cid: &str, f: &Fighter, p: &Power, scene: &str, spots: &[Spot], origin: (f64, f64), aim: (f64, f64)) -> R<(Outcome, Option<RollResult>)> {
        let spec = &p.spell.spec;
        let element = base_catalog().elements.get(&spec.element).map_or("Kraft", |e| e.name.as_str()).to_string();
        let mut rolls = Vec::new();
        for (kind, _, formula, _) in &p.effects {
            let r = if formula.is_empty() { None } else { Some(self.roll(formula, f.level)?) };
            rolls.push((kind.clone(), r));
        }
        let show = rolls.iter().find_map(|r| r.1.clone());
        let mut attack_roll = None;
        let mut out = Outcome { hits: Vec::new(), lines: Vec::new(), unseen: Vec::new() };
        let mut moves: IndexMap<String, [f64; 2]> = IndexMap::new();
        for s in spots {
            let t = self.fighter(&s.cid)?;
            let hostile = p.effects.iter().any(|e| e.3);
            // Prozent des Schadens und ob Zustände greifen (+1 Stufe beim kritischen Ergebnis)
            let (mut percent, mut cond, mut note) = (100, Some(0u8), String::new());
            if hostile && spec.save == "angriff" {
                let shield = self.entry(&s.cid).is_some_and(|e| e.shield);
                let bonus = f.spell_attack + f.modifier("angriff");
                let d = self.d20();
                let deg = degree(d, i32::from(d) + bonus, t.armor(shield));
                (percent, cond, note) = match deg {
                    Degree::KritErfolg => (200, Some(1), "kritisch getroffen".into()),
                    Degree::Erfolg => (100, Some(0), "getroffen".into()),
                    _ => (0, None, "daneben".into()),
                };
                let mut roll = self.roll(&format!("0{bonus:+}"), f.level)?;
                (roll.formula, roll.total, roll.groups) = (format!("1d20{bonus:+}"), f64::from(i32::from(d) + bonus), d20_group(d));
                roll.ok = Some(deg >= Degree::Erfolg);
                roll.crit = (deg == Degree::KritErfolg).then(|| "hit".into()).or((deg == Degree::KritFehlschlag).then(|| "miss".into()));
                attack_roll = Some(roll);
            } else if hostile && matches!(spec.save.as_str(), "zaeh" | "reflex" | "wille") {
                let d = self.d20();
                let total = i32::from(d) + t.save(&spec.save);
                let deg = degree(d, total, f.spell_dc.max(10));
                percent = deg.save_damage_percent();
                cond = match deg {
                    Degree::KritFehlschlag => Some(1),
                    Degree::Fehlschlag => Some(0),
                    _ => None,
                };
                let name = match spec.save.as_str() {
                    "zaeh" => "Zähigkeit",
                    "reflex" => "Reflex",
                    _ => "Wille",
                };
                note = format!("{name} {total}: {}", deg.name());
            }
            let mut done = Vec::new();
            let mut hit = |text: String, kind: &str| out.hits.push(FxHit { x: s.x, y: s.y, text, kind: kind.into() });
            for (i, (kind, strength, _, save)) in p.effects.iter().enumerate() {
                let value = rolls[i].1.as_ref().map_or(0, |r| r.total as i32);
                let v = 1 + strength.saturating_sub(1) / 3;
                // Freundliche Wirkungen gelingen immer
                let (percent, cond) = if *save { (percent, cond) } else { (100, Some(0)) };
                match (kind.as_str(), cond) {
                    ("schaden", _) => {
                        let mut value = value + f.buffed("schaden");
                        for b in f.buffs.iter().filter(|b| b.z == "schaden" && b.bis == "wurf" && !b.wuerfel.is_empty()) {
                            value += self.roll(&b.wuerfel, f.level)?.total as i32;
                        }
                        let dealt = self.damage(&s.cid, scaled(value, percent), &element, percent == 200)?;
                        if percent > 0 {
                            hit(format!("−{dealt}"), "dmg");
                            done.push(format!("{dealt} Schaden"));
                        }
                    }
                    ("heilung", _) => {
                        let value = value + f.heal_bonus;
                        self.heal(&s.cid, value);
                        hit(format!("+{value}"), "heal");
                        done.push(format!("+{value} LP"));
                    }
                    ("schutz", _) => {
                        if let Some((hp, _, temp)) = health(&self.state, &s.cid) {
                            set_health(&mut self.state, &s.cid, hp, temp.max(value));
                            hit(format!("Schutz {value}"), "heal");
                            done.push(format!("{value} Schutz"));
                        }
                    }
                    ("licht", _) => {
                        if let Some(tok) = self.state.scenes.get_mut(scene).and_then(|sc| sc.tokens.get_mut(&s.token)) {
                            tok.light = f64::from((*strength).clamp(1, 10) * 4);
                            done.push("leuchtet".into());
                        }
                    }
                    (_, None) => {}
                    ("verhexen", _) => self.enchant(&s.cid, &spec.voice, &spec.duration, &mut done, &mut hit),
                    ("staerkung", _) => self.status(&s.cid, "gestaerkt", v, &mut done, &mut hit),
                    ("schwaechung", Some(c)) => self.status(&s.cid, if spec.element == "gift" { "kraenkelnd" } else { "veraengstigt" }, v + c, &mut done, &mut hit),
                    ("fesseln", Some(c)) => self.status(&s.cid, if c > 0 { "gefesselt" } else { "gepackt" }, 1, &mut done, &mut hit),
                    ("nachbrennen", Some(c)) => self.status(&s.cid, if spec.element == "feuer" { "brennend" } else if spec.element == "gift" { "vergiftet" } else { "blutend" }, (*strength).max(1) + c, &mut done, &mut hit),
                    ("kontrolle", _) => self.status(&s.cid, "verwirrt", 1, &mut done, &mut hit),
                    ("verwandeln", _) => self.status(&s.cid, "verzaubert", 1, &mut done, &mut hit),
                    ("verbergen", _) => self.status(&s.cid, "unsichtbar", 1, &mut done, &mut hit),
                    ("bewegen", _) => {
                        let steps = u32::from((*strength).max(1)) * 2;
                        if let Some(to) = self.push(scene, s, origin, steps) {
                            moves.insert(s.token.clone(), to);
                            done.push("weggestoßen".into());
                        }
                    }
                    ("teleport", _) if spec.form == "selbst" || spots.len() == 1 => {}
                    _ => {}
                }
            }
            let mut parts = Vec::new();
            if !note.is_empty() {
                parts.push(note);
            }
            parts.extend(done);
            let line = if parts.is_empty() { s.name.clone() } else { format!("{}: {}", s.name, parts.join(", ")) };
            if s.hidden || !self.lit(scene, (s.x, s.y)) {
                out.unseen.push(line);
            } else {
                out.lines.push(line);
            }
            if percent == 0 && !out.hits.iter().any(|h| h.x == s.x && h.y == s.y) {
                out.hits.push(FxHit { x: s.x, y: s.y, text: "abgewehrt".into(), kind: "miss".into() });
            }
        }
        // Teleport: die Figur (selbst oder das Ziel) springt an den gewählten Punkt
        if let Some(e) = p.effects.iter().find(|e| e.0 == "teleport") {
            if let Some(me) = self.origin(scene, cid) {
                let reach = u16::from(e.1.max(1)) * 4;
                if (aim.0 - me.x).hypot(aim.1 - me.y) > 0.4 && (self.actor.is_gm() || (in_range(distance((me.x, me.y, me.size), (aim.0, aim.1, me.size)), reach) && self.free(scene, aim, &me))) {
                    moves.insert(me.token.clone(), [aim.0.floor() + 0.5, aim.1.floor() + 0.5]);
                    out.lines.push("versetzt sich".into());
                }
            }
        }
        if !moves.is_empty() {
            // über pnp-core, damit sich der Nebel mitbewegt
            let act = Action::TokensMove { scene: scene.to_string(), moves };
            apply_action(&mut self.state, &act, &Actor::Gm, self.env)?;
        }
        Ok((out, attack_roll.or(show)))
    }

    fn status(&mut self, cid: &str, id: &str, stage: u8, done: &mut Vec<String>, hit: &mut impl FnMut(String, &str)) {
        let name = base_catalog().conditions.get(id).map_or_else(|| id.to_string(), |c| c.name.clone());
        self.add_condition(cid, id, stage);
        done.push(name.clone());
        hit(name, "cond");
    }

    /// Stimmzauber: trifft die Stimme derer, denen die Figur gehört.
    fn enchant(&mut self, cid: &str, voice: &str, duration: &str, done: &mut Vec<String>, hit: &mut impl FnMut(String, &str)) {
        let secs = match duration {
            "gehalten" => 300,
            "minute" => 120,
            "minuten" => 600,
            "stunde" => 3600,
            "tag" => 0,
            _ => 60,
        };
        let owners: Vec<String> = self.state.chars.get(cid).map(|c| c.owners.iter().filter(|o| *o.1).map(|o| o.0.clone()).collect()).unwrap_or_default();
        for pid in owners {
            pnp_core::set_voice_fx(&mut self.state, &pid, voice, secs, self.env.now);
        }
        let name = crate::forge::VOICES.iter().find(|v| v.0 == voice).map_or("verhext", |v| v.1);
        done.push(format!("Stimme: {name}"));
        hit(name.to_string(), "cond");
    }

    /// Ist das Feld auf der Karte und begehbar?
    pub(crate) fn free(&self, scene: &str, p: (f64, f64), me: &Spot) -> bool {
        let Some(sc) = self.state.scenes.get(scene) else { return false };
        if p.0 < 0.0 || p.1 < 0.0 || p.0 >= sc.w as f64 || p.1 >= sc.h as f64 {
            return false;
        }
        let ground = sc.rows.get(p.1 as usize).and_then(|r| r.chars().nth(p.0 as usize));
        ground.is_some_and(pnp_core::data::is_walkable)
            && !sc.tokens.values().any(|t| t.id != me.token && t.layer != "prop" && (t.x - p.0).hypot(t.y - p.1) < 0.6)
    }

    pub(crate) fn push(&self, scene: &str, s: &Spot, origin: (f64, f64), steps: u32) -> Option<[f64; 2]> {
        if self.state.chars.get(&s.cid).is_some_and(|c| used(c).talente.buffs.iter().any(|b| b.z == "stand")) {
            return None;
        }
        let d = (s.x - origin.0, s.y - origin.1);
        let len = d.0.hypot(d.1);
        if len < 0.1 {
            return None;
        }
        let (mut x, mut y) = (s.x, s.y);
        for _ in 0..steps.min(20) {
            let next = (x + d.0 / len, y + d.1 / len);
            if !self.free(scene, next, s) {
                break;
            }
            (x, y) = next;
        }
        ((x, y) != (s.x, s.y)).then_some([x.floor() + 0.5, y.floor() + 0.5])
    }

    // ───────────── Züge ─────────────

    fn begin_turn(&mut self) {
        let id = self.state.combat.turn.clone();
        let Some(cid) = self.state.combat.list.get(&id).map(|e| e.char.clone()) else { return };
        // Was „bis zum nächsten Zug“ von dieser Figur kam, endet jetzt
        let everyone: Vec<String> = self.state.chars.keys().cloned().collect();
        for other in everyone {
            self.drop_buffs(&other, |b| b.von == cid && b.bis == "zug");
        }
        let mut conds = self.state.chars.get(&cid).map(conditions).unwrap_or_default();
        if conds.contains_key("sterbend") {
            let d = self.d20();
            let deg = recovery_check(&mut conds, d);
            set_conditions(&mut self.state, &cid, &conds);
            let left = conds.get("sterbend").map_or("stabil".to_string(), |s| format!("sterbend {s}"));
            let line = format!("{}: Erholungswurf {d} – {} ({left})", self.name(&cid), deg.name());
            let hidden = self.state.combat.list.get(&id).is_some_and(|e| e.hidden);
            self.sys(line, hidden);
        }
        let t = Turn::start(&conds, base_catalog());
        let speed = self.walk_speed(&cid);
        if let Some(e) = self.state.combat.list.get_mut(&id) {
            (e.actions, e.reaction, e.attacks, e.shield) = (t.actions, t.reaction, 0, false);
            (e.speed, e.steps) = (speed, 0.0);
        }
        // ein Auslöser darf den Zug nicht aufhalten
        let _ = self.trigger(&cid, "zugbeginn", None);
    }

    /// Felder, die die Figur mit einer Aktion weit kommt.
    fn walk_speed(&self, cid: &str) -> u8 {
        // überladen heißt langsamer
        let slow = if pnp_core::carry::overloaded(&self.state, cid) { i32::from(pnp_core::carry::OVERLOAD_PENALTY) } else { 0 };
        self.fighter(cid).map_or(0, |f| (f.speed + f.modifier("tempo") - slow).clamp(1, 60) as u8)
    }

    /// Zugende: anhaltender Schaden und abklingende Zustände.
    fn end_turn(&mut self, id: &str) -> R {
        let Some(e) = self.state.combat.list.get(id).cloned() else { return Ok(()) };
        let Some(ch) = self.state.chars.get(&e.char) else { return Ok(()) };
        let mut conds = conditions(ch);
        for (cond, dtype) in [("brennend", "Feuer"), ("blutend", "Blutung"), ("vergiftet", "Gift")] {
            let Some(&stage) = conds.get(cond) else { continue };
            let r = self.roll(&format!("{}d4", stage.clamp(1, 10)), 1)?;
            let dealt = self.damage(&e.char, r.total as i32, dtype, false)?;
            conds = self.state.chars.get(&e.char).map(conditions).unwrap_or_default();
            let gone = self.d20() >= 15;
            if gone {
                conds.shift_remove(cond);
                set_conditions(&mut self.state, &e.char, &conds);
            }
            let end = if gone { " und es hört auf" } else { "" };
            self.sys(format!("{}: {dealt} {dtype}schaden{end}.", e.name), e.hidden);
            if let Some(scene) = Some(self.state.scene.clone()) {
                if let Some(s) = self.origin(&scene, &e.char) {
                    let at = (s.x, s.y);
                    let element = if cond == "brennend" { "feuer" } else if cond == "vergiftet" { "gift" } else { "waffe" };
                    let color = if cond == "brennend" { "#ff6b2c" } else if cond == "vergiftet" { "#8ac926" } else { "#c0392b" };
                    let hit = FxHit { x: at.0, y: at.1, text: format!("−{dealt}"), kind: "dmg".into() };
                    self.show_fx(&scene, (element, "beruehrung", color), at, at, 1.0, vec![(hit, s.hidden)], s.hidden);
                }
            }
        }
        let cat = base_catalog();
        crate::play::end_turn(&mut conds, cat);
        set_conditions(&mut self.state, &e.char, &conds);
        for over in crate::power::tick(&mut self.state, &e.char) {
            self.sys(format!("{}: {over}.", e.name), e.hidden);
        }
        Ok(())
    }

    /// Besiegte Gegner werden übersprungen.
    fn skip_fallen(&mut self) -> R {
        for _ in 0..self.state.combat.list.len() {
            let Some(e) = self.state.combat.list.get(&self.state.combat.turn) else { break };
            let fallen = self.state.chars.get(&e.char).is_some_and(|c| c.kind != "pc") && health(&self.state, &e.char).is_some_and(|h| h.0 <= 0 && h.1 > 0);
            if !fallen {
                break;
            }
            apply_action(&mut self.state, &Action::CombatNext, &Actor::Gm, self.env)?;
        }
        Ok(())
    }

    /// Der Zug geht an die höchste Initiative.
    fn first(&mut self) -> R {
        if let Some(first) = turn_order(&self.state.combat).first().map(|e| e.id.clone()) {
            self.state.combat.turn = first;
            self.skip_fallen()?;
            self.begin_turn();
        }
        Ok(())
    }

    /// Initiative für alle, die noch keine haben bzw. für die genannten Einträge.
    pub(crate) fn roll_inits(&mut self, ids: &[String]) -> R {
        for id in ids {
            let Some(cid) = self.state.combat.list.get(id).map(|e| e.char.clone()) else { continue };
            let Ok(f) = self.fighter(&cid) else { continue };
            let total = i32::from(self.d20()) + f.perception + f.modifier("initiative");
            if let Some(e) = self.state.combat.list.get_mut(id) {
                e.init = Some(f64::from(total));
            }
        }
        Ok(())
    }

    fn turns(&mut self, kind: &str, a: &Value) -> R {
        let prev = self.state.combat.turn.clone();
        let had: Vec<String> = self.state.combat.list.keys().cloned().collect();
        let was_on = self.state.combat.on;
        // pnp-core prüft die Rechte und führt den Kern aus
        let applied = apply_json(&mut self.state, a, self.actor, self.env)?;
        self.events.extend(applied.events);
        self.result = applied.result;
        // neuer Kampf oder Neuzugang: Anwendungen je Kampf gelten wieder, Auslöser feuern
        if kind == "combat.end" {
            let everyone: Vec<String> = self.state.chars.keys().cloned().collect();
            everyone.iter().for_each(|cid| self.reset_fight(cid));
            return Ok(());
        }
        let fresh: Vec<String> = match kind {
            "combat.start" if !was_on => self.state.combat.list.values().map(|e| e.char.clone()).collect(),
            "combat.add" if was_on => self.state.combat.list.values().filter(|e| !had.contains(&e.id)).map(|e| e.char.clone()).collect(),
            _ => Vec::new(),
        };
        for cid in &fresh {
            self.reset_fight(cid);
        }
        for cid in &fresh {
            self.trigger(cid, "kampfbeginn", None)?;
        }
        match kind {
            "combat.add" => {
                let new: Vec<String> = self.state.combat.list.values().filter(|e| !had.contains(&e.id) && self.state.chars.get(&e.char).is_some_and(|c| c.kind != "pc")).map(|e| e.id.clone()).collect();
                self.roll_inits(&new)?;
                if self.state.combat.on && had.is_empty() {
                    self.begin_turn();
                }
            }
            "combat.start" => self.first()?,
            "init.roll" => {
                // Vor dem ersten Handgriff rückt der Zug an die Spitze der neuen Reihenfolge.
                let fresh = self.state.combat.round == 1 && self.state.combat.list.get(&prev).is_none_or(|e| e.attacks == 0 && e.actions == 3);
                if self.state.combat.on && fresh {
                    self.first()?;
                }
            }
            "combat.prev" => {
                if let Some(e) = self.state.combat.list.get_mut(&self.state.combat.turn) {
                    (e.actions, e.reaction, e.attacks, e.steps) = (3, true, 0, 0.0);
                }
            }
            _ => {
                self.end_turn(&prev)?;
                self.skip_fallen()?;
                self.begin_turn();
            }
        }
        Ok(())
    }

    fn start(&mut self, a: &Value) -> R {
        self.gm()?;
        let scene = text(a, "scene");
        let sc = self.state.scenes.get(scene).ok_or("Diese Szene gibt es nicht.")?;
        // Händler halten sich heraus; wer sie angreifen will, nimmt sie über „In den Kampf“ dazu
        let tokens: Vec<String> = sc.tokens.values().filter(|t| t.layer != "prop" && self.state.chars.contains_key(&t.char) && pnp_core::shop::get(&self.state, &t.char).is_none()).map(|t| t.id.clone()).collect();
        if tokens.is_empty() {
            return fail("Stell erst Figuren auf die Karte.");
        }
        self.turns("combat.add", &json!({ "type": "combat.add", "tokens": tokens }))?;
        self.turns("combat.start", &json!({ "type": "combat.start" }))
    }

    fn spawn(&mut self, a: &Value) -> R {
        self.gm()?;
        let id = text(a, "monster");
        let m = bestiary(&self.state).into_iter().find(|m| m.id == id).ok_or("Diesen Gegner gibt es nicht.")?;
        if self.state.chars.len() >= 500 {
            return fail("Es gibt schon zu viele Figuren.");
        }
        let health_id = health_field(&self.state).map(|f| f.id.clone());
        let scene = text(a, "scene").to_string();
        let sc = self.state.scenes.get(&scene).ok_or("Diese Szene gibt es nicht.")?;
        let (w, h) = (sc.w as f64, sc.h as f64);
        let (x, y) = point(a).unwrap_or((w / 2.0, h / 2.0));
        let odd = (m.size.round().max(1.0) as i64) % 2 == 1;
        let snap = |v: f64, max: f64| (if odd { v.floor() + 0.5 } else { v.round() }).clamp(0.5, (max - 0.5).max(0.5));
        let same = |n: &str| n == m.name || n.strip_prefix(&m.name).is_some_and(|r| r.trim().parse::<u32>().is_ok());
        let count = self.state.chars.values().filter(|c| same(&c.name)).count();
        let name = if count == 0 { m.name.clone() } else { format!("{} {}", m.name, count + 1) };
        // eigener Name (z. B. aus einer erzeugten Szene), die Werte bleiben die des Gegners
        let given: String = text(a, "name").chars().filter(|c| !c.is_control()).take(80).collect();
        let name = if given.trim().is_empty() { name } else { given.trim().to_string() };
        let cid = uid("c", 10);
        let mut ch = Char { id: cid.clone(), name: name.clone(), kind: "monster".into(), art: m.art.clone(), color: m.color.clone(), desc: m.text.clone(), ..Char::default() };
        let bar = json!({ "cur": m.hp, "max": m.hp });
        let mut b = json!({ "monster": m });
        match health_id {
            Some(f) => {
                ch.values.insert(f, bar);
            }
            None => b["hp"] = bar,
        }
        ch.extra.insert(BLOCK_KEY.into(), b);
        self.state.chars.insert(cid.clone(), ch);
        let tid = uid("t", 10);
        let hidden = a.get("hidden").and_then(Value::as_bool).unwrap_or(false);
        let token = Token { id: tid.clone(), name, art: m.art.clone(), color: m.color.clone(), x: snap(x, w), y: snap(y, h), size: m.size, char: cid.clone(), hidden, ..Token::default() };
        if let Some(sc) = self.state.scenes.get_mut(&scene) {
            sc.tokens.insert(tid.clone(), token);
        }
        // in einen laufenden Kampf kommt nur, wer auf der bespielten Karte erscheint
        if self.state.combat.on && scene == self.state.scene {
            self.turns("combat.add", &json!({ "type": "combat.add", "tokens": [tid] }))?;
        }
        self.result = Some(tid.into());
        Ok(())
    }

    fn fight(&mut self, kind: &str, a: &Value) -> R {
        let before = self.state.clone();
        let who = text(a, "who").to_string();
        let label = match kind {
            "fight.attack" => {
                self.strike(a)?;
                Some("Angriff")
            }
            "fight.cast" => {
                self.cast(a)?;
                Some("Zauber")
            }
            "fight.act" => {
                self.act(a)?;
                Some("Aktion")
            }
            "fight.start" => {
                self.start(a)?;
                None
            }
            "fight.spawn" => {
                self.spawn(a)?;
                None
            }
            "fight.init_all" => {
                self.gm()?;
                let ids: Vec<String> = self.state.combat.list.values().filter(|e| e.init.is_none()).map(|e| e.id.clone()).collect();
                self.roll_inits(&ids)?;
                if self.state.combat.on && self.state.combat.round == 1 {
                    self.first()?;
                }
                None
            }
            "fight.hp" => {
                self.gm()?;
                let delta = a.get("delta").and_then(Value::as_i64).unwrap_or(0).clamp(-10_000, 10_000) as i32;
                if delta < 0 {
                    // Korrektur ohne Widerstand
                    self.damage(&who, -delta, "", false)?;
                } else {
                    self.heal(&who, delta);
                }
                Some("Lebenspunkte")
            }
            "fight.cond" => {
                self.gm()?;
                let id = text(a, "cond");
                if !base_catalog().conditions.contains_key(id) {
                    return fail("Diesen Zustand gibt es nicht.");
                }
                let stage = a.get("stage").and_then(Value::as_u64).unwrap_or(0).min(10) as u8;
                let mut c = self.state.chars.get(&who).map(conditions).ok_or("Diese Figur gibt es nicht.")?;
                if stage == 0 {
                    c.shift_remove(id);
                } else {
                    c.insert(id.into(), stage);
                }
                set_conditions(&mut self.state, &who, &c);
                Some("Zustand")
            }
            "fight.turn" => {
                self.gm()?;
                let e = self.state.combat.list.values_mut().find(|e| e.char == who).ok_or("Nicht im Kampf.")?;
                if let Some(n) = a.get("actions").and_then(Value::as_u64) {
                    e.actions = n.min(4) as u8;
                }
                if let Some(r) = a.get("reaction").and_then(Value::as_bool) {
                    e.reaction = r;
                }
                Some("Aktionen")
            }
            "fight.undo" => {
                self.gm()?;
                let label = undo(&mut self.state)?;
                self.sys(format!("Zurückgenommen: {label}"), true);
                None
            }
            "fight.cleanup" => {
                self.gm()?;
                let dead: Vec<String> = self.state.chars.iter().filter(|(id, c)| c.kind == "monster" && c.extra.contains_key(BLOCK_KEY) && health(&self.state, id).is_some_and(|h| h.0 <= 0)).map(|c| c.0.clone()).collect();
                let ids: Vec<String> = self.state.combat.list.values().filter(|e| dead.contains(&e.char)).map(|e| e.id.clone()).collect();
                for id in ids {
                    apply_action(&mut self.state, &Action::CombatDel { id }, &Actor::Gm, self.env)?;
                }
                for sc in self.state.scenes.values_mut() {
                    sc.tokens.retain(|_, t| !dead.contains(&t.char));
                }
                self.state.chars.retain(|id, _| !dead.contains(id));
                None
            }
            "fight.monster_save" => {
                self.gm()?;
                let mut m: Monster = serde_json::from_value(a.get("monster").cloned().unwrap_or_default()).map_err(|_| "Die Angaben sind unvollständig.")?;
                if !is_own_monster(&self.state, &m.id) {
                    m.id = uid("m", 8);
                }
                let m = m.clean()?;
                let list = self.state.extra.entry(MONSTER_KEY).or_insert_with(|| json!({}));
                if let Some(list) = list.as_object_mut() {
                    if list.len() >= 100 {
                        return fail("Du hast schon sehr viele eigene Gegner.");
                    }
                    list.insert(m.id.clone(), json!(m));
                }
                None
            }
            "fight.monster_del" => {
                self.gm()?;
                if let Some(list) = self.state.extra.get_mut(MONSTER_KEY).and_then(Value::as_object_mut) {
                    list.remove(text(a, "id"));
                }
                None
            }
            _ => return fail("Unbekannte Aktion."),
        };
        if let Some(label) = label {
            if self.state != before {
                // die letzte Protokollzeile beschreibt den Schritt am besten
                let line = self.state.log.values().last().filter(|e| !before.log.contains_key(&e.id)).map(|e| format!("{}: {}", e.name, e.text));
                let line = line.filter(|l| l.len() > 3).unwrap_or_else(|| format!("{label} ({})", self.name(&who)));
                remember(&mut self.state, &before, line.trim_start_matches(": "));
            }
        }
        Ok(())
    }

    /// Schild heben, Schreiten, Aufstehen, etwas Eigenes.
    fn act(&mut self, a: &Value) -> R {
        let who = text(a, "who").to_string();
        let what = text(a, "what");
        let cost = match what {
            "frei" => match a.get("cost").and_then(Value::as_u64) {
                Some(n @ 1..=3) => n.to_string(),
                _ => "1".into(),
            },
            "schild" | "schritt" | "aufstehen" | "deckung" => "1".into(),
            _ => return fail("Diese Aktion gibt es nicht."),
        };
        let f = self.fighter(&who)?;
        if what == "schild" && f.shield == 0 {
            return fail("Du trägst keinen Schild.");
        }
        self.pay(&who, &cost)?;
        let note = match what {
            "schild" => {
                if let Some(e) = self.state.combat.list.values_mut().find(|e| e.char == who) {
                    e.shield = true;
                }
                format!("hebt den Schild (RK +{})", f.shield)
            }
            "schritt" => {
                // die bezahlte Aktion wird als Bewegung gutgeschrieben
                if let Some(e) = self.state.combat.list.values_mut().find(|e| e.char == who) {
                    e.steps += f64::from(e.speed);
                }
                "schreitet".into()
            }
            "aufstehen" => {
                let mut c = f.conds.clone();
                c.shift_remove("liegend");
                set_conditions(&mut self.state, &who, &c);
                "steht auf".into()
            }
            "deckung" => "geht in Deckung".into(),
            _ => {
                let t: String = text(a, "text").chars().filter(|c| !c.is_control()).take(120).collect();
                if t.trim().is_empty() { "tut etwas Verrücktes".into() } else { format!("versucht: {}", t.trim()) }
            }
        };
        let hidden = self.entry(&who).is_some_and(|e| e.hidden);
        let line = format!("{} {note}.", self.name(&who));
        self.sys(line, hidden);
        Ok(())
    }
}

/// Wirkungen, die automatisch verbucht werden; der Rest ist Sache des Tisches.
const MECHANIC: [&str; 12] = ["verhexen", "schaden", "heilung", "schutz", "staerkung", "schwaechung", "fesseln", "nachbrennen", "licht", "bewegen", "teleport", "verbergen"];

pub(crate) fn d20_group(value: u8) -> Vec<dice::Group> {
    // Gruppe über einen erzwungenen Wurf erzeugen, damit die Würfelanzeige dieselbe Zahl zeigt
    dice::roll("1d20", &mut |_| 0.0, &mut || (f64::from(value) - 0.5) / 20.0).map(|r| r.groups).unwrap_or_default()
}

