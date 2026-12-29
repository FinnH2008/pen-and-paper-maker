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

    fn show(&mut self, ctx: &Context, art: &mut Art) {
        let life = |error: bool| if error { 6.0 } else { 3.5 };
        self.0.retain(|t| t.2.elapsed().as_secs_f32() < life(t.1));
        let list: Vec<_> = self.0.iter().map(|(t, e, at)| (t.as_str(), *e, at.elapsed().as_secs_f32(), life(*e) - at.elapsed().as_secs_f32())).collect();
        design::toasts(ctx, art, &list);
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

/// Beispielabenteuer, die Figuren mit den gemalten Porträts.
pub fn demo_campaign() -> Campaign {
    let mut c = pnp_core::data::demo_campaign();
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
        design::install(ctx, shell.prefs.calm);
        let start = start::Start::new(&shell);
        let mut gate = Gate::default();
        gate.open(ctx);
        let mut app = App { shell, screen: Screen::Start(Box::new(start)), next: None, gate };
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
        if next.is_some() && self.next.is_none() {
            self.next = next;
            self.gate.close(&ctx);
        }
        let kit = design::kit(&ctx);
        if self.gate.show(&ctx, &kit) {
            if let Some(n) = self.next.take() {
                self.screen = n;
                ctx.request_repaint();
            }
        }
        self.shell.toasts.show(&ctx, &mut self.shell.art);
        kit.paint_fx(&ctx);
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

#[cfg(test)]
mod tests {
    #[test]
    fn beispielabenteuer_traegt_gueltige_portraets() {
        let c = super::demo_campaign();
        assert_eq!(c.chars.values().filter(|c| c.art.starts_with("ui:")).count(), 7);
        for a in c.chars.values().map(|c| &c.art).chain(super::figures::PAINTED.iter().map(|p| p.to_string()).collect::<Vec<_>>().iter()) {
            assert!(pnp_core::util::is_art(a), "{a}");
        }
    }
}
