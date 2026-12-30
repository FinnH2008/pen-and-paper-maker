//! Spielersicht für die Spielleitung: genau das, was eine Person sieht. Alles hier kommt aus `view_for`,
//! der gefilterten Sicht, die auch übers Netz ginge – nie aus dem Spielstand der Leitung. Nur zum Anschauen.
use super::Shell;
use crate::design::{self as widgets, btn};
use crate::map::{MapView, Tool, View};
use crate::session::Session;
use crate::theme::{self, body, bold};
use egui::{vec2, Ui};
use pnp_core::{view_for, Campaign};

/// „Jemand ohne Figur“: keine echte Kennung, damit nichts als „eigenes“ gilt (auch keine Einträge ohne Absender).
const NOBODY: &str = "-";

#[derive(Default)]
pub struct Spielersicht {
    /// Spieler-id; leer = jemand ohne eigene Figur
    pub pid: String,
    map: Option<MapView>,
    seen: Campaign,
    /// (Änderungsstand, Spieler), für die `seen` berechnet ist
    built: Option<(u64, String)>,
}

impl Spielersicht {
    /// Die gefilterte Sicht, nur bei Änderungen neu gerechnet.
    pub fn refresh(&mut self, s: &Session) -> &Campaign {
        if !self.pid.is_empty() && !s.state.players.contains_key(&self.pid) {
            self.pid.clear();
        }
        let key = (s.rev, self.pid.clone());
        if self.built.as_ref() != Some(&key) {
            self.seen = view_for(&s.state, if self.pid.is_empty() { NOBODY } else { &self.pid });
            self.built = Some(key);
        }
        &self.seen
    }

    /// Ganze Karte neu einpassen (Fenster gewechselt oder neu geöffnet).
    pub fn fit(&mut self) {
        if let Some(m) = &mut self.map {
            m.fit();
        }
    }

    /// Effekte nur dort, wo die Person auch eine Figur sieht.
    pub fn effect(&mut self, kind: &pnp_core::EventKind) {
        let Some(map) = &mut self.map else { return };
        let mut kind = kind.clone();
        if let pnp_core::EventKind::Fx { scene, hits, .. } = &mut kind {
            let seen = self.seen.scenes.get(scene);
            hits.retain(|h| seen.is_some_and(|s| s.tokens.values().any(|t| (t.x - h.x).abs() < 0.5 && (t.y - h.y).abs() < 0.5)));
        }
        map.effect(&kind, 0.0);
    }

    pub fn ui(&mut self, ui: &mut Ui, shell: &mut Shell, s: &Session) {
        self.refresh(s);
        let name = |pid: &str| s.state.players.get(pid).map_or_else(|| "Neu am Tisch (ohne Figur)".to_string(), |p| p.name.clone());
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("So sieht es:").font(body(14.5)).color(theme::INK_2));
            widgets::combo(ui, "sicht-von", 210.0, &name(&self.pid), |ui| {
                for pid in std::iter::once("").chain(s.state.players.keys().map(String::as_str).filter(|p| *p != "gm")) {
                    if ui.selectable_label(self.pid == pid, name(pid)).clicked() {
                        self.pid = pid.to_string();
                    }
                }
            });
            if btn("").icon("expand").ghost().small().tip("Ganze Karte zeigen").show(ui, &mut shell.art).clicked() {
                self.fit();
            }
        });
        self.refresh(s);
        let map = self.map.get_or_insert_with(|| {
            let mut m = MapView::new(ui.ctx());
            m.opts.tool = Tool::Pan;
            m
        });
        // unten: was die Person außer der Karte gerade lesen kann
        let mut lines: Vec<&pnp_core::LogEntry> = self.seen.log.values().collect();
        lines.sort_by_key(|e| e.n);
        let tail = lines.len().saturating_sub(4);
        let card = self.seen.story.card.as_ref();
        let footer = 96.0 + if card.is_some() { 24.0 } else { 0.0 };
        let size = vec2(ui.available_width(), (ui.available_height() - footer).max(160.0));
        ui.allocate_ui(size, |ui| {
            ui.set_min_size(size);
            match self.seen.scenes.get(&self.seen.scene) {
                Some(scene) => {
                    let me = if self.pid.is_empty() { NOBODY } else { &self.pid };
                    let view = View { state: &self.seen, scene, me, gm: false };
                    // Aktionen aus der Vorschau werden verworfen: sie ist nur zum Ansehen
                    let mut ignored = Vec::new();
                    map.opts.tool = Tool::Pan;
                    map.selection.clear();
                    map.show(ui, &mut shell.art, &view, &mut ignored);
                }
                None => {
                    ui.centered_and_justified(|ui| widgets::hint(ui, "Noch ist keine Szene gezeigt."));
                }
            }
        });
        if let Some(card) = card {
            ui.label(egui::RichText::new(format!("Story-Karte: {}", card.title)).font(bold(14.5)).color(theme::BRASS_HI));
        }
        egui::ScrollArea::vertical().id_salt("sicht-protokoll").max_height(footer - 30.0).auto_shrink(false).stick_to_bottom(true).show(ui, |ui| {
            for e in &lines[tail..] {
                let value = e.roll.as_ref().map(|r| format!(" = {}", super::chat::num(r.total))).unwrap_or_default();
                let who = if e.name.is_empty() { String::new() } else { format!("{}: ", e.name) };
                ui.add(egui::Label::new(egui::RichText::new(format!("{who}{}{value}", e.text)).font(body(13.5)).color(theme::INK_2)).wrap());
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spielersicht_verraet_keine_geheimnisse() {
        let mut c = pnp_core::data::demo_campaign();
        let id = c.scene.clone();
        c.scenes.get_mut(&id).unwrap().tokens.values_mut().next().unwrap().hidden = true;
        let tokens = c.scenes[&id].tokens.len();
        let wake: pnp_net::Wake = std::sync::Arc::new(|| {});
        let mut s = Session::host(c, "", None, pnp_net::Mode::Loopback, wake).unwrap();
        s.dispatch(serde_json::json!({ "type": "roll", "formula": "1d20", "hidden": true }));
        let mut sight = Spielersicht::default();
        let seen = sight.refresh(&s);
        assert!(seen.view && seen.notes.is_empty() && seen.scenes.len() == 1);
        assert_eq!(seen.scenes[&id].tokens.len(), tokens - 1);
        assert!(seen.chars.values().all(|c| c.gm.is_empty()) && seen.log.values().all(|e| !e.hidden));
        s.stop();
    }
}
