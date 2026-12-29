//! Figuren: übernehmen, anlegen und auf die Karte stellen. (Bögen folgen in Etappe 3.)
use super::Shell;
use crate::session::Session;
use crate::theme::{self, body, bold, head};
use crate::widgets::{self, btn};
use egui::{vec2, Ui};
use pnp_core::Char;
use serde_json::{json, Value};

pub const PORTRAITS: [&str; 24] = [
    "visored-helm", "wizard-face", "cowled", "elf-helmet", "dwarf-face", "witch-face", "ninja-head", "monk-face", "pirate-captain", "barbarian", "bowman", "cultist",
    "goblin-head", "orc-head", "skull-crossed-bones", "dragon-head", "wolf-head", "spider-face", "ghost", "troll", "hood", "robe", "mounted-knight", "person",
];

#[derive(Default)]
pub struct Figures {
    open: bool,
    name: String,
    art: usize,
    color: String,
    kind: usize,
    delete: Option<String>,
}

const KINDS: [(&str, &str); 3] = [("pc", "Held"), ("npc", "Nebenfigur"), ("monster", "Monster")];

impl Figures {
    pub fn ui(&mut self, ui: &mut Ui, shell: &mut Shell, s: &Session, out: &mut Vec<Value>) {
        egui::ScrollArea::vertical().id_salt("figuren").auto_shrink(false).show(ui, |ui| {
            egui::Frame::new().inner_margin(10).show(ui, |ui| {
                ui.set_width(ui.available_width());
                self.list(ui, shell, s, out);
                ui.add_space(8.0);
                if s.is_gm() || s.state.settings.create_chars {
                    if btn("Neue Figur").icon("meeple").on(self.open).show(ui, &mut shell.art).clicked() {
                        self.open = !self.open;
                        if self.color.is_empty() {
                            self.color = pnp_core::util::COLORS[4].into();
                        }
                    }
                    if self.open {
                        self.form(ui, shell, s, out);
                    }
                } else {
                    widgets::hint(ui, "Neue Figuren legt hier nur die Spielleitung an.");
                }
            });
        });
    }

    fn list(&mut self, ui: &mut Ui, shell: &mut Shell, s: &Session, out: &mut Vec<Value>) {
        let gm = s.is_gm();
        let me = s.me();
        let scene = s.state.scenes.get(&s.state.scene);
        let mut chars: Vec<&Char> = s.state.chars.values().collect();
        chars.sort_by_key(|c| (c.owners.get(me) != Some(&true), c.kind != "pc", c.name.to_lowercase()));
        if chars.is_empty() {
            widgets::hint(ui, "Noch keine Figuren. Leg die erste an.");
        }
        for c in chars {
            let mine = c.owners.get(me) == Some(&true);
            let free = c.kind == "pc" && !c.owners.values().any(|v| *v);
            let placed = scene.is_some_and(|sc| sc.tokens.values().any(|t| t.char == c.id));
            let fill = if mine { egui::Color32::from_rgb(0x2b, 0x25, 0x18) } else { egui::Color32::from_rgb(0x1e, 0x24, 0x22) };
            egui::Frame::new().fill(fill).stroke((1.0, if mine { theme::BRASS } else { theme::LINE })).corner_radius(3).inner_margin(8).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(42.0, 42.0), egui::Sense::hover());
                    shell.art.face(ui.painter(), &c.art, &c.color, &c.name, rect);
                    ui.vertical(|ui| {
                        ui.spacing_mut().item_spacing.y = 0.0;
                        ui.add(egui::Label::new(egui::RichText::new(&c.name).font(head(18.0)).color(theme::INK)).truncate());
                        let kind = KINDS.iter().find(|k| k.0 == c.kind).map_or("Figur", |k| k.1);
                        let owners: Vec<&str> = c.owners.iter().filter(|o| *o.1).filter_map(|o| s.state.players.get(o.0).map(|p| p.name.as_str())).collect();
                        let who = if mine {
                            "deine Figur".to_string()
                        } else if !owners.is_empty() {
                            format!("gespielt von {}", owners.join(", "))
                        } else if free {
                            "noch frei".to_string()
                        } else {
                            String::new()
                        };
                        let text = [kind.to_string(), who].into_iter().filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" · ");
                        ui.label(egui::RichText::new(text).font(body(13.0)).color(theme::INK_2));
                        if let Some((cur, max)) = crate::map::health(&s.state, &c.id) {
                            ui.label(egui::RichText::new(format!("{} / {} LP", super::chat::num(cur), super::chat::num(max))).font(bold(12.5)).color(theme::MOSS));
                        }
                    });
                });
                ui.horizontal_wrapped(|ui| {
                    if !gm && free && btn("Übernehmen").small().primary().show(ui, &mut shell.art).clicked() {
                        out.push(json!({ "type": "char.claim", "id": c.id }));
                    }
                    if (gm || mine) && !placed && btn("Auf die Karte").icon("meeple").small().show(ui, &mut shell.art).clicked() {
                        out.push(json!({ "type": "token.place", "char": c.id }));
                    }
                    if (gm || mine) && placed {
                        ui.label(egui::RichText::new("steht auf der Karte").font(body(13.0)).color(theme::TEAL));
                    }
                    if mine && btn("Freigeben").small().ghost().show(ui, &mut shell.art).clicked() {
                        out.push(json!({ "type": "char.release", "id": c.id }));
                    }
                    if gm {
                        let sure = self.delete.as_deref() == Some(c.id.as_str());
                        let b = if sure { btn("Wirklich löschen").danger() } else { btn("").icon("trash-can").ghost().tip("Figur löschen") };
                        if b.small().show(ui, &mut shell.art).clicked() {
                            if sure {
                                out.push(json!({ "type": "del", "path": ["chars", c.id] }));
                                self.delete = None;
                            } else {
                                self.delete = Some(c.id.clone());
                            }
                        }
                    }
                });
            });
        }
    }

    fn form(&mut self, ui: &mut Ui, shell: &mut Shell, s: &Session, out: &mut Vec<Value>) {
        widgets::label(ui, "Name");
        ui.add(widgets::input(&mut self.name, "Wie heißt die Figur?").char_limit(80));
        widgets::label(ui, "Bild");
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
            for (i, a) in PORTRAITS.iter().enumerate() {
                let (rect, resp) = ui.allocate_exact_size(vec2(42.0, 42.0), egui::Sense::click());
                let on = self.art == i;
                let line = if on { theme::BRASS_HI } else if resp.hovered() { theme::BRASS } else { theme::LINE };
                ui.painter().rect(rect, 4, if on { egui::Color32::from_rgb(0x3a, 0x2f, 0x18) } else { theme::FIELD }, egui::Stroke::new(1.0, line), egui::StrokeKind::Inside);
                shell.art.paint(ui.painter(), a, rect.shrink(7.0), if on { theme::BRASS_HI } else { theme::INK });
                if resp.clicked() {
                    self.art = i;
                }
            }
        });
        widgets::label(ui, "Farbe");
        widgets::swatches(ui, &mut self.color, &pnp_core::util::COLORS);
        if s.is_gm() {
            widgets::label(ui, "Art");
            widgets::segmented(ui, &mut self.kind, &[(0, KINDS[0].1), (1, KINDS[1].1), (2, KINDS[2].1)]);
        }
        ui.add_space(4.0);
        if btn("Figur anlegen").icon("check-mark").primary().show(ui, &mut shell.art).clicked() {
            if self.name.trim().is_empty() {
                shell.toasts.error("Gib der Figur einen Namen.");
                return;
            }
            let mut c = json!({ "name": self.name.trim(), "art": format!("gi:{}", PORTRAITS[self.art]), "color": self.color });
            if s.is_gm() {
                c["kind"] = KINDS[self.kind].0.into();
            }
            out.push(json!({ "type": "char.create", "char": c }));
            self.name.clear();
            self.open = false;
        }
    }
}
