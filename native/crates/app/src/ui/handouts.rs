//! Handouts: Text und Bild auf Pergament. Die Spielleitung deckt sie allen oder einzelnen auf; bei ihnen rollt sich
//! das Blatt auf. Aktionen `set`/`del` unter `handouts.…` und `handout.show`.
use super::bild::Picker;
use super::ki::area;
use super::Shell;
use crate::design::{self as widgets, btn};
use crate::session::Session;
use crate::theme::{self, body, bold, head, PARCH_INK};
use egui::{pos2, vec2, Color32, Context, Rect, RichText, Sense, Shape, Ui};
use pnp_core::util::uid;
use pnp_core::{Audience, Handout};
use serde_json::{json, Value};
use std::collections::{BTreeSet, VecDeque};

const ICONS: [&str; 6] = ["scroll-unfurled", "treasure-map", "wax-seal", "key", "crown", "skull-crossed-bones"];

/// Arbeitskopie bis „Speichern“
#[derive(Default)]
struct Draft {
    id: String,
    title: String,
    text: String,
    art: String,
    picker: Picker,
}

#[derive(Default)]
pub struct Handouts {
    edit: Option<Draft>,
    sure: Option<String>,
    /// (Handout, ausgewählte Personen) für „Einzelnen aufdecken“
    pick: Option<(String, BTreeSet<String>)>,
    /// aufgeschlagenes Blatt vorn, weitere warten
    queue: VecDeque<String>,
    /// zählt die Blätter, damit sich jedes neu entrollt
    turn: u64,
}

fn sorted(s: &Session) -> Vec<&Handout> {
    let mut list: Vec<&Handout> = s.state.handouts.values().collect();
    list.sort_by(|a, b| b.n.total_cmp(&a.n));
    list
}

/// Wer das Blatt gerade sehen darf, in Worten.
fn audience(s: &Session, h: &Handout) -> String {
    match &h.to {
        Some(Audience::All) => "Für alle aufgedeckt".into(),
        Some(Audience::Some(f)) => {
            let names: Vec<&str> = f.keys().filter_map(|p| s.state.players.get(p)).map(|p| p.name.as_str()).collect();
            if names.is_empty() { "Noch verdeckt".into() } else { format!("Nur für {}", names.join(", ")) }
        }
        _ => "Noch verdeckt".into(),
    }
}

impl Handouts {
    /// Ein Blatt entrollen (beim Aufdecken oder „Ansehen“).
    pub fn reveal(&mut self, id: String) {
        if !self.queue.contains(&id) && self.queue.len() < 8 {
            if self.queue.is_empty() {
                self.turn += 1;
            }
            self.queue.push_back(id);
        }
    }

    pub fn ui(&mut self, ui: &mut Ui, shell: &mut Shell, s: &Session, out: &mut Vec<Value>) {
        egui::ScrollArea::vertical().id_salt("handouts").auto_shrink(false).show(ui, |ui| {
            egui::Frame::new().inner_margin(8).show(ui, |ui| {
                ui.set_width(ui.available_width());
                if s.is_gm() {
                    self.gm(ui, shell, s, out);
                } else {
                    self.received(ui, shell, s);
                }
            });
        });
    }

    fn received(&mut self, ui: &mut Ui, shell: &mut Shell, s: &Session) {
        widgets::section(ui, "Deine Schriftstücke");
        let list = sorted(s);
        if list.is_empty() {
            widgets::hint(ui, "Noch hat dir niemand etwas zugesteckt. Briefe, Karten und Funde landen hier.");
        }
        for h in list {
            widgets::card(ui, &h.id, theme::BRASS, false, |ui| {
                ui.horizontal(|ui| {
                    thumb(ui, shell, h);
                    ui.vertical(|ui| {
                        ui.label(RichText::new(&h.title).font(bold(15.5)).color(theme::INK));
                        if btn("Lesen").small().icon("eyeball").show(ui, &mut shell.art).clicked() {
                            self.reveal(h.id.clone());
                        }
                    });
                });
            });
        }
    }

    fn gm(&mut self, ui: &mut Ui, shell: &mut Shell, s: &Session, out: &mut Vec<Value>) {
        if self.edit.is_some() {
            self.editor(ui, shell, s, out);
            return;
        }
        widgets::section(ui, "Handouts");
        if btn("Neues Handout").icon("scroll-unfurled").primary().wide().show(ui, &mut shell.art).clicked() {
            self.edit = Some(Draft { id: uid("h", 8), ..Draft::default() });
        }
        let list = sorted(s);
        if list.is_empty() {
            widgets::hint(ui, "Briefe, Steckbriefe, Karten: erst schreiben, dann im passenden Moment aufdecken.");
        }
        for h in list {
            let given = h.to.as_ref().is_some_and(|t| *t != Audience::None);
            widgets::card(ui, &h.id, if given { theme::TEAL } else { theme::BRASS }, false, |ui| {
                ui.horizontal(|ui| {
                    thumb(ui, shell, h);
                    ui.vertical(|ui| {
                        ui.label(RichText::new(&h.title).font(bold(15.5)).color(theme::INK));
                        ui.add(egui::Label::new(theme::prose(h.text.lines().next().unwrap_or(""), 13.0, theme::INK_2)).truncate());
                        ui.label(RichText::new(audience(s, h)).font(body(12.5)).color(if given { theme::TEAL } else { theme::INK_2 }));
                    });
                });
                ui.horizontal_wrapped(|ui| {
                    if !matches!(h.to, Some(Audience::All)) && btn("Allen aufdecken").small().primary().show(ui, &mut shell.art).clicked() {
                        out.push(json!({ "type": "handout.show", "id": h.id, "to": "all" }));
                    }
                    let picking = self.pick.as_ref().is_some_and(|p| p.0 == h.id);
                    if btn("Einzelnen …").small().on(picking).enabled(!s.state.players.is_empty()).show(ui, &mut shell.art).clicked() {
                        let now = match &h.to {
                            Some(Audience::Some(f)) => f.keys().cloned().collect(),
                            _ => BTreeSet::new(),
                        };
                        self.pick = (!picking).then(|| (h.id.clone(), now));
                    }
                    if given && btn("Zurücknehmen").small().show(ui, &mut shell.art).clicked() {
                        out.push(json!({ "type": "handout.show", "id": h.id, "to": "none" }));
                    }
                });
                if let Some((id, chosen)) = self.pick.as_mut().filter(|p| p.0 == h.id) {
                    ui.horizontal_wrapped(|ui| {
                        for p in s.state.players.values() {
                            let on = chosen.contains(&p.id);
                            if btn(&p.name).small().on(on).show(ui, &mut shell.art).clicked() && !chosen.remove(&p.id) {
                                chosen.insert(p.id.clone());
                            }
                        }
                    });
                    if btn("Aufdecken").small().primary().icon("check-mark").enabled(!chosen.is_empty()).show(ui, &mut shell.art).clicked() {
                        let to: serde_json::Map<String, Value> = chosen.iter().map(|p| (p.clone(), true.into())).collect();
                        out.push(json!({ "type": "handout.show", "id": id, "to": to }));
                        self.pick = None;
                    }
                }
                ui.horizontal_wrapped(|ui| {
                    if btn("Ansehen").small().ghost().show(ui, &mut shell.art).clicked() {
                        self.reveal(h.id.clone());
                    }
                    if btn("Bearbeiten").small().ghost().show(ui, &mut shell.art).clicked() {
                        self.edit = Some(Draft { id: h.id.clone(), title: h.title.clone(), text: h.text.clone(), art: h.art.clone(), picker: Picker::default() });
                    }
                    let armed = self.sure.as_deref() == Some(h.id.as_str());
                    let del = if armed { btn("Wirklich löschen").danger() } else { btn("Löschen").ghost() };
                    if del.small().show(ui, &mut shell.art).clicked() {
                        if armed {
                            out.push(json!({ "type": "del", "path": ["handouts", h.id] }));
                        }
                        self.sure = (!armed).then(|| h.id.clone());
                    }
                });
            });
        }
    }

    fn editor(&mut self, ui: &mut Ui, shell: &mut Shell, s: &Session, out: &mut Vec<Value>) {
        let Some(d) = &mut self.edit else { return };
        widgets::section(ui, "Handout schreiben");
        widgets::field(ui, widgets::input(&mut d.title, "Überschrift, z. B. „Ein zerrissener Brief“").char_limit(200));
        area(ui, &mut d.text, "Was auf dem Blatt steht", 9);
        widgets::label(ui, "Bild (freiwillig)");
        d.picker.ui(ui, shell, &mut d.art, &ICONS);
        if !d.art.is_empty() && btn("Ohne Bild").small().ghost().show(ui, &mut shell.art).clicked() {
            d.art.clear();
        }
        widgets::divider(ui);
        let mut done = false;
        ui.horizontal(|ui| {
            let ready = !d.title.trim().is_empty();
            if btn("Speichern").primary().icon("check-mark").enabled(ready).show(ui, &mut shell.art).clicked() {
                let old = s.state.handouts.get(&d.id);
                let n = old.map_or_else(|| s.state.handouts.values().fold(0.0f64, |m, h| m.max(h.n)) + 1.0, |h| h.n);
                let to = old.and_then(|h| h.to.clone()).unwrap_or_default();
                let value = json!({ "id": d.id, "title": d.title.trim(), "text": d.text, "art": d.art, "to": to, "n": n });
                out.push(json!({ "type": "set", "path": ["handouts", d.id], "value": value }));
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

    /// Das aufgeschlagene Blatt über allem.
    pub fn overlay(&mut self, ctx: &Context, shell: &mut Shell, s: &Session) {
        let Some(id) = self.queue.front() else { return };
        // Beim Mitspieler kann das Ereignis vor dem Stand da sein: dann warten. Zurückgenommene machen Platz.
        let Some(h) = s.state.handouts.get(id) else {
            if self.queue.len() > 1 {
                self.queue.pop_front();
                self.turn += 1;
            }
            return;
        };
        let key = egui::Id::unique("handout-blatt").with(self.turn);
        let t = widgets::appear(ctx, key, 0.9);
        let open = 1.0 - (1.0 - t).powi(3);
        let screen = ctx.content_rect();
        let width = (screen.width() - 90.0).clamp(260.0, 540.0);
        let picture = shell.art.upload_texture(ctx, &h.art);
        let pic = picture.as_ref().map(|tex| {
            let size = tex.resolution_vec2();
            size * ((width - 110.0) / size.x).min(280.0 / size.y)
        });
        let lines = ctx.fonts_mut(|f| f.layout(h.text.clone(), body(18.0), PARCH_INK, width - 90.0)).size().y;
        let icon = if h.art.is_empty() || h.art.starts_with("up:") { 0.0 } else { 90.0 };
        let height = (190.0 + pic.map_or(icon, |p| p.y + 14.0) + lines).min(screen.height() - 70.0).max(260.0);
        let mut close = false;
        let modal = egui::Modal::new(key.with("fenster")).frame(egui::Frame::NONE).backdrop_color(Color32::from_black_alpha((185.0 * open) as u8)).show(ctx, |ui| {
            let (full, _) = ui.allocate_exact_size(vec2(width + 40.0, height), Sense::hover());
            let sheet = Rect::from_center_size(full.center(), vec2(width, (height - 36.0) * open.max(0.02)));
            let kit = widgets::kit(ctx);
            let p = ui.painter();
            kit.shade(p, sheet.center() + vec2(0.0, 14.0), sheet.size() * 0.62, 0.8);
            kit.shine(p, sheet.center(), sheet.size() * 0.7, Color32::from_rgb(255, 170, 70), 0.25 * (1.0 - t) + 0.06);
            p.add(widgets::tile(&kit.parchment, sheet, sheet.min, 620.0, Color32::from_rgb(244, 232, 206)));
            p.add(widgets::inner_shadow(sheet, 46.0, Color32::from_rgba_unmultiplied(70, 38, 10, 150)));
            for y in [sheet.top(), sheet.bottom()] {
                rod(p, pos2(sheet.center().x, y), width + 26.0);
            }
            let inner = sheet.shrink2(vec2(34.0, 22.0));
            let mut ui = ui.new_child(egui::UiBuilder::new().max_rect(inner).id_salt("blatt"));
            ui.set_clip_rect(inner.intersect(ui.clip_rect()));
            ui.multiply_opacity(widgets::soft(ctx, key.with("tinte"), t > 0.45, 0.45));
            ui.vertical_centered(|ui| {
                ui.add(egui::Label::new(RichText::new(&h.title).font(head(27.0)).color(PARCH_INK)).wrap());
                let (line, _) = ui.allocate_exact_size(vec2(width * 0.5, 10.0), Sense::hover());
                ui.painter().line_segment([line.left_center(), line.right_center()], egui::Stroke::new(1.0, PARCH_INK.gamma_multiply(0.5)));
                let room = (inner.bottom() - ui.cursor().top() - 52.0).max(20.0);
                egui::ScrollArea::vertical().id_salt(key.with("text")).max_height(room).min_scrolled_height(room).auto_shrink([false, false]).show(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        if let (Some(tex), Some(size)) = (&picture, pic) {
                            let (r, _) = ui.allocate_exact_size(size, Sense::hover());
                            ui.painter().image(tex.id(), r, widgets::unit(), Color32::WHITE);
                            ui.add_space(10.0);
                        } else if icon > 0.0 {
                            shell.art.show(ui, &h.art, 76.0, PARCH_INK);
                        }
                    });
                    ui.add(egui::Label::new(theme::prose(&h.text, 18.0, PARCH_INK)).wrap());
                });
                ui.add_space(8.0);
                close = btn("Weglegen").icon("check-mark").show(ui, &mut shell.art).clicked();
            });
            if t < 1.0 {
                widgets::keep_moving(ctx);
            }
        });
        if close || modal.should_close() {
            self.queue.pop_front();
            self.turn += 1;
        }
    }
}

/// Holzstab, um den das Pergament gerollt ist.
fn rod(p: &egui::Painter, c: egui::Pos2, width: f32) {
    let r = Rect::from_center_size(c, vec2(width, 18.0));
    p.add(Shape::rect_filled(r.translate(vec2(0.0, 4.0)), 9, Color32::from_black_alpha(90)));
    p.add(widgets::gradient(r.shrink2(vec2(6.0, 1.0)), Color32::from_rgb(0x8a, 0x5c, 0x2c), Color32::from_rgb(0x34, 0x1f, 0x0c)));
    for x in [r.left() + 7.0, r.right() - 7.0] {
        p.circle(pos2(x, c.y), 11.0, Color32::from_rgb(0x6e, 0x4a, 0x1e), egui::Stroke::new(1.5, theme::BRASS_HI));
    }
}

fn thumb(ui: &mut Ui, shell: &mut Shell, h: &Handout) {
    let (r, _) = ui.allocate_exact_size(vec2(44.0, 44.0), Sense::hover());
    ui.painter().rect_filled(r, 4, Color32::from_rgb(0xd9, 0xc9, 0xa3));
    let art = if h.art.is_empty() { "gi:scroll-unfurled" } else { &h.art };
    let tint = if art.starts_with("up:") { Color32::WHITE } else { PARCH_INK };
    shell.art.paint(ui.painter(), art, r.shrink(4.0), tint);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blaetter_warten_nacheinander_und_doppelte_zaehlen_einmal() {
        let mut h = Handouts::default();
        h.reveal("a".into());
        h.reveal("a".into());
        h.reveal("b".into());
        assert_eq!(h.queue, ["a", "b"]);
    }
}
