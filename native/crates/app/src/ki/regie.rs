//! Regiehilfe für die Spielleitung: „Was passiert jetzt?“, Zwischenfall, Gespräch zwischen Figuren. Was sich
//! ausführen lässt, bietet allein das Spiel an ([`offers`]) und prüft es beim Ausführen noch einmal ([`plan`]) – mit
//! denselben Aktionen wie sonst auch. Das Modell wählt daraus und schreibt die Sätze; ohne Modell gibt es
//! handgeschriebene, die sofort dastehen.
use super::deeds::{self, Act, Deed, Motion};
use super::walk::{self, cell_of, steps, Cell};
use super::{around, life_data, wish};
use pnp_core::util::{cut, seeded};
use pnp_core::vision::cell;
use pnp_core::{Audience, Campaign, Char, Scene, Token};
use serde_json::{json, Value};

/// So weit (Felder) von den Helden zählt etwas noch als „bei der Gruppe“.
const NEAR: i64 = 12;
/// Höchstens so viele Möglichkeiten je Art bekommt das Modell zu lesen.
const LIST: usize = 7;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Category {
    Trouble,
    Figure,
    Discovery,
}

impl Category {
    pub fn name(self) -> &'static str {
        match self {
            Category::Trouble => "Komplikation",
            Category::Figure => "Figur",
            Category::Discovery => "Entdeckung",
        }
    }
}

/// Was sich ausführen lässt – jedes läuft über Aktionen, die der Gastgeber ohnehin prüft.
#[derive(Debug, Clone, PartialEq)]
pub enum Move {
    /// wie eine Aktion aus einem Gespräch (gehen, Haltung, Tür, Laden, geben, Angriff)
    Npc { npc: String, act: Act, hero: String },
    /// zwei Figuren reden miteinander
    Talk { a: String, b: String },
    Weather { scene: String, weather: &'static str },
    Tint { scene: String, tint: &'static str },
    Door { scene: String, x: i64, y: i64, open: bool },
    /// Verstecktes wird sichtbar
    Reveal { scene: String, token: String },
    /// ein verborgener Weg wird sichtbar
    Way { id: String },
    Handout { id: String },
    Check { chars: Vec<String>, kind: &'static str, what: &'static str, dc: u32, reason: &'static str },
    Fight,
}

/// Ein Angebot des Spiels
#[derive(Debug, Clone, PartialEq)]
pub struct Offer {
    pub cat: Category,
    /// kurzer Name für die KI
    pub key: String,
    /// so steht es bei der Spielleitung
    pub label: String,
    /// `None`: nur erzählen
    pub mv: Option<Move>,
    /// Figur, die dabei etwas sagen kann
    pub speaker: Option<String>,
}

/// Ein Vorschlag auf dem Tisch der Spielleitung
#[derive(Debug, Clone, PartialEq)]
pub struct Idea {
    pub offer: Offer,
    /// zum Vorlesen
    pub text: String,
    /// was die Figur sagt, leer: nichts
    pub says: String,
    /// die Sätze stammen vom Modell
    pub ai: bool,
}

/// Eine Zeile der Antwort des Modells, ungeprüft
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct RawIdea {
    pub kind: usize,
    pub choice: String,
    pub text: String,
    pub says: String,
}

#[derive(Debug, Default, PartialEq)]
pub struct Plan {
    pub actions: Vec<Value>,
    /// (Figur, Schritte)
    pub walk: Option<(String, Vec<Value>)>,
}

/* ───── Wer ist da? ───── */

fn down(state: &Campaign, cid: &str) -> bool {
    pnp_rules::fight::health(state, cid).is_some_and(|h| h.0 <= 0 && h.1 > 0)
}

fn active(state: &Campaign) -> Option<&Scene> {
    state.scenes.get(&state.scene)
}

fn lit(scene: &Scene, at: Cell) -> bool {
    scene.fog.mode == "off" || cell(&scene.fog.rows, at.0, at.1) == Some('1')
}

/// Sichtbare Figuren dieser Art auf der aktiven Karte (was im Nebel steht, sehen die Spieler nicht)
fn who<'a>(state: &'a Campaign, kind: &str) -> Vec<(&'a Char, &'a Token)> {
    let Some(sc) = active(state) else { return Vec::new() };
    let mut out: Vec<(&Char, &Token)> = Vec::new();
    for t in sc.tokens.values().filter(|t| !t.hidden && t.layer != "prop") {
        let Some(c) = state.chars.get(&t.char).filter(|c| c.kind == kind) else { continue };
        if !down(state, &c.id) && (kind == "pc" || lit(sc, cell_of(t))) && !out.iter().any(|o| o.0.id == c.id) {
            out.push((c, t));
        }
    }
    out.sort_by(|a, b| a.0.id.cmp(&b.0.id));
    out
}

fn distance(heroes: &[(&Char, &Token)], at: Cell) -> i64 {
    heroes.iter().map(|h| steps(cell_of(h.1), at)).min().unwrap_or(0)
}

fn nearest<'a>(heroes: &[(&'a Char, &'a Token)], at: Cell) -> Option<&'a Char> {
    heroes.iter().min_by_key(|h| (steps(cell_of(h.1), at), &h.0.id)).map(|h| h.0)
}

fn thing_name(state: &Campaign, t: &Token) -> String {
    let name = if t.name.is_empty() { state.chars.get(&t.char).map_or("", |c| c.name.as_str()) } else { &t.name };
    match name {
        "" if t.loot.is_some() => "eine Kiste".into(),
        "" => "etwas Verborgenes".into(),
        n => cut(n, 40),
    }
}

/// Figuren, die miteinander reden können: (id, Name)
pub fn speakers(state: &Campaign) -> Vec<(String, String)> {
    let mut out: Vec<(String, String)> = who(state, "npc").into_iter().map(|(c, _)| (c.id.clone(), c.name.clone())).collect();
    out.sort_by_key(|x| x.1.to_lowercase());
    out
}

/* ───── Aktionen, geprüft ───── */

fn set(path: &[&str], value: Value) -> Value {
    json!({ "type": "set", "path": path, "value": value })
}

/// Die Aktionen zu einem Angebot, gegen den jetzigen Stand geprüft.
pub fn plan(state: &Campaign, mv: &Move) -> Result<Plan, String> {
    let err = |m: &str| Err(m.to_string());
    let mut out = Plan::default();
    let here = |sid: &str| match sid == state.scene {
        true => state.scenes.get(sid).ok_or_else(|| "Diese Karte gibt es nicht mehr.".to_string()),
        false => Err("Die Gruppe ist inzwischen woanders.".into()),
    };
    match mv {
        Move::Npc { npc, act, hero } => {
            if down(state, npc) {
                return err("Diese Figur liegt am Boden.");
            }
            if walk::place_of(state, npc).is_none_or(|p| p.0 != state.scene) {
                return err("Diese Figur ist nicht mehr hier.");
            }
            let deed = Deed { id: 0, npc: npc.clone(), pid: "gm".into(), hero: hero.clone(), private: false, act: act.clone() };
            let found = deeds::plan(state, &deed)?;
            out.actions = found.actions;
            if !found.walk.is_empty() {
                out.walk = Some((npc.clone(), found.walk));
            }
        }
        Move::Talk { a, b } => {
            let here: Vec<String> = speakers(state).into_iter().map(|s| s.0).collect();
            if a == b || !here.contains(a) || !here.contains(b) {
                return err("Die beiden sind nicht mehr hier.");
            }
        }
        Move::Weather { scene, weather } => {
            if here(scene)?.weather == *weather {
                return err("Dieses Wetter herrscht schon.");
            }
            out.actions.push(set(&["scenes", scene, "weather"], (*weather).into()));
        }
        Move::Tint { scene, tint } => {
            if here(scene)?.tint == *tint {
                return err("Dieses Licht herrscht schon.");
            }
            out.actions.push(set(&["scenes", scene, "tint"], (*tint).into()));
        }
        Move::Door { scene, x, y, open } => {
            let sc = here(scene)?;
            if wish::door_state(sc, (*x, *y)) != Some(if *open { "closed" } else { "open" }) {
                return err("Die Tür steht inzwischen anders.");
            }
            if !open && sc.tokens.values().any(|t| t.layer != "prop" && cell_of(t) == (*x, *y)) {
                return err("In der Tür steht jemand.");
            }
            out.actions.push(json!({ "type": "terrain.paint", "scene": scene, "ch": if *open { "O" } else { "D" }, "cells": [x, y] }));
            out.actions.push(json!({ "type": "sfx", "id": "door" }));
        }
        Move::Reveal { scene, token } => {
            if !here(scene)?.tokens.get(token).is_some_and(|t| t.hidden) {
                return err("Das ist nicht mehr verborgen.");
            }
            out.actions.push(set(&["scenes", scene, "tokens", token, "hidden"], false.into()));
        }
        Move::Way { id } => {
            if !state.world.exits_of(&state.scene).any(|e| e.id == *id && e.hidden) {
                return err("Diesen Weg gibt es so nicht mehr.");
            }
            out.actions.push(set(&["world", "exits", id, "hidden"], false.into()));
        }
        Move::Handout { id } => {
            if !state.handouts.get(id).is_some_and(|h| h.to.as_ref().is_none_or(|t| *t == Audience::None)) {
                return err("Dieses Handout haben die Spieler schon.");
            }
            out.actions.push(json!({ "type": "handout.show", "id": id, "to": "all" }));
        }
        Move::Check { chars, kind, what, dc, reason } => {
            let chars: Vec<&String> = chars.iter().filter(|c| who(state, "pc").iter().any(|h| h.0.id == **c)).collect();
            if chars.is_empty() {
                return err("Es ist kein Held hier.");
            }
            out.actions.push(json!({ "type": "probe.ask", "chars": chars, "kind": kind, "what": what, "dc": dc, "reason": reason }));
        }
        Move::Fight => {
            if state.combat.on {
                return err("Es wird schon gekämpft.");
            }
            let heroes = who(state, "pc");
            let foes: Vec<&str> = who(state, "monster").iter().filter(|f| distance(&heroes, cell_of(f.1)) <= NEAR).map(|f| f.1.id.as_str()).collect();
            if heroes.is_empty() || foes.is_empty() {
                return err("Es ist niemand da, der kämpfen könnte.");
            }
            let tokens: Vec<&str> = heroes.iter().map(|h| h.1.id.as_str()).chain(foes).collect();
            out.actions.push(json!({ "type": "combat.add", "tokens": tokens }));
            out.actions.push(json!({ "type": "combat.start" }));
        }
    }
    Ok(out)
}

/* ───── Angebot ───── */

fn key(word: &str, names: &[&str]) -> String {
    let mut parts = vec![];
    for n in names {
        let first: Vec<String> = n.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).take(2).map(String::from).collect();
        parts.push(first.join("_"));
    }
    parts.push(word.to_string());
    parts.retain(|p| !p.is_empty());
    cut(&parts.join("_"), 40)
}

fn first(name: &str) -> &str {
    name.split_whitespace().next().unwrap_or(name)
}

struct Offers {
    list: [Vec<Offer>; 3],
}

impl Offers {
    /// Nur was gerade wirklich geht
    fn add(&mut self, state: &Campaign, cat: Category, key: String, label: String, mv: Option<Move>, speaker: Option<&str>) {
        let list = &mut self.list[cat as usize];
        if list.iter().any(|o| o.key == key) || mv.as_ref().is_some_and(|m| plan(state, m).is_err()) {
            return;
        }
        list.push(Offer { cat, key, label: cut(&label, 90), mv, speaker: speaker.map(String::from) });
    }
}

fn shuffle<T>(list: &mut [T], rng: &mut impl FnMut() -> f64) {
    for i in (1..list.len()).rev() {
        list.swap(i, ((rng() * (i + 1) as f64) as usize).min(i));
    }
}

/// Die nächsten Türen bei den Helden
fn doors(scene: &Scene, heroes: &[(&Char, &Token)]) -> Vec<(Cell, &'static str)> {
    let mut out: Vec<(i64, Cell, &'static str)> = Vec::new();
    for y in 0..scene.h as i64 {
        for x in 0..scene.w as i64 {
            let Some(state) = wish::door_state(scene, (x, y)) else { continue };
            let d = distance(heroes, (x, y));
            if d <= 8 && state != "locked" {
                out.push((d, (x, y), state));
            }
        }
    }
    out.sort();
    out.into_iter().map(|d| (d.1, d.2)).collect()
}

fn trouble(state: &Campaign, out: &mut Offers, rng: &mut impl FnMut() -> f64) {
    let Some(sc) = active(state) else { return };
    let cat = Category::Trouble;
    let sid = state.scene.clone();
    let heroes = who(state, "pc");
    let near = |t: &Token| !heroes.is_empty() && distance(&heroes, cell_of(t)) <= NEAR;
    let monster = |t: &Token| state.chars.get(&t.char).is_some_and(|c| c.kind == "monster");
    for t in sc.tokens.values().filter(|t| t.hidden && t.layer != "prop" && monster(t) && near(t)).take(2) {
        let name = thing_name(state, t);
        out.add(state, cat, key("taucht_auf", &[&name]), format!("{name} bricht aus dem Versteck"), Some(Move::Reveal { scene: sid.clone(), token: t.id.clone() }), None);
    }
    let foes: Vec<String> = who(state, "monster").iter().filter(|f| near(f.1)).map(|f| f.0.name.clone()).collect();
    if !foes.is_empty() {
        out.add(state, cat, "angriff".into(), format!("{} greift an – der Kampf beginnt", foes[0]), Some(Move::Fight), None);
    }
    for (c, t) in who(state, "npc").into_iter().filter(|(c, t)| near(t) && c.ai.as_ref().is_some_and(|a| a.attitude == "feindlich")).take(2) {
        let hero = nearest(&heroes, cell_of(t)).map_or_else(String::new, |h| h.id.clone());
        out.add(state, cat, key("greift_an", &[&c.name]), format!("{} greift die Gruppe an", c.name), Some(Move::Npc { npc: c.id.clone(), act: Act::Fight, hero }), Some(&c.id));
    }
    if let Some((at, door)) = doors(sc, &heroes).first().copied().filter(|_| !heroes.is_empty()) {
        let open = door == "closed";
        let (name, label) = if open { ("tuer_auf", "Eine Tür fliegt auf") } else { ("tuer_zu", "Eine Tür fällt ins Schloss") };
        out.add(state, cat, name.into(), label.into(), Some(Move::Door { scene: sid.clone(), x: at.0, y: at.1, open }), None);
    }
    let weathers = [("rain", "regen", "Es beginnt heftig zu regnen"), ("storm", "gewitter", "Ein Gewitter zieht auf"), ("fog", "nebel", "Dichter Nebel zieht auf")];
    let mut choice: Vec<_> = weathers.iter().filter(|w| w.0 != sc.weather).collect();
    shuffle(&mut choice, rng);
    if let Some(w) = choice.first() {
        out.add(state, cat, w.1.into(), w.2.into(), Some(Move::Weather { scene: sid.clone(), weather: w.0 }), None);
    }
    if matches!(sc.tint.as_str(), "" | "day" | "dusk") {
        out.add(state, cat, "dunkelheit".into(), "Es wird schlagartig dunkel".into(), Some(Move::Tint { scene: sid.clone(), tint: "night" }), None);
    }
    let chars: Vec<String> = heroes.iter().map(|h| h.0.id.clone()).collect();
    if !chars.is_empty() {
        let check = |what, reason| Some(Move::Check { chars: chars.clone(), kind: "rettung", what, dc: 12, reason });
        out.add(state, cat, "absturz".into(), "Etwas stürzt herab – alle weichen aus (Reflexprobe)".into(), check("reflex", "Etwas stürzt herab"), None);
        out.add(state, cat, "grauen".into(), "Etwas Unheimliches geschieht (Willensprobe)".into(), check("wille", "Ein unheimliches Grauen"), None);
    }
}

fn figures(state: &Campaign, out: &mut Offers, rng: &mut impl FnMut() -> f64) {
    let cat = Category::Figure;
    let heroes = who(state, "pc");
    let mut folk = who(state, "npc");
    folk.sort_by_key(|f| (distance(&heroes, cell_of(f.1)), f.0.id.clone()));
    folk.truncate(4);
    for (c, t) in &folk {
        let (name, short) = (c.name.as_str(), first(&c.name));
        let at = cell_of(t);
        let hero = nearest(&heroes, at);
        let hero_id = hero.map_or_else(String::new, |h| h.id.clone());
        let npc = |act: Act| Some(Move::Npc { npc: c.id.clone(), act, hero: hero_id.clone() });
        let speaker = Some(c.id.as_str());
        out.add(state, cat, key("spricht", &[short]), format!("{name} spricht die Gruppe an"), None, speaker);
        if let Some(h) = hero {
            if distance(&heroes, at) > 2 {
                let target = around::targets(state, &c.id).into_iter().find(|x| h.name.starts_with(&x.0)).map(|x| x.0);
                if let Some(target) = target {
                    out.add(state, cat, key("kommt_dazu", &[short]), format!("{name} geht zu {}", h.name), npc(Act::Go(target)), speaker);
                }
            }
            let gift = c.items.values().find(|i| i.cat != "skill" && i.qty >= 1.0);
            if let Some(i) = gift {
                let label = format!("{name} gibt {}: {}", h.name, i.name);
                out.add(state, cat, key("schenkt", &[short]), label, npc(Act::Give { item: i.id.clone(), name: i.name.clone(), qty: 1 }), speaker);
            }
        }
        let attitude = c.ai.as_ref().map_or("", |a| a.attitude.as_str());
        for to in ["misstrauisch", "freundlich"] {
            if attitude != to {
                out.add(state, cat, key(&format!("wird_{to}"), &[short]), format!("{name} wird {to}"), npc(Act::Attitude(to.into())), speaker);
            }
        }
        out.add(state, cat, key("zieht_sich_zurueck", &[short]), format!("{name} weicht zurück"), npc(Act::Move(Motion::Retreat)), None);
        out.add(state, cat, key("oeffnet_tuer", &[short]), format!("{name} öffnet die Tür"), npc(Act::Door), None);
        out.add(state, cat, key("zeigt_waren", &[short]), format!("{name} bietet Waren an"), npc(Act::Shop), speaker);
    }
    for (c, t) in who(state, "monster").into_iter().take(2) {
        let Some(h) = nearest(&heroes, cell_of(t)) else { continue };
        if let Some(target) = around::targets(state, &c.id).into_iter().find(|x| h.name.starts_with(&x.0)).map(|x| x.0) {
            let mv = Move::Npc { npc: c.id.clone(), act: Act::Go(target), hero: h.id.clone() };
            out.add(state, cat, key("kommt_naeher", &[&c.name]), format!("{} schleicht näher", c.name), Some(mv), None);
        }
    }
    let mut pair: Vec<&(&Char, &Token)> = folk.iter().collect();
    shuffle(&mut pair, rng);
    if let [a, b, ..] = pair[..] {
        let label = format!("{} und {} beginnen zu reden", a.0.name, b.0.name);
        out.add(state, cat, key("tuscheln", &[first(&a.0.name), first(&b.0.name)]), label, Some(Move::Talk { a: a.0.id.clone(), b: b.0.id.clone() }), None);
    }
}

fn discovery(state: &Campaign, out: &mut Offers) {
    let cat = Category::Discovery;
    let heroes = who(state, "pc");
    let sid = state.scene.clone();
    if let Some(sc) = active(state) {
        let mut hidden: Vec<&Token> = sc
            .tokens
            .values()
            .filter(|t| t.hidden && state.chars.get(&t.char).is_none_or(|c| c.kind != "monster"))
            .filter(|t| !heroes.is_empty() && distance(&heroes, cell_of(t)) <= NEAR)
            .collect();
        hidden.sort_by_key(|t| (distance(&heroes, cell_of(t)), t.id.clone()));
        for t in hidden.into_iter().take(3) {
            let name = thing_name(state, t);
            out.add(state, cat, key("fund", &[&name]), format!("Die Gruppe entdeckt: {name}"), Some(Move::Reveal { scene: sid.clone(), token: t.id.clone() }), None);
        }
    }
    for h in state.handouts.values().filter(|h| h.to.as_ref().is_none_or(|t| *t == Audience::None)).take(3) {
        out.add(state, cat, key("fund", &[&h.title]), format!("Die Gruppe findet: {}", h.title), Some(Move::Handout { id: h.id.clone() }), None);
    }
    if let Some(e) = state.world.exits_of(&state.scene).find(|e| e.hidden) {
        out.add(state, cat, "geheimer_weg".into(), "Ein verborgener Weg kommt zum Vorschein".into(), Some(Move::Way { id: e.id.clone() }), None);
    }
    let chars: Vec<String> = heroes.iter().map(|h| h.0.id.clone()).collect();
    if !chars.is_empty() {
        let mv = Move::Check { chars, kind: "wahrnehmung", what: "wahrnehmung", dc: 12, reason: "Etwas fällt ins Auge" };
        out.add(state, cat, "wahrnehmung".into(), "Etwas fällt ins Auge (Wahrnehmungsprobe)".into(), Some(mv), None);
    }
}

/// Alles, was jetzt geschehen kann, je Art gemischt. Jede Art endet mit einer Möglichkeit, die nur erzählt.
pub fn offers(state: &Campaign, seed: u32) -> [Vec<Offer>; 3] {
    let mut rng = seeded(seed);
    let mut out = Offers { list: Default::default() };
    trouble(state, &mut out, &mut rng);
    figures(state, &mut out, &mut rng);
    discovery(state, &mut out);
    for list in &mut out.list {
        shuffle(list, &mut rng);
        // die Figuren mit ihrem „spricht“ nicht verdrängen
        list.sort_by_key(|o| o.mv.is_some());
        let talking = list.iter().position(|o| o.mv.is_some()).unwrap_or(list.len());
        list.rotate_left(talking.min(1));
        list.truncate(LIST - 1);
        shuffle(list, &mut rng);
    }
    out.add(state, Category::Trouble, "nur_erzaehlen".into(), "Etwas anderes Unerwartetes (nur erzählen)".into(), None, None);
    let lonely = out.list[1].is_empty();
    if lonely {
        out.add(state, Category::Figure, "fremder".into(), "Ein Fremder taucht auf (nur erzählen)".into(), None, None);
    }
    out.add(state, Category::Discovery, "spur".into(), "Eine neue Spur (nur erzählen)".into(), None, None);
    out.list
}

/* ───── Die Lage in Worten ───── */

fn short(text: &str, max: usize) -> String {
    cut(&text.split_whitespace().collect::<Vec<_>>().join(" "), max)
}

/// Ort, Umgebung und Helden – was ohnehin alle sehen
pub fn place(state: &Campaign) -> String {
    let Some(sc) = active(state) else { return String::new() };
    let light = match sc.tint.as_str() {
        "dusk" => "in der Dämmerung",
        "night" => "in der Nacht",
        "cave" => "im Dunkeln unter der Erde",
        _ => "",
    };
    let weather = match sc.weather.as_str() {
        "rain" => "es regnet",
        "storm" => "es stürmt",
        "snow" => "es schneit",
        "fog" => "Nebel",
        _ => "",
    };
    let extra: Vec<&str> = [light, weather].into_iter().filter(|x| !x.is_empty()).collect();
    let extra = if extra.is_empty() { String::new() } else { format!(" ({})", extra.join(", ")) };
    let mut lines = vec![format!("Ort: {}{extra}", short(&sc.name, 60))];
    if let Some(about) = sc.extra.get("about").and_then(Value::as_str).filter(|a| !a.trim().is_empty()) {
        lines.push(short(about, 240));
    }
    let heroes: Vec<String> = who(state, "pc").iter().map(|h| short(&h.0.name, 40)).collect();
    if !heroes.is_empty() {
        lines.push(format!("Helden: {}", heroes.join(", ")));
    }
    lines.join("\n")
}

/// Die letzten öffentlichen Zeilen des Protokolls
fn recent_events(state: &Campaign, max: usize) -> Vec<String> {
    let mut entries: Vec<_> = state.log.values().filter(|e| !e.hidden && e.to.is_none() && e.kind != "sys" && e.roll.is_none() && !e.text.trim().is_empty()).collect();
    entries.sort_by_key(|e| e.n);
    entries.iter().rev().take(max).rev().map(|e| format!("{}: {}", short(&e.name, 40), short(&e.text, 150))).collect()
}

/// Was die KI zum Vorschlagen wissen darf – nur die Spielleitung liest das Ergebnis.
pub fn brief(state: &Campaign) -> String {
    let mut lines = vec![place(state)];
    if let Some(n) = state.story.nodes.get(&state.story.current) {
        let fill = |t: &str| pnp_core::story::fill_vars(t, &state.story.vars);
        lines.push(format!("Abschnitt des Abenteuers: {}. {}", short(&fill(&n.title), 80), short(&fill(&n.text), 260)));
        if !n.gm.trim().is_empty() {
            lines.push(format!("Hintergrund (nur für dich, nicht aussprechen): {}", short(&n.gm, 160)));
        }
    }
    let folk: Vec<String> = who(state, "npc")
        .iter()
        .take(6)
        .map(|(c, _)| {
            let note: Vec<String> = [short(&c.desc, 50), c.ai.as_ref().map_or_else(String::new, |a| a.attitude.clone())].into_iter().filter(|x| !x.is_empty()).collect();
            match note.is_empty() {
                true => short(&c.name, 40),
                false => format!("{} ({})", short(&c.name, 40), note.join(", ")),
            }
        })
        .collect();
    if !folk.is_empty() {
        lines.push(format!("Anwesende: {}", folk.join("; ")));
    }
    let mut quests: Vec<_> = state.quests.values().filter(|q| q.state == "open").collect();
    quests.sort_by(|a, b| b.n.total_cmp(&a.n));
    if !quests.is_empty() {
        let quests: Vec<String> = quests.iter().take(3).map(|q| format!("{}: {}", short(&q.title, 60), short(&q.text, 100))).collect();
        lines.push(format!("Offene Aufgaben: {}", quests.join("; ")));
    }
    if state.combat.on {
        lines.push("Gerade wird gekämpft.".into());
    }
    let events = recent_events(state, 5);
    if !events.is_empty() {
        lines.push(format!("Zuletzt geschehen:\n{}", events.join("\n")));
    }
    lines.join("\n")
}

/* ───── Vorlagen ohne Modell ───── */

fn pick(list: &[&str], n: u32) -> String {
    list[n as usize % list.len()].to_string()
}

/// Unerwartetes, das überall passen könnte
pub const INCIDENTS: [&str; 10] = [
    "Irgendwo ganz in der Nähe zerbricht Glas. Danach ist es für einen Augenblick totenstill.",
    "Draußen ertönt dreimal ein Horn. Niemand hier scheint zu wissen, was das bedeutet.",
    "Ein Rabe landet direkt vor euch, legt einen rostigen Schlüssel ab und fliegt wortlos davon.",
    "Ein Kind kommt atemlos angerannt und ruft, ihr müsst sofort kommen.",
    "Plötzlich erlöschen alle Flammen zugleich und flackern erst nach einem langen Atemzug wieder auf.",
    "Unter euren Füßen grollt es. Staub rieselt herab, und irgendwo quietscht ein Scharnier.",
    "Ein Fremder stürzt herein, sieht euch an, flüstert „Zu spät“ und bricht zusammen.",
    "In der Ferne beginnt eine Glocke zu läuten, obwohl es dafür keine Stunde gibt.",
    "Jemand ruft laut euren Namen – doch als ihr euch umdreht, ist niemand da.",
    "Ein beißender Geruch von Rauch zieht heran. Irgendwo brennt etwas.",
];

/// Die handgeschriebenen Sätze zu einem Angebot
pub fn sentence(state: &Campaign, offer: &Offer, n: u32) -> String {
    let name = |cid: &str| state.chars.get(cid).map_or_else(|| "Jemand".to_string(), |c| c.name.clone());
    match &offer.mv {
        Some(Move::Npc { npc, act, hero }) => {
            let (who, hero) = (name(npc), name(hero));
            match act {
                Act::Go(_) if state.chars.get(npc).is_some_and(|c| c.kind == "monster") => format!("Ein leises Scharren: {who} kommt langsam näher und lässt euch nicht aus den Augen."),
                Act::Go(_) => pick(&[&format!("{who} löst sich aus dem Hintergrund und kommt auf {hero} zu."), &format!("{who} steht auf und tritt zu {hero}.")], n),
                Act::Attitude(a) if a == "freundlich" => format!("{who} scheint aufzutauen und nickt euch freundlich zu."),
                Act::Attitude(_) => format!("{who} mustert euch plötzlich mit unverhohlenem Misstrauen."),
                Act::Move(_) => format!("{who} weicht langsam zurück und behält dabei den Ausgang im Blick."),
                Act::Door => format!("{who} geht zur Tür und zieht sie auf."),
                Act::Shop => format!("{who} breitet Waren vor euch aus und wartet."),
                Act::Give { name: item, .. } => format!("{who} drückt {hero} etwas in die Hand: {item}."),
                Act::Fight => format!("{who} zieht ohne Vorwarnung die Waffe!"),
                _ => format!("{who} wendet sich an euch."),
            }
        }
        Some(Move::Talk { a, b }) => format!("{} und {} stecken die Köpfe zusammen und beginnen zu reden.", name(a), name(b)),
        Some(Move::Weather { weather, .. }) => match *weather {
            "rain" => pick(&["Ein Grollen rollt heran, und kurz darauf prasselt Regen herab.", "Dicke Tropfen klatschen nieder. Es beginnt in Strömen zu regnen."], n),
            "storm" => pick(&["Der Wind heult auf, und ein Blitz zerreißt den Himmel.", "Ein Gewitter bricht los. Der Donner lässt alles erzittern."], n),
            _ => "Dichter Nebel kriecht heran und verschluckt alles, was weiter als ein paar Schritte entfernt ist.".into(),
        },
        Some(Move::Tint { .. }) => "Mit einem Schlag wird es dunkel. Nur ein schwacher Schimmer bleibt euch.".into(),
        Some(Move::Door { open: true, .. }) => "Mit einem lauten Knall fliegt die Tür auf.".into(),
        Some(Move::Door { .. }) => "Die Tür fällt krachend ins Schloss.".into(),
        Some(Move::Reveal { scene, token }) => {
            let thing = state.scenes.get(scene).and_then(|s| s.tokens.get(token)).map_or_else(|| "etwas".into(), |t| thing_name(state, t));
            match offer.cat {
                Category::Trouble => format!("Etwas bricht aus seinem Versteck hervor: {thing}!"),
                _ => format!("Euer Blick fällt auf etwas, das ihr bisher übersehen habt: {thing}."),
            }
        }
        Some(Move::Way { .. }) => "Hinter Spinnweben und Staub zeichnet sich ein Durchgang ab, den ihr bisher übersehen habt.".into(),
        Some(Move::Handout { id }) => format!("Zwischen altem Kram findet ihr etwas: {}.", state.handouts.get(id).map_or("einen Fund", |h| h.title.as_str())),
        Some(Move::Check { what, .. }) => match *what {
            "reflex" => "Über euch knirscht es bedrohlich. Schnell – zur Seite!".into(),
            "wille" => "Ein kalter Schauer kriecht euch den Rücken hinauf, als hätte jemand euren Namen geflüstert.".into(),
            _ => pick(&["Irgendetwas hier stimmt nicht. Seht genau hin.", "Aus dem Augenwinkel erhascht ihr eine Bewegung, die nicht sein dürfte."], n),
        },
        Some(Move::Fight) => format!("{} stürzt sich mit einem Fauchen auf euch!", who(state, "monster").first().map_or("Etwas", |f| f.0.name.as_str())),
        None => match offer.cat {
            Category::Trouble => pick(&INCIDENTS, n),
            Category::Figure => match &offer.speaker {
                Some(cid) => format!("{} räuspert sich und wendet sich an euch.", name(cid)),
                None => "Ein Fremder tritt aus dem Halbdunkel und sieht sich suchend um.".into(),
            },
            Category::Discovery => pick(
                &["Im Staub entdeckt ihr frische Fußspuren, die hier nicht hingehören.", "Halb verborgen liegt ein zerknitterter Zettel am Boden. Die Schrift ist verwischt, ein Wort lässt sich noch lesen: heute.", "An der Wand fällt euch ein frisch eingeritztes Zeichen auf, das ihr nicht kennt."],
                n,
            ),
        },
    }
}

/// Ein Zuruf der Figur passt als „das sagt sie dabei“
fn words(state: &Campaign, offer: &Offer, n: u32) -> String {
    let speaks = match &offer.mv {
        None => true,
        Some(Move::Npc { act, .. }) => matches!(act, Act::Go(_) | Act::Shop),
        _ => false,
    };
    offer.speaker.as_ref().filter(|_| speaks).and_then(|cid| state.chars.get(cid)).map_or_else(String::new, |c| life_data::call(c, None, n))
}

fn idea(state: &Campaign, offer: Offer, n: u32) -> Idea {
    let (text, says) = (sentence(state, &offer, n), words(state, &offer, n));
    Idea { offer, text, says, ai: false }
}

/// Je Art ein Vorschlag aus den Angeboten; was eben erst vorgeschlagen war (`recent`), kommt später wieder dran.
pub fn suggest(state: &Campaign, offers: &[Vec<Offer>; 3], recent: &[String], n: u32) -> Vec<Idea> {
    let chosen = offers.iter().filter_map(|list| {
        let fresh = |o: &&Offer| !recent.contains(&o.key);
        let real = |o: &&Offer| o.mv.is_some() || o.speaker.is_some();
        list.iter().filter(real).find(fresh).or_else(|| list.iter().find(fresh)).or_else(|| list.first())
    });
    chosen.map(|o| idea(state, o.clone(), n)).collect()
}

fn norm(s: &str) -> String {
    let s = s.to_lowercase().replace('ä', "ae").replace('ö', "oe").replace('ü', "ue").replace('ß', "ss");
    s.chars().filter(|c| c.is_alphanumeric()).collect()
}

/// Aus der Antwort des Modells werden geprüfte Vorschläge; wo sie nichts Brauchbares sagt, bleibt die Vorlage.
pub fn from_model(state: &Campaign, offers: &[Vec<Offer>; 3], base: &[Idea], raw: &[RawIdea], n: u32) -> Vec<Idea> {
    base.iter()
        .map(|old| {
            let cat = old.offer.cat as usize;
            let found = raw.iter().find(|r| r.kind == cat && r.text.chars().count() >= 12).and_then(|r| {
                let want = norm(&r.choice);
                let hit = |o: &&Offer| norm(&o.key) == want || norm(&o.label) == want;
                let near = |o: &&Offer| want.len() >= 6 && (norm(&o.key).starts_with(&want) || want.starts_with(&norm(&o.key)));
                offers[cat].iter().find(hit).or_else(|| offers[cat].iter().find(near)).map(|o| (o.clone(), r))
            });
            let Some((offer, r)) = found else { return old.clone() };
            let says = match &offer.speaker {
                Some(_) if !r.says.is_empty() => cut(&r.says, 160),
                _ => words(state, &offer, n),
            };
            Idea { offer, text: cut(&r.text, 320), says, ai: true }
        })
        .collect()
}

/// Ein unerwarteter Zwischenfall: Welches Angebot es trifft, entscheidet hier der Zufall.
pub fn incident(state: &Campaign, recent: &[String], seed: u32) -> Idea {
    let mut rng = seeded(seed);
    let mut pool: Vec<Offer> = offers(state, seed).into_iter().flatten().filter(|o| !recent.contains(&o.key) && o.mv.as_ref().is_some_and(|m| !matches!(m, Move::Talk { .. } | Move::Npc { .. }))).collect();
    shuffle(&mut pool, &mut rng);
    // oft genug auch reine Erzählung: Nicht jeder Zwischenfall ändert die Karte
    match pool.into_iter().next().filter(|_| rng() < 0.65) {
        Some(offer) => idea(state, offer, seed),
        None => {
            let text = INCIDENTS[((rng() * INCIDENTS.len() as f64) as usize).min(INCIDENTS.len() - 1)];
            let offer = Offer { cat: Category::Trouble, key: text.chars().take(20).collect(), label: "Zwischenfall".into(), mv: None, speaker: None };
            Idea { offer, text: text.into(), says: String::new(), ai: false }
        }
    }
}

/// Was das Modell zum Zwischenfall ausschmücken soll
pub fn incident_event(idea: &Idea) -> String {
    match idea.offer.mv {
        Some(_) => idea.offer.label.clone(),
        None => idea.text.clone(),
    }
}

/* ───── Gespräche ───── */

#[derive(Debug, Clone, PartialEq)]
pub struct Dialog {
    pub a: String,
    pub b: String,
    /// (Figur, Satz)
    pub lines: Vec<(String, String)>,
    pub ai: bool,
}

/// Was andere von der Figur mitbekommen – nichts von Wissen, Ziel oder Geheimnis: Das Gespräch hören alle.
pub fn about(state: &Campaign, cid: &str) -> String {
    let Some(c) = state.chars.get(cid) else { return String::new() };
    let persona = c.ai.as_ref().map_or_else(String::new, |a| short(&a.persona, 180));
    let attitude = c.ai.as_ref().map_or_else(String::new, |a| a.attitude.clone());
    let attitude = if attitude.is_empty() { String::new() } else { format!("zu den Helden {attitude}") };
    let parts: Vec<String> = [around::identity(c), short(&c.desc, 100), persona, attitude].into_iter().filter(|x| !x.is_empty()).collect();
    parts.join(", ")
}

/// Ohne Modell: ein kurzer Wortwechsel aus Vorlagen
pub fn fallback_dialog(state: &Campaign, a: &str, b: &str, topic: &str, n: u32) -> Dialog {
    const PLAIN: [[&str; 4]; 4] = [
        ["Schon gemerkt? Seit heute liegt etwas in der Luft.", "Du siehst wieder Gespenster.", "Warte ab. Du wirst noch an mich denken.", "Wenn es so weit ist, sag Bescheid. Bis dahin habe ich zu tun."],
        ["Die Fremden da drüben sehen aus, als suchten sie etwas.", "Dann sollen sie fragen und nicht so starren.", "Vielleicht bringt ihr Besuch ja Glück.", "Oder Ärger. Meistens ist es Ärger."],
        ["Hast du heute Nacht auch schlecht geschlafen?", "Kein Auge zugetan. Dieses Geräusch hörte nicht auf.", "Also habe ich es mir nicht eingebildet.", "Leider nicht. Und ich will gar nicht wissen, was es war."],
        ["Du schuldest mir noch eine Antwort.", "Nicht hier, wo jeder mithören kann.", "Dann wann? Ich warte nicht ewig.", "Heute Abend. Und jetzt lächle, als wäre nichts."],
    ];
    let topic = short(topic, 80);
    let lines: Vec<String> = if topic.is_empty() {
        PLAIN[n as usize % PLAIN.len()].iter().map(|s| s.to_string()).collect()
    } else {
        let mut head = topic.clone();
        if let Some(c) = head.get(..1) {
            head.replace_range(..c.len(), &c.to_uppercase());
        }
        [
            format!("{head} – was hältst du davon?"),
            "Nicht viel Gutes, wenn du mich fragst.".into(),
            "Ich auch nicht. Irgendwer weiß mehr, als er zugibt.".into(),
            "Dann halt die Augen offen, und rede leiser.".into(),
        ]
        .into()
    };
    let known = |id: &str| state.chars.contains_key(id);
    let lines = lines.into_iter().enumerate().map(|(i, t)| (if i % 2 == 0 { a } else { b }.to_string(), t)).filter(|l| known(&l.0)).collect();
    Dialog { a: a.into(), b: b.into(), lines, ai: false }
}

/// Sätze des Modells (spricht B?, Satz) zu einem Gespräch
pub fn dialog_from(a: &str, b: &str, raw: &[(bool, String)]) -> Dialog {
    let lines = raw.iter().map(|(second, text)| (if *second { b } else { a }.to_string(), cut(text, 180))).collect();
    Dialog { a: a.into(), b: b.into(), lines, ai: true }
}

/// Was sich die Figuren merken, wenn das Gespräch zu Ende ist
pub fn remember(state: &Campaign, a: &str, b: &str, said: &[(String, String)]) -> Vec<Value> {
    let Some(opening) = said.first() else { return Vec::new() };
    let name = |id: &str| state.chars.get(id).map_or_else(|| "jemandem".into(), |c| c.name.clone());
    let note = |me: &str, other: &str| {
        let text = format!("Unterhielt sich mit {}. {} begann: {}", name(other), name(&opening.0), short(&opening.1, 100));
        let deed = Deed { id: 0, npc: me.into(), pid: "gm".into(), hero: String::new(), private: false, act: Act::Remember(text) };
        deeds::plan(state, &deed).map(|p| p.actions).unwrap_or_default()
    };
    note(a, b).into_iter().chain(note(b, a)).collect()
}

#[cfg(test)]
#[path = "regie_tests.rs"]
mod tests;
