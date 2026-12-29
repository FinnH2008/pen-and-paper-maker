//! Kleine Zeichenhilfen über tiny-skia und das Rauschen aus js/map/textures.js.
use tiny_skia::*;

#[derive(Clone, Copy, Debug)]
pub struct Rgb(pub f32, pub f32, pub f32);

pub fn hex(s: &str) -> Rgb {
    let n = u32::from_str_radix(s.trim_start_matches('#'), 16).unwrap_or(0x808080);
    Rgb((n >> 16 & 255) as f32, (n >> 8 & 255) as f32, (n & 255) as f32)
}

pub fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    Rgb(a.0 + (b.0 - a.0) * t, a.1 + (b.1 - a.1) * t, a.2 + (b.2 - a.2) * t)
}

pub fn tone(base: Rgb, dark: Rgb, light: Rgb, t: f32) -> Rgb {
    if t < 0.0 {
        mix(base, dark, (-t).min(1.0))
    } else {
        mix(base, light, t.min(1.0))
    }
}

pub fn col(c: Rgb, a: f32) -> Color {
    let q = |v: f32| v.clamp(0.0, 255.0) as u8;
    Color::from_rgba8(q(c.0), q(c.1), q(c.2), q(a * 255.0))
}

pub fn rgba(r: f32, g: f32, b: f32, a: f32) -> Color {
    col(Rgb(r, g, b), a)
}

pub fn hash2(x: i32, y: i32, s: i32) -> f32 {
    let mut h = x.wrapping_mul(374761393) ^ y.wrapping_mul(668265263) ^ s.wrapping_add(1).wrapping_mul(1442695041);
    h = (h ^ ((h as u32 >> 13) as i32)).wrapping_mul(1274126177);
    ((h ^ ((h as u32 >> 16) as i32)) as u32) as f32 / 4294967296.0
}

pub fn vnoise(x: f32, y: f32, s: i32, p: i32) -> f32 {
    let (fx, fy) = (x.floor(), y.floor());
    let (xi, yi, xf, yf) = (fx as i32, fy as i32, x - fx, y - fy);
    let w = |v: i32| if p != 0 { v.rem_euclid(p) } else { v };
    let (x0, x1, y0, y1) = (w(xi), w(xi + 1), w(yi), w(yi + 1));
    let u = xf * xf * (3.0 - 2.0 * xf);
    let v = yf * yf * (3.0 - 2.0 * yf);
    let (a, b, c, d) = (hash2(x0, y0, s), hash2(x1, y0, s), hash2(x0, y1, s), hash2(x1, y1, s));
    a + (b - a) * u + (c - a) * v + (a - b - c + d) * u * v
}

pub fn fill_paint<'a>(c: Color) -> Paint<'a> {
    let mut p = Paint::default();
    p.set_color(c);
    p.anti_alias = true;
    p
}

pub fn shader_paint<'a>(s: Shader<'a>) -> Paint<'a> {
    Paint { shader: s, anti_alias: true, ..Paint::default() }
}

/// Pixmap mit Verschiebung (wie setTransform).
pub struct Cv {
    pub pm: Pixmap,
    pub t: Transform,
}

impl Cv {
    pub fn new(w: u32, h: u32) -> Cv {
        Cv { pm: Pixmap::new(w.max(1), h.max(1)).expect("Pixmap"), t: Transform::identity() }
    }

    pub fn rect(&mut self, x: f32, y: f32, w: f32, h: f32, c: Color) {
        self.rect_paint(x, y, w, h, &fill_paint(c));
    }

    pub fn rect_paint(&mut self, x: f32, y: f32, w: f32, h: f32, p: &Paint) {
        if let Some(r) = Rect::from_xywh(x.min(x + w), y.min(y + h), w.abs(), h.abs()) {
            self.pm.fill_rect(r, p, self.t, None);
        }
    }

    pub fn fill(&mut self, path: Option<Path>, p: &Paint) {
        if let Some(path) = path {
            self.pm.fill_path(&path, p, FillRule::Winding, self.t, None);
        }
    }

    pub fn stroke(&mut self, path: Option<Path>, c: Color, width: f32) {
        self.stroke_paint(path, &fill_paint(c), Stroke { width, line_cap: LineCap::Round, ..Stroke::default() });
    }

    pub fn stroke_paint(&mut self, path: Option<Path>, p: &Paint, s: Stroke) {
        if let Some(path) = path {
            self.pm.stroke_path(&path, p, &s, self.t, None);
        }
    }

    pub fn line(&mut self, pts: &[(f32, f32)], c: Color, width: f32) {
        self.stroke(polyline(pts), c, width);
    }

    pub fn ellipse(&mut self, x: f32, y: f32, rx: f32, ry: f32, rot: f32, c: Color) {
        self.fill(ellipse_path(x, y, rx, ry, rot), &fill_paint(c));
    }

    pub fn radial(&mut self, x: f32, y: f32, r: f32, c: Color, inner: f32, add: bool) {
        let mut end = c;
        end.set_alpha(0.0);
        let stops = vec![GradientStop::new(inner, c), GradientStop::new(1.0, end)];
        let Some(sh) = radial_shader(x, y, r, stops) else { return };
        let mut p = shader_paint(sh);
        if add {
            p.blend_mode = BlendMode::Plus;
        }
        self.rect_paint(x - r, y - r, r * 2.0, r * 2.0, &p);
    }
}

pub fn radial_shader<'a>(x: f32, y: f32, r: f32, stops: Vec<GradientStop>) -> Option<Shader<'a>> {
    RadialGradient::new(Point::from_xy(x, y), 0.0, Point::from_xy(x, y), r.max(0.001), stops, SpreadMode::Pad, Transform::identity())
}

pub fn linear<'a>(a: (f32, f32), b: (f32, f32), stops: &[(f32, Color)]) -> Option<Shader<'a>> {
    LinearGradient::new(
        Point::from_xy(a.0, a.1),
        Point::from_xy(b.0, b.1),
        stops.iter().map(|&(p, c)| GradientStop::new(p, c)).collect(),
        SpreadMode::Pad,
        Transform::identity(),
    )
}

pub fn polyline(pts: &[(f32, f32)]) -> Option<Path> {
    let mut b = PathBuilder::new();
    let (first, rest) = pts.split_first()?;
    b.move_to(first.0, first.1);
    for p in rest {
        b.line_to(p.0, p.1);
    }
    b.finish()
}

pub fn polygon(pts: &[(f32, f32)]) -> Option<Path> {
    let mut b = PathBuilder::new();
    let (first, rest) = pts.split_first()?;
    b.move_to(first.0, first.1);
    for p in rest {
        b.line_to(p.0, p.1);
    }
    b.close();
    b.finish()
}

pub fn rect_path(x: f32, y: f32, w: f32, h: f32) -> Option<Path> {
    Rect::from_xywh(x, y, w, h).map(PathBuilder::from_rect)
}

pub fn ellipse_path(x: f32, y: f32, rx: f32, ry: f32, rot: f32) -> Option<Path> {
    let r = Rect::from_xywh(x - rx, y - ry, rx * 2.0, ry * 2.0)?;
    let p = PathBuilder::from_oval(r)?;
    if rot == 0.0 {
        Some(p)
    } else {
        p.transform(Transform::from_rotate_at(rot.to_degrees(), x, y))
    }
}

/// Kreisbogen als Linienzug (Winkel in Radiant).
pub fn arc_points(x: f32, y: f32, r: f32, a0: f32, a1: f32, n: usize) -> Vec<(f32, f32)> {
    (0..=n)
        .map(|i| {
            let a = a0 + (a1 - a0) * i as f32 / n as f32;
            (x + a.cos() * r, y + a.sin() * r)
        })
        .collect()
}
