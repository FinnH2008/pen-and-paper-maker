//! Was eine Figur im Gespräch tut. Die KI schlägt nur vor; was daraus wird, entscheidet der Gastgeber:
//! Jede Aktion wird beim Vorschlagen und noch einmal beim Annehmen gegen den Spielstand geprüft. Spieler
//! können die KI beschwatzen – deshalb gibt es nichts Unbegrenztes und nichts aus dem Nichts.
use super::around::{self, closed_door};
use super::walk::{self, cell_of, walking, Cell};
use pnp_core::util::uid;
use pnp_core::{Campaign, Char, Item, Quest};
use serde_json::{json, Value};

/// Höchstens so viel Silber wechselt durch ein Gespräch auf einmal
const SILVER_GIVE: u32 = 100;
const SILVER_TAKE: u32 = 500;
/// Höchstens so viel Silber darf als Belohnung versprochen werden
const REWARD_MAX: u64 = 100;
const OPEN_QUESTS: usize = 3;

pub const MOODS: [(&str, &str, &str); 4] = [("froh", "froh", "☺"), ("wütend", "wuetend", "‼"), ("überrascht", "ueberrascht", "!?"), ("Angst", "angst", "…!")];
const CHECKS: [(&str, &str, &str); 4] = [
    ("Überreden", "fertigkeit", "diplomatie"),
    ("Einschüchtern", "fertigkeit", "einschuechtern"),
    ("Täuschen", "fertigkeit", "taeuschung"),
    ("Lüge durchschauen", "wahrnehmung", "wahrnehmung"),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Motion {
    Follow,
    Stay,
    Retreat,
    Flee,
    Hide,
}

impl Motion {
    pub fn text(self) -> &'static str {
        match self {
            Motion::Follow => "folgt der Gruppe",
            Motion::Stay => "bleibt hier",
            Motion::Retreat => "weicht zurück",
            Motion::Flee => "flieht",
            Motion::Hide => "versteckt sich",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Act {
    /// `item`: eine wertlose Sache für die Aufgabe, leer = keine
    Quest { title: String, text: String, reward: String, item: String },
    Done { quest: String, title: String },
    Give { item: String, name: String, qty: u32 },
    Silver(u32),
    /// `item` leer: Silber
    Demand { item: String, name: String, qty: u32 },
    Go(String),
    Move(Motion),
    Door,
    Check { kind: &'static str, what: &'static str, name: &'static str, dc: u32 },
    Secret { title: String, text: String },
    Shop,
    Attitude(String),
    Fight,
    Remember(String),
}

impl Act {
    /// Darf ohne Rückfrage geschehen, wenn die Spielleitung das eingestellt hat: nichts wechselt den Besitzer,
    /// nichts wird verraten, niemand kämpft.
    pub fn harmless(&self) -> bool {
        // „folgt der Gruppe“ bleibt bei der Spielleitung: das wirkt über das Gespräch hinaus
        matches!(self, Act::Go(_) | Act::Move(Motion::Stay | Motion::Retreat | Motion::Flee | Motion::Hide) | Act::Check { .. } | Act::Shop | Act::Attitude(_) | Act::Remember(_))
    }

    pub fn summary(&self) -> String {
        match self {
            Act::Quest { title, text, reward, item } => {
                let reward = if reward.is_empty() { String::new() } else { format!(" · Belohnung: {reward}") };
                let item = if item.is_empty() { String::new() } else { format!(" · gibt mit: {item}") };
                format!("Neue Aufgabe „{title}“: {text}{reward}{item}")
            }
            Act::Done { title, .. } => format!("Aufgabe „{title}“ ist erfüllt"),
            Act::Give { name, qty, .. } => format!("Gibt {qty} × {name}"),
            Act::Silver(n) => format!("Gibt {n} Silber"),
            Act::Demand { item, name, qty } if item.is_empty() => format!("Bekommt {qty} {name}"),
            Act::Demand { name, qty, .. } => format!("Bekommt {qty} × {name}"),
            Act::Go(to) => format!("Geht zu: {to}"),
            Act::Move(m) => m.text().to_string(),
            Act::Door => "Öffnet die Tür".into(),
            Act::Check { name, dc, .. } => format!("Probe: {name} (SG {dc})"),
            Act::Secret { title, text } => format!("Verrät ein Geheimnis „{title}“: {text}"),
            Act::Shop => "Öffnet den Laden".into(),
            Act::Attitude(a) => format!("Ist jetzt {a}"),
            Act::Fight => "Greift an (Kampf beginnt)".into(),
            Act::Remember(t) => format!("Merkt sich: {t}"),
        }
    }
}

/// Ein Vorschlag, wie er bei der Spielleitung wartet
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Deed {
    pub id: u64,
    pub npc: String,
    /// wer gesprochen hat
    pub pid: String,
    /// Heldenfigur des Gegenübers, leer: unbekannt
    pub hero: String,
    pub private: bool,
    pub act: Act,
}

/// Was die Figur gerade überhaupt tun kann (so wird die KI gefragt)
#[derive(Debug, Clone, Default)]
pub struct Menu {
    pub items: Vec<String>,
    pub silver: u32,
    pub demand: bool,
    pub quests: Vec<String>,
    pub new_quest: bool,
    pub targets: Vec<String>,
    pub movable: bool,
    pub door: bool,
    pub shop: bool,
    pub checks: Vec<String>,
    pub fight: bool,
}

/// Eine Zeile der KI-Antwort
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Raw {
    pub key: &'static str,
    pub fields: Vec<String>,
}

/// Was beim Annehmen passiert
#[derive(Debug, Default, PartialEq)]
pub struct Plan {
    pub actions: Vec<Value>,
    /// Schritte der Figur, einer nach dem anderen
    pub walk: Vec<Value>,
}

fn norm(s: &str) -> String {
    s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

fn line(s: &str, max: usize) -> String {
    let s: String = s.chars().filter(|c| !c.is_control()).collect();
    s.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(max).collect::<String>().trim().to_string()
}

/// „3x Heiltrank (2)“ → Name und Menge
fn counted(fields: &[String]) -> (String, u32) {
    let first = fields.first().map_or("", String::as_str);
    let name = first.split(" (").next().unwrap_or(first);
    let digits = |s: &str| s.split(|c: char| !c.is_ascii_digit()).find(|n| !n.is_empty()).and_then(|n| n.parse().ok());
    (line(name, 80), fields.get(1).and_then(|f| digits(f)).unwrap_or(1))
}

fn number(s: &str) -> Option<u64> {
    let s = s.replace(['.', '\''], "");
    let digits: String = s.chars().skip_while(|c| !c.is_ascii_digit()).take_while(char::is_ascii_digit).collect();
    // ein Vorzeichen ist nie ein gültiger Betrag
    (!s.contains('-')).then(|| digits.parse().unwrap_or(u64::MAX)).filter(|_| !digits.is_empty())
}

fn goods(ch: &Char) -> impl Iterator<Item = &Item> {
    ch.items.values().filter(|i| i.cat != "skill" && i.qty >= 1.0)
}

fn find<'a>(ch: &'a Char, name: &str) -> Option<&'a Item> {
    let want = norm(name);
    goods(ch).find(|i| norm(&i.name) == want)
}

fn hero<'a>(state: &'a Campaign, id: &str) -> Option<&'a Char> {
    state.chars.get(id).filter(|c| c.kind == "pc")
}

/// Eine Sache für eine Aufgabe darf nichts wert sein, sonst ließe sie sich herbeireden und verkaufen.
fn prop(name: &str) -> Option<Value> {
    let item = Item { name: name.into(), ..Item::default() };
    (pnp_rules::shop::base_price(&item) <= 1).then(|| json!({ "name": name, "qty": 1, "art": "gi:swap-bag", "text": "Gehört zu einer Aufgabe." }))
}

/// Was der Figur gerade offensteht (auch für die Frage an die KI)
pub fn menu(state: &Campaign, npc: &str, partner: &str) -> Menu {
    let Some(ch) = state.chars.get(npc) else { return Menu::default() };
    let place = walk::place_of(state, npc);
    let open: Vec<String> = state.quests.values().filter(|q| q.by == npc && q.state == "open").map(|q| q.title.clone()).collect();
    let known = hero(state, partner).is_some();
    let purse = pnp_rules::trade::purse(state, npc).min(SILVER_GIVE);
    Menu {
        items: if known { goods(ch).take(10).map(|i| i.name.clone()).collect() } else { Vec::new() },
        silver: if known { purse } else { 0 },
        demand: known,
        // eine nach der anderen: sonst schlägt die KI jedes Mal eine neue vor
        new_quest: open.is_empty(),
        quests: open,
        targets: around::targets(state, npc).into_iter().map(|t| t.0).collect(),
        // im Kampf zieht die Figur nur in ihrem Zug
        movable: place.is_some() && !state.combat.on,
        door: place.is_some_and(|(_, sc, t)| closed_door(sc, cell_of(t)).is_some()),
        shop: pnp_core::shop::get(state, npc).is_some(),
        checks: if known { CHECKS.iter().map(|c| c.0.to_string()).collect() } else { Vec::new() },
        fight: known && place.is_some_and(|(sid, _, _)| sid == state.scene) && !state.combat.on,
    }
}

/// Aus einer Zeile der KI wird ein geprüfter Vorschlag – oder nichts.
fn read(state: &Campaign, npc: &str, partner: &str, raw: &Raw) -> Option<Act> {
    let ch = state.chars.get(npc)?;
    let f = |i: usize| raw.fields.get(i).map_or("", String::as_str);
    let lower = f(0).to_lowercase();
    Some(match raw.key {
        "quest" => {
            let item = line(f(3), 60);
            let item = if item.len() > 1 && prop(&item).is_some() { item } else { String::new() };
            let mut reward = line(f(2), 160);
            if reward.len() < 2 || reward.split(|c: char| !c.is_ascii_digit()).filter(|n| !n.is_empty()).any(|n| n.parse::<u64>().map_or(true, |n| n > REWARD_MAX)) {
                reward.clear();
            }
            Act::Quest { title: line(f(0), 80), text: line(f(1), 400), reward, item }
        }
        "done" => {
            let want = norm(f(0));
            let q = state.quests.values().find(|q| q.by == npc && q.state == "open" && norm(&q.title) == want)?;
            Act::Done { quest: q.id.clone(), title: q.title.clone() }
        }
        "give" => {
            let (name, qty) = counted(&raw.fields);
            let item = find(ch, &name)?;
            Act::Give { item: item.id.clone(), name: item.name.clone(), qty }
        }
        "silver" => Act::Silver(u32::try_from(number(f(0))?).ok()?),
        "demand" => {
            let (name, qty) = counted(&raw.fields);
            if let Some(n) = lower.contains("silber").then(|| number(f(1)).or_else(|| number(f(0)))).flatten() {
                Act::Demand { item: String::new(), name: "Silber".into(), qty: u32::try_from(n).ok()? }
            } else {
                let item = find(hero(state, partner)?, &name)?;
                Act::Demand { item: item.id.clone(), name: item.name.clone(), qty }
            }
        }
        "go" => {
            let want = norm(f(0));
            let target = around::targets(state, npc).into_iter().find(|t| {
                let name = norm(&t.0);
                name == want || (want.len() >= 4 && name.starts_with(&want)) || (name.len() >= 4 && want.starts_with(&name))
            })?;
            // „Geht zum Gegenüber“, mit dem sie ohnehin gerade redet, ist nur Lärm (Mitgehen heißt „folgen“)
            if hero(state, partner).is_some_and(|h| norm(&h.name) == norm(&target.0)) {
                return None;
            }
            Act::Go(target.0)
        }
        "move" => Act::Move(match lower.split_whitespace().next()? {
            w if w.starts_with("folg") => Motion::Follow,
            w if w.starts_with("bleib") || w.starts_with("steh") => Motion::Stay,
            w if w.starts_with("zur") || w.starts_with("weich") => Motion::Retreat,
            w if w.starts_with("flieh") || w.starts_with("flucht") => Motion::Flee,
            w if w.starts_with("versteck") => Motion::Hide,
            _ => return None,
        }),
        "door" => Act::Door,
        "check" => {
            let want = norm(f(0));
            let &(name, kind, what) = CHECKS.iter().find(|c| want.starts_with(&norm(c.0)))?;
            let dc = match f(1).to_lowercase() {
                s if s.starts_with("leicht") => 10,
                s if s.starts_with("schwer") => 20,
                _ => 15,
            };
            Act::Check { kind, what, name, dc }
        }
        "secret" => Act::Secret { title: line(f(0), 80), text: line(f(1), 600) },
        "shop" => Act::Shop,
        "attitude" => {
            // Die KI schätzt den Ton des Gegenübers ein; daraus folgt die Haltung („neutral“ ändert nichts)
            const TONES: [(&str, &str); 6] = [("hilfsbereit", "freundlich"), ("drohend", "misstrauisch"), ("beleidigend", "misstrauisch"), ("freundlich", "freundlich"), ("misstrauisch", "misstrauisch"), ("feindlich", "feindlich")];
            let to = TONES.iter().find(|t| lower.starts_with(t.0))?.1;
            // „ist jetzt misstrauisch“, obwohl sie es schon ist, hilft niemandem
            if ch.ai.as_ref().is_some_and(|a| a.attitude == to) {
                return None;
            }
            Act::Attitude(to.into())
        }
        "fight" if lower.starts_with("ja") => Act::Fight,
        "remember" => Act::Remember(line(f(0), 200)),
        _ => return None,
    })
}

/// Vorschläge (höchstens vier, nur ausführbare) und die Gefühlsregung.
pub fn propose(state: &Campaign, npc: &str, pid: &str, partner: &str, private: bool, raw: &[Raw]) -> (Vec<Deed>, Option<&'static str>) {
    let mood = raw.iter().find(|r| r.key == "mood").and_then(|r| {
        let want = r.fields.first()?.to_lowercase();
        MOODS.iter().find(|m| want.starts_with(&m.0.to_lowercase())).map(|m| m.1)
    });
    let mut out: Vec<Deed> = Vec::new();
    for r in raw.iter().filter(|r| r.key != "mood") {
        let Some(act) = read(state, npc, partner, r) else { continue };
        let deed = Deed { id: 0, npc: npc.into(), pid: pid.into(), hero: partner.into(), private, act };
        if out.len() < 4 && plan(state, &deed).is_ok() {
            out.push(deed);
        }
    }
    (out, mood)
}

fn set(path: &[&str], value: Value) -> Value {
    json!({ "type": "set", "path": path, "value": value })
}

/// Das Gedächtnis (Aufbau wie in `pnp-ai`) mit einer weiteren Notiz; `private`: nur zu dieser Person.
fn remembered(memory: &str, text: &str, private: Option<&str>) -> Option<String> {
    let mut m = match serde_json::from_str::<Value>(memory) {
        Ok(m) if m.is_object() => m,
        _ => json!({ "general": { "summary": memory.trim(), "recent": [] }, "players": {} }),
    };
    let thread = match private {
        Some(pid) => &mut m["players"][pid],
        None => &mut m["general"],
    };
    let old = thread["summary"].as_str().unwrap_or("").to_string();
    let note = format!("- {text}");
    if old.contains(&note) {
        return None;
    }
    let all = format!("{old}\n{note}");
    let skip = all.chars().count().saturating_sub(2500);
    thread["summary"] = all.chars().skip(skip).collect::<String>().trim().into();
    if thread["recent"].is_null() {
        thread["recent"] = json!([]);
    }
    Some(m.to_string())
}

/// Die Aktionen zu einem Vorschlag, gegen den jetzigen Stand geprüft.
pub fn plan(state: &Campaign, deed: &Deed) -> Result<Plan, String> {
    let err = |m: &str| Err(m.to_string());
    let npc = deed.npc.as_str();
    let Some(ch) = state.chars.get(npc).filter(|c| c.kind != "pc") else { return err("Diese Figur gibt es nicht mehr.") };
    let partner = hero(state, &deed.hero);
    let need_hero = || partner.ok_or_else(|| "Dafür braucht das Gegenüber eine Heldenfigur.".to_string());
    let mut plan = Plan::default();
    if state.combat.on && matches!(deed.act, Act::Go(_) | Act::Move(_) | Act::Door) {
        return err("Im Kampf zieht die Figur nur in ihrem Zug.");
    }
    let place = || walk::place_of(state, npc).ok_or_else(|| format!("{} steht auf keiner Karte.", ch.name));
    match &deed.act {
        Act::Quest { title, text, reward, item } => {
            if title.trim().is_empty() || text.trim().is_empty() {
                return err("Der Aufgabe fehlt Titel oder Auftrag.");
            }
            let open = state.quests.values().filter(|q| q.by == npc && q.state == "open");
            if open.clone().any(|q| norm(&q.title) == norm(title)) {
                return err("Diese Aufgabe läuft schon.");
            }
            if open.count() >= OPEN_QUESTS {
                return err("Von dieser Figur sind schon genug Aufgaben offen.");
            }
            let id = uid("q", 8);
            let n = state.quests.values().fold(0.0f64, |m, q| m.max(q.n)) + 1.0;
            let quest = Quest { id: id.clone(), n, title: line(title, 80), text: line(text, 400), reward: line(reward, 160), gm: format!("Aus dem Gespräch mit {}.", ch.name), state: "open".into(), shared: true, by: npc.into(), ..Quest::default() };
            plan.actions.push(set(&["quests", &id], json!(quest)));
            if !item.is_empty() {
                let Some(mut value) = prop(item) else { return err("Diese Sache ist zu wertvoll, um sie herbeizureden.") };
                value["text"] = format!("Gehört zur Aufgabe „{}“.", quest.title).into();
                if let Some(h) = partner {
                    plan.actions.push(json!({ "type": "item.grant", "item": value, "to": h.id }));
                }
            }
        }
        Act::Done { quest, .. } => {
            if !state.quests.get(quest).is_some_and(|q| q.by == npc && q.state == "open") {
                return err("Diese Aufgabe ist nicht mehr offen.");
            }
            plan.actions.push(set(&["quests", quest, "state"], "done".into()));
        }
        Act::Give { item, qty, .. } => {
            let h = need_hero()?;
            let have = ch.items.get(item).filter(|i| i.cat != "skill");
            if !have.is_some_and(|i| *qty >= 1 && f64::from(*qty) <= i.qty) {
                return err("So viel davon hat die Figur nicht.");
            }
            plan.actions.push(json!({ "type": "item.give", "from": npc, "to": h.id, "item": item, "qty": qty }));
        }
        Act::Silver(amount) => {
            let h = need_hero()?;
            if *amount == 0 || *amount > SILVER_GIVE.min(pnp_rules::trade::purse(state, npc)) {
                return err("So viel Silber kann die Figur nicht geben.");
            }
            plan.actions.push(json!({ "type": "deal.npc", "npc": npc, "char": h.id, "silver": amount, "give": true }));
        }
        Act::Demand { item, qty, .. } => {
            let h = need_hero()?;
            if item.is_empty() {
                if *qty == 0 || *qty > SILVER_TAKE.min(pnp_rules::trade::silver(h)) {
                    return err("So viel Silber ist nicht da.");
                }
                plan.actions.push(json!({ "type": "deal.npc", "npc": npc, "char": h.id, "silver": qty, "give": false }));
            } else {
                if !h.items.get(item).is_some_and(|i| i.cat != "skill" && *qty >= 1 && f64::from(*qty) <= i.qty) {
                    return err("So viel davon ist nicht da.");
                }
                plan.actions.push(json!({ "type": "item.give", "from": h.id, "to": npc, "item": item, "qty": qty }));
            }
        }
        Act::Go(to) => {
            let (sid, scene, me) = place()?;
            let Some((_, goal, onto)) = around::targets(state, npc).into_iter().find(|t| t.0 == *to) else { return err("Dieses Ziel gibt es nicht mehr.") };
            let path = walk::towards(scene, me, goal, onto).filter(|p| !p.is_empty()).ok_or("Dorthin führt gerade kein Weg.")?;
            plan.walk = walking(sid, &me.id, &path);
        }
        Act::Move(motion) => {
            let (sid, scene, me) = place()?;
            let heroes: Vec<Cell> = scene.tokens.values().filter(|t| state.chars.get(&t.char).is_some_and(|c| c.kind == "pc")).map(cell_of).collect();
            let other = partner.and_then(|h| scene.tokens.values().find(|t| t.char == h.id)).map(cell_of);
            let other = other.or_else(|| heroes.iter().copied().min_by_key(|c| walk::steps(*c, cell_of(me))));
            let follows = ch.ai.as_ref().is_some_and(|a| a.follow);
            if (*motion == Motion::Follow && follows) || (*motion == Motion::Stay && !follows) {
                return err("Daran ändert sich nichts.");
            }
            let path = match motion {
                Motion::Follow => {
                    plan.actions.push(set(&["chars", npc, "ai", "follow"], true.into()));
                    other.and_then(|c| walk::towards(scene, me, c, false)).unwrap_or_default()
                }
                Motion::Stay => {
                    plan.actions.push(set(&["chars", npc, "ai", "follow"], false.into()));
                    Vec::new()
                }
                Motion::Retreat => walk::away(scene, me, &other.into_iter().collect::<Vec<_>>(), 3),
                Motion::Flee => walk::away(scene, me, &heroes, 10),
                Motion::Hide => walk::hide(state, scene, me).unwrap_or_else(|| walk::away(scene, me, &heroes, 10)),
            };
            if matches!(motion, Motion::Retreat | Motion::Flee | Motion::Hide) {
                plan.actions.push(set(&["chars", npc, "ai", "follow"], false.into()));
                if path.is_empty() {
                    return err("Dafür ist hier kein Platz.");
                }
            }
            plan.walk = walking(sid, &me.id, &path);
        }
        Act::Door => {
            let (sid, scene, me) = place()?;
            let door = closed_door(scene, cell_of(me)).ok_or("Hier ist keine zugezogene Tür.")?;
            let path = walk::towards(scene, me, door, false).ok_or("Zur Tür führt kein Weg.")?;
            plan.walk = walking(sid, &me.id, &path);
            plan.walk.push(json!({ "type": "door", "scene": sid, "x": door.0, "y": door.1 }));
        }
        Act::Check { kind, what, dc, name } => {
            let h = need_hero()?;
            // gelingt sie, merkt sich die Figur das (Vertrauen, Geheimnis)
            let goal = json!({ "art": "vertrauen", "token": deed.npc, "scene": state.scene });
            plan.actions.push(json!({ "type": "probe.ask", "chars": [h.id], "kind": kind, "what": what, "dc": dc, "reason": format!("{name} bei {}", ch.name), "goal": goal }));
        }
        Act::Secret { title, text } => {
            if title.trim().is_empty() || text.trim().is_empty() {
                return err("Dem Geheimnis fehlt der Inhalt.");
            }
            if state.handouts.values().any(|h| norm(&h.title) == norm(title)) {
                return err("Dieses Handout gibt es schon.");
            }
            let id = uid("h", 8);
            let n = state.handouts.values().fold(0.0f64, |m, h| m.max(h.n)) + 1.0;
            plan.actions.push(set(&["handouts", &id], json!({ "id": id, "title": line(title, 80), "text": line(text, 600), "to": "none", "n": n })));
            // wer heimlich fragte, bekommt es heimlich
            let to = match deed.pid.as_str() {
                "gm" => json!("all"),
                pid if deed.private => json!({ pid: true }),
                _ => json!("all"),
            };
            plan.actions.push(json!({ "type": "handout.show", "id": id, "to": to }));
        }
        Act::Shop => {
            if pnp_core::shop::get(state, npc).is_none() {
                return err("Diese Figur hat keinen Laden.");
            }
            plan.actions.push(json!({ "type": "shop.set", "shop": npc, "mode": pnp_core::shop::OPEN }));
        }
        Act::Attitude(a) => {
            let now = ch.ai.as_ref().map_or("", |x| x.attitude.as_str());
            let next = if a == "neutral" { "" } else { a.as_str() };
            if now == next {
                return err("Daran ändert sich nichts.");
            }
            plan.actions.push(set(&["chars", npc, "ai", "attitude"], next.into()));
        }
        Act::Fight => {
            let (sid, scene, me) = place()?;
            if sid != state.scene || state.combat.on {
                return err("Hier kann gerade kein Kampf beginnen.");
            }
            let foe = |c: &Char| c.kind == "pc";
            let mut tokens: Vec<&str> = scene.tokens.values().filter(|t| state.chars.get(&t.char).is_some_and(foe)).map(|t| t.id.as_str()).collect();
            if tokens.is_empty() {
                return err("Es ist kein Held in der Nähe.");
            }
            tokens.push(&me.id);
            plan.actions.push(json!({ "type": "combat.add", "tokens": tokens }));
            plan.actions.push(json!({ "type": "combat.start" }));
        }
        Act::Remember(text) => {
            let Some(ai) = ch.ai.as_ref().filter(|_| !text.trim().is_empty()) else { return err("Nichts zu merken.") };
            let private = deed.private.then_some(deed.pid.as_str());
            let Some(memory) = remembered(&ai.memory, &line(text, 200), private) else { return err("Das weiß die Figur schon.") };
            plan.actions.push(set(&["chars", npc, "ai", "memory"], memory.into()));
        }
    }
    Ok(plan)
}

#[cfg(test)]
#[path = "deeds_tests.rs"]
mod tests;
