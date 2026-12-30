//! Karte der Spielleitung: was eine Figur nach dem Gespräch tun will – annehmen, ändern oder verwerfen.
use super::ki::area;
use super::Shell;
use crate::design::{self as widgets, btn};
use crate::ki::deeds::{Act, Motion};
use crate::session::Session;
use crate::theme::{self, body, bold};
use egui::{vec2, Align2, Context, Rect, RichText, Ui};

#[derive(Default)]
pub struct Taten {
    /// Vorschlag, der gerade bearbeitet wird
    editing: Option<u64>,
}

fn number(ui: &mut Ui, value: &mut u32, max: u32, label: &str) {
    ui.add(egui::Slider::new(value, 0..=max).text(label));
}

/// Felder zum Ändern; `false`: hier gibt es nichts zu ändern.
fn form(ui: &mut Ui, act: &mut Act) -> bool {
    let line = |ui: &mut Ui, label: &str, text: &mut String| {
        widgets::label(ui, label);
        widgets::field(ui, widgets::input(text, label).char_limit(160));
    };
    match act {
        Act::Quest { title, text, reward, .. } => {
            line(ui, "Titel", title);
            widgets::label(ui, "Auftrag");
            area(ui, text, "Was zu tun ist", 2);
            line(ui, "Belohnung", reward);
        }
        Act::Secret { title, text } => {
            line(ui, "Überschrift", title);
            widgets::label(ui, "Inhalt");
            area(ui, text, "Was verraten wird", 2);
        }
        Act::Remember(text) => line(ui, "Notiz", text),
        Act::Silver(n) => number(ui, n, 100, "Silber"),
        Act::Demand { qty, .. } => number(ui, qty, 500, "Menge"),
        Act::Give { qty, .. } => number(ui, qty, 20, "Anzahl"),
        Act::Check { dc, .. } => number(ui, dc, 30, "Schwierigkeit"),
        Act::Move(motion) => {
            widgets::combo(ui, "tat-bewegung", 200.0, motion.text(), |ui| {
                for m in [Motion::Follow, Motion::Stay, Motion::Retreat, Motion::Flee, Motion::Hide] {
                    ui.selectable_value(motion, m, m.text());
                }
            });
        }
        _ => return false,
    }
    true
}

impl Taten {
    /// `map`: Kartenfläche – die Karte steht mittig darüber, nicht über der Figurenkarte
    pub fn show(&mut self, ctx: &Context, shell: &mut Shell, s: &mut Session, map: Rect) {
        if !s.is_gm() || shell.ki.deeds().is_empty() {
            return;
        }
        let (mut accept, mut discard, mut all) = (None, None, false);
        let window = egui::Window::new("Was die Figuren tun")
            .id(egui::Id::unique("taten"))
            .title_bar(false)
            .frame(egui::Frame::NONE)
            .resizable(false);
        // ohne Karte (Atlas) unten in der Fenstermitte
        let window = if map.width() < 50.0 { window.anchor(Align2::CENTER_BOTTOM, vec2(0.0, -96.0)) } else { window.pivot(Align2::CENTER_BOTTOM).fixed_pos(egui::pos2(map.center().x - 60.0, map.bottom() - 122.0)) };
        window
            .show(ctx, |ui| {
                widgets::frame(ui, 14, |ui| {
                    ui.set_width(400.0);
                    // beim Ändern muss das ganze Formular samt Knöpfen sichtbar sein
                    let height = (ui.ctx().content_rect().height() - 330.0).clamp(240.0, 560.0);
                    egui::ScrollArea::vertical().id_salt("taten").max_height(height).min_scrolled_height(height).auto_shrink([false, true]).show(ui, |ui| {
                        for deed in shell.ki.deeds().iter_mut() {
                            let name = s.state.chars.get(&deed.npc).map_or("Figur", |c| c.name.as_str()).to_string();
                            ui.label(RichText::new(name).font(bold(14.0)).color(theme::BRASS_HI));
                            ui.add(egui::Label::new(RichText::new(deed.act.summary()).font(body(15.0)).color(theme::INK)).wrap());
                            let editing = self.editing == Some(deed.id);
                            let editable = if editing { form(ui, &mut deed.act) } else { !matches!(deed.act, Act::Go(_) | Act::Door | Act::Shop | Act::Fight | Act::Done { .. } | Act::Attitude(_)) };
                            ui.horizontal(|ui| {
                                if btn("Annehmen").icon("check-mark").small().primary().show(ui, &mut shell.art).clicked() {
                                    accept = Some(deed.id);
                                }
                                if editable && btn(if editing { "Fertig" } else { "Ändern" }).small().show(ui, &mut shell.art).clicked() {
                                    self.editing = (!editing).then_some(deed.id);
                                }
                                if btn("Verwerfen").small().ghost().show(ui, &mut shell.art).clicked() {
                                    discard = Some(deed.id);
                                }
                            });
                            widgets::divider(ui);
                        }
                    });
                    all = btn("Alle verwerfen").small().ghost().show(ui, &mut shell.art).clicked();
                });
            });
        if let Some(id) = accept {
            shell.ki.accept(id, s, &mut shell.toasts);
        }
        if let Some(id) = discard {
            shell.ki.discard(id);
        }
        if all {
            let ids: Vec<u64> = shell.ki.deeds().iter().map(|d| d.id).collect();
            ids.into_iter().for_each(|id| shell.ki.discard(id));
        }
    }
}
