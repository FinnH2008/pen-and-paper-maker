//! Die lokale KI in der App. Sie läuft nur beim Host auf eigenen Fäden (`motor`); ohne das Cargo-Feature `ki`
//! übernimmt `leer.rs`. Alles andere – Rederecht, Gesprächsreihenfolge, Entwürfe – ist ohne Modell prüfbar.
#![cfg_attr(not(feature = "ki"), allow(dead_code))]
mod around;
pub mod deeds;
mod desk;
pub mod draft;
pub mod story_scenes;
mod floor;
mod hall;
#[cfg(feature = "ki")]
mod jobs;
mod life;
pub mod life_data;
pub mod pult;
pub mod regie;
mod scribe;
#[cfg(all(test, feature = "ki"))]
mod echt;
#[cfg(feature = "ki")]
mod motor;
#[cfg(not(feature = "ki"))]
#[path = "leer.rs"]
mod motor;
mod walk;
pub mod wish;

pub use desk::Card;
pub use draft::{Adventure, NpcSeed, SceneDraft};
pub use floor::Floor;
pub use hall::{talkable, Incoming, Lage, Say, Spot};
pub use motor::{Motor, VOICES};
pub use scribe::{lacking, merge, LifeJob};

use crate::session::Session;
use crate::ui::Toasts;
use pnp_audio::Audio;
use pnp_net::Wake;
use serde_json::Value;
use std::collections::HashMap;
use std::path::PathBuf;

/// Passt ein Modell (samt Kontext) auf diesen Rechner?
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Fit {
    Gpu,
    Cpu,
    #[default]
    No,
}

/// Ein Modell im Katalog
#[derive(Debug, Clone, Default)]
pub struct Row {
    pub id: String,
    pub name: String,
    pub desc: String,
    pub size_gb: f64,
    pub downloaded: bool,
    pub partial: u64,
    pub recommended: bool,
    pub fits: Fit,
    /// Vorgabe und wählbare Größen (nur Sprachmodelle)
    pub ctx: u32,
    pub ctx_options: Vec<(u32, Fit)>,
}

#[derive(Debug, Clone, Default)]
pub struct Info {
    pub hardware: Vec<String>,
    pub gpu: bool,
    pub models: Vec<Row>,
    /// Spracherkennung und Sprachausgabe
    pub speech: Vec<Row>,
    /// geladenes Modell und sein Kontext
    pub loaded: Option<(String, u32)>,
    pub stt: bool,
    pub tts: bool,
}

#[derive(Debug, Clone)]
pub struct Progress {
    pub id: String,
    pub done: u64,
    pub total: u64,
    pub speed: f64,
    /// `None`: läuft; sonst das Ende, leer = gelungen
    pub end: Option<String>,
}

pub struct Sound {
    pub samples: Vec<f32>,
    pub rate: u32,
}

/// Was das Modell über ein Vorhaben wissen darf
#[derive(Debug, Clone, Default)]
pub struct WishJob {
    pub id: String,
    pub checks: Vec<String>,
    pub effects: Vec<(String, String)>,
    pub scene: String,
    pub hero: String,
    pub text: String,
}

/// Alles, was eine Antwort braucht; die Figur sieht nur, was hier steht.
#[derive(Debug, Clone, Default)]
pub struct ReplyJob {
    pub id: u64,
    pub npc: String,
    pub name: String,
    pub desc: String,
    pub persona: String,
    pub story: String,
    pub knows: String,
    pub goal: String,
    pub memory: String,
    /// „ein alter Mann“ …
    pub identity: String,
    pub attitude: String,
    /// was um die Figur herum ist
    pub surroundings: String,
    /// Aufträge, die sie vergeben hat
    pub tasks: String,
    /// was sie gerade tun kann
    pub menu: deeds::Menu,
    /// vor der Antwort kurz nachdenken
    pub think: bool,
    /// (Name, Licht, Wetter) der Szene
    pub scene: Option<(String, String, String)>,
    /// Story-Abschnitt, soweit die Figur davon weiß
    pub card: Option<(String, String)>,
    /// Gedächtnis-Schlüssel der sprechenden Person
    pub player: String,
    /// id der Person, ihre Heldenfigur (leer: unbekannt) und der Name, den die Figur kennt
    pub pid: String,
    pub hero: String,
    pub who: String,
    pub text: String,
    pub private: bool,
    pub voice: String,
}

pub enum Job {
    Info,
    Load { id: String, ctx: Option<u32> },
    Unload,
    Delete(String),
    Reply(Box<ReplyJob>),
    Adventure { topic: String, nodes: usize, context: String, skills: Vec<(String, String)> },
    /// `must`: (Kartentyp, Thema), die die Eingabe nennt
    Scene { wish: String, context: String, must: Option<(String, String)>, taken: Vec<(String, String)> },
    /// `others`: (Name, Beschreibung) der vorhandenen Figuren; `taken`: vergebene (Stimme, Filter)
    Npc { wish: String, context: String, others: Vec<(String, String)>, taken: Vec<(String, String)> },
    Chronicle { lines: Vec<String>, previous: String },
    /// Zurufe und Tagesablauf einer Figur
    Life(Box<LifeJob>),
    /// Vorschlag zu einem freien Vorhaben
    Wish(Box<WishJob>),
    /// Erzählerstimme: was gerade geschehen ist
    Tell { text: String },
    /// Regiehilfe: Vorschläge, Zwischenfall oder Gespräch, Anfrage Nummer `n`
    Regie { n: u64, ask: Box<pult::Ask> },
    /// Stimme zu einer Gesprächszeile
    Line { n: u64, text: String, voice: String },
    Transcribe { pid: String, npc: String, private: bool, samples: Vec<f32>, act: Option<Value> },
    /// Probehören
    Speak { text: String, voice: String, fx: String },
}

pub enum Out {
    Info(Box<Info>),
    /// ein Modell wird jetzt geladen
    Loading(String),
    Download(Progress),
    /// Stand eines längeren Auftrags
    Step(String),
    /// ein fertiger Satz der Antwort, sobald er geschrieben (und gesprochen) ist
    Part { id: u64, text: String, sound: Option<Sound> },
    /// die ganze Antwort samt neuem Gedächtnis; kommt nach ihren Sätzen
    Reply { id: u64, result: Result<(String, String), String> },
    /// was die Figur nach ihrer Antwort tun will (ungeprüft)
    Deeds { npc: String, pid: String, hero: String, private: bool, raw: Vec<deeds::Raw> },
    /// verdichtetes Gedächtnis; gilt nur, wenn noch `before` gespeichert ist
    Memory { npc: String, before: String, text: String },
    Adventure(Result<Adventure, String>),
    Scene(Result<SceneDraft, String>),
    Npc(Result<NpcSeed, String>),
    Chronicle(Result<String, String>),
    Life { cid: String, result: Result<Box<life_data::NpcLife>, String> },
    Transcript { pid: String, npc: String, private: bool, act: Option<Value>, text: Result<String, String> },
    /// Vorschlag des Modells zu einem Vorhaben (ungeprüft)
    Wish { id: String, raw: Option<wish::Raw> },
    /// `rate` 0: Es ließ sich nicht vorlesen.
    Told(Sound),
    Regie { n: u64, answer: Result<pult::Answer, String> },
    Line { n: u64, sound: Option<Sound> },
    Preview(Result<(Sound, String), String>),
    Error(String),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Adventure,
    Scene,
    Npc,
    Chronicle,
    /// Szene zu einem Story-Abschnitt
    StoryScene,
    /// Zurufe und Tagesablauf für das offene Figurenfenster
    Life,
    /// Regiehilfe
    Regie,
}

/// Aufträge der Spielleitung und ihre Ergebnisse; bleiben liegen, bis die Oberfläche sie abholt.
#[derive(Default)]
pub struct Work {
    pub busy: Option<Kind>,
    pub step: String,
    pub adventure: Option<Adventure>,
    pub scene: Option<SceneDraft>,
    pub story_scene: Option<SceneDraft>,
    pub npc: Option<NpcSeed>,
    pub chronicle: Option<String>,
    pub life: Option<life_data::NpcLife>,
    pub error: Option<(Kind, String)>,
}

/// Laufende Aufnahme mit der Sprechtaste
pub struct Recording {
    pub npc: String,
    pub private: bool,
    /// gesprochenes Vorhaben statt Ansprache an eine Figur
    pub act: Option<Value>,
}

pub struct Ki {
    motor: Motor,
    pub info: Info,
    asked: bool,
    /// Modell, das gerade geladen wird
    pub loading: Option<String>,
    pub downloads: HashMap<String, Progress>,
    pub work: Work,
    pub recording: Option<Recording>,
    hall: hall::Hall,
    scribe: scribe::Scribe,
}

impl Ki {
    pub const AVAILABLE: bool = Motor::AVAILABLE;

    pub fn new(models: PathBuf, wake: Wake) -> Ki {
        Ki {
            motor: Motor::new(models, wake),
            info: Info::default(),
            asked: false,
            loading: None,
            downloads: HashMap::new(),
            work: Work::default(),
            recording: None,
            hall: hall::Hall::default(),
            scribe: Default::default(),
        }
    }

    /// Einmal nachsehen, was der Rechner kann und was schon da ist (nur beim Host aufrufen).
    pub fn look(&mut self) {
        if !std::mem::replace(&mut self.asked, true) {
            self.motor.submit(Job::Info);
        }
    }

    pub fn load(&mut self, id: &str, ctx: u32) {
        self.loading = Some(id.to_string());
        self.motor.submit(Job::Load { id: id.into(), ctx: Some(ctx) });
    }

    pub fn unload(&mut self) {
        self.motor.submit(Job::Unload);
    }

    pub fn delete(&mut self, id: &str) {
        self.downloads.remove(id);
        self.motor.submit(Job::Delete(id.into()));
    }

    pub fn download(&mut self, id: &str) {
        self.downloads.insert(id.into(), Progress { id: id.into(), done: 0, total: 0, speed: 0.0, end: None });
        self.motor.download(id);
    }

    pub fn cancel_download(&mut self, id: &str) {
        self.motor.cancel_download(id);
    }

    pub fn preview(&mut self, text: &str, voice: &str, fx: &str) {
        self.motor.submit(Job::Speak { text: text.into(), voice: voice.into(), fx: fx.into() });
    }

    /// Kann jetzt ein längerer Auftrag (Abenteuer, Szene …) laufen? Sonst warum nicht.
    pub fn blocked(&self) -> Option<&'static str> {
        if !Self::AVAILABLE {
            Some("Diese Fassung wurde ohne KI gebaut.")
        } else if self.loading.is_some() {
            Some("Das Modell wird noch geladen …")
        } else if self.info.loaded.is_none() {
            Some("Dafür braucht es ein geladenes Modell: Reiter „KI“, Seite „Modell“ (einmal herunterladen, dann laden).")
        } else if self.work.busy.is_some() {
            Some("Die KI arbeitet noch an einem anderen Auftrag.")
        } else {
            None
        }
    }

    pub fn start(&mut self, kind: Kind, job: Job) {
        if self.blocked().is_none() {
            self.work.busy = Some(kind);
            self.work.step = "Die KI denkt nach …".into();
            self.work.error = None;
            self.motor.submit(job);
        }
    }

    pub fn cancel_work(&mut self) {
        self.motor.cancel_work();
        self.work.step = "Wird abgebrochen …".into();
    }

    /// Sprechtaste gedrückt: Aufnahme beginnen.
    pub fn record(&mut self, audio: &Audio, npc: &str, private: bool) {
        if self.recording.is_none() {
            audio.start_recording();
            self.recording = Some(Recording { npc: npc.into(), private, act: None });
        }
    }

    /// Wie `record`, aber für „Was tut deine Figur?“
    pub fn record_action(&mut self, audio: &Audio, act: Value) {
        if self.recording.is_none() {
            audio.start_recording();
            self.recording = Some(Recording { npc: String::new(), private: false, act: Some(act) });
        }
    }

    /// Losgelassen: Aufnahme an die Spielleitung schicken.
    pub fn send_recording(&mut self, audio: &Audio, session: &mut Session, toasts: &mut Toasts) {
        let Some(rec) = self.recording.take() else { return };
        let samples = audio.stop_recording();
        if samples.len() < pnp_audio::RECORD_RATE as usize * 3 / 10 {
            toasts.info("Halte den Knopf beim Sprechen gedrückt.");
        } else if let Some(act) = rec.act {
            session.say_action(act, &samples);
        } else {
            session.say_aloud(&rec.npc, rec.private, &samples);
        }
    }

    pub fn drop_recording(&mut self, audio: &Audio) {
        if self.recording.take().is_some() {
            audio.cancel_recording();
        }
    }

    /// Einmal je Bild: Ergebnisse abholen und das Gespräch weiterführen.
    pub fn tick(&mut self, session: &mut Session, audio: &Audio, toasts: &mut Toasts) {
        if !session.is_gm() {
            return;
        }
        self.look();
        for out in self.motor.poll() {
            match out {
                Out::Info(info) => {
                    self.info = *info;
                    self.loading = None;
                }
                Out::Loading(id) => self.loading = Some(id),
                Out::Download(p) => match &p.end {
                    Some(end) => {
                        if !end.is_empty() {
                            toasts.error(end.clone());
                        }
                        self.downloads.remove(&p.id);
                        self.motor.submit(Job::Info);
                    }
                    None => {
                        self.downloads.insert(p.id.clone(), p);
                    }
                },
                Out::Step(text) => self.work.step = text,
                Out::Adventure(r) => self.done(Kind::Adventure, r, |w, v| w.adventure = Some(v)),
                Out::Scene(r) if self.work.busy == Some(Kind::StoryScene) => self.done(Kind::StoryScene, r, |w, v| w.story_scene = Some(v)),
                Out::Scene(r) => self.done(Kind::Scene, r, |w, v| w.scene = Some(v)),
                Out::Npc(r) => self.done(Kind::Npc, r, |w, v| w.npc = Some(v)),
                Out::Chronicle(r) => self.done(Kind::Chronicle, r, |w, v| w.chronicle = Some(v)),
                Out::Life { cid, result } if cid.is_empty() => self.done(Kind::Life, result, |w, v| w.life = Some(*v)),
                Out::Life { cid, result } => {
                    if let Some(action) = self.scribe.done(&session.state, &cid, result.ok().map(|l| *l)) {
                        session.dispatch(action);
                    }
                }
                Out::Preview(Ok((sound, fx))) => audio.play_speech(&sound.samples, sound.rate, &fx),
                Out::Preview(Err(e)) => toasts.error(e),
                Out::Regie { n, answer } => {
                    // eine überholte Antwort gibt den laufenden Auftrag nicht frei
                    if self.hall.pult().result(&session.state, n, answer) && self.work.busy == Some(Kind::Regie) {
                        self.work.busy = None;
                    }
                }
                Out::Error(e) => {
                    self.loading = None;
                    toasts.error(e);
                }
                other => self.hall.result(other, session, audio, toasts),
            }
        }
        // Während des Ladens sammeln sich Ansprachen schon an
        let brain = self.info.loaded.is_some() || self.loading.is_some();
        self.hall.tick(session, &mut self.motor, &self.info, brain, toasts);
        self.scribe.watch(&session.state, session.rev, Self::AVAILABLE && brain);
        // Vorräte schreibt die KI nebenbei: nie, während jemand auf eine Antwort wartet
        if self.info.loaded.is_some() && self.loading.is_none() && self.work.busy.is_none() && self.hall.idle() {
            if let Some(job) = self.scribe.next(&session.state) {
                self.motor.submit(Job::Life(Box::new(job)));
            }
        }
    }

    /// Zurufe und Tagesablauf für diese Figuren schreiben lassen (im Hintergrund).
    pub fn write_lives(&mut self, cids: Vec<String>) {
        self.scribe.add(cids);
    }

    /// Wie viele Figuren noch auf ihre Zurufe warten
    pub fn lives_waiting(&self) -> usize {
        self.scribe.waiting()
    }

    pub fn stop_lives(&mut self) {
        self.scribe.clear();
    }

    fn done<T>(&mut self, kind: Kind, result: Result<T, String>, keep: impl FnOnce(&mut Work, T)) {
        self.work.busy = None;
        match result {
            Ok(v) => keep(&mut self.work, v),
            Err(e) => self.work.error = Some((kind, e)),
        }
    }

    /// Tisch verlassen: Warteschlange und Aufnahme verwerfen.
    pub fn leave(&mut self, audio: &Audio) {
        self.drop_recording(audio);
        self.hall = hall::Hall::default();
        self.scribe = Default::default();
        self.motor.cancel_regie();
        self.motor.skip_all();
        if self.work.busy.is_some() {
            self.motor.cancel_work();
        }
        self.work = Work::default();
    }
}
