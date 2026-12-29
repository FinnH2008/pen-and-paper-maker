//! Startseite: Kampagnen verwalten und hosten oder einer Runde beitreten.
use super::Shell;
use crate::session::Session;
use crate::store::{read_campaign_file, Summary};
use crate::theme::{self, body, head};
use crate::widgets::{self, btn};
use egui::{pos2, vec2, Align, Color32, Layout, Ui};
use pnp_core::data::systems;
use std::path::Path;

pub struct Start {
    list: Vec<Summary>,
    name: String,
    system: usize,
    password: String,
    ticket: String,
    player: String,
    color: String,
    join_password: String,
    pub notice: Option<String>,
    delete: Option<(String, String)>,
    #[cfg(not(windows))]
    path: String,
}

fn date(ms: i64) -> String {
    chrono::DateTime::from_timestamp_millis(ms).map(|d| d.with_timezone(&chrono::Local).format("%d.%m.%Y").to_string()).unwrap_or_default()
}

/// Verlauf wie auf der Web-Startseite: warmes Licht oben, grünes unten.
fn background(ui: &Ui) {
    let r = ui.max_rect();
    let p = ui.painter();
    p.rect_filled(r, 0, theme::NIGHT);
    let glow = |center: egui::Pos2, radius: egui::Vec2, color: Color32| {
        let mut m = egui::Mesh::default();
        m.colored_vertex(center, color);
        for i in 0..=48u32 {
            let a = i as f32 / 48.0 * std::f32::consts::TAU;
            m.colored_vertex(center + vec2(a.cos() * radius.x, a.sin() * radius.y), Color32::TRANSPARENT);
            if i > 0 {
                m.add_triangle(0, i, i + 1);
            }
        }
        p.add(egui::Shape::mesh(m));
    };
    glow(pos2(r.center().x, r.top() - 20.0), vec2(r.width() * 0.55, r.height() * 0.55), Color32::from_rgba_unmultiplied(0xb0, 0x74, 0x2a, 56));
    glow(pos2(r.center().x, r.bottom() + 60.0), vec2(r.width() * 0.75, r.height() * 0.65), Color32::from_rgba_unmultiplied(0x1b, 0x3b, 0x34, 90));
}

impl Start {
    pub fn new(shell: &Shell) -> Start {
        Start {
            list: shell.store.list(),
            name: String::new(),
            system: 0,
            password: String::new(),
            ticket: shell.prefs.ticket.clone(),
            player: shell.prefs.name.clone(),
            color: shell.prefs.color.clone(),
            join_password: String::new(),
            notice: None,
            delete: None,
            #[cfg(not(windows))]
            path: String::new(),
        }
    }

    fn load_file(&mut self, shell: &mut Shell, path: &Path) {
        match read_campaign_file(path).and_then(|c| shell.store.save(&c).map(|_| c)) {
            Ok(c) => {
                shell.toasts.info(format!("„{}“ wurde geladen.", c.name));
                self.list = shell.store.list();
            }
            Err(e) => shell.toasts.error(e),
        }
    }

    fn export(&self, shell: &mut Shell, id: &str, name: &str) {
        let safe: String = name.chars().map(|c| if c.is_alphanumeric() || " -_".contains(c) { c } else { '_' }).collect();
        let file = format!("{safe}.pnpm.json");
        #[cfg(windows)]
        let Some(path) = rfd::FileDialog::new().set_file_name(&file).add_filter("Kampagne", &["json"]).save_file() else { return };
        #[cfg(not(windows))]
        let path = shell.store.dir.join("export").join(file);
        match shell.store.load(id).and_then(|c| shell.store.export(&c, &path)) {
            Ok(()) => shell.toasts.info(format!("Gesichert: {}", path.display())),
            Err(e) => shell.toasts.error(e),
        }
    }

    pub fn ui(&mut self, ui: &mut Ui, shell: &mut Shell) -> Option<Session> {
        let dropped: Vec<_> = ui.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect());
        for path in dropped {
            self.load_file(shell, &path);
        }
        let mut session = None;
        egui::CentralPanel::default().frame(egui::Frame::new()).show(ui, |ui| {
            background(ui);
            egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
                let width = ui.available_width().min(1000.0) - 32.0;
                let left = (ui.available_width() - width) / 2.0;
                ui.add_space(26.0);
                ui.vertical_centered(|ui| {
                    shell.art.show(ui, "dice-twenty-faces-twenty", 66.0, theme::BRASS);
                    let mut job = egui::text::LayoutJob::default();
                    for (text, color) in [("Pen ", theme::INK), ("& ", theme::BRASS_HI), ("Paper Maker", theme::INK)] {
                        job.append(text, 0.0, egui::TextFormat { font_id: head(56.0), color, ..Default::default() });
                    }
                    ui.label(job);
                    ui.label(egui::RichText::new("Kerzen an, Würfel raus. Eure Welt, euer Abend.").font(body(18.0)).color(theme::INK_2));
                });
                ui.add_space(14.0);
                if let Some(text) = self.notice.clone() {
                    ui.horizontal(|ui| {
                        ui.add_space(left);
                        egui::Frame::new().fill(Color32::from_rgb(0x35, 0x15, 0x0f)).stroke((1.0, theme::EMBER)).corner_radius(4).inner_margin(10).show(ui, |ui| {
                            ui.set_width(width - 22.0);
                            ui.horizontal(|ui| {
                                shell.art.show(ui, "hazard-sign", 22.0, theme::EMBER);
                                ui.label(egui::RichText::new(text).color(theme::INK));
                                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                                    if btn("").icon("cross-mark").ghost().small().tip("Meldung schließen").show(ui, &mut shell.art).clicked() {
                                        self.notice = None;
                                    }
                                });
                            });
                        });
                    });
                    ui.add_space(8.0);
                }
                let gap = 20.0;
                let left_w = (width - gap) * 0.54;
                ui.horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.add_space(left);
                    ui.allocate_ui_with_layout(vec2(left_w, 10.0), Layout::top_down(Align::Min), |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        ui.set_width(left_w);
                        widgets::frame(ui, 20, |ui| {
                            ui.set_width(left_w - 40.0);
                            session = self.campaigns(ui, shell);
                        });
                    });
                    ui.add_space(gap);
                    let right_w = width - gap - left_w;
                    ui.allocate_ui_with_layout(vec2(right_w, 10.0), Layout::top_down(Align::Min), |ui| {
                        ui.spacing_mut().item_spacing.x = 8.0;
                        ui.set_width(right_w);
                        widgets::frame(ui, 20, |ui| {
                            ui.set_width(right_w - 40.0);
                            if let Some(s) = self.join(ui, shell) {
                                session = Some(s);
                            }
                        });
                    });
                });
                ui.add_space(16.0);
                ui.vertical_centered(|ui| widgets::hint(ui, format!("Kampagnen liegen in {}. Sichere sie ab und zu als Datei.", shell.store.dir.display())));
                ui.add_space(16.0);
            });
        });
        self.confirm_delete(ui.ctx(), shell);
        session
    }

    fn confirm_delete(&mut self, ctx: &egui::Context, shell: &mut Shell) {
        let Some((id, name)) = self.delete.clone() else { return };
        let modal = egui::Modal::new(egui::Id::unique("löschen")).show(ctx, |ui| {
            ui.set_width(380.0);
            widgets::title(ui, &mut shell.art, "trash-can", "Kampagne löschen?");
            ui.add(egui::Label::new(format!("„{name}“ mit allen Szenen und Figuren endgültig löschen?")).wrap());
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if btn("Löschen").danger().show(ui, &mut shell.art).clicked() {
                    if let Err(e) = shell.store.delete(&id) {
                        shell.toasts.error(e);
                    }
                    shell.prefs.hosts.remove(&id);
                    shell.save_prefs();
                    self.list = shell.store.list();
                    ui.close();
                }
                if btn("Abbrechen").show(ui, &mut shell.art).clicked() {
                    ui.close();
                }
            });
        });
        if modal.should_close() {
            self.delete = None;
        }
    }

    fn campaigns(&mut self, ui: &mut Ui, shell: &mut Shell) -> Option<Session> {
        let mut session = None;
        widgets::title(ui, &mut shell.art, "crown", "Ich leite die Runde");
        ui.add_space(4.0);
        if self.list.is_empty() {
            widgets::hint(ui, "Noch keine Kampagne. Lege unten deine erste an.");
        }
        let mut open = None;
        let mut export = None;
        egui::ScrollArea::vertical().id_salt("kampagnen").max_height(230.0).show(ui, |ui| {
            for c in &self.list {
                let row = egui::Frame::new().fill(Color32::from_rgb(0x0d, 0x12, 0x11)).stroke((1.0, theme::LINE)).corner_radius(3).inner_margin(egui::Margin { left: 14, right: 6, top: 6, bottom: 6 }).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        let w = ui.available_width() - 84.0;
                        let text = ui.allocate_ui_with_layout(vec2(w, 40.0), Layout::top_down(Align::Min), |ui| {
                            ui.set_width(w);
                            ui.spacing_mut().item_spacing.y = 0.0;
                            ui.add(egui::Label::new(egui::RichText::new(&c.name).font(head(19.0)).color(theme::INK)).truncate());
                            ui.label(egui::RichText::new(format!("{} · zuletzt {}", c.system, date(c.updated))).font(body(13.5)).color(theme::INK_2));
                        });
                        let click = ui.interact(text.response.rect, ui.scope_id().with(("öffnen", &c.id)), egui::Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
                        if click.clicked() {
                            open = Some(c.id.clone());
                        }
                        if btn("").icon("share").ghost().small().tip("Als Datei sichern").show(ui, &mut shell.art).clicked() {
                            export = Some((c.id.clone(), c.name.clone()));
                        }
                        if btn("").icon("trash-can").ghost().small().tip("Löschen").show(ui, &mut shell.art).clicked() {
                            self.delete = Some((c.id.clone(), c.name.clone()));
                        }
                    });
                });
                let r = row.response.rect;
                ui.painter().rect_filled(egui::Rect::from_min_size(r.min, vec2(4.0, r.height())), 2, theme::BRASS);
            }
        });
        if let Some((id, name)) = export {
            self.export(shell, &id, &name);
        }
        if let Some(id) = open {
            match shell.store.load(&id) {
                Ok(c) => session = shell.host(c, &self.password),
                Err(e) => shell.toasts.error(e),
            }
        }
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if btn("Beispielabenteuer").icon("ringing-bell").show(ui, &mut shell.art).clicked() {
                session = shell.host(pnp_core::data::demo_campaign(), &self.password);
            }
            widgets::hint(ui, "fertig vorbereitet für einen Abend");
        });
        ui.separator();
        ui.label(egui::RichText::new("Neue Kampagne").font(head(20.0)).color(theme::INK));
        widgets::label(ui, "Name");
        ui.add(widgets::input(&mut self.name, "Die Krone im Nebel").char_limit(80));
        widgets::label(ui, "Regelwerk");
        let all = systems();
        let chosen = all.get(self.system);
        egui::ComboBox::from_id_salt("regelwerk").width(ui.available_width()).selected_text(chosen.map_or("Frei", |s| s.name.as_str())).show_ui(ui, |ui| {
            for (i, s) in all.iter().enumerate() {
                ui.selectable_value(&mut self.system, i, &s.name);
            }
            ui.selectable_value(&mut self.system, all.len(), "Frei");
        });
        widgets::hint(ui, all.get(self.system).map_or("Nur Lebenspunkte, Notizen und Würfel. Alles lässt sich später ändern.", |s| &s.desc));
        widgets::label(ui, "Raumpasswort (freiwillig)");
        ui.add(widgets::input(&mut self.password, "gilt auch beim Öffnen oben").char_limit(100));
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if btn("Anlegen & Tisch öffnen").icon("candle-light").primary().show(ui, &mut shell.art).clicked() {
                let name = if self.name.trim().is_empty() { "Neues Abenteuer" } else { self.name.trim() };
                let campaign = pnp_core::new_campaign(name, all.get(self.system).cloned());
                session = shell.host(campaign, &self.password);
            }
            #[cfg(windows)]
            if btn("Datei laden").icon("cloud-upload").show(ui, &mut shell.art).clicked() {
                if let Some(path) = rfd::FileDialog::new().add_filter("Kampagne", &["json"]).pick_file() {
                    self.load_file(shell, &path);
                }
            }
        });
        #[cfg(not(windows))]
        ui.horizontal(|ui| {
            ui.add(widgets::input(&mut self.path, "Pfad oder Datei aufs Fenster ziehen").desired_width(ui.available_width() - 150.0));
            if btn("Datei laden").icon("cloud-upload").show(ui, &mut shell.art).clicked() {
                let path = std::path::PathBuf::from(self.path.trim());
                self.load_file(shell, &path);
            }
        });
        session
    }

    fn join(&mut self, ui: &mut Ui, shell: &mut Shell) -> Option<Session> {
        widgets::title(ui, &mut shell.art, "two-shadows", "Ich spiele mit");
        ui.add_space(4.0);
        widgets::label(ui, "Einladung");
        ui.add(egui::TextEdit::multiline(&mut self.ticket).hint_text("Hier die Einladung der Spielleitung einfügen").desired_rows(4).desired_width(f32::INFINITY).margin(egui::Margin::same(9)).font(egui::FontId::monospace(12.0)));
        widgets::label(ui, "Dein Name");
        ui.add(widgets::input(&mut self.player, "So nennen dich die anderen").char_limit(40));
        widgets::label(ui, "Deine Farbe");
        widgets::swatches(ui, &mut self.color, &pnp_core::util::COLORS[..8]);
        widgets::label(ui, "Passwort (falls verlangt)");
        ui.add(widgets::input(&mut self.join_password, "").password(true).char_limit(100));
        ui.add_space(8.0);
        if btn("Am Tisch Platz nehmen").icon("wooden-chair").primary().wide().show(ui, &mut shell.art).clicked() {
            let ticket: String = self.ticket.split_whitespace().collect();
            if ticket.is_empty() {
                shell.toasts.error("Bitte füge die Einladung ein, die dir die Spielleitung geschickt hat.");
            } else if self.player.trim().is_empty() {
                shell.toasts.error("Wie sollen dich die anderen nennen?");
            } else {
                return shell.join(&ticket, self.player.trim(), &self.color, &self.join_password);
            }
        }
        ui.add_space(4.0);
        widgets::hint(ui, "Die Verbindung geht direkt zur Spielleitung, ohne Konto und ohne Portfreigabe.");
        None
    }
}
