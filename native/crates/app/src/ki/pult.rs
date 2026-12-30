//! Das Regiepult beim Host: Vorschläge und Zwischenfall auf Karten, die nur die Spielleitung sieht, und das Gespräch
//! zweier Figuren, Zeile für Zeile vorgelesen. Alles steht sofort mit Vorlagen da; was das Modell schreibt, kommt
//! nach und verdrängt nichts, was die Spielleitung schon angefasst hat.
use super::regie::{self, Dialog, Idea, Move, Offer, RawIdea};
use super::walk::{self, cell_of};
use super::{Job, Kind};
use crate::session::Session;
use pnp_audio::Audio;
use pnp_core::util::{cut, random};
use pnp_core::Campaign;
use serde_json::{json, Value};
use std::collections::VecDeque;
use std::time::{Duration, Instant};

/// Was das Modell schreiben soll
#[derive(Debug, Clone)]
pub enum Ask {
    Suggest { scene: String, options: [Vec<(String, String)>; 3] },
    Incident { scene: String, event: String },
    /// (Name, was man von ihr mitbekommt)
    Talk { a: (String, String), b: (String, String), scene: String, topic: String },
}

/// Was es geschrieben hat
#[derive(Debug, Clone)]
pub enum Answer {
    Ideas(Vec<RawIdea>),
    Telling(String),
    /// (spricht B?, Satz)
    Talk(Vec<(bool, String)>),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Board {
    #[default]
    Ideas,
    Incident,
}

/// Eine Karte beim Spielleiter
#[derive(Debug, Clone)]
pub struct Card {
    pub idea: Idea,
    pub told: bool,
    pub done: bool,
    /// von Hand geändert
    pub edited: bool,
}

impl Card {
    fn new(idea: Idea) -> Card {
        Card { idea, told: false, done: false, edited: false }
    }

    pub fn touched(&self) -> bool {
        self.told || self.done || self.edited
    }
}

/// Das vorbereitete Gespräch
#[derive(Debug, Clone, Default)]
pub struct Script {
    pub dialog: Option<Dialog>,
    /// Vorschlag des Modells, der wartet, weil an der Vorlage schon gearbeitet wurde
    pub offered: Option<Dialog>,
    pub edited: bool,
}

struct Line {
    n: u64,
    npc: String,
    text: String,
    /// Die Stimme ist noch unterwegs.
    waiting: bool,
    until: Instant,
}

struct Playing {
    a: String,
    b: String,
    lines: VecDeque<(String, String)>,
    said: Vec<(String, String)>,
    total: usize,
    line: Option<Line>,
    /// erst aufeinander zugehen
    walking: bool,
    /// ein ganzes Gespräch, das sich beide merken (nicht nur ein Satz zu einer Karte)
    talk: bool,
}

/// Was der Saal nach einem Schritt tun soll
#[derive(Default)]
pub(super) struct Stage {
    pub job: Option<Job>,
}

/// Wie es in diesem Augenblick steht
#[derive(Clone, Copy)]
pub(super) struct Ears {
    /// Sprachausgabe vorhanden
    pub tts: bool,
    /// Eine Figur antwortet gerade jemandem.
    pub replying: bool,
    /// Die erste Figur ist noch unterwegs.
    pub walking: bool,
}

#[derive(Default)]
pub struct Pult {
    pub board: Board,
    pub cards: Vec<Card>,
    /// Sätze des Modells, die noch nicht auf den Karten stehen
    pub offered: Option<Vec<Idea>>,
    /// Gespräch: wer mit wem, worüber (Eingaben der Oberfläche)
    pub a: String,
    pub b: String,
    pub topic: String,
    pub script: Script,
    /// Hinweis der letzten Anfrage
    pub note: String,
    offers: [Vec<Offer>; 3],
    recent: VecDeque<String>,
    /// laufende Anfrage ans Modell
    pending: Option<u64>,
    last: u64,
    seed: u32,
    playing: Option<Playing>,
    /// Bis dahin wird noch erzählt.
    quiet_at: Option<Instant>,
    /// Die Erzählerstimme ist noch unterwegs.
    telling: Option<Instant>,
    bubble: Option<(String, String, Instant, u64)>,
}

/// So lange darf eine Stimme auf sich warten lassen.
const PATIENCE: Duration = Duration::from_secs(40);
/// Kennungen der Sprechblasen, die keine aus der lebendigen Welt sein können
const BUBBLES: u64 = 1 << 40;
const RECENT: usize = 12;

/// Lesezeit ohne Sprachausgabe
fn reading(text: &str) -> Duration {
    Duration::from_secs_f32((1.5 + text.chars().count() as f32 * 0.055).clamp(2.5, 9.0))
}

fn voice(state: &Campaign, cid: &str) -> (String, String) {
    let Some(c) = state.chars.get(cid) else { return ("m1".into(), String::new()) };
    match c.ai.as_ref().filter(|a| !a.voice.is_empty()) {
        Some(ai) => (ai.voice.clone(), ai.voice_fx.clone()),
        None => (if pnp_core::persona::guess_gender(&[&c.name, &c.desc]) == "f" { "f2" } else { "m2" }.into(), String::new()),
    }
}

impl Pult {
    /// Die Nummer der laufenden Anfrage
    pub fn thinking(&self) -> Option<u64> {
        self.pending
    }

    fn next(&mut self) -> u64 {
        self.last += 1;
        self.last
    }

    fn remember_keys(&mut self) {
        for c in &self.cards {
            self.recent.push_back(c.idea.offer.key.clone());
        }
        while self.recent.len() > RECENT {
            self.recent.pop_front();
        }
    }

    fn recent(&self) -> Vec<String> {
        self.recent.iter().cloned().collect()
    }

    fn ask(&mut self, ask: Ask) -> Job {
        let n = self.next();
        self.pending = Some(n);
        Job::Regie { n, ask: Box::new(ask) }
    }

    fn clear(&mut self) {
        (self.offered, self.pending) = (None, None);
        self.note.clear();
    }

    /// Drei Vorschläge aus den Vorlagen; mit Modell kommt die Anfrage zurück.
    pub(super) fn suggest(&mut self, state: &Campaign, model: bool) -> Option<Job> {
        self.clear();
        self.seed = (random() * f64::from(u32::MAX)) as u32;
        self.offers = regie::offers(state, self.seed);
        let ideas = regie::suggest(state, &self.offers, &self.recent(), self.seed);
        self.board = Board::Ideas;
        self.cards = ideas.into_iter().map(Card::new).collect();
        self.remember_keys();
        model.then(|| {
            let list = |i: usize| self.offers[i].iter().map(|o| (o.key.clone(), o.label.replace(" (nur erzählen)", ""))).collect();
            let options = [list(0), list(1), list(2)];
            self.ask(Ask::Suggest { scene: regie::brief(state), options })
        })
    }

    pub(super) fn incident(&mut self, state: &Campaign, model: bool) -> Option<Job> {
        self.clear();
        self.seed = (random() * f64::from(u32::MAX)) as u32;
        let idea = regie::incident(state, &self.recent(), self.seed);
        let event = regie::incident_event(&idea);
        self.board = Board::Incident;
        self.cards = vec![Card::new(idea)];
        self.remember_keys();
        model.then(|| self.ask(Ask::Incident { scene: regie::place(state), event }))
    }

    /// Ein Gespräch vorbereiten
    pub(super) fn write_talk(&mut self, state: &Campaign, model: bool) -> Result<Option<Job>, String> {
        let here: Vec<String> = regie::speakers(state).into_iter().map(|s| s.0).collect();
        if self.a == self.b || !here.contains(&self.a) || !here.contains(&self.b) {
            return Err("Wähle zwei verschiedene Figuren, die auf der Karte stehen.".into());
        }
        self.clear();
        self.seed = (random() * f64::from(u32::MAX)) as u32;
        let dialog = regie::fallback_dialog(state, &self.a, &self.b, &self.topic, self.seed);
        self.script = Script { dialog: Some(dialog), ..Script::default() };
        let name = |id: &str| state.chars.get(id).map_or_else(String::new, |c| c.name.clone());
        Ok(model.then(|| {
            let a = (name(&self.a), regie::about(state, &self.a));
            let b = (name(&self.b), regie::about(state, &self.b));
            let (scene, topic) = (regie::place(state), self.topic.clone());
            self.ask(Ask::Talk { a, b, scene, topic })
        }))
    }

    /// Antwort des Modells einsortieren; `false`: gehört zu keiner laufenden Anfrage.
    pub(super) fn result(&mut self, state: &Campaign, n: u64, answer: Result<Answer, String>) -> bool {
        if self.pending != Some(n) {
            return false;
        }
        self.pending = None;
        match answer {
            Err(e) => self.note = e,
            Ok(Answer::Ideas(raw)) => {
                let base: Vec<Idea> = self.cards.iter().map(|c| c.idea.clone()).collect();
                self.offered = Some(regie::from_model(state, &self.offers, &base, &raw, self.seed)).filter(|new| *new != base);
            }
            Ok(Answer::Telling(text)) => {
                self.offered = self.cards.first().map(|c| vec![Idea { text, ai: true, ..c.idea.clone() }]);
            }
            Ok(Answer::Talk(lines)) => {
                if let Some(old) = &self.script.dialog {
                    let new = regie::dialog_from(&old.a, &old.b, &lines);
                    match self.script.edited || self.playing.is_some() {
                        true => self.script.offered = Some(new),
                        false => self.script.dialog = Some(new),
                    }
                }
            }
        }
        true
    }

    /// Die Sätze des Modells auf die Karten legen – was schon benutzt wurde, bleibt.
    pub fn adopt(&mut self) {
        let Some(offered) = self.offered.take() else { return };
        for (card, idea) in self.cards.iter_mut().zip(offered) {
            if !card.touched() {
                card.idea = idea;
            }
        }
        // was jetzt auf den Karten liegt, kommt so bald nicht wieder
        self.remember_keys();
    }

    pub fn adopt_talk(&mut self) {
        if let Some(new) = self.script.offered.take() {
            (self.script.dialog, self.script.edited) = (Some(new), false);
        }
    }

    pub(super) fn cancel(&mut self) {
        self.pending = None;
        self.note.clear();
    }

    /* ───── Ausführen und Vorlesen ───── */

    /// Eine Karte ausführen – gegen den jetzigen Stand geprüft. Gibt den Weg zurück, den jemand geht.
    pub(super) fn run(&mut self, session: &mut Session, i: usize) -> Result<Option<(String, Vec<Value>)>, String> {
        let Some(mv) = self.cards.get(i).filter(|c| !c.done).and_then(|c| c.idea.offer.mv.clone()) else { return Ok(None) };
        let plan = regie::plan(&session.state, &mv)?;
        for action in plan.actions {
            session.dispatch(action);
        }
        if let Move::Talk { a, b } = mv {
            (self.a, self.b) = (a, b);
            self.topic.clear();
        }
        self.cards[i].done = true;
        Ok(plan.walk)
    }

    /// Eine Karte vorlesen: Erzählung für alle, danach das, was die Figur dabei sagt.
    pub(super) fn tell(&mut self, session: &mut Session, tts: bool, i: usize) -> Option<Job> {
        let card = self.cards.get_mut(i)?;
        let text = card.idea.text.trim().to_string();
        if text.is_empty() {
            return None;
        }
        card.told = true;
        let (says, speaker) = (card.idea.says.trim().to_string(), card.idea.offer.speaker.clone());
        session.dispatch(json!({ "type": "narrate", "text": text }));
        let now = Instant::now();
        match tts {
            true => self.telling = Some(now + PATIENCE),
            false => self.quiet_at = Some(now + reading(&text)),
        }
        if let Some(npc) = speaker.filter(|_| !says.is_empty()) {
            match &mut self.playing {
                Some(p) => p.lines.push_front((npc, says)),
                None => {
                    self.playing = Some(Playing { a: npc.clone(), b: String::new(), lines: [(npc, says)].into(), said: Vec::new(), total: 1, line: None, walking: false, talk: false });
                }
            }
        }
        tts.then(|| Job::Tell { text })
    }

    /// Die Erzählerstimme ist da und dauert so lange.
    pub(super) fn told(&mut self, secs: f32) {
        let now = Instant::now();
        self.telling = None;
        let from = self.quiet_at.map_or(now, |t| t.max(now));
        self.quiet_at = Some(from + Duration::from_secs_f32(secs.clamp(0.0, 120.0)));
    }

    /* ───── Gespräch abspielen ───── */

    pub fn playing(&self) -> Option<(usize, usize)> {
        self.playing.as_ref().filter(|p| p.talk).map(|p| (p.said.len(), p.total))
    }

    /// Wer gerade dran ist (auch ein einzelner Satz): Diese Figuren wandern nicht umher.
    pub(super) fn talkers(&self) -> impl Iterator<Item = &str> {
        self.playing.iter().flat_map(|p| [p.a.as_str(), p.b.as_str()]).filter(|c| !c.is_empty())
    }

    /// Eine Figur spricht gerade – so lange wartet die nächste Antwort.
    pub(super) fn speaking(&self) -> bool {
        self.playing.as_ref().is_some_and(|p| p.line.is_some())
    }

    pub(super) fn play(&mut self, state: &Campaign) -> Result<Option<(String, Vec<Value>)>, String> {
        let Some(d) = self.script.dialog.clone() else { return Ok(None) };
        if state.combat.on {
            return Err("Im Kampf ist keine Zeit zum Plaudern.".into());
        }
        regie::plan(state, &Move::Talk { a: d.a.clone(), b: d.b.clone() })?;
        let lines: VecDeque<(String, String)> = d.lines.into_iter().filter(|l| !l.1.trim().is_empty()).collect();
        if lines.is_empty() {
            return Err("Das Gespräch hat noch keine Zeilen.".into());
        }
        // Wer weit weg steht, geht erst hin
        let way = walk::place_of(state, &d.a).zip(walk::place_of(state, &d.b)).and_then(|((sid, sc, ta), (other, _, tb))| {
            (sid == other && walk::steps(cell_of(ta), cell_of(tb)) > 2).then(|| walk::towards(sc, ta, cell_of(tb), false)).flatten().map(|path| (d.a.clone(), walk::walking(sid, &ta.id, &path)))
        });
        let total = lines.len();
        self.playing = Some(Playing { a: d.a, b: d.b, lines, said: Vec::new(), total, line: None, walking: way.is_some(), talk: true });
        Ok(way)
    }

    /// Aufhören. Was schon gesagt ist, merken sich beide.
    pub(super) fn stop(&mut self, session: &mut Session, audio: Option<&Audio>) {
        if let Some(audio) = audio {
            audio.stop_speech();
            (self.quiet_at, self.telling) = (None, None);
        }
        if let Some(p) = self.playing.take() {
            self.bubble = None;
            if p.talk {
                for action in regie::remember(&session.state, &p.a, &p.b, &p.said) {
                    session.dispatch(action);
                }
            }
        }
    }

    /// Die Zeile ist zu hören: ins Protokoll, in die Sprechblase.
    fn speak(&mut self, session: &mut Session, npc: &str, text: &str, secs: Duration) {
        session.dispatch(json!({ "type": "npc.reply", "char": npc, "text": text }));
        let n = BUBBLES + self.next();
        let short = if text.chars().count() > 140 { format!("{}…", cut(text, 139)) } else { text.into() };
        let now = Instant::now();
        self.bubble = Some((npc.into(), short, now + secs.max(Duration::from_secs(3)), n));
        if let Some(line) = self.playing.as_mut().and_then(|p| p.line.as_mut()) {
            (line.waiting, line.until) = (false, now + secs);
        }
    }

    /// Die Stimme zu Zeile `n` ist fertig; `None`: es blieb still.
    pub(super) fn voiced(&mut self, session: &mut Session, audio: &Audio, n: u64, sound: Option<super::Sound>) {
        let Some(line) = self.playing.as_ref().and_then(|p| p.line.as_ref()).filter(|l| l.n == n && l.waiting) else { return };
        let (npc, text) = (line.npc.clone(), line.text.clone());
        let mut secs = reading(&text);
        if let Some(s) = sound.filter(|s| s.rate > 0) {
            let fx = voice(&session.state, &npc).1;
            secs = Duration::from_secs_f32((s.samples.len() as f32 / s.rate as f32 + 0.35).min(60.0));
            audio.play_speech(&s.samples, s.rate, &fx);
            session.send_npc_voice(None, s.rate, &fx, &s.samples);
        }
        self.speak(session, &npc, &text, secs);
    }

    /// Einmal je Bild: die nächste Zeile, wenn die vorige ausgesprochen ist.
    pub(super) fn tick(&mut self, session: &mut Session, now: Instant, ears: Ears) -> Stage {
        let mut stage = Stage::default();
        if self.bubble.as_ref().is_some_and(|b| b.2 <= now) {
            self.bubble = None;
        }
        if self.telling.is_some_and(|t| t <= now) {
            self.telling = None;
        }
        self.quiet_at = self.quiet_at.filter(|t| *t > now);
        let Some(p) = &mut self.playing else { return stage };
        // Kampf, Szenenwechsel oder jemand ist fort: Schluss
        let gone = |cid: &str| !cid.is_empty() && walk::place_of(&session.state, cid).is_none_or(|x| x.0 != session.state.scene);
        if session.state.combat.on || gone(&p.a) || gone(&p.b) {
            self.stop(session, None);
            return stage;
        }
        if let Some(line) = &p.line {
            if line.until > now {
                return stage;
            }
            p.said.push((line.npc.clone(), line.text.clone()));
            p.line = None;
        }
        p.walking &= ears.walking;
        if p.walking || self.telling.is_some() || self.quiet_at.is_some() || ears.replying {
            return stage;
        }
        let Some((npc, text)) = p.lines.pop_front() else {
            self.stop(session, None);
            return stage;
        };
        let n = self.last + 1;
        self.last = n;
        p.line = Some(Line { n, npc: npc.clone(), text: text.clone(), waiting: true, until: now + PATIENCE });
        match ears.tts {
            true => stage.job = Some(Job::Line { n, voice: voice(&session.state, &npc).0, text }),
            false => {
                let secs = reading(&text);
                self.speak(session, &npc, &text, secs);
            }
        }
        stage
    }

    /// Die Sprechblase des Gesprächs: (Figur, Text, Kennung)
    pub(super) fn bubble(&self) -> Option<(&str, &str, u64)> {
        self.bubble.as_ref().map(|b| (b.0.as_str(), b.1.as_str(), b.3))
    }

    /// Wer beim Reden wohin schaut
    pub(super) fn looks(&self, state: &Campaign) -> Vec<(String, (f32, f32))> {
        let Some(p) = self.playing.as_ref().filter(|p| p.talk && !p.walking) else { return Vec::new() };
        let at = |cid: &str| walk::place_of(state, cid).map(|x| (x.2.x as f32, x.2.y as f32));
        [(&p.a, &p.b), (&p.b, &p.a)].into_iter().filter_map(|(me, other)| Some((me.clone(), at(other)?))).collect()
    }

    /// Jemand spricht eine der beiden an: Das Gespräch endet, damit sie antworten kann.
    pub(super) fn interrupted(&mut self, session: &mut Session, npc: &str) {
        if self.playing.as_ref().is_some_and(|p| p.a == npc || p.b == npc) {
            self.stop(session, None);
        }
    }

    pub(super) fn wait(&self) -> Option<Duration> {
        let now = Instant::now();
        let bubble = self.bubble.as_ref().map(|b| b.2.saturating_duration_since(now));
        let talk = self.playing.as_ref().map(|p| match (&p.line, self.quiet_at) {
            (Some(line), _) if !line.waiting => line.until.saturating_duration_since(now),
            (None, Some(t)) => t.saturating_duration_since(now),
            _ => Duration::from_millis(400),
        });
        [bubble, talk].into_iter().flatten().min().map(|d| d.max(Duration::from_millis(30)))
    }

    /// Ein Gespräch nimmt Aufmerksamkeit: Vorräte schreibt die KI danach.
    pub(super) fn idle(&self) -> bool {
        self.playing.is_none() && self.pending.is_none()
    }
}

/* ───── Von der Oberfläche ───── */

impl super::Ki {
    pub fn pult(&mut self) -> &mut Pult {
        self.hall.pult()
    }

    /// Ein Modell kann die nächste Regie-Anfrage übernehmen.
    fn regie_model(&mut self) -> bool {
        // eine alte Regie-Anfrage macht der neuen Platz
        if self.work.busy == Some(Kind::Regie) {
            self.regie_cancel();
        }
        self.blocked().is_none()
    }

    fn regie_start(&mut self, job: Option<Job>) {
        if let Some(job) = job {
            self.start(Kind::Regie, job);
        }
    }

    /// Weshalb es gerade bei den Vorlagen bleibt
    pub fn regie_why(&self) -> Option<&'static str> {
        match self.work.busy {
            Some(Kind::Regie) => None,
            _ => self.blocked(),
        }
    }

    pub fn regie_suggest(&mut self, session: &Session) {
        let model = self.regie_model();
        let job = self.hall.pult().suggest(&session.state, model);
        self.regie_start(job);
    }

    pub fn regie_incident(&mut self, session: &Session) {
        let model = self.regie_model();
        let job = self.hall.pult().incident(&session.state, model);
        self.regie_start(job);
    }

    pub fn regie_write_talk(&mut self, session: &Session) -> Result<(), String> {
        let model = self.regie_model();
        let job = self.hall.pult().write_talk(&session.state, model)?;
        self.regie_start(job);
        Ok(())
    }

    pub fn regie_cancel(&mut self) {
        if self.work.busy == Some(Kind::Regie) {
            self.motor.cancel_regie();
            self.work.busy = None;
        }
        self.hall.pult().cancel();
    }

    pub fn regie_run(&mut self, session: &mut Session, i: usize) -> Result<(), String> {
        self.hall.regie_run(session, i)
    }

    pub fn regie_tell(&mut self, session: &mut Session, i: usize) {
        let tts = self.info.tts;
        if let Some(job) = self.hall.pult().tell(session, tts, i) {
            self.motor.submit(job);
        }
    }

    pub fn regie_play(&mut self, session: &mut Session) -> Result<(), String> {
        self.hall.regie_play(session)
    }

    pub fn regie_stop(&mut self, session: &mut Session, audio: &Audio) {
        self.hall.pult().stop(session, Some(audio));
    }
}

#[cfg(test)]
#[path = "pult_tests.rs"]
mod tests;
