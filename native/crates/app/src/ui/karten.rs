//! Vorbereiten → Karten: neue Karte, alle Szenen der Kampagne und die Einstellungen der angeschauten.
use super::tabletop::{scene_settings, Draft};
use super::Shell;
use crate::design::{self as widgets, btn};
use crate::session::Session;
use crate::theme::{self, body, bold};
use egui::Ui;
use serde_json::{json, Value};

/// Was der Tisch nach dem Zeichnen tun soll.
pub enum Wish {
    NewMap,
    Look(String),
}

#[derive(Default)]
pub struct Karten {
    name: Draft,
}

impl Karten {
    pub fn ui(&mut self, ui: &mut Ui, shell: &mut Shell, s: &Session, view: &str, out: &mut Vec<Value>) -> Option<Wish> {
        let mut wish = None;
        egui::ScrollArea::vertical().id_salt("karten").auto_shrink(false).show(ui, |ui| {
            egui::Frame::new().inner_margin(8).show(ui, |ui| {
                ui.set_width(ui.available_width());
                if btn("Neue Karte").icon("treasure-map").primary().wide().show(ui, &mut shell.art).clicked() {
                    wish = Some(Wish::NewMap);
                }
                ui.add_space(8.0);
                widgets::section(ui, "Szenen");
                for (id, sc) in &s.state.scenes {
                    let group = *id == s.state.scene;
                    widgets::card(ui, id, if group { theme::MOSS } else { theme::BRASS }, id == view, |ui| {
                        ui.horizontal(|ui| {
                            ui.vertical(|ui| {
                                ui.set_width((ui.available_width() - 130.0).max(80.0));
                                ui.add(egui::Label::new(egui::RichText::new(&sc.name).font(bold(15.5)).color(theme::INK)).truncate());
                                let note = format!("{} × {}{}", sc.w, sc.h, if group { " · hier ist die Gruppe" } else { "" });
                                ui.label(egui::RichText::new(note).font(body(12.5)).color(theme::INK_2));
                            });
                            if id != view && btn("Ansehen").small().show(ui, &mut shell.art).clicked() {
                                wish = Some(Wish::Look(id.clone()));
                            }
                            if !group && btn("").icon("eyeball").small().tip("Für alle zeigen").show(ui, &mut shell.art).clicked() {
                                out.push(json!({ "type": "scene.activate", "id": id }));
                                wish = Some(Wish::Look(id.clone()));
                            }
                        });
                    });
                }
                if let Some(sc) = s.state.scenes.get(view) {
                    ui.add_space(8.0);
                    widgets::divider(ui);
                    widgets::section(ui, "Angeschaute Szene");
                    scene_settings(&mut self.name, ui, sc, out);
                }
            });
        });
        wish
    }
}
