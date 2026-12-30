//! Die laufende Runde: als Spielleitung (Server) oder als Mitspieler. Ohne Oberfläche, damit testbar.
use crate::ki::{Floor, Incoming, Lage};
use crate::assets::Assets;
use pnp_audio::Audio;
use pnp_core::util::{now_ms, uid};
use pnp_core::{add_log, patch, view_for, Actor, Campaign, Env, Event, EventKind, LogEntry, Player};
use pnp_net::{Asset, Client, ClientConfig, ClientEvent, Host, HostConfig, HostEvent, Mode, Pending, Profile, Status, To, VoiceSink, Wake};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// Was die Oberfläche nach `poll` wissen muss.
#[derive(Debug, Clone, PartialEq)]
pub enum Note {
    Event(EventKind),
    Error(String),
    /// Als Mitspieler: eine Figur spricht.
    /// `narrator`: die Erzählerstimme (lässt sich abstellen)
    NpcVoice { samples: Vec<f32>, rate: u32, fx: String, narrator: bool },
    /// Als Mitspieler: die Runde ist vorbei.
    Ended(String),
}

pub struct HostSide {
    host: Host,
    /// zuletzt geschickte Sicht je verbundenem Spieler
    views: HashMap<String, Value>,
    /// angenommene Bilder je Person: (Anzahl, Bytes)
    uploads: HashMap<String, (usize, usize)>,
    /// Tondateien, die alle holen dürfen, weil sie schon zu hören waren
    released: std::collections::HashSet<String>,
    pub ticket: String,
    pub relay: bool,
    pub password: String,
    dirty: Option<(Instant, Instant)>,
    pub save_failed: bool,
    /// zuletzt geschickter Stand der Figuren je Mitspieler
    told: HashMap<String, Lage>,
}

/// (Bildkennung, Upload)
type Uploads = Vec<(String, Pending<()>)>;

pub struct ClientSide {
    client: Client,
    json: Value,
    pub me: String,
    pub status: Status,
    pending: Vec<Pending<Value>>,
    /// Antwort auf die Frage nach der Version der Spielleitung
    version: Option<Pending<Value>>,
    /// Aktionen, deren Bilder noch zum Tisch unterwegs sind
    held: Vec<(Uploads, Value)>,
    /// Aufnahmen und Wortmeldungen unterwegs
    sent: Vec<Pending<()>>,
}

pub enum Side {
    Host(Box<HostSide>),
    Client(Box<ClientSide>),
}

pub struct Session {
    pub side: Side,
    /// Zustand (Spielleitung) oder eigene Sicht (Mitspieler); beim Mitspieler leer, bis er ankommt.
    pub state: Campaign,
    pub ready: bool,
    /// zählt jede Änderung des Zustands
    pub rev: u64,
    /// eigene Bilder (gemeinsam mit der Oberfläche)
    pub assets: Assets,
    /// eigene Tondateien
    pub sounds: crate::sound::Files,
    notes: Vec<Note>,
    /// Rederecht an den Figuren (nur beim Host)
    pub floor: Floor,
    /// Wer mit welcher Figur spricht; bei allen gleich
    pub lage: Lage,
    /// Was beim Saal angekommen ist (nur beim Host)
    pub ki_in: Vec<Incoming>,
    /// Was Leute eben getan haben (Person, Aktion) – darauf reagieren die Figuren (nur beim Host)
    pub witnessed: Vec<(String, Value)>,
}

impl Session {
    pub fn host(mut state: Campaign, password: &str, secret_key: Option<[u8; 32]>, mode: Mode, wake: Wake) -> Result<Session, String> {
        for p in state.players.values_mut() {
            p.online = false;
        }
        state.vc.clear();
        let host = Host::start(HostConfig { password: password.to_string(), secret_key, mode, wake: Some(wake), ..Default::default() }).map_err(|e| e.to_string())?;
        let mut side = HostSide { host, views: HashMap::new(), uploads: HashMap::new(), released: Default::default(), ticket: String::new(), relay: false, password: password.to_string(), dirty: None, save_failed: false, told: HashMap::new() };
        side.dirty = Some((Instant::now(), Instant::now()));
        Ok(Session { side: Side::Host(Box::new(side)), state, ready: true, rev: 1, assets: Assets::default(), sounds: Default::default(), notes: Vec::new(), floor: Floor::default(), lage: Lage::default(), ki_in: Vec::new(), witnessed: Vec::new() })
    }

    pub fn join(ticket: &str, profile: Profile, password: &str, mode: Mode, wake: Wake) -> Result<Session, String> {
        let client = Client::connect(ClientConfig { ticket: ticket.trim().to_string(), profile, password: password.to_string(), mode, wake: Some(wake) }).map_err(|e| e.to_string())?;
        let side = ClientSide { client, json: Value::Null, me: String::new(), status: Status::Connecting, pending: Vec::new(), version: None, held: Vec::new(), sent: Vec::new() };
        Ok(Session { side: Side::Client(Box::new(side)), state: Campaign::default(), ready: false, rev: 0, assets: Assets::default(), sounds: Default::default(), notes: Vec::new(), floor: Floor::default(), lage: Lage::default(), ki_in: Vec::new(), witnessed: Vec::new() })
    }

    pub fn is_gm(&self) -> bool {
        matches!(self.side, Side::Host(_))
    }

    /// Als Mitspieler gerade verbunden; die Spielleitung immer.
    pub fn online(&self) -> bool {
        match &self.side {
            Side::Host(_) => true,
            Side::Client(c) => matches!(c.status, Status::Online { .. }),
        }
    }

    /// "gm" oder die eigene Spieler-id
    pub fn me(&self) -> &str {
        match &self.side {
            Side::Host(_) => "gm",
            Side::Client(c) => &c.me,
        }
    }

    pub fn secret_key(&self) -> Option<[u8; 32]> {
        match &self.side {
            Side::Host(h) => Some(h.host.secret_key()),
            Side::Client(_) => None,
        }
    }

    /// Führt eine Aktion aus (`{"type": …}`); Fehler kommen als `Note::Error`.
    pub fn dispatch(&mut self, action: Value) {
        match &mut self.side {
            Side::Host(h) => match crate::fight::apply(&mut self.state, &action, &Actor::Gm, &mut Env::new()) {
                Ok(applied) => {
                    if applied.changed {
                        self.rev += 1;
                        self.state.updated = now_ms();
                        h.touch();
                    }
                    if action["type"] == "player.kick" {
                        if let Some(id) = action["id"].as_str() {
                            h.host.kick(id);
                            h.views.remove(id);
                        }
                    }
                    h.sync(&self.state);
                    witness(&mut self.witnessed, "gm", &action);
                    heard(&mut self.ki_in, &applied.events);
                    send_events(h, applied.events, &mut self.notes);
                }
                Err(e) => self.notes.push(Note::Error(e)),
            },
            Side::Client(c) => {
                // neue Bilder zuerst hochladen, dann die Aktion, die sie benutzt
                let mut waiting = Vec::new();
                for id in uploads_in(&action) {
                    let Some(data) = self.assets.fresh_data(&id) else { continue };
                    let p = c.client.send_blob(json!({ "kind": "asset", "id": id }), data.to_vec());
                    waiting.push((id, p));
                }
                if waiting.is_empty() {
                    let p = c.client.send(action);
                    c.pending.push(p);
                } else {
                    c.held.push((waiting, action));
                }
            }
        }
    }

    /// Als diese Person handeln (beim Host, etwa für Gesprochenes, das er erkannt hat).
    pub fn act_for(&mut self, pid: &str, action: Value) {
        let Side::Host(h) = &mut self.side else { return };
        match crate::fight::apply(&mut self.state, &action, &Actor::player(pid), &mut Env::new()) {
            Ok(applied) => {
                if applied.changed {
                    self.rev += 1;
                    self.state.updated = now_ms();
                    h.touch();
                }
                h.sync(&self.state);
                witness(&mut self.witnessed, pid, &action);
                heard(&mut self.ki_in, &applied.events);
                send_events(h, applied.events, &mut self.notes);
            }
            Err(e) => self.notes.push(Note::Error(e)),
        }
    }

    /// Ein Schritt beim Umhergehen: alle sehen ihn, aber deswegen wird nicht gleich gespeichert.
    pub fn stroll(&mut self, step: Value) {
        let Side::Host(h) = &mut self.side else { return };
        if let Ok(applied) = crate::fight::apply(&mut self.state, &step, &Actor::Gm, &mut Env::new()) {
            if applied.changed {
                self.rev += 1;
                h.sync(&self.state);
            }
        }
    }

    /// Als Mitspieler eine Tondatei beim Host erbitten.
    pub fn request_sound(&self, id: &str) {
        if let Side::Client(c) = &self.side {
            c.client.request_asset(id);
        }
    }

    /// Wort erbitten oder abgeben.
    pub fn floor_wish(&mut self, npc: &str, want: bool) {
        match &mut self.side {
            Side::Host(_) => self.ki_in.push(Incoming::Floor { pid: "gm".into(), npc: npc.into(), want }),
            Side::Client(c) => c.sent.push(c.client.send_blob(json!({ "kind": "floor", "char": npc, "want": want }), Vec::new())),
        }
    }

    /// Gesprochenes an eine Figur (16 kHz mono) zur Spielleitung schicken.
    pub fn say_aloud(&mut self, npc: &str, private: bool, samples: &[f32]) {
        match &mut self.side {
            Side::Host(_) => self.ki_in.push(Incoming::Speech { pid: "gm".into(), npc: npc.into(), private, samples: samples.to_vec(), act: None }),
            Side::Client(c) => c.sent.push(c.client.send_blob(json!({ "kind": "speech", "char": npc, "private": private }), pcm(samples))),
        }
    }

    /// Gesprochenes Vorhaben („Ich trete die Tür ein“); `act`: Figur, Karte und Ziel wie bei `wish.ask`.
    pub fn say_action(&mut self, act: Value, samples: &[f32]) {
        match &mut self.side {
            Side::Host(_) => self.ki_in.push(Incoming::Speech { pid: "gm".into(), npc: String::new(), private: false, samples: samples.to_vec(), act: Some(act) }),
            Side::Client(c) => c.sent.push(c.client.send_blob(json!({ "kind": "speech", "act": act }), pcm(samples))),
        }
    }

    /// Host: die Erzählerstimme an alle.
    pub fn send_narration(&mut self, rate: u32, samples: &[f32]) {
        if let Side::Host(h) = &mut self.side {
            h.host.send_blob(To::All, &json!({ "kind": "npcvoice", "rate": rate, "fx": "", "narrator": true }), pcm(samples));
        }
    }

    /// Host: neuen Stand der Gespräche merken und allen sagen.
    pub fn tell_lage(&mut self, lage: Lage) {
        if let Side::Host(h) = &mut self.side {
            self.lage = lage;
            h.tell(&self.lage);
        }
    }

    /// Host: die Stimme einer Figur an alle (oder nur an eine Person) schicken.
    pub fn send_npc_voice(&mut self, to: Option<&str>, rate: u32, fx: &str, samples: &[f32]) {
        let Side::Host(h) = &mut self.side else { return };
        let to = match to {
            None => To::All,
            Some("gm") => return,
            Some(pid) => To::Player(pid),
        };
        h.host.send_blob(to, &json!({ "kind": "npcvoice", "rate": rate, "fx": fx }), pcm(samples));
    }

    /// Sprache an der Oberfläche vorbei: Mikrofon ins Netz, Netz in den Lautsprecher. `wake` weckt für die Anzeige.
    pub fn link_voice(&self, audio: &Audio, wake: Wake) {
        let (ears, last) = (audio.clone(), std::sync::Mutex::new(Instant::now()));
        // Der Host setzt den Absender aus der Verbindung ein; leer heißt Spielleitung.
        let sink: VoiceSink = std::sync::Arc::new(move |from: &str, data: &[u8]| {
            let from = if from.is_empty() { "gm" } else { from };
            if from.len() > 32 || !pnp_core::util::valid_id(from) {
                return;
            }
            ears.receive(from, data);
            let mut last = last.lock().unwrap_or_else(|e| e.into_inner());
            if last.elapsed() >= Duration::from_millis(100) {
                *last = Instant::now();
                wake();
            }
        });
        match &self.side {
            Side::Host(h) => {
                h.host.set_voice_sink(Some(sink));
                let send = h.host.voice_sender();
                audio.set_packet_sink(move |p| send(&p));
            }
            Side::Client(c) => {
                c.client.set_voice_sink(Some(sink));
                let send = c.client.voice_sender();
                audio.set_packet_sink(move |p| send(&p));
            }
        }
    }

    pub fn unlink_voice(&self, audio: &Audio) {
        audio.clear_packet_sink();
        match &self.side {
            Side::Host(h) => h.host.set_voice_sink(None),
            Side::Client(c) => c.client.set_voice_sink(None),
        }
    }

    /// Host: die Einladung, sobald sie da ist.
    #[cfg(test)]
    pub fn ticket(&self) -> Option<&str> {
        match &self.side {
            Side::Host(h) => Some(h.ticket.as_str()).filter(|t| !t.is_empty()),
            Side::Client(_) => None,
        }
    }

    /// Host: wann der nächste befristete Stimmzauber ausläuft.
    pub fn voice_wait(&self) -> Option<Duration> {
        if !self.is_gm() {
            return None;
        }
        let next = self.state.voice_fx.keys().filter_map(|id| pnp_core::voice_until(&self.state, id)).min()?;
        Some(Duration::from_millis((next - now_ms()).max(0) as u64 + 20))
    }

    /// Netz abarbeiten.
    pub fn poll(&mut self) -> Vec<Note> {
        match &mut self.side {
            Side::Host(_) => self.poll_host(),
            Side::Client(_) => self.poll_client(),
        }
        std::mem::take(&mut self.notes)
    }

    fn poll_host(&mut self) {
        let Side::Host(h) = &mut self.side else { return };
        let expired = pnp_core::expired_voices(&self.state, now_ms());
        if !expired.is_empty() {
            for id in expired {
                pnp_core::set_voice_fx(&mut self.state, &id, "", 0, 0);
            }
            self.rev += 1;
            h.touch();
            h.sync(&self.state);
        }
        while let Some(ev) = h.host.try_event() {
            match ev {
                HostEvent::Ready { ticket, relay } => {
                    h.ticket = ticket;
                    h.relay = relay;
                }
                HostEvent::Join { profile, reply } => {
                    let now = now_ms();
                    let old = self.state.players.values().find(|p| p.secret == profile.secret && p.id != "gm").cloned();
                    let pid = old.as_ref().map_or_else(|| uid("p", 10), |p| p.id.clone());
                    let mut p: Player = old.clone().unwrap_or_default();
                    p.id = pid.clone();
                    p.name = profile.name.clone();
                    p.color = profile.color;
                    p.secret = profile.secret;
                    p.online = true;
                    p.seen = now;
                    self.state.players.insert(pid.clone(), p);
                    if old.as_ref().is_none_or(|o| !o.online && now - o.seen > 60_000) {
                        let text = if old.is_some() { format!("{} ist wieder da.", profile.name) } else { format!("{} setzt sich an den Tisch.", profile.name) };
                        add_log(&mut self.state, LogEntry { kind: "sys".into(), text, ..LogEntry::default() }, now);
                    }
                    self.rev += 1;
                    h.touch();
                    h.sync(&self.state);
                    reply.send(Ok(pid));
                }
                HostEvent::Joined { pid } => {
                    // erst jetzt erreichbar: voller Stand
                    let view = serde_json::to_value(view_for(&self.state, &pid)).unwrap_or(Value::Null);
                    h.host.send(To::Player(&pid), &json!({ "t": "state", "state": view }));
                    h.told.remove(&pid);
                    h.views.insert(pid, view);
                    h.tell(&self.lage);
                }
                HostEvent::Leave { pid } => {
                    h.views.remove(&pid);
                    h.told.remove(&pid);
                    self.floor.drop_player(&pid, Instant::now());
                    if let Some(p) = self.state.players.get_mut(&pid) {
                        p.online = false;
                        p.seen = now_ms();
                        self.state.vc.shift_remove(&pid);
                        self.rev += 1;
                        h.touch();
                        h.sync(&self.state);
                    }
                }
                HostEvent::Action { pid, action, reply } if action["type"] == VERSION => {
                    let (mine, theirs) = (crate::update::build(), action["build"].as_u64().unwrap_or(0));
                    if mine != theirs {
                        let name = self.state.players.get(&pid).map_or("Jemand", |p| p.name.as_str());
                        self.notes.push(Note::Error(other_version(name, theirs, mine)));
                    }
                    reply.send(Ok(json!({ "build": mine })));
                }
                HostEvent::Action { pid, action, reply } => {
                    // Mit einer Figur spricht immer nur eine Person
                    let npc = (action["type"] == "npc.say").then(|| action["char"].as_str()).flatten().filter(|c| crate::ki::talkable(&self.state, c));
                    let now = Instant::now();
                    let had = npc.is_some_and(|c| self.floor.holder(c) == Some(&pid));
                    if let Some(Err(holder)) = npc.map(|c| self.floor.claim(c, &pid, now)) {
                        let name = self.state.players.get(&holder).map_or("die Spielleitung", |p| p.name.as_str());
                        reply.send(Err(format!("Gerade spricht {name} mit dieser Figur. Du bist vorgemerkt.")));
                        continue;
                    }
                    match crate::fight::apply(&mut self.state, &action, &Actor::player(&pid), &mut Env::new()) {
                        Ok(applied) => {
                            if applied.changed {
                                self.rev += 1;
                                self.state.updated = now_ms();
                                h.touch();
                            }
                            h.sync(&self.state); // erst die Änderung, dann die Antwort
                            witness(&mut self.witnessed, &pid, &action);
                            heard(&mut self.ki_in, &applied.events);
                            send_events(h, applied.events, &mut self.notes);
                            reply.send(Ok(applied.result.unwrap_or(Value::Null)));
                        }
                        Err(e) => {
                            if let Some(c) = npc.filter(|_| !had) {
                                self.floor.release(c, &pid, now);
                            }
                            reply.send(Err(e));
                        }
                    }
                }
                HostEvent::Asset { pid, id, reply } => {
                    if crate::sound::is_sound(&id) {
                        // nur was gerade als Musik läuft oder schon für alle abgespielt wurde
                        let heard = h.released.contains(&id) || self.state.audio.music.as_ref().is_some_and(|m| m.on && m.asset == id);
                        let data = heard.then(|| self.sounds.read(&id)).flatten();
                        reply.send(data.map(|d| Asset { meta: json!({}), data: d.into() }));
                        continue;
                    }
                    // nur was in der Sicht dieser Person vorkommt
                    let art = format!("up:{id}");
                    let shown = h.views.get(&pid).is_some_and(|v| mentions(v, &art));
                    let data = shown.then(|| self.assets.get(&id)).flatten();
                    reply.send(data.map(|d| Asset { meta: json!({}), data: d.to_vec().into() }));
                }
                HostEvent::Blob { pid, meta, data, reply } => {
                    reply.send(if meta["kind"] == "speech" || meta["kind"] == "floor" {
                        incoming(&pid, &meta, &data).map(|item| self.ki_in.push(item))
                    } else if meta["kind"] == "asset" {
                        let used = h.uploads.entry(pid).or_default();
                        let size = data.len();
                        if used.0 >= MAX_UPLOADS || used.1 + size > MAX_UPLOAD_BYTES {
                            Err("Du hast schon sehr viele Bilder hochgeladen.".into())
                        } else if meta["id"].as_str().is_some_and(|id| self.assets.insert(id, data)) {
                            *used = (used.0 + 1, used.1 + size);
                            Ok(())
                        } else {
                            Err("Das Bild wurde nicht angenommen.".into())
                        }
                    } else {
                        Err("Damit kann diese Runde nichts anfangen.".into())
                    });
                }
                // läuft über `link_voice` direkt zum Ton
                HostEvent::Voice { .. } => {}
            }
        }
    }

    fn poll_client(&mut self) {
        let Side::Client(c) = &mut self.side else { return };
        let mut changed = false;
        for id in self.assets.take_wanted() {
            c.client.request_asset(&id);
        }
        while let Some(ev) = c.client.try_event() {
            match ev {
                ClientEvent::Status(s) => {
                    match &s {
                        Status::Online { pid } => {
                            c.me = pid.clone();
                            c.version = Some(c.client.send(json!({ "type": VERSION, "build": crate::update::build() })));
                        }
                        Status::Denied { text, .. } => self.notes.push(Note::Ended(text.clone())),
                        Status::Kicked => self.notes.push(Note::Ended("Die Spielleitung hat dich vom Tisch geschickt.".into())),
                        Status::Replaced => self.notes.push(Note::Ended("Du bist an anderer Stelle beigetreten.".into())),
                        Status::Closed => self.notes.push(Note::Ended("Die Runde wurde beendet.".into())),
                        _ => {}
                    }
                    c.status = s;
                }
                ClientEvent::Message(mut msg) => match msg["t"].as_str() {
                    Some("state") => {
                        c.json = msg["state"].take();
                        changed = true;
                    }
                    Some("patch") => {
                        if let Value::Array(list) = msg["patch"].take() {
                            let safe: Vec<Value> = list.into_iter().filter(|p| p[0].as_array().is_some_and(|path| patch::safe_path(path))).collect();
                            patch::apply(&mut c.json, &safe);
                            changed = true;
                        }
                    }
                    Some("ki") => {
                        if let Ok(lage) = serde_json::from_value(msg["lage"].take()) {
                            self.lage = lage;
                        }
                    }
                    Some("event") => {
                        if let Ok(e) = serde_json::from_value::<Event>(msg["ev"].take()) {
                            self.notes.push(Note::Event(e.kind));
                        }
                    }
                    _ => {}
                },
                ClientEvent::Blob { meta, data } => {
                    let rate = meta["rate"].as_u64().unwrap_or(0).min(96_000) as u32;
                    if meta["kind"] == "npcvoice" && rate >= 8_000 {
                        let fx = meta["fx"].as_str().unwrap_or("").chars().take(40).collect();
                        self.notes.push(Note::NpcVoice { samples: unpcm(&data), rate, fx, narrator: meta["narrator"] == true });
                    }
                }
                ClientEvent::Asset { id, data, .. } => {
                    if crate::sound::is_sound(&id) {
                        self.sounds.write(&id, &data);
                    } else {
                        self.assets.insert(&id, data);
                    }
                }
                _ => {}
            }
        }
        if changed && !c.json.is_null() {
            match serde_json::from_value::<Campaign>(c.json.clone()) {
                Ok(state) => {
                    self.state = state;
                    self.ready = true;
                    self.rev += 1;
                }
                Err(e) => self.notes.push(Note::Error(format!("Spielstand unlesbar: {e}"))),
            }
        }
        if let Some(answer) = c.version.as_ref().and_then(Pending::try_take) {
            c.version = None;
            let mine = crate::update::build();
            // eine ältere Spielleitung kennt die Frage nicht und lehnt sie ab
            let theirs = answer.map_or(0, |v| v["build"].as_u64().unwrap_or(0));
            if mine != theirs && matches!(c.status, Status::Online { .. }) {
                self.notes.push(Note::Error(other_version("Die Spielleitung", theirs, mine)));
            }
        }
        let mut ready = Vec::new();
        c.held.retain_mut(|(uploads, action)| {
            let mut failed = false;
            uploads.retain(|(id, p)| match p.try_take() {
                None => true,
                Some(Ok(())) => {
                    self.assets.sent(id);
                    false
                }
                Some(Err(e)) => {
                    self.notes.push(Note::Error(e));
                    failed = true;
                    false
                }
            });
            if !failed && uploads.is_empty() {
                ready.push(action.take());
            }
            !failed && !uploads.is_empty()
        });
        for action in ready {
            let p = c.client.send(action);
            c.pending.push(p);
        }
        c.sent.retain(|p| match p.try_take() {
            None => true,
            Some(Ok(())) => false,
            Some(Err(e)) => {
                self.notes.push(Note::Error(e));
                false
            }
        });
        c.pending.retain(|p| match p.try_take() {
            None => true,
            Some(Ok(_)) => false,
            Some(Err(e)) => {
                self.notes.push(Note::Error(e));
                false
            }
        });
    }

    /// Fällige Speicherung ausführen (0,7 s Ruhe, spätestens nach 5 s). Liefert die Wartezeit bis zur nächsten.
    pub fn autosave(&mut self, force: bool, save: impl FnOnce(&Campaign) -> Result<(), String>) -> Option<Duration> {
        let Side::Host(h) = &mut self.side else { return None };
        let (first, last) = h.dirty?;
        let quiet = Duration::from_millis(700);
        if force || last.elapsed() >= quiet || first.elapsed() >= Duration::from_secs(5) {
            h.dirty = None;
            h.save_failed = false;
            if let Err(e) = save(&self.state) {
                h.save_failed = true;
                self.notes.push(Note::Error(e));
            }
            None
        } else {
            Some(quiet.saturating_sub(last.elapsed()))
        }
    }

    pub fn unsaved(&self) -> bool {
        matches!(&self.side, Side::Host(h) if h.dirty.is_some())
    }

    pub fn stop(&mut self) {
        match &mut self.side {
            Side::Host(h) => h.host.stop(),
            Side::Client(c) => c.client.stop(),
        }
    }
}

impl HostSide {
    fn touch(&mut self) {
        let now = Instant::now();
        self.dirty = Some((self.dirty.map_or(now, |d| d.0), now));
    }

    /// Sprechblasen, Blicke und Gefühle: jedem nur zu Figuren, die er auf der Karte sieht.
    fn tell(&mut self, lage: &Lage) {
        for (pid, view) in &self.views {
            let scene = view["scene"].as_str().unwrap_or("");
            let tokens = view["scenes"][scene]["tokens"].as_object();
            let seen = tokens.into_iter().flatten().filter_map(|t| t.1["char"].as_str()).collect();
        let own = lage.for_player(pid, &seen);
            if self.told.get(pid) != Some(&own) {
                self.host.send(To::Player(pid), &json!({ "t": "ki", "lage": own }));
                self.told.insert(pid.clone(), own);
            }
        }
    }

    /// Jedem nur seine Sicht, und davon nur die Änderungen.
    fn sync(&mut self, state: &Campaign) {
        for (pid, last) in &mut self.views {
            let Ok(next) = serde_json::to_value(view_for(state, pid)) else { continue };
            let changes = patch::diff(last, &next);
            if !changes.is_empty() {
                self.host.send(To::Player(pid), &json!({ "t": "patch", "patch": changes }));
                *last = next;
            }
        }
    }
}

/// Gesagtes und Getanes, auf das Figuren reagieren können, für den Saal vormerken.
fn witness(list: &mut Vec<(String, Value)>, pid: &str, action: &Value) {
    const WORTH: [&str; 6] = ["npc.say", "chat", "item.give", "loot.take", "fight.attack", "fight.cast"];
    if list.len() < 64 && action["type"].as_str().is_some_and(|t| WORTH.contains(&t)) {
        list.push((pid.to_string(), action.clone()));
    }
}

/// Aktion, mit der Mitspieler und Spielleitung ihre Build-Nummern austauschen.
const VERSION: &str = "app.version";

fn other_version(who: &str, theirs: u64, mine: u64) -> String {
    use crate::update::name;
    format!("{who} spielt mit einer anderen Version ({}) als du ({}). Startet die ältere App neu, dann aktualisiert sie sich.", name(theirs), name(mine))
}

const MAX_UPLOADS: usize = 150;
const MAX_UPLOAD_BYTES: usize = 40 * 1024 * 1024;

fn pcm(samples: &[f32]) -> Vec<u8> {
    samples.iter().flat_map(|s| ((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes()).collect()
}

fn unpcm(data: &[u8]) -> Vec<f32> {
    data.as_chunks::<2>().0.iter().map(|b| f32::from(i16::from_le_bytes(*b)) / 32768.0).collect()
}

/// Wortmeldung oder Aufnahme eines Mitspielers – alles daran ist ungeprüft.
fn incoming(pid: &str, meta: &Value, data: &[u8]) -> Result<Incoming, String> {
    let act = meta.get("act").filter(|a| a.is_object() && meta["kind"] == "speech" && a.to_string().len() < 1_000).cloned();
    let npc = match &act {
        Some(_) => String::new(),
        None => meta["char"].as_str().filter(|c| pnp_core::util::valid_id(c)).ok_or("Unbekannte Figur.")?.to_string(),
    };
    let pid = pid.to_string();
    if meta["kind"] == "floor" {
        return Ok(Incoming::Floor { pid, npc, want: meta["want"] == true });
    }
    // 16 kHz, 2 Byte je Wert, höchstens 31 Sekunden
    if data.len() < 8_000 || data.len() > 31 * 32_000 {
        return Err("Die Aufnahme ist zu kurz oder zu lang.".into());
    }
    Ok(Incoming::Speech { pid, npc, private: meta["private"] == true, samples: unpcm(data), act })
}

/// Ansprachen an Figuren für den Saal vormerken.
fn heard(inbox: &mut Vec<Incoming>, events: &[Event]) {
    for e in events {
        if let EventKind::Npc { char, n, .. } = &e.kind {
            inbox.push(Incoming::Heard { npc: char.clone(), n: *n });
        }
    }
}

/// Kommt `text` irgendwo in den Daten vor?
fn mentions(v: &Value, text: &str) -> bool {
    match v {
        Value::String(s) => s == text,
        Value::Array(a) => a.iter().any(|x| mentions(x, text)),
        Value::Object(o) => o.values().any(|x| mentions(x, text)),
        _ => false,
    }
}

/// Kennungen aller eigenen Bilder, die eine Aktion erwähnt.
fn uploads_in(v: &Value) -> Vec<String> {
    fn walk(v: &Value, out: &mut Vec<String>) {
        match v {
            Value::String(s) => {
                if let Some(id) = s.strip_prefix("up:").filter(|id| !out.iter().any(|x| x == id)) {
                    out.push(id.to_string());
                }
            }
            Value::Array(a) => a.iter().for_each(|x| walk(x, out)),
            Value::Object(o) => o.values().for_each(|x| walk(x, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    walk(v, &mut out);
    out
}

fn send_events(h: &mut HostSide, events: Vec<Event>, notes: &mut Vec<Note>) {
    for ev in events {
        if let EventKind::Sound { asset, .. } = &ev.kind {
            h.released.insert(asset.clone());
        }
        if ev.to != "gm" {
            let msg = json!({ "t": "event", "ev": ev });
            let to = if ev.to == "all" { To::All } else { To::Player(&ev.to) };
            h.host.send(to, &msg);
        }
        if ev.to == "all" || ev.to == "gm" {
            notes.push(Note::Event(ev.kind));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    fn pump(host: &mut Session, client: &mut Session, mut done: impl FnMut(&Session, &Session) -> bool) -> Vec<Note> {
        let mut notes = Vec::new();
        for _ in 0..600 {
            host.poll();
            notes.extend(client.poll());
            if done(host, client) {
                return notes;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        panic!("Zeit abgelaufen: {notes:?}");
    }

    #[test]
    fn beitreten_und_nur_die_eigene_sicht_bekommen() {
        let wake: Wake = Arc::new(|| {});
        let demo = pnp_core::data::demo_campaign();
        let mut host = Session::host(demo, "geheim", None, Mode::Loopback, wake.clone()).unwrap();
        for _ in 0..600 {
            host.poll();
            if matches!(&host.side, Side::Host(h) if !h.ticket.is_empty()) {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let Side::Host(h) = &host.side else { unreachable!() };
        let ticket = h.ticket.clone();
        let profile = Profile { name: "Mira".into(), color: "#5b9bd5".into(), secret: "geheimnis123".into() };
        let mut client = Session::join(&ticket, profile, "geheim", Mode::Loopback, wake).unwrap();
        pump(&mut host, &mut client, |_, c| c.ready);
        assert!(client.state.view && !client.me().is_empty());
        assert!(client.state.players.values().all(|p| p.secret.is_empty()));
        assert!(client.state.chars.values().all(|c| c.gm.is_empty()));
        assert_eq!(client.state.scenes.len(), 1);

        client.dispatch(json!({ "type": "chat", "text": "Hallo Tisch" }));
        pump(&mut host, &mut client, |h, c| h.state.log.values().any(|e| e.text == "Hallo Tisch") && c.state.log.values().any(|e| e.text == "Hallo Tisch"));
        // Aktion nur für die Spielleitung wird abgelehnt
        client.dispatch(json!({ "type": "log.clear" }));
        let mut refused = false;
        for _ in 0..200 {
            host.poll();
            refused |= client.poll().iter().any(|n| matches!(n, Note::Error(_)));
            if refused {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(refused && !host.state.log.is_empty());
        host.dispatch(json!({ "type": "roll", "formula": "1d20", "hidden": true }));
        host.dispatch(json!({ "type": "chat", "text": "offen" }));
        pump(&mut host, &mut client, |_, c| c.state.log.values().any(|e| e.text == "offen"));
        assert!(client.state.log.values().all(|e| !e.hidden));
        // Bild der Mitspielerin wandert zum Tisch, Bild der Spielleitung zu ihr
        let dir = std::env::temp_dir().join(pnp_core::util::uid("pnp-netz-", 8));
        host.assets.set_dir(dir.join("h"));
        client.assets.set_dir(dir.join("c"));
        let bild = |v: u8| crate::imaging::png(&image::RgbaImage::from_pixel(32, 32, image::Rgba([v, 9, 9, 255]))).unwrap();
        let mine = client.assets.add(bild(10)).unwrap();
        client.dispatch(json!({ "type": "sketch.place", "scene": client.state.scene, "art": mine, "x": 2.0, "y": 2.0 }));
        pump(&mut host, &mut client, |h, _| h.state.scenes[&h.state.scene].tokens.values().any(|t| t.art == mine));
        assert!(host.assets.get(&mine[3..]).is_some());
        let theirs = host.assets.add(bild(200)).unwrap();
        let secret = host.assets.add(bild(77)).unwrap();
        host.dispatch(json!({ "type": "set", "path": ["library", "x"], "value": { "name": "Geheim", "art": secret } }));
        host.dispatch(json!({ "type": "sketch.place", "scene": host.state.scene, "art": theirs, "x": 3.0, "y": 3.0 }));
        pump(&mut host, &mut client, |_, c| c.assets.get(&theirs[3..]).is_some());
        // Bilder, die nicht in der eigenen Sicht vorkommen, gibt es nicht
        for _ in 0..40 {
            assert!(client.assets.get(&secret[3..]).is_none());
            host.poll();
            client.poll();
            std::thread::sleep(Duration::from_millis(10));
        }
        let _ = std::fs::remove_dir_all(dir);
        host.stop();
        client.stop();
    }

    #[test]
    fn sprechblasen_nur_zu_sichtbaren_figuren_und_nur_eigenes_vertrauen() {
        use crate::ki::Say;
        let wake: Wake = Arc::new(|| {});
        let mut demo = pnp_core::data::demo_campaign();
        let sid = demo.scene.clone();
        demo.scenes[&sid].tokens.clear();
        for (id, hidden) in [("hedda", false), ("anselm", true)] {
            let t = pnp_core::Token { id: format!("t{id}"), char: id.into(), x: 2.5, y: 2.5, hidden, ..pnp_core::Token::new() };
            demo.scenes[&sid].tokens.insert(t.id.clone(), t);
        }
        let mut host = Session::host(demo, "", None, Mode::Loopback, wake.clone()).unwrap();
        for _ in 0..600 {
            host.poll();
            if matches!(&host.side, Side::Host(h) if !h.ticket.is_empty()) {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let Side::Host(h) = &host.side else { unreachable!() };
        let profile = Profile { name: "Ada".into(), color: "#5b9bd5".into(), secret: "geheim-ada".into() };
        let mut a = Session::join(&h.ticket.clone(), profile, "", Mode::Loopback, wake).unwrap();
        pump(&mut host, &mut a, |_, c| c.ready);
        let me = a.me().to_string();
        let say = |t: &str| Say { text: t.into(), stage: false, n: 1 };
        let lage = Lage {
            says: [("hedda".to_string(), say("Hallo!")), ("anselm".to_string(), say("Pst!"))].into(),
            moods: [("anselm".to_string(), "angst".to_string())].into(),
            looks: [("hedda".to_string(), (1.0, 1.0)), ("anselm".to_string(), (1.0, 1.0))].into(),
            trust: [(me.clone(), [("hedda".to_string(), 2u8)].into()), ("jemand".to_string(), [("hedda".to_string(), 3u8)].into())].into(),
            ..Default::default()
        };
        host.tell_lage(lage.clone());
        pump(&mut host, &mut a, |_, c| !c.lage.says.is_empty());
        assert_eq!(a.lage.says.keys().collect::<Vec<_>>(), ["hedda"]);
        assert!(a.lage.moods.is_empty() && a.lage.looks.len() == 1);
        assert_eq!(a.lage.trust.keys().collect::<Vec<_>>(), [&me]);
        // wird die Figur sichtbar, kommt ihre Blase nach
        host.dispatch(json!({ "type": "set", "path": ["scenes", sid, "tokens", "tanselm", "hidden"], "value": false }));
        host.tell_lage(lage);
        pump(&mut host, &mut a, |_, c| c.lage.says.len() == 2);
        host.stop();
        a.stop();
    }

    #[test]
    fn mit_einer_figur_spricht_nur_eine_person() {
        let wake: Wake = Arc::new(|| {});
        let mut demo = pnp_core::data::demo_campaign();
        let npc = demo.chars.values().find(|c| c.kind == "npc").unwrap().id.clone();
        let ch = &mut demo.chars[&npc];
        ch.shared = true;
        ch.ai = Some(pnp_core::state::Ai { on: true, ..Default::default() });
        let mut host = Session::host(demo, "", None, Mode::Loopback, wake.clone()).unwrap();
        for _ in 0..600 {
            host.poll();
            if matches!(&host.side, Side::Host(h) if !h.ticket.is_empty()) {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        let Side::Host(h) = &host.side else { unreachable!() };
        let ticket = h.ticket.clone();
        let join = |name: &str| {
            let profile = Profile { name: name.into(), color: "#5b9bd5".into(), secret: format!("geheim-{name}") };
            Session::join(&ticket, profile, "", Mode::Loopback, wake.clone()).unwrap()
        };
        let (mut a, mut b) = (join("Ada"), join("Ben"));
        pump(&mut host, &mut a, |_, c| c.ready);
        pump(&mut host, &mut b, |_, c| c.ready);
        assert!(a.state.chars[&npc].talk && a.state.chars[&npc].ai.is_none());

        a.dispatch(json!({ "type": "npc.say", "char": npc, "text": "Hallo" }));
        pump(&mut host, &mut a, |h, _| !h.ki_in.is_empty());
        assert!(matches!(&host.ki_in[0], Incoming::Heard { npc: n, .. } if *n == npc));
        b.dispatch(json!({ "type": "npc.say", "char": npc, "text": "Ich auch" }));
        let notes = pump(&mut host, &mut b, |h, _| h.floor.iter().any(|(_, _, mut w)| w.next().is_some()));
        let mut refused = notes.iter().any(|n| matches!(n, Note::Error(e) if e.contains("Ada")));
        for _ in 0..100 {
            host.poll();
            refused |= b.poll().iter().any(|n| matches!(n, Note::Error(e) if e.contains("Ada")));
            if refused {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(refused && !host.state.log.values().any(|e| e.text == "Ich auch"));

        // Aufnahme kommt an, die Stimme der Figur geht zurück
        host.ki_in.clear();
        a.say_aloud(&npc, false, &vec![0.25; 8_000]);
        pump(&mut host, &mut a, |h, _| !h.ki_in.is_empty());
        assert!(matches!(&host.ki_in[0], Incoming::Speech { samples, .. } if samples.len() == 8_000 && (samples[0] - 0.25).abs() < 0.001));
        host.send_npc_voice(None, 24_000, "ghost", &[0.5; 2_400]);
        let mut heard = false;
        for _ in 0..300 {
            host.poll();
            heard |= a.poll().iter().any(|n| matches!(n, Note::NpcVoice { samples, rate: 24_000, fx, .. } if samples.len() == 2_400 && fx == "ghost"));
            if heard {
                break;
            }
            std::thread::sleep(Duration::from_millis(20));
        }
        assert!(heard);
        a.stop();
        b.stop();
        host.stop();
    }
}
