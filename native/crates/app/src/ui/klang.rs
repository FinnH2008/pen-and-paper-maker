//! Soundboard der Spielleitung: Zifferntasten, Atmosphären, Geräusche, eigene Dateien und Musik, Klang je Szene.
//! Hier entstehen nur Aktionen; gehört wird über `crate::sound::Player` bei allen am Tisch.
use super::Shell;
use crate::design::{self as widgets, btn};
use crate::session::Session;
use crate::sound::{self, Player, AMB, MAX_KEYS};
use crate::theme::{self, body, bold};
use egui::{Ui, Vec2};
use pnp_audio::{AMBIENCES, SFX};
use pnp_core::state::BoardKey;
use pnp_core::util::{now_ms, uid};
use pnp_core::Campaign;
use serde_json::{json, Value};

/// Fertige Mischungen: (Name, Atmosphären mit Lautstärke)
const MOODS: [(&str, &[(&str, f64)]); 8] = [
    ("Schankraum", &[("tavern", 0.7), ("fire", 0.35)]),
    ("Regennacht", &[("rain", 0.6), ("night", 0.4)]),
    ("Lagerfeuer", &[("fire", 0.6), ("night", 0.5), ("forest", 0.2)]),
    ("Unwetter auf See", &[("storm", 0.6), ("sea", 0.7)]),
    ("Gruft", &[("cave", 0.6), ("horror", 0.5)]),
    ("Markttag", &[("city", 0.7)]),
    ("Belagerung", &[("battle", 0.6), ("fire", 0.4), ("wind", 0.3)]),
    ("Sternenfahrt", &[("spaceship", 0.6)]),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Hash)]
enum Page {
    #[default]
    Ambience,
    Effects,
    Files,
}

#[derive(Default)]
pub struct Soundboard {
    page: Page,
    /// Datei, deren Löschen noch bestätigt werden muss
    sure: String,
    /// ohne Dateidialog (nicht Windows): Pfad zum Eintippen
    #[cfg(not(windows))]
    path: String,
}

fn label_of(k: &BoardKey) -> (&str, &str) {
    let built_in = match k.sfx.strip_prefix(AMB) {
        Some(id) => AMBIENCES.iter().find(|a| a.id == id),
        None => SFX.iter().find(|s| s.id == k.sfx),
    };
    match built_in {
        Some(s) if k.asset.is_empty() => (s.name, s.icon),
        _ => (&k.name, "musical-notes"),
    }
}

/// Neu hochgeladene Dateien aufs Board legen.
pub fn imported(state: &Campaign, files: Vec<sound::Imported>, shell: &mut Shell, out: &mut Vec<Value>) {
    for (asset, name) in files {
        if state.board.values().any(|k| k.asset == asset) {
            shell.toasts.info(format!("„{name}“ liegt schon auf dem Soundboard."));
        } else {
            shell.toasts.info(format!("„{name}“ ist bereit."));
            out.push(sound::set_key(&BoardKey { id: uid("b", 10), name, asset, vol: 1.0, ..BoardKey::default() }));
        }
    }
}

/// Rechtsklick auf einen eingebauten Klang: auf eine Zifferntaste legen oder wieder herunternehmen.
fn favourite(state: &Campaign, sfx: &str, name: &str, shell: &mut Shell, out: &mut Vec<Value>) {
    if let Some(k) = state.board.values().find(|k| k.asset.is_empty() && k.sfx == sfx) {
        out.push(json!({ "type": "del", "path": ["board", k.id] }));
    } else {
        match sound::free_slot(state) {
            Some(n) => {
                out.push(sound::set_key(&BoardKey { id: uid("b", 10), name: name.into(), sfx: sfx.into(), vol: 1.0, n: n.into(), ..BoardKey::default() }));
                shell.toasts.info(format!("{name} liegt auf Taste {n}."));
            }
            None => shell.toasts.info("Alle neun Tasten sind belegt."),
        }
    }
}

/// Zweispaltiges Raster.
fn grid<T>(ui: &mut Ui, items: &[T], mut add: impl FnMut(&mut Ui, &T)) {
    for row in items.chunks(2) {
        ui.columns(2, |cols| {
            for (ui, item) in cols.iter_mut().zip(row) {
                add(ui, item);
            }
        });
    }
}

fn percent(ui: &mut Ui, value: f64, name: &str) -> Option<f64> {
    let mut v = (value.clamp(0.0, 1.0) * 100.0).round() as u32;
    widgets::slider(ui, &mut v, 5..=100, name).then(|| f64::from(v) / 100.0)
}

impl Soundboard {
    pub fn ui(&mut self, ui: &mut Ui, shell: &mut Shell, player: &mut Player, s: &Session, view: &str, out: &mut Vec<Value>) {
        if !s.is_gm() {
            widgets::hint(ui, "Das Soundboard bedient die Spielleitung. Deine Lautstärken stellst du in den Einstellungen ein.");
            return;
        }
        let state = &s.state;
        if btn("Alles still").icon("speaker-off").danger().wide().tip("Geräusche, Musik und Atmosphären bei allen beenden").show(ui, &mut shell.art).clicked() {
            out.extend(sound::silence());
        }
        egui::ScrollArea::vertical().id_salt("klang").auto_shrink([false, false]).show(ui, |ui| {
            ui.set_width(ui.available_width() - 6.0);
            now_playing(ui, shell, state, out);
            keys(ui, shell, state, out);
            ui.add_space(4.0);
            widgets::segmented(ui, &mut self.page, &[(Page::Ambience, "Atmosphäre"), (Page::Effects, "Geräusche"), (Page::Files, "Eigene")]);
            ui.add_space(4.0);
            match self.page {
                Page::Ambience => ambiences(ui, shell, state, view, out),
                Page::Effects => effects(ui, shell, state, out),
                Page::Files => self.files(ui, shell, player, state, out),
            }
        });
    }

    fn files(&mut self, ui: &mut Ui, shell: &mut Shell, player: &mut Player, state: &Campaign, out: &mut Vec<Value>) {
        let room = state.board.len() < MAX_KEYS;
        let text = if player.importing() { "Wird geprüft …" } else { "Datei hochladen" };
        let free = room && !player.importing();
        #[cfg(not(windows))]
        widgets::field(ui, widgets::input(&mut self.path, "Pfad zur Tondatei"));
        if btn(text).icon("cloud-upload").primary().wide().enabled(free).show(ui, &mut shell.art).clicked() {
            #[cfg(windows)]
            let paths = rfd::FileDialog::new().add_filter("Tondatei", &["wav", "mp3", "ogg", "flac", "m4a", "aac"]).pick_files().unwrap_or_default();
            #[cfg(not(windows))]
            let paths: Vec<std::path::PathBuf> = Some(std::mem::take(&mut self.path)).filter(|p| !p.trim().is_empty()).map(|p| p.trim().into()).into_iter().collect();
            for path in paths.into_iter().take(10) {
                player.import(path, ui.ctx());
            }
        }
        widgets::hint(ui, format!("WAV, MP3, OGG, FLAC oder M4A, höchstens {} MB. Die Mitspieler bekommen eine Datei beim ersten Abspielen.", sound::MAX_FILE / 1024 / 1024));
        for k in state.board.values().filter(|k| !k.asset.is_empty()) {
            let playing = state.audio.music.as_ref().is_some_and(|m| m.on && m.asset == k.asset);
            let on_key = (1.0..=9.0).contains(&k.n);
            widgets::card(ui, &k.id, theme::BRASS, playing, |ui| {
                ui.horizontal(|ui| {
                    if on_key {
                        ui.label(egui::RichText::new(format!("{}", k.n)).font(bold(15.0)).color(theme::BRASS_HI));
                    }
                    ui.add(egui::Label::new(egui::RichText::new(&k.name).font(body(15.5)).color(theme::INK)).truncate());
                });
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing = Vec2::new(5.0, 5.0);
                    if btn("Einmal").icon("play-button").small().tip("Für alle abspielen").show(ui, &mut shell.art).clicked() {
                        out.push(json!({ "type": "board.play", "id": k.id }));
                    }
                    if btn("Musik").icon("musical-notes").small().on(playing).tip("In Schleife als Musik, mit Überblenden").show(ui, &mut shell.art).clicked() {
                        out.push(if playing {
                            json!({ "type": "del", "path": ["audio", "music"] })
                        } else {
                            let vol = state.audio.music.as_ref().map_or(0.7, |m| m.vol);
                            json!({ "type": "set", "path": ["audio", "music"], "value": { "asset": k.asset, "name": k.name, "vol": vol, "loop": true, "at": now_ms(), "on": true } })
                        });
                    }
                    if btn("").icon("keyboard").small().on(on_key).tip("Auf eine Zifferntaste legen").show(ui, &mut shell.art).clicked() {
                        match (on_key, sound::free_slot(state)) {
                            (true, _) => out.push(sound::set_key(&BoardKey { n: 0.0, ..k.clone() })),
                            (false, Some(n)) => out.push(sound::set_key(&BoardKey { n: n.into(), ..k.clone() })),
                            (false, None) => shell.toasts.info("Alle neun Tasten sind belegt."),
                        }
                    }
                    let sure = self.sure == k.id;
                    let delete = if sure { btn("Wirklich?").danger() } else { btn("").icon("trash-can").ghost() };
                    if delete.small().show(ui, &mut shell.art).clicked() {
                        if sure {
                            out.push(json!({ "type": "del", "path": ["board", k.id] }));
                            if playing {
                                out.push(json!({ "type": "del", "path": ["audio", "music"] }));
                            }
                            self.sure.clear();
                        } else {
                            self.sure.clone_from(&k.id);
                        }
                    }
                });
            });
        }
    }
}

fn now_playing(ui: &mut Ui, shell: &mut Shell, state: &Campaign, out: &mut Vec<Value>) {
    let Some(m) = state.audio.music.as_ref().filter(|m| m.on) else { return };
    widgets::section(ui, "Musik");
    ui.add(egui::Label::new(egui::RichText::new(&m.name).font(body(15.5)).color(theme::INK)).truncate());
    if let Some(v) = percent(ui, m.vol, "Für alle") {
        out.push(json!({ "type": "set", "path": ["audio", "music", "vol"], "value": v }));
    }
    let mut looped = m.looped;
    if widgets::toggle(ui, &mut looped, "In Schleife") {
        out.push(json!({ "type": "set", "path": ["audio", "music", "loop"], "value": looped }));
    }
    if btn("Musik ausblenden").icon("stop-sign").small().show(ui, &mut shell.art).clicked() {
        out.push(json!({ "type": "del", "path": ["audio", "music"] }));
    }
}

fn keys(ui: &mut Ui, shell: &mut Shell, state: &Campaign, out: &mut Vec<Value>) {
    widgets::section(ui, "Zifferntasten");
    let keys: Vec<(u8, &BoardKey)> = (1..=9).filter_map(|n| sound::key_on(state, n).map(|k| (n, k))).collect();
    if keys.is_empty() {
        widgets::hint(ui, "Rechtsklick auf eine Atmosphäre oder ein Geräusch legt es auf eine Taste 1–9.");
        return;
    }
    grid(ui, &keys, |ui, (n, k)| {
        let (name, icon) = label_of(k);
        let on = k.sfx.strip_prefix(AMB).is_some_and(|id| state.audio.amb.contains_key(id));
        let text = format!("{n}  {}", name.chars().take(14).collect::<String>());
        let r = btn(&text).icon(icon).small().wide().on(on).tip(name).show(ui, &mut shell.art);
        if r.clicked() {
            out.push(sound::press(state, k));
        }
        if r.secondary_clicked() {
            out.push(if k.asset.is_empty() { json!({ "type": "del", "path": ["board", k.id] }) } else { sound::set_key(&BoardKey { n: 0.0, ..(*k).clone() }) });
        }
    });
}

fn ambiences(ui: &mut Ui, shell: &mut Shell, state: &Campaign, view: &str, out: &mut Vec<Value>) {
    widgets::label(ui, "Stimmungen");
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(5.0, 5.0);
        for (name, mix) in MOODS {
            let on = state.audio.amb.len() == mix.len() && mix.iter().all(|(id, _)| state.audio.amb.contains_key(*id));
            if btn(name).small().on(on).show(ui, &mut shell.art).clicked() {
                let value: serde_json::Map<String, Value> = mix.iter().filter(|_| !on).map(|(id, v)| (id.to_string(), json!(v))).collect();
                out.push(json!({ "type": "set", "path": ["audio", "amb"], "value": value }));
            }
        }
    });
    widgets::label(ui, "Einzeln dazumischen");
    grid(ui, AMBIENCES, |ui, a| {
        let on = state.audio.amb.get(a.id).is_some_and(|v| *v > 0.0);
        let r = btn(a.name).icon(a.icon).small().wide().on(on).show(ui, &mut shell.art);
        if r.clicked() {
            out.push(sound::toggle_amb(state, a.id));
        }
        if r.secondary_clicked() {
            favourite(state, &format!("{AMB}{}", a.id), a.name, shell, out);
        }
    });
    for a in AMBIENCES {
        if let Some(level) = state.audio.amb.get(a.id).copied().filter(|v| *v > 0.0) {
            if let Some(v) = percent(ui, level, a.name) {
                out.push(json!({ "type": "set", "path": ["audio", "amb", a.id], "value": v }));
            }
        }
    }

    let Some(scene) = state.scenes.get(view) else { return };
    widgets::section(ui, "Diese Szene");
    let saved = pnp_core::sound::scene_sound(scene);
    widgets::hint(
        ui,
        match &saved {
            Some(a) => {
                let mut parts: Vec<&str> = AMBIENCES.iter().filter(|x| a.amb.contains_key(x.id)).map(|x| x.name).collect();
                parts.extend(a.music.as_ref().map(|m| m.name.as_str()));
                let parts = if parts.is_empty() { "Stille".to_string() } else { parts.join(", ") };
                format!("„{}“ klingt nach: {parts}. Das gilt von selbst, sobald die Gruppe hierher kommt.", scene.name)
            }
            None => format!("„{}“ hat noch keinen eigenen Klang; beim Wechsel hierher läuft weiter, was gerade spielt.", scene.name),
        },
    );
    if btn("Jetzigen Klang merken").icon("check-mark").small().primary().wide().show(ui, &mut shell.art).clicked() {
        let music = state.audio.music.as_ref().filter(|m| m.on);
        out.push(json!({ "type": "set", "path": ["scenes", view, "sound"], "value": { "amb": state.audio.amb, "music": music } }));
    }
    if saved.is_some() && btn("Vergessen").icon("trash-can").small().ghost().show(ui, &mut shell.art).clicked() {
        out.push(json!({ "type": "del", "path": ["scenes", view, "sound"] }));
    }
}

fn effects(ui: &mut Ui, shell: &mut Shell, state: &Campaign, out: &mut Vec<Value>) {
    widgets::hint(ui, "Klick: alle hören es. Rechtsklick: auf eine Zifferntaste legen.");
    grid(ui, SFX, |ui, f| {
        let kept = state.board.values().any(|k| k.asset.is_empty() && k.sfx == f.id);
        let r = btn(f.name).icon(f.icon).small().wide().on(kept).show(ui, &mut shell.art);
        if r.clicked() {
            out.push(json!({ "type": "sfx", "id": f.id }));
        }
        if r.secondary_clicked() {
            favourite(state, f.id, f.name, shell, out);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stimmungen_und_tasten_nennen_vorhandene_klaenge() {
        for (name, mix) in MOODS {
            assert!(mix.iter().all(|(id, _)| AMBIENCES.iter().any(|a| a.id == *id)), "{name}");
        }
        let key = |sfx: &str| BoardKey { sfx: sfx.into(), name: "x".into(), ..BoardKey::default() };
        assert_eq!(label_of(&key("door")).0, "Tür");
        assert_eq!(label_of(&key("amb-rain")).0, "Regen");
        assert_eq!(label_of(&BoardKey { asset: "snd-1".into(), ..key("") }).0, "x");
    }
}
