//! Startseite: Kampagnen verwalten und hosten oder einer Runde beitreten.
use super::Shell;
use crate::session::Session;
use crate::store::{read_campaign_file, Summary};
use crate::design::{self, btn};
use crate::theme::{self, body, head};
use egui::{pos2, vec2, Align, Color32, Layout, Rect, Ui, Vec2};
use pnp_core::data::systems;
use std::path::Path;

pub struct Start {
    list: Vec<Summary>,
    page: Page,
    /// geglättete Zeigerstellung für die Tiefenwirkung
    look: Vec2,
    /// Höhe der Tafel im letzten Bild
    height: f32,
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

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Page {
    Menu,
    Lead,
    New,
    Join,
}

/// Lichter im Titelbild und im Wirtshaus: Bildstelle (0..1), Größe, Stärke.
const LANTERN: [(f32, f32, f32, f32); 2] = [(0.568, 0.794, 0.16, 0.8), (0.57, 0.88, 0.2, 0.35)];
const CANDLES: [(f32, f32, f32, f32); 9] = [
    (0.545, 0.287, 0.07, 0.5),
    (0.58, 0.242, 0.08, 0.6),
    (0.614, 0.278, 0.07, 0.5),
    (0.51, 0.4, 0.09, 0.6),
    (0.54, 0.45, 0.08, 0.6),
    (0.618, 0.486, 0.08, 0.5),
    (0.656, 0.39, 0.08, 0.6),
    (0.25, 0.42, 0.16, 0.5),
    (0.57, 0.5, 0.3, 0.3),
];

impl Start {
    pub fn new(shell: &Shell) -> Start {
        Start {
            list: shell.store.list(),
            page: Page::Menu,
            look: Vec2::ZERO,
            height: 480.0,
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

    /// Titelbild mit Tiefe: folgt sanft dem Zeiger, Lichter flackern, Dunst zieht, Glut steigt.
    fn background(&mut self, ui: &Ui) {
        let ctx = ui.ctx().clone();
        let kit = design::kit(&ctx);
        let r = ui.max_rect();
        let p = ui.painter();
        let calm = kit.reduced();
        let t = if calm { 0.0 } else { design::now(&ctx) };
        let aim = ctx.pointer_hover_pos().filter(|_| !calm).map_or(Vec2::ZERO, |m| (m - r.center()) / r.size());
        self.look += (aim - self.look) * (ctx.input(|i| i.stable_dt).min(0.1) * 2.2);
        p.rect_filled(r, 0, theme::NIGHT);
        let drift = vec2((t * 0.05).sin() as f32 * 0.22, (t * 0.037).cos() as f32 * 0.2);
        let at = vec2(0.62, 0.55) + drift * 0.5 + self.look * 0.4;
        let at = vec2(at.x.clamp(0.0, 1.0), at.y.clamp(0.0, 1.0));
        let inn = design::soft(&ctx, egui::Id::unique("wirtshaus"), self.page == Page::Join, 0.8);
        let scenes = [(&kit.pictures.title, 1.0 - inn, LANTERN.as_slice()), (&kit.pictures.tavern, inn, CANDLES.as_slice())];
        for (k, (tex, show, lights)) in scenes.into_iter().enumerate() {
            let (Some(tex), true) = (tex, show > 0.0) else { continue };
            // beim Überblenden bleibt das erste Bild stehen
            let tint = if k == 0 { Color32::WHITE } else { Color32::WHITE.gamma_multiply(show) };
            let whole = design::cover(p, tex, r, at, 1.07, tint);
            for (i, (x, y, size, power)) in lights.iter().enumerate() {
                design::candle(ui, &kit, whole.min + whole.size() * vec2(*x, *y), whole.width() * size, i as f32 * 3.1, power * show);
            }
        }
        if kit.pictures.title.is_none() {
            let c = pos2(r.right() - r.width() * 0.3, r.center().y);
            kit.shine(p, c, r.size() * 0.6, Color32::from_rgb(0xb0, 0x74, 0x2a), 0.3);
            design::sprite(p, &kit.circle, c, Vec2::splat(r.height() * 0.9), t as f32 * 0.05, design::light(theme::BRASS_HI, 0.3));
        }
        kit.fog(p, r, t, Color32::from_rgb(120, 160, 175), 0.2 * (1.0 - inn) + 0.05);
        kit.embers(p, r, t, if calm { 0 } else { 46 });
        // Ruhige dunkle Seite für die Schrift
        p.add(design::gradient_h(Rect::from_min_max(r.min, pos2(r.left() + r.width() * 0.62, r.bottom())), Color32::from_rgba_unmultiplied(4, 7, 9, 225), Color32::TRANSPARENT));
        p.add(design::gradient(Rect::from_min_max(pos2(r.left(), r.bottom() - 130.0), r.max), Color32::TRANSPARENT, Color32::from_black_alpha(170)));
        p.add(design::inner_shadow(r, 120.0, Color32::from_black_alpha(130)));
        // Nur solange jemand hinschaut
        if !calm && ctx.input(|i| i.focused && i.pointer.time_since_last_movement().min(i.time as f32) < 180.0) {
            ctx.request_repaint_after(std::time::Duration::from_millis(33));
        }
    }

    pub fn ui(&mut self, ui: &mut Ui, shell: &mut Shell) -> Option<Session> {
        let dropped: Vec<_> = ui.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).collect());
        for path in dropped {
            self.load_file(shell, &path);
            self.page = Page::Lead;
        }
        let mut session = None;
        egui::CentralPanel::default().frame(egui::Frame::new()).show(ui, |ui| {
            self.background(ui);
            let r = ui.max_rect();
            let left = (r.width() * 0.05).clamp(30.0, 90.0);
            let menu_w = 372.0;
            let menu = Rect::from_min_max(r.min + vec2(left, 0.0), pos2(r.left() + left + menu_w, r.bottom()));
            session = self.menu(&mut ui.new_child(egui::UiBuilder::new().max_rect(menu)), shell);
            if self.page != Page::Menu {
                let space = Rect::from_min_max(pos2(menu.right() + 34.0, r.top() + 14.0), r.max - vec2(24.0, 14.0));
                let w = space.width().min(580.0);
                let h = self.height.min(space.height());
                let x = space.right() - w - ((space.width() - w) * 0.35).min(120.0);
                let area = Rect::from_min_size(pos2(x, space.center().y - h / 2.0), vec2(w, h));
                let page = self.page;
                let mut child = ui.new_child(egui::UiBuilder::new().max_rect(area));
                design::slide_in(&mut child, page, vec2(70.0, 0.0), |ui| {
                    if let Some(s) = self.panel(ui, shell, space.height()) {
                        session = Some(s);
                    }
                });
            }
        });
        if self.page != Page::Menu && self.delete.is_none() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            self.page = Page::Menu;
        }
        self.confirm_delete(ui.ctx(), shell);
        session
    }

    fn menu(&mut self, ui: &mut Ui, shell: &mut Shell) -> Option<Session> {
        let mut session = None;
        let kit = design::kit(ui.ctx());
        let room = ui.available_height();
        let art = (room * 0.19).clamp(90.0, 176.0);
        let recent = self.list.iter().max_by_key(|c| c.updated).map(|c| (c.id.clone(), c.name.clone(), c.updated));
        let need = art + 300.0 + if recent.is_some() { 88.0 } else { 0.0 };
        ui.add_space(((room - need) * 0.42).max(8.0));
        ui.spacing_mut().item_spacing.y = 10.0;
        design::slide_in(ui, "logo", vec2(-40.0, 0.0), |ui| {
            let (r, _) = ui.allocate_exact_size(vec2(art, art), egui::Sense::hover());
            match &kit.pictures.logo {
                Some(tex) => {
                    kit.shade(ui.painter(), r.center() + vec2(0.0, 8.0), r.size() * 0.75, 0.8);
                    design::sprite(ui.painter(), tex, r.center(), r.size(), 0.0, Color32::WHITE);
                    // Licht wandert über das Metall
                    let f = design::fx::flicker(if kit.reduced() { 0.0 } else { design::now(ui.ctx()) }, 2.0);
                    kit.shine(&ui.painter().with_clip_rect(r.shrink(2.0)), r.center() + self.look * r.size() * 1.2, r.size() * 0.8, Color32::from_rgb(255, 190, 100), 0.3 * f);
                }
                None => shell.art.paint(ui.painter(), "dice-twenty-faces-twenty", r, theme::BRASS_HI),
            }
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 62.0), egui::Sense::hover());
            let p = ui.painter();
            let g = p.layout_no_wrap("Pen & Paper Maker".into(), head(49.0), Color32::PLACEHOLDER);
            kit.shine(p, r.center(), r.size() * vec2(0.7, 1.0), Color32::from_rgb(255, 150, 60), 0.16);
            for (d, c) in [(3.0, Color32::from_black_alpha(230)), (-1.0, Color32::from_rgb(0xff, 0xf0, 0xc8)), (0.0, Color32::from_rgb(0xe8, 0xb8, 0x62))] {
                p.galley(r.left_center() + vec2(0.0, d - g.size().y / 2.0), g.clone(), c);
            }
            ui.label(egui::RichText::new("Kerzen an, Würfel raus. Eure Welt, euer Abend.").font(body(18.0)).color(theme::INK));
        });
        design::slide_in(ui, "knöpfe", vec2(-90.0, 0.0), |ui| {
            design::divider(ui);
            if let Some((id, name, updated)) = recent {
                let r = design::card(ui, "weiter", theme::BRASS_HI, false, |ui| {
                    ui.horizontal(|ui| {
                        ui.vertical(|ui| {
                            ui.spacing_mut().item_spacing.y = 1.0;
                            ui.set_width(ui.available_width() - 58.0);
                            design::label(ui, &format!("Zuletzt am {}", date(updated)));
                            ui.add(egui::Label::new(egui::RichText::new(name).font(head(21.0)).color(theme::INK)).truncate());
                        });
                        btn("").icon("candle-light").big().primary().tip("Weiterspielen").show(ui, &mut shell.art).clicked()
                    })
                    .inner
                });
                if r {
                    session = self.open(shell, &id);
                }
            }
            let lead = matches!(self.page, Page::Lead | Page::New);
            for (page, text, icon, on) in [(Page::Lead, "Eine Runde leiten", "crown", lead), (Page::Join, "Mitspielen", "two-shadows", self.page == Page::Join)] {
                if btn(text).icon(icon).big().wide().on(on).show(ui, &mut shell.art).clicked() {
                    self.page = if on { Page::Menu } else { page };
                }
            }
            ui.add_space(2.0);
            if design::toggle(ui, &mut shell.prefs.calm, "Weniger Animationen") {
                kit.set_reduced(shell.prefs.calm);
                shell.save_prefs();
            }
        });
        if let Some(text) = self.notice.clone() {
            let gone = design::card(ui, "hinweis", theme::EMBER, false, |ui| {
                ui.horizontal(|ui| {
                    shell.art.show(ui, "hazard-sign", 22.0, theme::EMBER);
                    ui.add_sized(vec2(ui.available_width() - 44.0, 0.0), egui::Label::new(egui::RichText::new(text).color(theme::INK)).wrap());
                    btn("").icon("cross-mark").ghost().small().tip("Meldung schließen").show(ui, &mut shell.art).clicked()
                })
                .inner
            });
            if gone {
                self.notice = None;
            }
        }
        session
    }

    fn open(&self, shell: &mut Shell, id: &str) -> Option<Session> {
        match shell.store.load(id) {
            Ok(c) => shell.host(c, &self.password),
            Err(e) => {
                shell.toasts.error(e);
                None
            }
        }
    }

    fn panel(&mut self, ui: &mut Ui, shell: &mut Shell, limit: f32) -> Option<Session> {
        let mut session = None;
        let kit = design::kit(ui.ctx());
        let full = ui.max_rect();
        ui.painter().add(design::panel(&kit, full, 74.0));
        let title = match self.page {
            Page::New => "Neue Kampagne",
            Page::Join => "Platz nehmen",
            _ => "Deine Kampagnen",
        };
        let c = pos2(full.center().x, full.top() + 44.0);
        design::cloth_title(ui, &kit, c, 66.0, title);
        let inner = Rect::from_min_max(full.min + vec2(34.0, 86.0), full.max - vec2(34.0, 42.0));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(inner));
        let used = egui::ScrollArea::vertical()
            .id_salt(self.page)
            .auto_shrink([false, true])
            .show(&mut child, |ui| {
                ui.set_width(ui.available_width() - 4.0);
                session = match self.page {
                    Page::New => self.create(ui, shell),
                    Page::Join => self.join(ui, shell),
                    _ => self.campaigns(ui, shell),
                };
            })
            .content_size
            .y;
        let height = (used + 130.0).min(limit);
        if (height - self.height).abs() > 1.0 {
            self.height = height;
            ui.ctx().request_repaint();
        }
        session
    }

    fn confirm_delete(&mut self, ctx: &egui::Context, shell: &mut Shell) {
        let Some((id, name)) = self.delete.clone() else { return };
        let mut done = false;
        let open = design::window(ctx, "löschen", 380.0, "Kampagne löschen?", |ui| {
            ui.add(egui::Label::new(format!("„{name}“ mit allen Szenen und Figuren endgültig löschen?")).wrap());
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if btn("Löschen").icon("trash-can").danger().show(ui, &mut shell.art).clicked() {
                    if let Err(e) = shell.store.delete(&id) {
                        shell.toasts.error(e);
                    }
                    shell.prefs.hosts.remove(&id);
                    shell.save_prefs();
                    self.list = shell.store.list();
                    done = true;
                }
                if btn("Abbrechen").show(ui, &mut shell.art).clicked() {
                    done = true;
                }
            });
        });
        if !open || done {
            self.delete = None;
        }
    }

    fn campaigns(&mut self, ui: &mut Ui, shell: &mut Shell) -> Option<Session> {
        let mut session = None;
        // Beispielabenteuer als Bildkarte
        let kit = design::kit(ui.ctx());
        let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 138.0), egui::Sense::click());
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, "Beispielabenteuer"));
        let hot = design::soft(ui.ctx(), resp.id.with("heiß"), resp.hovered(), 0.35);
        let p = ui.painter();
        p.rect_filled(r, 0, theme::NIGHT);
        if let Some(tex) = &kit.pictures.tower {
            design::cover(p, tex, r.shrink(3.0), vec2(0.5, 0.36), 1.0 + 0.07 * hot, Color32::from_gray(200 + (55.0 * hot) as u8));
        }
        p.add(design::gradient_h(Rect::from_min_max(r.min, pos2(r.left() + r.width() * 0.62, r.bottom())), Color32::from_black_alpha(215), Color32::TRANSPARENT));
        p.add(kit.window.shape(r, 44.0, Color32::WHITE));
        if hot > 0.0 {
            p.add(kit.window.shape(r, 44.0, design::light(Color32::from_rgb(255, 190, 110), 0.4 * hot)));
        }
        let at = r.left_top() + vec2(24.0, 20.0);
        for (dy, font, color, text) in [
            (0.0, theme::bold(12.5), theme::BRASS_HI, "BEISPIELABENTEUER"),
            (17.0, head(26.0), theme::INK, "Die Glocke im Krähenmoor"),
            (50.0, body(15.0), theme::INK, "Fertig vorbereitet für einen Abend"),
        ] {
            p.text(at + vec2(0.0, dy + 1.5), egui::Align2::LEFT_TOP, text, font.clone(), Color32::from_black_alpha(220));
            p.text(at + vec2(0.0, dy), egui::Align2::LEFT_TOP, text, font, color);
        }
        let b = Rect::from_min_size(r.left_bottom() + vec2(24.0, -44.0), vec2(200.0, 32.0));
        let mut child = ui.new_child(egui::UiBuilder::new().max_rect(b));
        let start = btn("Jetzt spielen").icon("ringing-bell").small().primary().show(&mut child, &mut shell.art).clicked();
        if start || resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
            session = shell.host(super::demo_campaign(), &self.password);
        }
        ui.add_space(4.0);

        let mut open = None;
        let mut export = None;
        if self.list.is_empty() {
            design::hint(ui, "Noch keine eigene Kampagne. Lege unten deine erste an.");
        }
        egui::ScrollArea::vertical().id_salt("kampagnen").max_height(228.0).show(ui, |ui| {
            for c in &self.list {
                design::card(ui, &c.id, theme::BRASS, false, |ui| {
                    ui.horizontal(|ui| {
                        let w = ui.available_width() - 78.0;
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
            }
        });
        if let Some((id, name)) = export {
            self.export(shell, &id, &name);
        }
        if let Some(id) = open {
            session = self.open(shell, &id);
        }
        design::label(ui, "Raumpasswort (freiwillig)");
        design::field(ui, design::input(&mut self.password, "ohne Passwort offen für alle mit Einladung").char_limit(100));
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            if btn("Neue Kampagne").icon("scroll-quill").primary().show(ui, &mut shell.art).clicked() {
                self.page = Page::New;
            }
            #[cfg(windows)]
            if btn("Datei laden").icon("cloud-upload").show(ui, &mut shell.art).clicked() {
                if let Some(path) = rfd::FileDialog::new().add_filter("Kampagne", &["json"]).pick_file() {
                    self.load_file(shell, &path);
                }
            }
            #[cfg(not(windows))]
            {
                if btn("Datei laden").icon("cloud-upload").show(ui, &mut shell.art).clicked() {
                    let path = std::path::PathBuf::from(self.path.trim());
                    self.load_file(shell, &path);
                }
                design::field(ui, design::input(&mut self.path, "Pfad"));
            }
        });
        design::hint(ui, format!("Gespeichert in {}. Sichere Kampagnen ab und zu als Datei.", shell.store.dir.display()));
        session
    }

    fn create(&mut self, ui: &mut Ui, shell: &mut Shell) -> Option<Session> {
        let mut session = None;
        design::label(ui, "Name");
        design::field(ui, design::input(&mut self.name, "Die Krone im Nebel").char_limit(80));
        design::label(ui, "Regelwerk");
        let all = systems();
        let chosen = all.get(self.system).map_or("Frei", |s| s.name.as_str());
        design::combo(ui, "regelwerk", ui.available_width(), chosen, |ui| {
            for (i, s) in all.iter().enumerate() {
                ui.selectable_value(&mut self.system, i, &s.name);
            }
            ui.selectable_value(&mut self.system, all.len(), "Frei");
        });
        design::hint(ui, all.get(self.system).map_or("Nur Lebenspunkte, Notizen und Würfel. Alles lässt sich später ändern.", |s| &s.desc));
        design::label(ui, "Raumpasswort (freiwillig)");
        design::field(ui, design::input(&mut self.password, "ohne Passwort offen für alle mit Einladung").char_limit(100));
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if btn("Anlegen & Tisch öffnen").icon("candle-light").primary().show(ui, &mut shell.art).clicked() {
                let name = if self.name.trim().is_empty() { "Neues Abenteuer" } else { self.name.trim() };
                let campaign = pnp_core::new_campaign(name, all.get(self.system).cloned());
                session = shell.host(campaign, &self.password);
            }
            if btn("Zurück").show(ui, &mut shell.art).clicked() {
                self.page = Page::Lead;
            }
        });
        session
    }

    fn join(&mut self, ui: &mut Ui, shell: &mut Shell) -> Option<Session> {
        design::label(ui, "Einladung");
        let hint = "Hier die Einladung der Spielleitung einfügen";
        design::field(ui, egui::TextEdit::multiline(&mut self.ticket).hint_text(hint).desired_rows(3).desired_width(f32::INFINITY).margin(egui::Margin::same(10)).font(egui::FontId::monospace(12.0)));
        design::label(ui, "Dein Name");
        design::field(ui, design::input(&mut self.player, "So nennen dich die anderen").char_limit(40));
        design::label(ui, "Deine Farbe (auch deine Würfel)");
        ui.horizontal(|ui| {
            let kit = design::kit(ui.ctx());
            let (r, _) = ui.allocate_exact_size(vec2(62.0, 62.0), egui::Sense::hover());
            let tex = kit.die_icon(ui.ctx(), 20, 20, theme::hex(&self.color), 74.0 * ui.ctx().pixels_per_point());
            kit.shade(ui.painter(), r.center() + vec2(2.0, 12.0), vec2(34.0, 26.0), 0.8);
            design::sprite(ui.painter(), &tex, r.center(), Vec2::splat(74.0), 0.0, Color32::WHITE);
            design::swatches(ui, &mut self.color, &pnp_core::util::COLORS[..8]);
        });
        design::label(ui, "Passwort (falls verlangt)");
        design::field(ui, design::input(&mut self.join_password, "").password(true).char_limit(100));
        ui.add_space(8.0);
        if btn("Am Tisch Platz nehmen").icon("wooden-chair").big().primary().wide().show(ui, &mut shell.art).clicked() {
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
        design::hint(ui, "Die Verbindung geht direkt zur Spielleitung, ohne Konto und ohne Portfreigabe.");
        None
    }
}
