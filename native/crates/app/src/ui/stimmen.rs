//! Reiter „Stimmen“: Sprach-Chat (Logik in `voice.rs`), Lautstärke je Mitspieler, Stimmzauber der Spielleitung
//! und Probehören. Der Chip mit Sprech-Anzeige steht auch oben auf der Karte.
use super::einstellungen::key_name;
use super::Shell;
use crate::art::Art;
use crate::design::{self as widgets, btn};
use crate::session::Session;
use crate::settings::Talk;
use crate::theme::{self, body, bold};
use crate::voice::{face, Voice};
use egui::{vec2, Color32, Response, RichText, Sense, Ui};
use pnp_audio::{VoiceEffect, VOICE_FX};
use pnp_core::util::now_ms;
use pnp_core::Campaign;
use serde_json::{json, Value};

/// (Sekunden, Beschriftung); 0 = bis aufgehoben
pub const DURATIONS: [(u32, &str); 4] = [(60, "1 Min"), (300, "5 Min"), (1800, "30 Min"), (0, "Offen")];

pub const HEADPHONES: &str = "Bitte Kopfhörer benutzen – es gibt keinen Echo-Ausgleich.";

pub fn effect(id: &str) -> Option<&'static VoiceEffect> {
    VOICE_FX.iter().find(|e| e.id == id)
}

/// Porträt mit Sprech-Anzeige.
fn head(ui: &mut Ui, art: &mut Art, voice: &Voice, state: &Campaign, pid: &str, size: f32) -> Response {
    let (name, image, color) = face(state, pid);
    let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::hover());
    widgets::portrait(ui, art, &image, &color, &name, rect);
    let talks = voice.talking.contains(pid);
    let t = widgets::soft(ui.ctx(), egui::Id::unique(("spricht", pid)), talks, 0.12);
    if t > 0.0 {
        ui.painter().circle_stroke(rect.center(), size * 0.5 + 1.0, egui::Stroke::new(1.5 + t * 1.5, theme::MOSS.gamma_multiply(t)));
    }
    resp
}

/// Kurzform für die Leiste über der Karte: Gesicht, Name, Zustand.
pub fn chip(ui: &mut Ui, art: &mut Art, voice: &Voice, state: &Campaign, pid: &str) {
    head(ui, art, voice, state, pid, 26.0);
    let name = face(state, pid).0;
    let talks = voice.talking.contains(pid);
    let entry = state.vc.get(pid);
    let color = if talks { theme::MOSS } else if entry.is_some_and(|v| !v.muted) { theme::INK } else { theme::INK_2 };
    ui.label(RichText::new(name).font(bold(13.5)).color(color));
    let fx = pnp_core::voice_effect_for(state, pid);
    if let Some(e) = effect(&fx) {
        art.show(ui, e.icon, 15.0, theme::BRASS_HI);
    }
}

fn left(state: &Campaign, pid: &str) -> Option<String> {
    let secs = (pnp_core::voice_until(state, pid)? - now_ms()).max(0) / 1000;
    Some(format!("{}:{:02}", secs / 60, secs % 60))
}

#[derive(Default)]
pub struct Stimmen {
    spell: usize,
    secs: usize,
    test: usize,
}

impl Stimmen {
    /// `_view` = die Szene, die gerade zu sehen ist; Aktionen (`{"type": …}`) landen in `out`.
    pub fn ui(&mut self, ui: &mut Ui, shell: &mut Shell, s: &Session, _view: &str, out: &mut Vec<Value>) {
        egui::ScrollArea::vertical().id_salt("stimmen").auto_shrink([false, false]).show(ui, |ui| {
            self.own(ui, shell, s);
            self.table(ui, shell, s, out);
            self.try_out(ui, shell);
        });
    }

    fn own(&mut self, ui: &mut Ui, shell: &mut Shell, s: &Session) {
        widgets::section(ui, "Sprach-Chat");
        let inside = shell.audio.voice_joined();
        if let Some(e) = effect(&pnp_core::voice_effect_for(&s.state, s.me())) {
            ui.label(RichText::new(format!("Auf deiner Stimme liegt ein Zauber: {}", e.name)).font(bold(14.0)).color(theme::EMBER));
        }
        ui.horizontal_wrapped(|ui| {
            let join = btn(if inside { "Verlassen" } else { "Beitreten" }).icon("microphone").small().primary();
            if join.show(ui, &mut shell.art).clicked() {
                shell.voice.wish = Some(!inside);
                shell.voice.changed();
            }
            if inside {
                if btn("Stumm").small().on(shell.voice.muted).show(ui, &mut shell.art).clicked() {
                    shell.voice.muted = !shell.voice.muted;
                    shell.voice.changed();
                }
                if btn("Taub").small().on(shell.voice.deaf).tip("Niemanden hören").show(ui, &mut shell.art).clicked() {
                    shell.voice.deaf = !shell.voice.deaf;
                }
            }
            if btn("Geräte …").icon("cog").small().ghost().show(ui, &mut shell.art).clicked() {
                shell.settings_open = true;
            }
        });
        let mut changed = widgets::segmented(ui, &mut shell.prefs.sound.talk, &[(Talk::Key, "Sprechtaste"), (Talk::Voice, "Offenes Mikro")]);
        if shell.prefs.sound.talk == Talk::Key {
            widgets::hint(ui, format!("{} gedrückt halten, um zu sprechen.", key_name(&shell.prefs.sound.key)));
        } else {
            changed |= widgets::slider(ui, &mut shell.prefs.sound.gate, 1..=60, "Schwelle");
        }
        if inside {
            let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), 18.0), Sense::hover());
            let text = if shell.audio.muted() { "nicht auf Sendung" } else { "auf Sendung" };
            widgets::bar(ui, egui::Id::unique("eigener-pegel"), r, (shell.audio.mic_level() * 6.0).sqrt().min(1.0), text);
            if shell.prefs.sound.talk == Talk::Voice {
                let x = r.left() + r.width() * (shell.prefs.sound.gate as f32 / 1000.0 * 6.0).sqrt().min(1.0);
                ui.painter().vline(x, r.y_range(), egui::Stroke::new(2.0, theme::BRASS_HI));
            }
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(60));
        }
        widgets::hint(ui, HEADPHONES);
        if changed {
            shell.save_prefs();
        }
    }

    fn table(&mut self, ui: &mut Ui, shell: &mut Shell, s: &Session, out: &mut Vec<Value>) {
        let state = &s.state;
        let gm = s.is_gm();
        ui.add_space(8.0);
        widgets::section(ui, "Am Tisch");
        if gm {
            widgets::label(ui, "Verhexen mit");
            filters(ui, "zauber", &mut self.spell);
            let labels = DURATIONS.map(|d| (d.0, d.1));
            let mut secs = labels[self.secs].0;
            if widgets::segmented(ui, &mut secs, &labels) {
                self.secs = labels.iter().position(|d| d.0 == secs).unwrap_or(0);
            }
            widgets::hint(ui, VOICE_FX[self.spell].desc);
        }
        let mut people: Vec<&str> = vec!["gm"];
        people.extend(state.players.values().filter(|p| p.online && p.id != "gm").map(|p| p.id.as_str()));
        let spell = |pid: &str| json!({ "type": "voice.fx", "id": pid, "effect": VOICE_FX[self.spell].id, "secs": DURATIONS[self.secs].0 });
        let lift = |pid: &str| json!({ "type": "voice.fx", "id": pid, "effect": "" });
        let mut changed = false;
        for pid in &people {
            let mine = *pid == s.me();
            let talks = shell.voice.talking.contains(*pid);
            let color = if talks { theme::MOSS } else { theme::BRASS };
            widgets::card(ui, ("stimme", *pid), color, talks, |ui| {
                ui.horizontal(|ui| {
                    head(ui, &mut shell.art, &shell.voice, state, pid, 46.0);
                    ui.vertical(|ui| {
                        let name = face(state, pid).0;
                        let name = if mine { format!("{name} (du)") } else { name };
                        ui.label(RichText::new(name).font(bold(15.0)).color(theme::INK));
                        let (status, tone): (&str, Color32) = match state.vc.get(*pid) {
                            Some(v) if v.muted => ("stumm", theme::INK_2),
                            Some(_) if talks => ("spricht", theme::MOSS),
                            Some(_) => ("im Sprach-Chat", theme::INK_2),
                            None => ("nicht im Sprach-Chat", theme::INK_2),
                        };
                        ui.label(RichText::new(status).font(body(12.5)).color(tone));
                        let fx = pnp_core::voice_effect_for(state, pid);
                        if let Some(e) = effect(&fx) {
                            let rest = left(state, pid).filter(|_| gm).map(|t| format!(" · noch {t}")).unwrap_or_default();
                            ui.label(RichText::new(format!("{}{rest}", e.name)).font(bold(12.5)).color(theme::EMBER));
                            if gm && !rest.is_empty() {
                                ui.ctx().request_repaint_after(std::time::Duration::from_secs(1));
                            }
                        }
                    });
                });
                if !mine {
                    let mut p = shell.prefs.sound.peers.get(*pid).cloned().unwrap_or_default();
                    let mut touched = widgets::slider(ui, &mut p.volume, 0..=200, "Lautstärke");
                    if btn("Für mich stumm").small().on(p.muted).show(ui, &mut shell.art).clicked() {
                        p.muted = !p.muted;
                        touched = true;
                    }
                    if touched {
                        shell.prefs.sound.peers.insert(pid.to_string(), p);
                        changed = true;
                    }
                }
                if gm {
                    ui.horizontal_wrapped(|ui| {
                        if btn("Verhexen").icon("gi:witch-face").small().show(ui, &mut shell.art).clicked() {
                            out.push(spell(pid));
                        }
                        if state.voice_fx.get(*pid).is_some() && btn("Aufheben").small().ghost().show(ui, &mut shell.art).clicked() {
                            out.push(lift(pid));
                        }
                    });
                }
            });
        }
        if changed {
            shell.save_prefs();
        }
        if people.len() == 1 {
            widgets::hint(ui, "Noch sitzt niemand sonst am Tisch.");
        } else if gm {
            ui.horizontal_wrapped(|ui| {
                if btn("Alle Spieler verhexen").small().show(ui, &mut shell.art).clicked() {
                    out.extend(people.iter().skip(1).map(|p| spell(p)));
                }
                if !state.voice_fx.is_empty() && btn("Alle entzaubern").small().ghost().show(ui, &mut shell.art).clicked() {
                    out.extend(state.voice_fx.keys().map(|p| lift(p)));
                }
            });
        }
    }

    fn try_out(&mut self, ui: &mut Ui, shell: &mut Shell) {
        ui.add_space(8.0);
        widgets::section(ui, "Probehören");
        filters(ui, "probe", &mut self.test);
        let fx = VOICE_FX[self.test].id;
        let held = btn(if shell.voice.previewing() { "Sprich … loslassen zum Anhören" } else { "Halten und etwas sagen" })
            .icon("microphone")
            .small()
            .on(shell.voice.previewing())
            .show(ui, &mut shell.art)
            .is_pointer_button_down_on();
        shell.voice.preview(&shell.audio, fx, held);
        if held {
            widgets::keep_moving(ui.ctx());
        }
        if fx == "silence" {
            widgets::hint(ui, "„Stille“ ist genau das: Man hört nichts.");
        } else {
            widgets::hint(ui, "Nur du hörst die Probe.");
        }
    }
}

fn filters(ui: &mut Ui, id: &str, chosen: &mut usize) {
    widgets::combo(ui, id, ui.available_width(), VOICE_FX[*chosen].name, |ui| {
        for (i, e) in VOICE_FX.iter().enumerate() {
            if ui.selectable_label(*chosen == i, e.name).clicked() {
                *chosen = i;
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stimmzauber_der_regeln_gibt_es_als_filter() {
        assert_eq!(pnp_rules::VOICES.len(), VOICE_FX.len());
        for (id, name) in pnp_rules::VOICES {
            assert_eq!(effect(id).map(|e| e.name), Some(name));
        }
    }
}
