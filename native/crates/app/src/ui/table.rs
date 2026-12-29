//! Der Spieltisch: Kopfzeile, Karte mit Werkzeugen und Seitenleiste.
use super::chat::{self, Chat};
use super::figures::Figures;
use super::generator::Generator;
use super::tabletop::Tabletop;
use super::Shell;
use crate::map::{health, MapView, MeasureShape, Shape, Tool, View};
use crate::session::{Note, Session, Side};
use crate::terrain::{swatch_job, Worker};
use crate::theme::{self, body, bold, head};
use crate::widgets::{self, btn};
use egui::{vec2, Align, Align2, Color32, Key, Layout, Pos2, Rect, TextureHandle, Ui};
use pnp_core::data::{terrain, TERRAIN_GROUPS};
use pnp_core::util::fmt_num;
use pnp_core::{EventKind, LogEntry, Scene};
use pnp_net::Status;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// Reiter der Seitenleiste; spätere Etappen (Kampf, Story, KI) kommen hier dazu.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Tab {
    Chat,
    Figures,
    Table,
}

const TABS: [(Tab, &str, &str); 3] = [(Tab::Chat, "Chat", "conversation"), (Tab::Figures, "Figuren", "meeple"), (Tab::Table, "Tisch", "two-shadows")];
const ROLL_MS: u128 = 2800;

struct Swatches {
    worker: Worker,
    tex: HashMap<char, TextureHandle>,
    asked: std::collections::HashSet<char>,
}

pub struct Table {
    session: Session,
    map: MapView,
    /// angeschaute Szene (nur Spielleitung kann abweichen)
    view: String,
    follow: bool,
    tab: Tab,
    chat: Chat,
    figures: Figures,
    tabletop: Tabletop,
    generator: Option<Generator>,
    swatches: Swatches,
    roll: Option<(LogEntry, Instant)>,
    unread: usize,
    leave: bool,
    /// Kartenfläche des letzten Bildes
    area: Rect,
    ticket_saved: bool,
}

impl Table {
    pub fn new(ctx: &egui::Context, session: Session) -> Table {
        Table {
            session,
            map: MapView::new(ctx),
            view: String::new(),
            follow: true,
            tab: Tab::Chat,
            chat: Chat::new(),
            figures: Figures::default(),
            tabletop: Tabletop::default(),
            generator: None,
            swatches: Swatches { worker: Worker::new(ctx.clone()), tex: HashMap::new(), asked: Default::default() },
            roll: None,
            unread: 0,
            leave: false,
            area: Rect::ZERO,
            ticket_saved: false,
        }
    }

    pub fn close(&mut self, shell: &mut Shell) {
        self.session.autosave(true, |c| shell.store.save(c));
        self.session.stop();
    }

    fn poll(&mut self, ctx: &egui::Context, shell: &mut Shell) -> Option<String> {
        let mut ended = None;
        for note in self.session.poll() {
            match note {
                Note::Error(e) => shell.toasts.error(e),
                Note::Ended(t) => ended = Some(t),
                Note::Event(kind) => self.event(kind),
            }
        }
        // Im lokalen Modus (Tests) liegt die Einladung zusätzlich als Datei bereit.
        if let Side::Host(h) = &self.session.side {
            if shell.mode == pnp_net::Mode::Loopback && !self.ticket_saved && !h.ticket.is_empty() {
                self.ticket_saved = std::fs::write(shell.store.dir.join("einladung.txt"), &h.ticket).is_ok();
            }
        }
        if let Some(wait) = self.session.autosave(false, |c| shell.store.save(c)) {
            ctx.request_repaint_after(wait);
        }
        ended
    }

    fn event(&mut self, kind: EventKind) {
        match kind {
            EventKind::Ping { x, y, name, color, .. } => self.map.ping(x, y, &color, &name),
            EventKind::Focus { x, y } => {
                self.follow = true;
                self.map.focus(x, y);
            }
            EventKind::Roll { id, .. } => {
                if let Some(e) = self.session.state.log.get(&id) {
                    self.roll = Some((e.clone(), Instant::now()));
                }
                if self.tab != Tab::Chat {
                    self.unread += 1;
                }
            }
            // Handouts, Geräusche und KI-Figuren kommen in späteren Etappen.
            _ => {}
        }
    }

    fn dispatch(&mut self, ctx: &egui::Context, shell: &mut Shell, actions: Vec<Value>) {
        if actions.is_empty() {
            return;
        }
        for a in actions {
            self.session.dispatch(a);
        }
        // Ereignisse (Würfel, Ping) gleich anzeigen
        self.poll(ctx, shell);
        ctx.request_repaint();
    }

    /// Ganzes Bild; Some = zurück zur Startseite, mit Meldung.
    pub fn ui(&mut self, ui: &mut Ui, shell: &mut Shell) -> Option<Option<String>> {
        let ctx = ui.ctx().clone();
        if let Some(reason) = self.poll(&ctx, shell) {
            self.close(shell);
            return Some(Some(reason));
        }
        if !self.session.ready {
            return self.waiting(ui, shell).then(|| {
                self.close(shell);
                None
            });
        }
        if self.follow || !self.session.state.scenes.contains_key(&self.view) {
            self.view = self.session.state.scene.clone();
            self.follow = true;
        }
        let mut out = Vec::new();
        self.header(ui, shell, &mut out);
        self.side(ui, shell, &mut out);
        self.board(ui, shell, &mut out);
        if let Some(mut g) = self.generator.take() {
            let mut view = self.view.clone();
            let open = g.show(&ctx, shell, &self.session, &mut view, &mut out);
            if view != self.view {
                self.view = view;
                self.follow = false;
            }
            if open {
                self.generator = Some(g);
            } else {
                self.map.fit();
            }
        }
        let leave = self.confirm_leave(&ctx, shell);
        if !leave && self.generator.is_none() {
            self.keys(&ctx, &mut out);
        }
        self.dispatch(&ctx, shell, out);
        if leave {
            self.close(shell);
            return Some(None);
        }
        None
    }

    fn waiting(&mut self, ui: &mut Ui, shell: &mut Shell) -> bool {
        let mut cancel = false;
        egui::CentralPanel::default().show(ui, |ui| {
            ui.vertical_centered(|ui| {
                ui.add_space(ui.available_height() * 0.3);
                shell.art.show(ui, "candle-light", 72.0, theme::BRASS_HI);
                let (title, text) = match &self.session.side {
                    Side::Client(c) => match &c.status {
                        Status::Reconnecting { reason } => ("Noch keine Verbindung", reason.clone()),
                        _ => ("Du klopfst an die Tür …", "Die Verbindung zur Spielleitung wird aufgebaut.".to_string()),
                    },
                    Side::Host(_) => ("Einen Moment …", String::new()),
                };
                ui.label(egui::RichText::new(title).font(head(30.0)).color(theme::INK));
                ui.label(egui::RichText::new(text).font(body(16.0)).color(theme::INK_2));
                ui.add_space(12.0);
                if btn("Abbrechen").show(ui, &mut shell.art).clicked() {
                    cancel = true;
                }
            });
        });
        ui.ctx().request_repaint_after(Duration::from_millis(500));
        cancel
    }

    fn header(&mut self, ui: &mut Ui, shell: &mut Shell, out: &mut Vec<Value>) {
        let gm = self.session.is_gm();
        let frame = egui::Frame::new().fill(theme::WOOD).inner_margin(egui::Margin::symmetric(12, 0));
        egui::Panel::top("kopf").resizable(false).exact_size(52.0).frame(frame).show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                shell.art.show(ui, "dice-twenty-faces-twenty", 28.0, theme::BRASS);
                ui.add(egui::Label::new(egui::RichText::new(&self.session.state.name).font(head(21.0)).color(theme::INK)).truncate());
                ui.add_space(10.0);
                let state = &self.session.state;
                if gm {
                    let current = state.scenes.get(&self.view).map_or(String::new(), |s| s.name.clone());
                    let mut pick = self.view.clone();
                    egui::ComboBox::from_id_salt("szene").width(200.0).truncate().selected_text(current).show_ui(ui, |ui| {
                        for (id, sc) in &state.scenes {
                            let mark = if *id == state.scene { "  ● Gruppe" } else { "" };
                            ui.selectable_value(&mut pick, id.clone(), format!("{}{mark}", sc.name));
                        }
                    });
                    if pick != self.view {
                        self.follow = pick == state.scene;
                        self.view = pick;
                    }
                    if btn("Neue Karte").icon("treasure-map").small().show(ui, &mut shell.art).clicked() {
                        self.generator = Some(Generator::new(ui.ctx()));
                    }
                    if self.view != state.scene && btn("Für alle zeigen").icon("eyeball").small().primary().show(ui, &mut shell.art).clicked() {
                        out.push(json!({ "type": "scene.activate", "id": self.view }));
                        self.follow = true;
                    }
                } else if let Some(sc) = state.scenes.get(&self.view) {
                    ui.label(egui::RichText::new(&sc.name).font(body(16.0)).color(theme::INK_2));
                }
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if btn("").icon("exit-door").ghost().tip("Tisch verlassen").show(ui, &mut shell.art).clicked() {
                        self.leave = true;
                    }
                    let (color, text) = match &self.session.side {
                        Side::Host(h) => {
                            let n = self.session.state.players.values().filter(|p| p.online).count();
                            let text = if h.ticket.is_empty() {
                                "Tisch wird geöffnet …".to_string()
                            } else if n == 1 {
                                "1 Mitspieler".to_string()
                            } else {
                                format!("{n} Mitspieler")
                            };
                            (if h.ticket.is_empty() { theme::BRASS } else { theme::MOSS }, text)
                        }
                        Side::Client(c) => match &c.status {
                            Status::Online { .. } => (theme::MOSS, "Verbunden".to_string()),
                            Status::Reconnecting { .. } => (theme::EMBER, "Verbindung weg, neuer Versuch …".to_string()),
                            _ => (theme::BRASS, "Verbinde …".to_string()),
                        },
                    };
                    if let Side::Host(h) = &self.session.side {
                        let (icon, tip, tint) = if h.save_failed {
                            ("hazard-sign", "Speichern ist fehlgeschlagen", theme::EMBER)
                        } else if self.session.unsaved() {
                            ("scroll-unfurled", "Speichert …", theme::INK_2)
                        } else {
                            ("check-mark", "Gespeichert", theme::MOSS)
                        };
                        let (r, resp) = ui.allocate_exact_size(vec2(20.0, 20.0), egui::Sense::hover());
                        shell.art.paint(ui.painter(), icon, r.shrink(2.0), tint);
                        resp.on_hover_text(tip);
                        if btn("Einladung kopieren").icon("share").small().primary().enabled(!h.ticket.is_empty()).show(ui, &mut shell.art).clicked() {
                            ui.ctx().copy_text(h.ticket.clone());
                            shell.toasts.info("Einladung kopiert.");
                        }
                    }
                    ui.label(egui::RichText::new(text).font(body(14.0)).color(theme::INK_2));
                    let (r, _) = ui.allocate_exact_size(vec2(10.0, 10.0), egui::Sense::hover());
                    ui.painter().circle_filled(r.center(), 4.5, color);
                });
            });
        });
    }

    fn side(&mut self, ui: &mut Ui, shell: &mut Shell, out: &mut Vec<Value>) {
        let frame = egui::Frame::new().fill(theme::PANEL);
        egui::Panel::right("seite").resizable(false).exact_size(380.0).frame(frame).show(ui, |ui| {
            ui.spacing_mut().item_spacing.y = 4.0;
            ui.add_space(6.0);
            ui.horizontal(|ui| {
                ui.add_space(8.0);
                for (tab, name, icon) in TABS {
                    let text = if tab == Tab::Chat && self.unread > 0 { format!("{name} ({})", self.unread) } else { name.to_string() };
                    if btn(&text).icon(icon).ghost().on(self.tab == tab).show(ui, &mut shell.art).clicked() {
                        self.tab = tab;
                    }
                }
            });
            ui.separator();
            match self.tab {
                Tab::Chat => {
                    self.unread = 0;
                    self.chat.ui(ui, shell, &self.session, out);
                }
                Tab::Figures => self.figures.ui(ui, shell, &self.session, out),
                Tab::Table => self.tabletop.ui(ui, shell, &self.session, out),
            }
        });
    }

    fn board(&mut self, ui: &mut Ui, shell: &mut Shell, out: &mut Vec<Value>) {
        let ctx = ui.ctx().clone();
        egui::CentralPanel::default().frame(egui::Frame::new().fill(theme::VOID)).show(ui, |ui| {
            let gm = self.session.is_gm();
            let Some(sc) = self.session.state.scenes.get(&self.view) else {
                ui.centered_and_justified(|ui| widgets::hint(ui, "Die Spielleitung hat noch keine Szene gezeigt."));
                return;
            };
            if !gm && matches!(self.map.opts.tool, Tool::Paint | Tool::Fog) {
                self.map.opts.tool = Tool::Select;
            }
            let view = View { state: &self.session.state, scene: sc, me: self.session.me(), gm };
            let resp = self.map.show(ui, &mut shell.art, &view, out);
            self.area = resp.rect;
        });
        let area = self.area;
        if area.width() < 50.0 {
            return;
        }
        self.toolbar(&ctx, shell, area);
        self.tool_options(&ctx, shell, area, out);
        self.view_controls(&ctx, shell, area);
        self.players_and_banner(&ctx, shell, area, out);
        self.selection_card(&ctx, shell, area, out);
        self.roll_overlay(&ctx, area);
    }

    fn overlay(ctx: &egui::Context, id: &str, pivot: Align2, pos: Pos2, add: impl FnOnce(&mut Ui)) {
        egui::Area::new(egui::Id::unique(id)).order(egui::Order::Middle).pivot(pivot).fixed_pos(pos).show(ctx, add);
    }

    fn toolbar(&mut self, ctx: &egui::Context, shell: &mut Shell, area: Rect) {
        let gm = self.session.is_gm();
        Self::overlay(ctx, "werkzeuge", Align2::LEFT_TOP, area.left_top() + vec2(10.0, 10.0), |ui| {
            widgets::frame(ui, 6, |ui| {
                ui.spacing_mut().item_spacing.y = 3.0;
                for (tool, name, icon, _, gm_only) in Tool::ALL {
                    if gm_only && !gm {
                        continue;
                    }
                    if btn("").icon(icon).ghost().on(self.map.opts.tool == tool).tip(name).show(ui, &mut shell.art).clicked() {
                        self.map.opts.tool = tool;
                    }
                }
            });
        });
    }

    fn tool_options(&mut self, ctx: &egui::Context, shell: &mut Shell, area: Rect, out: &mut Vec<Value>) {
        let tool = self.map.opts.tool;
        if !matches!(tool, Tool::Paint | Tool::Fog | Tool::Measure) {
            return;
        }
        let Some(sc) = self.session.state.scenes.get(&self.view) else { return };
        let done: Vec<_> = self.swatches.worker.poll().collect();
        for (k, img) in done {
            if let Some(ch) = char::from_u32(k as u32) {
                self.swatches.tex.insert(ch, ctx.load_texture("muster", img, egui::TextureOptions::LINEAR));
            }
        }
        let shapes = [(Shape::Brush, "Pinsel"), (Shape::Rect, "Rechteck"), (Shape::Fill, "Füllen")];
        Self::overlay(ctx, "werkzeugoptionen", Align2::LEFT_TOP, area.left_top() + vec2(66.0, 10.0), |ui| {
            widgets::frame(ui, 10, |ui| {
                ui.set_width(236.0);
                let o = &mut self.map.opts;
                match tool {
                    Tool::Paint => {
                        widgets::segmented(ui, &mut o.paint_shape, &shapes);
                        if o.paint_shape == Shape::Brush {
                            ui.add(egui::Slider::new(&mut o.paint_size, 1..=12).text("Breite"));
                        }
                        egui::ScrollArea::vertical().max_height((area.height() - 190.0).max(120.0)).show(ui, |ui| {
                            for group in TERRAIN_GROUPS {
                                widgets::label(ui, group);
                                ui.horizontal_wrapped(|ui| {
                                    ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
                                    for (&ch, t) in terrain().iter().filter(|(_, t)| t.group == group) {
                                        let (r, resp) = ui.allocate_exact_size(vec2(34.0, 34.0), egui::Sense::click());
                                        if ui.is_rect_visible(r) {
                                            if self.swatches.asked.insert(ch) {
                                                self.swatches.worker.request(swatch_job(u64::from(u32::from(ch)), ch, 32));
                                            }
                                            match self.swatches.tex.get(&ch) {
                                                Some(tex) => {
                                                    ui.painter().image(tex.id(), r, Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
                                                }
                                                None => {
                                                    ui.painter().rect_filled(r, 0, theme::hex(&t.c[0]));
                                                }
                                            }
                                            let line = if o.terrain == ch { egui::Stroke::new(2.5, theme::BRASS_HI) } else { egui::Stroke::new(1.0, theme::LINE) };
                                            ui.painter().rect_stroke(r, 2, line, egui::StrokeKind::Outside);
                                        }
                                        if resp.on_hover_text(&t.name).clicked() {
                                            o.terrain = ch;
                                        }
                                    }
                                });
                            }
                        });
                        let name = terrain().get(&o.terrain).map_or("", |t| t.name.as_str());
                        widgets::hint(ui, format!("{name} · Alt-Klick nimmt Gelände auf"));
                    }
                    Tool::Fog => {
                        widgets::label(ui, "Nebel in dieser Szene");
                        let modes = [("off", "Aus"), ("manual", "Von Hand aufdecken"), ("auto", "Automatisch nach Sicht")];
                        let current = modes.iter().find(|m| m.0 == sc.fog.mode).map_or("Aus", |m| m.1);
                        egui::ComboBox::from_id_salt("nebelart").width(ui.available_width()).selected_text(current).show_ui(ui, |ui| {
                            for (id, name) in modes {
                                if ui.selectable_label(sc.fog.mode == id, name).clicked() {
                                    out.push(json!({ "type": "set", "path": ["scenes", sc.id, "fog", "mode"], "value": id }));
                                }
                            }
                        });
                        widgets::label(ui, "Pinsel wirkt");
                        widgets::segmented(ui, &mut o.fog_reveal, &[(true, "Aufdecken"), (false, "Verdecken")]);
                        widgets::label(ui, "Malweise");
                        widgets::segmented(ui, &mut o.fog_shape, &shapes);
                        if o.fog_shape == Shape::Brush {
                            ui.add(egui::Slider::new(&mut o.fog_size, 1..=12).text("Breite"));
                        }
                        ui.horizontal(|ui| {
                            for (name, on) in [("Alles aufdecken", true), ("Alles verdecken", false)] {
                                if btn(name).small().show(ui, &mut shell.art).clicked() {
                                    out.push(json!({ "type": "fog.all", "scene": sc.id, "on": on }));
                                }
                            }
                        });
                        if sc.fog.mode == "off" {
                            widgets::hint(ui, "Der Nebel ist aus. Wähle oben eine Art, damit er wirkt.");
                        }
                    }
                    _ => {
                        widgets::label(ui, "Form");
                        widgets::segmented(ui, &mut o.measure, &[(MeasureShape::Line, "Linie"), (MeasureShape::Circle, "Kreis"), (MeasureShape::Cone, "Kegel"), (MeasureShape::Square, "Quadrat")]);
                        widgets::hint(ui, "Ziehen misst. Umschalten ohne Einrasten mit Alt.");
                    }
                }
            });
        });
    }

    fn view_controls(&mut self, ctx: &egui::Context, shell: &mut Shell, area: Rect) {
        Self::overlay(ctx, "ansicht", Align2::LEFT_BOTTOM, area.left_bottom() + vec2(10.0, -10.0), |ui| {
            widgets::frame(ui, 5, |ui| {
                ui.horizontal(|ui| {
                    if btn("").icon("expand").ghost().small().tip("Ganze Karte zeigen (0)").show(ui, &mut shell.art).clicked() {
                        self.map.fit();
                    }
                    if btn(" + ").ghost().small().tip("Vergrößern (+)").show(ui, &mut shell.art).clicked() {
                        self.map.zoom_by(1.25);
                    }
                    if btn(" − ").ghost().small().tip("Verkleinern (−)").show(ui, &mut shell.art).clicked() {
                        self.map.zoom_by(0.8);
                    }
                });
            });
        });
    }

    /// Oben Mitte: Hinweise und wer am Tisch sitzt.
    fn players_and_banner(&mut self, ctx: &egui::Context, shell: &mut Shell, area: Rect, out: &mut Vec<Value>) {
        let state = &self.session.state;
        let gm = self.session.is_gm();
        let elsewhere = gm && self.view != state.scene;
        let me = self.session.me();
        let no_hero = !gm && !state.chars.values().any(|c| c.owners.get(me) == Some(&true));
        let online: Vec<(&str, &str)> = state.players.values().filter(|p| p.online).map(|p| (p.name.as_str(), p.color.as_str())).collect();
        let top = egui::pos2(area.center().x, area.top() + 10.0);
        let mut below = 0.0;
        if !online.is_empty() && !matches!(self.map.opts.tool, Tool::Paint | Tool::Fog) {
            below = 38.0;
            Self::overlay(ctx, "am_tisch", Align2::CENTER_TOP, top, |ui| {
                egui::Frame::new().fill(Color32::from_black_alpha(190)).corner_radius(14).inner_margin(egui::Margin::symmetric(12, 4)).show(ui, |ui| {
                    ui.horizontal(|ui| {
                        for (name, color) in &online {
                            let (r, _) = ui.allocate_exact_size(vec2(10.0, 10.0), egui::Sense::hover());
                            ui.painter().circle_filled(r.center(), 5.0, theme::hex(color));
                            ui.label(egui::RichText::new(*name).font(bold(13.5)).color(theme::INK));
                        }
                    });
                });
            });
        }
        if !elsewhere && !(no_hero && self.tab != Tab::Figures) {
            return;
        }
        Self::overlay(ctx, "banner", Align2::CENTER_TOP, top + vec2(0.0, below), |ui| {
            ui.vertical_centered(|ui| {
                if elsewhere {
                    widgets::frame(ui, 8, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new("Die Gruppe ist noch woanders.").font(body(15.0)));
                            if btn("Alle hierher holen").small().primary().show(ui, &mut shell.art).clicked() {
                                out.push(json!({ "type": "scene.activate", "id": self.view }));
                                self.follow = true;
                            }
                            if btn("Zurück").small().show(ui, &mut shell.art).clicked() {
                                self.follow = true;
                            }
                        });
                    });
                }
                if no_hero && self.tab != Tab::Figures {
                    widgets::frame(ui, 8, |ui| {
                        ui.horizontal(|ui| {
                            ui.label(egui::RichText::new("Du hast noch keine Figur.").font(body(15.0)));
                            if btn("Figur wählen").icon("meeple").small().primary().show(ui, &mut shell.art).clicked() {
                                self.tab = Tab::Figures;
                            }
                        });
                    });
                }
            });
        });
    }

    fn selection_card(&mut self, ctx: &egui::Context, shell: &mut Shell, area: Rect, out: &mut Vec<Value>) {
        let state = &self.session.state;
        let Some(sc): Option<&Scene> = state.scenes.get(&self.view) else { return };
        if self.map.selection.len() != 1 {
            return;
        }
        let Some(t) = self.map.selection.iter().next().and_then(|id| sc.tokens.get(id)) else { return };
        if t.layer == "prop" && t.info.is_empty() {
            return;
        }
        let gm = self.session.is_gm();
        let c = state.chars.get(&t.char);
        let mine = gm || c.is_some_and(|c| c.owners.get(self.session.me()) == Some(&true));
        Self::overlay(ctx, "auswahl", Align2::RIGHT_BOTTOM, area.right_bottom() + vec2(-10.0, -10.0), |ui| {
            widgets::frame(ui, 10, |ui| {
                ui.set_width(232.0);
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(48.0, 48.0), egui::Sense::hover());
                    shell.art.face(ui.painter(), &t.art, &t.color, &t.name, rect);
                    ui.vertical(|ui| {
                        let name = if t.name.is_empty() { "Figur" } else { &t.name };
                        ui.add(egui::Label::new(egui::RichText::new(name).font(head(19.0)).color(theme::INK)).wrap());
                        if t.hidden {
                            ui.label(egui::RichText::new("für Spieler versteckt").font(body(12.5)).color(theme::INK_2));
                        }
                    });
                });
                if let (Some(c), Some((cur, max))) = (c, health(state, &t.char)) {
                    let field = state.system.fields.iter().filter(|f| f.kind == "bar").find(|f| matches!(pnp_core::field_value(state, &c.id, &f.id), Some(pnp_core::FieldValue::Bar { cur: x, max: y }) if x == cur && y == max));
                    ui.horizontal(|ui| {
                        let step = |d: f64, out: &mut Vec<Value>| {
                            if let Some(f) = field {
                                out.push(json!({ "type": "char.set", "id": c.id, "path": ["values", f.id, "cur"], "value": cur + d }));
                            }
                        };
                        if mine && btn("−").small().show(ui, &mut shell.art).clicked() {
                            step(-1.0, out);
                        }
                        let (r, _) = ui.allocate_exact_size(vec2(if mine { 160.0 } else { 224.0 }, 20.0), egui::Sense::hover());
                        ui.painter().rect_filled(r, 3, theme::FIELD);
                        let f = (cur / max).clamp(0.0, 1.0) as f32;
                        let color = if f > 0.6 { theme::MOSS } else if f > 0.3 { theme::BRASS } else { theme::EMBER };
                        ui.painter().rect_filled(Rect::from_min_size(r.min, vec2(r.width() * f, r.height())), 3, color.gamma_multiply(0.75));
                        ui.painter().text(r.center(), Align2::CENTER_CENTER, format!("{} / {}", fmt_num(cur), fmt_num(max)), bold(13.0), Color32::WHITE);
                        if mine && btn("+").small().show(ui, &mut shell.art).clicked() {
                            step(1.0, out);
                        }
                    });
                }
                let conds: Vec<&str> = state.system.conditions.iter().filter(|d| t.conds.get(&d.id) == Some(&true)).map(|d| d.name.as_str()).collect();
                if !conds.is_empty() {
                    widgets::hint(ui, conds.join(", "));
                }
                if !t.info.is_empty() {
                    widgets::hint(ui, t.info.clone());
                }
            });
        });
    }

    /// Kurz eingeblendeter Wurf über der Karte.
    fn roll_overlay(&mut self, ctx: &egui::Context, area: Rect) {
        let Some((e, at)) = &self.roll else { return };
        let age = at.elapsed().as_millis();
        let Some(r) = e.roll.as_ref().filter(|_| age < ROLL_MS) else {
            self.roll = None;
            return;
        };
        let rolling = age < 450;
        egui::Area::new(egui::Id::unique("wurf")).order(egui::Order::Foreground).pivot(Align2::CENTER_CENTER).fixed_pos(area.center() - vec2(0.0, area.height() * 0.18)).interactable(false).show(ctx, |ui| {
            egui::Frame::new().fill(Color32::from_rgba_unmultiplied(14, 18, 18, 236)).stroke((1.5, theme::BRASS)).corner_radius(10).inner_margin(16).show(ui, |ui| {
                ui.vertical_centered(|ui| {
                    let dice: Vec<_> = chat::dice(r).take(10).collect();
                    let width = (dice.len() as f32 * 58.0).max(220.0);
                    ui.set_width(width);
                    let label = if !e.text.is_empty() { e.text.clone() } else { r.label.clone().unwrap_or_else(|| pnp_core::dice::pretty(&r.formula)) };
                    ui.label(egui::RichText::new(format!("{}: {label}", e.name)).font(body(15.0)).color(theme::INK_2));
                    let (row, _) = ui.allocate_exact_size(vec2(width, 56.0), egui::Sense::hover());
                    ui.spacing_mut().item_spacing.y = 0.0;
                    let x0 = row.center().x - (dice.len() as f32 - 1.0) * 29.0;
                    for (i, (sides, d)) in dice.iter().enumerate() {
                        let n = match sides {
                            pnp_core::dice::Sides::N(n) => *n,
                            pnp_core::dice::Sides::F(_) => 6,
                        };
                        let value = if rolling { (age / 60 + i as u128 * 7) as i64 % i64::from(n.max(1)) + 1 } else { d.v };
                        let c = egui::pos2(x0 + i as f32 * 58.0, row.center().y);
                        chat::die_shape(ui.painter(), c, 27.0, n, &chat::face(sides, value), if d.drop { theme::LINE_2 } else { theme::BRASS_HI }, if d.drop { 0.5 } else { 1.0 });
                    }
                    if !rolling {
                        let color = match (r.ok, r.crit.as_deref()) {
                            (Some(true), _) | (_, Some("hit")) => theme::MOSS,
                            (Some(false), _) | (_, Some("miss")) => theme::EMBER,
                            _ => theme::BRASS_HI,
                        };
                        ui.label(egui::RichText::new(chat::num(r.total)).font(head(44.0)).color(color));
                        if !chat::verdict(r).is_empty() {
                            ui.label(egui::RichText::new(chat::verdict(r)).font(bold(16.0)).color(color));
                        }
                    } else {
                        ui.add_space(52.0);
                    }
                });
            });
        });
        ctx.request_repaint_after(Duration::from_millis(if rolling { 50 } else { 200 }));
    }

    fn confirm_leave(&mut self, ctx: &egui::Context, shell: &mut Shell) -> bool {
        if !self.leave {
            return false;
        }
        let mut leave = false;
        let modal = egui::Modal::new(egui::Id::unique("verlassen")).show(ctx, |ui| {
            ui.set_width(360.0);
            widgets::title(ui, &mut shell.art, "exit-door", "Tisch verlassen?");
            let text = if self.session.is_gm() { "Die Runde endet für alle. Der Spielstand ist gespeichert." } else { "Du kannst jederzeit mit derselben Einladung zurückkommen." };
            ui.add(egui::Label::new(text).wrap());
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if btn("Verlassen").primary().show(ui, &mut shell.art).clicked() {
                    leave = true;
                }
                if btn("Bleiben").show(ui, &mut shell.art).clicked() {
                    ui.close();
                }
            });
        });
        if modal.should_close() || leave {
            self.leave = false;
        }
        leave
    }

    fn keys(&mut self, ctx: &egui::Context, out: &mut Vec<Value>) {
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        let gm = self.session.is_gm();
        let pressed = |k: Key| ctx.input(|i| i.key_pressed(k) && !i.modifiers.command);
        for (tool, _, _, key, gm_only) in Tool::ALL {
            if pressed(key) && (gm || !gm_only) {
                self.map.opts.tool = tool;
            }
        }
        if pressed(Key::Num0) {
            self.map.fit();
        }
        if pressed(Key::Plus) || pressed(Key::Equals) {
            self.map.zoom_by(1.25);
        }
        if pressed(Key::Minus) {
            self.map.zoom_by(0.8);
        }
        let Some(sc) = self.session.state.scenes.get(&self.view) else { return };
        if self.map.selection.is_empty() {
            return;
        }
        if pressed(Key::Escape) {
            self.map.selection.clear();
            return;
        }
        if gm && (pressed(Key::Delete) || pressed(Key::Backspace)) {
            let ids: Vec<&String> = self.map.selection.iter().collect();
            out.push(json!({ "type": "tokens.del", "scene": sc.id, "ids": ids }));
        }
        for (key, dx, dy) in [(Key::ArrowLeft, -1.0, 0.0), (Key::ArrowRight, 1.0, 0.0), (Key::ArrowUp, 0.0, -1.0), (Key::ArrowDown, 0.0, 1.0)] {
            if pressed(key) {
                let moves: serde_json::Map<String, Value> = self
                    .map
                    .selection
                    .iter()
                    .filter_map(|id| sc.tokens.get(id))
                    .filter(|t| !t.locked)
                    .map(|t| (t.id.clone(), json!([(t.x + dx).clamp(0.5, sc.w as f64 - 0.5), (t.y + dy).clamp(0.5, sc.h as f64 - 0.5)])))
                    .collect();
                if gm {
                    out.push(json!({ "type": "tokens.move", "scene": sc.id, "moves": moves }));
                } else if let Some((id, p)) = moves.iter().next() {
                    out.push(json!({ "type": "token.move", "scene": sc.id, "id": id, "x": p[0], "y": p[1] }));
                }
            }
        }
    }
}
