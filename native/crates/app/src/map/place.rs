//! „Hinlegen“: die Sache hängt am Mauszeiger, ein Klick legt sie ab, Esc oder Rechtsklick bricht ab.
use super::{cell_of, MapView, View};
use crate::art::Art;
use crate::theme::{self, bold};
use egui::{pos2, vec2, Color32, CursorIcon, LayerId, Order, Rect, Stroke, StrokeKind, Ui, Vec2};
use pnp_core::state::Token;
use serde_json::{json, Value};

#[derive(Debug, Clone, PartialEq)]
pub enum Put {
    /// aus dem Gepäck der Figur
    Drop { char: String, item: String, qty: f64 },
    /// neu aus Pool oder Vorrat
    Grant { item: Value },
    Loot { count: u32, max: String },
    /// eigene Zeichnung; `size` in Feldern
    Sketch { art: String, size: f64, name: String },
    /// schon Hingelegtes verschieben
    Move { id: String },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Placing {
    pub what: Put,
    pub name: String,
    pub art: String,
}

/// Weiter reicht keine Figur (wie in pnp-core).
const REACH: f64 = 1.6;

impl Placing {
    pub fn set_qty(&mut self, n: u32) {
        match &mut self.what {
            Put::Drop { qty, .. } => *qty = f64::from(n),
            Put::Grant { item } => item["qty"] = n.into(),
            _ => {}
        }
    }

    /// Wohin es bei einem Klick auf `w` käme: Feldmitte, Zeichnungen genau an den Zeiger.
    fn spot(&self, v: &View, w: Vec2) -> (f64, f64) {
        if matches!(self.what, Put::Sketch { .. }) {
            return (f64::from(w.x).clamp(0.5, v.scene.w as f64 - 0.5), f64::from(w.y).clamp(0.5, v.scene.h as f64 - 0.5));
        }
        let (x, y) = cell_of(w);
        (f64::from(x) + 0.5, f64::from(y) + 0.5)
    }

    /// Die Figur, die (bei Mitspielern) hinlangt; None = nicht erreichbar.
    fn hand(&self, v: &View, rows: &pnp_core::Scene, x: f64, y: f64) -> Option<String> {
        let reaches = |t: &Token, x: f64, y: f64| (t.x - x).hypot(t.y - y) <= REACH + (t.size.max(1.0) - 1.0) / 2.0 && pnp_core::vision::can_walk(rows, (t.x, t.y), (x, y));
        match &self.what {
            Put::Drop { char, .. } => v.scene.tokens.values().any(|t| t.char == *char && reaches(t, x, y)).then(|| char.clone()),
            Put::Move { id } => {
                let bag = v.scene.tokens.get(id)?;
                v.scene.tokens.values().find(|t| v.owns(t) && reaches(t, bag.x, bag.y) && reaches(t, x, y)).map(|t| t.char.clone())
            }
            _ => Some(String::new()),
        }
    }

    pub fn valid(&self, v: &View, w: Vec2) -> bool {
        if w.x < 0.0 || w.y < 0.0 || w.x >= v.scene.w as f32 || w.y >= v.scene.h as f32 {
            return false;
        }
        let (x, y) = self.spot(v, w);
        v.gm || matches!(self.what, Put::Sketch { .. }) || self.hand(v, v.scene, x, y).is_some()
    }

    /// Die Aktion für diese Stelle; None = dort geht es nicht.
    pub fn action(&self, v: &View, w: Vec2) -> Option<Value> {
        if !self.valid(v, w) {
            return None;
        }
        let scene = &v.scene.id;
        let (x, y) = self.spot(v, w);
        Some(match &self.what {
            Put::Drop { char, item, qty } => json!({ "type": "item.drop", "scene": scene, "char": char, "item": item, "qty": qty, "x": x, "y": y }),
            Put::Grant { item } => json!({ "type": "item.grant", "item": item, "scene": scene, "x": x, "y": y }),
            Put::Loot { count, max } => json!({ "type": "pool.loot", "count": count, "max": max, "scene": scene, "x": x, "y": y }),
            Put::Sketch { art, size, name } => json!({ "type": "sketch.place", "scene": scene, "art": art, "x": x, "y": y, "size": size, "name": name }),
            Put::Move { id } => {
                let char = if v.gm { String::new() } else { self.hand(v, v.scene, x, y)? };
                json!({ "type": "item.move", "scene": scene, "id": id, "x": x, "y": y, "char": char })
            }
        })
    }
}

impl MapView {
    /// Ist diese Stelle gerade im Bild?
    pub fn shows(&self, x: f64, y: f64) -> bool {
        self.last_rect.shrink(30.0).contains(self.to_screen(self.last_rect, vec2(x as f32, y as f32)))
    }

    /// Vorschau am Mauszeiger, dazu die Felder, die eine Figur erreicht.
    pub(super) fn draw_place(&self, ui: &mut Ui, rect: Rect, art: &mut Art, v: &View) {
        let Some(pl) = &self.placing else { return };
        let cell = self.cam.s;
        let p = ui.painter_at(rect);
        if !v.gm {
            if let Put::Drop { .. } | Put::Move { .. } = pl.what {
                for y in 0..v.scene.h as i32 {
                    for x in 0..v.scene.w as i32 {
                        let w = vec2(x as f32 + 0.5, y as f32 + 0.5);
                        if pl.valid(v, w) {
                            let r = Rect::from_center_size(self.to_screen(rect, w), Vec2::splat(cell - 3.0));
                            p.rect_filled(r, 4, Color32::from_rgba_unmultiplied(230, 190, 90, 40));
                            p.rect_stroke(r, 4, Stroke::new(1.0, theme::BRASS_HI.gamma_multiply(0.7)), StrokeKind::Inside);
                        }
                    }
                }
            }
        }
        let side = match pl.what {
            Put::Sketch { size, .. } => size as f32 * cell,
            _ => (cell * 0.75).max(30.0),
        };
        let picture = if pl.art.is_empty() || pl.art.starts_with("url:") { "gi:knapsack" } else { pl.art.as_str() };
        let tint = |art: &str| if art.starts_with("up:") { Color32::WHITE } else { theme::BRASS_HI };
        let Some(w) = self.hover else {
            // außerhalb der Karte bleibt sie klein am Zeiger
            if let Some(at) = ui.input(|i| i.pointer.latest_pos()) {
                let p = ui.ctx().layer_painter(LayerId::new(Order::Tooltip, egui::Id::unique("am-zeiger")));
                art.paint(&p, picture, Rect::from_min_size(at + vec2(14.0, 10.0), Vec2::splat(30.0)), tint(picture));
            }
            return;
        };
        let ok = pl.valid(v, w);
        let (x, y) = pl.spot(v, w);
        let c = self.to_screen(rect, vec2(x as f32, y as f32));
        let ring = if ok { theme::MOSS } else { theme::EMBER };
        p.circle_filled(c, side * 0.62, Color32::from_black_alpha(130));
        p.circle_stroke(c, side * 0.62, Stroke::new(3.0, ring));
        art.paint(&p, picture, Rect::from_center_size(c, Vec2::splat(side)), tint(picture).gamma_multiply(if ok { 0.95 } else { 0.5 }));
        let text = if ok { pl.name.clone() } else { "zu weit weg".to_string() };
        let g = p.layout_no_wrap(text, bold(14.0), Color32::WHITE);
        let back = Rect::from_center_size(pos2(c.x, c.y + side * 0.62 + 14.0), g.size() + vec2(14.0, 6.0));
        p.rect_filled(back, 8, Color32::from_rgba_unmultiplied(10, 14, 16, 220));
        p.galley_with_override_text_color(back.center() - g.size() / 2.0, g, Color32::WHITE);
        ui.ctx().set_cursor_icon(if ok { CursorIcon::Crosshair } else { CursorIcon::NotAllowed });
    }
}
