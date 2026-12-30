//! Fenster, die aus dem Rechtsklick-Menü der Karte heraus aufgehen: Kiste, kleine Eingaben, Bild.
use super::bild::{Bild, Outcome};
use super::kiste::Kiste;
use super::Shell;
use crate::design::{self as widgets, btn};
use crate::map::Request;
use crate::session::Session;
use pnp_core::util::uid;
use serde_json::{json, Value};

#[derive(Default)]
pub struct Dialoge {
    chest: Option<Kiste>,
    ask: Option<(Request, String)>,
    picture: Option<(String, String, Bild)>,
}

/// Überschrift, Hinweis im Feld, Knopf.
fn words(r: &Request) -> (String, &'static str, &'static str) {
    match r {
        Request::Rename { .. } => ("Umbenennen".into(), "Neuer Name", "Umbenennen"),
        Request::Info { .. } => ("Notiz".into(), "Was man hier erfährt", "Anheften"),
        Request::Whisper { name, .. } => (format!("An {name}"), "Nur für diese Person", "Flüstern"),
        Request::SayAs { name, .. } => (name.clone(), "Was sagt die Figur?", "Sagen"),
        Request::Text { .. } => ("Auf die Karte schreiben".into(), "Text", "Schreiben"),
        Request::NewFigure { monster, .. } => (if *monster { "Neues Monster".into() } else { "Neue Nebenfigur".into() }, "Name", "Erschaffen"),
        _ => (String::new(), "", "Ok"),
    }
}

/// Die Aktionen zu einer beantworteten Eingabe.
fn actions(r: &Request, text: &str, color: &str) -> Vec<Value> {
    let text = text.trim();
    let token = |scene: &str, id: &str, value: Value| json!({ "type": "merge", "path": ["scenes", scene, "tokens", id], "value": value });
    match r {
        Request::Rename { scene, id, .. } if !text.is_empty() => vec![token(scene, id, json!({ "name": text }))],
        Request::Info { scene, id, .. } => vec![token(scene, id, json!({ "info": text }))],
        Request::Whisper { pid, .. } if !text.is_empty() => vec![json!({ "type": "chat", "text": text, "to": { pid.as_str(): true } })],
        Request::SayAs { char, .. } if !text.is_empty() => vec![json!({ "type": "chat", "text": text, "as": char })],
        Request::Text { scene, x, y } if !text.is_empty() => vec![json!({ "type": "draw.add", "scene": scene, "draw": { "kind": "text", "pts": [x, y], "color": color, "width": 6, "text": text } })],
        Request::NewFigure { scene, x, y, monster } if !text.is_empty() => {
            let (cid, tid) = (uid("c", 10), uid("t", 10));
            let (kind, art, color) = if *monster { ("monster", "gi:wolf-head", "#c2452d") } else { ("npc", "gi:hood", "#c9a227") };
            vec![
                json!({ "type": "char.create", "char": { "id": cid, "name": text, "kind": kind, "art": art, "color": color } }),
                json!({ "type": "set", "path": ["scenes", scene, "tokens", tid], "value": { "id": tid, "layer": "token", "name": text, "art": art, "color": color, "char": cid, "x": x, "y": y } }),
            ]
        }
        _ => Vec::new(),
    }
}

impl Dialoge {
    pub fn open(&mut self, request: Request) {
        match request {
            Request::Chest { scene, id } => self.chest = Some(Kiste::new(&scene, &id)),
            Request::Picture { scene, id } => self.picture = Some((scene, id, Bild::new())),
            Request::Terrain(_) | Request::Draw | Request::Talk { .. } | Request::Trade { .. } | Request::Shop { .. } => {}
            other => {
                let start = match &other {
                    Request::Rename { name, .. } => name.clone(),
                    Request::Info { info, .. } => info.clone(),
                    _ => String::new(),
                };
                self.ask = Some((other, start));
            }
        }
    }

    pub fn busy(&self) -> bool {
        self.chest.is_some() || self.ask.is_some() || self.picture.is_some()
    }

    pub fn show(&mut self, ctx: &egui::Context, shell: &mut Shell, s: &Session, out: &mut Vec<Value>) {
        // eine eben hingestellte Kiste ist erst im nächsten Bild im Stand
        if let Some(mut k) = self.chest.take() {
            let there = s.state.scenes.get(&k.scene).is_some_and(|sc| sc.tokens.get(&k.id).is_some_and(|t| t.loot.is_some()));
            let pending = out.iter().any(|a| a.to_string().contains(&k.id));
            if pending || there && k.show(ctx, shell, s, out) {
                self.chest = Some(k);
            }
        }
        if let Some((r, mut text)) = self.ask.take() {
            let (title, hint, ok) = words(&r);
            let (mut done, mut cancel) = (false, false);
            let open = widgets::window(ctx, "eingabe", 360.0, &title, |ui| {
                let field = widgets::field(ui, widgets::input(&mut text, hint).char_limit(500));
                done = field.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
                if !done && !field.has_focus() && ui.memory(|m| m.focused().is_none()) {
                    field.request_focus();
                }
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    done |= btn(ok).primary().show(ui, &mut shell.art).clicked();
                    cancel = btn("Abbrechen").show(ui, &mut shell.art).clicked();
                });
            });
            if done {
                out.extend(actions(&r, &text, &shell.prefs.color));
            } else if open && !cancel {
                self.ask = Some((r, text));
            }
        }
        if let Some((scene, id, mut editor)) = self.picture.take() {
            match editor.show(ctx, shell) {
                Outcome::Open => self.picture = Some((scene, id, editor)),
                Outcome::Closed => {}
                Outcome::Done(art) => {
                    let mut list = vec![json!({ "type": "merge", "path": ["scenes", scene, "tokens", id], "value": { "art": art } })];
                    // Figuren behalten das Bild auch auf anderen Karten
                    let cid = s.state.scenes.get(&scene).and_then(|sc| sc.tokens.get(&id)).map(|t| t.char.as_str());
                    if let Some(cid) = cid.filter(|c| s.state.chars.contains_key(*c)) {
                        list.push(json!({ "type": "char.set", "id": cid, "path": ["art"], "value": art }));
                    }
                    out.push(json!({ "type": "batch", "actions": list }));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pnp_core::{apply_json, Actor, Env};

    #[test]
    fn eingaben_werden_zu_gueltigen_aktionen() {
        let mut s = pnp_core::data::demo_campaign();
        let scene = s.scene.clone();
        let token = s.scenes[&scene].tokens.keys().next().unwrap().clone();
        let cid = s.chars.keys().next().unwrap().clone();
        s.players.insert("p1".into(), pnp_core::Player { id: "p1".into(), ..Default::default() });
        let requests = [
            Request::Rename { scene: scene.clone(), id: token.clone(), name: String::new() },
            Request::Info { scene: scene.clone(), id: token, info: String::new() },
            Request::Whisper { pid: "p1".into(), name: "A".into() },
            Request::SayAs { char: cid, name: "B".into() },
            Request::Text { scene: scene.clone(), x: 2.0, y: 2.0 },
            Request::NewFigure { scene, x: 2.5, y: 2.5, monster: true },
        ];
        for r in requests {
            let list = actions(&r, " Grimm ", "#ffffff");
            assert!(!list.is_empty(), "{r:?}");
            for a in list {
                apply_json(&mut s, &a, &Actor::Gm, &mut Env::new()).unwrap_or_else(|e| panic!("{a}: {e}"));
            }
        }
        assert!(s.chars.values().any(|c| c.name == "Grimm" && c.kind == "monster"));
    }
}
