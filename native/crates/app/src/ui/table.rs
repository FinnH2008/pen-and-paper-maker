//! Der Spieltisch: Kopfzeile, Karte mit Werkzeugen und Seitenleiste.
use super::chat::{self, Chat};
use super::dialoge::Dialoge;
use super::handel::{Handel, Trade};
use super::erzaehlt::Erzaehlt;
use super::gespraech::Gespraech;
use super::taten::Taten;
use super::vorhaben::Vorhaben;
use super::regie::Regie;
use super::schatz::Schatz;
use super::geben::{Geben, Wish as ItemWish};
use crate::map::place::{Placing, Put};
use egui::ViewportId;
use pnp_core::state::Place;
use super::zeichnen::Zeichnen;
use super::fenster::{self, Fenster, Panel, Stage};
use super::figuren::Figuren;
use super::generator::Generator;
use super::kampf::Kampf;
use super::karten::{Karten, Wish};
use super::klang::{self, Soundboard};
use super::ki::Ki;
use super::notizen::Notizen;
use super::proben::Proben;
use super::spielersicht::Spielersicht;
use super::stimmen::Stimmen;
use super::story::Story;
use super::handouts::Handouts;
use super::logbuch::Logbuch;
use super::regeln::Regeln;
use super::tafeln::Tafeln;
use super::tabletop::Tabletop;
use super::wege;
use super::welt::{self, Welt};
use super::Shell;
use crate::map::{health, sketch::pen_options, MapView, MeasureShape, Shape, Tool, View};
use crate::session::{Note, Session, Side};
use crate::terrain::{swatch_job, Worker};
use crate::theme::{self, body, head};
use crate::design::{self as widgets, btn, dice3d::Die, math, roll::{Caption, Cast, Mood, RollShow}};
use egui::{vec2, Align, Align2, Color32, Key, Layout, Pos2, Rect, TextureHandle, Ui};
use pnp_core::data::{terrain, TERRAIN_GROUPS};
use pnp_core::util::fmt_num;
use pnp_core::{EventKind, LogEntry, Scene};
use pnp_net::Status;
use serde_json::{json, Value};
use std::collections::HashMap;
use std::time::Duration;

#[path = "table_fuehrung.rs"]
mod fuehrung_tisch;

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
    /// Ansicht: Spielen, Vorbereiten, Welt
    stage: Stage,
    /// gewählter Reiter beim Spielen und beim Vorbereiten
    tab: Panel,
    prep: Panel,
    windows: Fenster,
    /// Schriftrolle: Charaktererstellung und Bogen
    sheet: crate::sheet::Scroll,
    notes: Notizen,
    maps: Karten,
    sight: Spielersicht,
    /// Spielersicht als schwebendes Fenster
    sight_float: bool,
    /// Geräusche, Soundboard-Dateien und Musik, wie sie hier zu hören sind
    sound: crate::sound::Player,
    soundboard: Soundboard,
    /// Soundboard als schwebendes Fenster
    sound_float: bool,
    heard: u64,
    chat: Chat,
    /// Items, eigene Zeichnungen und die Fenster aus dem Rechtsklick-Menü
    treasure: Schatz,
    sketch: Zeichnen,
    /// Fenster „Geben …“ samt dem Fenster, in dem es aufgerufen wurde
    giving: Option<(Geben, ViewportId)>,
    /// bis zu dieser Protokollnummer sind Meldungen gezeigt
    seen_log: Option<i64>,
    dialogs: Dialoge,
    trade: Handel,
    shop: super::laden::Laden,
    /// Gespräch mit einer Figur; Story-Karte und Handzettel für Mitspieler
    talk: Gespraech,
    deeds: Taten,
    deed: Vorhaben,
    tale: Erzaehlt,
    regie: Regie,
    figures: Figuren,
    fight: Kampf,
    checks: Proben,
    story: Story,
    handouts: Handouts,
    journal: Logbuch,
    tables: Tafeln,
    rules: Regeln,
    ai: Ki,
    voices: Stimmen,
    tabletop: Tabletop,
    generator: Option<Generator>,
    world: Welt,
    swatches: Swatches,
    roll: Option<RollShow>,
    /// Kampfwürfe liegen unten, damit die Karte mit dem Effekt frei bleibt
    roll_low: bool,
    /// verlassen: nur noch zeichnen, bis das Tor zu ist
    closed: bool,
    unread: usize,
    leave: bool,
    /// Ansicht und Reiter vor der Führung
    before_tour: Option<(Stage, Panel, Panel)>,
    /// Kartenfläche des letzten Bildes
    area: Rect,
    ticket_saved: bool,
}

/// Aus dem Protokolleintrag wird ein Wurf auf dem Tisch.
fn show_of(e: &LogEntry) -> Option<RollShow> {
    let r = e.roll.as_ref()?;
    let mood = chat::mood(r);
    let mut cast = Vec::new();
    for (sides, d) in chat::dice(r) {
        let star = matches!((mood, d.v), (Mood::Triumph, 20) | (Mood::Doom, 1)) && !d.drop && matches!(sides, pnp_core::dice::Sides::N(20));
        let one = |die| Cast { die, drop: d.drop, star };
        match sides {
            pnp_core::dice::Sides::N(100) => cast.extend(Die::percent(d.v).map(one)),
            pnp_core::dice::Sides::N(n) => cast.push(one(Die::new(*n, d.v))),
            pnp_core::dice::Sides::F(_) => cast.push(one(Die::fate(d.v))),
        }
    }
    if !cast.iter().any(|c| c.star) {
        if let Some(c) = cast.iter_mut().find(|c| !c.drop) {
            c.star = true;
        }
    }
    let label = if !e.text.is_empty() { e.text.clone() } else { r.label.clone().unwrap_or_else(|| pnp_core::dice::pretty(&r.formula)) };
    let color = if e.color.is_empty() { theme::BRASS } else { theme::hex(&e.color) };
    let caption = Caption { id: e.id.clone(), title: format!("{}: {label}", e.name), total: chat::num(r.total), verdict: chat::verdict(r).into(), mood, color };
    Some(RollShow::new(caption, cast))
}

impl Table {
    pub fn new(ctx: &egui::Context, session: Session) -> Table {
        Table {
            session,
            map: MapView::new(ctx),
            view: String::new(),
            follow: true,
            stage: Stage::Play,
            tab: Panel::Chat,
            prep: Panel::Story,
            windows: Fenster::default(),
            sheet: Default::default(),
            notes: Notizen::default(),
            maps: Karten::default(),
            sight: Spielersicht::default(),
            sight_float: false,
            sound: Default::default(),
            soundboard: Soundboard::default(),
            sound_float: false,
            heard: u64::MAX,
            chat: Chat::new(),
            treasure: Schatz::default(),
            sketch: Zeichnen::default(),
            giving: None,
            seen_log: None,
            dialogs: Dialoge::default(),
            trade: Handel::default(),
            shop: Default::default(),
            talk: Gespraech::default(),
            deeds: Taten::default(),
            deed: Vorhaben::default(),
            tale: Erzaehlt::default(),
            regie: Regie::default(),
            figures: Figuren::default(),
            fight: Kampf::default(),
            checks: Proben::default(),
            story: Story::default(),
            handouts: Handouts::default(),
            journal: Logbuch::default(),
            tables: Tafeln::default(),
            rules: Regeln::default(),
            ai: Ki::default(),
            voices: Stimmen::default(),
            tabletop: Tabletop::default(),
            generator: None,
            world: Welt::default(),
            swatches: Swatches { worker: Worker::new(ctx.clone()), tex: HashMap::new(), asked: Default::default() },
            roll: None,
            roll_low: false,
            closed: false,
            unread: 0,
            leave: false,
            before_tour: None,
            area: Rect::ZERO,
            ticket_saved: false,
        }
    }

    pub fn session(&self) -> &Session {
        &self.session
    }

    /// Die Runde, solange man noch am Tisch sitzt.
    pub fn live_session(&mut self) -> Option<&mut Session> {
        (!self.closed).then_some(&mut self.session)
    }

    pub fn close(&mut self, shell: &mut Shell) {
        if self.closed {
            return;
        }
        shell.voice.leave(&self.session, &shell.audio);
        self.notes.flush(shell);
        shell.audio.apply_ambiences([]);
        shell.ki.leave(&shell.audio);
        shell.audio.stop_sounds();
        shell.audio.stop_music();
        self.session.autosave(true, |c| shell.store.save(c));
        self.session.stop();
        self.closed = true;
    }

    fn poll(&mut self, ctx: &egui::Context, shell: &mut Shell) -> Option<String> {
        let mut ended = None;
        if self.closed {
            return None;
        }
        self.session.assets = shell.art.assets.clone();
        if self.session.sounds.is_unset() {
            self.sound.files = crate::sound::Files::new(shell.store.dir.join("klaenge"));
            self.session.sounds = self.sound.files.clone();
        }
        for note in self.session.poll() {
            match note {
                Note::Error(e) => shell.toasts.error(e),
                Note::Ended(t) => ended = Some(t),
                Note::NpcVoice { narrator: true, .. } if shell.prefs.guide.silent => {}
                Note::NpcVoice { samples, rate, fx, .. } => shell.audio.play_speech(&samples, rate, &fx),
                Note::Event(kind) => self.event(kind),
            }
        }
        self.news(shell);
        shell.ki.talk_setup(&self.talk.speak_as, shell.prefs.npc_auto, shell.prefs.npc_think);
        shell.ki.quiet(shell.prefs.guide.silent);
        let (held, dragged) = self.map.held();
        shell.ki.hold(held, dragged);
        shell.ki.tick(&mut self.session, &shell.audio, &mut shell.toasts);
        if let Some(wait) = shell.ki.wait(&self.session) {
            ctx.request_repaint_after(wait);
        }
        // Im lokalen Modus (Tests) liegt die Einladung zusätzlich als Datei bereit.
        if let Side::Host(h) = &self.session.side {
            if shell.mode == pnp_net::Mode::Loopback && !self.ticket_saved && !h.ticket.is_empty() {
                self.ticket_saved = std::fs::write(shell.store.dir.join("einladung.txt"), &h.ticket).is_ok();
            }
        }
        // ein Stimmzauber läuft aus
        if let Some(wait) = self.session.voice_wait() {
            ctx.request_repaint_after(wait);
        }
        if let Some(wait) = self.session.autosave(false, |c| shell.store.save(c)) {
            ctx.request_repaint_after(wait);
        }
        ended
    }

    /// Neue Meldungen über Gegenstände: sagen, wer was hat, mit „Zeigen“.
    fn news(&mut self, shell: &mut Shell) {
        if !self.session.ready {
            return;
        }
        let log = &self.session.state.log;
        let last = log.values().map(|e| e.n).max().unwrap_or(0);
        if let Some(seen) = self.seen_log.filter(|&seen| last > seen) {
            let mut new: Vec<&LogEntry> = log.values().filter(|e| e.n > seen && e.show.is_some()).collect();
            new.sort_by_key(|e| e.n);
            for e in new {
                if let Some(show) = &e.show {
                    shell.toasts.place(e.text.clone(), show.clone());
                }
            }
        }
        self.seen_log = Some(last);
    }

    /// Wünsche der Seiten: „Geben …“ und „Hinlegen“.
    fn wish(&mut self, ctx: &egui::Context, shell: &mut Shell, wish: Option<ItemWish>) {
        match wish {
            Some(ItemWish::Give(what)) => self.giving = Some((Geben::new(what), ctx.viewport_id())),
            Some(ItemWish::Place(p)) => self.begin_place(ctx, shell, p),
            None => {}
        }
    }

    /// Das Fenster „Geben …“ dort zeigen, wo es aufgerufen wurde.
    fn give_window(&mut self, ctx: &egui::Context, shell: &mut Shell, out: &mut Vec<Value>) {
        let Some((window, at)) = &mut self.giving else { return };
        let here = ctx.viewport_id();
        // das Fenster von damals ist zu: dann eben im Hauptfenster
        let gone = here == ViewportId::ROOT && *at != ViewportId::ROOT && !Panel::ALL.iter().any(|p| fenster::viewport(*p) == *at && fenster::is_open(shell, *p));
        if *at != here && !gone {
            return;
        }
        let (keep, wish) = window.show(ctx, shell, &self.session, &self.view, out);
        if !keep {
            self.giving = None;
        }
        self.wish(ctx, shell, wish);
    }

    /// Die Karte nach vorne holen, auch wenn sie in einem eigenen Fenster steckt.
    fn raise_map(&mut self, ctx: &egui::Context, shell: &Shell) {
        if self.stage == Stage::World {
            self.stage = Stage::Play;
        }
        let target = if fenster::is_open(shell, Panel::Map) { fenster::viewport(Panel::Map) } else { ViewportId::ROOT };
        if target != ctx.viewport_id() {
            ctx.send_viewport_cmd_to(target, egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd_to(target, egui::ViewportCommand::Focus);
        }
        ctx.request_repaint();
    }

    fn begin_place(&mut self, ctx: &egui::Context, shell: &mut Shell, p: Placing) {
        let gm = self.session.is_gm();
        if !gm || self.view.is_empty() {
            (self.follow, self.view) = (true, self.session.state.scene.clone());
        }
        if let Put::Drop { char, .. } = &p.what {
            let token = self.session.state.scenes.get(&self.view).and_then(|sc| sc.tokens.values().find(|t| t.char == *char));
            match token {
                Some(t) if !self.map.shows(t.x, t.y) => self.map.focus(t.x, t.y),
                Some(_) => {}
                None if !gm => return shell.toasts.error("Deine Figur steht nicht auf der Karte."),
                None => {}
            }
        }
        self.raise_map(ctx, shell);
        self.map.aim = None;
        self.map.selection.clear();
        self.map.opts.tool = Tool::Select;
        self.map.placing = Some(p);
    }

    /// „Zeigen“: zur Stelle auf der Karte, sonst in den Bogen der Figur.
    fn reveal(&mut self, ctx: &egui::Context, shell: &mut Shell, place: Place) {
        let state = &self.session.state;
        let on_map = state.scenes.get(&place.scene).map(|sc| (sc.id.clone(), sc.tokens.get(&place.token).map_or((place.x, place.y), |t| (t.x, t.y))));
        let by_char = || {
            let sc = state.scenes.get(&self.view)?;
            let t = sc.tokens.values().find(|t| !place.char.is_empty() && t.char == place.char)?;
            Some((sc.id.clone(), (t.x, t.y)))
        };
        match on_map.or_else(by_char) {
            Some((scene, (x, y))) => {
                self.follow = scene == state.scene;
                self.view = scene;
                self.map.focus(x, y);
                self.map.ping(x, y, "#f0c45a", "Hier");
                self.raise_map(ctx, shell);
            }
            None if !place.char.is_empty() && self.sheet.read(ctx, &self.session, &place.char) => {}
            None => shell.toasts.info("Das liegt auf keiner Karte, die du sehen kannst."),
        }
    }

    fn event(&mut self, kind: EventKind) {
        match kind {
            EventKind::Ping { x, y, name, color, .. } => self.map.ping(x, y, &color, &name),
            EventKind::Focus { x, y } => {
                self.follow = true;
                self.map.focus(x, y);
            }
            EventKind::Sfx { id } => self.sound.sfx(0.0, &id),
            EventKind::Sound { asset, vol } => self.sound.shot(&asset, vol),
            EventKind::SoundStop => self.sound.stop(),
            EventKind::Fx { .. } => {
                // Liegt gerade ein Wurf auf dem Tisch, rückt er nach unten und der Effekt wartet auf ihn.
                let delay = self.roll.as_ref().map_or(0.0, |r| r.flight() - 0.2);
                self.roll_low = self.roll.is_some();
                self.map.effect(&kind, delay);
                self.sight.effect(&kind);
                if let EventKind::Fx { element, form, hits, .. } = &kind {
                    self.sound.fx(delay, element, form, hits);
                }
            }
            EventKind::Roll { id, .. } => {
                self.sound.sfx(0.0, "dice");
                if let Some(e) = self.session.state.log.get(&id) {
                    self.roll = show_of(e);
                    self.roll_low = false;
                }
                if self.tab != Panel::Chat {
                    self.unread += 1;
                }
            }
            EventKind::Handout { id } => {
                self.sound.sfx(0.0, "page");
                // Die Spielleitung weiß, was sie aufgedeckt hat; ihr rollt sich nichts auf.
                if !self.session.is_gm() {
                    self.handouts.reveal(id);
                }
            }
            _ => {}
        }
    }

    pub fn dispatch(&mut self, ctx: &egui::Context, shell: &mut Shell, actions: Vec<Value>) {
        if actions.is_empty() || self.closed {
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
        self.notes.tick(&ctx, shell);
        // Spieler sehen den Atlas nur solange die Welt freigegeben ist.
        if !self.session.is_gm() && self.stage == Stage::World && !self.session.state.world.show {
            self.stage = Stage::Play;
        }
        let mut out = Vec::new();
        self.story.builder.tick(&ctx, shell, &self.session, &mut out);
        self.play_sounds(&ctx, shell, &mut out);
        if self.stage != Stage::World {
            self.side(ui, shell, &mut out);
        }
        self.header(ui, shell, &mut out);
        self.center(ui, shell, &mut out);
        self.detached(&ctx, shell, &mut out);
        self.floating(&ctx, shell, Panel::Sight, &mut out);
        self.floating(&ctx, shell, Panel::Sound, &mut out);
        let clicked = (self.map.selection.len() == 1).then(|| self.map.selection.first()).flatten();
        let clicked = clicked.and_then(|id| self.session.state.scenes.get(&self.view)?.tokens.get(id));
        self.fight.follow(clicked.map_or("", |t| &t.char));
        if let Some(aim) = self.fight.aim.take() {
            self.map.aim = Some(aim);
        }
        match self.figures.wish.take() {
            Some(super::figuren::Wish::New) => {
                let gm = self.session.is_gm();
                let name = if gm { "" } else { self.session.state.players.get(self.session.me()).map_or("", |p| p.name.as_str()) };
                self.sheet.create(&ctx, name, gm);
            }
            Some(super::figuren::Wish::Sheet(cid)) => {
                self.sheet.read(&ctx, &self.session, &cid);
            }
            Some(super::figuren::Wish::Talk(cid)) => self.talk.open(&cid),
            None => {}
        }
        if ctx.input(|i| i.key_pressed(Key::Escape)) {
            self.map.placing = None;
        }
        self.give_window(&ctx, shell, &mut out);
        let show = shell.toasts.wanted.take();
        if let Some(place) = show {
            self.reveal(&ctx, shell, place);
        }
        self.talk.show(&ctx, shell, &mut self.session, &mut out);
        if let Some(shop) = self.talk.shop.take() {
            self.shop.open(&shop);
        }
        self.deeds.show(&ctx, shell, &mut self.session, self.area);
        self.tale.show(&ctx, shell, &self.session, &mut out);
        self.handouts.overlay(&ctx, shell, &self.session);
        if let Some(id) = self.story.builder.open.take() {
            self.follow = id == self.session.state.scene;
            self.view = id;
        }
        self.sheet.show(&ctx, shell, &self.session, &mut out);
        let wish = self.sheet.wish(&ctx);
        self.wish(&ctx, shell, wish);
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
        if !leave && !self.closed && self.generator.is_none() && !shell.settings_open && !shell.guided && self.stage != Stage::World && !self.world.wege.busy() {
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
        egui::CentralPanel::default().frame(egui::Frame::new()).show(ui, |ui| {
            let r = ui.max_rect();
            let kit = widgets::kit(ui.ctx());
            let t = if kit.reduced() { 0.0 } else { widgets::now(ui.ctx()) };
            let p = ui.painter();
            if let Some(tex) = &kit.pictures.tavern {
                widgets::cover(p, tex, r, vec2(0.5, 0.5), 1.04, Color32::from_gray(120));
            }
            p.add(widgets::inner_shadow(r, 260.0, Color32::from_black_alpha(210)));
            kit.embers(p, r, t, 30);
            let c = r.center() - vec2(0.0, r.height() * 0.1);
            kit.shade(p, c, vec2(420.0, 380.0), 0.9);
            widgets::sprite(p, &kit.circle, c, egui::Vec2::splat(330.0), t as f32 * 0.25, widgets::light(theme::BRASS_HI, 0.5));
            let die = Die::new(20, 20);
            let rot = math::matmul(&math::rotation([0.3, 1.0, 0.2], t as f32 * 1.3), &die.facing(&widgets::rest(die.kind, 0.0, 0.0)));
            let look = widgets::dice3d::Look { glow: 0.12, ..widgets::dice3d::Look::of(theme::hex(&shell.prefs.color)) };
            let img = widgets::dice3d::render(&die, &rot, &look, &kit.marble, 190);
            let id = egui::Id::unique("warten");
            let tex = match ui.ctx().data(|d| d.get_temp::<TextureHandle>(id)) {
                Some(mut tex) => {
                    tex.set(img, egui::TextureOptions::LINEAR);
                    tex
                }
                None => ui.ctx().load_texture("warten", img, egui::TextureOptions::LINEAR),
            };
            widgets::sprite(p, &tex, c, egui::Vec2::splat(170.0), 0.0, Color32::WHITE);
            ui.ctx().data_mut(|d| d.insert_temp(id, tex));
            ui.vertical_centered(|ui| {
                ui.add_space(r.height() * 0.4 + 175.0);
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
        widgets::keep_moving(ui.ctx());
        ui.ctx().request_repaint_after(Duration::from_millis(500));
        cancel
    }

    fn header(&mut self, ui: &mut Ui, shell: &mut Shell, out: &mut Vec<Value>) {
        let gm = self.session.is_gm();
        let frame = egui::Frame::new().inner_margin(egui::Margin { left: 12, right: 12, top: 0, bottom: 5 });
        egui::Panel::top("kopf").resizable(false).show_separator_line(false).exact_size(58.0).frame(frame).show(ui, |ui| {
            let kit = widgets::kit(ui.ctx());
            let r = ui.max_rect().expand2(vec2(12.0, 0.0)).with_max_y(ui.max_rect().bottom() + 5.0);
            let p = ui.painter().with_clip_rect(r);
            p.add(widgets::tile(&kit.table, r, r.min, 420.0, Color32::from_rgb(140, 128, 120)));
            p.add(widgets::gradient(r, Color32::from_black_alpha(40), Color32::from_black_alpha(170)));
            // Messingleiste: nur die Unterkante des Fensterrahmens
            p.add(kit.window.shape(Rect::from_min_max(r.min - vec2(80.0, 200.0), r.max + vec2(80.0, 0.0)), 50.0, Color32::WHITE));
            // Wird es eng, bleiben von Knöpfen und Status nur die Symbole, zuletzt fällt der Titel weg.
            let full = ui.available_width();
            let elsewhere = gm && self.view != self.session.state.scene;
            let buttons = |compact: bool| match (gm, compact) {
                (false, _) => 190.0,
                (true, false) => 228.0 + 130.0 + 330.0 + if elsewhere { 160.0 } else { 0.0 },
                (true, true) => 253.0 + 38.0 + 330.0 + if elsewhere { 38.0 } else { 0.0 },
            };
            let compact = full < buttons(false) + 180.0 + 140.0;
            let fixed = buttons(compact) + if compact { 90.0 } else { 160.0 } + 60.0;
            ui.horizontal_centered(|ui| {
                match &kit.pictures.logo {
                    Some(tex) => {
                        let (r, _) = ui.allocate_exact_size(vec2(38.0, 38.0), egui::Sense::hover());
                        widgets::sprite(ui.painter(), tex, r.center(), r.size(), 0.0, Color32::WHITE);
                    }
                    None => shell.art.show(ui, "dice-twenty-faces-twenty", 28.0, theme::BRASS),
                }
                if gm {
                    ui.allocate_ui(vec2(250.0, 34.0), |ui| {
                        ui.set_width(250.0);
                        widgets::segmented(ui, &mut self.stage, &Stage::NAMES);
                        super::fuehrung::mark(ui.ctx(), "ansichten", ui.min_rect());
                    });
                }
                let room = (full - fixed).min(300.0);
                if room >= 70.0 {
                    let name = ui.fonts_mut(|f| f.layout_no_wrap(self.session.state.name.clone(), head(22.0), theme::INK)).size().x;
                    let title = egui::Label::new(egui::RichText::new(&self.session.state.name).font(head(22.0)).color(theme::BRASS_HI)).truncate();
                    ui.add_sized(vec2(name.min(room) + 2.0, 30.0), title);
                    ui.add_space(4.0);
                }
                let state = &self.session.state;
                if gm {
                    let current = state.scenes.get(&self.view).map_or(String::new(), |s| s.name.clone());
                    let from = ui.cursor().left();
                    let mut pick = self.view.clone();
                    widgets::combo(ui, "szene", if compact { 150.0 } else { 190.0 }, &current, |ui| {
                        for (id, sc) in &state.scenes {
                            let mark = if *id == state.scene { "  · Gruppe" } else { "" };
                            ui.selectable_value(&mut pick, id.clone(), format!("{}{mark}", sc.name));
                        }
                    });
                    if pick != self.view {
                        self.follow = pick == state.scene;
                        self.view = pick;
                    }
                    let label = |text: &'static str| if compact { "" } else { text };
                    if btn(label("Neue Karte")).icon("treasure-map").small().tip("Neue Karte").show(ui, &mut shell.art).clicked() {
                        self.generator = Some(Generator::new(ui.ctx()));
                    }
                    if self.view != state.scene && btn(label("Für alle zeigen")).icon("eyeball").small().primary().tip("Für alle zeigen").show(ui, &mut shell.art).clicked() {
                        out.push(json!({ "type": "scene.activate", "id": self.view }));
                        self.follow = true;
                    }
                    super::fuehrung::mark(ui.ctx(), "szene", Rect::from_x_y_ranges(from..=ui.cursor().left() - 6.0, r.shrink(10.0).y_range()));
                } else if let Some(sc) = state.scenes.get(&self.view) {
                    let on = self.stage == Stage::World;
                    if state.world.show && btn("Welt").icon("globe").small().on(on).tip("Welt zeigen (besuchte Orte)").show(ui, &mut shell.art).clicked() {
                        self.stage = if on { Stage::Play } else { Stage::World };
                    }
                    ui.add(egui::Label::new(egui::RichText::new(&sc.name).font(body(16.0)).color(theme::INK_2)).truncate());
                }
                let tools = ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if btn("").icon("cog").ghost().small().tip("Einstellungen").show(ui, &mut shell.art).clicked() {
                        shell.settings_open = true;
                    }
                    // ohne Seitenleiste braucht der Ausgang hier einen Platz
                    if self.stage == Stage::World && btn("").icon("exit-door").ghost().small().tip("Tisch verlassen").show(ui, &mut shell.art).clicked() {
                        self.leave = true;
                    }
                    let seen = self.sight_float || fenster::is_open(shell, Panel::Sight);
                    if gm && btn("").icon("eyeball").ghost().small().on(seen).tip("Spielersicht einblenden").show(ui, &mut shell.art).clicked() {
                        self.sight_float = !seen;
                        if seen {
                            fenster::set_open(shell, Panel::Sight, false);
                        } else {
                            self.sight.fit();
                        }
                    }
                    let open = self.sound_float || fenster::is_open(shell, Panel::Sound);
                    if gm && btn("").icon("musical-notes").ghost().small().on(open).tip("Soundboard").show(ui, &mut shell.art).clicked() {
                        self.sound_float = !open;
                        if open {
                            fenster::set_open(shell, Panel::Sound, false);
                        }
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
                    }
                    if !compact {
                        ui.label(egui::RichText::new(&text).font(body(14.0)).color(theme::INK_2));
                    }
                    let (r, resp) = ui.allocate_exact_size(vec2(16.0, 16.0), egui::Sense::hover());
                    widgets::gem(ui, r.center(), 5.0, color, 0.9);
                    if compact {
                        resp.on_hover_text(text);
                    }
                });
                super::fuehrung::mark(ui.ctx(), "kopf", tools.response.rect.intersect(r));
            });
        });
    }

    fn side(&mut self, ui: &mut Ui, shell: &mut Shell, out: &mut Vec<Value>) {
        let gm = self.session.is_gm();
        let tabs = self.stage.tabs(gm);
        let width = widgets::glide(ui.ctx(), egui::Id::unique("leistenbreite"), if self.stage == Stage::Prepare { 440.0 } else { 396.0 }, 0.25);
        egui::Panel::right("seite").resizable(false).show_separator_line(false).exact_size(width).frame(egui::Frame::new()).show(ui, |ui| {
            let r = ui.max_rect();
            let inner = widgets::rail(ui, r);
            super::fuehrung::mark(ui.ctx(), "leiste", r);
            // Neben dem Giebel: links die Einladung, rechts der Ausgang
            let spot = |x: f32| Rect::from_center_size(egui::pos2(x, r.top() + widgets::RAIL_TOP * 0.5), vec2(38.0, 38.0));
            if let Side::Host(h) = &self.session.side {
                let ticket = h.ticket.clone();
                super::fuehrung::mark(ui.ctx(), "einladung", spot(r.left() + 60.0));
                let mut c = ui.new_child(egui::UiBuilder::new().max_rect(spot(r.left() + 60.0)));
                if btn("").icon("share").primary().enabled(!ticket.is_empty()).tip("Einladung kopieren").show(&mut c, &mut shell.art).clicked() {
                    ui.ctx().copy_text(ticket);
                    shell.toasts.info("Einladung kopiert.");
                }
            }
            let mut c = ui.new_child(egui::UiBuilder::new().id_salt("ausgang").max_rect(spot(r.right() - 60.0)));
            if btn("").icon("exit-door").tip("Tisch verlassen").show(&mut c, &mut shell.art).clicked() {
                self.leave = true;
            }
            let mut ui = ui.new_child(egui::UiBuilder::new().id_salt("inhalt").max_rect(inner));
            let ui = &mut ui;
            ui.set_clip_rect(inner);
            ui.spacing_mut().item_spacing.y = 5.0;
            let prepare = self.stage == Stage::Prepare;
            let mut current = if prepare { self.prep } else { self.tab };
            if !tabs.contains(&current) {
                current = tabs[0];
            }
            let items: Vec<_> = tabs
                .iter()
                .map(|&p| (p, if prepare && p == Panel::Figures { "NPCs" } else { p.title() }, p.icon(), match p {
                    Panel::Chat => self.unread,
                    Panel::Items => Schatz::open_proposals(&self.session),
                    // Anträge vom Bogen (eigene Zauber und Talente) sollen nicht übersehen werden
                    Panel::Figures if self.session.is_gm() => self.session.state.chars.values().map(crate::sheet::open_requests).sum(),
                    _ => 0,
                }))
                .collect();
            let top = ui.cursor().top();
            for row in items.chunks(fenster::TAB_ROW) {
                widgets::tabs(ui, &mut shell.art, &mut current, row);
            }
            super::fuehrung::mark(ui.ctx(), "reiter", Rect::from_x_y_ranges(inner.x_range(), top..=ui.cursor().top()));
            if prepare {
                self.prep = current;
            } else {
                self.tab = current;
            }
            if fenster::is_open(shell, current) {
                if current == Panel::Chat {
                    self.unread = 0;
                }
                if Self::elsewhere(ui, shell, current) {
                    fenster::set_open(shell, current, false);
                }
                return;
            }
            ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                ui.set_height(26.0);
                if btn("In eigenes Fenster").icon("window").ghost().small().show(ui, &mut shell.art).clicked() {
                    Self::detach(shell, current);
                }
            });
            widgets::slide_in(ui, (prepare, current), vec2(34.0, 0.0), |ui| self.panel(ui, shell, current, out));
        });
    }

    fn detach(shell: &mut Shell, panel: Panel) {
        fenster::set_open(shell, panel, true);
        if shell.vsync_active {
            shell.toasts.info("Falls es mit mehreren Fenstern ruckelt: nach einem Neustart läuft alles flüssig.");
        }
    }

    /// Platzhalter für einen abgelösten Bereich; true = zurückholen.
    fn elsewhere(ui: &mut Ui, shell: &mut Shell, panel: Panel) -> bool {
        let t = widgets::appear(ui.ctx(), ui.scope_id().with(("woanders", panel)), 0.3);
        ui.add_space(46.0);
        ui.vertical_centered(|ui| {
            ui.multiply_opacity(t);
            shell.art.show(ui, panel.icon(), 62.0, theme::BRASS);
            ui.add_space(8.0);
            ui.label(egui::RichText::new(panel.title()).font(head(22.0)).color(theme::BRASS_HI));
            widgets::hint(ui, "läuft in einem eigenen Fenster.");
            ui.add_space(8.0);
            btn("Zurückholen").icon("return-arrow").show(ui, &mut shell.art).clicked()
        })
        .inner
    }

    /// Inhalt eines Bereichs, angedockt oder im eigenen Fenster.
    fn panel(&mut self, ui: &mut Ui, shell: &mut Shell, panel: Panel, out: &mut Vec<Value>) {
        match panel {
            Panel::Map => self.board(ui, shell, out),
            Panel::Chat => {
                self.unread = 0;
                let rolling = self.roll.as_ref().filter(|r| r.rolling(ui.ctx())).map(|r| r.caption.id.as_str());
                self.chat.ui(ui, shell, &self.session, rolling, out);
            }
            Panel::Figures => self.figures.ui(ui, shell, &self.session, &self.view, out),
            Panel::Fight => self.fight.ui(ui, shell, &self.session, &self.view, out),
            Panel::Notes => self.notes.ui(ui, shell, &self.session),
            Panel::Handouts => self.handouts.ui(ui, shell, &self.session, out),
            Panel::Journal => self.journal.ui(ui, shell, &self.session, out),
            Panel::Tables => self.tables.ui(ui, shell, &self.session, out),
            Panel::Rules => self.rules.ui(ui, shell, self.session.is_gm()),
            Panel::Story => self.story.ui(ui, shell, &self.session, &self.view, out),
            Panel::Ai => self.ai.ui(ui, shell, &self.session, &self.view, out),
            Panel::Voices => self.voices.ui(ui, shell, &self.session, &self.view, out),
            Panel::Table => self.tabletop.ui(ui, shell, &self.session, &self.view, out),
            Panel::Maps => match self.maps.ui(ui, shell, &self.session, &self.view, out) {
                Some(Wish::NewMap) => self.generator = Some(Generator::new(ui.ctx())),
                Some(Wish::Look(id)) => {
                    self.follow = id == self.session.state.scene;
                    self.view = id;
                }
                None => {}
            },
            Panel::Items => {
                self.treasure.ui(ui, shell, &self.session, &self.view, &mut self.trade, out);
                let wish = self.treasure.wish.take();
                self.wish(ui.ctx(), shell, wish);
            }
            Panel::Draw => {
                self.sketch.ui(ui, shell, &self.session, &self.view, out);
                if std::mem::take(&mut self.sketch.on_map) {
                    self.map.opts.tool = Tool::Draw;
                }
                let wish = self.sketch.wish.take();
                self.wish(ui.ctx(), shell, wish);
            }
            Panel::Sight => self.sight.ui(ui, shell, &self.session),
            Panel::Sound => self.soundboard.ui(ui, shell, &mut self.sound, &self.session, &self.view, out),
        }
    }

    /// Mitte des Hauptfensters.
    fn center(&mut self, ui: &mut Ui, shell: &mut Shell, out: &mut Vec<Value>) {
        let world = self.stage == Stage::World;
        if !world && !fenster::is_open(shell, Panel::Map) {
            self.board(ui, shell, out);
            return;
        }
        if world {
            match self.world.ui(ui, shell, &self.session, &self.view, out) {
                Some(welt::Wish::Open(id)) => {
                    self.follow = id == self.session.state.scene;
                    self.view = id;
                    self.stage = Stage::Play;
                    self.map.fit();
                }
                Some(welt::Wish::NewMap) => self.generator = Some(Generator::new(ui.ctx())),
                None => {}
            }
            return;
        }
        egui::CentralPanel::default().frame(egui::Frame::new().fill(theme::VOID)).show(ui, |ui| {
            ui.add_space(ui.available_height() * 0.22);
            if Self::elsewhere(ui, shell, Panel::Map) {
                fenster::set_open(shell, Panel::Map, false);
                self.map.fit();
            }
        });
    }

    /// Alle abgelösten Bereiche als eigene Fenster.
    fn detached(&mut self, ctx: &egui::Context, shell: &mut Shell, out: &mut Vec<Value>) {
        let gm = self.session.is_gm();
        let mut windows = std::mem::take(&mut self.windows);
        for panel in Panel::ALL {
            if !fenster::is_open(shell, panel) || (panel.gm_only() && !gm) {
                continue;
            }
            windows.show(ctx, shell, panel, |ui, shell| {
                if panel == Panel::Map {
                    self.board(ui, shell, out);
                    self.give_window(ui.ctx(), shell, out);
                    if ui.input(|i| i.key_pressed(Key::Escape)) {
                        self.map.placing = None;
                    }
                    if self.generator.is_none() && !self.leave {
                        self.keys(ui.ctx(), out);
                    }
                    return;
                }
                let r = ui.max_rect();
                let inner = widgets::rail(ui, r);
                let spot = Rect::from_center_size(egui::pos2(r.left() + 60.0, r.top() + widgets::RAIL_TOP * 0.5), vec2(38.0, 38.0));
                let mut c = ui.new_child(egui::UiBuilder::new().id_salt("zurueck").max_rect(spot));
                if btn("").icon("return-arrow").tip("Wieder andocken").show(&mut c, &mut shell.art).clicked() {
                    fenster::set_open(shell, panel, false);
                    self.sight_float |= panel == Panel::Sight;
                    self.sound_float |= panel == Panel::Sound;
                }
                let mut ui = ui.new_child(egui::UiBuilder::new().id_salt(("fenster", panel)).max_rect(inner));
                ui.set_clip_rect(inner);
                ui.spacing_mut().item_spacing.y = 5.0;
                ui.vertical_centered(|ui| ui.label(egui::RichText::new(panel.title()).font(head(21.0)).color(theme::BRASS_HI)));
                self.panel(&mut ui, shell, panel, out);
                self.give_window(ui.ctx(), shell, out);
                if ui.input(|i| i.key_pressed(Key::Escape)) {
                    self.map.placing = None;
                }
                if panel == Panel::Sound {
                    self.hotkeys(ui.ctx(), out);
                }
            });
        }
        windows.tick(ctx, shell);
        self.windows = windows;
    }

    /// Spielersicht und Soundboard als schwebende, verschiebbare Fenster im Hauptfenster.
    fn floating(&mut self, ctx: &egui::Context, shell: &mut Shell, panel: Panel, out: &mut Vec<Value>) {
        let sight = panel == Panel::Sight;
        let float = if sight { self.sight_float } else { self.sound_float };
        if !float || !self.session.is_gm() || fenster::is_open(shell, panel) {
            return;
        }
        let id = egui::Id::unique(("schwebt", panel.key()));
        let t = widgets::appear(ctx, id.with("an"), 0.25);
        let (pos, size) = if sight { (self.area.left_top() + vec2(90.0, 60.0), vec2(480.0, 470.0)) } else { (self.area.right_top() + vec2(-440.0, 70.0), vec2(420.0, 560.0)) };
        egui::Window::new(panel.title())
            .id(id)
            .title_bar(false)
            .frame(egui::Frame::NONE)
            .default_pos(pos)
            .default_size(size)
            .min_size(vec2(360.0, 340.0))
            .show(ctx, |ui| {
                ui.multiply_opacity(t);
                let (r, _) = ui.allocate_exact_size(ui.available_size(), egui::Sense::hover());
                let kit = widgets::kit(ui.ctx());
                kit.shade(ui.painter(), r.center() + vec2(0.0, 10.0), r.size() * 0.62, 0.7);
                ui.painter().add(widgets::panel(&kit, r, 44.0));
                let mut c = ui.new_child(egui::UiBuilder::new().max_rect(r.shrink(16.0)));
                c.set_clip_rect(r.shrink(8.0));
                let (mut close, mut detach) = (false, false);
                c.horizontal(|ui| {
                    ui.label(egui::RichText::new(panel.title()).font(head(19.0)).color(theme::BRASS_HI));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        close = btn("").icon("cross-mark").ghost().small().tip("Schließen").show(ui, &mut shell.art).clicked();
                        detach = btn("").icon("window").ghost().small().tip("In eigenes Fenster").show(ui, &mut shell.art).clicked();
                    });
                });
                if close || detach {
                    *(if sight { &mut self.sight_float } else { &mut self.sound_float }) = false;
                }
                if detach {
                    Self::detach(shell, panel);
                    if sight {
                        self.sight.fit();
                    }
                }
                self.panel(&mut c, shell, panel, out);
            });
    }

    /// Ereignisgeräusche, Musik und Dateien, dazu die Atmosphäre des Spielstands.
    fn play_sounds(&mut self, ctx: &egui::Context, shell: &mut Shell, out: &mut Vec<Value>) {
        let done = self.sound.tick(ctx, &shell.audio, &mut self.session, &mut shell.toasts);
        klang::imported(&self.session.state, done, shell, out);
        if self.heard != self.session.rev {
            self.heard = self.session.rev;
            shell.audio.apply_ambiences(self.session.state.audio.amb.iter().map(|(k, v)| (k.as_str(), *v as f32)));
        }
    }

    /// Zifferntasten 1–9 der Spielleitung.
    fn hotkeys(&mut self, ctx: &egui::Context, out: &mut Vec<Value>) {
        if !self.session.is_gm() || ctx.egui_wants_keyboard_input() || self.dialogs.busy() || self.trade.busy() || self.shop.busy() || self.sheet.is_open() || self.giving.is_some() {
            return;
        }
        const DIGITS: [Key; 9] = [Key::Num1, Key::Num2, Key::Num3, Key::Num4, Key::Num5, Key::Num6, Key::Num7, Key::Num8, Key::Num9];
        for (n, key) in (1..).zip(DIGITS) {
            if ctx.input(|i| i.key_pressed(key) && !i.modifiers.command) {
                out.extend(crate::sound::hotkey(&self.session.state, n));
            }
        }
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
            self.map.talking.clone_from(&shell.voice.talking);
            self.map.moods.clone_from(&self.session.lage.moods);
            self.map.says.clone_from(&self.session.lage.says);
            self.map.looks.clone_from(&self.session.lage.looks);
            let resp = self.map.show(ui, &mut shell.art, &view, out);
            self.area = resp.rect;
            super::fuehrung::mark(ui.ctx(), "karte", resp.rect);
        });
        for request in std::mem::take(&mut self.map.requests) {
            match request {
                crate::map::Request::Talk { char } => self.talk.open(&char),
                crate::map::Request::Shop { shop } => self.shop.open(&shop),
                crate::map::Request::Way { scene, id, x, y } => self.world.wege.edit(&self.session.state, &scene, &id, x, y),
                crate::map::Request::Look(id) => {
                    self.follow = id == self.session.state.scene;
                    self.view = id;
                }
                crate::map::Request::Check(ask) => self.checks.open(ask),
                crate::map::Request::Act { scene, token, cell } => self.deed.aim_at(&scene, token, cell),
                crate::map::Request::Lock(lock) => self.checks.edit_lock(lock),
                crate::map::Request::Trade { from, to } => self.trade.open(Trade { from, to, item: String::new() }),
                crate::map::Request::Items(wish) => self.wish(&ctx, shell, Some(wish)),
                other => self.dialogs.open(other),
            }
        }
        self.dialogs.show(&ctx, shell, &self.session, out);
        if let Some(t) = self.treasure.trade.take().or_else(|| self.sheet.trade(&ctx)) {
            self.trade.open(t);
        }
        if !self.dialogs.busy() && !self.sheet.is_open() {
            self.trade.show(&ctx, shell, &self.session, out);
        }
        if !self.dialogs.busy() && !self.sheet.is_open() && !self.trade.busy() {
            if let Some(cid) = self.shop.show(&ctx, shell, &self.session, out) {
                self.talk.open(&cid);
            }
        }
        let gm_now = self.session.is_gm();
        // im Atlas zeichnet er seine Fenster selbst
        if gm_now && self.stage != Stage::World {
            self.world.wege.show(&ctx, shell, &self.session, out);
        }
        let area = self.area;
        if area.width() < 50.0 {
            return;
        }
        if let Some(p) = &self.map.placing {
            let text = format!("„{}“ hinlegen: auf die Karte klicken · Esc oder Rechtsklick bricht ab", p.name);
            let mut cancel = false;
            Self::overlay(&ctx, "hinlegen", Align2::CENTER_TOP, egui::pos2(area.center().x, area.top() + 10.0), |ui| {
                widgets::frame(ui, 14, |ui| {
                    ui.set_max_width((area.width() - 130.0).max(220.0));
                    ui.horizontal_wrapped(|ui| {
                        ui.label(egui::RichText::new(&text).font(body(15.0)));
                        cancel = btn("Abbrechen").small().show(ui, &mut shell.art).clicked();
                    });
                });
            });
            if cancel {
                self.map.placing = None;
            }
        }
        self.toolbar(&ctx, shell, area);
        self.tool_options(&ctx, shell, area, out);
        self.view_controls(&ctx, shell, area, out);
        self.players_and_banner(&ctx, shell, area, out);
        self.selection_card(&ctx, shell, area, out);
        wege::board_hint(&ctx, shell, area, &self.session, &self.view, &self.map.selection, out);
        self.shop.hint(&ctx, shell, &self.session, area);
        let rolling = self.roll.is_some();
        self.checks.show(&ctx, shell, &self.session, area, rolling, out);
        let spot = super::vorhaben::Spot { map: area, crowded: self.map.selection.len() == 1, playing: self.stage == Stage::Play };
        self.deed.show(&ctx, shell, &mut self.session, &self.view, spot);
        if self.regie.show(&ctx, shell, &mut self.session, area, self.stage == Stage::Play) {
            (self.stage, self.prep) = (Stage::Prepare, Panel::Ai);
            self.ai.show_recap();
        }
        if self.sheet.is_open() {
            self.checks.remind(shell, &self.session);
        }
        let low = if self.roll_low { area.with_min_y(area.bottom() - (area.height() * 0.45).max(330.0)) } else { area };
        if self.roll.as_mut().is_some_and(|r| !r.show(&ctx, low)) {
            self.roll = None;
        }
    }

    fn overlay(ctx: &egui::Context, id: &str, pivot: Align2, pos: Pos2, add: impl FnOnce(&mut Ui)) {
        egui::Area::new(egui::Id::unique(id)).order(egui::Order::Middle).pivot(pivot).fixed_pos(pos).show(ctx, add);
    }

    fn toolbar(&mut self, ctx: &egui::Context, shell: &mut Shell, area: Rect) {
        let gm = self.session.is_gm();
        Self::overlay(ctx, "werkzeuge", Align2::LEFT_TOP, area.left_top() + vec2(10.0, 10.0), |ui| {
            widgets::frame(ui, 11, |ui| {
                ui.spacing_mut().item_spacing.y = 4.0;
                for (tool, name, icon, _, gm_only) in Tool::ALL {
                    if gm_only && !gm || tool == Tool::Draw && !gm && !self.session.state.settings.draw {
                        continue;
                    }
                    if btn("").icon(icon).ghost().on(self.map.opts.tool == tool).tip(name).show(ui, &mut shell.art).clicked() {
                        self.map.opts.tool = tool;
                    }
                }
            });
            super::fuehrung::mark(ui.ctx(), "werkzeuge", ui.min_rect());
        });
    }

    fn tool_options(&mut self, ctx: &egui::Context, shell: &mut Shell, area: Rect, out: &mut Vec<Value>) {
        let tool = self.map.opts.tool;
        if tool == Tool::Draw {
            let gm = self.session.is_gm();
            let Some(sc) = self.session.state.scenes.get(&self.view) else { return };
            Self::overlay(ctx, "stiftoptionen", Align2::LEFT_TOP, area.left_top() + vec2(82.0, 10.0), |ui| {
                widgets::frame(ui, 17, |ui| {
                    ui.set_width(236.0);
                    pen_options(ui, &mut shell.art, &mut self.map.opts.pen, sc, self.session.me(), gm, out);
                });
            });
            return;
        }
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
        Self::overlay(ctx, "werkzeugoptionen", Align2::LEFT_TOP, area.left_top() + vec2(82.0, 10.0), |ui| {
            widgets::frame(ui, 17, |ui| {
                ui.set_width(236.0);
                let o = &mut self.map.opts;
                match tool {
                    Tool::Paint => {
                        widgets::segmented(ui, &mut o.paint_shape, &shapes);
                        if o.paint_shape == Shape::Brush {
                            widgets::slider(ui, &mut o.paint_size, 1..=12, "Breite");
                        }
                        egui::ScrollArea::vertical().max_height((area.height() - 220.0).max(120.0)).show(ui, |ui| {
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
                        widgets::combo(ui, "nebelart", ui.available_width(), current, |ui| {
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
                            widgets::slider(ui, &mut o.fog_size, 1..=12, "Breite");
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

    fn view_controls(&mut self, ctx: &egui::Context, shell: &mut Shell, area: Rect, out: &mut Vec<Value>) {
        // die Figuren anzuhalten muss mit einem Griff gehen
        let living = (self.session.is_gm() && self.view == self.session.state.scene).then(|| crate::ki::life_data::rules(&self.session.state));
        let lively = living.filter(|r| !r.aus && self.session.state.scenes.get(&self.view).is_some_and(|sc| sc.tokens.values().any(|t| self.session.state.chars.get(&t.char).is_some_and(|c| c.kind == "npc"))));
        Self::overlay(ctx, "ansicht", Align2::LEFT_BOTTOM, area.left_bottom() + vec2(10.0, -10.0), |ui| {
            widgets::frame(ui, 11, |ui| {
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
                    if let Some(mut rules) = lively.clone() {
                        let label = if rules.pause { "Figuren ruhen" } else { "Figuren leben" };
                        let tip = if rules.pause { "Weiterlaufen lassen" } else { "Alle Figuren anhalten (kein Umhergehen, keine Zurufe)" };
                        if btn(label).small().ghost().on(!rules.pause).tip(tip).show(ui, &mut shell.art).clicked() {
                            rules.pause = !rules.pause;
                            out.push(crate::ki::life_data::set_rules(&rules));
                        }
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
        let online: Vec<&str> = state.players.values().filter(|p| p.online && p.id != "gm").map(|p| p.id.as_str()).collect();
        let top = egui::pos2(area.center().x, area.top() + 10.0);
        // beim Zielen gehört der Platz oben dem Hinweis auf der Karte
        let aiming = self.map.aim.is_some() || self.map.placing.is_some();
        let mut below = if aiming { 46.0 } else { 0.0 };
        if !aiming && !online.is_empty() && !matches!(self.map.opts.tool, Tool::Paint | Tool::Fog | Tool::Draw) {
            below = 46.0;
            Self::overlay(ctx, "am_tisch", Align2::CENTER_TOP, top, |ui| {
                let under = ui.painter().add(egui::Shape::Noop);
                let out = egui::Frame::new().inner_margin(egui::Margin::symmetric(16, 7)).show(ui, |ui| {
                    ui.set_max_width((area.width() - 190.0).max(160.0));
                    ui.horizontal_wrapped(|ui| {
                        for pid in std::iter::once("gm").chain(online.iter().copied()) {
                            super::stimmen::chip(ui, &mut shell.art, &shell.voice, state, pid);
                        }
                    });
                });
                let r = out.response.rect;
                let kit = widgets::kit(ui.ctx());
                ui.painter().set(under, egui::Shape::Vec(vec![widgets::gradient(r.shrink(2.0), Color32::from_rgb(0x1c, 0x26, 0x26), Color32::from_rgb(0x0d, 0x12, 0x12)), kit.button.shape(r, 13.0, Color32::WHITE)]));
            });
        }
        // neben offenen Werkzeugoptionen ist auf schmalen Karten kein Platz
        let crowded = area.width() < 640.0 && matches!(self.map.opts.tool, Tool::Paint | Tool::Fog | Tool::Measure | Tool::Draw);
        let choosing = self.stage == Stage::Play && self.tab == Panel::Figures;
        if crowded || (!elsewhere && !(no_hero && !choosing)) {
            return;
        }
        // auf schmalen Karten nur die Knöpfe, sonst läge der Hinweis über den Werkzeugen
        let tight = area.width() < 640.0;
        Self::overlay(ctx, "banner", Align2::CENTER_TOP, top + vec2(0.0, below), |ui| {
            ui.vertical_centered(|ui| {
                if elsewhere {
                    widgets::frame(ui, 14, |ui| {
                        ui.horizontal(|ui| {
                            if !tight {
                                ui.label(egui::RichText::new("Die Gruppe ist noch woanders.").font(body(15.0)));
                            }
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
                if no_hero && !choosing {
                    widgets::frame(ui, 14, |ui| {
                        ui.horizontal(|ui| {
                            if !tight {
                                ui.label(egui::RichText::new("Du hast noch keine Figur.").font(body(15.0)));
                            }
                            if btn("Figur wählen").icon("meeple").small().primary().show(ui, &mut shell.art).clicked() {
                                (self.stage, self.tab) = (Stage::Play, Panel::Figures);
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
        let mut open_sheet = None;
        Self::overlay(ctx, "auswahl", Align2::RIGHT_BOTTOM, area.right_bottom() + vec2(-10.0, -10.0), |ui| {
            widgets::frame(ui, 18, |ui| {
                ui.set_width(236.0);
                ui.horizontal(|ui| {
                    let (rect, _) = ui.allocate_exact_size(vec2(76.0, 76.0), egui::Sense::hover());
                    widgets::portrait(ui, &mut shell.art, &t.art, &t.color, &t.name, rect);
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
                        let (r, _) = ui.allocate_exact_size(vec2(if mine { 160.0 } else { 232.0 }, 22.0), egui::Sense::hover());
                        let text = format!("{} / {}", fmt_num(cur), fmt_num(max));
                        widgets::bar(ui, egui::Id::unique(("auswahl-lp", &t.id)), r, (cur / max) as f32, &text);
                        if mine && (gm || pnp_rules::guard::free_sheets(state)) && btn("+").small().show(ui, &mut shell.art).clicked() {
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
                if let Some(c) = c.filter(|c| mine && !c.sheet.is_empty()) {
                    if btn("Bogen aufschlagen").icon("open-book").small().show(ui, &mut shell.art).clicked() {
                        open_sheet = Some(c.id.clone());
                    }
                }
            });
        });
        if let Some(cid) = open_sheet {
            self.figures.wish = Some(super::figuren::Wish::Sheet(cid));
        }
    }

    fn confirm_leave(&mut self, ctx: &egui::Context, shell: &mut Shell) -> bool {
        if !self.leave {
            return false;
        }
        let (mut leave, mut stay) = (false, false);
        let open = widgets::window(ctx, "verlassen", 360.0, "Tisch verlassen?", |ui| {
            let text = if self.session.is_gm() { "Die Runde endet für alle. Der Spielstand ist gespeichert." } else { "Du kannst jederzeit mit derselben Einladung zurückkommen." };
            ui.add(egui::Label::new(text).wrap());
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                leave = btn("Verlassen").icon("exit-door").primary().show(ui, &mut shell.art).clicked();
                stay = btn("Bleiben").show(ui, &mut shell.art).clicked();
            });
        });
        if !open || stay || leave {
            self.leave = false;
        }
        leave
    }

    fn keys(&mut self, ctx: &egui::Context, out: &mut Vec<Value>) {
        if ctx.egui_wants_keyboard_input() || self.dialogs.busy() || self.trade.busy() || self.shop.busy() || self.sheet.is_open() || self.giving.is_some() {
            return;
        }
        let gm = self.session.is_gm();
        let pressed = |k: Key| ctx.input(|i| i.key_pressed(k) && !i.modifiers.command);
        for (tool, _, _, key, gm_only) in Tool::ALL {
            if pressed(key) && (gm || !gm_only) {
                self.map.opts.tool = tool;
            }
        }
        self.hotkeys(ctx, out);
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
