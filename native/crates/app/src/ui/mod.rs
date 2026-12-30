//! App-Rahmen: Startseite oder Spieltisch, dazu kurze Meldungen.
//! Jeder Reiter der Seitenleiste ist ein eigenes Modul mit `ui(ui, shell, session, view, out)` (eingehängt in `table.rs`).
mod aktualisieren;
mod bild;
mod chat;
mod dialoge;
mod gegenstand;
pub mod geben;
pub use gegenstand::power_text;
pub mod handel;
mod kiste;
mod laden;
mod npc;
mod gespraech;
mod taten;
mod vorhaben;
mod erzaehlt;
mod schatz;
mod zeichnen;
mod einstellungen;
mod fenster;
mod fuehrung;
mod tipps;
pub mod figuren;
pub mod gepaeck;
mod generator;
mod kampf;
mod karten;
mod klang;
mod handouts;
mod logbuch;
mod regeln;
mod regie;
mod tafeln;
mod ki;
mod notizen;
pub mod proben;
mod spielersicht;
mod start;
mod stimmen;
pub use stimmen::DURATIONS as VOICE_DURATIONS;
mod story;
mod story_szenen;
mod table;
mod tabletop;
mod wege;
mod welt;

use crate::art::Art;
use crate::settings::Geo;
use pnp_audio::{Audio, Bus};
use crate::session::Session;
use crate::store::{key_bytes, key_hex, Prefs, Store};
use crate::design::{self, Gate};
use crate::theme;
use egui::{Context, Ui};
use pnp_core::Campaign;
use pnp_net::{Mode, Profile, Wake};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Instant;

#[derive(Debug, Default, Clone)]
pub struct Args {
    pub local: bool,
    pub data: Option<PathBuf>,
    pub demo: bool,
    pub join: Option<String>,
    pub name: Option<String>,
    pub password: String,
    /// Frame-Zeiten in diese Datei schreiben (Fehlersuche bei Ruckeln)
    pub times: Option<PathBuf>,
}

impl Args {
    pub fn parse(mut it: impl Iterator<Item = String>) -> Args {
        let mut a = Args::default();
        while let Some(s) = it.next() {
            match s.as_str() {
                "--lokal" => a.local = true,
                "--daten" => a.data = it.next().map(PathBuf::from),
                "--demo" => a.demo = true,
                "--beitreten" => a.join = it.next(),
                "--name" => a.name = it.next(),
                "--passwort" => a.password = it.next().unwrap_or_default(),
                "--zeiten" => a.times = it.next().map(PathBuf::from),
                _ => {}
            }
        }
        a
    }
}

struct Toast {
    text: String,
    error: bool,
    at: Instant,
    /// Ziel des Knopfs „Zeigen“
    show: Option<pnp_core::state::Place>,
}

impl Toast {
    fn life(&self) -> f32 {
        match (self.error, &self.show) {
            (true, _) => 6.0,
            (_, Some(_)) => 8.0,
            _ => 3.5,
        }
    }
}

#[derive(Default)]
pub struct Toasts {
    list: Vec<Toast>,
    /// „Zeigen“ wurde geklickt (holt sich die Tischansicht ab)
    pub wanted: Option<pnp_core::state::Place>,
}

impl Toasts {
    pub fn error(&mut self, text: impl Into<String>) {
        self.push(text.into(), true, None);
    }
    pub fn info(&mut self, text: impl Into<String>) {
        self.push(text.into(), false, None);
    }
    /// Meldung mit Knopf „Zeigen“
    pub fn place(&mut self, text: impl Into<String>, show: pnp_core::state::Place) {
        self.push(text.into(), false, Some(show));
    }
    #[cfg(all(test, feature = "ki"))]
    pub fn texts(&self) -> Vec<&str> {
        self.list.iter().map(|t| t.text.as_str()).collect()
    }
    fn push(&mut self, text: String, error: bool, show: Option<pnp_core::state::Place>) {
        self.list.retain(|t| t.text != text);
        self.list.push(Toast { text, error, at: Instant::now(), show });
        if self.list.len() > 4 {
            self.list.remove(0);
        }
    }

    fn show(&mut self, ctx: &Context, art: &mut Art) {
        self.list.retain(|t| t.at.elapsed().as_secs_f32() < t.life());
        let list: Vec<_> = self.list.iter().map(|t| (t.text.as_str(), t.error, t.at.elapsed().as_secs_f32(), t.life() - t.at.elapsed().as_secs_f32(), t.show.is_some())).collect();
        if let Some(n) = design::toasts(ctx, art, &list) {
            self.wanted = self.list.get(n).and_then(|t| t.show.clone());
        }
    }
}

/// Platzhalter für Reiter, die noch gebaut werden.
fn soon(ui: &mut Ui, shell: &mut Shell, icon: &str, title: &str, text: &str) {
    ui.add_space(48.0);
    ui.vertical_centered(|ui| {
        shell.art.show(ui, icon, 72.0, theme::BRASS);
        ui.add_space(8.0);
        ui.label(egui::RichText::new(title).font(theme::head(24.0)).color(theme::BRASS_HI));
        ui.add_space(4.0);
        design::hint(ui, text);
    });
}

/// Alles, was Startseite und Tisch gemeinsam brauchen.
pub struct Shell {
    pub art: Art,
    pub store: Store,
    pub prefs: Prefs,
    pub mode: Mode,
    pub toasts: Toasts,
    pub audio: Audio,
    /// lokale KI (rechnet nur bei der Spielleitung) und Gespräche mit Figuren
    pub ki: crate::ki::Ki,
    /// Einstellungsmenü offen
    pub settings_open: bool,
    /// die Einführung läuft (Tasten gehören dann ihr)
    pub guided: bool,
    /// Einführung noch einmal von vorn
    pub replay_guide: bool,
    pub update: crate::update::Updater,
    /// Sprechtaste in diesem Bild in irgendeinem Fenster gedrückt
    talk_held: bool,
    /// Sprach-Chat (je Bild nachgestellt in `App::sound`)
    pub voice: crate::voice::Voice,
    /// VSync-Wunsch beim Start und ob er gerade greift
    vsync_setting: bool,
    vsync_active: bool,
    ctx: Context,
}

impl Shell {
    pub fn wake(&self) -> Wake {
        let ctx = self.ctx.clone();
        Arc::new(move || ctx.request_repaint())
    }

    /// Je Fenster und Bild: Sprechtaste abhören.
    pub fn listen(&mut self, ctx: &Context) {
        let key = self.prefs.sound.talk_key();
        self.talk_held |= !ctx.egui_wants_keyboard_input() && ctx.input(|i| i.key_down(key));
    }

    pub fn apply_gfx(&self, ctx: &Context) {
        let g = &self.prefs.gfx;
        ctx.set_zoom_factor(g.zoom());
        let kit = design::kit(ctx);
        kit.set_effects(g.effects);
        kit.set_reduced(self.prefs.calm);
        ctx.request_repaint();
    }

    pub fn apply_fullscreen(&self) {
        self.ctx.send_viewport_cmd_to(egui::ViewportId::ROOT, egui::ViewportCommand::Fullscreen(self.prefs.gfx.fullscreen));
    }

    pub fn apply_sound(&self) {
        let s = &self.prefs.sound;
        let part = |v: u32| v.min(100) as f32 / 100.0;
        for (bus, v) in [(Bus::Master, s.master), (Bus::Voice, s.voice), (Bus::Effects, s.effects), (Bus::Ambience, s.ambience), (Bus::Music, s.music)] {
            self.audio.set_volume(bus, part(v));
        }
        self.audio.set_devices(&s.output, &s.input);
        self.audio.set_noise_suppression(s.denoise);
    }

    pub fn save_prefs(&mut self) {
        if let Err(e) = self.store.save_prefs(&self.prefs) {
            self.toasts.error(e);
        }
    }

    pub fn host(&mut self, campaign: Campaign, password: &str) -> Option<Session> {
        let saved = self.prefs.hosts.get(&campaign.id).cloned().unwrap_or_default();
        let password = if password.is_empty() { saved.password.clone() } else { password.to_string() };
        if let Err(e) = self.store.save(&campaign) {
            self.toasts.error(e);
        }
        let id = campaign.id.clone();
        match Session::host(campaign, &password, key_bytes(&saved.key), self.mode, self.wake()) {
            Ok(s) => {
                let entry = self.prefs.hosts.entry(id).or_default();
                entry.password = password;
                if let Some(k) = s.secret_key() {
                    entry.key = key_hex(&k);
                }
                self.save_prefs();
                Some(s)
            }
            Err(e) => {
                self.toasts.error(e);
                None
            }
        }
    }

    pub fn join(&mut self, ticket: &str, name: &str, color: &str, password: &str) -> Option<Session> {
        self.prefs.name = name.to_string();
        self.prefs.color = color.to_string();
        self.prefs.ticket = ticket.to_string();
        self.save_prefs();
        let profile = Profile { name: name.to_string(), color: color.to_string(), secret: self.prefs.secret.clone() };
        match Session::join(ticket, profile, password, self.mode, self.wake()) {
            Ok(s) => Some(s),
            Err(e) => {
                self.toasts.error(e);
                None
            }
        }
    }
}

/// Beispielabenteuer, die Figuren mit den gemalten Porträts und die Helden mit Charakterbogen.
pub fn demo_campaign() -> Campaign {
    let mut c = pnp_core::data::demo_campaign();
    crate::sheet::demo_heroes(&mut c);
    for (id, name) in [("rika", "kriegerin"), ("tomas", "magier"), ("jost", "wirt"), ("mira", "schurke"), ("hedda", "heilerin"), ("mathilda", "sumpfhexe"), ("wachter", "skelettritter")] {
        let art = format!("ui:portraits/{name}");
        for t in c.scenes.values_mut().flat_map(|s| s.tokens.values_mut()).filter(|t| t.char == id) {
            t.art = art.clone();
        }
        if let Some(ch) = c.chars.get_mut(id) {
            ch.art = art;
        }
    }
    c
}

impl App {
    /// Einstellungsmenü; auf der Startseite gibt es dafür einen Knopf oben rechts.
    fn settings(&mut self, ctx: &Context) {
        if matches!(self.screen, Screen::Start(_)) {
            if fuehrung::start_button(ctx, &mut self.shell) {
                self.guide.start(true, None);
            }
            egui::Area::new(egui::Id::unique("zahnrad")).anchor(egui::Align2::RIGHT_TOP, egui::vec2(-14.0, 14.0)).show(ctx, |ui| {
                if design::btn("").icon("cog").tip("Einstellungen").show(ui, &mut self.shell.art).clicked() {
                    self.shell.settings_open = true;
                }
            });
        }
        let mut out = Vec::new();
        let session = match &self.screen {
            Screen::Table(t) => Some(t.session()),
            Screen::Start(_) => None,
        };
        if self.shell.guided {
            self.shell.settings_open = false;
        }
        self.menu.show(ctx, &mut self.shell, session, &mut out);
        if let Screen::Table(t) = &mut self.screen {
            t.dispatch(ctx, &mut self.shell, out);
        }
    }

    /// Einführung (beim ersten Mal von selbst, sonst auf Wunsch) und danach die Hinweise im Spiel.
    fn guidance(&mut self, ctx: &Context) {
        use fuehrung::Who;
        let (role, busy) = match &self.screen {
            Screen::Table(t) if t.ready() => (Some(if t.session().is_gm() { Who::Leader } else { Who::Player }), t.sheet_open()),
            Screen::Table(_) => (None, true),
            Screen::Start(_) => (None, false),
        };
        if self.guide.role().is_some() && role.is_none() {
            self.guide.cancel(&mut self.shell);
        }
        let seen = &self.shell.prefs.guide;
        if std::mem::take(&mut self.shell.replay_guide) {
            self.shell.settings_open = false;
            self.guide.start(true, role);
        } else if !self.guide.running() && !busy && self.next.is_none() && !self.shell.settings_open && !self.shell.update.active() {
            match role {
                None if !seen.intro => self.guide.start(true, None),
                Some(Who::Player) if !seen.player => self.guide.start(!seen.intro, role),
                Some(Who::Leader) if !seen.leader => self.guide.start(!seen.intro, role),
                _ => {}
            }
        }
        self.guide.show(ctx, &mut self.shell);
        if self.shell.guided != self.guide.running() {
            self.shell.guided = self.guide.running();
            ctx.request_repaint();
        }
        if let Screen::Table(t) = &self.screen {
            if !self.guide.running() && !self.shell.settings_open {
                self.tips.show(ctx, &mut self.shell, &t.tip_facts(), t.session().is_gm());
            }
        }
    }

    /// Sprach-Chat nachstellen und Tonfehler melden.
    fn sound(&mut self, ctx: &Context) {
        let wake = self.shell.wake();
        let shell = &mut self.shell;
        let input = crate::voice::Input { held: shell.talk_held, npc: shell.ki.recording.as_ref().map(|r| r.private) };
        let session = match &mut self.screen {
            Screen::Table(t) => t.live_session(),
            Screen::Start(_) => None,
        };
        shell.voice.tick(session, &shell.audio, &shell.prefs.sound, input, &wake);
        // damit die Sprech-Anzeige auch wieder verschwindet
        if !shell.voice.talking.is_empty() {
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        while let Some(e) = self.shell.audio.take_error() {
            self.shell.toasts.error(e);
        }
    }

    fn remember_window(&mut self, ctx: &Context) {
        if let Some(geo) = Geo::read(ctx) {
            // maximiert: die alte Größe behalten, damit „Wiederherstellen“ passt
            let geo = match (geo.max, self.shell.prefs.layout.main) {
                (true, Some(old)) => Geo { max: true, ..old },
                _ => geo,
            };
            if self.shell.prefs.layout.main != Some(geo) {
                self.shell.prefs.layout.main = Some(geo);
                self.moved = Some(Instant::now());
            }
        }
        if let Some(at) = self.moved {
            let wait = std::time::Duration::from_millis(900);
            if at.elapsed() >= wait {
                self.moved = None;
                self.shell.save_prefs();
            } else {
                ctx.request_repaint_after(wait - at.elapsed());
            }
        }
    }
}

enum Screen {
    Start(Box<start::Start>),
    Table(Box<table::Table>),
}

pub struct App {
    shell: Shell,
    screen: Screen,
    /// wartet, bis das Tor zu ist
    next: Option<Screen>,
    gate: Gate,
    times: Option<Times>,
    menu: einstellungen::Menu,
    guide: fuehrung::Guide,
    tips: tipps::Tips,
    /// geänderte Lage des Hauptfensters, noch nicht gespeichert
    moved: Option<Instant>,
    pacer: Instant,
}

/// Je Bild eine Zeile: Abstand zum vorigen, Rechenzeit der Oberfläche, Rechenzeit samt Zeichnen (ms).
struct Times {
    file: std::fs::File,
    last: Instant,
}

impl App {
    pub fn new(ctx: &Context, args: Args) -> App {
        theme::install(ctx);
        let store = Store::new(args.data.clone().unwrap_or_else(crate::store::default_dir));
        let mut prefs = store.prefs();
        if let Some(n) = &args.name {
            prefs.name = n.clone();
        }
        let mode = if args.local { Mode::Loopback } else { Mode::Internet };
        let vsync_setting = prefs.gfx.vsync;
        let vsync_active = vsync_setting && !prefs.layout.any_open();
        let audio = Audio::new();
        // Modelle sind groß: unter Windows nach %LOCALAPPDATA%, damit sie nicht mit dem Profil wandern
        let local = std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty() && args.data.is_none());
        let models = local.map_or_else(|| store.dir.join("modelle"), |l| PathBuf::from(l).join("PenAndPaper").join("modelle"));
        let wake = ctx.clone();
        let ki = crate::ki::Ki::new(models, Arc::new(move || wake.request_repaint()));
        let mut shell = Shell {
            ki,
            art: Art::default(),
            store,
            prefs,
            mode,
            toasts: Toasts::default(),
            audio,
            settings_open: false,
            guided: false,
            replay_guide: false,
            update: Default::default(),
            talk_held: false,
            voice: Default::default(),
            vsync_setting,
            vsync_active,
            ctx: ctx.clone(),
        };
        shell.save_prefs();
        design::install(ctx, shell.prefs.calm);
        shell.art.assets.set_dir(shell.store.dir.join("assets"));
        // Strg +/− gehören nicht dazu: die Größe stellt das Einstellungsmenü
        ctx.options_mut(|o| o.zoom_with_keyboard = false);
        shell.apply_gfx(ctx);
        shell.apply_sound();
        let start = start::Start::new(&shell);
        let mut gate = Gate::default();
        gate.open(ctx);
        let times = args.times.as_ref().and_then(|p| std::fs::File::create(p).ok()).map(|file| Times { file, last: Instant::now() });
        let mut app = App { shell, screen: Screen::Start(Box::new(start)), next: None, gate, times, menu: Default::default(), guide: Default::default(), tips: Default::default(), moved: None, pacer: Instant::now() };
        if args.demo {
            if let Some(s) = app.shell.host(demo_campaign(), &args.password) {
                app.screen = Screen::Table(Box::new(table::Table::new(ctx, s)));
            }
        } else if let Some(t) = &args.join {
            let ticket = std::fs::read_to_string(t).unwrap_or_else(|_| t.clone());
            let (name, color) = (app.shell.prefs.name.clone(), app.shell.prefs.color.clone());
            if let Some(s) = app.shell.join(ticket.trim(), &name, &color, &args.password) {
                app.screen = Screen::Table(Box::new(table::Table::new(ctx, s)));
            }
        }
        if matches!(app.screen, Screen::Start(_)) {
            aktualisieren::start(&mut app.shell);
        }
        app
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        let begin = Instant::now();
        let ctx = ui.ctx().clone();
        self.shell.talk_held = false;
        self.shell.listen(&ctx);
        if ctx.input(|i| i.key_pressed(egui::Key::F11)) {
            self.shell.prefs.gfx.fullscreen = !self.shell.prefs.gfx.fullscreen;
            self.shell.apply_fullscreen();
            self.shell.save_prefs();
        }
        let next = match &mut self.screen {
            Screen::Start(s) => s.ui(ui, &mut self.shell).map(|session| Screen::Table(Box::new(table::Table::new(&ctx, session)))),
            Screen::Table(t) => {
                t.guide_to(self.guide.running(), self.guide.target());
                t.ui(ui, &mut self.shell)
            }
            .map(|notice| {
                let mut s = start::Start::new(&self.shell);
                s.notice = notice;
                Screen::Start(Box::new(s))
            }),
        };
        if next.is_some() && self.next.is_none() {
            self.next = next;
            self.gate.close(&ctx);
        }
        self.settings(&ctx);
        self.guidance(&ctx);
        let round = matches!(self.screen, Screen::Table(_)) || matches!(self.next, Some(Screen::Table(_)));
        aktualisieren::tick(&ctx, &mut self.shell, round, self.guide.running());
        let kit = design::kit(&ctx);
        if self.gate.show(&ctx, &kit) {
            if let Some(n) = self.next.take() {
                self.screen = n;
                ctx.request_repaint();
            }
        }
        self.shell.toasts.show(&ctx, &mut self.shell.art);
        kit.paint_fx(&ctx);
        self.sound(&ctx);
        self.remember_window(&ctx);
        if let Some(t) = &mut self.times {
            use std::io::Write;
            let gap = begin.duration_since(t.last).as_secs_f32() * 1000.0;
            t.last = begin;
            let full = frame.info().cpu_usage.unwrap_or(0.0) * 1000.0;
            let _ = writeln!(t.file, "{gap:.2} {:.2} {full:.2}", begin.elapsed().as_secs_f32() * 1000.0);
        }
        // Bildgrenze: die abgelösten Fenster sind in diesem Durchlauf schon gezeichnet
        if let Some(frame_time) = self.shell.prefs.gfx.frame_time(self.shell.vsync_active) {
            let since = self.pacer.elapsed();
            if since < frame_time {
                std::thread::sleep(frame_time - since);
            }
        }
        self.pacer = Instant::now();
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if let Screen::Table(t) = &mut self.screen {
            t.close(&mut self.shell);
        }
        self.shell.save_prefs();
    }

    fn persist_egui_memory(&self) -> bool {
        false
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        theme::NIGHT.to_normalized_gamma_f32()
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn beispielabenteuer_traegt_gueltige_portraets() {
        let c = super::demo_campaign();
        assert_eq!(c.chars.values().filter(|c| c.art.starts_with("ui:")).count(), 7);
        for a in c.chars.values().map(|c| &c.art).chain(super::figuren::PAINTED.iter().map(|p| p.to_string()).collect::<Vec<_>>().iter()) {
            assert!(pnp_core::util::is_art(a), "{a}");
        }
    }
}
