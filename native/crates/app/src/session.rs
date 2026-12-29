//! Die laufende Runde: als Spielleitung (Server) oder als Mitspieler. Ohne Oberfläche, damit testbar.
use pnp_core::util::{now_ms, uid};
use pnp_core::{add_log, apply_json, patch, view_for, Actor, Campaign, Env, Event, EventKind, LogEntry, Player};
use pnp_net::{Client, ClientConfig, ClientEvent, Host, HostConfig, HostEvent, Mode, Pending, Profile, Status, To, Wake};
use serde_json::{json, Value};
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// Was die Oberfläche nach `poll` wissen muss.
#[derive(Debug, Clone, PartialEq)]
pub enum Note {
    Event(EventKind),
    Error(String),
    /// Als Mitspieler: die Runde ist vorbei.
    Ended(String),
}

pub struct HostSide {
    host: Host,
    /// zuletzt geschickte Sicht je verbundenem Spieler
    views: HashMap<String, Value>,
    pub ticket: String,
    pub relay: bool,
    pub password: String,
    dirty: Option<(Instant, Instant)>,
    pub save_failed: bool,
}

pub struct ClientSide {
    client: Client,
    json: Value,
    pub me: String,
    pub status: Status,
    pending: Vec<Pending<Value>>,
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
    notes: Vec<Note>,
}

impl Session {
    pub fn host(mut state: Campaign, password: &str, secret_key: Option<[u8; 32]>, mode: Mode, wake: Wake) -> Result<Session, String> {
        for p in state.players.values_mut() {
            p.online = false;
        }
        state.vc.clear();
        let host = Host::start(HostConfig { password: password.to_string(), secret_key, mode, wake: Some(wake), ..Default::default() }).map_err(|e| e.to_string())?;
        let mut side = HostSide { host, views: HashMap::new(), ticket: String::new(), relay: false, password: password.to_string(), dirty: None, save_failed: false };
        side.dirty = Some((Instant::now(), Instant::now()));
        Ok(Session { side: Side::Host(Box::new(side)), state, ready: true, rev: 1, notes: Vec::new() })
    }

    pub fn join(ticket: &str, profile: Profile, password: &str, mode: Mode, wake: Wake) -> Result<Session, String> {
        let client = Client::connect(ClientConfig { ticket: ticket.trim().to_string(), profile, password: password.to_string(), mode, wake: Some(wake) }).map_err(|e| e.to_string())?;
        let side = ClientSide { client, json: Value::Null, me: String::new(), status: Status::Connecting, pending: Vec::new() };
        Ok(Session { side: Side::Client(Box::new(side)), state: Campaign::default(), ready: false, rev: 0, notes: Vec::new() })
    }

    pub fn is_gm(&self) -> bool {
        matches!(self.side, Side::Host(_))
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
            Side::Host(h) => match apply_json(&mut self.state, &action, &Actor::Gm, &mut Env::new()) {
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
                    send_events(h, applied.events, &mut self.notes);
                }
                Err(e) => self.notes.push(Note::Error(e)),
            },
            Side::Client(c) => {
                let p = c.client.send(action);
                c.pending.push(p);
            }
        }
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
                    h.views.insert(pid, view);
                }
                HostEvent::Leave { pid } => {
                    h.views.remove(&pid);
                    if let Some(p) = self.state.players.get_mut(&pid) {
                        p.online = false;
                        p.seen = now_ms();
                        self.state.vc.shift_remove(&pid);
                        self.rev += 1;
                        h.touch();
                        h.sync(&self.state);
                    }
                }
                HostEvent::Action { pid, action, reply } => match apply_json(&mut self.state, &action, &Actor::player(&pid), &mut Env::new()) {
                    Ok(applied) => {
                        if applied.changed {
                            self.rev += 1;
                            self.state.updated = now_ms();
                            h.touch();
                        }
                        h.sync(&self.state); // erst die Änderung, dann die Antwort
                        send_events(h, applied.events, &mut self.notes);
                        reply.send(Ok(applied.result.unwrap_or(Value::Null)));
                    }
                    Err(e) => {
                        reply.send(Err(e));
                    }
                },
                HostEvent::Asset { reply, .. } => {
                    reply.send(None);
                }
                HostEvent::Blob { reply, .. } => {
                    reply.send(Err("Sprachaufnahmen kann diese Version noch nicht annehmen.".into()));
                }
                HostEvent::Voice { .. } => {}
            }
        }
    }

    fn poll_client(&mut self) {
        let Side::Client(c) = &mut self.side else { return };
        let mut changed = false;
        while let Some(ev) = c.client.try_event() {
            match ev {
                ClientEvent::Status(s) => {
                    match &s {
                        Status::Online { pid } => c.me = pid.clone(),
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
                    Some("event") => {
                        if let Ok(e) = serde_json::from_value::<Event>(msg["ev"].take()) {
                            self.notes.push(Note::Event(e.kind));
                        }
                    }
                    _ => {}
                },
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

fn send_events(h: &HostSide, events: Vec<Event>, notes: &mut Vec<Note>) {
    for ev in events {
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
        host.stop();
        client.stop();
    }
}
