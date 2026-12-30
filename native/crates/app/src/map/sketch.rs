//! Zeichnen direkt auf der Karte: Stift, Formen, Radierer (Aktionen `draw.add`, `draw.del`).
use super::{Drag, DragKind, MapView, View};
use crate::art::Art;
use crate::design::{self as widgets, btn};
use crate::theme;
use egui::{vec2, Color32, Painter, Rect, Stroke, Ui, Vec2};
use pnp_core::state::Draw;
use serde_json::{json, Value};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Pen {
    Free,
    Line,
    Rect,
    Circle,
    Erase,
}

pub struct PenOptions {
    pub pen: Pen,
    pub color: String,
    /// wie `Draw.width`: 64 = ein Feld
    pub width: u32,
    pub fill: bool,
}

impl Default for PenOptions {
    fn default() -> Self {
        PenOptions { pen: Pen::Free, color: "#f2c14e".into(), width: 6, fill: false }
    }
}

pub const COLORS: [&str; 10] = ["#f4ead2", "#f2c14e", "#e0664d", "#b0413e", "#8cc084", "#2f7d4f", "#5b9bd5", "#8a63c9", "#7a5230", "#141414"];

/// Höchstens so viele Punkte je Strich (pnp-core erlaubt 4000 Zahlen).
const MAX_POINTS: usize = 1500;

fn segment_distance(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let ab = b - a;
    let t = if ab.length_sq() > 0.0 { ((p - a).dot(ab) / ab.length_sq()).clamp(0.0, 1.0) } else { 0.0 };
    (p - a - ab * t).length()
}

/// Abstand (in Feldern) eines Punktes zu einer Zeichnung.
pub fn distance_to(d: &Draw, p: Vec2) -> f32 {
    let pts: Vec<Vec2> = d.pts.as_chunks::<2>().0.iter().map(|c| vec2(c[0] as f32, c[1] as f32)).collect();
    let Some(&a) = pts.first() else { return f32::INFINITY };
    let half = d.width.max(1.0) as f32 / 128.0;
    let near = match (d.kind.as_str(), pts.get(1)) {
        ("text", _) => (p - a).length() - (d.width as f32 * 0.09).max(0.3),
        ("rect", Some(&b)) => {
            let corners = [a, vec2(b.x, a.y), b, vec2(a.x, b.y)];
            let edge = (0..4).map(|i| segment_distance(p, corners[i], corners[(i + 1) % 4])).fold(f32::INFINITY, f32::min);
            let inside = Rect::from_two_pos(a.to_pos2(), b.to_pos2()).contains(p.to_pos2());
            if inside && filled(d) { 0.0 } else { edge - half }
        }
        ("circle", Some(&b)) => {
            let out = (p - a).length() - (b - a).length();
            if out < 0.0 && filled(d) { 0.0 } else { out.abs() - half }
        }
        _ => pts.windows(2).map(|w| segment_distance(p, w[0], w[1])).fold((p - a).length(), f32::min) - half,
    };
    near.max(0.0)
}

pub fn filled(d: &Draw) -> bool {
    d.fill.as_bool() == Some(true) || d.fill.as_str().is_some_and(|s| !s.is_empty())
}

impl MapView {
    /// Die oberste Zeichnung an der Stelle `w`, die der Handelnde löschen darf.
    pub(super) fn drawing_at(&self, v: &View, w: Vec2) -> Option<String> {
        let reach = 8.0 / self.cam.s;
        v.scene.draws.values().rev().filter(|d| v.gm || d.by == v.me).find(|d| distance_to(d, w) <= reach).map(|d| d.id.clone())
    }

    pub(super) fn sketch_press(&mut self, v: &View, w: Vec2, out: &mut Vec<Value>) -> DragKind {
        if self.opts.pen.pen == Pen::Erase {
            let mut gone = std::collections::BTreeSet::new();
            self.erase(v, w, &mut gone, out);
            DragKind::Erase { gone }
        } else {
            DragKind::Sketch { pts: vec![w] }
        }
    }

    pub(super) fn erase(&self, v: &View, w: Vec2, gone: &mut std::collections::BTreeSet<String>, out: &mut Vec<Value>) {
        if let Some(id) = self.drawing_at(v, w) {
            if gone.insert(id.clone()) {
                out.push(json!({ "type": "draw.del", "scene": v.scene.id, "id": id }));
            }
        }
    }

    pub(super) fn sketch_move(pen: Pen, pts: &mut Vec<Vec2>, w: Vec2) {
        if pen == Pen::Free {
            if pts.len() < MAX_POINTS && pts.last().is_none_or(|l| (w - *l).length() > 0.08) {
                pts.push(w);
            }
        } else {
            pts.truncate(1);
            pts.push(w);
        }
    }

    pub(super) fn sketch_release(&self, v: &View, mut pts: Vec<Vec2>, out: &mut Vec<Value>) {
        let o = &self.opts.pen;
        let kind = match o.pen {
            Pen::Free => "free",
            Pen::Line => "line",
            Pen::Rect => "rect",
            Pen::Circle => "circle",
            Pen::Erase => return,
        };
        if o.pen == Pen::Free && pts.len() == 1 {
            // ein einzelner Punkt
            pts.push(pts[0] + vec2(0.02, 0.0));
        }
        if pts.len() < 2 {
            return;
        }
        let flat: Vec<f32> = pts.iter().flat_map(|p| [p.x.clamp(-4.0, 84.0), p.y.clamp(-4.0, 84.0)]).collect();
        let fill = o.fill && matches!(o.pen, Pen::Rect | Pen::Circle);
        out.push(json!({ "type": "draw.add", "scene": v.scene.id, "draw": { "kind": kind, "pts": flat, "color": o.color, "width": o.width, "fill": fill } }));
    }

    /// Der Strich, der gerade entsteht.
    pub(super) fn draw_sketch(&self, p: &Painter, rect: Rect) {
        let Some(Drag { kind: DragKind::Sketch { pts }, .. }) = &self.drag else { return };
        let o = &self.opts.pen;
        let color = theme::hex(&o.color);
        let stroke = Stroke::new((o.width as f32 / 64.0 * self.cam.s).max(1.0), color);
        let pts: Vec<egui::Pos2> = pts.iter().map(|&w| self.to_screen(rect, w)).collect();
        let fill = if o.fill { color.gamma_multiply(0.4) } else { Color32::TRANSPARENT };
        match (o.pen, pts.as_slice()) {
            (Pen::Rect, [a, b]) => {
                p.rect(Rect::from_two_pos(*a, *b), 0, fill, stroke, egui::StrokeKind::Middle);
            }
            (Pen::Circle, [a, b]) => {
                p.circle(*a, a.distance(*b), fill, stroke);
            }
            _ => {
                p.add(egui::Shape::line(pts.clone(), stroke));
            }
        }
    }
}

/// Leiste neben den Werkzeugen.
pub fn pen_options(ui: &mut Ui, art: &mut Art, o: &mut PenOptions, scene: &pnp_core::Scene, me: &str, gm: bool, out: &mut Vec<Value>) {
    widgets::label(ui, "Stift");
    widgets::segmented(ui, &mut o.pen, &[(Pen::Free, "Frei"), (Pen::Line, "Linie"), (Pen::Rect, "Kasten")]);
    widgets::segmented(ui, &mut o.pen, &[(Pen::Circle, "Kreis"), (Pen::Erase, "Radierer")]);
    if o.pen != Pen::Erase {
        widgets::label(ui, "Farbe");
        widgets::swatches(ui, &mut o.color, &COLORS);
        widgets::slider(ui, &mut o.width, 2..=40, "Dicke");
        if matches!(o.pen, Pen::Rect | Pen::Circle) {
            widgets::toggle(ui, &mut o.fill, "Ausgefüllt");
        }
    }
    let mine: Vec<&Draw> = scene.draws.values().filter(|d| gm || d.by == me).collect();
    if let Some(last) = mine.last() {
        ui.horizontal(|ui| {
            if btn("Letztes zurück").small().show(ui, art).clicked() {
                out.push(json!({ "type": "draw.del", "scene": scene.id, "id": last.id }));
            }
            if btn(if gm { "Alles weg" } else { "Meine weg" }).small().danger().show(ui, art).clicked() {
                out.extend(mine.iter().map(|d| json!({ "type": "draw.del", "scene": scene.id, "id": d.id })));
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn radierer_trifft_linien_und_flaechen() {
        let mut d = Draw { kind: "free".into(), pts: vec![0.0, 0.0, 4.0, 0.0], width: 6.0, ..Draw::default() };
        assert_eq!(distance_to(&d, vec2(2.0, 0.0)), 0.0);
        assert!(distance_to(&d, vec2(2.0, 1.0)) > 0.9);
        d.kind = "rect".into();
        d.pts = vec![0.0, 0.0, 4.0, 4.0];
        assert!(distance_to(&d, vec2(2.0, 2.0)) > 1.0);
        d.fill = true.into();
        assert_eq!(distance_to(&d, vec2(2.0, 2.0)), 0.0);
        d.kind = "circle".into();
        d.fill = false.into();
        d.pts = vec![5.0, 5.0, 7.0, 5.0];
        assert_eq!(distance_to(&d, vec2(3.0, 5.0)), 0.0);
        assert!(distance_to(&d, vec2(5.0, 5.0)) > 1.5);
    }
}
