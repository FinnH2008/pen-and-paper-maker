//! App-Rahmen: Startseite oder Spieltisch, dazu kurze Meldungen.
//! Spätere Etappen (Bögen, Kampf, Story, KI, Sprache) kommen als weitere Module hier neben `chat` und `figures`.
mod chat;
pub mod figures;
mod generator;
mod start;
mod table;
mod tabletop;

use crate::art::Art;
use crate::session::Session;
use crate::store::{key_bytes, key_hex, Prefs, Store};
use crate::theme::{self, body};
use egui::{Color32, Context, Ui};
use pnp_core::Campaign;
use pnp_net::{Mode, Profile, Wake};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Debug, Default, Clone)]
pub struct Args {
    pub local: bool,
    pub data: Option<PathBuf>,
    pub demo: bool,
    pub join: Option<String>,
    pub name: Option<String>,
    pub password: String,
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
                _ => {}
            }
        }
        a
    }
}

#[derive(Default)]
pub struct Toasts(Vec<(String, bool, Instant)>);

impl Toasts {
    pub fn error(&mut self, text: impl Into<String>) {
        self.push(text.into(), true);
    }
    pub fn info(&mut self, text: impl Into<String>) {
        self.push(text.into(), false);
    }
    fn push(&mut self, text: String, error: bool) {
        self.0.retain(|t| t.0 != text);
        self.0.push((text, error, Instant::now()));
        if self.0.len() > 4 {
            self.0.remove(0);
        }
    }

    fn show(&mut self, ctx: &Context) {
        self.0.retain(|t| t.2.elapsed() < Duration::from_millis(if t.1 { 6000 } else { 3500 }));
        if self.0.is_empty() {
            return;
        }
        egui::Area::new(egui::Id::unique("meldungen")).order(egui::Order::Tooltip).anchor(egui::Align2::CENTER_BOTTOM, [0.0, -18.0]).interactable(false).show(ctx, |ui| {
            ui.vertical_centered(|ui| {
                for (text, error, _) in &self.0 {
                    let (fill, line) = if *error { (Color32::from_rgb(0x35, 0x15, 0x0f), theme::EMBER) } else { (Color32::from_rgb(0x24, 0x1f, 0x18), theme::BRASS) };
                    egui::Frame::new().fill(fill).stroke(egui::Stroke::new(1.0, line)).corner_radius(4).inner_margin(egui::Margin::symmetric(16, 8)).show(ui, |ui| {
                        ui.set_max_width(520.0);
                        ui.add(egui::Label::new(egui::RichText::new(text).font(body(16.0)).color(theme::INK)).wrap());
                    });
                }
            });
        });
        ctx.request_repaint_after(Duration::from_millis(250));
    }
}

/// Alles, was Startseite und Tisch gemeinsam brauchen.
pub struct Shell {
    pub art: Art,
    pub store: Store,
    pub prefs: Prefs,
    pub mode: Mode,
    pub toasts: Toasts,
    ctx: Context,
}

impl Shell {
    pub fn wake(&self) -> Wake {
        let ctx = self.ctx.clone();
        Arc::new(move || ctx.request_repaint())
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

enum Screen {
    Start(Box<start::Start>),
    Table(Box<table::Table>),
}

pub struct App {
    shell: Shell,
    screen: Screen,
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
        let mut shell = Shell { art: Art::default(), store, prefs, mode, toasts: Toasts::default(), ctx: ctx.clone() };
        shell.save_prefs();
        let start = start::Start::new(&shell);
        let mut app = App { shell, screen: Screen::Start(Box::new(start)) };
        if args.demo {
            if let Some(s) = app.shell.host(pnp_core::data::demo_campaign(), &args.password) {
                app.screen = Screen::Table(Box::new(table::Table::new(ctx, s)));
            }
        } else if let Some(t) = &args.join {
            let ticket = std::fs::read_to_string(t).unwrap_or_else(|_| t.clone());
            let (name, color) = (app.shell.prefs.name.clone(), app.shell.prefs.color.clone());
            if let Some(s) = app.shell.join(ticket.trim(), &name, &color, &args.password) {
                app.screen = Screen::Table(Box::new(table::Table::new(ctx, s)));
            }
        }
        app
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        let next = match &mut self.screen {
            Screen::Start(s) => s.ui(ui, &mut self.shell).map(|session| Screen::Table(Box::new(table::Table::new(&ctx, session)))),
            Screen::Table(t) => t.ui(ui, &mut self.shell).map(|notice| {
                let mut s = start::Start::new(&self.shell);
                s.notice = notice;
                Screen::Start(Box::new(s))
            }),
        };
        if let Some(n) = next {
            self.screen = n;
        }
        self.shell.toasts.show(&ctx);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        if let Screen::Table(t) = &mut self.screen {
            t.close(&mut self.shell);
        }
    }

    fn persist_egui_memory(&self) -> bool {
        false
    }

    fn clear_color(&self, _visuals: &egui::Visuals) -> [f32; 4] {
        theme::NIGHT.to_normalized_gamma_f32()
    }
}
