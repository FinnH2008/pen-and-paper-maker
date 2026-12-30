//! Zufallstabellen der Spielleitung: mitgelieferte Vorlagen und eigene würfeln (`table.roll`), anlegen und anpassen
//! (`set`/`del` unter `tables.…`). Eine eigene Tabelle mit der id einer Vorlage ersetzt diese.
use super::ki::{area, para};
use super::Shell;
use crate::design::{self as widgets, btn};
use crate::session::Session;
use crate::theme::{self, body, bold};
use egui::{RichText, Ui};
use pnp_core::data::tables as builtin;
use pnp_core::tables::parse_entries;
use pnp_core::util::uid;
use pnp_core::{LogEntry, Table};
use serde_json::{json, Value};

const OWN: &str = "Eigene";
const ALL: &str = "Alle";

#[derive(Default)]
pub struct Tafeln {
    search: String,
    group: String,
    /// Ergebnis auch den Spielern zeigen
    open_roll: bool,
    /// aufgeklappte Tabelle
    shown: String,
    edit: Option<Table>,
    sure: Option<String>,
}

fn is_builtin(id: &str) -> bool {
    builtin().iter().any(|t| t.id == id)
}

/// Gefiltert nach Gruppe und Suchwort (Name, Gruppe oder Eintrag); eigene zuerst.
fn matching<'a>(all: impl Iterator<Item = &'a Table>, own: impl Fn(&str) -> bool, group: &str, search: &str) -> Vec<&'a Table> {
    let needle = search.trim().to_lowercase();
    let has = |t: &str| t.to_lowercase().contains(&needle);
    all.filter(|t| match group {
        "" | ALL => true,
        OWN => own(&t.id),
        g => t.group == g,
    })
    .filter(|t| needle.is_empty() || has(&t.name) || has(&t.group) || has(&t.entries))
    .collect()
}

impl Tafeln {
    pub fn ui(&mut self, ui: &mut Ui, shell: &mut Shell, s: &Session, out: &mut Vec<Value>) {
        if !s.is_gm() {
            widgets::hint(ui, "Die Zufallstabellen gehören der Spielleitung.");
            return;
        }
        egui::ScrollArea::vertical().id_salt("tafeln").auto_shrink(false).show(ui, |ui| {
            egui::Frame::new().inner_margin(8).show(ui, |ui| {
                ui.set_width(ui.available_width());
                if self.edit.is_some() {
                    self.editor(ui, shell, out);
                } else {
                    self.results(ui, shell, s, out);
                    self.list(ui, shell, s, out);
                }
            });
        });
    }

    fn results(&mut self, ui: &mut Ui, shell: &mut Shell, s: &Session, out: &mut Vec<Value>) {
        let mut rolls: Vec<&LogEntry> = s.state.log.values().filter(|e| e.kind == "table").collect();
        rolls.sort_by_key(|e| std::cmp::Reverse(e.n));
        let Some(last) = rolls.first() else { return };
        widgets::section(ui, "Gewürfelt");
        let t = widgets::appear(ui.ctx(), egui::Id::unique(("wurf-tabelle", last.n)), 0.35);
        widgets::card(ui, "zuletzt", theme::BRASS_HI, true, |ui| {
            ui.multiply_opacity(t);
            ui.label(RichText::new(&last.name).font(bold(13.0)).color(theme::BRASS_HI));
            ui.add(egui::Label::new(RichText::new(&last.text).font(body(17.0)).color(theme::INK)).wrap());
            ui.horizontal(|ui| {
                if btn("Der Gruppe vorlesen").small().primary().show(ui, &mut shell.art).clicked() {
                    out.push(json!({ "type": "chat", "text": last.text }));
                }
                if btn("Kopieren").small().ghost().show(ui, &mut shell.art).clicked() {
                    ui.ctx().copy_text(last.text.clone());
                    shell.toasts.info("Kopiert.");
                }
            });
        });
        for e in rolls.iter().skip(1).take(3) {
            para(ui, &format!("{}: {}", e.name, e.text), theme::INK_2);
        }
    }

    fn list(&mut self, ui: &mut Ui, shell: &mut Shell, s: &Session, out: &mut Vec<Value>) {
        widgets::section(ui, "Tabellen");
        widgets::field(ui, widgets::input(&mut self.search, "Suchen: Gerücht, Name, Wetter …").char_limit(60));
        // eigene zuerst, dahinter die nicht ersetzten Vorlagen
        let all: Vec<&Table> = s.state.tables.values().chain(builtin().iter().filter(|t| !s.state.tables.contains_key(&t.id))).collect();
        let mut groups: Vec<&str> = all.iter().map(|t| t.group.as_str()).filter(|g| !g.is_empty()).collect();
        groups.sort_unstable();
        groups.dedup();
        if self.group.is_empty() {
            self.group = ALL.into();
        }
        ui.horizontal_wrapped(|ui| {
            for g in [ALL, OWN].into_iter().chain(groups) {
                if btn(g).small().on(self.group == g).show(ui, &mut shell.art).clicked() {
                    self.group = g.into();
                }
            }
        });
        widgets::toggle(ui, &mut self.open_roll, "Spieler sehen das Ergebnis");
        if btn("Eigene Tabelle").icon("rolling-dices").small().show(ui, &mut shell.art).clicked() {
            self.edit = Some(Table { id: uid("t", 8), group: OWN.into(), ..Table::default() });
        }
        let own = |id: &str| s.state.tables.contains_key(id);
        let list = matching(all.iter().copied(), own, &self.group, &self.search);
        if list.is_empty() {
            widgets::hint(ui, "Nichts gefunden.");
        }
        for t in list {
            let open = self.shown == t.id;
            widgets::card(ui, &t.id, if own(&t.id) { theme::TEAL } else { theme::BRASS }, open, |ui| {
                ui.horizontal(|ui| {
                    if btn("Würfeln").small().primary().icon("rolling-dices").show(ui, &mut shell.art).clicked() {
                        out.push(json!({ "type": "table.roll", "id": t.id, "hidden": !self.open_roll }));
                    }
                    let title = egui::Label::new(RichText::new(&t.name).font(bold(14.5)).color(theme::INK)).truncate().sense(egui::Sense::click());
                    if ui.add(title).on_hover_text("Einträge ansehen").clicked() {
                        self.shown = if open { String::new() } else { t.id.clone() };
                    }
                });
                if !open {
                    return;
                }
                for e in parse_entries(&t.entries).iter().take(60) {
                    let weight = if e.w > 1 { format!("  ({}×)", e.w) } else { String::new() };
                    para(ui, &format!("• {}{weight}", e.text), theme::INK_2);
                }
                ui.horizontal_wrapped(|ui| {
                    let mine = own(&t.id);
                    if btn(if mine { "Bearbeiten" } else { "Anpassen" }).small().show(ui, &mut shell.art).clicked() {
                        self.edit = Some(t.clone());
                    }
                    if btn("Als Kopie").small().ghost().show(ui, &mut shell.art).clicked() {
                        self.edit = Some(Table { id: uid("t", 8), name: format!("{} (Kopie)", t.name), group: OWN.into(), entries: t.entries.clone() });
                    }
                    if mine {
                        let armed = self.sure.as_deref() == Some(t.id.as_str());
                        let word = if is_builtin(&t.id) { "Vorlage wiederherstellen" } else { "Löschen" };
                        let b = if armed { btn("Wirklich?").danger() } else { btn(word).ghost() };
                        if b.small().show(ui, &mut shell.art).clicked() {
                            if armed {
                                out.push(json!({ "type": "del", "path": ["tables", t.id] }));
                            }
                            self.sure = (!armed).then(|| t.id.clone());
                        }
                    }
                });
            });
        }
    }

    fn editor(&mut self, ui: &mut Ui, shell: &mut Shell, out: &mut Vec<Value>) {
        let Some(t) = &mut self.edit else { return };
        widgets::section(ui, "Tabelle");
        widgets::field(ui, widgets::input(&mut t.name, "Name").char_limit(100));
        widgets::field(ui, widgets::input(&mut t.group, "Gruppe").char_limit(80));
        area(ui, &mut t.entries, "Ein Eintrag je Zeile", 12);
        widgets::hint(ui, "„3x Text“ kommt dreimal so oft · {2d6} würfelt · [rot|blau] wählt aus · {Name einer Tabelle} würfelt dort weiter.");
        let mut done = false;
        ui.horizontal(|ui| {
            let ready = !t.name.trim().is_empty() && !t.entries.trim().is_empty();
            if btn("Speichern").primary().icon("check-mark").enabled(ready).show(ui, &mut shell.art).clicked() {
                out.push(json!({ "type": "set", "path": ["tables", t.id], "value": &*t }));
                self.shown = t.id.clone();
                done = true;
            }
            if btn("Abbrechen").ghost().show(ui, &mut shell.art).clicked() {
                done = true;
            }
        });
        if done {
            self.edit = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suche_und_gruppen() {
        let find = |group: &str, search: &str| matching(builtin().iter(), |_| false, group, search).len();
        assert_eq!(find(ALL, ""), builtin().len());
        assert!(find("Fantasy", "gerücht") >= 1);
        assert!(find("Spielhilfen", "") >= 5);
        assert_eq!(find(OWN, ""), 0);
        assert_eq!(find(ALL, "gibtesnicht"), 0);
    }
}
