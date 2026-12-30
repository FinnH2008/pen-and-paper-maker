//! Reiter „Zeichnen“: eigene Zeichenfläche; das Ergebnis (oder ein geladenes Bild) kommt als Gegenstand auf die Karte.
use super::bild::{Bild, Outcome};
use super::Shell;
use crate::design::{self as widgets, btn};
use crate::imaging;
use crate::map::sketch::COLORS;
use crate::session::Session;
use crate::theme;
use egui::{vec2, Color32, Rect, Sense, TextureHandle, TextureOptions, Ui};
use image::RgbaImage;
use serde_json::{json, Value};
use tiny_skia::{FillRule, LineCap, LineJoin, Paint, PathBuilder, Pixmap, Stroke, Transform};

/// Kantenlänge der Zeichenfläche.
const SIZE: u32 = 512;
const UNDO: usize = 25;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tool {
    #[default]
    Pen,
    Line,
    Rect,
    Ellipse,
    Fill,
    Eraser,
}

/// Die Zeichenfläche ohne Oberfläche.
pub struct Canvas {
    pub pixels: Pixmap,
    undo: Vec<Pixmap>,
}

impl Default for Canvas {
    fn default() -> Self {
        Canvas { pixels: Pixmap::new(SIZE, SIZE).expect("Zeichenfläche"), undo: Vec::new() }
    }
}

fn paint(color: Color32, erase: bool) -> Paint<'static> {
    let mut p = Paint::default();
    p.set_color_rgba8(color.r(), color.g(), color.b(), 255);
    p.anti_alias = true;
    if erase {
        p.blend_mode = tiny_skia::BlendMode::Clear;
    }
    p
}

impl Canvas {
    /// Stand merken, bevor etwas Neues beginnt.
    pub fn remember(&mut self) {
        self.undo.push(self.pixels.clone());
        if self.undo.len() > UNDO {
            self.undo.remove(0);
        }
    }

    pub fn undo(&mut self) -> bool {
        match self.undo.pop() {
            Some(p) => {
                self.pixels = p;
                true
            }
            None => false,
        }
    }

    pub fn clear(&mut self) {
        self.remember();
        self.pixels.fill(tiny_skia::Color::TRANSPARENT);
    }

    fn stroke(&mut self, path: Option<tiny_skia::Path>, width: f32, color: Color32, erase: bool) {
        let Some(path) = path else { return };
        let stroke = Stroke { width, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Stroke::default() };
        self.pixels.stroke_path(&path, &paint(color, erase), &stroke, Transform::identity(), None);
    }

    /// Strich von `a` nach `b` (Stift, Radierer, Linie).
    pub fn segment(&mut self, a: (f32, f32), b: (f32, f32), width: f32, color: Color32, erase: bool) {
        let mut pb = PathBuilder::new();
        pb.move_to(a.0, a.1);
        pb.line_to(if a == b { b.0 + 0.1 } else { b.0 }, b.1);
        self.stroke(pb.finish(), width, color, erase);
    }

    pub fn shape(&mut self, ellipse: bool, a: (f32, f32), b: (f32, f32), width: f32, color: Color32, fill: bool) {
        let Some(r) = tiny_skia::Rect::from_ltrb(a.0.min(b.0), a.1.min(b.1), a.0.max(b.0), a.1.max(b.1)) else { return };
        let path = if ellipse { PathBuilder::from_oval(r) } else { Some(PathBuilder::from_rect(r)) };
        match path {
            Some(path) if fill => self.pixels.fill_path(&path, &paint(color, false), FillRule::Winding, Transform::identity(), None),
            path => self.stroke(path, width, color, false),
        }
    }

    /// Füllt die zusammenhängende, gleichfarbige Fläche.
    pub fn flood(&mut self, x: u32, y: u32, color: Color32) {
        if x >= SIZE || y >= SIZE {
            return;
        }
        let new = [color.r(), color.g(), color.b(), 255];
        let px = self.pixels.data_mut().as_chunks_mut::<4>().0;
        let at = |x: u32, y: u32| (y * SIZE + x) as usize;
        let old = px[at(x, y)];
        let like = |c: [u8; 4]| c.iter().zip(old).all(|(a, b)| a.abs_diff(b) <= 48);
        let mut seen = vec![false; px.len()];
        let mut todo = vec![(x, y)];
        while let Some((x, y)) = todo.pop() {
            let i = at(x, y);
            if seen[i] || !like(px[i]) {
                continue;
            }
            seen[i] = true;
            px[i] = new;
            todo.extend([(x.wrapping_sub(1), y), (x + 1, y), (x, y.wrapping_sub(1)), (x, y + 1)].into_iter().filter(|p| p.0 < SIZE && p.1 < SIZE));
        }
    }

    pub fn image(&self) -> RgbaImage {
        RgbaImage::from_fn(SIZE, SIZE, |x, y| {
            let c = self.pixels.pixel(x, y).map(|p| p.demultiply());
            image::Rgba(c.map_or([0; 4], |c| [c.red(), c.green(), c.blue(), c.alpha()]))
        })
    }
}

#[derive(Default)]
pub struct Zeichnen {
    canvas: Canvas,
    tool: Tool,
    color: String,
    width: u32,
    fill: bool,
    /// Größe auf der Karte in Feldern
    cells: u32,
    name: String,
    /// Anfang einer Form bzw. letzter Punkt
    from: Option<(f32, f32)>,
    to: (f32, f32),
    tex: Option<TextureHandle>,
    dirty: bool,
    upload: Option<Bild>,
    /// will auf der Karte weiterzeichnen
    pub on_map: bool,
}

impl Zeichnen {
    fn place(&mut self, art: String, s: &Session, view: &str, at: (f64, f64), out: &mut Vec<Value>) {
        let name = self.name.trim();
        let Some(sc) = s.state.scenes.get(view) else { return };
        let (x, y) = (at.0.clamp(0.5, sc.w as f64 - 0.5), at.1.clamp(0.5, sc.h as f64 - 0.5));
        out.push(json!({ "type": "sketch.place", "scene": view, "art": art, "x": x, "y": y, "size": self.cells, "name": name }));
    }

    /// `center` = Mitte des sichtbaren Kartenausschnitts.
    pub fn ui(&mut self, ui: &mut Ui, shell: &mut Shell, s: &Session, view: &str, center: (f64, f64), out: &mut Vec<Value>) {
        if self.color.is_empty() {
            (self.color, self.width, self.cells) = ("#141414".into(), 8, 2);
            self.dirty = true;
        }
        egui::ScrollArea::vertical().id_salt("zeichnen").auto_shrink(false).show(ui, |ui| {
            egui::Frame::new().inner_margin(8).show(ui, |ui| {
                ui.set_width(ui.available_width());
                widgets::segmented(ui, &mut self.tool, &[(Tool::Pen, "Stift"), (Tool::Line, "Linie"), (Tool::Rect, "Kasten")]);
                widgets::segmented(ui, &mut self.tool, &[(Tool::Ellipse, "Kreis"), (Tool::Fill, "Füllen"), (Tool::Eraser, "Radierer")]);
                widgets::swatches(ui, &mut self.color, &COLORS);
                widgets::slider(ui, &mut self.width, 1..=48, "Dicke");
                if matches!(self.tool, Tool::Rect | Tool::Ellipse) {
                    widgets::toggle(ui, &mut self.fill, "Ausgefüllt");
                }
                self.board(ui);
                ui.horizontal(|ui| {
                    if btn("Zurück").small().show(ui, &mut shell.art).clicked() {
                        self.dirty |= self.canvas.undo();
                    }
                    if btn("Leeren").small().danger().show(ui, &mut shell.art).clicked() {
                        self.canvas.clear();
                        self.dirty = true;
                    }
                });
                let allowed = s.is_gm() || s.state.settings.draw;
                widgets::section(ui, "Aufs Spielbrett");
                if !allowed {
                    widgets::hint(ui, "Die Spielleitung hat das Zeichnen gerade ausgeschaltet.");
                    return;
                }
                widgets::field(ui, widgets::input(&mut self.name, "Was ist das? (Name)").char_limit(80));
                widgets::slider(ui, &mut self.cells, 1..=if s.is_gm() { 12 } else { 6 }, "Felder groß");
                if btn("Zeichnung auf die Karte legen").icon("treasure-map").primary().wide().show(ui, &mut shell.art).clicked() {
                    let art = imaging::trim_square(&self.canvas.image()).ok_or_else(|| "Die Zeichenfläche ist leer.".to_string()).and_then(|i| {
                        let data = imaging::png_for_transfer(&i).ok_or("Die Zeichnung ist zu groß.")?;
                        shell.art.assets.add(data)
                    });
                    match art {
                        Ok(a) => self.place(a, s, view, center, out),
                        Err(e) => shell.toasts.error(e),
                    }
                }
                if btn("Eigenes Bild auf die Karte legen …").icon("cloud-upload").wide().show(ui, &mut shell.art).clicked() {
                    self.upload = Some(Bild::new());
                }
                widgets::hint(ui, "Es landet in der Mitte des sichtbaren Ausschnitts.");
                if btn("Direkt auf der Karte zeichnen").icon("pencil").wide().show(ui, &mut shell.art).clicked() {
                    self.on_map = true;
                }
                self.placed(ui, shell, s, view, out);
            });
        });
        if let Some(e) = &mut self.upload {
            match e.show(ui.ctx(), shell) {
                Outcome::Open => {}
                Outcome::Closed => self.upload = None,
                Outcome::Done(art) => {
                    self.upload = None;
                    self.place(art, s, view, center, out);
                }
            }
        }
    }

    /// Was man selbst schon hingelegt hat.
    fn placed(&self, ui: &mut Ui, shell: &mut Shell, s: &Session, view: &str, out: &mut Vec<Value>) {
        let Some(sc) = s.state.scenes.get(view) else { return };
        let mine = sc.tokens.values().filter(|t| t.extra.get("by").and_then(Value::as_str).is_some_and(|by| s.is_gm() || by == s.me()));
        for t in mine {
            widgets::card(ui, &t.id, theme::BRASS, false, |ui| {
                ui.horizontal(|ui| {
                    let (r, _) = ui.allocate_exact_size(vec2(36.0, 36.0), Sense::hover());
                    shell.art.paint(ui.painter(), &t.art, r, Color32::WHITE);
                    ui.label(&t.name);
                    if btn("Wegnehmen").small().danger().show(ui, &mut shell.art).clicked() {
                        out.push(json!({ "type": "sketch.del", "scene": sc.id, "id": t.id }));
                    }
                });
            });
        }
    }

    fn board(&mut self, ui: &mut Ui) {
        let side = ui.available_width().min(440.0);
        let (rect, resp) = ui.allocate_exact_size(vec2(side, side), Sense::click_and_drag());
        let k = SIZE as f32 / side;
        let color = theme::hex(&self.color);
        let width = self.width as f32 * 1.6;
        let shapes = matches!(self.tool, Tool::Line | Tool::Rect | Tool::Ellipse);
        let (down, started, pos) = ui.input(|i| (i.pointer.primary_down(), i.pointer.primary_pressed(), i.pointer.latest_pos()));
        let local = pos.map(|p| ((p.x - rect.left()) * k, (p.y - rect.top()) * k));
        if let Some(p) = local {
            if started && resp.contains_pointer() {
                self.canvas.remember();
                if self.tool == Tool::Fill {
                    if p.0 >= 0.0 && p.1 >= 0.0 {
                        self.canvas.flood(p.0 as u32, p.1 as u32, color);
                    }
                } else {
                    self.from = Some(p);
                    if !shapes {
                        self.canvas.segment(p, p, width, color, self.tool == Tool::Eraser);
                    }
                }
                self.dirty = true;
            }
            if let Some(from) = self.from {
                self.to = p;
                if down && !shapes && p != from {
                    self.canvas.segment(from, p, width, color, self.tool == Tool::Eraser);
                    self.from = Some(p);
                    self.dirty = true;
                }
            }
        }
        if !down {
            if let Some(from) = self.from.take() {
                match self.tool {
                    Tool::Line => self.canvas.segment(from, self.to, width, color, false),
                    Tool::Rect => self.canvas.shape(false, from, self.to, width, color, self.fill),
                    Tool::Ellipse => self.canvas.shape(true, from, self.to, width, color, self.fill),
                    _ => {}
                }
                self.dirty = true;
            }
        }
        if self.dirty || self.tex.is_none() {
            self.dirty = false;
            let size = [SIZE as usize; 2];
            let img = egui::ColorImage::from_rgba_premultiplied(size, self.canvas.pixels.data());
            match &mut self.tex {
                Some(t) => t.set(img, TextureOptions::LINEAR),
                None => self.tex = Some(ui.ctx().load_texture("zeichenblatt", img, TextureOptions::LINEAR)),
            }
        }
        // helles Blatt, damit auch dunkle Farben zu sehen sind
        let p = ui.painter_at(rect);
        p.rect_filled(rect, 3, Color32::from_rgb(0xd9, 0xcd, 0xae));
        for n in 1..8 {
            let v = rect.left() + n as f32 * side / 8.0;
            let h = rect.top() + n as f32 * side / 8.0;
            let faint = egui::Stroke::new(1.0, Color32::from_black_alpha(20));
            p.line_segment([egui::pos2(v, rect.top()), egui::pos2(v, rect.bottom())], faint);
            p.line_segment([egui::pos2(rect.left(), h), egui::pos2(rect.right(), h)], faint);
        }
        if let Some(t) = &self.tex {
            p.image(t.id(), rect, crate::design::unit(), Color32::WHITE);
        }
        if let (Some(from), true) = (self.from, shapes) {
            let at = |v: (f32, f32)| rect.min + vec2(v.0, v.1) / k;
            let stroke = egui::Stroke::new(width / k, color.gamma_multiply(0.7));
            let r = Rect::from_two_pos(at(from), at(self.to));
            match self.tool {
                Tool::Line => {
                    p.line_segment([at(from), at(self.to)], stroke);
                }
                Tool::Rect => {
                    p.rect_stroke(r, 0, stroke, egui::StrokeKind::Middle);
                }
                _ => {
                    p.add(egui::Shape::ellipse_stroke(r.center(), r.size() / 2.0, stroke));
                }
            }
        }
        widgets::corners(&p, rect, 18.0, egui::Stroke::new(2.0, theme::BRASS));
        resp.on_hover_cursor(egui::CursorIcon::Crosshair);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zeichnen_fuellen_radieren_zurueck() {
        let mut c = Canvas::default();
        assert!(imaging::trim_square(&c.image()).is_none());
        let red = Color32::from_rgb(200, 0, 0);
        c.remember();
        c.shape(false, (100.0, 100.0), (300.0, 300.0), 10.0, red, false);
        c.flood(200, 200, Color32::from_rgb(0, 0, 200));
        let img = c.image();
        assert_eq!(img.get_pixel(200, 200).0, [0, 0, 200, 255]);
        assert_eq!(img.get_pixel(100, 200).0, [200, 0, 0, 255]);
        assert_eq!(img.get_pixel(50, 50).0[3], 0);
        c.segment((0.0, 200.0), (500.0, 200.0), 40.0, red, true);
        assert_eq!(c.image().get_pixel(200, 200).0[3], 0);
        assert!(c.undo() && c.image().get_pixel(200, 200).0[3] == 0);
        assert!(!c.undo());
    }
}
