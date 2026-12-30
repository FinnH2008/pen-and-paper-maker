//! Einstellungsmenü für alle: Grafik, Ton und Sprach-Chat, Fenster; die Spielleitung zusätzlich Spielregeln.
//! Alles wird sofort gespeichert und angewandt (Ausnahme VSync: beim nächsten Start).
use super::tabletop::RULES;
use super::Shell;
use crate::design::{self as widgets, btn};
use crate::session::Session;
use crate::settings::{Layout, Talk, FPS, SCALES};
use crate::theme::{self, body};
use egui::{vec2, Context, Event, Ui};
use pnp_core::carry;
use serde_json::{json, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
enum Page {
    #[default]
    Gfx,
    Sound,
    Windows,
    Rules,
    Help,
    About,
}

/// Ob es offen ist, steht in `Shell::settings_open`.
#[derive(Default)]
pub struct Menu {
    page: Page,
    /// (Ausgabegeräte, Mikrofone); None = noch nicht gesucht
    devices: Option<(Vec<String>, Vec<String>)>,
    /// wartet auf die neue Sprechtaste
    capture: bool,
    mic_test: bool,
}

impl Menu {
    fn close(&mut self, shell: &mut Shell) {
        shell.settings_open = false;
        self.capture = false;
        self.devices = None;
        if self.mic_test {
            self.mic_test = false;
            shell.voice.mic_test = false;
        }
    }

    pub fn show(&mut self, ctx: &Context, shell: &mut Shell, session: Option<&Session>, out: &mut Vec<Value>) {
        if !shell.settings_open {
            return;
        }
        let gm = session.is_some_and(Session::is_gm);
        if self.page == Page::Rules && !gm {
            self.page = Page::Gfx;
        }
        let before = (shell.prefs.gfx.clone(), shell.prefs.sound.clone(), shell.prefs.calm);
        let guide = shell.prefs.guide.clone();
        let height = (ctx.content_rect().height() - 240.0).clamp(200.0, 540.0);
        let capture = self.capture;
        let open = widgets::window(ctx, "einstellungen", 540.0, "Einstellungen", |ui| {
            let mut pages = vec![(Page::Gfx, "Grafik", "eyeball", 0), (Page::Sound, "Ton", "microphone", 0), (Page::Windows, "Fenster", "window", 0)];
            if gm {
                pages.push((Page::Rules, "Spiel", "crown", 0));
            }
            pages.push((Page::Help, "Hilfe", "open-book", 0));
            pages.push((Page::About, "Über", "info", 0));
            widgets::tabs(ui, &mut shell.art, &mut self.page, &pages);
            let page = self.page;
            egui::ScrollArea::vertical().id_salt("einstellungen").max_height(height).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.set_min_height(height);
                widgets::slide_in(ui, page, vec2(30.0, 0.0), |ui| match page {
                    Page::Gfx => gfx(ui, shell),
                    Page::Sound => self.sound(ui, shell),
                    Page::Windows => windows(ui, shell),
                    Page::Help => help(ui, shell),
                    Page::About => super::aktualisieren::about(ui, shell, session.is_some()),
                    Page::Rules => {
                        if let Some(s) = session {
                            rules(ui, s, out);
                        }
                    }
                });
            });
            ui.add_space(8.0);
            if btn("Fertig").icon("check-mark").primary().wide().show(ui, &mut shell.art).clicked() {
                shell.settings_open = false;
            }
        });
        let now = (&shell.prefs.gfx, &shell.prefs.sound, shell.prefs.calm);
        if (&before.0, &before.1, before.2) != now {
            if before.0.fullscreen != shell.prefs.gfx.fullscreen {
                shell.apply_fullscreen();
            }
            if before.1 != shell.prefs.sound {
                shell.apply_sound();
            }
            shell.apply_gfx(ctx);
            shell.save_prefs();
        }
        if guide != shell.prefs.guide {
            shell.save_prefs();
        }
        // Esc während der Tastenwahl bricht nur die Wahl ab
        if !shell.settings_open || (!open && !capture) {
            self.close(shell);
        }
    }

    fn sound(&mut self, ui: &mut Ui, shell: &mut Shell) {
        let devices = self.devices.get_or_insert_with(|| (pnp_audio::device_names(false), pnp_audio::device_names(true)));
        let sound = &mut shell.prefs.sound;
        widgets::section(ui, "Geräte");
        device(ui, "ausgabe", "Ausgabe", &devices.0, &mut sound.output);
        device(ui, "mikrofon", "Mikrofon", &devices.1, &mut sound.input);
        ui.horizontal(|ui| {
            if btn("Geräte neu suchen").small().show(ui, &mut shell.art).clicked() {
                self.devices = None;
            }
            if btn("Probeton").small().icon("ringing-bell").show(ui, &mut shell.art).clicked() {
                shell.audio.play_sfx("dice");
            }
        });
        ui.add_space(6.0);
        widgets::section(ui, "Lautstärken");
        for (value, name) in
            [(&mut sound.master, "Gesamt"), (&mut sound.voice, "Stimmen"), (&mut sound.effects, "Geräusche"), (&mut sound.ambience, "Atmosphäre"), (&mut sound.music, "Musik")]
        {
            widgets::slider(ui, value, 0..=100, name);
        }
        ui.add_space(6.0);
        widgets::section(ui, "Sprach-Chat");
        widgets::segmented(ui, &mut sound.talk, &[(Talk::Key, "Sprechtaste"), (Talk::Voice, "Offenes Mikro")]);
        if sound.talk == Talk::Voice {
            widgets::slider(ui, &mut sound.gate, 1..=60, "Schwelle");
        }
        if sound.talk == Talk::Key {
            ui.horizontal(|ui| {
                let name = if self.capture { "Taste drücken …".to_string() } else { key_name(&sound.key) };
                ui.label(egui::RichText::new("Sprechtaste:").font(body(15.0)));
                if btn(&name).small().on(self.capture).tip("Klicken und neue Taste drücken").show(ui, &mut shell.art).clicked() {
                    self.capture = !self.capture;
                }
            });
            if self.capture {
                let pressed = ui.input(|i| {
                    i.events.iter().find_map(|e| match e {
                        Event::Key { key, pressed: true, .. } => Some(*key),
                        _ => None,
                    })
                });
                if let Some(key) = pressed {
                    if key != egui::Key::Escape {
                        sound.key = key.name().to_string();
                    }
                    self.capture = false;
                }
            }
        }
        widgets::toggle(ui, &mut sound.denoise, "Rauschunterdrückung");
        widgets::toggle(ui, &mut sound.join, "Am Tisch gleich in den Sprach-Chat");
        ui.add_space(4.0);
        if btn(if self.mic_test { "Mikrofontest beenden" } else { "Mikrofon testen" }).icon("microphone").on(self.mic_test).wide().show(ui, &mut shell.art).clicked() {
            self.mic_test = !self.mic_test;
            shell.voice.mic_test = self.mic_test;
        }
        if self.mic_test {
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 20.0), egui::Sense::hover());
            let loud = shell.prefs.sound.talk == Talk::Voice && shell.audio.mic_level() > shell.prefs.sound.gate as f32 / 1000.0;
            let sending = shell.talk_held || loud;
            let text = if sending { "du wärst jetzt zu hören" } else { "noch nichts – Taste halten oder lauter sprechen" };
            widgets::bar(ui, egui::Id::unique("mikrofonpegel"), r, (shell.audio.mic_level() * 6.0).sqrt().min(1.0), text);
            widgets::keep_moving(ui.ctx());
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(50));
        }
        widgets::hint(ui, super::stimmen::HEADPHONES);
    }
}

pub fn key_name(name: &str) -> String {
    match name {
        "Space" => "Leertaste".into(),
        "Tab" => "Tabulator".into(),
        other => other.into(),
    }
}

fn device(ui: &mut Ui, id: &str, label: &str, names: &[String], chosen: &mut String) {
    widgets::label(ui, label);
    let current = if chosen.is_empty() { "Standardgerät" } else { chosen.as_str() }.to_string();
    widgets::combo(ui, id, ui.available_width(), &current, |ui| {
        if ui.selectable_label(chosen.is_empty(), "Standardgerät").clicked() {
            chosen.clear();
        }
        for name in names {
            if ui.selectable_label(chosen == name, name).clicked() {
                chosen.clone_from(name);
            }
        }
    });
}

fn gfx(ui: &mut Ui, shell: &mut Shell) {
    let detached = shell.prefs.layout.any_open();
    let g = &mut shell.prefs.gfx;
    widgets::section(ui, "Bild");
    widgets::toggle(ui, &mut g.fullscreen, "Vollbild (F11)");
    widgets::toggle(ui, &mut g.vsync, "VSync (kein Zerreißen des Bildes)");
    if g.vsync != shell.vsync_setting {
        widgets::hint(ui, "VSync wirkt beim nächsten Start.");
    } else if g.vsync && detached {
        widgets::hint(ui, "Mit abgelösten Fenstern pausiert VSync ab dem nächsten Start, damit alle flüssig bleiben.");
    }
    widgets::label(ui, "Bildgrenze (Bilder je Sekunde)");
    let names = FPS.map(|f| (f, if f == 0 { "Keine".to_string() } else { f.to_string() }));
    widgets::segmented(ui, &mut g.fps, &names.each_ref().map(|(v, n)| (*v, n.as_str())));
    ui.add_space(6.0);
    widgets::section(ui, "Oberfläche");
    widgets::toggle(ui, &mut g.effects, "Effekte (Funken, Dunst, Wetter, Blitze)");
    let mut animated = !shell.prefs.calm;
    if widgets::toggle(ui, &mut animated, "Animationen") {
        shell.prefs.calm = !animated;
    }
    widgets::label(ui, "Größe der Oberfläche");
    let names = SCALES.map(|s| (s, format!("{s} %")));
    widgets::segmented(ui, &mut g.scale, &names.each_ref().map(|(v, n)| (*v, n.as_str())));
}

fn windows(ui: &mut Ui, shell: &mut Shell) {
    widgets::section(ui, "Eigene Fenster");
    widgets::hint(ui, "Jeder Reiter und die Karte haben oben einen Knopf „In eigenes Fenster“. Die Fenster lassen sich auf andere Bildschirme schieben; ihre Lage wird gemerkt.");
    ui.add_space(6.0);
    let open = shell.prefs.layout.windows.values().filter(|w| w.open).count();
    ui.label(egui::RichText::new(format!("Gerade abgelöst: {open}")).font(body(15.0)).color(theme::INK));
    ui.add_space(4.0);
    if btn("Alle Fenster zurückholen").icon("return-arrow").wide().enabled(open > 0).show(ui, &mut shell.art).clicked() {
        for w in shell.prefs.layout.windows.values_mut() {
            w.open = false;
        }
        shell.save_prefs();
    }
    if btn("Anordnung vergessen").icon("trash-can").wide().tip("Falls ein Fenster außerhalb des Bildschirms gelandet ist").show(ui, &mut shell.art).clicked() {
        shell.prefs.layout = Layout::default();
        shell.save_prefs();
    }
}

fn help(ui: &mut Ui, shell: &mut Shell) {
    widgets::section(ui, "Einführung");
    widgets::hint(ui, "Was Pen & Paper ist und wo was liegt, erzählt und gezeigt.");
    if btn("Einführung wiederholen").icon("open-book").wide().primary().show(ui, &mut shell.art).clicked() {
        shell.replay_guide = true;
    }
    let mut voice = !shell.prefs.guide.silent;
    if widgets::toggle(ui, &mut voice, "Erzählerstimme (sonst nur Untertitel)") {
        shell.prefs.guide.silent = !voice;
    }
    ui.add_space(8.0);
    widgets::section(ui, "Hinweise während des Spiels");
    let mut tips = !shell.prefs.guide.tips_off;
    if widgets::toggle(ui, &mut tips, "Hinweise anzeigen") {
        shell.prefs.guide.tips_off = !tips;
    }
    if btn("Alle Hinweise noch einmal zeigen").icon("return-arrow").wide().enabled(!shell.prefs.guide.tips.is_empty()).show(ui, &mut shell.art).clicked() {
        shell.prefs.guide.tips.clear();
    }
    ui.add_space(8.0);
    widgets::section(ui, "Mitwirkende");
    widgets::hint(ui, "Erzähler: KI-Stimme, erzeugt mit Supertonic 3 (Supertone, OpenRAIL-M) und klanglich nachbearbeitet. Kein echter Mensch spricht.");
    widgets::hint(ui, "Eigene Aufnahmen ersetzen sie: Dateien wie „willkommen.mp3“ in einen Ordner „stimme“ neben die exe legen.");
}

fn rules(ui: &mut Ui, s: &Session, out: &mut Vec<Value>) {
    widgets::section(ui, "Regeln und Rechte am Tisch");
    let rules = serde_json::to_value(&s.state.settings).unwrap_or_default();
    for (key, label) in RULES {
        let mut v = rules[key] == true;
        if widgets::toggle(ui, &mut v, label) {
            out.push(json!({ "type": "set", "path": ["settings", key], "value": v }));
        }
    }
    widgets::label(ui, "Inventar der Spieler begrenzen nach");
    let mut mode = carry::mode(&s.state);
    if widgets::segmented(ui, &mut mode, &[(carry::Mode::Slots, "Plätzen"), (carry::Mode::Weight, "Gewicht"), (carry::Mode::Free, "gar nicht")]) {
        let v = match mode {
            carry::Mode::Slots => "slots",
            carry::Mode::Weight => "weight",
            carry::Mode::Free => "none",
        };
        out.push(json!({ "type": "set", "path": ["settings", carry::MODE_KEY], "value": v }));
    }
    widgets::label(ui, "Wer darf was benutzen (Klasse, Volk, Stufe, Attribut)");
    use pnp_rules::usable::{rule, Rule, RULE_KEY};
    let mut r = rule(&s.state);
    if widgets::segmented(ui, &mut r, &[(Rule::Strict, "streng"), (Rule::Hint, "nur Hinweis"), (Rule::Off, "aus")]) {
        let v = match r {
            Rule::Strict => "streng",
            Rule::Hint => "hinweis",
            Rule::Off => "aus",
        };
        out.push(json!({ "type": "set", "path": ["settings", RULE_KEY], "value": v }));
    }
    let mut level = u32::from(pnp_rules::guard::start_level(&s.state));
    if widgets::slider(ui, &mut level, 1..=20, "Neue Helden beginnen höchstens auf Stufe") {
        out.push(json!({ "type": "set", "path": ["settings", pnp_rules::guard::START_KEY], "value": level }));
    }
}
