//! Reiter „Tisch“: Einladung, Mitspieler, Regeln und die angeschaute Szene. Grafik und Ton: Einstellungsmenü.
use super::Shell;
use crate::ki::{life_data, Ki};
use crate::session::{Session, Side};
use crate::theme::{self, body, bold};
use crate::design::{self as widgets, btn};
use egui::{vec2, Color32, Id, Ui};
use pnp_core::Scene;
use serde_json::{json, Value};

/// Regeln am Tisch: Schlüssel wie in der Kampagnendatei (camelCase), Beschriftung.
pub(super) const RULES: [(&str, &str); 7] = [
    ("createChars", "Spieler dürfen Figuren anlegen"),
    ("doors", "Spieler dürfen Türen öffnen"),
    ("locked", "Bewegung der Spieler sperren"),
    ("gmRollsHidden", "Meine Würfe sind standardmäßig verdeckt"),
    ("draw", "Spieler dürfen zeichnen"),
    ("npcChat", "Spieler dürfen mit NPCs reden"),
    (pnp_rules::guard::FREE_KEY, "Spieler dürfen Bogen frei ändern"),
];

const TINT_NAMES: [(&str, &str); 7] = [("day", "Tag"), ("dusk", "Dämmerung"), ("night", "Nacht"), ("cave", "Höhle"), ("blood", "Blutrot"), ("toxic", "Giftig"), ("neon", "Neon")];
const WEATHER_NAMES: [(&str, &str); 8] =
    [("none", "Klar"), ("rain", "Regen"), ("storm", "Gewitter"), ("snow", "Schnee"), ("fog", "Dunst"), ("embers", "Funkenflug"), ("leaves", "Laubtreiben"), ("stars", "Sternenfunkeln")];
const FOG_NAMES: [(&str, &str); 3] = [("off", "Aus"), ("manual", "Von Hand aufdecken"), ("auto", "Automatisch nach Sicht")];

/// Textfeld, das erst beim Verlassen (oder mit Enter) übernommen wird.
#[derive(Default)]
pub(super) struct Draft(Option<(Id, String)>);

impl Draft {
    fn show(&mut self, ui: &mut Ui, id: Id, current: &str, limit: usize) -> Option<String> {
        let mut text = match &self.0 {
            Some((i, t)) if *i == id => t.clone(),
            _ => current.to_string(),
        };
        let resp = widgets::field(ui, widgets::input(&mut text, "Name").id(id).char_limit(limit));
        if resp.changed() || resp.has_focus() {
            self.0 = Some((id, text.clone()));
        }
        if !resp.lost_focus() {
            return None;
        }
        self.0 = None;
        let text = text.trim().to_string();
        (!text.is_empty() && text != current).then_some(text)
    }
}

/// Auswahlliste mit festen (Wert, Name)-Paaren; Some = neu gewählt.
fn choose(ui: &mut Ui, id: &str, label: &str, current: &str, items: &[(&'static str, &str)]) -> Option<&'static str> {
    widgets::label(ui, label);
    let name = items.iter().find(|i| i.0 == current).map_or(current, |i| i.1);
    let mut pick = None;
    widgets::combo(ui, id, ui.available_width(), name, |ui| {
        for (value, name) in items {
            if ui.selectable_label(*value == current, *name).clicked() && *value != current {
                pick = Some(*value);
            }
        }
    });
    pick
}

/// Schalter der lebendigen Welt: gehen, rufen, reagieren.
fn living_world(ui: &mut Ui, shell: &mut Shell, s: &Session, out: &mut Vec<Value>) {
    widgets::section(ui, "Lebendige Welt");
    let mut rules = life_data::rules(&s.state);
    let before = rules.clone();
    let mut on = !rules.aus;
    widgets::toggle(ui, &mut on, "Figuren leben von selbst");
    rules.aus = !on;
    if on {
        widgets::hint(ui, "NPCs gehen umher, schauen zur Gruppe, rufen und reagieren auf das, was sie sehen. Im Kampf und solange du eine Figur ausgewählt hast, rührt sich nichts.");
        widgets::toggle(ui, &mut rules.pause, "Angehalten");
        let mut times = vec![("", "wie das Licht der Szene")];
        times.extend(life_data::TIMES);
        if let Some(v) = choose(ui, "tageszeit", "Tageszeit", &rules.zeit, &times) {
            rules.zeit = v.into();
        }
    }
    if rules != before {
        out.push(life_data::set_rules(&rules));
    }
    if !on || !Ki::AVAILABLE {
        return;
    }
    let waiting = shell.ki.lives_waiting();
    if waiting > 0 {
        widgets::hint(ui, format!("Die KI schreibt nebenbei Zurufe: noch {waiting}."));
        if btn("Aufhören").ghost().small().show(ui, &mut shell.art).clicked() {
            shell.ki.stop_lives();
        }
        return;
    }
    let lacking = crate::ki::lacking(&s.state);
    if !lacking.is_empty() {
        widgets::hint(ui, format!("{} Figuren rufen noch allgemeine Sätze.", lacking.len()));
        let ready = shell.ki.info.loaded.is_some();
        if btn("Eigene Zurufe schreiben lassen").icon("crystal-ball").small().enabled(ready).tip("Die KI schreibt für jede Figur Zurufe und einen Tagesablauf; braucht ein geladenes Modell.").show(ui, &mut shell.art).clicked() {
            shell.ki.write_lives(lacking);
        }
    }
}

pub(super) fn scene_settings(draft: &mut Draft, ui: &mut Ui, sc: &Scene, out: &mut Vec<Value>) {
    let set = |path: &[&str], value: Value| {
        let mut full = vec!["scenes", sc.id.as_str()];
        full.extend(path);
        json!({ "type": "set", "path": full, "value": value })
    };
    widgets::label(ui, "Name der Szene");
    if let Some(name) = draft.show(ui, Id::unique(("szenenname", &sc.id)), &sc.name, 100) {
        out.push(set(&["name"], name.into()));
    }
    if let Some(v) = choose(ui, "stimmung", "Stimmung", &sc.tint, &TINT_NAMES) {
        out.push(set(&["tint"], v.into()));
    }
    if let Some(v) = choose(ui, "wetter", "Wetter", &sc.weather, &WEATHER_NAMES) {
        out.push(set(&["weather"], v.into()));
    }
    if let Some(v) = choose(ui, "nebel", "Nebel", &sc.fog.mode, &FOG_NAMES) {
        out.push(set(&["fog", "mode"], v.into()));
    }
    ui.add_space(3.0);
    let mut grid = sc.grid.on;
    if widgets::toggle(ui, &mut grid, "Raster anzeigen") {
        out.push(set(&["grid", "on"], grid.into()));
    }
    if sc.grid.on {
        let mut percent = (sc.grid.alpha * 100.0).round().clamp(0.0, 100.0) as u32;
        if widgets::slider(ui, &mut percent, 5..=100, "Deckkraft") {
            out.push(set(&["grid", "alpha"], (f64::from(percent) / 100.0).into()));
        }
    }
}

#[derive(Default)]
pub struct Tabletop {
    kick: Option<String>,
    campaign: Draft,
    scene: Draft,
    me: Draft,
}

impl Tabletop {
    /// `view` = die Szene, die gerade zu sehen ist.
    pub fn ui(&mut self, ui: &mut Ui, shell: &mut Shell, s: &Session, view: &str, out: &mut Vec<Value>) {
        egui::ScrollArea::vertical().id_salt("tisch").auto_shrink(false).show(ui, |ui| {
            egui::Frame::new().inner_margin(8).show(ui, |ui| {
                ui.set_width(ui.available_width());
                if let Side::Host(h) = &s.side {
                    widgets::section(ui, "Einladung");
                    widgets::hint(ui, "Schick sie deinen Spielern. Wer sie hat, kann sich an deinen Tisch setzen.");
                    ui.add_space(4.0);
                    if btn("Einladung kopieren").icon("share").primary().wide().show(ui, &mut shell.art).clicked() {
                        ui.ctx().copy_text(h.ticket.clone());
                        shell.toasts.info("Einladung kopiert.");
                    }
                    if shell.mode == pnp_net::Mode::Loopback {
                        widgets::hint(ui, "Lokaler Testmodus: nur auf diesem Rechner erreichbar.");
                    } else if !h.relay && !h.ticket.is_empty() {
                        widgets::hint(ui, "Keine Verbindung zum Vermittlungsserver: nur im selben Netz erreichbar.");
                    }
                    if !h.password.is_empty() {
                        widgets::hint(ui, "Zusätzlich braucht man das Raumpasswort.");
                    }
                    ui.add_space(8.0);
                    widgets::divider(ui);
                }
                widgets::section(ui, "Mitspieler");
                if s.state.players.is_empty() {
                    widgets::hint(ui, "Noch niemand da außer der Spielleitung.");
                }
                for p in s.state.players.values() {
                    ui.horizontal(|ui| {
                        let (rect, _) = ui.allocate_exact_size(vec2(20.0, 20.0), egui::Sense::hover());
                        let color = if p.online { theme::hex(&p.color) } else { Color32::from_gray(80) };
                        widgets::gem(ui, rect.center(), 6.0, color, if p.online { 0.8 } else { 0.0 });
                        ui.label(egui::RichText::new(&p.name).font(bold(15.5)).color(theme::INK));
                        let chars: Vec<&str> = s.state.chars.values().filter(|c| c.owners.get(&p.id) == Some(&true)).map(|c| c.name.as_str()).collect();
                        let mut note = chars.join(", ");
                        if !p.online {
                            note = "nicht verbunden".into();
                        }
                        ui.label(egui::RichText::new(note).font(body(13.0)).color(theme::INK_2));
                        if s.is_gm() {
                            let sure = self.kick.as_deref() == Some(p.id.as_str());
                            let b = if sure { btn("Wirklich entfernen").danger() } else { btn("").icon("exit-door").ghost().tip("Vom Tisch entfernen") };
                            if b.small().show(ui, &mut shell.art).clicked() {
                                if sure {
                                    out.push(json!({ "type": "player.kick", "id": p.id }));
                                    self.kick = None;
                                } else {
                                    self.kick = Some(p.id.clone());
                                }
                            }
                        }
                    });
                }
                if s.is_gm() {
                    ui.add_space(8.0);
                    widgets::divider(ui);
                    widgets::section(ui, "Regeln am Tisch");
                    let rules = serde_json::to_value(&s.state.settings).unwrap_or_default();
                    for (key, label) in RULES {
                        let mut v = rules[key] == true;
                        if widgets::toggle(ui, &mut v, label) {
                            out.push(json!({ "type": "set", "path": ["settings", key], "value": v }));
                        }
                    }
                    ui.add_space(8.0);
                    widgets::divider(ui);
                    living_world(ui, shell, s, out);
                    if let Some(sc) = s.state.scenes.get(view) {
                        ui.add_space(8.0);
                        widgets::divider(ui);
                        widgets::section(ui, "Diese Szene");
                        scene_settings(&mut self.scene, ui, sc, out);
                    }
                    ui.add_space(8.0);
                    widgets::divider(ui);
                    widgets::section(ui, "Kampagne");
                    widgets::label(ui, "Name der Kampagne");
                    if let Some(name) = self.campaign.show(ui, Id::unique("kampagnenname"), &s.state.name, 80) {
                        out.push(json!({ "type": "set", "path": ["name"], "value": name }));
                    }
                } else if let Some(p) = s.state.players.get(s.me()) {
                    ui.add_space(8.0);
                    widgets::divider(ui);
                    widgets::section(ui, "Du am Tisch");
                    widgets::label(ui, "Dein Name");
                    if let Some(name) = self.me.show(ui, Id::unique("eigener-name"), &p.name, 40) {
                        shell.prefs.name = name.clone();
                        shell.save_prefs();
                        out.push(json!({ "type": "player.set", "name": name }));
                    }
                    widgets::label(ui, "Deine Farbe");
                    let mut color = p.color.clone();
                    if widgets::swatches(ui, &mut color, &pnp_core::util::COLORS) {
                        shell.prefs.color = color.clone();
                        shell.save_prefs();
                        out.push(json!({ "type": "player.set", "color": color }));
                    }
                }
            });
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use pnp_core::{apply_json, Actor, Env};

    /// Jeder Schalter muss das Feld treffen, das die Spielregeln lesen.
    #[test]
    fn jede_einstellung_wirkt() {
        let mut c = pnp_core::data::demo_campaign();
        for (key, _) in RULES {
            let before = serde_json::to_value(&c.settings).unwrap()[key].as_bool().unwrap_or_else(|| panic!("{key} fehlt"));
            apply_json(&mut c, &json!({ "type": "set", "path": ["settings", key], "value": !before }), &Actor::Gm, &mut Env::new()).unwrap();
            assert_eq!(serde_json::to_value(&c.settings).unwrap()[key], !before, "{key}");
        }
        assert!(c.settings.extra.keys().all(|k| RULES.iter().all(|r| r.0 != k)));
        assert!(!c.settings.create_chars && !c.settings.doors && c.settings.locked && c.settings.gm_rolls_hidden);
        let id = c.scene.clone();
        for (path, value) in [("weather", json!("snow")), ("tint", json!("blood")), ("name", json!("Keller"))] {
            apply_json(&mut c, &json!({ "type": "set", "path": ["scenes", id, path], "value": value }), &Actor::Gm, &mut Env::new()).unwrap();
        }
        let sc = &c.scenes[&id];
        assert_eq!((sc.weather.as_str(), sc.tint.as_str(), sc.name.as_str()), ("snow", "blood", "Keller"));
        assert!(TINT_NAMES.iter().map(|t| t.0).eq(pnp_core::TINTS) && WEATHER_NAMES.iter().map(|w| w.0).eq(pnp_core::WEATHER));
    }
}
