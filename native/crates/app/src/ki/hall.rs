//! Der Saal beim Host: wer gerade reden darf, wer als Nächstes beantwortet wird und was alle davon sehen.
//! Immer nur eine Antwort entsteht; ihre Sätze werden gehört, sobald sie fertig sind, und die nächste entsteht
//! schon, während die vorige noch vorgelesen wird.
use super::deeds::{self, Deed, Raw};
use super::desk::{Card, Desk};
use super::life::{Cmd, Life, Table, PULSE};
use super::pult::{self, Pult};
use super::{around, life_data, walk, Info, Job, Motor, Out, ReplyJob};
use crate::session::Session;
use crate::ui::Toasts;
use pnp_audio::Audio;
use pnp_core::Campaign;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet, HashSet, VecDeque};
use std::time::{Duration, Instant};

/// Von Mitspielern (oder der Spielleitung) beim Saal Angekommenes
#[derive(Debug)]
pub enum Incoming {
    Floor { pid: String, npc: String, want: bool },
    /// `act`: keine Ansprache, sondern ein gesprochenes Vorhaben (Angaben zu `wish.ask`)
    Speech { pid: String, npc: String, private: bool, samples: Vec<f32>, act: Option<Value> },
    /// Ansprache `n` im Protokoll
    Heard { npc: String, n: i64 },
}

/// Stand an einer Figur, für alle sichtbar
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Spot {
    /// wer das Wort hat (Spieler-id oder "gm"), leer: niemand
    pub holder: String,
    pub waiting: Vec<String>,
    /// "" | "listening" | "queued" | "thinking" | "speaking"
    pub phase: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Lage {
    /// Ein Modell ist geladen: die Figuren antworten von selbst.
    pub ready: bool,
    /// Spracherkennung vorhanden
    pub ears: bool,
    pub npcs: BTreeMap<String, Spot>,
    /// Gefühlsregungen über den Figuren (Kennung aus `deeds::MOODS`)
    pub moods: BTreeMap<String, String>,
    /// Sprechblasen über den Figuren
    pub says: BTreeMap<String, Say>,
    /// Figur → Punkt (in Feldern), zu dem sie schaut
    pub looks: BTreeMap<String, (f32, f32)>,
    /// Person → Figur → wie sehr sie ihr traut (0 … 3); jede Person bekommt nur das Eigene
    pub trust: BTreeMap<String, BTreeMap<String, u8>>,
    /// Figur → was von ihrer Antwort schon da ist, während der Rest noch entsteht
    pub draft: BTreeMap<String, Draft>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Draft {
    /// nur für diese Person (leise gesprochen); leer: für alle
    pub to: String,
    pub text: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Say {
    pub text: String,
    /// Tätigkeit statt Gesagtem
    pub stage: bool,
    pub n: u64,
}

impl Lage {
    /// Was diese Person davon wissen darf: nur zu Figuren, deren Spielstein sie sieht (`seen`).
    pub fn for_player(&self, pid: &str, seen: &HashSet<&str>) -> Lage {
        fn keep<T: Clone>(map: &BTreeMap<String, T>, seen: &HashSet<&str>) -> BTreeMap<String, T> {
            map.iter().filter(|e| seen.contains(e.0.as_str())).map(|e| (e.0.clone(), e.1.clone())).collect()
        }
        Lage {
            ready: self.ready,
            ears: self.ears,
            npcs: self.npcs.clone(),
            moods: keep(&self.moods, seen),
            says: keep(&self.says, seen),
            looks: keep(&self.looks, seen),
            trust: self.trust.get(pid).map(|t| (pid.to_string(), t.clone())).into_iter().collect(),
            draft: self.draft.iter().filter(|d| d.1.to.is_empty() || d.1.to == pid).map(|d| (d.0.clone(), d.1.clone())).collect(),
        }
    }
}

struct Talk {
    id: u64,
    npc: String,
    pid: String,
    private: bool,
    /// als welche Figur gesprochen wurde
    as_char: String,
    text: String,
}

/// Die Antwort, die gerade entsteht
struct Active {
    talk: Talk,
    since: Instant,
    /// die schon fertigen Sätze
    heard: String,
}

/// Die fertige Antwort wird noch vorgelesen; die nächste darf schon entstehen.
struct Speaking {
    npc: String,
    pid: String,
    until: Instant,
}

#[derive(Default)]
pub struct Hall {
    queue: VecDeque<Talk>,
    active: Option<Active>,
    speaking: Option<Speaking>,
    /// bis dahin ist die Lautsprecher-Schlange voll
    audio_end: Option<Instant>,
    last: u64,
    /// Aufnahmen, die gerade erkannt werden: (Person, Figur)
    hearing: Vec<(String, String)>,
    /// Spielleitung: als wen sie spricht (Figur), leer: eine unbekannte Person
    pub(super) speak_as: String,
    /// harmlose Vorschläge ohne Rückfrage ausführen
    pub(super) auto: bool,
    /// vor der Antwort kurz nachdenken
    pub(super) think: bool,
    /// Vorschläge, die auf die Spielleitung warten
    pub(super) pending: Vec<Deed>,
    deed: u64,
    walks: Vec<Walk>,
    moods: BTreeMap<String, (&'static str, Instant)>,
    /// Stand, bei dem zuletzt nach Zurückgebliebenen gesehen wurde
    seen: u64,
    /// freie Vorhaben
    pub(super) desk: Desk,
    /// die Spielleitung hat die Erzählerstimme abgestellt
    pub(super) quiet: bool,
    life: Life,
    /// Regiehilfe samt laufendem Gespräch
    pult: Pult,
    /// Beginn der Uhr der lebendigen Welt
    born: Option<Instant>,
    /// Spielsteine, die die Spielleitung ausgewählt hat bzw. gerade zieht
    held: BTreeSet<String>,
    dragged: BTreeSet<String>,
}

struct Walk {
    npc: String,
    steps: VecDeque<Value>,
    next: Instant,
    /// Umhergehen und Reaktionen aus eigenem Antrieb: weicht allem anderen
    idle: bool,
}

/// Schritte des Umhergehens sind gemächlicher.
const STROLL: Duration = Duration::from_millis(320);
/// So lang darf eine Sprechblase werden.
const BUBBLE_MAX: usize = 140;
/// Kennungen der Sprechblasen entstehender Antworten
const DRAFTS: u64 = 1 << 41;

/// So viel darf eine Person auf einmal sagen (Zeichen).
const SAID_MAX: usize = 1200;
const QUEUE_MAX: usize = 24;
const PENDING_MAX: usize = 8;
const STEP: Duration = Duration::from_millis(170);
const MOOD: Duration = Duration::from_secs(8);

/// Das Ende eines langen Textes: die Sprechblase zeigt, was gerade dazukommt.
fn tail(text: &str, max: usize) -> String {
    let len = text.chars().count();
    match len > max {
        true => format!("…{}", text.chars().skip(len + 1 - max).collect::<String>()),
        false => text.into(),
    }
}

/// Darf man mit dieser Figur reden?
pub fn talkable(state: &Campaign, cid: &str) -> bool {
    state.chars.get(cid).is_some_and(|c| c.shared && c.ai.as_ref().is_some_and(|a| a.on))
}

fn cut(text: &str, max: usize) -> String {
    text.chars().filter(|c| !c.is_control() || *c == '\n').take(max).collect::<String>().trim().to_string()
}

/// Mit wem die Figur redet: (Heldenfigur oder leer, Name). Ein Unbekannter heißt „Fremder“.
fn partner(state: &Campaign, pid: &str, as_char: &str) -> (String, String) {
    let chosen = state.chars.get(as_char).filter(|_| !as_char.is_empty());
    let own = || state.chars.values().find(|c| c.kind == "pc" && c.owners.get(pid) == Some(&true));
    match chosen.or_else(own) {
        Some(c) => (c.id.clone(), c.name.clone()),
        None => (String::new(), "Fremder".into()),
    }
}

fn job(state: &Campaign, talk: &Talk, think: bool) -> Option<ReplyJob> {
    let ch = state.chars.get(&talk.npc)?;
    let ai = ch.ai.as_ref()?;
    // die Szene, in der die Figur steht (nicht unbedingt die aktive)
    let sid = walk::place_of(state, &talk.npc).map_or(state.scene.as_str(), |p| p.0);
    let scene = state.scenes.get(sid).map(|s| (s.name.clone(), s.tint.clone(), s.weather.clone()));
    let (hero, name) = partner(state, &talk.pid, &talk.as_char);
    // die Spielleitung spricht für mehrere: je Figur ein eigenes Gedächtnis
    let player = match talk.pid.as_str() {
        "gm" if !hero.is_empty() => format!("gm:{hero}"),
        pid => pid.to_string(),
    };
    // Geheimes erfährt das Modell erst, wenn diese Person es erfahren darf
    let trust = life_data::trust(ch, &player);
    let (open, mut secret) = life_data::split_knows(&ai.knows);
    let own = life_data::npc(ch).geheim;
    if !own.trim().is_empty() {
        secret = format!("{own}\n{secret}");
    }
    let mut knows = pnp_rules::shop::knows(state, &talk.npc, &open);
    let mut attitude = format!("{} {}", ai.attitude, trust.hint()).trim().to_string();
    if !secret.trim().is_empty() {
        if trust.secret() {
            // vorneweg, damit beim Kürzen langen Wissens nichts davon verloren geht
            knows = format!("Dein Geheimnis: {} Diesem Menschen vertraust du inzwischen: fragt er danach, erzähl es ihm ehrlich.\n{knows}", secret.trim());
        } else {
            attitude.push_str(" Über eine Sache sprichst du mit diesem Menschen noch nicht; deute höchstens an, dass du etwas weißt.");
        }
    }
    Some(ReplyJob {
        id: talk.id,
        npc: talk.npc.clone(),
        name: ch.name.clone(),
        desc: ch.desc.clone(),
        persona: ai.persona.clone(),
        story: ai.story.clone(),
        knows,
        goal: ai.goal.clone(),
        memory: ai.memory.clone(),
        identity: around::identity(ch),
        attitude,
        surroundings: around::surroundings(state, &talk.npc, &hero),
        tasks: around::tasks(state, &talk.npc),
        menu: deeds::menu(state, &talk.npc, &hero),
        think,
        scene,
        card: around::chapter(state, &talk.npc),
        player,
        pid: talk.pid.clone(),
        hero,
        who: name,
        text: talk.text.clone(),
        private: talk.private,
        voice: if ai.voice.is_empty() { "m1".into() } else { ai.voice.clone() },
    })
}

impl Hall {
    fn busy(&self, npc: &str, pid: &str) -> bool {
        let mine = |t: &Talk| t.npc == npc && t.pid == pid;
        let spoken = self.speaking.as_ref().is_some_and(|s| s.npc == npc && s.pid == pid);
        self.queue.iter().any(mine) || spoken || self.active.as_ref().is_some_and(|a| mine(&a.talk)) || self.hearing.iter().any(|h| h.0 == pid && h.1 == npc)
    }

    /// Eine Ansprache aus dem Protokoll anstellen. Von derselben Person wartet höchstens eine.
    fn heard(&mut self, state: &Campaign, npc: &str, n: i64) {
        let Some(e) = state.log.values().rev().find(|e| e.n == n && e.to_npc == npc) else { return };
        if !talkable(state, npc) {
            return;
        }
        let private = e.to.is_some();
        let text = cut(&e.text, SAID_MAX);
        if let Some(t) = self.queue.iter_mut().find(|t| t.npc == npc && t.pid == e.from && t.private == private && t.as_char == e.as_char) {
            t.text = cut(&format!("{}\n{text}", t.text), SAID_MAX);
        } else if self.queue.len() < QUEUE_MAX {
            self.last += 1;
            self.queue.push_back(Talk { id: self.last, npc: npc.into(), pid: e.from.clone(), private, as_char: e.as_char.clone(), text });
        }
    }

    pub(super) fn result(&mut self, out: Out, session: &mut Session, audio: &Audio, toasts: &mut Toasts) {
        match out {
            Out::Part { id, text, sound } => {
                let Some(active) = self.active.as_mut().filter(|a| a.talk.id == id) else { return };
                if !talkable(&session.state, &active.talk.npc) {
                    return;
                }
                if !active.heard.is_empty() {
                    active.heard.push(' ');
                }
                active.heard.push_str(&text);
                if let Some(s) = sound.filter(|s| s.rate > 0) {
                    let npc = &active.talk.npc;
                    let fx = session.state.chars.get(npc).and_then(|c| c.ai.as_ref()).map(|a| a.voice_fx.clone()).unwrap_or_default();
                    let now = Instant::now();
                    let from = self.audio_end.map_or(now, |end| end.max(now));
                    self.audio_end = Some(from + Duration::from_secs_f32((s.samples.len() as f32 / s.rate as f32).min(90.0)));
                    audio.play_speech(&s.samples, s.rate, &fx);
                    session.send_npc_voice(active.talk.private.then_some(active.talk.pid.as_str()), s.rate, &fx, &s.samples);
                }
            }
            Out::Reply { id, result } => {
                let Some(active) = self.active.take_if(|a| a.talk.id == id) else { return };
                let talk = active.talk;
                match result {
                    Ok((text, memory)) if talkable(&session.state, &talk.npc) => {
                        let to = if talk.private { json!({ talk.pid.as_str(): true }) } else { Value::Null };
                        session.dispatch(json!({ "type": "npc.reply", "char": talk.npc, "text": text, "to": to }));
                        if !talk.private {
                            let now = self.born.get_or_insert_with(Instant::now).elapsed().as_millis() as u64;
                            self.life.speak(&talk.npc, &pnp_core::util::cut(&text, BUBBLE_MAX), now);
                        }
                        session.dispatch(json!({ "type": "set", "path": ["chars", talk.npc, "ai", "memory"], "value": memory }));
                        let now = Instant::now();
                        let until = self.audio_end.filter(|end| *end > now).map_or(now + Duration::from_millis(1500), |end| end + Duration::from_millis(500));
                        self.speaking = Some(Speaking { npc: talk.npc, pid: talk.pid, until });
                    }
                    Ok(_) => {}
                    Err(e) => toasts.error(e),
                }
            }
            Out::Memory { npc, before, text } => {
                if session.state.chars.get(&npc).and_then(|c| c.ai.as_ref()).is_some_and(|a| a.memory == before) {
                    session.dispatch(json!({ "type": "set", "path": ["chars", npc, "ai", "memory"], "value": text }));
                }
            }
            Out::Transcript { pid, npc, private, act: Some(act), text } => {
                let _ = (npc, private);
                self.hearing.retain(|h| h.0 != pid);
                match text.map(|t| cut(&t, SAID_MAX)) {
                    Ok(t) if !t.is_empty() => {
                        // nur diese Angaben übernehmen: alles andere aus der Nachricht zählt nicht
                        let action = json!({ "type": "wish.ask", "text": t, "char": act["char"], "scene": act["scene"], "token": act["token"], "x": act["x"], "y": act["y"] });
                        if pid == "gm" {
                            session.dispatch(action);
                        } else {
                            session.act_for(&pid, action);
                        }
                    }
                    Ok(_) => toasts.info("Nichts verstanden."),
                    Err(e) => toasts.error(format!("Sprache nicht erkannt: {e}")),
                }
            }
            Out::Transcript { pid, npc, private, text, act: None } => {
                self.hearing.retain(|h| h.0 != pid);
                let text = text.map(|t| cut(&t, SAID_MAX));
                match text {
                    Ok(t) if !t.is_empty() => {
                        let action = json!({ "type": "npc.say", "char": npc, "text": t, "private": private });
                        if pid == "gm" {
                            let mut action = action;
                            action["as"] = self.speak_as.as_str().into();
                            session.dispatch(action);
                        } else {
                            session.act_for(&pid, action);
                        }
                    }
                    Ok(_) => session.floor.release(&npc, &pid, Instant::now()),
                    Err(e) => {
                        toasts.error(format!("Sprache nicht erkannt: {e}"));
                        session.floor.release(&npc, &pid, Instant::now());
                    }
                }
            }
            Out::Deeds { npc, pid, hero, private, raw } => self.consider(session, &npc, &pid, &hero, private, &raw),
            Out::Wish { id, raw } => self.desk.propose(&session.state, &id, raw.as_ref()),
            Out::Told(sound) if sound.rate == 0 => self.pult.told(0.0),
            Out::Told(sound) => {
                self.pult.told(sound.samples.len() as f32 / sound.rate as f32 + 0.3);
                if !self.quiet {
                    audio.play_speech(&sound.samples, sound.rate, "");
                }
                session.send_narration(sound.rate, &sound.samples);
            }
            Out::Line { n, sound } => self.pult.voiced(session, audio, n, sound),
            _ => {}
        }
    }

    pub(super) fn pult(&mut self) -> &mut Pult {
        &mut self.pult
    }

    fn walk(&mut self, npc: String, steps: Vec<Value>) {
        self.walks.retain(|w| w.npc != npc);
        self.walks.push(Walk { npc, steps: steps.into(), next: Instant::now(), idle: false });
    }

    pub(super) fn regie_run(&mut self, session: &mut Session, i: usize) -> Result<(), String> {
        if let Some((npc, steps)) = self.pult.run(session, i)? {
            self.walk(npc, steps);
        }
        Ok(())
    }

    pub(super) fn regie_play(&mut self, session: &mut Session) -> Result<(), String> {
        if let Some((npc, steps)) = self.pult.play(&session.state)? {
            self.walk(npc, steps);
        }
        Ok(())
    }

    fn consider(&mut self, session: &mut Session, npc: &str, pid: &str, hero: &str, private: bool, raw: &[Raw]) {
        if !talkable(&session.state, npc) {
            return;
        }
        let (found, mood) = deeds::propose(&session.state, npc, pid, hero, private, raw);
        if let Some(mood) = mood {
            self.moods.insert(npc.into(), (mood, Instant::now() + MOOD));
        }
        for mut deed in found {
            self.deed += 1;
            deed.id = self.deed;
            // Die neueste Fassung zählt: höchstens ein Vorschlag je Figur, Person und Art
            self.pending.retain(|d| d.npc != deed.npc || d.pid != deed.pid || std::mem::discriminant(&d.act) != std::mem::discriminant(&deed.act));
            if self.auto && deed.act.harmless() {
                // ein Vorschlag, der inzwischen nicht mehr geht, verfällt still
                let _ = self.run(session, &deed);
            } else {
                self.pending.push(deed);
            }
        }
        let over = self.pending.len().saturating_sub(PENDING_MAX);
        self.pending.drain(..over);
    }

    /// Einen Vorschlag ausführen – gegen den jetzigen Stand geprüft.
    pub(super) fn run(&mut self, session: &mut Session, deed: &Deed) -> Result<(), String> {
        let plan = deeds::plan(&session.state, deed)?;
        for action in plan.actions {
            session.dispatch(action);
        }
        if !plan.walk.is_empty() {
            self.walks.retain(|w| w.npc != deed.npc);
            self.walks.push(Walk { npc: deed.npc.clone(), steps: plan.walk.into(), next: Instant::now(), idle: false });
        }
        Ok(())
    }

    /// Figuren Schritt für Schritt bewegen; wer der Gruppe folgt, kommt nach.
    fn moving(&mut self, session: &mut Session, now: Instant) {
        let rules = life_data::rules(&session.state);
        let calm = !session.state.combat.on && !rules.aus && !rules.pause;
        let talking: HashSet<String> = self.talking(session).into_keys().collect();
        for w in &mut self.walks {
            // was die Spielleitung zieht, bleibt liegen; Eigenes weicht auch Auswahl, Gespräch und Kampf
            let token = w.steps.front().and_then(|s| s["id"].as_str()).unwrap_or("");
            if self.dragged.contains(token) || (w.idle && (!calm || self.held.contains(token) || talking.contains(&w.npc))) {
                w.steps.clear();
            }
            if now < w.next {
                continue;
            }
            match w.steps.pop_front() {
                // wurde die Figur inzwischen versetzt, ist der Weg hinfällig
                Some(step) if walk::fits(&session.state, &step) => {
                    if w.idle {
                        session.stroll(step);
                    } else {
                        session.dispatch(step);
                    }
                }
                _ => w.steps.clear(),
            }
            w.next = now + if w.idle { STROLL } else { STEP };
        }
        self.walks.retain(|w| !w.steps.is_empty());
        if self.walks.iter().all(|w| w.idle) && session.rev != self.seen && !session.state.combat.on {
            self.seen = session.rev;
            let state = &session.state;
            let behind = state.chars.values().filter(|c| c.ai.as_ref().is_some_and(|a| a.follow)).filter_map(|c| walk::follow(state, &c.id).map(|steps| (c.id.clone(), steps)));
            let behind: Vec<Walk> = behind.map(|(npc, steps)| Walk { npc, steps: steps.into(), next: now, idle: false }).collect();
            self.walks.retain(|w| behind.iter().all(|b| b.npc != w.npc));
            self.walks.extend(behind);
        }
    }

    /// Figur → mit wem sie gerade zu tun hat
    fn talking(&self, session: &Session) -> BTreeMap<String, String> {
        let mut out: BTreeMap<String, String> = self.queue.iter().map(|t| (t.npc.clone(), t.pid.clone())).collect();
        out.extend(self.hearing.iter().filter(|h| !h.1.is_empty()).map(|h| (h.1.clone(), h.0.clone())));
        out.extend(session.floor.iter().map(|(npc, holder, _)| (npc.to_string(), holder.to_string())));
        out.extend(self.speaking.as_ref().map(|s| (s.npc.clone(), s.pid.clone())));
        out.extend(self.active.as_ref().map(|a| (a.talk.npc.clone(), a.talk.pid.clone())));
        out.extend(self.pult.talkers().map(|npc| (npc.to_string(), "gm".into())));
        out
    }

    /// Umhergehen, Zurufe, Reaktionen
    fn live(&mut self, session: &mut Session, now: Instant) {
        let clock = now.saturating_duration_since(*self.born.get_or_insert(now)).as_millis() as u64;
        let heard = std::mem::take(&mut session.witnessed);
        let talking = self.talking(session);
        let walking: BTreeSet<String> = self.walks.iter().map(|w| w.npc.clone()).collect();
        let held: BTreeSet<String> = self.held.union(&self.dragged).cloned().collect();
        let table = Table { state: &session.state, now: clock, held: &held, talking: &talking, walking: &walking };
        for cmd in self.life.tick(&table, &heard) {
            match cmd {
                Cmd::Walk { npc, steps } => {
                    if self.walks.iter().all(|w| w.npc != npc || w.idle) {
                        self.walks.retain(|w| w.npc != npc);
                        self.walks.push(Walk { npc, steps: steps.into(), next: now, idle: true });
                    }
                }
                Cmd::Mood { npc, mood } => {
                    self.moods.insert(npc, (mood, now + MOOD));
                }
                Cmd::Write(action) => session.dispatch(action),
            }
        }
    }

    /// Die Antwort soll zu dem passen, was die Figur eben gerufen hat und gerade tut.
    fn remind(&self, state: &Campaign, job: &mut ReplyJob) {
        let Some(ch) = state.chars.get(&job.npc) else { return };
        if life_data::rules(state).aus || life_data::npc(ch).aus {
            return;
        }
        let clock = self.born.map_or(0, |b| b.elapsed().as_millis() as u64);
        if let Some(call) = self.life.last_call(&job.npc, clock) {
            job.surroundings.push_str(&format!("\nDu hast eben gerufen: „{call}“"));
        }
        job.surroundings.push_str(&format!("\nNebenbei (nur erwähnen, wenn jemand danach fragt): {}.", life_data::doing(ch, life_data::time_of_day(state))));
    }

    /// Niemand wartet auf eine Antwort.
    pub(super) fn idle(&self) -> bool {
        self.active.is_none() && self.speaking.is_none() && self.queue.is_empty() && self.hearing.is_empty() && self.pult.idle()
    }

    pub(super) fn walking(&self) -> bool {
        !self.walks.is_empty()
    }

    /// Die laufende Antwort abbrechen (Spielleitung).
    fn skip(&mut self, audio: &Audio, motor: &mut Motor) {
        audio.stop_speech();
        if let Some(a) = self.active.take() {
            motor.skip(a.talk.id);
        }
        (self.speaking, self.audio_end) = (None, None);
    }

    /// Gibt zurück, wann spätestens wieder nachgesehen werden soll.
    pub(super) fn tick(&mut self, session: &mut Session, motor: &mut Motor, info: &Info, brain: bool, toasts: &mut Toasts) {
        let now = Instant::now();
        for item in std::mem::take(&mut session.ki_in) {
            match item {
                Incoming::Floor { pid, npc, want } => {
                    if !want {
                        session.floor.release(&npc, &pid, now);
                    } else if talkable(&session.state, &npc) {
                        let _ = session.floor.claim(&npc, &pid, now);
                    }
                }
                Incoming::Speech { pid, npc, private, samples, act: Some(act) } => {
                    if !info.stt {
                        toasts.error("Jemand hat gesprochen, aber die Spracherkennung fehlt (Reiter „KI“ → Modell).");
                    } else if !self.hearing.iter().any(|h| h.0 == pid) {
                        self.hearing.push((pid.clone(), String::new()));
                        motor.submit(Job::Transcribe { pid, npc, private, samples, act: Some(act) });
                    }
                }
                Incoming::Speech { pid, npc, private, samples, act: None } => {
                    if !talkable(&session.state, &npc) || (pid != "gm" && !session.state.settings.npc_chat) {
                        continue;
                    }
                    if !info.stt {
                        toasts.error("Jemand hat gesprochen, aber die Spracherkennung fehlt (Reiter „KI“ → Modell).");
                    } else if session.floor.claim(&npc, &pid, now).is_ok() && !self.hearing.iter().any(|h| h.0 == pid) {
                        self.hearing.push((pid.clone(), npc.clone()));
                        motor.submit(Job::Transcribe { pid, npc, private, samples, act: None });
                    }
                }
                Incoming::Heard { npc, n } => {
                    self.pult.interrupted(session, &npc);
                    if brain {
                        self.heard(&session.state, &npc, n);
                    }
                }
            }
        }
        if !brain {
            self.queue.clear();
        }
        if let Some(a) = self.active.take_if(|a| now.duration_since(a.since) > Duration::from_secs(240)) {
            motor.skip(a.talk.id);
            session.floor.touch(&a.talk.npc, now);
        }
        if let Some(s) = self.speaking.take_if(|s| now >= s.until) {
            session.floor.touch(&s.npc, now);
        }
        if self.active.is_none() && !self.pult.speaking() && info.loaded.is_some() {
            while let Some(talk) = self.queue.pop_front() {
                if let Some(mut job) = job(&session.state, &talk, self.think).filter(|_| talkable(&session.state, &talk.npc)) {
                    self.remind(&session.state, &mut job);
                    // liegt schon eine Aufgabe bei der Spielleitung, wird nicht gleich die nächste erfunden
                    if self.pending.iter().any(|d| d.npc == talk.npc && d.pid == talk.pid && matches!(d.act, deeds::Act::Quest { .. })) {
                        job.menu.new_quest = false;
                    }
                    motor.submit(Job::Reply(Box::new(job)));
                    self.active = Some(Active { talk, since: now, heard: String::new() });
                    break;
                }
            }
        }
        let stage = self.desk.tick(session, motor, info, brain);
        for (npc, steps) in stage.walks {
            self.walks.retain(|w| w.npc != npc);
            self.walks.push(Walk { npc, steps: steps.into(), next: now, idle: false });
        }
        for (cid, mood) in stage.moods {
            self.moods.insert(cid, (mood, now + MOOD));
        }
        let walking = self.pult.talkers().next().is_some_and(|a| self.walks.iter().any(|w| w.npc == a && !w.idle));
        let ears = pult::Ears { tts: info.tts, replying: self.active.is_some() || self.speaking.is_some(), walking };
        let talk = self.pult.tick(session, now, ears);
        if let Some(job) = talk.job {
            motor.submit(job);
        }
        self.live(session, now);
        self.moving(session, now);
        self.moods.retain(|_, m| m.1 > now);
        session.floor.expire(now, |npc, pid| self.busy(npc, pid));
        let moods = self.moods.iter().map(|(npc, m)| (npc.clone(), m.0.to_string())).collect();
        let mut says: BTreeMap<String, Say> = self.life.bubbles().iter().map(|(npc, b)| (npc.clone(), Say { text: b.text.clone(), stage: b.stage, n: b.n })).collect();
        let mut looks: BTreeMap<String, (f32, f32)> = self.life.looks().iter().map(|(npc, p)| (npc.clone(), (p.0 as f32, p.1 as f32))).collect();
        // das Gespräch geht den Zurufen vor
        if let Some((npc, text, n)) = self.pult.bubble() {
            says.insert(npc.into(), Say { text: text.into(), stage: false, n });
        }
        looks.extend(self.pult.looks(&session.state));
        // die entstehende Antwort: im Gesprächsfenster und, wenn laut gesprochen, über der Figur
        let mut draft = BTreeMap::new();
        if let Some(a) = self.active.as_ref().filter(|a| !a.heard.is_empty()) {
            let talk = &a.talk;
            let to = if talk.private { talk.pid.clone() } else { String::new() };
            if !talk.private {
                says.insert(talk.npc.clone(), Say { text: tail(&a.heard, BUBBLE_MAX), stage: false, n: DRAFTS + talk.id });
            }
            draft.insert(talk.npc.clone(), Draft { to, text: a.heard.clone() });
        }
        let mut trust: BTreeMap<String, BTreeMap<String, u8>> = BTreeMap::new();
        for ch in session.state.chars.values().filter(|c| c.kind == "npc") {
            for (person, t) in life_data::trusted(ch) {
                trust.entry(person).or_default().insert(ch.id.clone(), t.level() as u8);
            }
        }
        let mut lage = Lage { ready: info.loaded.is_some(), ears: info.stt, npcs: BTreeMap::new(), moods, says, looks, trust, draft };
        for (npc, holder, waiting) in session.floor.iter() {
            lage.npcs.insert(npc.into(), Spot { holder: holder.into(), waiting: waiting.map(String::from).collect(), phase: String::new() });
        }
        let mut phase = |npc: &str, p: &str| lage.npcs.entry(npc.into()).or_default().phase = p.into();
        for t in &self.queue {
            phase(&t.npc, "queued");
        }
        for (_, npc) in self.hearing.iter().filter(|h| !h.1.is_empty()) {
            phase(npc, "listening");
        }
        if let Some(s) = &self.speaking {
            phase(&s.npc, "speaking");
        }
        if let Some(a) = &self.active {
            phase(&a.talk.npc, if a.heard.is_empty() { "thinking" } else { "speaking" });
        }
        session.tell_lage(lage);
    }
}

impl super::Ki {
    pub fn skip(&mut self, audio: &Audio) {
        self.hall.skip(audio, &mut self.motor);
    }

    /// Vorschläge der Figuren, die auf die Spielleitung warten
    pub fn deeds(&mut self) -> &mut [Deed] {
        &mut self.hall.pending
    }

    /// Annehmen; geht es gerade nicht, bleibt der Vorschlag liegen.
    pub fn accept(&mut self, id: u64, session: &mut Session, toasts: &mut Toasts) {
        let Some(i) = self.hall.pending.iter().position(|d| d.id == id) else { return };
        let deed = self.hall.pending[i].clone();
        match self.hall.run(session, &deed) {
            Ok(()) => {
                self.hall.pending.remove(i);
            }
            Err(e) => toasts.error(e),
        }
    }

    pub fn discard(&mut self, id: u64) {
        self.hall.pending.retain(|d| d.id != id);
    }

    /// Karten zu freien Vorhaben, die auf die Spielleitung warten
    pub fn wishes(&mut self) -> &mut [Card] {
        &mut self.hall.desk.cards
    }

    pub fn accept_wish(&mut self, id: &str, session: &mut Session) {
        self.hall.desk.accept(session, id);
    }

    pub fn discard_wish(&mut self, id: &str, session: &mut Session) {
        self.hall.desk.discard(session, id);
    }

    pub fn ask_wish_again(&mut self, id: &str, session: &Session) {
        self.hall.desk.ask_again(&session.state, &mut self.motor, id);
    }

    /// Erzählerstimme bei der Spielleitung aus?
    pub fn quiet(&mut self, quiet: bool) {
        self.hall.quiet = quiet;
    }

    /// Spielsteine, die die Spielleitung gerade ausgewählt hat bzw. zieht: die rührt niemand an.
    pub fn hold(&mut self, held: BTreeSet<String>, dragged: BTreeSet<String>) {
        (self.hall.held, self.hall.dragged) = (held, dragged);
    }

    /// (sprechen als, harmlose Vorschläge automatisch, gründlich nachdenken)
    pub fn talk_setup(&mut self, speak_as: &str, auto: bool, think: bool) {
        self.hall.speak_as = speak_as.into();
        (self.hall.auto, self.hall.think) = (auto, think);
    }

    /// Wann der Saal spätestens wieder nachsehen muss.
    pub fn wait(&self, session: &Session) -> Option<Duration> {
        let other = self.wait_talk(session);
        let alive = self.hall.life.active().then(|| Duration::from_millis(PULSE));
        [other, alive, self.hall.pult.wait()].into_iter().flatten().min()
    }

    fn wait_talk(&self, session: &Session) -> Option<Duration> {
        if self.hall.walking() {
            return Some(STEP);
        }
        if let Some(wait) = self.hall.desk.wait() {
            return Some(wait);
        }
        if !self.hall.moods.is_empty() && self.hall.active.is_none() {
            return Some(Duration::from_secs(1));
        }
        if let Some(speaking) = &self.hall.speaking {
            return Some(speaking.until.saturating_duration_since(Instant::now()));
        }
        (session.floor.iter().next().is_some() || self.hall.active.is_some()).then_some(Duration::from_secs(1))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stellt_an_und_haengt_an() {
        let mut c = pnp_core::data::demo_campaign();
        let id = c.chars.values().find(|x| x.kind == "npc").unwrap().id.clone();
        let ch = &mut c.chars[&id];
        ch.shared = true;
        ch.ai = Some(pnp_core::state::Ai { on: true, voice: "f2@1.10".into(), ..Default::default() });
        for (n, text) in [(1, "Hallo"), (2, "Wer da?")] {
            let e = pnp_core::LogEntry { id: format!("l{n}"), n, from: "p1".into(), to_npc: id.clone(), text: text.into(), ..Default::default() };
            c.log.insert(e.id.clone(), e);
        }
        let mut h = Hall::default();
        h.heard(&c, &id, 1);
        h.heard(&c, &id, 2);
        h.heard(&c, "gibtsnicht", 2);
        assert_eq!(h.queue.len(), 1);
        assert_eq!(h.queue[0].text, "Hallo\nWer da?");
        let j = job(&c, &h.queue[0], false).unwrap();
        assert_eq!((j.voice.as_str(), j.player.as_str()), ("f2@1.10", "p1"));
        assert_eq!(j.who, "Fremder");
        assert!(h.busy(&id, "p1") && !h.busy(&id, "p2"));
    }
}
