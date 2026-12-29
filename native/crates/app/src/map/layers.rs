//! Berechnete Ebenen: Übersichtsfarben, Nebel und Licht.
use pnp_core::data::terrain;
use pnp_core::Scene;
use std::f32::consts::TAU;
use tiny_skia::*;

pub fn cell(rows: &[Vec<char>], x: i32, y: i32) -> Option<char> {
    if x < 0 || y < 0 {
        return None;
    }
    rows.get(y as usize)?.get(x as usize).copied()
}

/// Ein Pixel je Zelle in der Grundfarbe (Vorschau, bis die Kacheln gemalt sind).
pub fn overview(rows: &[Vec<char>], w: usize, h: usize) -> egui::ColorImage {
    let mut img = egui::ColorImage::filled([w, h], egui::Color32::TRANSPARENT);
    for y in 0..h {
        for x in 0..w {
            let c = cell(rows, x as i32, y as i32).unwrap_or('.');
            if c != '.' && c != '?' {
                if let Some(t) = terrain().get(&c) {
                    img[(x, y)] = crate::theme::hex(&t.c[0]);
                }
            }
        }
    }
    img
}

pub fn fog_on(sc: &Scene) -> bool {
    sc.fog.mode != "off"
}

/// Verdeckt für den Betrachter?
pub fn hidden_cell(sc: &Scene, rows: &[Vec<char>], gm: bool, x: f64, y: f64) -> bool {
    let (i, j) = (x.floor() as i32, y.floor() as i32);
    if i < 0 || j < 0 || i >= sc.w as i32 || j >= sc.h as i32 {
        return false;
    }
    if !gm && cell(rows, i, j) == Some('?') {
        return true;
    }
    fog_on(sc) && sc.fog.rows.get(j as usize).and_then(|r| r.as_bytes().get(i as usize)) != Some(&b'1')
}

/// Nebelmaske mit 8 Pixeln je Zelle und weichen Rändern; None, wenn nichts verdeckt ist.
pub fn fog_mask(sc: &Scene, rows: &[Vec<char>], gm: bool) -> Option<egui::ColorImage> {
    const S: usize = 8;
    let (w, h) = (sc.w, sc.h);
    let hid: Vec<bool> = (0..w * h).map(|i| hidden_cell(sc, rows, gm, (i % w) as f64 + 0.5, (i / w) as f64 + 0.5)).collect();
    if !hid.iter().any(|&v| v) {
        return None;
    }
    let mut img = egui::ColorImage::filled([w * S, h * S], egui::Color32::TRANSPARENT);
    let max = if gm { 0.58 } else { 1.0 };
    for y in 0..h {
        for x in 0..w {
            let mut near = Vec::new();
            if !hid[y * w + x] {
                for j in y.saturating_sub(1)..=(y + 1).min(h - 1) {
                    for i in x.saturating_sub(1)..=(x + 1).min(w - 1) {
                        if hid[j * w + i] {
                            near.push((i as f32, j as f32));
                        }
                    }
                }
                if near.is_empty() {
                    continue;
                }
            }
            for v in 0..S {
                for u in 0..S {
                    let (px, py) = (x * S + u, y * S + v);
                    let mut a = 1.0f32;
                    if !near.is_empty() {
                        let wx = x as f32 + (u as f32 + 0.5) / S as f32;
                        let wy = y as f32 + (v as f32 + 0.5) / S as f32;
                        let best = near.iter().map(|&(i, j)| (i - wx).max(0.0).max(wx - i - 1.0).hypot((j - wy).max(0.0).max(wy - j - 1.0))).fold(9.0f32, f32::min);
                        a = (1.0 - best / 0.55).clamp(0.0, 1.0).powf(1.4);
                    }
                    if a <= 0.0 {
                        continue;
                    }
                    let n = ((((px * 13) ^ (py * 7)) % 5) as i32) - 2;
                    let base: [i32; 3] = if gm { [6, 10, 20] } else { [7, 11, 13] };
                    let c = |k: usize| (base[k] + n).clamp(0, 255) as u8;
                    img[(px, py)] = egui::Color32::from_rgba_unmultiplied(c(0), c(1), c(2), (a * max * 255.0) as u8);
                }
            }
        }
    }
    Some(img)
}

pub struct Light {
    pub x: f32,
    pub y: f32,
    pub r: f32,
    pub color: Option<(f32, f32, f32)>,
    pub terrain: bool,
}

fn tint(name: &str) -> Option<(f32, f32, f32)> {
    Some(match name {
        "dusk" => (208.0, 164.0, 156.0),
        "night" => (78.0, 98.0, 158.0),
        "cave" => (142.0, 134.0, 140.0),
        "blood" => (222.0, 98.0, 90.0),
        "toxic" => (164.0, 208.0, 138.0),
        "neon" => (156.0, 134.0, 214.0),
        _ => return None,
    })
}

/// Sichtpolygon einer Lichtquelle; blockierendes Gelände wirft Schatten.
fn light_path(rows: &[Vec<char>], x: f32, y: f32, radius: f32) -> Option<Path> {
    let (w, h) = (rows.first().map_or(0, Vec::len) as i32, rows.len() as i32);
    let in_void = cell(rows, x.floor() as i32, y.floor() as i32) == Some('.');
    let blocks = |i: i32, j: i32| {
        cell(rows, i, j).is_none_or(|c| terrain().get(&c).is_some_and(|t| t.blocks) || (!in_void && c == '.'))
    };
    let start_blocked = blocks(x.floor() as i32, y.floor() as i32);
    let mut pb = PathBuilder::new();
    let mut faces = Vec::new();
    const RAYS: usize = 220;
    for r in 0..RAYS {
        let a = r as f32 / RAYS as f32 * TAU;
        let (dx, dy) = (a.cos(), a.sin());
        let (mut i, mut j, mut t) = (x.floor() as i32, y.floor() as i32, radius);
        let (sx, sy) = (if dx > 0.0 { 1 } else { -1 }, if dy > 0.0 { 1 } else { -1 });
        let tdx = (1.0 / if dx == 0.0 { 1e-9 } else { dx }).abs();
        let tdy = (1.0 / if dy == 0.0 { 1e-9 } else { dy }).abs();
        let mut tx = if dx > 0.0 { i as f32 + 1.0 - x } else { x - i as f32 } * tdx;
        let mut ty = if dy > 0.0 { j as f32 + 1.0 - y } else { y - j as f32 } * tdy;
        loop {
            if start_blocked {
                break;
            }
            let d;
            if tx < ty {
                d = tx;
                tx += tdx;
                i += sx;
            } else {
                d = ty;
                ty += tdy;
                j += sy;
            }
            if d >= radius {
                break;
            }
            if blocks(i, j) {
                let soft = cell(rows, i, j).and_then(|c| terrain().get(&c)).is_none_or(|t| t.soft);
                if i >= 0 && j >= 0 && i < w && j < h && !soft {
                    t = d + 0.02;
                    if !faces.contains(&(i, j)) {
                        faces.push((i, j));
                    }
                } else {
                    t = radius.min(d + 0.6);
                }
                break;
            }
        }
        if r == 0 {
            pb.move_to(x + dx * t, y + dy * t);
        } else {
            pb.line_to(x + dx * t, y + dy * t);
        }
    }
    pb.close();
    // getroffene Mauerzellen ganz beleuchten
    for (i, j) in faces {
        if let Some(rect) = Rect::from_xywh(i as f32, j as f32, 1.0, 1.0) {
            pb.push_rect(rect);
        }
    }
    pb.finish()
}

fn add_light(pm: &mut Pixmap, k: f32, path: &Path, l: &Light, r: f32, stops: &[(f32, (f32, f32, f32), f32)]) {
    let stops = stops
        .iter()
        .map(|&(p, c, a)| GradientStop::new(p, Color::from_rgba8(c.0 as u8, c.1 as u8, c.2 as u8, (a * 255.0) as u8)))
        .collect();
    let Some(shader) = RadialGradient::new(Point::from_xy(l.x, l.y), 0.0, Point::from_xy(l.x, l.y), r, stops, SpreadMode::Pad, Transform::identity()) else { return };
    let paint = Paint { shader, blend_mode: BlendMode::Plus, anti_alias: false, ..Paint::default() };
    pm.fill_path(path, &paint, FillRule::Winding, Transform::from_scale(k, k), None);
}

fn mix(a: (f32, f32, f32), b: (f32, f32, f32), t: f32) -> (f32, f32, f32) {
    (a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t, a.2 + (b.2 - a.2) * t)
}

fn rgb(c: &str) -> (f32, f32, f32) {
    let c = crate::theme::hex(c);
    (f32::from(c.r()), f32::from(c.g()), f32::from(c.b()))
}

/// Lichtkarten: (Abdunkelung per Deckkraft, additiver Schein).
pub fn lightmaps(sc: &Scene, rows: &[Vec<char>], mut lights: Vec<Light>) -> (Option<egui::ColorImage>, Option<egui::ColorImage>) {
    for (y, row) in rows.iter().enumerate() {
        for (x, c) in row.iter().enumerate() {
            if let Some(g) = terrain().get(c).and_then(|t| t.glow.as_deref()) {
                if (x * 5 + y * 3) % 4 == 0 {
                    lights.push(Light { x: x as f32 + 0.5, y: y as f32 + 0.5, r: 2.2, color: Some(rgb(g)), terrain: true });
                }
            }
        }
    }
    let amb = tint(&sc.tint);
    let k = (900.0 / sc.w.max(sc.h) as f32).floor().clamp(8.0, 16.0);
    let size = (sc.w as u32 * k as u32, sc.h as u32 * k as u32);
    let paths: Vec<Option<Path>> = lights.iter().map(|l| light_path(rows, l.x, l.y, l.r)).collect();
    let shade = amb.and_then(|amb| {
        let mut pm = Pixmap::new(size.0, size.1)?;
        pm.fill(Color::from_rgba8(amb.0 as u8, amb.1 as u8, amb.2 as u8, 255));
        for (l, path) in lights.iter().zip(&paths) {
            let Some(path) = path else { continue };
            let c = l.color.map_or((255.0, 226.0, 184.0), |c| mix(c, (255.0, 232.0, 196.0), 0.55));
            add_light(&mut pm, k, path, l, l.r, &[(0.0, c, 0.82), (0.45, c, 0.6), (0.75, c, 0.28), (1.0, c, 0.0)]);
        }
        // Multiplizieren angenähert: dunkle, leicht gefärbte Schicht mit passender Deckkraft
        let mut img = egui::ColorImage::filled([size.0 as usize, size.1 as usize], egui::Color32::TRANSPARENT);
        for (o, p) in img.pixels_mut().iter_mut().zip(pm.data().as_chunks::<4>().0.iter()) {
            let lum = 0.3 * f32::from(p[0]) + 0.55 * f32::from(p[1]) + 0.15 * f32::from(p[2]);
            let a = (1.0 - lum / 255.0).clamp(0.0, 1.0);
            let c = |v: u8| (f32::from(v) * 0.22 * a) as u8;
            *o = egui::Color32::from_rgba_premultiplied(c(p[0]), c(p[1]), c(p[2]), (a * 255.0) as u8);
        }
        Some(img)
    });
    let warm: Vec<(&Light, &Path)> = lights.iter().zip(&paths).filter_map(|(l, p)| Some((l, p.as_ref()?))).filter(|(l, _)| amb.is_some() || !l.terrain).collect();
    let glow = (!warm.is_empty())
        .then(|| {
            let mut pm = Pixmap::new(size.0, size.1)?;
            for (l, path) in warm {
                let c = l.color.map_or((255.0, 164.0, 72.0), |c| mix(c, (255.0, 170.0, 80.0), 0.3));
                let a = if amb.is_none() { 0.08 } else if l.terrain { 0.06 } else { 0.14 };
                add_light(&mut pm, k, path, l, l.r * 0.55, &[(0.0, c, a), (1.0, c, 0.0)]);
            }
            let mut img = egui::ColorImage::filled([size.0 as usize, size.1 as usize], egui::Color32::TRANSPARENT);
            for (o, p) in img.pixels_mut().iter_mut().zip(pm.data().as_chunks::<4>().0.iter()) {
                *o = egui::Color32::from_rgba_premultiplied(p[0], p[1], p[2], 0); // Deckkraft 0 = addieren
            }
            Some(img)
        })
        .flatten();
    (shade, glow)
}
