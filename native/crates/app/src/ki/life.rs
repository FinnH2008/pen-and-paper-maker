//! Die lebendige Welt: NPCs gehen umher und ihrem Tagwerk nach, schauen zur Gruppe, rufen in Sprechblasen und
//! reagieren auf das, was sie sehen. Gerechnet wird dabei nichts Teures und kein Modell gefragt – nur beim Host,
//! nach festen Regeln, mit eigener Uhr und eigenem Zufall (also in Tests Schritt für Schritt nachspielbar).
//! Hier entsteht nur, was geschehen soll ([`Cmd`]); ausgeführt wird im Saal.
use super::life_data::{self as data, Cause, Temper, Trust};
use super::walk::{self, cell_of, steps, walking, Cell};
use pnp_core::proben;
use pnp_core::vision::{visible_cells, SIGHT};
use pnp_core::wish::{self as wishes, DONE};
use pnp_core::{Campaign, Char, Scene, Token};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

/// So oft wird nachgesehen (ms).
pub const PULSE: u64 = 400;
/// Höchstens so viele Sprechblasen gleichzeitig, und so weit liegen zwei Plaudereien auseinander.
const BUBBLES: usize = 3;
const CHATTER_GAP: u64 = 5_000;
/// Jede Figur für sich
const OWN_GAP: u64 = 30_000;
/// So lange muss ein Held fort gewesen sein, damit er wieder begrüßt wird.
const FORGET: u64 = 90_000;
const REACT_GAP: u64 = 30_000;
/// So lange bleibt eine Figur stehen, die die Spielleitung versetzt hat.
const SETTLE: u64 = 30_000;
const WALKERS: usize = 2;
/// Entfernungen in Feldern: ansprechen, ansehen
const GREET: i64 = 5;
const WATCH: i64 = 7;
/// Wer so etwas am Körper hat, tut nichts mehr von selbst.
const OUT_COLD: [&str; 6] = ["bewusstlos", "sterbend", "gefesselt", "gepackt", "betaeubt", "liegend"];
/// höchstens so viel Vertrauen gewinnt eine Person je Minute durch Reden
const TALK_GAIN: i32 = 6;

/// Was gerade am Tisch los ist
pub struct Table<'a> {
    pub state: &'a Campaign,
    /// Millisekunden seit einem beliebigen Anfang
    pub now: u64,
    /// Spielsteine, die die Spielleitung gerade anfasst (gezogen oder ausgewählt)
    pub held: &'a BTreeSet<String>,
    /// Figur → mit welcher Person sie gerade spricht
    pub talking: &'a BTreeMap<String, String>,
    /// Figuren, die gerade unterwegs sind
    pub walking: &'a BTreeSet<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Cmd {
    Walk { npc: String, steps: Vec<Value> },
    Mood { npc: String, mood: &'static str },
    /// Aktion auf den Spielstand (Vertrauen, Stammplatz)
    Write(Value),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Bubble {
    pub text: String,
    /// eine Tätigkeit, kein Gesagtes
    pub stage: bool,
    pub until: u64,
    pub n: u64,
}

#[derive(Default)]
struct Mind {
    home: Cell,
    /// zuletzt gesehener Platz und die Felder des eigenen Wegs (alles andere hat jemand anderes bewegt)
    cell: Cell,
    trail: Vec<Cell>,
    rest: u64,
    chatted: Option<u64>,
    next_doing: u64,
    calls: u32,
    /// Held → zuletzt in der Nähe
    near: HashMap<String, u64>,
    reacted: HashMap<Cause, u64>,
    said: Option<(u64, String)>,
}

/// Stand beim letzten Blick: daran zeigt sich, was inzwischen geschehen ist.
#[derive(Default)]
struct Seen {
    scene: String,
    hp: HashMap<String, i32>,
    fight: bool,
    wishes: HashSet<String>,
    probes: HashSet<(String, String)>,
    quests: HashSet<String>,
}

struct Event {
    cause: Cause,
    at: Cell,
    /// wer es ausgelöst hat (Heldenfigur), leer: unbekannt
    by: String,
    /// wen es traf
    victim: String,
}

pub struct Life {
    rng: Box<dyn FnMut() -> f64>,
    minds: HashMap<String, Mind>,
    bubbles: BTreeMap<String, Bubble>,
    looks: BTreeMap<String, (f64, f64)>,
    seen: Seen,
    spoke: Option<u64>,
    counter: u64,
    next: u64,
    /// (Figur, Person) → (Beginn der Minute, gewonnen)
    gained: HashMap<(String, String), (u64, i32)>,
    gifts: HashMap<(String, String), u64>,
    any: bool,
}

impl Default for Life {
    fn default() -> Life {
        Life::seeded(pnp_core::util::hash_str(&pnp_core::util::uid("z", 8)))
    }
}

/// Figuren, die auf der gerade gespielten Karte von selbst handeln dürfen
fn lively(state: &Campaign) -> Vec<(&Char, &Token)> {
    let Some(scene) = state.scenes.get(&state.scene) else { return Vec::new() };
    let mut out: Vec<(&Char, &Token)> = Vec::new();
    for t in scene.tokens.values().filter(|t| t.layer != "prop" && !t.hidden && !OUT_COLD.iter().any(|c| t.conds.get(*c) == Some(&true))) {
        let Some(ch) = state.chars.get(&t.char).filter(|c| c.kind == "npc") else { continue };
        let down = pnp_rules::fight::health(state, &ch.id).is_some_and(|h| h.0 <= 0 && h.1 > 0);
        if !down && !data::npc(ch).aus && !out.iter().any(|o| o.0.id == ch.id) {
            out.push((ch, t));
        }
    }
    out.sort_by(|a, b| a.0.id.cmp(&b.0.id));
    out
}

fn heroes<'a>(state: &'a Campaign, scene: &'a Scene) -> Vec<(&'a Char, &'a Token)> {
    let mut out: Vec<(&Char, &Token)> = scene.tokens.values().filter(|t| !t.hidden && t.layer != "prop").filter_map(|t| Some((state.chars.get(&t.char).filter(|c| c.kind == "pc")?, t))).collect();
    out.sort_by(|a, b| a.0.id.cmp(&b.0.id));
    out
}

struct Eyes(BTreeSet<usize>, usize, Cell);

impl Eyes {
    fn new(scene: &Scene, t: &Token) -> Eyes {
        Eyes(visible_cells(scene, t.x, t.y, SIGHT), scene.w, cell_of(t))
    }

    /// Sichtlinie (oder direkt daneben) innerhalb von `range` Feldern
    fn sees(&self, c: Cell, range: i64) -> bool {
        let d = steps(self.2, c);
        d <= 1 || (d <= range && c.0 >= 0 && c.1 >= 0 && self.0.contains(&(c.1 as usize * self.1 + c.0 as usize)))
    }
}

fn plain(word: &str) -> String {
    word.to_lowercase().replace('ä', "a").replace('ö', "o").replace('ü', "u")
}

/// Das Möbelstück, von dem die Tätigkeit spricht („wischt an der Theke“ → Theke)
fn workplace(scene: &Scene, doing: &str, near: Cell) -> Option<Cell> {
    let said: Vec<String> = doing.split(|c: char| !c.is_alphabetic()).filter(|w| w.len() >= 4).map(plain).collect();
    let hit = |name: &str| {
        name.split(|c: char| !c.is_alphabetic()).filter(|w| w.len() >= 4).map(plain).any(|n| {
            let stem: String = n.chars().take(5).collect();
            said.iter().any(|w| w.starts_with(&stem) || n.ends_with(w.as_str()))
        })
    };
    scene.tokens.values().filter(|t| t.layer == "prop" && !t.hidden && hit(&t.name)).map(cell_of).min_by_key(|c| (steps(*c, near), *c))
}

fn resting(doing: &str) -> bool {
    let d = doing.to_lowercase();
    ["schläft", "schnarcht", "döst", "rollt sich", "schlafen"].iter().any(|w| d.contains(w))
}

impl Life {
    pub fn seeded(seed: u32) -> Life {
        Life {
            rng: Box::new(pnp_core::util::seeded(seed)),
            minds: HashMap::new(),
            bubbles: BTreeMap::new(),
            looks: BTreeMap::new(),
            seen: Seen::default(),
            spoke: None,
            counter: 0,
            next: 0,
            gained: HashMap::new(),
            gifts: HashMap::new(),
            any: false,
        }
    }

    pub fn bubbles(&self) -> &BTreeMap<String, Bubble> {
        &self.bubbles
    }

    /// Figur → Punkt (in Feldern), zu dem sie schaut
    pub fn looks(&self) -> &BTreeMap<String, (f64, f64)> {
        &self.looks
    }

    /// Gibt es auf der Karte etwas zu beleben? (Dann muss regelmäßig nachgesehen werden.)
    pub fn active(&self) -> bool {
        self.any || !self.bubbles.is_empty()
    }

    /// Was die Figur zuletzt gerufen hat, solange es noch Gesprächsstoff ist
    pub fn last_call(&self, npc: &str, now: u64) -> Option<&str> {
        self.minds.get(npc)?.said.as_ref().filter(|s| now.saturating_sub(s.0) < 60_000).map(|s| s.1.as_str())
    }

    /// Eine Antwort aus dem Gespräch steht auch als Blase über der Figur.
    pub fn speak(&mut self, npc: &str, text: &str, now: u64) {
        self.say(npc, text, false, now);
        if let Some(m) = self.minds.get_mut(npc) {
            (m.said, m.chatted) = (None, Some(now));
        }
    }

    fn between(&mut self, lo: u64, hi: u64) -> u64 {
        lo + ((self.rng)() * (hi - lo) as f64) as u64
    }

    fn say(&mut self, npc: &str, text: &str, stage: bool, now: u64) {
        if text.trim().is_empty() {
            return;
        }
        self.counter += 1;
        let until = now + (3_500 + 55 * text.chars().count() as u64).min(9_000);
        self.bubbles.insert(npc.into(), Bubble { text: text.into(), stage, until, n: self.counter });
        if !stage {
            self.minds.entry(npc.into()).or_default().said = Some((now, text.into()));
        }
    }

    /// Einmal nachsehen. `heard`: was Leute seit dem letzten Mal getan haben (Person, Aktion).
    pub fn tick(&mut self, t: &Table, heard: &[(String, Value)]) -> Vec<Cmd> {
        let mut out = Vec::new();
        if heard.is_empty() && t.now < self.next {
            return out;
        }
        self.next = t.now + PULSE;
        let state = t.state;
        let rules = data::rules(state);
        let Some(scene) = state.scenes.get(&state.scene) else { return out };
        let mut events = self.changes(t, scene, &mut out);
        self.listen(t, scene, heard, &mut events, &mut out);
        let now = t.now;
        self.bubbles.retain(|_, b| b.until > now);
        if rules.aus {
            self.bubbles.clear();
            self.looks.clear();
            self.minds.clear();
            self.any = false;
            return out;
        }
        let folk = lively(state);
        self.bubbles.retain(|id, _| folk.iter().any(|f| f.0.id == *id));
        self.minds.retain(|id, _| folk.iter().any(|f| f.0.id == *id));
        self.any = !folk.is_empty() && !rules.pause;
        if rules.pause {
            self.looks.clear();
            // was in der Pause verschoben wird, gilt danach als neuer Stand
            for (ch, me) in &folk {
                if let Some(m) = self.minds.get_mut(&ch.id) {
                    if m.cell != cell_of(me) {
                        (m.cell, m.home) = (cell_of(me), cell_of(me));
                        m.trail.clear();
                    }
                }
            }
            return out;
        }
        for (ch, me) in &folk {
            self.settle(t, ch, me, &mut out);
        }
        for e in events {
            self.react(t, scene, &folk, &e, &mut out);
        }
        self.looks.clear();
        let people = heroes(state, scene);
        let mut walkers = folk.iter().filter(|f| t.walking.contains(&f.0.id)).count();
        walkers += out.iter().filter(|c| matches!(c, Cmd::Walk { .. })).count();
        for (ch, me) in &folk {
            let eyes = Eyes::new(scene, me);
            let near = people.iter().filter(|h| eyes.sees(cell_of(h.1), WATCH)).min_by_key(|h| (steps(cell_of(me), cell_of(h.1)), &h.0.id));
            let partner = t.talking.get(&ch.id);
            let watched = partner.and_then(|p| people.iter().find(|h| h.0.owners.get(p) == Some(&true))).or(near);
            if let Some((_, h)) = watched {
                self.looks.insert(ch.id.clone(), (h.x, h.y));
            }
            if state.combat.on || partner.is_some() {
                // nach dem Gespräch bleibt die Figur noch einen Augenblick stehen
                if let Some(m) = self.minds.get_mut(&ch.id) {
                    m.rest = m.rest.max(now + 10_000);
                }
                continue;
            }
            self.chatter(t, ch, me, &eyes, &people);
            if walkers < WALKERS && !t.walking.contains(&ch.id) {
                if let Some(cmd) = self.wander(t, scene, ch, me, &people, &mut out) {
                    walkers += 1;
                    out.push(cmd);
                }
            }
        }
        out
    }

    /// Stammplatz merken; hat jemand anderes die Figur bewegt, gilt der neue.
    fn settle(&mut self, t: &Table, ch: &Char, me: &Token, out: &mut Vec<Cmd>) {
        let here = cell_of(me);
        if !self.minds.contains_key(&ch.id) {
            let stored = data::npc(ch).heim.filter(|h| h.scene == t.state.scene).map(|h| (h.x, h.y));
            // weit weg vom gemerkten Platz heißt: inzwischen umgestellt
            let home = stored.filter(|h| steps(*h, here) <= 6).unwrap_or(here);
            let rest = t.now + self.between(3_000, 12_000);
            let next_doing = t.now + self.between(6_000, 40_000);
            self.minds.insert(ch.id.clone(), Mind { home, cell: here, rest, next_doing, ..Mind::default() });
            return;
        }
        let Some(m) = self.minds.get_mut(&ch.id) else { return };
        let held = t.held.contains(&me.id);
        if m.cell != here && !m.trail.contains(&here) {
            m.home = here;
            m.trail.clear();
            m.rest = t.now + SETTLE;
            let heim = data::Home { scene: t.state.scene.clone(), x: here.0, y: here.1 };
            out.push(Cmd::Write(data::set_npc(&ch.id, &data::NpcLife { heim: Some(heim), ..data::npc(ch) })));
        } else if held {
            m.rest = m.rest.max(t.now + 8_000);
        }
        m.cell = here;
    }

    /// Ob die Figur jetzt von selbst einen Schritt tun darf
    fn may_move(t: &Table, ch: &Char, me: &Token) -> bool {
        !t.state.combat.on && !me.locked && !t.held.contains(&me.id) && !t.talking.contains_key(&ch.id) && !ch.ai.as_ref().is_some_and(|a| a.follow)
    }

    fn start(&mut self, t: &Table, ch: &Char, me: &Token, path: Vec<Cell>) -> Option<Cmd> {
        if path.is_empty() {
            return None;
        }
        let m = self.minds.get_mut(&ch.id)?;
        m.trail.clone_from(&path);
        Some(Cmd::Walk { npc: ch.id.clone(), steps: walking(&t.state.scene, &me.id, &path) })
    }

    fn wander(&mut self, t: &Table, scene: &Scene, ch: &Char, me: &Token, people: &[(&Char, &Token)], out: &mut Vec<Cmd>) -> Option<Cmd> {
        if !Self::may_move(t, ch, me) || self.minds.get(&ch.id).is_none_or(|m| t.now < m.rest) {
            return None;
        }
        let here = cell_of(me);
        // wer direkt vor jemandem steht, läuft nicht einfach weg
        if people.iter().any(|h| steps(here, cell_of(h.1)) <= 1) {
            return None;
        }
        let rest = t.now + self.between(7_000, 18_000);
        let m = self.minds.get_mut(&ch.id)?;
        m.rest = rest;
        let home = m.home;
        let doing = data::doing(ch, data::time_of_day(t.state));
        let anchor = workplace(scene, &doing, home).unwrap_or(home);
        let away = steps(here, anchor) > 2;
        let path = if away {
            walk::stroll_to(scene, me, anchor).into_iter().take(8).collect()
        } else if resting(&doing) || (self.rng)() < 0.35 {
            Vec::new()
        } else {
            let options: Vec<Vec<Cell>> = walk::strolls(scene, me, 3).into_iter().filter(|p| p.last().is_some_and(|c| steps(*c, anchor) <= 2)).collect();
            let pick = ((self.rng)() * options.len() as f64) as usize;
            options.get(pick).cloned().unwrap_or_default()
        };
        let cmd = self.start(t, ch, me, path)?;
        if data::npc(ch).heim.is_none_or(|h| h.scene != t.state.scene || (h.x, h.y) != home) {
            let heim = data::Home { scene: t.state.scene.clone(), x: home.0, y: home.1 };
            out.push(Cmd::Write(data::set_npc(&ch.id, &data::NpcLife { heim: Some(heim), ..data::npc(ch) })));
        }
        Some(cmd)
    }

    /// Begrüßen und Tagwerk, sparsam dosiert
    fn chatter(&mut self, t: &Table, ch: &Char, me: &Token, eyes: &Eyes, people: &[(&Char, &Token)]) {
        let now = t.now;
        let free = self.bubbles.len() < BUBBLES && !self.bubbles.contains_key(&ch.id) && self.spoke.is_none_or(|at| now >= at + CHATTER_GAP);
        let Some(m) = self.minds.get_mut(&ch.id) else { return };
        let close: Vec<&(&Char, &Token)> = people.iter().filter(|h| eyes.sees(cell_of(h.1), GREET)).collect();
        let newcomer = close.iter().filter(|h| m.near.get(&h.0.id).is_none_or(|at| now >= at + FORGET)).min_by_key(|h| steps(cell_of(me), cell_of(h.1))).copied();
        let may = free && m.chatted.is_none_or(|at| now >= at + OWN_GAP);
        // wer noch nicht begrüßt werden konnte, bleibt „neu“
        for h in &close {
            if newcomer.is_none_or(|n| n.0.id != h.0.id) || may {
                m.near.insert(h.0.id.clone(), now);
            }
        }
        if !may {
            return;
        }
        if let Some((hero, _)) = newcomer {
            let person = data::person_of(t.state, &hero.id);
            // beim Namen nennt die Figur nur, mit wem sie schon zu tun hatte
            let known = data::trusted(ch).into_iter().find(|k| k.0 == person).map(|k| k.1);
            let n = m.calls;
            m.calls += 1;
            (m.chatted, self.spoke) = (Some(now), Some(now));
            let text = data::call(ch, known.map(|k| (k, hero.name.as_str())), n);
            self.say(&ch.id, &text, false, now);
        } else if now >= m.next_doing && people.iter().any(|h| eyes.sees(cell_of(h.1), 10)) {
            let next = now + self.between(45_000, 110_000);
            let Some(m) = self.minds.get_mut(&ch.id) else { return };
            (m.next_doing, m.chatted, self.spoke) = (next, Some(now), Some(now));
            let text = data::doing(ch, data::time_of_day(t.state));
            self.say(&ch.id, &text, true, now);
        }
    }

    /* ───── Ereignisse ───── */

    /// Was sich am Spielstand getan hat
    fn changes(&mut self, t: &Table, scene: &Scene, out: &mut Vec<Cmd>) -> Vec<Event> {
        let state = t.state;
        let first = self.seen.scene != state.scene;
        let mut events = Vec::new();
        let at = |cid: &str| scene.tokens.values().find(|x| x.char == cid && x.layer != "prop" && !x.hidden).map(cell_of);

        let mut hp = HashMap::new();
        for x in scene.tokens.values().filter(|x| x.layer != "prop" && !x.hidden && !x.char.is_empty()) {
            let Some((now, _, _)) = pnp_rules::fight::health(state, &x.char) else { continue };
            if !first && self.seen.hp.get(&x.char).is_some_and(|before| now < *before) {
                events.push(Event { cause: Cause::Hurt, at: cell_of(x), by: String::new(), victim: x.char.clone() });
            }
            hp.insert(x.char.clone(), now);
        }
        let fight = state.combat.on;
        if !first && fight != self.seen.fight {
            let fighter = state.combat.list.values().find_map(|c| at(&c.char));
            let middle = fighter.or_else(|| heroes(state, scene).first().map(|h| cell_of(h.1)));
            if let Some(cell) = middle {
                let cause = if fight { Cause::Fight } else { Cause::FightOver };
                events.push(Event { cause, at: cell, by: String::new(), victim: String::new() });
            }
        }

        let probes = proben::list(state);
        let mut done = HashSet::new();
        for w in wishes::list(state).into_iter().filter(|w| w.status == DONE) {
            done.insert(w.id.clone());
            if first || self.seen.wishes.contains(&w.id) || w.scene != state.scene {
                continue;
            }
            let Some(cell) = at(&w.char) else { continue };
            if data::draws_weapon(&w.text) {
                events.push(Event { cause: Cause::Weapon, at: cell, by: w.char.clone(), victim: String::new() });
            }
            let what = probes.iter().find(|p| p.id == w.probe).map(|p| p.what.as_str()).unwrap_or("");
            let text = w.text.to_lowercase();
            let steals = ["klau", "stehl", "stibitz", "entwende", "diebstahl", "bestehl", "mopse"].iter().any(|k| text.contains(k));
            // wem das Stehlen gelingt, den hat niemand bemerkt
            if w.success == Some(false) && (steals || what == "fingerfertigkeit") {
                events.push(Event { cause: Cause::Theft, at: cell, by: w.char.clone(), victim: String::new() });
            }
            let target = scene.tokens.get(&w.token).and_then(|x| state.chars.get(&x.char)).filter(|c| c.kind == "npc");
            if let (Some(npc), Some(success)) = (target, w.success.filter(|_| !w.probe.is_empty())) {
                self.checked(state, npc, &data::person_of(state, &w.char), what, success, out);
            }
        }

        let mut rolled = HashSet::new();
        for p in &probes {
            let Some(npc) = p.goal.as_ref().filter(|g| g.art == "vertrauen").and_then(|g| state.chars.get(&g.token)) else { continue };
            for (cid, o) in &p.results {
                rolled.insert((p.id.clone(), cid.clone()));
                if !first && !self.seen.probes.contains(&(p.id.clone(), cid.clone())) {
                    if let Some(degree) = o.degree {
                        self.checked(state, npc, &data::person_of(state, cid), &p.what, degree >= 2, out);
                    }
                }
            }
        }

        let finished: HashSet<String> = state.quests.values().filter(|q| q.state == "done").map(|q| q.id.clone()).collect();
        if !first {
            for q in state.quests.values().filter(|q| q.state == "done" && !self.seen.quests.contains(&q.id)) {
                let Some(npc) = state.chars.get(&q.by) else { continue };
                for (hero, _) in heroes(state, scene) {
                    let person = data::person_of(state, &hero.id);
                    let tr = data::trust(npc, &person);
                    out.push(Cmd::Write(data::set_trust(&npc.id, &person, Trust { w: tr.w + 20, ..tr })));
                }
            }
        }
        self.seen = Seen { scene: state.scene.clone(), hp, fight, wishes: done, probes: rolled, quests: finished };
        events
    }

    /// Probe gegen eine Figur: überzeugt, eingeschüchtert oder durchschaut
    fn checked(&mut self, state: &Campaign, npc: &Char, person: &str, what: &str, success: bool, out: &mut Vec<Cmd>) {
        let (change, opens) = match (what, success) {
            ("diplomatie", true) => (15, true),
            ("taeuschung", true) => (8, true),
            // wer unter Druck redet, mag einen danach weniger
            ("einschuechtern", true) => (-12, true),
            ("wahrnehmung" | "seelenkunde", true) => (0, true),
            ("diplomatie" | "taeuschung", false) => (-6, false),
            ("einschuechtern", false) => (-10, false),
            _ => return,
        };
        let tr = data::trust(npc, person);
        out.push(Cmd::Write(data::set_trust(&npc.id, person, Trust { w: tr.w + change, offen: tr.offen || opens })));
        if !data::rules(state).aus && change != 0 {
            out.push(Cmd::Mood { npc: npc.id.clone(), mood: if change > 0 { "froh" } else { "wuetend" } });
        }
    }

    /// Was Leute gesagt oder getan haben
    fn listen(&mut self, t: &Table, scene: &Scene, heard: &[(String, Value)], events: &mut Vec<Event>, out: &mut Vec<Cmd>) {
        let state = t.state;
        let text_of = |a: &Value, k: &str| a[k].as_str().unwrap_or("").to_string();
        let own = |pid: &str| state.chars.values().find(|c| c.kind == "pc" && c.owners.get(pid) == Some(&true)).map(|c| c.id.clone());
        let cell = |cid: &str| scene.tokens.values().find(|x| x.char == cid && x.layer != "prop" && !x.hidden).map(cell_of);
        for (pid, a) in heard {
            let kind = a["type"].as_str().unwrap_or("");
            match kind {
                "npc.say" => {
                    let npc = text_of(a, "char");
                    let Some(ch) = state.chars.get(&npc) else { continue };
                    let as_char = text_of(a, "as");
                    // derselbe Schlüssel wie beim Gedächtnis
                    let person = match pid.as_str() {
                        "gm" if !as_char.is_empty() => format!("gm:{as_char}"),
                        p => p.to_string(),
                    };
                    let said = text_of(a, "text");
                    let tone = data::tone(&said);
                    self.speak_effect(t.now, ch, &person, tone, out);
                    let hero = if as_char.is_empty() { own(pid) } else { Some(as_char) };
                    if let Some((hero, at)) = hero.and_then(|h| cell(&h).map(|c| (h, c))).filter(|_| data::draws_weapon(&said)) {
                        events.push(Event { cause: Cause::Weapon, at, by: hero, victim: String::new() });
                    }
                }
                "chat" if a.get("to").is_none_or(Value::is_null) => {
                    let said = text_of(a, "text");
                    let as_char = text_of(a, "as");
                    let hero = if as_char.is_empty() { own(pid) } else { Some(as_char) };
                    if let Some((hero, at)) = hero.and_then(|h| cell(&h).map(|c| (h, c))).filter(|_| a["emote"] == true && data::draws_weapon(&said)) {
                        events.push(Event { cause: Cause::Weapon, at, by: hero, victim: String::new() });
                    }
                }
                "item.give" => {
                    let (from, to) = (text_of(a, "from"), text_of(a, "to"));
                    let gift = state.chars.get(&from).is_some_and(|c| c.kind == "pc");
                    let Some(npc) = state.chars.get(&to).filter(|c| c.kind == "npc" && gift) else { continue };
                    let person = data::person_of(state, &from);
                    let key = (npc.id.clone(), person.clone());
                    if self.gifts.get(&key).is_none_or(|at| t.now >= at + 60_000) {
                        self.gifts.insert(key, t.now);
                        let tr = data::trust(npc, &person);
                        out.push(Cmd::Write(data::set_trust(&npc.id, &person, Trust { w: tr.w + 6, ..tr })));
                        out.push(Cmd::Mood { npc: npc.id.clone(), mood: "froh" });
                    }
                }
                "loot.take" => {
                    let hero = text_of(a, "char");
                    let bag = scene.tokens.get(&text_of(a, "id")).is_some_and(|x| x.extra.contains_key("bag"));
                    // liegengelassene Beutel gehören niemandem
                    if let Some(at) = cell(&hero).filter(|_| !bag) {
                        events.push(Event { cause: Cause::Theft, at, by: hero, victim: "kiste".into() });
                    }
                }
                "fight.attack" | "fight.cast" => {
                    let hero = text_of(a, "who");
                    let target = scene.tokens.get(&text_of(a, "target")).and_then(|x| state.chars.get(&x.char)).filter(|c| c.kind == "npc");
                    let pc = state.chars.get(&hero).is_some_and(|c| c.kind == "pc");
                    if let Some(npc) = target.filter(|_| pc) {
                        let person = data::person_of(state, &hero);
                        let tr = data::trust(npc, &person);
                        // nur der erste Angriff zählt so schwer
                        if tr.w > 5 {
                            out.push(Cmd::Write(data::set_trust(&npc.id, &person, Trust { w: (tr.w - 40).max(5), offen: false })));
                        }
                    }
                }
                _ => {}
            }
        }
    }

    /// Vertrauen durchs Reden; Nettes zählt nur begrenzt, sonst ließe es sich herbeidanken.
    pub fn speak_effect(&mut self, now: u64, ch: &Char, person: &str, change: i32, out: &mut Vec<Cmd>) {
        let mut change = change;
        if change > 0 {
            let slot = self.gained.entry((ch.id.clone(), person.to_string())).or_insert((now, 0));
            if now >= slot.0 + 60_000 {
                *slot = (now, 0);
            }
            change = change.min(TALK_GAIN - slot.1).max(0);
            slot.1 += change;
        }
        let known = data::trusted(ch).iter().any(|k| k.0 == person);
        if change == 0 && known {
            return;
        }
        // mehrere Änderungen in einem Zug bauen aufeinander auf
        let pending = out.iter().rev().find_map(|c| match c {
            Cmd::Write(w) if w["path"][1] == ch.id.as_str() && w["path"][2] == data::TRUST && w["path"][3] == person => serde_json::from_value::<Trust>(w["value"].clone()).ok(),
            _ => None,
        });
        let tr = pending.unwrap_or_else(|| data::trust(ch, person));
        out.push(Cmd::Write(data::set_trust(&ch.id, person, Trust { w: tr.w + change, ..tr })));
    }

    /// Wer es sieht, reagiert: ein Satz, ein Gefühl, vielleicht ein paar Schritte.
    fn react(&mut self, t: &Table, scene: &Scene, folk: &[(&Char, &Token)], e: &Event, out: &mut Vec<Cmd>) {
        let now = t.now;
        let state = t.state;
        let thief_of = e.cause == Cause::Theft;
        let mut witnesses: Vec<&(&Char, &Token)> = folk.iter().filter(|(ch, me)| ch.id == e.victim || Eyes::new(scene, me).sees(e.at, if e.cause == Cause::Fight { 10 } else { 8 })).collect();
        // Aus einer Kiste nehmen stört nur, wer darauf achtet
        if thief_of && e.victim == "kiste" {
            witnesses.retain(|w| matches!(data::role(w.0), data::Role::Guard | data::Role::Merchant));
        }
        witnesses.sort_by_key(|w| (w.0.id != e.victim, steps(cell_of(w.1), e.at), &w.0.id));
        let culprit = scene.tokens.values().find(|x| x.char == e.by && x.layer != "prop");
        let goal = culprit.map_or(e.at, cell_of);
        let mut spoken: Vec<String> = Vec::new();
        let mut alarm = false;
        let mut claimed: BTreeSet<Cell> = BTreeSet::new();
        for (ch, me) in &witnesses {
            let Some(m) = self.minds.get_mut(&ch.id) else { continue };
            if m.reacted.get(&e.cause).is_some_and(|at| now < at + REACT_GAP) {
                continue;
            }
            m.reacted.insert(e.cause, now);
            m.rest = now + SETTLE;
            let n = m.calls;
            m.calls += 1;
            let own = ch.id == e.victim;
            let temper = data::temper(ch);
            let choice = data::npc(ch).gefahr;
            let wants = match choice.as_str() {
                "" => None,
                x => Some(x.to_string()),
            };
            let calls_guard = wants.as_deref() == Some("wache") || (wants.is_none() && temper == Temper::Civil && matches!(e.cause, Cause::Weapon | Cause::Theft));
            let has_guard = folk.iter().any(|f| f.0.id != ch.id && data::temper(f.0) == Temper::Guard);
            let (cause, mood) = match e.cause {
                Cause::FightOver => (Cause::FightOver, ""),
                _ if calls_guard && has_guard && !alarm => {
                    alarm = true;
                    (Cause::Aid, "angst")
                }
                c => {
                    let mood = match (c, temper, own) {
                        (_, Temper::Guard, _) => "wuetend",
                        (_, Temper::Timid, _) => "angst",
                        (Cause::Theft, _, _) => "wuetend",
                        (Cause::Fight, _, _) | (Cause::Hurt, _, true) => "angst",
                        _ => "ueberrascht",
                    };
                    (c, mood)
                }
            };
            if !mood.is_empty() {
                out.push(Cmd::Mood { npc: ch.id.clone(), mood });
            }
            if spoken.len() < 2 {
                let mut text = data::remark(ch, cause, n);
                // nicht zwei dasselbe im Chor
                if spoken.contains(&text) {
                    text = data::remark(ch, cause, n.wrapping_add(1));
                }
                if !spoken.contains(&text) {
                    self.say(&ch.id, &text, false, now);
                    self.spoke = Some(now);
                    spoken.push(text);
                }
            }
            // Vertrauen leidet bei denen, die es mit ansehen
            if !e.by.is_empty() {
                let loss = match e.cause {
                    Cause::Theft => 25,
                    Cause::Weapon if temper != Temper::Brave => 5,
                    _ => 0,
                };
                if loss > 0 {
                    let person = data::person_of(state, &e.by);
                    let tr = data::trust(ch, &person);
                    out.push(Cmd::Write(data::set_trust(&ch.id, &person, Trust { w: tr.w - loss, offen: false })));
                }
            }
            if !Self::may_move(t, ch, me) || e.cause == Cause::Fight || e.cause == Cause::FightOver {
                continue;
            }
            let here = cell_of(me);
            let danger: Vec<Cell> = if culprit.is_some() { vec![goal] } else { vec![e.at] };
            let act = match (wants.as_deref(), temper) {
                (Some("flucht"), _) => "flucht",
                (Some("verstecken"), _) => "verstecken",
                (Some(_), _) => "",
                (None, Temper::Guard) if !own => "hin",
                (None, Temper::Guard | Temper::Brave) => "",
                (None, _) if own => "flucht",
                (None, Temper::Timid) => "verstecken",
                (None, Temper::Civil) if e.cause == Cause::Weapon && steps(here, goal) <= 4 => "zurueck",
                _ => "",
            };
            let path = match act {
                "flucht" => walk::away(scene, me, &danger, 8),
                "verstecken" => walk::hide_from(scene, me, culprit.into_iter()).filter(|p| !p.is_empty()).unwrap_or_else(|| walk::away(scene, me, &danger, 6)),
                "zurueck" => walk::away(scene, me, &danger, 3),
                "hin" => self.approach(scene, me, goal, &mut claimed),
                _ => Vec::new(),
            };
            if let Some(cmd) = self.start(t, ch, me, path) {
                out.push(cmd);
            }
        }
        if !alarm {
            return;
        }
        // Gerufene Wachen kommen auch, wenn sie es nicht gesehen haben
        for (ch, me) in folk.iter().filter(|f| data::temper(f.0) == Temper::Guard && data::npc(f.0).gefahr.is_empty()) {
            if witnesses.iter().any(|w| w.0.id == ch.id) || steps(cell_of(me), e.at) > 20 || !Self::may_move(t, ch, me) {
                continue;
            }
            self.say(&ch.id, "Was ist hier los?", false, now);
            out.push(Cmd::Mood { npc: ch.id.clone(), mood: "ueberrascht" });
            let path = self.approach(scene, me, goal, &mut claimed);
            if let Some(cmd) = self.start(t, ch, me, path) {
                out.push(cmd);
            }
        }
    }

    /// Bis neben das Ziel, aber nicht zwei auf dasselbe Feld
    fn approach(&mut self, scene: &Scene, me: &Token, goal: Cell, claimed: &mut BTreeSet<Cell>) -> Vec<Cell> {
        let path = walk::towards(scene, me, goal, false).unwrap_or_default();
        match path.last() {
            Some(end) if claimed.insert(*end) => path,
            _ => Vec::new(),
        }
    }
}

#[cfg(test)]
#[path = "life_tests.rs"]
mod tests;
