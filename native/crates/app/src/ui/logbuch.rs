//! Gemeinsames Logbuch und Aufgaben. Alle schreiben ins Logbuch (`journal.write`), Aufgaben führt die
//! Spielleitung (`set`/`del` unter `quests.…`); Mitspieler sehen nur Freigegebenes.
use super::ki::{area, para};
use super::Shell;
use crate::design::{self as widgets, btn};
use crate::ki::draft;
use crate::session::Session;
use crate::theme::{self, body, bold};
use egui::{Color32, RichText, Ui};
use pnp_core::util::uid;
use pnp_core::{JournalEntry, Quest, Step};
use serde_json::{json, Value};

#[derive(Default, Clone, Copy, PartialEq)]
enum Page {
    #[default]
    Quests,
    Log,
}

/// Eintrag, der gerade geschrieben wird; `id` leer = neu.
#[derive(Default)]
struct Entry {
    id: String,
    title: String,
    text: String,
    share: bool,
}

#[derive(Default)]
pub struct Logbuch {
    page: Page,
    entry: Entry,
    /// Arbeitskopie einer Aufgabe
    quest: Option<Quest>,
    sure: Option<String>,
}

fn delete(ui: &mut Ui, shell: &mut Shell, sure: &mut Option<String>, id: &str) -> bool {
    let armed = sure.as_deref() == Some(id);
    let b = if armed { btn("Wirklich löschen").danger() } else { btn("Löschen").ghost() };
    if !b.small().show(ui, &mut shell.art).clicked() {
        return false;
    }
    *sure = (!armed).then(|| id.to_string());
    armed
}

fn state_look(state: &str) -> (&'static str, Color32) {
    match state {
        "done" => ("Erledigt", theme::TEAL),
        "failed" => ("Gescheitert", theme::EMBER),
        _ => ("Offen", theme::BRASS_HI),
    }
}

/// Offene zuerst, darin die neueste oben.
fn quests(s: &Session) -> Vec<&Quest> {
    let mut list: Vec<&Quest> = s.state.quests.values().collect();
    list.sort_by(|a, b| (a.state != "open").cmp(&(b.state != "open")).then(b.n.total_cmp(&a.n)));
    list
}

fn author<'a>(s: &'a Session, j: &JournalEntry) -> &'a str {
    if j.by.is_empty() {
        "Spielleitung"
    } else {
        s.state.players.get(&j.by).map_or("Jemand", |p| &p.name)
    }
}

fn save(out: &mut Vec<Value>, q: &Quest) {
    out.push(json!({ "type": "set", "path": ["quests", q.id], "value": q }));
}

impl Logbuch {
    pub fn ui(&mut self, ui: &mut Ui, shell: &mut Shell, s: &Session, out: &mut Vec<Value>) {
        egui::ScrollArea::vertical().id_salt("logbuch").auto_shrink(false).show(ui, |ui| {
            egui::Frame::new().inner_margin(8).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.vertical_centered(|ui| widgets::segmented(ui, &mut self.page, &[(Page::Quests, "Aufgaben"), (Page::Log, "Logbuch")]));
                match self.page {
                    Page::Quests if self.quest.is_some() => self.quest_editor(ui, shell, out),
                    Page::Quests => self.quest_list(ui, shell, s, out),
                    Page::Log => self.log(ui, shell, s, out),
                }
            });
        });
    }

    fn quest_list(&mut self, ui: &mut Ui, shell: &mut Shell, s: &Session, out: &mut Vec<Value>) {
        let gm = s.is_gm();
        widgets::section(ui, "Aufgaben");
        if gm && btn("Neue Aufgabe").icon("scroll-unfurled").primary().wide().show(ui, &mut shell.art).clicked() {
            let n = s.state.quests.values().fold(0.0f64, |m, q| m.max(q.n)) + 1.0;
            self.quest = Some(Quest { id: uid("q", 8), n, state: "open".into(), ..Quest::default() });
        }
        let list = quests(s);
        if list.is_empty() {
            widgets::hint(ui, if gm { "Noch keine Aufgabe. Neue bleiben geheim, bis du sie freigibst." } else { "Gerade hat die Gruppe keine Aufgabe." });
        }
        for q in list {
            let (word, color) = state_look(&q.state);
            widgets::card(ui, &q.id, color, false, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(&q.title).font(bold(16.0)).color(theme::INK));
                    ui.label(RichText::new(word).font(body(12.5)).color(color));
                    if gm && !q.shared {
                        ui.label(RichText::new("· geheim").font(body(12.5)).color(theme::INK_2));
                    }
                });
                if !q.text.is_empty() {
                    para(ui, &q.text, theme::INK_2);
                }
                for (i, step) in q.steps.iter().enumerate() {
                    let mark = if step.done { "✔" } else { "○" };
                    let secret = if step.hidden { "  (geheim)" } else { "" };
                    let text = RichText::new(format!("{mark}  {}{secret}", step.text)).font(body(14.0)).color(if step.done || step.hidden { theme::INK_2 } else { theme::INK });
                    let text = if step.done { text.strikethrough() } else { text };
                    let label = egui::Label::new(text).wrap();
                    if gm {
                        if ui.add(label.sense(egui::Sense::click())).on_hover_text("Abhaken").clicked() {
                            let mut next = q.clone();
                            next.steps[i].done = !step.done;
                            save(out, &next);
                        }
                    } else {
                        ui.add(label);
                    }
                }
                if !q.reward.is_empty() {
                    para(ui, &format!("Belohnung: {}", q.reward), theme::BRASS_HI);
                }
                if !gm {
                    return;
                }
                if !q.gm.is_empty() {
                    para(ui, &format!("Geheim: {}", q.gm), theme::TEAL);
                }
                let mut shared = q.shared;
                if widgets::toggle(ui, &mut shared, "Für die Spieler sichtbar") {
                    out.push(json!({ "type": "set", "path": ["quests", q.id, "shared"], "value": shared }));
                }
                let mut state = match q.state.as_str() {
                    "done" => "done",
                    "failed" => "failed",
                    _ => "open",
                };
                if widgets::segmented(ui, &mut state, &[("open", "Offen"), ("done", "Erledigt"), ("failed", "Gescheitert")]) {
                    out.push(json!({ "type": "set", "path": ["quests", q.id, "state"], "value": state }));
                }
                ui.horizontal(|ui| {
                    if btn("Bearbeiten").small().show(ui, &mut shell.art).clicked() {
                        self.quest = Some(q.clone());
                    }
                    if delete(ui, shell, &mut self.sure, &q.id) {
                        out.push(json!({ "type": "del", "path": ["quests", q.id] }));
                    }
                });
            });
        }
    }

    fn quest_editor(&mut self, ui: &mut Ui, shell: &mut Shell, out: &mut Vec<Value>) {
        let Some(q) = &mut self.quest else { return };
        widgets::section(ui, "Aufgabe");
        widgets::field(ui, widgets::input(&mut q.title, "Titel, z. B. „Die verstummte Glocke“").char_limit(200));
        area(ui, &mut q.text, "Worum geht es?", 4);
        widgets::field(ui, widgets::input(&mut q.reward, "Belohnung").char_limit(500));
        widgets::label(ui, "Schritte");
        let mut gone = None;
        for (i, step) in q.steps.iter_mut().enumerate() {
            widgets::field(ui, widgets::input(&mut step.text, "Was ist zu tun?").char_limit(500));
            ui.horizontal(|ui| {
                if btn("Noch geheim").small().on(step.hidden).show(ui, &mut shell.art).clicked() {
                    step.hidden = !step.hidden;
                }
                if btn("").icon("cross-mark").small().ghost().tip("Schritt entfernen").show(ui, &mut shell.art).clicked() {
                    gone = Some(i);
                }
            });
        }
        if let Some(i) = gone {
            q.steps.remove(i);
        }
        if btn("Schritt hinzufügen").small().enabled(q.steps.len() < 40).show(ui, &mut shell.art).clicked() {
            q.steps.push(Step::default());
        }
        area(ui, &mut q.gm, "Geheime Notiz (sieht nur die Spielleitung)", 2);
        widgets::toggle(ui, &mut q.shared, "Für die Spieler sichtbar");
        let mut done = false;
        ui.horizontal(|ui| {
            if btn("Speichern").primary().icon("check-mark").enabled(!q.title.trim().is_empty()).show(ui, &mut shell.art).clicked() {
                q.steps.retain(|s| !s.text.trim().is_empty());
                save(out, q);
                done = true;
            }
            if btn("Abbrechen").ghost().show(ui, &mut shell.art).clicked() {
                done = true;
            }
        });
        if done {
            self.quest = None;
        }
    }

    fn log(&mut self, ui: &mut Ui, shell: &mut Shell, s: &Session, out: &mut Vec<Value>) {
        let gm = s.is_gm();
        let me = if gm { "" } else { s.me() };
        widgets::section(ui, if self.entry.id.is_empty() { "Neuer Eintrag" } else { "Eintrag ändern" });
        let e = &mut self.entry;
        widgets::field(ui, widgets::input(&mut e.title, "Titel").char_limit(120));
        area(ui, &mut e.text, "Was soll nicht vergessen werden?", 4);
        if gm && e.id.is_empty() {
            widgets::toggle(ui, &mut e.share, "Für die Spieler sichtbar");
        } else if !gm {
            widgets::hint(ui, "Das Logbuch liest die ganze Gruppe. Nur für dich: Reiter „Notizen“.");
        }
        let mut reset = false;
        ui.horizontal(|ui| {
            if btn("Eintragen").primary().icon("check-mark").enabled(!e.text.trim().is_empty()).show(ui, &mut shell.art).clicked() {
                if gm && e.id.is_empty() {
                    let title = if e.title.trim().is_empty() { "Notiz" } else { e.title.trim() };
                    out.push(draft::journal_entry(&s.state, title, e.text.trim(), 0, e.share, pnp_core::util::now_ms()));
                } else {
                    let id = (!e.id.is_empty()).then_some(&e.id);
                    out.push(json!({ "type": "journal.write", "id": id, "title": e.title, "text": e.text }));
                }
                reset = true;
            }
            if !e.id.is_empty() && btn("Abbrechen").ghost().show(ui, &mut shell.art).clicked() {
                reset = true;
            }
        });
        if reset {
            self.entry = Entry { share: e.share, ..Entry::default() };
        }
        widgets::divider(ui);
        let mut list: Vec<&JournalEntry> = s.state.journal.values().collect();
        list.sort_by(|a, b| b.n.total_cmp(&a.n));
        if list.is_empty() {
            widgets::hint(ui, "Die ersten Seiten sind noch leer.");
        }
        for j in list {
            widgets::card(ui, &j.id, if j.by.is_empty() { theme::BRASS } else { theme::TEAL }, false, |ui| {
                ui.label(RichText::new(&j.title).font(bold(15.0)).color(theme::INK));
                let secret = if gm && !j.shared { " · geheim" } else { "" };
                ui.label(RichText::new(format!("{}{secret}", author(s, j))).font(body(12.0)).color(theme::INK_2));
                para(ui, &j.text, theme::INK);
                if !gm && (me.is_empty() || j.by != me) {
                    return;
                }
                ui.horizontal_wrapped(|ui| {
                    if gm {
                        let label = if j.shared { "Verbergen" } else { "Zeigen" };
                        if btn(label).small().show(ui, &mut shell.art).clicked() {
                            out.push(json!({ "type": "set", "path": ["journal", j.id, "shared"], "value": !j.shared }));
                        }
                    }
                    if btn("Ändern").small().ghost().show(ui, &mut shell.art).clicked() {
                        self.entry = Entry { id: j.id.clone(), title: j.title.clone(), text: j.text.clone(), share: j.shared };
                    }
                    if delete(ui, shell, &mut self.sure, &j.id) {
                        out.push(json!({ "type": "journal.remove", "id": j.id }));
                    }
                });
            });
        }
    }
}
