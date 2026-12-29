//! Texturen aus Symbolen: Oberflächen-Icons, Figurenmarken und Gegenstände.
use crate::icons;
use egui::{Color32, ColorImage, Context, Rect, TextureHandle, TextureOptions, Ui};
use pnp_core::util::is_color;
use std::collections::HashMap;
use tiny_skia::*;

/// Alle von der Oberfläche benutzten game-icons (Test: es gibt sie wirklich).
#[cfg(test)]
pub const UI_ICONS: &[&str] = &[
    "arrow-cursor",
    "hand",
    "paint-brush",
    "fog",
    "measure-tape",
    "radar-sweep",
    "crown",
    "scroll-unfurled",
    "trash-can",
    "ringing-bell",
    "candle-light",
    "cloud-upload",
    "two-shadows",
    "wooden-chair",
    "hazard-sign",
    "cross-mark",
    "dice-twenty-faces-twenty",
    "treasure-map",
    "rolling-dices",
    "meeple",
    "eyeball",
    "sight-disabled",
    "paper-plane",
    "conversation",
    "expand",
    "exit-door",
    "check-mark",
    "scroll-quill",
    "share",
    "door",
    "magnifying-glass",
];

fn initials(name: &str) -> String {
    name.split_whitespace().filter_map(|w| w.chars().next()).take(2).collect::<String>().to_uppercase()
}

fn parse_color(c: &str, fallback: &str) -> (f32, f32, f32) {
    let c = if is_color(c) && c.len() == 7 { c } else { fallback };
    let n = u32::from_str_radix(&c[1..], 16).unwrap_or(0x8fa3a0);
    ((n >> 16 & 255) as f32, (n >> 8 & 255) as f32, (n & 255) as f32)
}

fn mix(a: (f32, f32, f32), b: (f32, f32, f32), t: f32) -> (f32, f32, f32) {
    (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t, a.2 + (b.2 - a.2) * t)
}

fn col(c: (f32, f32, f32), a: f32) -> Color {
    Color::from_rgba8(c.0 as u8, c.1 as u8, c.2 as u8, (a * 255.0) as u8)
}

fn radial(pm: &mut Pixmap, center: (f32, f32), focus: (f32, f32), r: f32, stops: &[(f32, Color)], circle_r: f32) {
    let stops = stops.iter().map(|&(p, c)| GradientStop::new(p, c)).collect();
    let Some(shader) = RadialGradient::new(Point::from_xy(focus.0, focus.1), 0.0, Point::from_xy(center.0, center.1), r, stops, SpreadMode::Pad, Transform::identity())
    else {
        return;
    };
    if let Some(p) = PathBuilder::from_circle(center.0, center.1, circle_r) {
        pm.fill_path(&p, &Paint { shader, anti_alias: true, ..Paint::default() }, FillRule::Winding, Transform::identity(), None);
    }
}

fn ring(pm: &mut Pixmap, c: f32, r: f32, width: f32, paint: &Paint) {
    if let Some(p) = PathBuilder::from_circle(c, c, r) {
        pm.stroke_path(&p, paint, &Stroke { width, ..Stroke::default() }, Transform::identity(), None);
    }
}

fn solid<'a>(c: Color) -> Paint<'a> {
    let mut p = Paint::default();
    p.set_color(c);
    p.anti_alias = true;
    p
}

/// Figurenmarke: Schatten, Grund, Bild, Metallring. Das Bild ist `size` Pixel groß, die Scheibe füllt 1/1.3 davon.
pub fn disc_pixmap(art: &str, color: &str, size: u32, rot: f32, flip: bool) -> Pixmap {
    let mut pm = Pixmap::new(size, size).expect("Pixmap");
    let c = size as f32 / 2.0;
    let r = c / 1.3;
    let base = parse_color(color, "#8fa3a0");
    let black = Color::from_rgba8(0, 0, 0, 140);
    let clear = Color::from_rgba8(0, 0, 0, 0);
    radial(&mut pm, (c + r * 0.1, c + r * 0.2), (c + r * 0.1, c + r * 0.2), r * 1.2, &[(0.55, black), (1.0, clear)], r * 1.2);
    let em = art.starts_with("em:");
    let (hi, lo) = if em {
        (mix(base, (255.0, 252.0, 240.0), 0.82), mix(base, (225.0, 214.0, 190.0), 0.55))
    } else {
        (mix(base, (30.0, 34.0, 38.0), 0.38), mix(base, (8.0, 10.0, 14.0), 0.72))
    };
    radial(&mut pm, (c, c), (c - r * 0.3, c - r * 0.4), r, &[(0.0, col(hi, 1.0)), (1.0, col(lo, 1.0))], r);
    let box_size = r * if em { 1.42 } else { 1.34 };
    let img = if art.starts_with("gi:") || em { icons::render(art, "#f6f1e4", box_size.round() as u32) } else { None };
    if let Some(img) = img {
        let mut t = Transform::from_translate(c - img.width() as f32 / 2.0, c - img.height() as f32 / 2.0);
        t = t.post_concat(Transform::from_rotate_at(rot, c, c));
        if flip {
            t = t.post_concat(Transform::from_row(-1.0, 0.0, 0.0, 1.0, 2.0 * c, 0.0));
        }
        let paint = PixmapPaint { quality: FilterQuality::Bilinear, ..PixmapPaint::default() };
        pm.draw_pixmap(0, 0, img.as_ref(), &paint, t, None);
    }
    ring(&mut pm, c, r * 0.95, r * 0.17, &solid(Color::from_rgba8(10, 8, 6, 230)));
    let stops = vec![
        GradientStop::new(0.0, col(mix(base, (255.0, 255.0, 255.0), 0.45), 1.0)),
        GradientStop::new(0.5, col(base, 1.0)),
        GradientStop::new(1.0, col(mix(base, (0.0, 0.0, 0.0), 0.35), 1.0)),
    ];
    if let Some(shader) = LinearGradient::new(Point::from_xy(c - r, c - r), Point::from_xy(c + r, c + r), stops, SpreadMode::Pad, Transform::identity()) {
        ring(&mut pm, c, r * 0.95, r * 0.11, &Paint { shader, anti_alias: true, ..Paint::default() });
    }
    pm
}

/// Gegenstand mit Schlagschatten und dunkler Kontur; Kantenlänge = `size` + 2 · Rand (12 %).
pub fn prop_pixmap(art: &str, color: &str, size: u32) -> Option<Pixmap> {
    let gi = art.starts_with("gi:");
    let fill = if gi && is_color(color) { color } else { "#c9bfa8" };
    let top = icons::render(art, fill, size)?;
    let mut dark = top.clone();
    for p in dark.data_mut().as_chunks_mut::<4>().0.iter_mut() {
        let a = u32::from(p[3]);
        p[0] = (22 * a / 255) as u8;
        p[1] = (14 * a / 255) as u8;
        p[2] = (8 * a / 255) as u8;
    }
    let pad = (size as f32 * 0.12).round();
    let full = size + pad as u32 * 2;
    let mut pm = Pixmap::new(full, full)?;
    let s = size as f32;
    let mut draw = |img: &Pixmap, x: f32, y: f32, opacity: f32| {
        let paint = PixmapPaint { opacity, quality: FilterQuality::Bilinear, ..PixmapPaint::default() };
        pm.draw_pixmap(0, 0, img.as_ref(), &paint, Transform::from_translate(x, y), None);
    };
    for o in [0.04, 0.065, 0.09] {
        draw(&dark, pad + s * o * 0.8, pad + s * o, 0.2);
    }
    let r = s * if gi { 0.028 } else { 0.014 };
    for i in 0..12 {
        let a = i as f32 / 12.0 * std::f32::consts::TAU;
        draw(&dark, pad + a.cos() * r, pad + a.sin() * r, if gi { 1.0 } else { 0.65 });
    }
    draw(&top, pad, pad, if art == "gi:cobweb" { 0.6 } else { 1.0 });
    Some(pm)
}

fn image(pm: &Pixmap) -> ColorImage {
    ColorImage::from_rgba_premultiplied([pm.width() as usize, pm.height() as usize], pm.data())
}

fn bucket(px: f32) -> u32 {
    if px <= 40.0 {
        32
    } else if px <= 80.0 {
        64
    } else if px <= 160.0 {
        128
    } else {
        256
    }
}

#[derive(Default)]
pub struct Art {
    cache: HashMap<String, Option<TextureHandle>>,
}

impl Art {
    fn get(&mut self, ctx: &Context, key: String, make: impl FnOnce() -> Option<ColorImage>) -> Option<TextureHandle> {
        if self.cache.len() > 1500 {
            self.cache.clear();
        }
        self.cache
            .entry(key)
            .or_insert_with_key(|k| make().map(|img| ctx.load_texture(k.clone(), img, TextureOptions::LINEAR)))
            .clone()
    }

    /// Einfarbiges Symbol; weiß gerastert und beim Zeichnen getönt. Emoji behalten ihre Farben.
    pub fn icon(&mut self, ctx: &Context, art: &str, px: f32) -> Option<TextureHandle> {
        let size = (px * ctx.pixels_per_point()).round().clamp(8.0, 256.0) as u32;
        self.get(ctx, format!("i|{art}|{size}"), || icons::render(art, "#ffffff", size).map(|p| image(&p)))
    }

    /// Zeichnet `gi:`-Name oder Kunst-id mittig in `rect`.
    pub fn paint(&mut self, painter: &egui::Painter, art: &str, rect: Rect, tint: Color32) {
        let full;
        let art = if art.contains(':') {
            art
        } else {
            full = format!("gi:{art}");
            &full
        };
        let side = rect.width().min(rect.height());
        if let Some(t) = self.icon(painter.ctx(), art, side) {
            let tint = if art.starts_with("em:") { Color32::from_white_alpha(tint.a()) } else { tint };
            let r = Rect::from_center_size(rect.center(), egui::vec2(side, side));
            painter.image(t.id(), r, Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), tint);
        }
    }

    /// Icon als eigenes Element.
    pub fn show(&mut self, ui: &mut Ui, art: &str, size: f32, tint: Color32) {
        let (rect, _) = ui.allocate_exact_size(egui::vec2(size, size), egui::Sense::hover());
        self.paint(ui.painter(), art, rect, tint);
    }

    /// Figurenmarke; das Bild ist 1,3 × Scheibendurchmesser groß.
    pub fn disc(&mut self, ctx: &Context, art: &str, color: &str, px: f32, rot: f32, flip: bool) -> Option<TextureHandle> {
        let size = bucket(px);
        self.get(ctx, format!("d|{art}|{color}|{size}|{rot}|{flip}"), || Some(image(&disc_pixmap(art, color, size, rot, flip))))
    }

    /// Gegenstand; das Bild ist 1,24 × Kantenlänge groß.
    pub fn prop(&mut self, ctx: &Context, art: &str, color: &str, px: f32) -> Option<TextureHandle> {
        let size = bucket(px);
        self.get(ctx, format!("p|{art}|{color}|{size}"), || prop_pixmap(art, color, size).map(|p| image(&p)))
    }

    /// Figurenmarke mit Anfangsbuchstaben (falls kein Bild) in `rect` (= Scheibe).
    pub fn face(&mut self, painter: &egui::Painter, art: &str, color: &str, name: &str, rect: Rect) {
        let d = rect.width().min(rect.height());
        let outer = Rect::from_center_size(rect.center(), egui::vec2(d * 1.3, d * 1.3));
        if let Some(t) = self.disc(painter.ctx(), art, color, d * 1.3 * painter.ctx().pixels_per_point(), 0.0, false) {
            painter.image(t.id(), outer, Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), Color32::WHITE);
        }
        if !art.starts_with("gi:") && !art.starts_with("em:") {
            let text = art.strip_prefix("tx:").map(String::from).unwrap_or_else(|| initials(name));
            painter.text(rect.center(), egui::Align2::CENTER_CENTER, text, crate::theme::bold(d * 0.42), crate::theme::INK);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn marken_und_gegenstaende() {
        let d = disc_pixmap("gi:crown", "#e9b949", 64, 30.0, true);
        assert!(d.pixel(32, 32).unwrap().alpha() == 255 && d.pixel(0, 0).unwrap().alpha() == 0);
        assert!(prop_pixmap("gi:crown", "#c9bfa8", 64).is_some());
        assert!(prop_pixmap("up:abc", "#fff", 64).is_none());
    }
}
