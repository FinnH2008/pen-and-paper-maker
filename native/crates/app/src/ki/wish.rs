//! Freie Spieleraktionen beim Gastgeber. Welche Folgen ein Vorhaben haben kann, bietet allein das Spiel an
//! ([`offer`]); Modell und Spielleitung wählen nur daraus. Beim Eintreten wird jede Folge noch einmal gegen den
//! Spielstand geprüft. Ohne Modell schlägt [`guess`] nach Stichwörtern vor.
use super::walk::{self, cell_of, centre, steps, walking, Cell};
use pnp_core::data::terrain;
use pnp_core::proben::{self, door_key};
use pnp_core::util::{cut, random};
use pnp_core::vision::cell;
use pnp_core::wish::Wish;
use pnp_core::{Actor, Campaign, Char, Env, Scene, Token};
use pnp_rules::probe::{check_name, DIFFICULTIES};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

/// Worauf sich das Vorhaben richtet
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Aim {
    #[default]
    Nothing,
    Token(String),
    Cell(i64, i64),
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Check {
    pub kind: String,
    pub what: String,
    /// Lage, für die Fähigkeiten von selbst gelten
    #[serde(default)]
    pub tag: String,
    pub dc: i32,
    #[serde(default)]
    pub secret: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Plan {
    pub aim: Aim,
    /// `None`: gelingt ohne Würfeln
    pub check: Option<Check>,
    pub success: Vec<Effect>,
    pub failure: Vec<Effect>,
    /// was die Spielleitung selbst dazu erzählen will; leer: aus den eingetretenen Folgen
    pub ok_text: String,
    pub fail_text: String,
}

/// Feste Stärken – andere Zahlen gibt es nicht.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Level {
    Small,
    Medium,
    Big,
}

impl Level {
    fn formula(self) -> &'static str {
        match self {
            Level::Small => "1d4",
            Level::Medium => "1d8",
            Level::Big => "2d6",
        }
    }

    fn name(self) -> &'static str {
        match self {
            Level::Small => "klein, 1W4",
            Level::Medium => "mittel, 1W8",
            Level::Big => "groß, 2W6",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "art", rename_all = "lowercase")]
pub enum Effect {
    OpenDoor { x: i64, y: i64 },
    Through { x: i64, y: i64 },
    OpenChest { token: String },
    Approach { token: String, x: i64, y: i64 },
    Hide,
    Retreat,
    Alarm,
    Distract { npc: String },
    Flee { npc: String },
    Attitude { npc: String, to: String },
    Damage { who: String, level: Level },
    Heal { who: String, level: Level },
    Cond { who: String, cond: String },
    TakeItem { from: String, item: String },
    TakeSilver { from: String, n: u32 },
    LoseItem { item: String },
    GiveItem { to: String, item: String },
    Reveal,
    ClearFog,
    Handout { id: String },
    Fight,
}

/// Ein Angebot des Spiels
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Choice {
    pub effect: Effect,
    /// kurzer Name für die KI
    pub key: String,
    pub label: String,
    /// wird der KI genannt (Geheimes nie)
    pub model: bool,
}

const CONDS: [(&str, &str); 4] = [("liegend", "liegt am Boden"), ("benommen", "ist benommen"), ("veraengstigt", "ist verängstigt"), ("gepackt", "steckt fest")];
/// So viel Silber höchstens auf einmal aus fremder Tasche
const SILVER_TAKE: u32 = 20;
/// So weit reicht Lärm (Felder)
const NOISE: i64 = 10;

fn is_foe(c: &Char) -> bool {
    c.kind == "npc" || c.kind == "monster"
}

/// Von den Spielern zu sehen: nicht versteckt und nicht im Nebel
fn seen(scene: &Scene, t: &Token) -> bool {
    let (x, y) = cell_of(t);
    !t.hidden && (scene.fog.mode == "off" || cell(&scene.fog.rows, x, y) == Some('1'))
}

pub fn door_state(scene: &Scene, at: Cell) -> Option<&'static str> {
    cell(&scene.rows, at.0, at.1).and_then(|ch| terrain().get(&ch)).and_then(|t| t.door.as_deref())
}

fn actor<'a>(state: &'a Campaign, w: &Wish) -> Option<(&'a Scene, &'a Token)> {
    let sc = state.scenes.get(&w.scene)?;
    let me = sc.tokens.values().find(|t| t.char == w.char && t.layer != "prop")?;
    Some((sc, me))
}

fn name_of(state: &Campaign, cid: &str) -> String {
    state.chars.get(cid).map_or_else(|| "?".into(), |c| c.name.clone())
}

fn token_name(state: &Campaign, t: &Token) -> String {
    let name = if t.name.is_empty() { state.chars.get(&t.char).map_or("", |c| c.name.as_str()) } else { &t.name };
    match name {
        "" if t.loot.is_some() => "die Kiste".into(),
        "" => "das Ding".into(),
        n => cut(n, 40),
    }
}

/// Die Figur, auf die gezielt wird (nicht die handelnde selbst)
fn target<'a>(state: &'a Campaign, w: &Wish, aim: &Aim) -> Option<(&'a Token, &'a Char)> {
    let Aim::Token(id) = aim else { return None };
    let t = state.scenes.get(&w.scene)?.tokens.get(id)?;
    let c = state.chars.get(&t.char).filter(|c| c.id != w.char && t.layer != "prop")?;
    Some((t, c))
}

/* ───── Worum geht es? ───── */

fn mentions(text: &str, words: &[&str]) -> bool {
    const PREFIXES: [&str; 9] = ["ab", "an", "auf", "aus", "ein", "um", "durch", "weg", "hoch"];
    let said: Vec<String> = text
        .split(|c: char| !c.is_alphanumeric())
        .flat_map(|w| {
            // „abzulenken“ meint „ablenken“
            let joined = PREFIXES.iter().find_map(|p| Some(format!("{p}{}", w.strip_prefix(p)?.strip_prefix("zu")?)));
            std::iter::once(w.to_string()).chain(joined)
        })
        .collect();
    words.iter().any(|w| match w.strip_prefix('=') {
        Some(exact) => said.iter().any(|x| x == exact),
        // sonst: irgendein Wort beginnt so
        None => said.iter().any(|x| x.starts_with(w)),
    })
}

/// Kommt ein Wort des Namens (ab vier Buchstaben) im Text vor – auch als Endung („Wolf“ für den Grauwolf)?
fn named(text: &str, name: &str) -> bool {
    let name = name.to_lowercase();
    let long = |w: &&str| w.chars().count() >= 4 && !["eine", "einer", "alte", "alter", "große", "kleine"].contains(w);
    let parts: Vec<&str> = name.split(|c: char| !c.is_alphanumeric()).filter(long).collect();
    parts.iter().any(|w| text.contains(w)) || text.split(|c: char| !c.is_alphanumeric()).filter(long).any(|said| parts.iter().any(|w| w.ends_with(said)))
}

/// Ohne Rechtsklick: das Ziel aus dem Gesagten erraten (nur Sichtbares).
pub fn aim_of(state: &Campaign, w: &Wish) -> Aim {
    let Some(sc) = state.scenes.get(&w.scene) else { return Aim::Nothing };
    if sc.tokens.get(&w.token).is_some() {
        return Aim::Token(w.token.clone());
    }
    if let Some((x, y)) = w.cell {
        return Aim::Cell(x, y);
    }
    let text = w.text.to_lowercase();
    let here = actor(state, w).map(|a| cell_of(a.1));
    let near = |c: Cell| here.map_or(0, |h| steps(h, c));
    let others = || sc.tokens.values().filter(|t| t.char != w.char && seen(sc, t));
    let by_name = others().filter(|t| named(&text, &t.name) || state.chars.get(&t.char).is_some_and(|c| named(&text, &c.name))).min_by_key(|t| near(cell_of(t)));
    if let Some(t) = by_name {
        return Aim::Token(t.id.clone());
    }
    if mentions(&text, &["tür", "=tor", "pforte", "gitter", "portal"]) {
        let door = (0..sc.h as i64).flat_map(|y| (0..sc.w as i64).map(move |x| (x, y))).filter(|c| door_state(sc, *c).is_some() && near(*c) <= 10).min_by_key(|c| (door_state(sc, *c) == Some("open"), near(*c)));
        if let Some((x, y)) = door {
            return Aim::Cell(x, y);
        }
    }
    if mentions(&text, &["truhe", "kiste", "fass", "fässer", "schrank", "sarg", "sarkophag", "beutel", "regal", "schatulle"]) {
        if let Some(t) = others().filter(|t| t.loot.is_some() && near(cell_of(t)) <= 10).min_by_key(|t| near(cell_of(t))) {
            return Aim::Token(t.id.clone());
        }
    }
    if mentions(&text, &["wach", "wächter", "posten", "wirt", "händler", "mann", "frau", "kerl", "=ihn", "=ihm", "goblin", "räuber", "bandit", "skelett", "monster", "gegner", "feind"]) {
        let who = others().filter(|t| state.chars.get(&t.char).is_some_and(is_foe) && near(cell_of(t)) <= 12).min_by_key(|t| near(cell_of(t)));
        if let Some(t) = who {
            return Aim::Token(t.id.clone());
        }
    }
    Aim::Nothing
}

/// „Tür (verschlossen)“, „Jost“ …
pub fn aim_label(state: &Campaign, w: &Wish, aim: &Aim) -> String {
    let sc = state.scenes.get(&w.scene);
    match aim {
        Aim::Nothing => "nichts Bestimmtes".into(),
        Aim::Token(id) => sc.and_then(|s| s.tokens.get(id)).map_or_else(|| "nichts Bestimmtes".into(), |t| {
            let lock = t.loot.as_ref().map_or("", |l| match l.state.as_str() {
                "locked" => " (verschlossen)",
                "open" => " (offen)",
                _ => " (zu)",
            });
            format!("{}{lock}", token_name(state, t))
        }),
        Aim::Cell(x, y) => match sc.and_then(|s| door_state(s, (*x, *y))) {
            Some("locked") => "Tür (verschlossen)".into(),
            Some("closed") => "Tür (zu)".into(),
            Some(_) => "Tür (offen)".into(),
            None => "eine Stelle auf der Karte".into(),
        },
    }
}

/// Ziele zur Auswahl für die Spielleitung: Figuren und Dinge in der Nähe, die nächste Tür
pub fn aims(state: &Campaign, w: &Wish) -> Vec<(Aim, String)> {
    let Some(sc) = state.scenes.get(&w.scene) else { return Vec::new() };
    let here = actor(state, w).map(|a| cell_of(a.1));
    let near = |c: Cell| here.map_or(0, |h| steps(h, c));
    let mut list: Vec<(i64, Aim)> = sc.tokens.values().filter(|t| t.char != w.char && near(cell_of(t)) <= 14).map(|t| (near(cell_of(t)), Aim::Token(t.id.clone()))).collect();
    let doors = (0..sc.h as i64).flat_map(|y| (0..sc.w as i64).map(move |x| (x, y))).filter(|c| door_state(sc, *c).is_some() && near(*c) <= 10);
    list.extend(doors.map(|c| (near(c), Aim::Cell(c.0, c.1))));
    list.sort_by_key(|a| a.0);
    let mut out = vec![(Aim::Nothing, "nichts Bestimmtes".to_string())];
    out.extend(list.into_iter().take(14).map(|(_, a)| {
        let label = aim_label(state, w, &a);
        (a, label)
    }));
    if let Some((x, y)) = w.cell.filter(|c| door_state(sc, *c).is_none()) {
        out.push((Aim::Cell(x, y), "die angeklickte Stelle".into()));
    }
    out
}

/* ───── Angebot ───── */

fn key(word: &str, name: &str) -> String {
    let name: String = name.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join("_");
    if name.is_empty() {
        word.to_string()
    } else {
        format!("{word}_{}", cut(&name, 30))
    }
}

/// Verborgenes in der Nähe
fn hidden_near(state: &Campaign, w: &Wish, aim: &Aim) -> Vec<(String, String)> {
    let Some(sc) = state.scenes.get(&w.scene) else { return Vec::new() };
    let Some(at) = spot(state, w, aim) else { return Vec::new() };
    sc.tokens.values().filter(|t| t.hidden && t.char != w.char && steps(at, cell_of(t)) <= 6).take(4).map(|t| (t.id.clone(), token_name(state, t))).collect()
}

/// Wo es passiert: beim Ziel, sonst bei der Figur
fn spot(state: &Campaign, w: &Wish, aim: &Aim) -> Option<Cell> {
    match aim {
        Aim::Cell(x, y) => Some((*x, *y)),
        Aim::Token(id) => state.scenes.get(&w.scene).and_then(|s| s.tokens.get(id)).map(cell_of),
        Aim::Nothing => actor(state, w).map(|a| cell_of(a.1)),
    }
}

/// Felder im Nebel rund um die Stelle
fn fogged(scene: &Scene, at: Cell) -> Vec<f64> {
    if scene.fog.mode == "off" {
        return Vec::new();
    }
    let mut out = Vec::new();
    for y in (at.1 - 4).max(0)..=(at.1 + 4).min(scene.h as i64 - 1) {
        for x in (at.0 - 4).max(0)..=(at.0 + 4).min(scene.w as i64 - 1) {
            if cell(&scene.fog.rows, x, y) != Some('1') {
                out.extend([x as f64, y as f64]);
            }
        }
    }
    out
}

/// Alles, was dieses Vorhaben an Folgen haben darf.
pub fn offer(state: &Campaign, w: &Wish, aim: &Aim) -> Vec<Choice> {
    let Some(me) = state.chars.get(&w.char) else { return Vec::new() };
    let mut out: Vec<Choice> = Vec::new();
    let mut add = |effect: Effect, key: String, label: String, model: bool| {
        if !out.iter().any(|c| c.effect == effect) {
            out.push(Choice { effect, key, label, model });
        }
    };
    let text = w.text.to_lowercase();
    let name = cut(&me.name, 40);
    let sc = state.scenes.get(&w.scene);
    let here = actor(state, w);
    // im Kampf zieht man nur in seinem Zug
    let mobile = here.is_some() && !state.combat.on;
    let theirs = target(state, w, aim);
    let foe = theirs.filter(|t| is_foe(t.1));
    let pc = theirs.filter(|t| t.1.kind == "pc");

    if let (Aim::Cell(x, y), Some(sc)) = (aim, sc) {
        match door_state(sc, (*x, *y)) {
            Some(door) => {
                if door != "open" {
                    add(Effect::OpenDoor { x: *x, y: *y }, "tür_auf".into(), "Die Tür geht auf".into(), true);
                }
                if mobile {
                    add(Effect::Through { x: *x, y: *y }, "hindurch".into(), format!("{name} geht durch die Tür"), true);
                }
            }
            None if mobile => add(Effect::Approach { token: String::new(), x: *x, y: *y }, "hingehen".into(), format!("{name} gelangt dorthin"), true),
            None => {}
        }
    }
    if let (Aim::Token(id), Some(sc)) = (aim, sc) {
        if let Some(t) = sc.tokens.get(id).filter(|t| t.char != w.char) {
            let thing = token_name(state, t);
            if t.loot.as_ref().is_some_and(|l| l.state != "open") {
                add(Effect::OpenChest { token: id.clone() }, "truhe_auf".into(), format!("{thing} geht auf"), true);
            }
            if mobile {
                let (x, y) = cell_of(t);
                add(Effect::Approach { token: id.clone(), x, y }, "hingehen".into(), format!("{name} gelangt zu: {thing}"), true);
            }
        }
    }
    if mobile {
        add(Effect::Hide, "verstecken".into(), format!("{name} verschwindet außer Sicht"), true);
        add(Effect::Retreat, "zurückweichen".into(), format!("{name} weicht zurück"), false);
    }
    let others = here.is_some_and(|(sc, t)| sc.tokens.values().any(|o| o.id != t.id && steps(cell_of(o), cell_of(t)) <= NOISE && state.chars.get(&o.char).is_some_and(is_foe)));
    if others {
        add(Effect::Alarm, "alarm".into(), "Der Lärm lockt andere an".into(), true);
    }

    if let Some((_, c)) = foe {
        let who = cut(&c.name, 40);
        let id = c.id.clone();
        if !state.combat.on {
            add(Effect::Distract { npc: id.clone() }, "ziel_abgelenkt".into(), format!("{who} ist abgelenkt und geht beiseite"), true);
            add(Effect::Flee { npc: id.clone() }, "ziel_flieht".into(), format!("{who} flieht"), true);
        }
        if c.ai.is_some() {
            for (to, label) in [("freundlich", "wird freundlich"), ("misstrauisch", "wird misstrauisch"), ("feindlich", "wird feindlich")] {
                add(Effect::Attitude { npc: id.clone(), to: to.into() }, format!("ziel_{to}"), format!("{who} {label}"), true);
            }
        }
        for (cond, label) in CONDS {
            add(Effect::Cond { who: id.clone(), cond: cond.into() }, format!("ziel_{cond}"), format!("{who} {label}"), cond != "gepackt");
        }
        for (level, word) in [(Level::Small, "klein"), (Level::Medium, "mittel"), (Level::Big, "groß")] {
            add(Effect::Damage { who: id.clone(), level }, format!("ziel_schaden_{word}"), format!("{who} nimmt Schaden ({})", level.name()), level != Level::Big);
        }
        for (i, item) in c.items.values().filter(|i| i.cat != "skill" && i.qty >= 1.0).take(8).enumerate() {
            // der KI nur nennen, was gemeint sein kann – sonst erbeutet man Beliebiges
            let meant = named(&text, &item.name) || (i < 3 && mentions(&text, &["bestehl", "beraub", "taschendieb", "abnehm", "entreiß", "entwaffn"]));
            add(Effect::TakeItem { from: id.clone(), item: item.id.clone() }, key("nimm", &item.name), format!("{name} nimmt {who} ab: {}", cut(&item.name, 40)), meant);
        }
        let purse = pnp_rules::trade::purse(state, &id).min(SILVER_TAKE);
        if purse > 0 && me.kind == "pc" {
            let money = mentions(&text, &["silber", "geld", "münz", "gold", "börse", "beutel", "bestehl", "beraub", "taschendieb"]);
            add(Effect::TakeSilver { from: id.clone(), n: purse }, "nimm_silber".into(), format!("{name} erbeutet {purse} Silber von {who}"), money);
        }
    }
    if let Some((_, c)) = pc {
        let who = cut(&c.name, 40);
        for (level, word) in [(Level::Small, "klein"), (Level::Medium, "mittel")] {
            add(Effect::Heal { who: c.id.clone(), level }, format!("ziel_heilen_{word}"), format!("{who} wird geheilt ({})", level.name()), true);
            add(Effect::Damage { who: c.id.clone(), level }, format!("ziel_schaden_{word}"), format!("{who} nimmt Schaden ({})", level.name()), true);
        }
        add(Effect::Cond { who: c.id.clone(), cond: "liegend".into() }, "ziel_liegend".into(), format!("{who} liegt am Boden"), true);
    }

    let healing = mentions(&text, &["heil", "verbind", "verarzt", "versorg", "pfleg", "wunde", "verband"]);
    for (level, word) in [(Level::Small, "klein"), (Level::Medium, "mittel"), (Level::Big, "groß")] {
        add(Effect::Damage { who: w.char.clone(), level }, format!("schaden_{word}"), format!("{name} nimmt Schaden ({})", level.name()), level != Level::Big);
    }
    for (cond, label) in CONDS {
        add(Effect::Cond { who: w.char.clone(), cond: cond.into() }, cond.to_string(), format!("{name} {label}"), matches!(cond, "liegend" | "benommen"));
    }
    for (level, word) in [(Level::Small, "klein"), (Level::Medium, "mittel")] {
        add(Effect::Heal { who: w.char.clone(), level }, format!("heilen_{word}"), format!("{name} wird geheilt ({})", level.name()), healing && theirs.is_none());
    }
    for item in me.items.values().filter(|i| i.cat != "skill" && i.qty >= 1.0).take(16) {
        let said = named(&text, &item.name);
        add(Effect::LoseItem { item: item.id.clone() }, key("verliere", &item.name), format!("{name} verliert: {}", cut(&item.name, 40)), said && here.is_some());
        if let Some((_, c)) = theirs {
            add(Effect::GiveItem { to: c.id.clone(), item: item.id.clone() }, key("gib", &item.name), format!("{name} gibt {}: {}", cut(&c.name, 40), cut(&item.name, 40)), said);
        }
    }

    let secrets = hidden_near(state, w, aim);
    if !secrets.is_empty() {
        let names: Vec<&str> = secrets.iter().map(|s| s.1.as_str()).collect();
        add(Effect::Reveal, "entdecken".into(), format!("Verborgenes wird sichtbar: {}", names.join(", ")), true);
    }
    if let (Some(sc), Some(at)) = (sc, spot(state, w, aim)) {
        if !fogged(sc, at).is_empty() {
            add(Effect::ClearFog, "umgebung".into(), "Die Umgebung wird aufgedeckt".into(), true);
        }
    }
    for h in state.handouts.values().filter(|h| h.to.as_ref().is_none_or(|t| *t == pnp_core::state::Audience::None)).take(6) {
        add(Effect::Handout { id: h.id.clone() }, key("handout", &h.title), format!("Handout zeigen: {}", cut(&h.title, 40)), false);
    }
    let fightable = foe.is_some() || here.is_some_and(|(sc, t)| sc.tokens.values().any(|o| steps(cell_of(o), cell_of(t)) <= 8 && seen(sc, o) && state.chars.get(&o.char).is_some_and(|c| c.kind == "monster")));
    if fightable && !state.combat.on && w.scene == state.scene {
        add(Effect::Fight, "kampf".into(), "Ein Kampf beginnt".into(), true);
    }
    out
}

/// Wie die Folge heißt, auch wenn sie gerade nicht mehr geht
pub fn label(state: &Campaign, w: &Wish, aim: &Aim, effect: &Effect) -> String {
    offer(state, w, aim).into_iter().find(|c| c.effect == *effect).map_or_else(|| "geht gerade nicht (entfällt)".into(), |c| c.label)
}

/// Nur was zur Seite passt: Misslingen öffnet keine Türen, Gelingen schadet nicht der eigenen Figur.
fn fits_side(effect: &Effect, me: &str, good: bool) -> bool {
    use Effect::*;
    let own_harm = match effect {
        Damage { who, .. } | Cond { who, .. } => who == me,
        LoseItem { .. } => true,
        Attitude { to, .. } => to == "feindlich",
        _ => false,
    };
    let own_gain = match effect {
        OpenDoor { .. } | Through { .. } | OpenChest { .. } | Reveal | ClearFog | TakeItem { .. } | TakeSilver { .. } | Heal { .. } | GiveItem { .. } | Distract { .. } | Flee { .. } => true,
        Damage { who, .. } | Cond { who, .. } => who != me,
        Attitude { to, .. } => to == "freundlich",
        _ => false,
    };
    if good {
        !own_harm
    } else {
        !own_gain
    }
}

/// Wer durch eine Tür geht, muss sie erst öffnen.
fn open_first(state: &Campaign, w: &Wish, effects: &mut Vec<Effect>) {
    let Some(sc) = state.scenes.get(&w.scene) else { return };
    let Some((i, x, y)) = effects.iter().enumerate().find_map(|(i, e)| match e {
        Effect::Through { x, y } => Some((i, *x, *y)),
        _ => None,
    }) else {
        return;
    };
    let door = Effect::OpenDoor { x, y };
    if door_state(sc, (x, y)) != Some("open") && !effects.contains(&door) {
        effects.insert(i, door);
    }
}

/* ───── Vorschlag ohne Modell ───── */

pub fn dc_of(word: &str) -> i32 {
    let word = word.trim().to_lowercase();
    let found = DIFFICULTIES.iter().filter(|d| word.starts_with(&d.0.to_lowercase())).max_by_key(|d| d.0.len());
    found.map_or(15, |d| d.1)
}

/// Alle Proben zur Auswahl: (Art, Kennung, Name)
pub fn checks() -> Vec<(String, String, String)> {
    let mut out: Vec<(String, String, String)> = pnp_rules::probe::skills().into_iter().map(|s| ("fertigkeit".into(), s.0, s.1)).collect();
    out.push(("wahrnehmung".into(), "wahrnehmung".into(), "Wahrnehmung".into()));
    let attrs = ["kra", "ges", "zae", "ver", "gsp", "aus"].map(|a| ("attribut", a));
    let saves = ["zaeh", "reflex", "wille"].map(|s| ("rettung", s));
    out.extend(attrs.into_iter().chain(saves).map(|(k, w)| (k.to_string(), w.to_string(), check_name(k, w))));
    out
}

/// Stichwörter → Probe, Lage und Folgen (Namen aus dem Angebot). Die erste passende Zeile gilt.
type Rule = (&'static [&'static str], &'static str, &'static str, &'static [&'static str], &'static [&'static str]);
const RULES: &[Rule] = &[
    (&["knack", "dietrich", "schloss"], "fingerfertigkeit", "schloss", &["tür_auf", "truhe_auf"], &["alarm"]),
    (&["stehl", "stiehl", "klau", "mops", "stibitz", "taschendieb", "entwend"], "fingerfertigkeit", "", &["nimm_silber"], &["ziel_misstrauisch"]),
    (&["ablenk", "lenke", "täusch", "lüg", "bluff", "vorgauk", "reinleg"], "taeuschung", "", &["ziel_abgelenkt"], &["ziel_misstrauisch"]),
    (&["einschüchter", "bedroh", "droh", "anbrüll"], "einschuechtern", "", &["ziel_verängstigt"], &["ziel_feindlich"]),
    (&["überred", "überzeug", "verhandel", "feilsch", "beschwicht", "bitte", "schmeichel"], "diplomatie", "", &["ziel_freundlich"], &["ziel_misstrauisch"]),
    (&["tret", "tritt", "ramm", "aufbrech", "breche", "brich", "stemm", "hebel", "einschlag"], "athletik", "aufbrechen", &["tür_auf", "truhe_auf", "alarm"], &["alarm", "schaden_klein"]),
    (&["kletter", "erklimm", "hochzieh", "spring", "hangel"], "athletik", "klettern", &["hingehen"], &["liegend", "schaden_klein"]),
    (&["balancier", "rolle", "salto", "turn", "akroba", "ausweich"], "akrobatik", "balancieren", &["hingehen"], &["liegend"]),
    (&["schleich", "versteck", "verberg", "unbemerkt", "lautlos", "duck"], "heimlichkeit", "schleichen", &["verstecken"], &["alarm"]),
    (&["heil", "verbind", "verarzt", "versorg", "pfleg"], "heilkunde", "wunden", &["heilen_klein", "ziel_heilen_klein"], &[]),
    (&["spur", "fährte"], "ueberleben", "spuren", &["entdecken", "umgebung"], &[]),
    (&["such", "umschau", "umseh", "schau", "durchsuch", "lausch", "horch", "beobacht", "untersuch", "späh"], "wahrnehmung", "", &["entdecken", "umgebung"], &[]),
    (&["stoß", "stoße", "schubs", "umwerf", "packe", "ringe", "festhalt"], "athletik", "", &["ziel_liegend"], &["liegend"]),
    (&["magie", "zauber", "rune", "arkan"], "arkankunde", "magie", &["entdecken"], &[]),
    (&["sing", "tanz", "spiele", "musizier", "auftret", "jonglier"], "auftritt", "", &["ziel_freundlich"], &["ziel_misstrauisch"]),
];
/// Angriffe laufen über den Kampf, nicht über eine Probe
const ATTACK: &[&str] = &["greif", "angreif", "attack", "erstech", "stech", "schieß", "hau", "schlag"];

/// Vorschlag nach Stichwörtern: als Vorbelegung für die Spielleitung, auch ganz ohne KI.
pub fn guess(state: &Campaign, w: &Wish) -> Plan {
    let aim = aim_of(state, w);
    let offers = offer(state, w, &aim);
    let pick = |keys: &[&str], good: bool| -> Vec<Effect> { offers.iter().filter(|c| keys.contains(&c.key.as_str()) && fits_side(&c.effect, &w.char, good)).map(|c| c.effect.clone()).collect() };
    let text = w.text.to_lowercase();
    let mut plan = Plan { aim: aim.clone(), ..Plan::default() };
    let rule = RULES.iter().find(|r| mentions(&text, r.0));
    match rule {
        Some(&(_, what, tag, ok, fail)) => {
            let kind = if what == "wahrnehmung" { "wahrnehmung" } else { "fertigkeit" };
            plan.check = Some(Check { kind: kind.into(), what: what.into(), tag: tag.into(), dc: 15, secret: false });
            (plan.success, plan.failure) = (pick(ok, true), pick(fail, false));
        }
        None if mentions(&text, ATTACK) && offers.iter().any(|c| c.effect == Effect::Fight) => plan.success = vec![Effect::Fight],
        // nichts erkannt: nur erzählen, die Spielleitung kann eine Probe wählen
        None => {}
    }
    lock_dc(state, w, &mut plan);
    plan
}

/// Hat die Spielleitung dem Schloss Werte gegeben, gelten die.
fn lock_dc(state: &Campaign, w: &Wish, plan: &mut Plan) {
    let key = match &plan.aim {
        Aim::Cell(x, y) => door_key(&w.scene, *x, *y),
        Aim::Token(id) => id.clone(),
        Aim::Nothing => return,
    };
    let locked = match &plan.aim {
        Aim::Cell(x, y) => state.scenes.get(&w.scene).and_then(|s| door_state(s, (*x, *y))) == Some("locked"),
        Aim::Token(id) => state.scenes.get(&w.scene).and_then(|s| s.tokens.get(id)).and_then(|t| t.loot.as_ref()).is_some_and(|l| l.state == "locked"),
        Aim::Nothing => false,
    };
    let Some(check) = plan.check.as_mut().filter(|c| matches!(c.tag.as_str(), "schloss" | "aufbrechen")) else { return };
    let lock = proben::locks(state).get(&key).cloned().unwrap_or_default();
    let own = if check.tag == "schloss" { lock.pick } else { lock.force };
    if own > 0 {
        check.dc = own.clamp(5, 40);
    } else if locked {
        check.dc = check.dc.max(20);
    }
}

/// Hinweis für die Karte der Spielleitung, etwa auf eine Falle
pub fn warning(state: &Campaign, w: &Wish, aim: &Aim) -> Option<&'static str> {
    let key = match aim {
        Aim::Cell(x, y) => door_key(&w.scene, *x, *y),
        Aim::Token(id) => id.clone(),
        Aim::Nothing => return None,
    };
    proben::locks(state).get(&key).is_some_and(|l| l.trap).then_some("Achtung: Hier liegt eine Falle. Sie wird hierbei nicht von selbst ausgelöst.")
}

/* ───── Vorschlag des Modells ───── */

/// Antwort des Modells, wie gelesen
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Raw {
    pub check: String,
    pub difficulty: String,
    pub success: Vec<String>,
    pub failure: Vec<String>,
}

fn norm(s: &str) -> String {
    let s = s.to_lowercase().replace('ä', "ae").replace('ö', "oe").replace('ü', "ue").replace('ß', "ss");
    s.chars().filter(|c| c.is_alphanumeric()).collect()
}

/// Aus der Antwort wird ein geprüfter Vorschlag; wo sie nichts Brauchbares sagt, bleibt `base`.
pub fn from_model(state: &Campaign, w: &Wish, base: &Plan, raw: &Raw) -> Plan {
    let offers = offer(state, w, &base.aim);
    let pick = |words: &[String], good: bool| -> Vec<Effect> {
        let mut out: Vec<Effect> = Vec::new();
        for word in words.iter().map(|x| norm(x)).filter(|x| x.len() >= 4) {
            let found = offers.iter().filter(|c| c.model && fits_side(&c.effect, &w.char, good)).find(|c| norm(&c.key) == word || word.starts_with(&norm(&c.key)));
            if let Some(c) = found.filter(|c| out.len() < 3 && !out.contains(&c.effect)) {
                out.push(c.effect.clone());
            }
        }
        out
    };
    let mut plan = base.clone();
    let want = norm(&raw.check);
    if want.starts_with("keine") || want.starts_with("nein") {
        plan.check = None;
    } else if let Some((kind, what, _)) = checks().into_iter().filter(|c| !want.is_empty() && want.starts_with(&norm(&c.2))).max_by_key(|c| c.2.len()) {
        let tag = base.check.as_ref().filter(|c| c.what == what).map_or_else(String::new, |c| c.tag.clone());
        plan.check = Some(Check { kind, what, tag, dc: base.check.as_ref().map_or(15, |c| c.dc), secret: false });
    }
    if let Some(c) = plan.check.as_mut().filter(|_| !raw.difficulty.trim().is_empty()) {
        c.dc = dc_of(&raw.difficulty);
    }
    // „-“ heißt ausdrücklich: nichts. Fehlt die Zeile ganz, gilt der Vorschlag nach Stichwörtern.
    if !raw.success.is_empty() {
        plan.success = pick(&raw.success, true);
    }
    if !raw.failure.is_empty() {
        plan.failure = pick(&raw.failure, false);
    }
    if plan.check.is_none() {
        plan.failure.clear();
    }
    open_first(state, w, &mut plan.success);
    lock_dc(state, w, &mut plan);
    plan
}

/// Was die KI von der Lage weiß: nur Sichtbares.
pub fn brief(state: &Campaign, w: &Wish, aim: &Aim) -> String {
    let Some(sc) = state.scenes.get(&w.scene) else { return String::new() };
    let mut lines = vec![format!("Ort: {}", cut(&sc.name, 60))];
    if let Some(about) = sc.extra.get("about").and_then(Value::as_str).filter(|a| !a.trim().is_empty()) {
        lines.push(cut(about, 240));
    }
    let here = actor(state, w).map(|a| cell_of(a.1));
    let near = |t: &Token| here.is_none_or(|h| steps(h, cell_of(t)) <= 8);
    let describe = |c: &Char| {
        let attitude = c.ai.as_ref().map_or("", |a| a.attitude.as_str());
        let note = [cut(&c.desc, 70), attitude.to_string(), if c.kind == "monster" { "Gegner".into() } else { String::new() }];
        let note: Vec<String> = note.into_iter().filter(|n| !n.is_empty()).collect();
        match note.is_empty() {
            true => cut(&c.name, 40),
            false => format!("{} ({})", cut(&c.name, 40), note.join(", ")),
        }
    };
    let mut around: Vec<String> = sc
        .tokens
        .values()
        .filter(|t| t.char != w.char && seen(sc, t) && near(t))
        .filter_map(|t| match state.chars.get(&t.char) {
            Some(c) => Some(describe(c)),
            None => Some(cut(&t.name, 40)).filter(|n| !n.is_empty()),
        })
        .collect();
    around.sort();
    around.dedup();
    if !around.is_empty() {
        lines.push(format!("In der Nähe: {}", around.into_iter().take(10).collect::<Vec<_>>().join("; ")));
    }
    if state.combat.on {
        lines.push("Gerade wird gekämpft.".into());
    }
    let goal = match target(state, w, aim) {
        Some((_, c)) => describe(c),
        None => aim_label(state, w, aim),
    };
    lines.push(format!("Ziel: {goal}"));
    lines.join("\n")
}

/* ───── Eintreten ───── */

#[derive(Debug, Default, PartialEq)]
pub struct Outcome {
    pub actions: Vec<Value>,
    /// Wege: (Figur, Schritte)
    pub walks: Vec<(String, Vec<Value>)>,
    pub moods: Vec<(String, &'static str)>,
    /// was man ohnehin erfahren muss (Schaden, Beute, Funde)
    pub facts: Vec<String>,
    /// was geschah, für die Erzählung ohne Text
    pub also: Vec<String>,
    /// Folgen, die nicht mehr gingen
    pub skipped: usize,
}

/// Probeweise ausführen, damit spätere Wege die geöffnete Tür und neue Plätze kennen.
fn imagine(sim: &mut Campaign, action: &Value) -> bool {
    pnp_rules::fight::apply(sim, action, &Actor::Gm, &mut Env::new(), &|_, _| None).is_ok()
}

/// Die Aktionen zu den Folgen, gegen den jetzigen Stand geprüft.
pub fn resolve(state: &Campaign, w: &Wish, plan: &Plan, success: bool) -> Outcome {
    let mut effects = if success { plan.success.clone() } else { plan.failure.clone() };
    open_first(state, w, &mut effects);
    let offers = offer(state, w, &plan.aim);
    let mut out = Outcome::default();
    let mut sim = state.clone();
    let sid = w.scene.clone();
    let me = w.char.clone();
    let name = name_of(state, &me);
    let pc = |cid: &str| state.chars.get(cid).is_some_and(|c| c.kind == "pc");
    let set = |path: &[&str], value: Value| json!({ "type": "set", "path": path, "value": value });
    let item_name = |cid: &str, item: &str| state.chars.get(cid).and_then(|c| c.items.get(item)).map_or_else(String::new, |i| i.name.clone());
    for effect in &effects {
        if !offers.iter().any(|c| c.effect == *effect) {
            out.skipped += 1;
            continue;
        }
        // nur was wirklich geht, wird getan und erzählt
        let act = |out: &mut Outcome, sim: &mut Campaign, a: Value| -> bool {
            let ok = imagine(sim, &a);
            if ok {
                out.actions.push(a);
            }
            ok
        };
        // Weg einer Figur, ausgehend vom gedachten Stand
        let walk_to = |out: &mut Outcome, sim: &mut Campaign, cid: &str, path: &dyn Fn(&Campaign, &Scene, &Token) -> Vec<Cell>| -> bool {
            if sim.combat.on {
                return false;
            }
            let Some(sc) = sim.scenes.get(&sid) else { return false };
            let Some(t) = sc.tokens.values().find(|t| t.char == cid && t.layer != "prop") else { return false };
            let path = path(sim, sc, t);
            if path.is_empty() {
                return false;
            }
            let steps = walking(&sid, &t.id, &path);
            let (x, y) = centre(path[path.len() - 1]);
            let id = t.id.clone();
            if let Some(t) = sim.scenes.get_mut(&sid).and_then(|s| s.tokens.get_mut(&id)) {
                (t.x, t.y) = (x, y);
            }
            out.walks.push((cid.to_string(), steps));
            true
        };
        let heroes = |sim: &Campaign, sc: &Scene| -> Vec<Cell> { sc.tokens.values().filter(|t| sim.chars.get(&t.char).is_some_and(|c| c.kind == "pc")).map(cell_of).collect() };
        match effect {
            Effect::OpenDoor { x, y } => {
                if !act(&mut out, &mut sim, json!({ "type": "terrain.paint", "scene": sid, "ch": "O", "cells": [x, y] })) {
                    out.skipped += 1;
                    continue;
                }
                let key = door_key(&sid, *x, *y);
                if proben::locks(state).contains_key(&key) {
                    act(&mut out, &mut sim, json!({ "type": "del", "path": [proben::LOCKS, key] }));
                }
                out.actions.push(json!({ "type": "sfx", "id": "door" }));
                out.also.push("Die Tür ist offen.".into());
            }
            Effect::Through { x, y } => {
                let door = (*x, *y);
                let through = walk_to(&mut out, &mut sim, &me, &|_, sc, t| {
                    if door_state(sc, door) != Some("open") {
                        return Vec::new();
                    }
                    let from = cell_of(t);
                    let beyond = (door.0 + (door.0 - from.0).signum(), door.1 + (door.1 - from.1).signum());
                    walk::towards(sc, t, beyond, true).or_else(|| walk::towards(sc, t, door, true)).unwrap_or_default()
                });
                if through {
                    out.also.push(format!("{name} geht durch die Tür."));
                }
            }
            Effect::OpenChest { token } => {
                if !act(&mut out, &mut sim, set(&["scenes", &sid, "tokens", token, "loot", "state"], "open".into())) {
                    out.skipped += 1;
                    continue;
                }
                if proben::locks(state).contains_key(token) {
                    act(&mut out, &mut sim, json!({ "type": "del", "path": [proben::LOCKS, token] }));
                }
                out.actions.push(json!({ "type": "sfx", "id": "chest" }));
                let thing = state.scenes.get(&sid).and_then(|s| s.tokens.get(token)).map_or_else(String::new, |t| token_name(state, t));
                out.also.push(format!("Jetzt offen: {thing}."));
            }
            Effect::Approach { token, x, y } => {
                let goal = state.scenes.get(&sid).and_then(|s| s.tokens.get(token));
                let cell = goal.map_or((*x, *y), cell_of);
                let onto = token.is_empty();
                if walk_to(&mut out, &mut sim, &me, &|_, sc, t| walk::towards(sc, t, cell, onto).unwrap_or_default()) {
                    out.also.push(goal.map_or_else(|| format!("{name} kommt dorthin."), |g| format!("{name} steht jetzt bei: {}.", token_name(state, g))));
                }
            }
            Effect::Hide => {
                let hidden = walk_to(&mut out, &mut sim, &me, &|sim, sc, t| {
                    let watchers = sc.tokens.values().filter(|o| sim.chars.get(&o.char).is_some_and(is_foe));
                    walk::hide_from(sc, t, watchers).unwrap_or_default()
                });
                if hidden {
                    out.also.push(format!("{name} verschwindet außer Sicht."));
                }
            }
            Effect::Retreat => {
                let back = walk_to(&mut out, &mut sim, &me, &|sim, sc, t| {
                    let foes: Vec<Cell> = sc.tokens.values().filter(|o| sim.chars.get(&o.char).is_some_and(is_foe)).map(cell_of).collect();
                    walk::away(sc, t, &foes, 4)
                });
                if back {
                    out.also.push(format!("{name} weicht zurück."));
                }
            }
            Effect::Alarm => {
                let Some((sc, t)) = actor(state, w) else { continue };
                let noise = spot(state, w, &plan.aim).unwrap_or_else(|| cell_of(t));
                let alerted: Vec<String> = sc.tokens.values().filter(|o| o.layer != "prop" && o.char != me && steps(cell_of(o), noise) <= NOISE && state.chars.get(&o.char).is_some_and(is_foe)).map(|o| o.char.clone()).take(6).collect();
                for cid in &alerted {
                    out.moods.push((cid.clone(), "ueberrascht"));
                    walk_to(&mut out, &mut sim, cid, &|_, sc, t| {
                        let path = walk::towards(sc, t, noise, false).unwrap_or_default();
                        path.into_iter().take(6).collect()
                    });
                }
                if !alerted.is_empty() {
                    out.also.push("Der Lärm bleibt nicht unbemerkt.".into());
                }
            }
            Effect::Distract { npc } => {
                out.moods.push((npc.clone(), "ueberrascht"));
                let gone = walk_to(&mut out, &mut sim, npc, &|sim, sc, t| walk::away(sc, t, &heroes(sim, sc), 4));
                let who = name_of(state, npc);
                out.also.push(if gone { format!("{who} ist abgelenkt und geht beiseite.") } else { format!("{who} ist abgelenkt.") });
            }
            Effect::Flee { npc } => {
                out.moods.push((npc.clone(), "angst"));
                let gone = walk_to(&mut out, &mut sim, npc, &|sim, sc, t| walk::away(sc, t, &heroes(sim, sc), 10));
                let who = name_of(state, npc);
                out.also.push(if gone { format!("{who} ergreift die Flucht.") } else { format!("{who} bekommt es mit der Angst, kann aber nicht fort.") });
            }
            Effect::Attitude { npc, to } => {
                if !act(&mut out, &mut sim, set(&["chars", npc, "ai", "attitude"], to.as_str().into())) {
                    out.skipped += 1;
                    continue;
                }
                match to.as_str() {
                    "freundlich" => out.moods.push((npc.clone(), "froh")),
                    "feindlich" => out.moods.push((npc.clone(), "wuetend")),
                    _ => {}
                }
                out.also.push(format!("{} ist jetzt {to}.", name_of(state, npc)));
            }
            Effect::Damage { who, level } | Effect::Heal { who, level } => {
                let harm = matches!(effect, Effect::Damage { .. });
                let amount = pnp_core::dice::roll(level.formula(), &mut |_| 0.0, &mut random).map_or(1, |r| r.total as i64);
                if !act(&mut out, &mut sim, json!({ "type": "fight.hp", "who": who, "delta": if harm { -amount } else { amount } })) {
                    out.skipped += 1;
                    continue;
                }
                // Zahlen von Gegnern bleiben geheim
                let target = name_of(state, who);
                out.facts.push(match (harm, pc(who)) {
                    (true, true) => format!("{target} erleidet {amount} Schaden."),
                    (false, true) => format!("{target} erholt sich um {amount} Punkte."),
                    (true, false) => format!("{target} ist getroffen."),
                    (false, false) => format!("{target} erholt sich."),
                });
            }
            Effect::Cond { who, cond } => {
                if !act(&mut out, &mut sim, json!({ "type": "fight.cond", "who": who, "cond": cond, "stage": 1 })) {
                    out.skipped += 1;
                    continue;
                }
                let what = CONDS.iter().find(|c| c.0 == cond).map_or("ist betroffen", |c| c.1);
                out.facts.push(format!("{} {what}.", name_of(state, who)));
            }
            Effect::TakeItem { from, item } => {
                if act(&mut out, &mut sim, json!({ "type": "item.give", "from": from, "to": me, "item": item, "qty": 1 })) {
                    out.facts.push(format!("{name} hat jetzt: {}.", item_name(from, item)));
                } else {
                    out.skipped += 1;
                }
            }
            Effect::TakeSilver { from, n } => {
                if act(&mut out, &mut sim, json!({ "type": "deal.npc", "npc": from, "char": me, "silver": n, "give": true })) {
                    out.facts.push(format!("{name} hat {n} Silber mehr."));
                } else {
                    out.skipped += 1;
                }
            }
            Effect::LoseItem { item } => {
                if act(&mut out, &mut sim, json!({ "type": "item.drop", "scene": sid, "char": me, "item": item, "qty": 1 })) {
                    out.facts.push(format!("{name} verliert: {}.", item_name(&me, item)));
                } else {
                    out.skipped += 1;
                }
            }
            Effect::GiveItem { to, item } => {
                if act(&mut out, &mut sim, json!({ "type": "item.give", "from": me, "to": to, "item": item, "qty": 1 })) {
                    out.facts.push(format!("{} hat jetzt: {}.", name_of(state, to), item_name(&me, item)));
                } else {
                    out.skipped += 1;
                }
            }
            Effect::Reveal => {
                let found = hidden_near(state, w, &plan.aim);
                let mut names = Vec::new();
                for (id, thing) in &found {
                    if act(&mut out, &mut sim, set(&["scenes", &sid, "tokens", id, "hidden"], false.into())) {
                        names.push(thing.as_str());
                    }
                }
                if !names.is_empty() {
                    out.facts.push(format!("Entdeckt: {}.", names.join(", ")));
                }
            }
            Effect::ClearFog => {
                let Some(cells) = state.scenes.get(&sid).zip(spot(state, w, &plan.aim)).map(|(sc, at)| fogged(sc, at)) else { continue };
                if act(&mut out, &mut sim, json!({ "type": "fog.paint", "scene": sid, "on": true, "cells": cells })) {
                    out.also.push("Du erkennst mehr von der Umgebung.".into());
                }
            }
            Effect::Handout { id } => {
                if act(&mut out, &mut sim, json!({ "type": "handout.show", "id": id, "to": "all" })) {
                    let title = state.handouts.get(id).map_or("", |h| h.title.as_str());
                    out.facts.push(format!("Neues Handout: {title}."));
                }
            }
            Effect::Fight => {
                let Some((sc, t)) = actor(state, w) else { continue };
                let aimed = match &plan.aim {
                    Aim::Token(id) => sc.tokens.get(id).filter(|t| state.chars.get(&t.char).is_some_and(is_foe)),
                    _ => None,
                };
                let mut tokens: Vec<&str> = sc.tokens.values().filter(|o| state.chars.get(&o.char).is_some_and(|c| c.kind == "pc" || (c.kind == "monster" && seen(sc, o) && steps(cell_of(o), cell_of(t)) <= 12))).map(|o| o.id.as_str()).collect();
                if let Some(a) = aimed.filter(|a| !tokens.contains(&a.id.as_str())) {
                    tokens.push(&a.id);
                }
                out.actions.push(json!({ "type": "combat.add", "tokens": tokens }));
                out.actions.push(json!({ "type": "combat.start" }));
                out.facts.push("Der Kampf beginnt!".into());
            }
        }
    }
    out
}

/// Was alle lesen und hören: nur, was wirklich eingetreten ist – oder der Text der Spielleitung samt den Tatsachen.
/// Das Modell erzählt hier nichts, es könnte Beute oder Wirkungen erfinden, die es nicht gibt.
pub fn story(state: &Campaign, w: &Wish, plan: &Plan, success: bool, out: &Outcome) -> String {
    let name = name_of(state, &w.char);
    let written = if success { &plan.ok_text } else { &plan.fail_text };
    let mut parts = Vec::new();
    if written.is_empty() {
        // Über das Vorhaben selbst wird nichts behauptet: „schafft es“ hieße beim Klauen, dass es etwas zu holen gab
        if plan.check.is_some() {
            let how = if success { "gelingt" } else { "misslingt" };
            parts.push(format!("Die Probe von {name} {how}."));
        }
        parts.extend(out.also.iter().cloned());
        if out.also.is_empty() && out.facts.is_empty() {
            parts.push("Dabei ändert sich nichts.".into());
        }
    } else {
        parts.push(written.clone());
    }
    parts.extend(out.facts.iter().cloned());
    parts.join(" ")
}

#[cfg(test)]
#[path = "wish_tests.rs"]
mod tests;
