//! Was Mitspieler von der Story sehen: die gezeigte Karte mit Abstimmung und zugesteckte Handzettel.
use super::ki::para;
use super::Shell;
use crate::design::{self as widgets, btn};
use crate::session::Session;
use crate::theme;
use egui::{vec2, Align2, Context};
use serde_json::{json, Value};

#[derive(Default)]
pub struct Erzaehlt {
    /// zugeklappte Story-Karte
    folded: String,
    /// offener Handzettel
    pub handout: Option<String>,
}

impl Erzaehlt {
    pub fn show(&mut self, ctx: &Context, shell: &mut Shell, s: &Session, out: &mut Vec<Value>) {
        if s.is_gm() {
            return;
        }
        if let Some(card) = s.state.story.card.as_ref().filter(|c| c.id != self.folded) {
            egui::Area::new(egui::Id::unique("story-karte")).anchor(Align2::LEFT_BOTTOM, vec2(90.0, -24.0)).show(ctx, |ui| {
                widgets::frame(ui, 18, |ui| {
                    ui.set_width(420.0);
                    widgets::section(ui, &card.title);
                    egui::ScrollArea::vertical().max_height(180.0).show(ui, |ui| para(ui, &card.text, theme::INK));
                    for c in &card.choices {
                        let votes = s.state.story.votes.values().filter(|v| **v == c.id).count();
                        let mine = s.state.story.votes.get(s.me()) == Some(&c.id);
                        let label = if votes > 0 { format!("{} ({votes})", c.text) } else { c.text.clone() };
                        if btn(&label).small().wide().on(mine).show(ui, &mut shell.art).clicked() {
                            out.push(json!({ "type": "vote", "choice": (!mine).then_some(&c.id) }));
                        }
                    }
                    if btn("Zuklappen").small().ghost().show(ui, &mut shell.art).clicked() {
                        self.folded = card.id.clone();
                    }
                });
            });
        }
        let Some(id) = self.handout.clone() else { return };
        let Some(h) = s.state.handouts.get(&id) else { return };
        let open = widgets::window(ctx, "handzettel", 420.0, &h.title, |ui| {
            egui::ScrollArea::vertical().max_height(360.0).show(ui, |ui| para(ui, &h.text, theme::INK));
            if btn("Weglegen").wide().show(ui, &mut shell.art).clicked() {
                ui.close();
            }
        });
        if !open {
            self.handout = None;
        }
    }
}
