//! Reiter „Tisch“: Einladung, Mitspieler und Regeln am Tisch.
use super::Shell;
use crate::session::{Session, Side};
use crate::theme::{self, body, bold};
use crate::design::{self as widgets, btn};
use egui::{vec2, Color32, Ui};
use serde_json::{json, Value};

#[derive(Default)]
pub struct Tabletop {
    kick: Option<String>,
}

impl Tabletop {
    pub fn ui(&mut self, ui: &mut Ui, shell: &mut Shell, s: &Session, out: &mut Vec<Value>) {
        egui::ScrollArea::vertical().id_salt("tisch").auto_shrink(false).show(ui, |ui| {
            egui::Frame::new().inner_margin(8).show(ui, |ui| {
                ui.set_width(ui.available_width());
                if let Side::Host(h) = &s.side {
                    widgets::section(ui, "Einladung");
                    widgets::hint(ui, "Schick sie deinen Spielern. Wer sie hat, kann sich an deinen Tisch setzen.");
                    ui.add_space(4.0);
                    if btn("Einladung kopieren").icon("share").primary().wide().show(ui, &mut shell.art).clicked() {
                        ui.ctx().copy_text(h.ticket.clone());
                        shell.toasts.info("Einladung kopiert.");
                    }
                    if shell.mode == pnp_net::Mode::Loopback {
                        widgets::hint(ui, "Lokaler Testmodus: nur auf diesem Rechner erreichbar.");
                    } else if !h.relay && !h.ticket.is_empty() {
                        widgets::hint(ui, "Keine Verbindung zum Vermittlungsserver: nur im selben Netz erreichbar.");
                    }
                    if !h.password.is_empty() {
                        widgets::hint(ui, "Zusätzlich braucht man das Raumpasswort.");
                    }
                    ui.add_space(8.0);
                    widgets::divider(ui);
                }
                widgets::section(ui, "Mitspieler");
                if s.state.players.is_empty() {
                    widgets::hint(ui, "Noch niemand da außer der Spielleitung.");
                }
                for p in s.state.players.values() {
                    ui.horizontal(|ui| {
                        let (rect, _) = ui.allocate_exact_size(vec2(20.0, 20.0), egui::Sense::hover());
                        let color = if p.online { theme::hex(&p.color) } else { Color32::from_gray(80) };
                        widgets::gem(ui, rect.center(), 6.0, color, if p.online { 0.8 } else { 0.0 });
                        ui.label(egui::RichText::new(&p.name).font(bold(15.5)).color(theme::INK));
                        let chars: Vec<&str> = s.state.chars.values().filter(|c| c.owners.get(&p.id) == Some(&true)).map(|c| c.name.as_str()).collect();
                        let mut note = chars.join(", ");
                        if !p.online {
                            note = "nicht verbunden".into();
                        }
                        ui.label(egui::RichText::new(note).font(body(13.0)).color(theme::INK_2));
                        if s.is_gm() {
                            let sure = self.kick.as_deref() == Some(p.id.as_str());
                            let b = if sure { btn("Wirklich entfernen").danger() } else { btn("").icon("exit-door").ghost().tip("Vom Tisch entfernen") };
                            if b.small().show(ui, &mut shell.art).clicked() {
                                if sure {
                                    out.push(json!({ "type": "player.kick", "id": p.id }));
                                    self.kick = None;
                                } else {
                                    self.kick = Some(p.id.clone());
                                }
                            }
                        }
                    });
                }
                if s.is_gm() {
                    ui.add_space(8.0);
                    widgets::divider(ui);
                    widgets::section(ui, "Regeln am Tisch");
                    let set = &s.state.settings;
                    for (key, on, label) in [
                        ("create_chars", set.create_chars, "Spieler dürfen Figuren anlegen"),
                        ("doors", set.doors, "Spieler dürfen Türen öffnen"),
                        ("locked", set.locked, "Bewegung der Spieler sperren"),
                        ("gm_rolls_hidden", set.gm_rolls_hidden, "Meine Würfe sind standardmäßig verdeckt"),
                    ] {
                        let mut v = on;
                        if widgets::toggle(ui, &mut v, label) {
                            out.push(json!({ "type": "set", "path": ["settings", key], "value": v }));
                        }
                    }
                }
                ui.add_space(8.0);
                widgets::section(ui, "Darstellung");
                if widgets::toggle(ui, &mut shell.prefs.calm, "Weniger Animationen") {
                    widgets::kit(ui.ctx()).set_reduced(shell.prefs.calm);
                    shell.save_prefs();
                }
            });
        });
    }
}
