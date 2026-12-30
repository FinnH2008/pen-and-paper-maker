//! Die KI auf zwei eigenen Fäden: einer schreibt (Sprachmodell), einer hört und spricht. Die Oberfläche
//! wartet nie; Ergebnisse kommen über [`Motor::poll`]. Beide arbeiten nach Dringlichkeit (`jobs`): Antworten an
//! Spieler gehen vor, alles andere wird dafür unterbrochen und danach fortgesetzt.
use super::draft::{ChestD, ChoiceD, MonsterD, NodeD, Thing};
use super::jobs::{self, Jobs, Ticket};
use super::life_data::NpcLife;
use super::pult::{Answer, Ask};
use super::{Adventure, Fit, Info, Job, NpcSeed, Out, Progress, ReplyJob, Row, SceneDraft, Sound, WishJob};
use pnp_ai::prompts::{self, AdventureRequest, DeedMenu, NpcDraft, NpcMemory, NpcProfile, PublicContext, PublicScene, Said, VoiceChoice};
use pnp_ai::{Ai, DownloadState, Fits, Message, Request};
use pnp_core::persona;
use pnp_net::Wake;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{channel, Receiver, Sender};
use std::sync::{Arc, Mutex, PoisonError};

/// Kennungen und Namen der Stimmen
pub const VOICES: fn() -> Vec<(String, String)> = || pnp_ai::voices().into_iter().map(|v| (v.id, v.name)).collect();

/// Stimme des Erzählers bei freien Vorhaben
const NARRATOR: &str = "m3-tief@0.95";
const REPLY_TOKENS: u32 = 220;
const REPLY_TEMPERATURE: f32 = 0.7;
/// Ein Vorschlag sind vier kurze Zeilen
const WISH_TOKENS: u32 = 90;
/// So heißt der zuletzt geladene Stand im Modellordner; er wird beim nächsten Mal wieder geladen.
const LAST: &str = "zuletzt.txt";

#[derive(Clone)]
struct Line {
    out: Sender<Out>,
    wake: Wake,
}

impl Line {
    fn send(&self, out: Out) {
        let _ = self.out.send(out);
        (self.wake)();
    }
}

/// Was in den Schlangen steht: Aufträge von außen und die Folgeschritte einer Antwort
enum Todo {
    Job(Box<Job>),
    /// was die Figur nach ihrer Antwort tut
    Deeds { job: Box<ReplyJob>, talk: Vec<Message>, raw: String },
    /// langes Gedächtnis verdichten
    Condense { npc: String, name: String, stored: String },
    /// ein fertiger Satz der laufenden Antwort
    Say { id: u64, text: String, voice: String },
    /// erst nach den Sätzen davor abschicken
    Send(Box<Out>),
}

struct Live {
    ai: Ai,
    writer: Arc<Jobs<Todo>>,
    speaker: Arc<Jobs<Todo>>,
}

impl Drop for Live {
    fn drop(&mut self) {
        self.writer.close();
        self.speaker.close();
    }
}

fn rank(job: &Job) -> (u8, String) {
    let (rank, tag) = match job {
        Job::Info | Job::Load { .. } | Job::Unload | Job::Delete(_) => (jobs::CONTROL, ""),
        Job::Reply(r) => return (jobs::PLAYER, format!("antwort:{}", r.id)),
        Job::Wish(_) => (jobs::PLAYER, "vorhaben"),
        Job::Transcribe { .. } => (jobs::PLAYER, "hoeren"),
        Job::Regie { .. } => (jobs::GM, "regie"),
        Job::Tell { .. } | Job::Line { .. } | Job::Speak { .. } => (jobs::GM, "stimme"),
        Job::Adventure { .. } | Job::Scene { .. } | Job::Npc { .. } | Job::Chronicle { .. } => (jobs::WORK, "werk"),
        Job::Life(_) => (jobs::SPARE, "werk"),
    };
    (rank, tag.into())
}

pub struct Motor {
    models: PathBuf,
    line: Line,
    out: Receiver<Out>,
    live: Option<Live>,
    stop: Arc<AtomicBool>,
    /// Nummer der jüngsten Regie-Anfrage; ältere werden nicht mehr gerechnet.
    latest: Arc<AtomicU64>,
}

impl Motor {
    pub const AVAILABLE: bool = true;

    pub fn new(models: PathBuf, wake: Wake) -> Motor {
        let (tx, rx) = channel();
        Motor { models, line: Line { out: tx, wake }, out: rx, live: None, stop: Arc::default(), latest: Arc::default() }
    }

    /// Fäden und Ordner entstehen erst beim ersten Auftrag – Mitspieler brauchen sie nie.
    fn live(&mut self) -> Option<&Live> {
        if self.live.is_none() {
            let ai = match Ai::new(&self.models) {
                Ok(ai) => ai,
                Err(e) => {
                    self.line.send(Out::Error(e));
                    return None;
                }
            };
            let ctx = Arc::new(AtomicU32::new(0));
            let (writer, speaker): (Arc<Jobs<Todo>>, Arc<Jobs<Todo>>) = (Arc::default(), Arc::default());
            for (name, queue) in [("ki-schreiben", &writer), ("ki-sprache", &speaker)] {
                let hand = Hand { ai: ai.clone(), line: self.line.clone(), stop: self.stop.clone(), latest: self.latest.clone(), ctx: ctx.clone(), jobs: queue.clone(), speaker: speaker.clone() };
                let run = move || {
                    while let Some((todo, ticket)) = hand.jobs.pop() {
                        hand.run(todo, &ticket);
                        hand.jobs.done(&ticket);
                    }
                };
                if let Err(e) = std::thread::Builder::new().name(name.into()).spawn(run) {
                    self.line.send(Out::Error(format!("Die KI konnte nicht starten: {e}")));
                }
            }
            // Wie beim letzten Mal wieder laden
            if let Ok(last) = std::fs::read_to_string(self.models.join(LAST)) {
                let mut parts = last.split_whitespace();
                if let (Some(id), ctx) = (parts.next(), parts.next().and_then(|c| c.parse().ok())) {
                    if ai.models().iter().any(|m| m.id == id && m.downloaded) {
                        // erst zeigen, was es gibt; das Laden dauert
                        writer.push(jobs::CONTROL, "", Todo::Job(Box::new(Job::Info)));
                        writer.push(jobs::CONTROL, "", Todo::Job(Box::new(Job::Load { id: id.into(), ctx })));
                    }
                }
            }
            self.live = Some(Live { ai, writer, speaker });
        }
        self.live.as_ref()
    }

    pub fn submit(&mut self, job: Job) {
        if matches!(job, Job::Adventure { .. } | Job::Scene { .. } | Job::Npc { .. } | Job::Chronicle { .. } | Job::Life(_)) {
            self.stop.store(false, Ordering::SeqCst);
        }
        if let Job::Regie { n, .. } = &job {
            self.latest.store(*n, Ordering::SeqCst);
        }
        let Some(live) = self.live() else { return };
        let queue = match job {
            Job::Transcribe { .. } | Job::Speak { .. } | Job::Tell { .. } | Job::Line { .. } => &live.speaker,
            _ => &live.writer,
        };
        let (rank, tag) = rank(&job);
        queue.push(rank, tag, Todo::Job(Box::new(job)));
    }

    /// Die Antwort `id` will niemand mehr: nicht fertig schreiben, nicht vorlesen, nichts daraus ableiten.
    pub fn skip(&mut self, id: u64) {
        if let Some(live) = &self.live {
            let (reply, deeds) = (format!("antwort:{id}"), format!("handlung:{id}"));
            live.writer.cancel(|t| t == reply || t == deeds);
            live.speaker.cancel(|t| t == reply);
        }
    }

    /// Tisch verlassen: keine Antworten und Folgeschritte mehr.
    pub fn skip_all(&mut self) {
        if let Some(live) = &self.live {
            let talk = |t: &str| ["antwort:", "handlung:", "gedaechtnis"].iter().any(|p| t.starts_with(p));
            live.writer.cancel(talk);
            live.speaker.cancel(talk);
        }
    }

    /// Wartet oder rechnet noch etwas?
    #[cfg(test)]
    pub fn busy(&self) -> bool {
        self.live.as_ref().is_some_and(|l| !l.writer.quiet() || !l.speaker.quiet())
    }

    pub fn download(&mut self, id: &str) {
        let line = self.line.clone();
        let Some(live) = self.live() else { return };
        let report = line.clone();
        let started = live.ai.download(id, move |e| {
            let end = match e.state {
                DownloadState::Running => None,
                DownloadState::Done | DownloadState::Cancelled => Some(String::new()),
                DownloadState::Failed(e) => Some(e),
            };
            report.send(Out::Download(Progress { id: e.id.into(), done: e.done, total: e.total, speed: e.speed, end }));
        });
        if let Err(e) = started {
            line.send(Out::Download(Progress { id: id.into(), done: 0, total: 0, speed: 0.0, end: Some(e) }));
        }
    }

    pub fn cancel_download(&mut self, id: &str) {
        if let Some(live) = &self.live {
            live.ai.cancel_download(id);
        }
    }

    pub fn cancel_work(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Some(live) = &self.live {
            live.writer.stop(|t| t == "werk");
        }
    }

    /// Die laufende Regie-Anfrage aufgeben; andere Aufträge rechnen weiter.
    pub fn cancel_regie(&mut self) {
        self.latest.store(0, Ordering::SeqCst);
        if let Some(live) = &self.live {
            live.writer.stop(|t| t == "regie");
        }
    }

    pub fn poll(&mut self) -> Vec<Out> {
        self.out.try_iter().collect()
    }
}

/// Die Überschrift steht schon über dem Feld.
fn untitled(text: &str) -> String {
    let (first, rest) = text.split_once('\n').unwrap_or((text, ""));
    match first.contains("Was bisher geschah") && first.chars().count() < 40 && !rest.trim().is_empty() {
        true => rest.trim().to_string(),
        false => text.to_string(),
    }
}

/// Ein Arbeitsfaden
struct Hand {
    ai: Ai,
    line: Line,
    stop: Arc<AtomicBool>,
    latest: Arc<AtomicU64>,
    /// Kontext des geladenen Modells
    ctx: Arc<AtomicU32>,
    /// die eigene Schlange und die der Stimme
    jobs: Arc<Jobs<Todo>>,
    speaker: Arc<Jobs<Todo>>,
}

/// Bekommt den Text, während er entsteht
type Sink = Arc<dyn Fn(&str) + Send + Sync>;

fn quiet() -> Sink {
    Arc::new(|_| {})
}

fn fit(f: Fits) -> Fit {
    match f {
        Fits::Gpu => Fit::Gpu,
        Fits::Cpu => Fit::Cpu,
        Fits::No => Fit::No,
    }
}

fn choice(voice: &str, fx: &str) -> VoiceChoice {
    let (voice, speed) = super::draft::split_voice(voice);
    VoiceChoice { voice: voice.into(), speed, fx: fx.into() }
}

fn choices(taken: &[(String, String)]) -> Vec<VoiceChoice> {
    taken.iter().map(|(v, f)| choice(v, f)).collect()
}

/// Schlichte Figur aus Story oder Szene, mit eigener Stimme
fn seed(n: NpcDraft, taken: &mut Vec<VoiceChoice>) -> NpcSeed {
    let gender = persona::resolve_gender(n.gender, &n.name, &n.desc, &n.persona);
    let age = persona::guess_age(&[&n.name, &n.desc]);
    let (pitch, speed) = match age {
        "kind" => ("hoch", 1.0),
        "alt" => ("tief", 0.92),
        _ => ("", 1.0),
    };
    let v = prompts::pick_voice(gender, pitch, speed, "", taken);
    taken.push(v.clone());
    let voice = super::draft::join_voice(&v.voice, v.speed);
    NpcSeed { name: n.name, desc: n.desc, persona: n.persona, knows: n.knows, goal: n.goal, story: String::new(), voice, fx: v.fx, gender: gender.into(), age: age.into() }
}

impl Hand {
    /// Dringenderes, das inzwischen gekommen ist, zuerst erledigen.
    fn interject(&self, ticket: &Ticket) {
        while let Some((todo, inner)) = self.jobs.above(ticket) {
            self.run(todo, &inner);
            self.jobs.done(&inner);
        }
    }

    /// Text erzeugen. Kommt dabei Dringenderes, wird unterbrochen, das erledigt und von vorn geschrieben; der
    /// gelesene Anfang der Anfrage bleibt im Speicher der KI.
    fn generate(&self, ticket: &Ticket, messages: &[Message], max_tokens: u32, temperature: f32, sink: &Sink) -> Result<String, String> {
        loop {
            self.interject(ticket);
            if ticket.dropped() || (ticket.tag == "werk" && self.stop.load(Ordering::SeqCst)) {
                return Err("Abgebrochen.".into());
            }
            let sink = sink.clone();
            let request = Request { messages: messages.to_vec(), max_tokens, temperature, followup: ticket.tag.starts_with("handlung") };
            let text = self.ai.generate_with(&ticket.tag, request, ticket.halt.clone(), move |piece| sink(piece))?;
            if ticket.dropped() {
                return Err("Abgebrochen.".into());
            }
            if !ticket.preempted() {
                return Ok(text);
            }
        }
    }

    fn ask(&self, ticket: &Ticket, messages: Vec<Message>, max_tokens: u32) -> Result<String, String> {
        self.generate(ticket, &messages, max_tokens, 0.8, &quiet())
    }

    fn step(&self, step: usize, of: usize, what: &str) -> bool {
        self.line.send(Out::Step(format!("Schritt {step} von {of}: {what} …")));
        !self.stop.load(Ordering::SeqCst)
    }

    fn info(&self) -> Info {
        let specs = self.ai.specs();
        let mut hardware = vec![format!("{} ({} Kerne)", specs.cpu, specs.cores), format!("{:.0} GB Arbeitsspeicher", specs.ram_gb)];
        hardware.extend(specs.gpus.iter().map(|g| format!("{} ({:.0} GB)", g.name, g.vram_gb)));
        hardware.push(format!("{:.0} GB frei auf der Platte", specs.disk_free_gb));
        let status = self.ai.status();
        let models = self.ai.models().into_iter().map(|m| Row {
            id: m.id.into(),
            name: m.name.into(),
            desc: m.desc.into(),
            size_gb: m.size_gb,
            downloaded: m.downloaded,
            partial: m.partial_bytes,
            recommended: m.recommended,
            fits: fit(m.fits),
            ctx: m.ctx,
            ctx_options: m.ctx_options.iter().map(|o| (o.ctx, fit(o.fits))).collect(),
        });
        let listening = self.ai.speech_models();
        let has = |kind| listening.iter().any(|m| m.kind == kind && m.downloaded);
        let (stt, tts) = (has(pnp_ai::SpeechKind::Stt), has(pnp_ai::SpeechKind::Tts));
        let speech = listening.into_iter().map(|m| Row {
            id: m.id.into(),
            name: m.name.into(),
            desc: m.desc.into(),
            size_gb: m.size_gb,
            downloaded: m.downloaded,
            partial: m.partial_bytes,
            recommended: m.recommended,
            fits: Fit::Cpu,
            ..Row::default()
        });
        Info {
            hardware,
            gpu: status.backend != "cpu",
            models: models.collect(),
            speech: speech.collect(),
            loaded: status.loaded.map(|id| (id, self.ctx.load(Ordering::SeqCst))),
            stt,
            tts,
        }
    }

    fn refresh(&self) {
        self.line.send(Out::Info(Box::new(self.info())));
    }

    fn run(&self, todo: Todo, ticket: &Ticket) {
        let job = match todo {
            Todo::Job(job) => *job,
            Todo::Deeds { job, talk, raw } => return self.deeds(ticket, &job, talk, &raw),
            Todo::Condense { npc, name, stored } => return self.condense(ticket, npc, &name, stored),
            Todo::Say { id, text, voice } => {
                let sound = self.speak(&text, &voice).ok();
                return self.line.send(Out::Part { id, text, sound });
            }
            Todo::Send(out) => return self.line.send(*out),
        };
        match job {
            Job::Info => self.refresh(),
            Job::Load { id, ctx } => {
                self.line.send(Out::Loading(id.clone()));
                match self.ai.load_with(&id, ctx) {
                    Ok(info) => {
                        self.ctx.store(info.ctx, Ordering::SeqCst);
                        let _ = std::fs::write(self.ai.model_dir().join(LAST), format!("{id} {}", info.ctx));
                    }
                    Err(e) => self.line.send(Out::Error(e)),
                }
                self.refresh();
            }
            Job::Unload => {
                if let Err(e) = self.ai.unload() {
                    self.line.send(Out::Error(e));
                }
                let _ = std::fs::remove_file(self.ai.model_dir().join(LAST));
                self.refresh();
            }
            Job::Delete(id) => {
                if let Err(e) = self.ai.delete(&id) {
                    self.line.send(Out::Error(e));
                }
                self.refresh();
            }
            Job::Reply(job) => self.reply(ticket, *job),
            Job::Adventure { topic, nodes, context, skills } => {
                let req = AdventureRequest { topic, nodes, context, skills };
                let result = prompts::write_adventure(&req, |m, t| self.ask(ticket, m, t), |s, of, w| self.step(s, of, w));
                self.line.send(Out::Adventure(result.map(adventure)));
            }
            Job::Scene { wish, context, must, taken } => {
                let must = must.as_ref().map(|(k, t)| (k.as_str(), t.as_str()));
                let result = prompts::write_scene(&wish, &context, must, |m, t| self.ask(ticket, m, t), |s, of, w| self.step(s, of, w));
                self.line.send(Out::Scene(result.map(|s| scene(s, choices(&taken)))));
            }
            Job::Npc { wish, context, others, taken } => self.line.send(Out::Npc(self.create(ticket, &wish, &context, &others, &choices(&taken)))),
            Job::Chronicle { lines, previous } => self.line.send(Out::Chronicle(self.chronicle(ticket, &lines, &previous))),
            Job::Transcribe { pid, npc, private, samples, act } => {
                let text = self.ai.transcribe(&samples, "de");
                self.line.send(Out::Transcript { pid, npc, private, act, text });
            }
            Job::Wish(job) => self.wish(ticket, *job),
            Job::Life(job) => {
                let result = self.life(ticket, &job).map(Box::new);
                self.line.send(Out::Life { cid: job.cid, result });
            }
            // ohne Sprachausgabe bleibt es beim Text
            Job::Tell { text } => {
                let silent = |_| Sound { samples: Vec::new(), rate: 0 };
                self.line.send(Out::Told(self.speak(&text, NARRATOR).unwrap_or_else(silent)));
            }
            Job::Regie { n, ask } => self.line.send(Out::Regie { n, answer: self.regie(ticket, n, *ask) }),
            Job::Line { n, text, voice } => self.line.send(Out::Line { n, sound: self.speak(&text, &voice).ok() }),
            Job::Speak { text, voice, fx } => {
                let audio = self.speak(&text, &voice);
                self.line.send(Out::Preview(audio.map(|a| (a, fx))));
            }
        }
    }

    fn speak(&self, text: &str, voice: &str) -> Result<Sound, String> {
        let (id, speed) = super::draft::split_voice(voice);
        let a = self.ai.speak(&prompts::spoken_text(text), id, speed)?;
        Ok(Sound { samples: a.samples, rate: a.sample_rate })
    }

    fn reply(&self, ticket: &Ticket, job: ReplyJob) {
        let ctx = self.ctx.load(Ordering::SeqCst).max(4096);
        let profile = NpcProfile {
            name: job.name.clone(),
            desc: job.desc.clone(),
            persona: job.persona.clone(),
            story: job.story.clone(),
            knows: job.knows.clone(),
            goal: job.goal.clone(),
            identity: job.identity.clone(),
            attitude: job.attitude.clone(),
            surroundings: job.surroundings.clone(),
            tasks: job.tasks.clone(),
            think: job.think,
        };
        let public = PublicContext {
            scene: job.scene.clone().map(|(name, tint, weather)| PublicScene { name, tint, weather }),
            heroes: Vec::new(),
            card: job.card.clone(),
        };
        let mut memory = NpcMemory::from_text(&job.memory);
        let place = prompts::situation(&profile, &public);
        let said = Said { player: &job.player, who: &job.who, text: &job.text, reply: "", private: job.private, place: &place };
        // Nachdenken braucht Platz, bevor die Rede beginnt
        let max = if job.think { REPLY_TOKENS + 120 } else { REPLY_TOKENS };
        let messages = prompts::remembering_messages(&profile, &public, &memory, said, ctx, max);
        // Jeder fertige Satz geht sofort zum Vorlesen und auf den Bildschirm
        let stream = Arc::new(Mutex::new(prompts::ReplyStream::new(&job.name, &job.who, job.think)));
        let sink: Sink = {
            let (stream, speaker) = (stream.clone(), self.speaker.clone());
            let (id, voice, tag) = (job.id, job.voice.clone(), ticket.tag.clone());
            Arc::new(move |piece| {
                if let Some(text) = stream.lock().unwrap_or_else(PoisonError::into_inner).push(piece) {
                    speaker.push(jobs::PLAYER, tag.clone(), Todo::Say { id, text, voice: voice.clone() });
                }
            })
        };
        let mut answer = Err("Die Antwort blieb leer.".to_string());
        let mut asked = messages.clone();
        for _ in 0..2 {
            stream.lock().unwrap_or_else(PoisonError::into_inner).restart();
            match self.generate(ticket, &asked, max, REPLY_TEMPERATURE, &sink) {
                Ok(raw) if prompts::breaks_character(&raw) => {
                    // noch ein Versuch mit deutlicherem Wink; sonst versteht die Figur eben nichts
                    if let Some(last) = asked.last_mut() {
                        last.content.push_str(&format!("\n\n(Für {} ist das wirres Gerede.)", job.name));
                    }
                    answer = Ok("Was redest du da? Davon verstehe ich kein Wort.".to_string());
                }
                Ok(raw) if !prompts::clean_reply(&raw, &job.name, &[&job.who]).is_empty() => {
                    answer = Ok(raw);
                    break;
                }
                Ok(_) => {}
                Err(e) => {
                    answer = Err(e);
                    break;
                }
            }
        }
        if ticket.dropped() {
            return;
        }
        let send = |out: Out| self.speaker.push(jobs::PLAYER, ticket.tag.clone(), Todo::Send(Box::new(out)));
        let raw = match answer {
            Ok(raw) => raw,
            Err(e) => return send(Out::Reply { id: job.id, result: Err(e) }),
        };
        let text = prompts::clean_reply(&raw, &job.name, &[&job.who]);
        if let Some(rest) = stream.lock().unwrap_or_else(PoisonError::into_inner).rest(&text) {
            self.speaker.push(jobs::PLAYER, ticket.tag.clone(), Todo::Say { id: job.id, text: rest, voice: job.voice.clone() });
        }
        memory.remember(&job.name, Said { reply: &text, ..said });
        let stored = memory.to_text();
        send(Out::Reply { id: job.id, result: Ok((text, stored.clone())) });
        if memory.due(ctx).is_some() {
            self.jobs.push(jobs::MEMORY, "gedaechtnis", Todo::Condense { npc: job.npc.clone(), name: job.name.clone(), stored });
        }
        let tag = format!("handlung:{}", job.id);
        self.jobs.push(jobs::DEEDS, tag, Todo::Deeds { job: Box::new(job), talk: messages, raw });
    }

    fn condense(&self, ticket: &Ticket, npc: String, name: &str, stored: String) {
        let ctx = self.ctx.load(Ordering::SeqCst).max(4096);
        let mut memory = NpcMemory::from_text(&stored);
        let Some(key) = memory.due(ctx).map(str::to_string) else { return };
        let Some((messages, count)) = memory.condense_messages(&key, name) else { return };
        if let Ok(answer) = self.ask(ticket, messages, 600) {
            if memory.apply_condensed(&key, count, &answer) {
                self.line.send(Out::Memory { npc, before: stored, text: memory.to_text() });
            }
        }
    }

    fn wish(&self, ticket: &Ticket, job: WishJob) {
        let ask = prompts::WishAsk { checks: job.checks, effects: job.effects, scene: job.scene, hero: job.hero, text: job.text };
        let messages = prompts::wish_messages(&ask);
        let mut raw = None;
        // Kommt nichts Lesbares, noch ein Versuch mit mehr Zufall
        for temperature in [0.3, 0.7] {
            let Ok(answer) = self.generate(ticket, &messages, WISH_TOKENS, temperature, &quiet()) else { break };
            raw = prompts::parse_wish(&answer);
            if raw.is_some() {
                break;
            }
        }
        let raw = raw.map(|r| super::wish::Raw { check: r.check, difficulty: r.difficulty, success: r.success, failure: r.failure });
        self.line.send(Out::Wish { id: job.id, raw });
    }

    /// Zweiter, kurzer Durchgang: Was die Figur nach diesem Wortwechsel tut. Er baut auf dem gelesenen Gespräch auf.
    fn deeds(&self, ticket: &Ticket, job: &ReplyJob, talk: Vec<Message>, raw: &str) {
        let m = &job.menu;
        let menu = DeedMenu {
            items: m.items.clone(),
            silver: m.silver,
            demand: m.demand,
            quests: m.quests.clone(),
            new_quest: m.new_quest,
            targets: m.targets.clone(),
            movable: m.movable,
            door: m.door,
            shop: m.shop,
            checks: m.checks.clone(),
            fight: m.fight,
        };
        let messages = prompts::deed_messages(talk, raw, &job.name, &menu);
        let Ok(answer) = self.generate(ticket, &messages, 120, 0.2, &quiet()) else { return };
        let raw = prompts::parse_deeds(&answer).into_iter().map(|d| super::deeds::Raw { key: d.key, fields: d.fields }).collect();
        self.line.send(Out::Deeds { npc: job.npc.clone(), pid: job.pid.clone(), hero: job.hero.clone(), private: job.private, raw });
    }

    /// Regiehilfe: eine kleine Anfrage; kommt nichts Brauchbares, noch ein Versuch.
    fn regie(&self, ticket: &Ticket, n: u64, ask: Ask) -> Result<Answer, String> {
        let overtaken = || self.latest.load(Ordering::SeqCst) != n;
        for temperature in [0.7, 0.9] {
            if overtaken() {
                return Err("Abgebrochen.".into());
            }
            let run = |messages: Vec<Message>, max_tokens| self.generate(ticket, &messages, max_tokens, temperature, &quiet());
            let answer = match &ask {
                Ask::Suggest { scene, options } => {
                    let text = run(prompts::suggest_messages(&prompts::SuggestAsk { scene: scene.clone(), options: options.clone() }), 260)?;
                    let ideas: Vec<_> = prompts::parse_suggest(&text).into_iter().map(|i| super::regie::RawIdea { kind: i.kind, choice: i.choice, text: i.text, says: i.says }).collect();
                    (!ideas.is_empty()).then_some(Answer::Ideas(ideas))
                }
                Ask::Incident { scene, event } => {
                    let text = prompts::clean_telling(&run(prompts::incident_messages(scene, event), 110)?);
                    (text.chars().count() >= 20).then_some(Answer::Telling(text))
                }
                Ask::Talk { a, b, scene, topic } => {
                    let speaker = |s: &(String, String)| prompts::Speaker { name: s.0.clone(), about: s.1.clone() };
                    let ask = prompts::DialogAsk { a: speaker(a), b: speaker(b), scene: scene.clone(), topic: topic.clone() };
                    let text = run(prompts::dialog_messages(&ask), 260)?;
                    prompts::parse_dialog(&text, &a.0, &b.0).map(Answer::Talk)
                }
            };
            if let Some(answer) = answer.filter(|_| !overtaken()) {
                return Ok(answer);
            }
        }
        Err("Die KI hat nichts Brauchbares geschrieben – es bleibt bei der Vorlage.".into())
    }

    /// Zurufe und Tagesablauf auf Vorrat
    fn life(&self, ticket: &Ticket, job: &super::LifeJob) -> Result<NpcLife, String> {
        let ask = prompts::LifeAsk { name: job.name.clone(), desc: job.desc.clone(), persona: job.persona.clone(), place: job.place.clone() };
        for _ in 0..2 {
            let text = self.generate(ticket, &prompts::life_messages(&ask), 360, 0.6, &quiet())?;
            if let Some(l) = prompts::parse_life(&text, &job.name) {
                return Ok(NpcLife { rufe: l.calls, freund: l.friend, tun: l.doing.to_vec(), waffe: l.weapon, dieb: l.theft, kampf: l.fight, wunde: l.hurt, ..NpcLife::default() });
            }
            if self.stop.load(Ordering::SeqCst) {
                return Err("Abgebrochen.".into());
            }
        }
        Err("Das Modell hat keine brauchbaren Zurufe geliefert. Bitte erneut versuchen.".into())
    }

    fn create(&self, ticket: &Ticket, wish: &str, context: &str, others: &[(String, String)], taken: &[VoiceChoice]) -> Result<NpcSeed, String> {
        self.step(1, 1, "Figur erfinden");
        for _ in 0..2 {
            let text = self.ask(ticket, prompts::create_npc_messages(wish, context, others), 900)?;
            if let Some(n) = prompts::parse_npc_creation(&text, taken) {
                let plain = n.draft();
                // zählt, was man sieht: die Beschreibung geht vor der Angabe des Modells
                let gender = persona::resolve_gender(plain.gender, &plain.name, &plain.desc, &plain.persona);
                let age = persona::guess_age(&[&plain.name, &plain.desc]);
                let voice = super::draft::join_voice(&persona::voice_for(&n.voice.voice, gender), n.voice.speed);
                return Ok(NpcSeed { name: plain.name, desc: plain.desc, persona: plain.persona, knows: plain.knows, goal: plain.goal, story: n.story, voice, fx: n.voice.fx, gender: gender.into(), age: age.into() });
            }
            if self.stop.load(Ordering::SeqCst) {
                return Err("Abgebrochen.".into());
            }
        }
        Err("Das Modell hat keine brauchbare Figur geliefert. Bitte erneut versuchen.".into())
    }

    fn chronicle(&self, ticket: &Ticket, lines: &[String], previous: &str) -> Result<String, String> {
        let ctx = self.ctx.load(Ordering::SeqCst).max(4096);
        let chunks = prompts::chunk_lines(lines, prompts::input_budget(ctx, 600));
        let total = chunks.len() + usize::from(chunks.len() > 1);
        let mut parts = Vec::new();
        for (i, chunk) in chunks.iter().enumerate() {
            if !self.step(i + 1, total, "Protokoll lesen") {
                return Err("Abgebrochen.".into());
            }
            let messages = prompts::summary_messages(chunk, if chunks.len() == 1 { previous } else { "" }, chunks.len() > 1);
            parts.push(prompts::clean_text(&self.ask(ticket, messages, 600)?));
        }
        if parts.len() > 1 {
            self.step(total, total, "Zusammenfügen");
            return Ok(untitled(&prompts::clean_text(&self.ask(ticket, prompts::combine_messages(&parts, previous), 700)?)));
        }
        parts.pop().map(|p| untitled(&p)).ok_or_else(|| "Es ist noch nichts passiert.".into())
    }
}

fn adventure(a: prompts::Adventure) -> Adventure {
    let mut taken = Vec::new();
    let nodes = a.nodes.into_iter().map(|n| NodeD {
        key: n.key,
        kind: n.kind.into(),
        title: n.title,
        text: n.text,
        gm: n.gm,
        choices: n.choices.into_iter().map(|c| ChoiceD { text: c.text, to: c.to, check: c.check.map(|k| (k.formula, k.dc, k.fail)) }).collect(),
        npcs: n.npcs.into_iter().map(|d| seed(d, &mut taken)).collect(),
        handouts: n.handouts.into_iter().map(|h| (h.title, h.text)).collect(),
        items: n.items,
        place: n.place,
    });
    Adventure { title: a.title, nodes: nodes.collect() }
}

fn scene(s: prompts::SceneSpec, mut taken: Vec<VoiceChoice>) -> SceneDraft {
    SceneDraft {
        name: s.name,
        description: s.description,
        kind: s.kind,
        theme: s.theme,
        w: s.w,
        h: s.h,
        tint: s.tint,
        weather: s.weather,
        objects: s.objects.into_iter().map(|o| Thing { art: o.art, name: o.name, count: o.count, note: o.note }).collect(),
        chests: s.chests.into_iter().map(|c| ChestD { art: c.art, name: c.name, locked: c.locked, items: c.items.into_iter().map(|i| (i.name, i.qty)).collect() }).collect(),
        npcs: s.npcs.into_iter().map(|n| seed(n, &mut taken)).collect(),
        market: s.market,
        merchants: s.merchants.into_iter().map(|m| (pnp_rules::shop::kind_from(&m.kind).to_string(), seed(m.npc, &mut taken))).collect(),
        monsters: s.monsters.into_iter().map(|m| MonsterD { name: m.name, count: m.count, desc: m.desc, behaviour: m.behaviour }).collect(),
        ..SceneDraft::default()
    }
}
