//! Ausgänge auf der Karte: Marken mit Ziel und ihre Einträge im Rechtsklick-Menü.
use super::{cell_of, MapView, Request, View};
use crate::art::Art;
use crate::theme;
use egui::{vec2, Color32, Painter, Rect, Stroke, Ui, Vec2};
use pnp_core::state::Token;
use pnp_core::world::Exit;
use pnp_core::Campaign;
use serde_json::{json, Value};

/// Name der Zielkarte, soweit der Betrachter ihn kennen darf.
pub fn target_name(state: &Campaign, to: &str) -> Option<String> {
    let known = state.scenes.get(to).map(|s| s.name.clone()).or_else(|| state.world.places.get(to).map(|p| p.name.clone()));
    known.filter(|n| !n.is_empty())
}

/// „Oststraße » Wald“, je nachdem, was bekannt ist.
pub fn way_label(state: &Campaign, e: &Exit) -> String {
    match (e.name.is_empty(), target_name(state, &e.to)) {
        (false, Some(t)) => format!("{} » {t}", e.name),
        (false, None) => e.name.clone(),
        (true, Some(t)) => format!("Nach {t}"),
        (true, None) => "Weg ins Unbekannte".into(),
    }
}

fn entry(ui: &mut Ui, text: impl Into<String>) -> bool {
    let hit = ui.button(text.into()).clicked();
    if hit {
        ui.close();
    }
    hit
}

/// Weg unter dem Mauszeiger.
fn exit_at<'a>(v: &'a View, w: Vec2) -> Option<&'a Exit> {
    let d = |e: &Exit| (e.x as f32 - w.x).hypot(e.y as f32 - w.y);
    v.state.world.exits_of(&v.scene.id).filter(|e| d(e) < 0.8).min_by(|a, b| d(a).total_cmp(&d(b)))
}

/// Einträge zu Wegen an der Stelle `w`; `tokens` = angeklickte Figuren.
pub(super) fn menu(ui: &mut Ui, v: &View, w: Vec2, tokens: &[&Token], requests: &mut Vec<Request>, out: &mut Vec<Value>) {
    let sc = v.scene;
    let ids: Vec<&str> = tokens.iter().filter(|t| t.layer != "prop").map(|t| t.id.as_str()).collect();
    if let Some(e) = exit_at(v, w) {
        ui.separator();
        ui.label(egui::RichText::new(way_label(v.state, e)).font(theme::head(15.0)).color(theme::BRASS));
        if v.gm {
            if !e.to.is_empty() {
                if entry(ui, "Gruppe hindurchführen") {
                    out.push(json!({ "type": "exit.use", "exit": e.id }));
                }
                if !ids.is_empty() && entry(ui, "Auswahl hindurchschicken") {
                    out.push(json!({ "type": "exit.use", "exit": e.id, "tokens": ids }));
                }
                if entry(ui, "Zielkarte ansehen") {
                    requests.push(Request::Look(e.to.clone()));
                }
            }
            if entry(ui, "Weg bearbeiten …") {
                requests.push(Request::Way { scene: sc.id.clone(), id: e.id.clone(), x: e.x, y: e.y });
            }
            if entry(ui, "Weg entfernen") {
                out.push(json!({ "type": "del", "path": ["world", "exits", e.id] }));
            }
        } else if e.open && entry(ui, "Hier hindurchgehen") {
            out.push(json!({ "type": "exit.use", "exit": e.id }));
        }
        return;
    }
    if !v.gm {
        return;
    }
    let ways: Vec<&Exit> = v.state.world.exits_of(&sc.id).filter(|e| !e.to.is_empty()).collect();
    if !ids.is_empty() {
        if !ways.is_empty() {
            ui.menu_button("Durch einen Weg schicken", |ui| {
                for e in ways.iter().take(40) {
                    if entry(ui, way_label(v.state, e)) {
                        out.push(json!({ "type": "exit.use", "exit": e.id, "tokens": ids }));
                    }
                }
            });
        }
    } else if tokens.is_empty() && entry(ui, "Weg von hier anlegen …") {
        let (x, y) = cell_of(w);
        requests.push(Request::Way { scene: sc.id.clone(), id: String::new(), x: f64::from(x) + 0.5, y: f64::from(y) + 0.5 });
    }
}

impl MapView {
    /// Marken der Ausgänge; Spieler bekommen nur die sichtbaren.
    pub(super) fn draw_exits(&self, p: &Painter, rect: Rect, art: &mut Art, v: &View) {
        let s = self.cam.s;
        let kit = crate::design::kit(p.ctx());
        for e in v.state.world.exits_of(&v.scene.id) {
            let c = self.to_screen(rect, vec2(e.x as f32, e.y as f32));
            if !rect.expand(s * 2.0).contains(c) {
                continue;
            }
            let fade = if e.hidden { 0.55 } else { 1.0 };
            let tint = if e.to.is_empty() { theme::INK_2 } else { theme::BRASS_HI }.gamma_multiply(fade);
            kit.shine(p, c, Vec2::splat(s * 0.9), Color32::from_rgb(255, 200, 110), 0.28 * fade);
            p.circle(c, s * 0.42, Color32::from_black_alpha((170.0 * fade) as u8), Stroke::new((s * 0.06).max(1.5), tint));
            art.paint(p, "exit-door", Rect::from_center_size(c, Vec2::splat(s * 0.54)), tint);
            if s >= 16.0 {
                let text = way_label(v.state, e);
                let font = theme::bold((s * 0.24).clamp(11.0, 16.0));
                let galley = p.layout_no_wrap(text, font, theme::INK.gamma_multiply(fade));
                // am unteren Kartenrand steht die Schrift über der Marke
                let below = if e.y as f32 > v.scene.h as f32 - 1.5 { -s * 0.48 - galley.size().y } else { s * 0.48 };
                let at = c + vec2(-galley.size().x / 2.0, below);
                p.rect_filled(Rect::from_min_size(at, galley.size()).expand2(vec2(5.0, 1.0)), 3, Color32::from_black_alpha((190.0 * fade) as u8));
                p.galley(at, galley, theme::INK);
            }
        }
    }
}
