//! Private Notizen: je Person und Kampagne, nur auf diesem Rechner gespeichert (nie ans Netz).
use super::Shell;
use crate::design::{self as widgets, btn};
use crate::session::Session;
use crate::theme::{self, body};
use egui::{vec2, Ui};
use std::time::{Duration, Instant};

const MAX_PAGES: usize = 30;

#[derive(Default)]
pub struct Notizen {
    /// (Kampagne, Person), für die die Seiten geladen sind
    owner: (String, String),
    /// (Überschrift, Text)
    pages: Vec<(String, String)>,
    page: usize,
    dirty: Option<Instant>,
    delete: bool,
}

impl Notizen {
    fn load(&mut self, shell: &mut Shell, campaign: &str, me: &str) {
        if self.owner.0 == campaign && self.owner.1 == me {
            return;
        }
        self.flush(shell);
        self.owner = (campaign.to_string(), me.to_string());
        self.pages = shell.store.notes(campaign, me);
        if self.pages.is_empty() {
            self.pages.push(("Notizen".into(), String::new()));
        }
        (self.page, self.delete) = (0, false);
    }

    /// Ungespeichertes sofort schreiben.
    pub fn flush(&mut self, shell: &mut Shell) {
        if self.dirty.take().is_some() {
            if let Err(e) = shell.store.save_notes(&self.owner.0, &self.owner.1, &self.pages) {
                shell.toasts.error(e);
            }
        }
    }

    /// Je Bild: kurz nach dem letzten Tastendruck speichern, auch wenn der Reiter nicht zu sehen ist.
    pub fn tick(&mut self, ctx: &egui::Context, shell: &mut Shell) {
        if let Some(at) = self.dirty {
            let wait = Duration::from_millis(800);
            if at.elapsed() >= wait {
                self.flush(shell);
            } else {
                ctx.request_repaint_after(wait - at.elapsed());
            }
        }
    }

    pub fn ui(&mut self, ui: &mut Ui, shell: &mut Shell, s: &Session) {
        if s.me().is_empty() {
            widgets::hint(ui, "Sobald du am Tisch sitzt, kannst du hier schreiben.");
            return;
        }
        self.load(shell, &s.state.id, s.me());
        self.page = self.page.min(self.pages.len() - 1);
        egui::ScrollArea::vertical().id_salt("notizen").auto_shrink(false).show(ui, |ui| {
            egui::Frame::new().inner_margin(8).show(ui, |ui| {
                ui.set_width(ui.available_width());
                widgets::section(ui, "Deine Notizen");
                widgets::hint(ui, "Nur für dich. Sie bleiben auf diesem Rechner und werden niemandem geschickt.");
                ui.add_space(4.0);
                ui.horizontal_wrapped(|ui| {
                    for i in 0..self.pages.len() {
                        let title = self.pages[i].0.trim();
                        let title = if title.is_empty() { "Ohne Titel" } else { title };
                        let short: String = title.chars().take(18).collect();
                        if btn(&short).small().on(i == self.page).show(ui, &mut shell.art).clicked() {
                            (self.page, self.delete) = (i, false);
                        }
                    }
                    if self.pages.len() < MAX_PAGES && btn("+").small().tip("Neue Seite").show(ui, &mut shell.art).clicked() {
                        self.pages.push((format!("Seite {}", self.pages.len() + 1), String::new()));
                        (self.page, self.delete) = (self.pages.len() - 1, false);
                        self.dirty = Some(Instant::now());
                    }
                });
                ui.add_space(6.0);
                let page = self.page;
                let rows = ((ui.clip_rect().bottom() - ui.next_widget_position().y - 150.0) / 20.0).clamp(8.0, 40.0) as usize;
                let (title, text) = &mut self.pages[page];
                let mut changed = widgets::field(ui, widgets::input(title, "Überschrift").id_salt(("notiztitel", page)).char_limit(60)).changed();
                ui.add_space(4.0);
                let edit = egui::TextEdit::multiline(text)
                    .id_salt(("notiz", page))
                    .hint_text("Namen, Hinweise, Verdächtigungen …")
                    .font(body(16.0))
                    .margin(vec2(11.0, 9.0))
                    .desired_width(f32::INFINITY)
                    .desired_rows(rows)
                    .char_limit(60_000);
                changed |= widgets::field(ui, edit).changed();
                if changed {
                    self.dirty = Some(Instant::now());
                }
                ui.add_space(6.0);
                ui.horizontal(|ui| {
                    if self.pages.len() > 1 {
                        let b = if self.delete { btn("Wirklich löschen").danger() } else { btn("Seite löschen").ghost().icon("trash-can") };
                        if b.small().show(ui, &mut shell.art).clicked() {
                            if self.delete {
                                self.pages.remove(page);
                                self.page = page.saturating_sub(1);
                                self.dirty = Some(Instant::now());
                            }
                            self.delete = !self.delete;
                        }
                    }
                    let state = if self.dirty.is_some() { "speichert …" } else { "gespeichert" };
                    ui.label(egui::RichText::new(state).font(body(12.5)).color(theme::INK_2));
                });
            });
        });
    }
}
