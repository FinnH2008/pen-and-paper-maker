//! Reiter „Story“ (Spielleitung): Abschnitte, Entscheidungen, Handzettel. Aktionen `story.*`, `handout.show`.
use super::ki::{area, para};
use super::Shell;
use crate::design::{self as widgets, btn};
use crate::session::Session;
use crate::theme::{self, body, bold};
use egui::{RichText, Ui};
use pnp_core::util::uid;
use pnp_core::{Choice, Node};
use serde_json::{json, Value};

const KINDS: [(&str, &str); 5] = [("scene", "Szene"), ("choice", "Wahl"), ("fight", "Kampf"), ("secret", "Geheimnis"), ("end", "Ende")];

#[derive(Default)]
pub struct Story {
    /// bearbeiteter Abschnitt (Arbeitskopie bis „Speichern“)
    edit: Option<Node>,
    /// (id, Titel, Text) des bearbeiteten Handzettels
    handout: Option<(String, String, String)>,
    sure: Option<String>,
    /// Die KI soll eine Karte bauen (der Tisch wechselt in den KI-Reiter).
    pub wish: Option<String>,
}

fn nodes_in_order(s: &Session) -> Vec<&Node> {
    let mut list: Vec<&Node> = s.state.story.nodes.values().collect();
    list.sort_by(|a, b| a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x)));
    list
}

/// Zweiter Klick bestätigt.
fn delete(ui: &mut Ui, shell: &mut Shell, sure: &mut Option<String>, id: &str) -> bool {
    let armed = sure.as_deref() == Some(id);
    let b = if armed { btn("Wirklich löschen").danger() } else { btn("Löschen").ghost() };
    if !b.small().show(ui, &mut shell.art).clicked() {
        return false;
    }
    *sure = (!armed).then(|| id.to_string());
    armed
}

impl Story {
    /// `view` = die Szene, die gerade zu sehen ist; Aktionen (`{"type": …}`) landen in `out`.
    pub fn ui(&mut self, ui: &mut Ui, shell: &mut Shell, s: &Session, view: &str, out: &mut Vec<Value>) {
        if !s.is_gm() {
            widgets::hint(ui, "Die Story führt die Spielleitung.");
            return;
        }
        egui::ScrollArea::vertical().id_salt("story").auto_shrink(false).show(ui, |ui| {
            egui::Frame::new().inner_margin(8).show(ui, |ui| {
                ui.set_width(ui.available_width());
                if self.edit.is_some() {
                    self.editor(ui, shell, s, view, out);
                } else {
                    self.current(ui, shell, s, out);
                    self.list(ui, shell, s, out);
                    self.handouts(ui, shell, s, out);
                }
            });
        });
    }

    fn current(&mut self, ui: &mut Ui, shell: &mut Shell, s: &Session, out: &mut Vec<Value>) {
        let story = &s.state.story;
        let Some(node) = story.nodes.get(&story.current) else { return };
        widgets::section(ui, "Hier steht die Gruppe");
        widgets::card(ui, "jetzt", theme::BRASS_HI, true, |ui| {
            ui.label(RichText::new(&node.title).font(bold(16.0)).color(theme::INK));
            para(ui, &node.text, theme::INK);
            if !node.gm.is_empty() {
                para(ui, &format!("Geheim: {}", node.gm), theme::TEAL);
            }
            let mut shown = story.shown;
            if widgets::toggle(ui, &mut shown, "Den Spielern zeigen") {
                out.push(json!({ "type": "story.show", "on": shown }));
            }
            for c in &node.choices {
                let votes = story.votes.values().filter(|v| **v == c.id).count();
                let tally = if votes > 0 { format!("  ({votes} Stimmen)") } else { String::new() };
                let target = story.nodes.get(&c.to).map_or("–", |n| n.title.as_str());
                para(ui, &format!("{}{tally} → {target}", c.text), theme::BRASS_HI);
                ui.horizontal(|ui| {
                    let label = c.check.as_ref().map_or("Wählen".to_string(), |k| format!("Würfeln ({} gegen {})", k.formula, k.dc));
                    if btn(&label).small().show(ui, &mut shell.art).clicked() {
                        out.push(json!({ "type": "story.choose", "choice": c.id }));
                    }
                    if c.check.is_some() {
                        for (label, outcome) in [("Geschafft", "ok"), ("Misslungen", "fail")] {
                            if btn(label).small().ghost().show(ui, &mut shell.art).clicked() {
                                out.push(json!({ "type": "story.choose", "choice": c.id, "outcome": outcome }));
                            }
                        }
                    }
                });
            }
        });
    }

    fn list(&mut self, ui: &mut Ui, shell: &mut Shell, s: &Session, out: &mut Vec<Value>) {
        widgets::section(ui, "Abschnitte");
        if s.state.story.nodes.is_empty() {
            widgets::hint(ui, "Noch keine Story. Leg selbst Abschnitte an oder lass dir im Reiter „KI“ ein Abenteuer schreiben.");
        }
        for n in nodes_in_order(s) {
            let here = s.state.story.current == n.id;
            widgets::card(ui, &n.id, theme::BRASS, here, |ui| {
                let kind = KINDS.iter().find(|k| k.0 == n.kind).map_or("Szene", |k| k.1);
                let seen = if n.seen { " · gespielt" } else { "" };
                let start = if s.state.story.start == n.id { " · Anfang" } else { "" };
                ui.label(RichText::new(&n.title).font(bold(15.0)).color(theme::INK));
                ui.label(RichText::new(format!("{kind}{start}{seen}")).font(body(12.5)).color(theme::INK_2));
                ui.horizontal_wrapped(|ui| {
                    if !here && btn("Hierher").small().primary().show(ui, &mut shell.art).clicked() {
                        out.push(json!({ "type": "story.goto", "id": n.id }));
                    }
                    if btn("Bearbeiten").small().show(ui, &mut shell.art).clicked() {
                        self.edit = Some(n.clone());
                    }
                    if let Some(place) = n.extra.get("place").and_then(Value::as_str) {
                        if btn("Karte bauen").icon("treasure-map").small().tip(place).show(ui, &mut shell.art).clicked() {
                            self.wish = Some(format!("{}: {place}", n.title));
                        }
                    }
                    if delete(ui, shell, &mut self.sure, &n.id) {
                        out.push(json!({ "type": "del", "path": ["story", "nodes", n.id] }));
                    }
                });
            });
        }
        if btn("Neuer Abschnitt").icon("open-book").wide().show(ui, &mut shell.art).clicked() {
            let below = s.state.story.nodes.values().fold(-180.0f64, |m, n| m.max(n.y)) + 180.0;
            self.edit = Some(Node { id: uid("n", 8), title: String::new(), y: below, ..Node::default() });
        }
    }

    fn editor(&mut self, ui: &mut Ui, shell: &mut Shell, s: &Session, view: &str, out: &mut Vec<Value>) {
        let Some(node) = &mut self.edit else { return };
        widgets::section(ui, "Abschnitt");
        widgets::field(ui, widgets::input(&mut node.title, "Titel").char_limit(200));
        ui.horizontal_wrapped(|ui| {
            for (key, name) in KINDS {
                if btn(name).small().on(node.kind == key).show(ui, &mut shell.art).clicked() {
                    node.kind = key.into();
                }
            }
        });
        widgets::label(ui, "Text zum Vorlesen (sehen die Spieler)");
        area(ui, &mut node.text, "Vor euch liegt …", 4);
        widgets::label(ui, "Nur für dich");
        area(ui, &mut node.gm, "Was wirklich dahintersteckt", 3);
        widgets::label(ui, "Karte dazu");
        ui.horizontal_wrapped(|ui| {
            let name = s.state.scenes.get(&node.scene).map_or("keine", |sc| sc.name.as_str());
            widgets::combo(ui, "kartenwahl", 210.0, name, |ui| {
                ui.selectable_value(&mut node.scene, String::new(), "keine");
                for (id, sc) in &s.state.scenes {
                    ui.selectable_value(&mut node.scene, id.clone(), &sc.name);
                }
            });
            if node.scene != view && s.state.scenes.contains_key(view) && btn("Angezeigte nehmen").small().ghost().show(ui, &mut shell.art).clicked() {
                node.scene = view.to_string();
            }
        });
        widgets::label(ui, "Stimmung");
        let amb = pnp_audio::AMBIENCES.iter().find(|a| a.id == node.amb).map_or("keine", |a| a.name);
        widgets::combo(ui, "stimmung", 210.0, amb, |ui| {
            ui.selectable_value(&mut node.amb, String::new(), "keine");
            for a in pnp_audio::AMBIENCES {
                ui.selectable_value(&mut node.amb, a.id.to_string(), a.name);
            }
        });
        widgets::section(ui, "Entscheidungen");
        let own = node.id.clone();
        let targets: Vec<(String, String)> = nodes_in_order(s).iter().filter(|n| n.id != own).map(|n| (n.id.clone(), n.title.clone())).collect();
        let target = |ui: &mut Ui, id: &str, value: &mut String| {
            let name = targets.iter().find(|t| t.0 == *value).map_or("bleibt hier", |t| t.1.as_str());
            widgets::combo(ui, id, 210.0, name, |ui| {
                ui.selectable_value(value, String::new(), "bleibt hier");
                for (id, title) in &targets {
                    ui.selectable_value(value, id.clone(), title);
                }
            });
        };
        let mut gone = None;
        for (i, c) in node.choices.iter_mut().enumerate() {
            widgets::card(ui, &c.id, theme::TEAL, false, |ui| {
                widgets::field(ui, widgets::input(&mut c.text, "Was kann die Gruppe tun?").char_limit(500));
                widgets::label(ui, "Führt zu");
                target(ui, &format!("ziel{i}"), &mut c.to);
                let mut check = c.check.is_some();
                if widgets::toggle(ui, &mut check, "Mit Probe") {
                    c.check = check.then(|| pnp_core::state::Check { formula: "1d20".into(), dc: 12.0, fail: String::new() });
                }
                if let Some(k) = &mut c.check {
                    ui.horizontal(|ui| {
                        ui.add(egui::TextEdit::singleline(&mut k.formula).desired_width(120.0));
                        para(ui, "gegen", theme::INK_2);
                        ui.add(egui::DragValue::new(&mut k.dc).range(1.0..=60.0));
                    });
                    widgets::label(ui, "Bei Misserfolg");
                    target(ui, &format!("fehl{i}"), &mut k.fail);
                }
                if btn("Entfernen").small().ghost().show(ui, &mut shell.art).clicked() {
                    gone = Some(i);
                }
            });
        }
        if let Some(i) = gone {
            node.choices.remove(i);
        }
        if node.choices.len() < 12 && btn("Neue Entscheidung").small().show(ui, &mut shell.art).clicked() {
            node.choices.push(Choice { id: uid("o", 8), ..Choice::default() });
        }
        widgets::divider(ui);
        let mut done = false;
        ui.horizontal(|ui| {
            if btn("Speichern").icon("check-mark").primary().show(ui, &mut shell.art).clicked() {
                if node.title.trim().is_empty() {
                    node.title = "Neuer Abschnitt".into();
                }
                out.push(json!({ "type": "set", "path": ["story", "nodes", node.id], "value": node }));
                if !s.state.story.nodes.contains_key(&s.state.story.start) {
                    out.push(json!({ "type": "set", "path": ["story", "start"], "value": node.id }));
                }
                done = true;
            }
            if btn("Zurück").ghost().show(ui, &mut shell.art).clicked() {
                done = true;
            }
        });
        if done {
            self.edit = None;
        }
    }

    fn handouts(&mut self, ui: &mut Ui, shell: &mut Shell, s: &Session, out: &mut Vec<Value>) {
        widgets::section(ui, "Handzettel");
        let mut list: Vec<_> = s.state.handouts.values().collect();
        list.sort_by(|a, b| a.n.total_cmp(&b.n));
        for h in list {
            widgets::card(ui, &h.id, theme::BRASS, false, |ui| {
                ui.label(RichText::new(&h.title).font(bold(15.0)).color(theme::INK));
                ui.horizontal_wrapped(|ui| {
                    let given = h.to.as_ref().is_some_and(|t| *t != pnp_core::Audience::None);
                    let (label, to) = if given { ("Zurücknehmen", "none") } else { ("An alle geben", "all") };
                    if btn(label).small().primary().show(ui, &mut shell.art).clicked() {
                        out.push(json!({ "type": "handout.show", "id": h.id, "to": to }));
                    }
                    if btn("Bearbeiten").small().show(ui, &mut shell.art).clicked() {
                        self.handout = Some((h.id.clone(), h.title.clone(), h.text.clone()));
                    }
                    if delete(ui, shell, &mut self.sure, &h.id) {
                        out.push(json!({ "type": "del", "path": ["handouts", h.id] }));
                    }
                });
            });
        }
        if let Some((id, title, text)) = &mut self.handout {
            widgets::field(ui, widgets::input(title, "Überschrift").char_limit(200));
            area(ui, text, "Was auf dem Zettel steht", 5);
            let mut done = false;
            ui.horizontal(|ui| {
                if btn("Speichern").small().primary().show(ui, &mut shell.art).clicked() {
                    let old = s.state.handouts.get(id.as_str());
                    let n = old.map_or_else(|| s.state.handouts.values().fold(0.0f64, |m, h| m.max(h.n)) + 1.0, |h| h.n);
                    let to = old.and_then(|h| h.to.clone()).unwrap_or_default();
                    out.push(json!({ "type": "set", "path": ["handouts", id], "value": { "id": id, "title": title, "text": text, "to": to, "n": n } }));
                    done = true;
                }
                if btn("Abbrechen").small().ghost().show(ui, &mut shell.art).clicked() {
                    done = true;
                }
            });
            if done {
                self.handout = None;
            }
        } else if btn("Neuer Handzettel").small().show(ui, &mut shell.art).clicked() {
            self.handout = Some((uid("h", 8), String::new(), String::new()));
        }
    }
}
