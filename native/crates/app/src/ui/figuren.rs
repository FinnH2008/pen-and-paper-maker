//! Reiter „Figuren“: übernehmen, anlegen und auf die Karte stellen; Schriftrolle (Erstellung und Bogen) öffnen.
use super::Shell;
use crate::session::Session;
use crate::theme::{self, body, head};
use crate::design::{self as widgets, btn};
use egui::{vec2, Ui};
use pnp_core::Char;
use serde_json::{json, Value};

pub const PORTRAITS: [&str; 24] = [
    "visored-helm", "wizard-face", "cowled", "elf-helmet", "dwarf-face", "witch-face", "ninja-head", "monk-face", "pirate-captain", "barbarian", "bowman", "cultist",
    "goblin-head", "orc-head", "skull-crossed-bones", "dragon-head", "wolf-head", "spider-face", "ghost", "troll", "hood", "robe", "mounted-knight", "person",
];

/// Gemalte Porträts
pub const PAINTED: [&str; 8] = [
    "ui:portraits/kriegerin",
    "ui:portraits/magier",
    "ui:portraits/schurke",
    "ui:portraits/heilerin",
    "ui:portraits/wirt",
    "ui:portraits/sumpfhexe",
    "ui:portraits/skelettritter",
    "ui:portraits/moorwolf",
];

#[derive(Default)]
pub struct Figuren {
    open: bool,
    /// gerade aufgeklappt: hinrollen
    jump: bool,
    name: String,
    /// art-Kennung; leer = erstes Porträt
    art: String,
    color: String,
    kind: usize,
    delete: Option<String>,
    /// Fenster „Figur mit Stimme“ (nur Spielleitung)
    editor: Option<super::npc::Editor>,
    /// der Tisch soll die Schriftrolle aufschlagen
    pub wish: Option<Wish>,
}

pub enum Wish {
    New,
    Sheet(String),
    Talk(String),
}

const KINDS: [(&str, &str); 3] = [("pc", "Held"), ("npc", "Nebenfigur"), ("monster", "Monster")];

impl Figuren {
    /// `_view` = die Szene, die gerade zu sehen ist.
    pub fn ui(&mut self, ui: &mut Ui, shell: &mut Shell, s: &Session, _view: &str, out: &mut Vec<Value>) {
        egui::ScrollArea::vertical().id_salt("figuren").auto_shrink(false).show(ui, |ui| {
            egui::Frame::new().inner_margin(8).show(ui, |ui| {
                ui.set_width(ui.available_width());
                // Wer noch keine Figur hat, soll nicht erst an allen vorbeiscrollen müssen
                if !s.is_gm() && s.state.settings.create_chars && !s.state.chars.values().any(|c| c.owners.get(s.me()) == Some(&true)) {
                    widgets::hint(ui, "Übernimm eine freie Figur oder erschaffe deine eigene.");
                    if btn("Neue Figur erschaffen").icon("open-book").wide().primary().show(ui, &mut shell.art).clicked() {
                        self.wish = Some(Wish::New);
                    }
                    ui.add_space(6.0);
                }
                self.list(ui, shell, s, out);
                ui.add_space(8.0);
                if s.is_gm() && s.state.chars.values().any(|c| c.kind == "pc" && !c.sheet.is_empty()) && btn("Allen Helden eine Stufe freigeben").icon("check-mark").wide().show(ui, &mut shell.art).clicked() {
                    out.extend(crate::sheet::release_all(s));
                    shell.toasts.info("Alle Helden dürfen eine Stufe aufsteigen.");
                }
                if s.is_gm() {
                    if btn("Rast: alle Helden erholen").icon("check-mark").wide().tip("Lebenspunkte, Zauberplätze, Fokus und Zustände zurücksetzen").show(ui, &mut shell.art).clicked() {
                        out.push(json!({ "type": "party.rest" }));
                    }
                    // wer schon eine Figur hat, braucht für die nächste eine Freigabe
                    for (pid, p) in s.state.players.iter().filter(|(pid, _)| !pnp_rules::guard::may_add_hero(&s.state, pid)) {
                        if btn(&format!("{}: weitere Figur erlauben", p.name)).small().show(ui, &mut shell.art).clicked() {
                            out.push(json!({ "type": "set", "path": ["players", pid, pnp_rules::guard::MORE_KEY], "value": true }));
                        }
                    }
                }
                if s.is_gm() && btn("Sprechende Figur erschaffen").icon("conversation").wide().tip("Charakter, Geschichte und Stimme – mit oder ohne KI-Hilfe").show(ui, &mut shell.art).clicked() {
                    self.editor = Some(super::npc::Editor::new());
                }
                let one_only = !s.is_gm() && !s.state.settings.free_sheets && !pnp_rules::guard::may_add_hero(&s.state, s.me());
                if one_only {
                    widgets::hint(ui, "Eine weitere Figur braucht die Freigabe der Spielleitung.");
                } else if s.is_gm() || s.state.settings.create_chars {
                    let label = if s.is_gm() { "Eigene Spielfigur erschaffen" } else { "Figur erschaffen" };
                    if btn(label).icon("open-book").wide().primary().tip("Schritt für Schritt auf der Schriftrolle").show(ui, &mut shell.art).clicked() {
                        self.wish = Some(Wish::New);
                    }
                    if btn("Schnell anlegen").icon("meeple").wide().on(self.open).show(ui, &mut shell.art).clicked() {
                        self.open = !self.open;
                        self.jump = self.open;
                        if self.color.is_empty() {
                            self.color = pnp_core::util::COLORS[4].into();
                        }
                    }
                    if self.open {
                        let top = ui.next_widget_position();
                        widgets::slide_in(ui, "neu", vec2(0.0, 18.0), |ui| self.form(ui, shell, s, out));
                        if std::mem::take(&mut self.jump) {
                            ui.scroll_to_rect(egui::Rect::from_min_size(top, vec2(10.0, 10.0)), Some(egui::Align::TOP));
                        }
                    }
                } else {
                    widgets::hint(ui, "Neue Figuren legt hier nur die Spielleitung an.");
                }
            });
        });
        if let Some(mut e) = self.editor.take() {
            if e.show(ui.ctx(), shell, s, out) {
                self.editor = Some(e);
            }
        }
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
            widgets::card(ui, &c.id, theme::hex(&c.color), mine, |ui| {
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(66.0, 66.0), egui::Sense::hover());
                    widgets::portrait(ui, &mut shell.art, &c.art, &c.color, &c.name, rect);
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
                            ui.add_space(4.0);
                            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 18.0), egui::Sense::hover());
                            let text = format!("{} / {}", super::chat::num(cur), super::chat::num(max));
                            widgets::bar(ui, egui::Id::unique(("lp", &c.id)), r, (cur / max) as f32, &text);
                        }
                    });
                });
                // Ohne Bogen (andere Regelwerke) stehen die Werte direkt hier
                if mine && c.sheet.is_empty() {
                    let values: Vec<String> = s.state.system.fields.iter().filter_map(|f| match pnp_core::field_value(&s.state, &c.id, &f.id)? {
                        pnp_core::FieldValue::Num(n) => Some(format!("{} {n}", f.name)),
                        pnp_core::FieldValue::Text(t) if !t.trim().is_empty() && t.len() <= 40 => Some(format!("{}: {t}", f.name)),
                        _ => None,
                    }).collect();
                    if !values.is_empty() {
                        widgets::hint(ui, values.join(" · "));
                    }
                }
                ui.horizontal_wrapped(|ui| {
                    if (c.talk || (gm && crate::ki::talkable(&s.state, &c.id))) && btn("Ansprechen").icon("conversation").small().primary().show(ui, &mut shell.art).clicked() {
                        self.wish = Some(Wish::Talk(c.id.clone()));
                    }
                    if gm && c.kind != "pc" && btn("Charakter & Stimme").small().show(ui, &mut shell.art).clicked() {
                        self.editor = Some(super::npc::Editor::open(s, &c.id));
                    }
                    if (gm || mine) && !c.sheet.is_empty() && btn("Bogen").icon("open-book").small().primary().show(ui, &mut shell.art).clicked() {
                        self.wish = Some(Wish::Sheet(c.id.clone()));
                    }
                    if let Some(a) = crate::sheet::release_level(c).filter(|_| gm && c.kind == "pc") {
                        if btn("Stufe freigeben").small().tip("Diese Figur darf eine Stufe aufsteigen").show(ui, &mut shell.art).clicked() {
                            out.push(a);
                        }
                    }
                    if gm && crate::sheet::open_requests(c) > 0 && btn("Antrag prüfen").small().danger().show(ui, &mut shell.art).clicked() {
                        self.wish = Some(Wish::Sheet(c.id.clone()));
                    }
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
        widgets::field(ui, widgets::input(&mut self.name, "Wie heißt die Figur?").char_limit(80));
        widgets::label(ui, "Bild");
        if self.art.is_empty() {
            self.art = if widgets::has_picture(&PAINTED[0][3..]) { PAINTED[0].into() } else { format!("gi:{}", PORTRAITS[0]) };
        }
        let color = self.color.clone();
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
            let side = ((ui.available_width() - 13.0) / 4.0).floor();
            for a in PAINTED.into_iter().filter(|a| widgets::has_picture(&a[3..])) {
                let (rect, resp) = ui.allocate_exact_size(vec2(side, side), egui::Sense::click());
                let on = widgets::soft(ui.ctx(), resp.id.with("an"), self.art == a, 0.18);
                let hot = widgets::soft(ui.ctx(), resp.id.with("heiß"), resp.hovered(), 0.14);
                widgets::kit(ui.ctx()).shine(ui.painter(), rect.center(), rect.size() * 0.75, theme::BRASS_HI, 0.55 * on + 0.2 * hot);
                widgets::portrait(ui, &mut shell.art, a, &color, "", rect.shrink(4.0 - 2.0 * hot - 2.0 * on));
                if resp.clicked() {
                    self.art = a.into();
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
            let side = ((ui.available_width() - 30.0) / 8.0).floor();
            for a in PORTRAITS {
                let full = format!("gi:{a}");
                let (rect, resp) = ui.allocate_exact_size(vec2(side, side), egui::Sense::click());
                let on = self.art == full;
                let hot = widgets::soft(ui.ctx(), resp.id.with("heiß"), resp.hovered() || on, 0.14);
                ui.painter().rect_filled(rect, 2, if on { egui::Color32::from_rgb(0x4a, 0x34, 0x14) } else { theme::FIELD });
                widgets::corners(ui.painter(), rect, 7.0, egui::Stroke::new(1.5, theme::LINE_2.lerp_to_gamma(theme::BRASS_HI, hot)));
                shell.art.paint(ui.painter(), a, rect.shrink(6.0 - 2.0 * hot), theme::INK_2.lerp_to_gamma(theme::BRASS_HI, hot));
                if resp.clicked() {
                    self.art = full;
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
        if btn("Figur anlegen").icon("check-mark").primary().wide().show(ui, &mut shell.art).clicked() {
            if self.name.trim().is_empty() {
                shell.toasts.error("Gib der Figur einen Namen.");
                return;
            }
            let mut c = json!({ "name": self.name.trim(), "art": self.art, "color": self.color });
            if s.is_gm() {
                c["kind"] = KINDS[self.kind].0.into();
            }
            out.push(json!({ "type": "char.create", "char": c }));
            self.name.clear();
            self.open = false;
        }
    }
}
