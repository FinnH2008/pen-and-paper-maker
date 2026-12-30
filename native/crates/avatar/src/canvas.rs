//! Malwerkzeug: Pfade werden flach gefüllt, dann aus ihrer eigenen Deckung heraus plastisch
//! beleuchtet (aufgeblasenes Höhenfeld), mit Pinselstruktur versehen und mit Kontaktschatten
//! auf die Figur gelegt. So wirkt jede Form gemalt statt wie ein Clipart.

use crate::appearance::Rgb;
use std::sync::OnceLock;
use tiny_skia::{
    BlendMode, Color, FillRule, GradientStop, LineCap, LineJoin, LinearGradient, Paint, Path,
    PathBuilder, Pixmap, Point, RadialGradient, Shader, SpreadMode, Stroke, Transform,
};

pub type P = (f32, f32);

pub fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
pub fn lp(a: P, b: P, t: f32) -> P {
    (lerp(a.0, b.0, t), lerp(a.1, b.1, t))
}
/// Punkt auf einem Streckenzug mit gleichmäßig verteilten Stützpunkten.
pub fn along(p: &[P], t: f32) -> P {
    let f = t.clamp(0.0, 1.0) * (p.len() - 1) as f32;
    let i = (f as usize).min(p.len() - 2);
    lp(p[i], p[i + 1], f - i as f32)
}

/// Farbe in 0..1 je Kanal.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct C(pub f32, pub f32, pub f32);

impl From<Rgb> for C {
    fn from(c: Rgb) -> Self {
        C(c.0 as f32 / 255.0, c.1 as f32 / 255.0, c.2 as f32 / 255.0)
    }
}
impl C {
    pub fn mix(self, o: C, t: f32) -> C {
        C(lerp(self.0, o.0, t), lerp(self.1, o.1, t), lerp(self.2, o.2, t))
    }
    pub fn mul(self, k: f32) -> C {
        C((self.0 * k).min(1.0), (self.1 * k).min(1.0), (self.2 * k).min(1.0))
    }
    pub fn dark(self, t: f32) -> C {
        self.mix(C(0.04, 0.035, 0.06), t)
    }
    pub fn light(self, t: f32) -> C {
        self.mix(C(1.0, 0.95, 0.86), t)
    }
    pub fn luma(self) -> f32 {
        self.0 * 0.3 + self.1 * 0.59 + self.2 * 0.11
    }
    pub fn desat(self, t: f32) -> C {
        let l = self.luma();
        self.mix(C(l, l, l), t)
    }
    fn sk(self, a: f32) -> Color {
        let c = |v: f32| v.clamp(0.0, 1.0);
        Color::from_rgba(c(self.0), c(self.1), c(self.2), c(a)).unwrap_or(Color::BLACK)
    }
}

/// Kleiner, reproduzierbarer Zufall.
pub struct Rng(u64);
impl Rng {
    pub fn new(seed: u64) -> Self {
        Rng(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0x1234_5678_9ABC_DEF1)
    }
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    /// 0..1
    pub fn f(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1u64 << 24) as f32
    }
    /// -1..1
    pub fn s(&mut self) -> f32 {
        self.f() * 2.0 - 1.0
    }
    pub fn r(&mut self, a: f32, b: f32) -> f32 {
        lerp(a, b, self.f())
    }
    pub fn below(&mut self, n: usize) -> usize {
        (self.next() % n.max(1) as u64) as usize
    }
    pub fn chance(&mut self, p: f32) -> bool {
        self.f() < p
    }
}

// ---------------------------------------------------------------- Pfade

fn area(p: &[P]) -> f32 {
    (0..p.len())
        .map(|i| {
            let (a, b) = (p[i], p[(i + 1) % p.len()]);
            a.0 * b.1 - b.0 * a.1
        })
        .sum()
}

/// Baut Pfade aus mehreren Teilen; alle geschlossenen Teile haben gleichen Umlaufsinn,
/// damit sich Überlappungen nicht gegenseitig auslöschen.
#[derive(Default)]
pub struct Pb(PathBuilder);
impl Pb {
    pub fn new() -> Self {
        Pb(PathBuilder::new())
    }
    /// Weich geschlossene Form (Catmull-Rom).
    pub fn blob(&mut self, pts: &[P]) -> &mut Self {
        let mut p = pts.to_vec();
        if area(&p) < 0.0 {
            p.reverse();
        }
        let n = p.len();
        self.0.move_to(p[0].0, p[0].1);
        for i in 0..n {
            let (a, b, c, d) = (p[(i + n - 1) % n], p[i], p[(i + 1) % n], p[(i + 2) % n]);
            self.seg(a, b, c, d);
        }
        self.0.close();
        self
    }
    fn seg(&mut self, a: P, b: P, c: P, d: P) {
        self.0.cubic_to(
            b.0 + (c.0 - a.0) / 6.0,
            b.1 + (c.1 - a.1) / 6.0,
            c.0 - (d.0 - b.0) / 6.0,
            c.1 - (d.1 - b.1) / 6.0,
            c.0,
            c.1,
        );
    }
    pub fn poly(&mut self, pts: &[P]) -> &mut Self {
        let mut p = pts.to_vec();
        if area(&p) < 0.0 {
            p.reverse();
        }
        self.0.move_to(p[0].0, p[0].1);
        for q in &p[1..] {
            self.0.line_to(q.0, q.1);
        }
        self.0.close();
        self
    }
    /// Geschlossene Form aus weichen Kantenzügen, die an ihren Enden Ecken bilden.
    pub fn edges(&mut self, runs: &[&[P]]) -> &mut Self {
        let mut flat: Vec<Vec<P>> = runs.iter().map(|r| r.to_vec()).collect();
        let all: Vec<P> = flat.iter().flatten().copied().collect();
        if area(&all) < 0.0 {
            flat.reverse();
            flat.iter_mut().for_each(|r| r.reverse());
        }
        let mut first = true;
        for r in &flat {
            if first {
                self.0.move_to(r[0].0, r[0].1);
            } else {
                self.0.line_to(r[0].0, r[0].1);
            }
            first = false;
            self.run(r);
        }
        self.0.close();
        self
    }
    fn run(&mut self, p: &[P]) {
        let n = p.len();
        for i in 0..n.saturating_sub(1) {
            let a = p[i.saturating_sub(1)];
            let d = p[(i + 2).min(n - 1)];
            self.seg(a, p[i], p[i + 1], d);
        }
    }
    /// Offene weiche Linie.
    pub fn line(&mut self, p: &[P]) -> &mut Self {
        self.0.move_to(p[0].0, p[0].1);
        self.run(p);
        self
    }
    pub fn oval(&mut self, cx: f32, cy: f32, rx: f32, ry: f32) -> &mut Self {
        let k = std::f32::consts::FRAC_1_SQRT_2;
        let p: Vec<P> = [(1., 0.), (k, k), (0., 1.), (-k, k), (-1., 0.), (-k, -k), (0., -1.), (k, -k)]
            .iter()
            .map(|q| (cx + q.0 * rx, cy + q.1 * ry))
            .collect();
        self.blob(&p)
    }
    /// Band entlang einer Mittellinie; `w` sind halbe Breiten, gleichmäßig verteilt.
    pub fn taper(&mut self, c: &[P], w: &[f32]) -> &mut Self {
        let n = c.len();
        let mut l = Vec::with_capacity(n);
        let mut r = Vec::with_capacity(n);
        for i in 0..n {
            let (a, b) = (c[i.saturating_sub(1)], c[(i + 1).min(n - 1)]);
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let len = (dx * dx + dy * dy).sqrt().max(1e-4);
            let hw = if w.len() == 1 {
                w[0]
            } else {
                along(&w.iter().map(|v| (*v, 0.0)).collect::<Vec<_>>(), i as f32 / (n - 1) as f32).0
            };
            let (nx, ny) = (-dy / len * hw, dx / len * hw);
            l.push((c[i].0 + nx, c[i].1 + ny));
            r.push((c[i].0 - nx, c[i].1 - ny));
        }
        self.0.move_to(r[0].0, r[0].1);
        self.run(&r);
        l.reverse();
        self.0.line_to(l[0].0, l[0].1);
        self.run(&l);
        self.0.close();
        self
    }
    /// Wie `taper`, mit runden Enden.
    pub fn limb(&mut self, c: &[P], w: &[f32]) -> &mut Self {
        let n = c.len();
        let ww: Vec<P> = w.iter().map(|v| (*v, 0.0)).collect();
        let at = |i: usize| if w.len() == 1 { w[0] } else { along(&ww, i as f32 / (n - 1) as f32).0 };
        let dir = |a: P, b: P| {
            let d = ((b.0 - a.0).powi(2) + (b.1 - a.1).powi(2)).sqrt().max(1e-4);
            ((b.0 - a.0) / d, (b.1 - a.1) / d)
        };
        let (d0, d1) = (dir(c[1], c[0]), dir(c[n - 2], c[n - 1]));
        let (w0, w1) = (at(0), at(n - 1));
        let off = |p: P, d: P, k: f32| (p.0 + d.0 * k, p.1 + d.1 * k);
        let mut pc = vec![off(c[0], d0, w0), off(c[0], d0, w0 * 0.86), off(c[0], d0, w0 * 0.5)];
        let mut pw = vec![0.0, w0 * 0.5, w0 * 0.86];
        for (i, p) in c.iter().enumerate() {
            pc.push(*p);
            pw.push(at(i));
        }
        pc.extend([off(c[n - 1], d1, w1 * 0.5), off(c[n - 1], d1, w1 * 0.86), off(c[n - 1], d1, w1)]);
        pw.extend([w1 * 0.86, w1 * 0.5, 0.0]);
        self.taper(&pc, &pw)
    }
    pub fn add(&mut self, p: &Path) -> &mut Self {
        self.0.push_path(p);
        self
    }
    pub fn done(&mut self) -> Path {
        std::mem::take(&mut self.0).finish().unwrap_or_else(|| {
            let mut b = PathBuilder::new();
            b.move_to(-9e3, -9e3);
            b.line_to(-9e3, -8.999e3);
            b.line_to(-8.999e3, -9e3);
            b.close();
            b.finish().expect("fester Ersatzpfad")
        })
    }
}
pub fn blob(p: &[P]) -> Path {
    Pb::new().blob(p).done()
}
pub fn poly(p: &[P]) -> Path {
    Pb::new().poly(p).done()
}
pub fn edges(p: &[&[P]]) -> Path {
    Pb::new().edges(p).done()
}
pub fn oval(cx: f32, cy: f32, rx: f32, ry: f32) -> Path {
    Pb::new().oval(cx, cy, rx, ry).done()
}
pub fn taper(c: &[P], w: &[f32]) -> Path {
    Pb::new().taper(c, w).done()
}
pub fn limb(c: &[P], w: &[f32]) -> Path {
    Pb::new().limb(c, w).done()
}
pub fn line(p: &[P]) -> Path {
    Pb::new().line(p).done()
}
/// Halbform (rechte Seite, x ab Mitte) zu einer symmetrischen weichen Form spiegeln.
pub fn sym(cx: f32, half: &[P]) -> Vec<P> {
    let mut v: Vec<P> = half.iter().map(|p| (cx + p.0, p.1)).collect();
    v.extend(half.iter().rev().filter(|p| p.0.abs() > 0.01).map(|p| (cx - p.0, p.1)));
    v
}

// ---------------------------------------------------------------- Struktur

const N: usize = 256;
pub struct Noise {
    soft: Vec<f32>,
    brush: Vec<f32>,
}
pub fn noise() -> &'static Noise {
    static S: OnceLock<Noise> = OnceLock::new();
    S.get_or_init(|| {
        let layer = |seed: u64, cx: usize, cy: usize| -> Vec<f32> {
            let mut r = Rng::new(seed);
            let g: Vec<f32> = (0..cx * cy).map(|_| r.s()).collect();
            let sm = |t: f32| t * t * (3.0 - 2.0 * t);
            (0..N * N)
                .map(|i| {
                    let (x, y) = ((i % N) as f32 / N as f32 * cx as f32, (i / N) as f32 / N as f32 * cy as f32);
                    let (ix, iy) = (x as usize, y as usize);
                    let (fx, fy) = (sm(x.fract()), sm(y.fract()));
                    let v = |a: usize, b: usize| g[(b % cy) * cx + a % cx];
                    lerp(lerp(v(ix, iy), v(ix + 1, iy), fx), lerp(v(ix, iy + 1), v(ix + 1, iy + 1), fx), fy)
                })
                .collect()
        };
        let sum = |ls: &[(Vec<f32>, f32)]| -> Vec<f32> {
            (0..N * N).map(|i| ls.iter().map(|(l, w)| l[i] * w).sum()).collect()
        };
        let soft = sum(&[(layer(1, 5, 5), 0.6), (layer(2, 13, 13), 0.4), (layer(3, 32, 32), 0.3), (layer(4, 85, 85), 0.2)]);
        // schräge Pinselzüge: gestreckte Struktur, später verdreht abgetastet
        let brush = sum(&[(layer(5, 8, 32), 0.6), (layer(6, 16, 64), 0.45), (layer(7, 28, 128), 0.3)]);
        Noise { soft, brush }
    })
}
impl Noise {
    /// Versatz statt `floor`: Koordinaten bleiben weit über -65536.
    #[inline(always)]
    fn idx(v: f32) -> usize {
        (v + 65536.0) as u32 as usize & (N - 1)
    }
    #[inline(always)]
    pub fn soft(&self, x: f32, y: f32) -> f32 {
        self.soft[Self::idx(y) * N + Self::idx(x)]
    }
    #[inline(always)]
    pub fn brush(&self, x: f32, y: f32) -> f32 {
        // Drehung um etwa -35°, quer dazu ein zweiter Zug; Flecken wechseln die Richtung
        let (u, v) = (x * 0.8 - y * 0.6, x * 0.6 + y * 0.8);
        let a = self.brush[Self::idx(v) * N + Self::idx(u)];
        let b = self.brush[Self::idx(u) * N + Self::idx(v * 0.8)];
        let t = (0.5 + self.soft(x * 0.3 + 50.0, y * 0.3) * 1.6).clamp(0.0, 1.0);
        lerp(a, b, t)
    }
    /// Weich abgetastet, für große Flächen.
    pub fn smooth(&self, x: f32, y: f32) -> f32 {
        let (ix, iy) = (x.floor(), y.floor());
        let (fx, fy) = (x - ix, y - iy);
        let g = |a: f32, b: f32| self.soft[((b as i32) as usize & (N - 1)) * N + ((a as i32) as usize & (N - 1))];
        lerp(lerp(g(ix, iy), g(ix + 1., iy), fx), lerp(g(ix, iy + 1.), g(ix + 1., iy + 1.), fx), fy)
    }
}

// ---------------------------------------------------------------- Material

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Skin,
    Cloth,
    Leather,
    Metal,
    Hair,
    Bone,
    Wood,
}
#[derive(Clone, Copy, PartialEq)]
pub enum Tex {
    Plain,
    Chain,
    Scale(f32),
    Fur,
    Weave,
}
#[derive(Clone, Copy)]
pub struct Mat {
    pub kind: Kind,
    /// Rundungsradius der Wölbung (Zeicheneinheiten)
    pub round: f32,
    pub tex: Tex,
    /// Stärke des Kontaktschattens auf darunterliegende Teile
    pub ao: f32,
    pub outline: f32,
    pub evenodd: bool,
    /// zusätzliche Abdunklung (z. B. für Innenseiten)
    pub shade: f32,
    /// Einblenden von Punkt a (unsichtbar) nach b (voll): nahtloser Übergang in das Teil darunter
    pub fade: Option<(P, P)>,
}
impl Mat {
    const fn new(kind: Kind, round: f32) -> Mat {
        Mat { kind, round, tex: Tex::Plain, ao: 0.45, outline: 1.3, evenodd: false, shade: 0.0, fade: None }
    }
    pub fn skin(r: f32) -> Mat {
        Self::new(Kind::Skin, r)
    }
    pub fn cloth(r: f32) -> Mat {
        Self::new(Kind::Cloth, r)
    }
    pub fn leather(r: f32) -> Mat {
        Self::new(Kind::Leather, r)
    }
    pub fn metal(r: f32) -> Mat {
        Self::new(Kind::Metal, r)
    }
    pub fn hair(r: f32) -> Mat {
        Self::new(Kind::Hair, r).line(0.0)
    }
    pub fn bone(r: f32) -> Mat {
        Self::new(Kind::Bone, r)
    }
    pub fn wood(r: f32) -> Mat {
        Self::new(Kind::Wood, r)
    }
    pub fn tex(mut self, t: Tex) -> Mat {
        self.tex = t;
        self
    }
    pub fn ao(mut self, a: f32) -> Mat {
        self.ao = a;
        self
    }
    pub fn line(mut self, a: f32) -> Mat {
        self.outline = a;
        self
    }
    pub fn hole(mut self) -> Mat {
        self.evenodd = true;
        self
    }
    pub fn fade(mut self, a: P, b: P) -> Mat {
        self.fade = Some((a, b));
        self
    }
    pub fn shade(mut self, s: f32) -> Mat {
        self.shade = s;
        self
    }
}

/// Umgebungsspiegelung für Metall: Himmel hell, Horizont dunkel, kühler Widerschein von unten.
fn metal_lut() -> &'static [f32; 65] {
    static S: OnceLock<[f32; 65]> = OnceLock::new();
    S.get_or_init(|| {
        let k = [(0.0, 0.75), (0.14, 1.75), (0.26, 1.2), (0.42, 0.8), (0.58, 0.5), (0.7, 0.3), (0.84, 0.42), (1.0, 0.62)];
        std::array::from_fn(|i| {
            let t = i as f32 / 64.0;
            let j = k.iter().rposition(|p| p.0 <= t).unwrap_or(0).min(k.len() - 2);
            let u = (t - k[j].0) / (k[j + 1].0 - k[j].0);
            lerp(k[j].1, k[j + 1].1, u * u * (3.0 - 2.0 * u))
        })
    })
}

// ---------------------------------------------------------------- Ebene

/// Flache Farbebene eines Teils; Details landen nur innerhalb der Form.
pub struct Layer {
    pix: Pixmap,
    ts: Transform,
    /// Halb aufgelöste Hell-Dunkel-Ebene (rot = Schatten, grün = Licht), wird weichgezeichnet
    tone: Option<Pixmap>,
    /// Summe und Anzahl der gemalten Breiten, bestimmt die Weichheit
    tone_w: (f32, f32),
}
fn paint<'a>(shader: Shader<'a>, blend: BlendMode) -> Paint<'a> {
    Paint { shader, blend_mode: blend, anti_alias: true, ..Default::default() }
}
impl Layer {
    pub fn fill(&mut self, p: &Path, c: C, a: f32) {
        self.pix.fill_path(p, &paint(Shader::SolidColor(c.sk(a)), BlendMode::SourceAtop), FillRule::Winding, self.ts, None);
    }
    pub fn stroke(&mut self, p: &Path, w: f32, c: C, a: f32) {
        let s = Stroke { width: w, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Default::default() };
        self.pix.stroke_path(p, &paint(Shader::SolidColor(c.sk(a)), BlendMode::SourceAtop), &s, self.ts, None);
    }
    /// Weicher Farbfleck.
    pub fn soft(&mut self, x: f32, y: f32, rx: f32, ry: f32, c: C, a: f32) {
        self.soft_rot(x, y, rx, ry, 0.0, c, a);
    }
    #[allow(clippy::too_many_arguments)]
    pub fn soft_rot(&mut self, x: f32, y: f32, rx: f32, ry: f32, deg: f32, c: C, a: f32) {
        let ts = self.ts.pre_translate(x, y).pre_concat(Transform::from_rotate(deg)).pre_scale(rx, ry);
        if let (Some(sh), Some(p)) = (radial(c, a), PathBuilder::from_circle(0.0, 0.0, 1.0)) {
            self.pix.fill_path(&p, &paint(sh, BlendMode::SourceAtop), FillRule::Winding, ts, None);
        }
    }
    /// Verlauf über die ganze Form von `a` nach `b`.
    pub fn grad(&mut self, a: P, b: P, ca: (C, f32), cb: (C, f32)) {
        let st = vec![GradientStop::new(0.0, ca.0.sk(ca.1)), GradientStop::new(1.0, cb.0.sk(cb.1))];
        let g = LinearGradient::new(Point::from_xy(a.0, a.1), Point::from_xy(b.0, b.1), st, SpreadMode::Pad, self.ts);
        if let (Some(sh), Some(r)) = (g, tiny_skia::Rect::from_xywh(0.0, 0.0, self.pix.width() as f32, self.pix.height() as f32)) {
            self.pix.fill_rect(r, &paint(sh, BlendMode::SourceAtop), Transform::identity(), None);
        }
    }
    /// Weich auslaufender Schatten (`s` > 0) oder Lichtzug (`s` < 0) entlang einer Linie.
    pub fn tone(&mut self, pts: &[P], w: &[f32], s: f32) {
        if self.tone.is_none() {
            self.tone = Pixmap::new(self.pix.width() / 2 + 1, self.pix.height() / 2 + 1);
        }
        let Some(t) = &mut self.tone else { return };
        let c = if s > 0.0 { C(1., 0., 0.) } else { C(0., 1., 0.) };
        t.fill_path(&taper(pts, w), &paint(Shader::SolidColor(c.sk(s.abs())), BlendMode::SourceOver), FillRule::Winding, self.ts.post_scale(0.5, 0.5), None);
        let m = w.iter().fold(0.0f32, |a, b| a.max(*b));
        self.tone_w.0 += m;
        self.tone_w.1 += 1.0;
    }
    /// Stofffalte: weicher dunkler Zug mit heller Kante daneben.
    pub fn fold(&mut self, pts: &[P], w: f32, s: f32) {
        let ww = |f: f32| [0.0, w * f, w * 0.8 * f, 0.0];
        self.tone(&pts.iter().map(|p| (p.0 - w * 0.95, p.1 - w * 0.25)).collect::<Vec<_>>(), &ww(0.55), -0.42 * s.min(1.6));
        self.tone(pts, &ww(0.85), (0.52 * s).min(0.95));
        self.tone(pts, &ww(0.3), (0.5 * s).min(0.95));
    }
    /// Naht/Kante mit Tiefe.
    pub fn seam(&mut self, pts: &[P], w: f32) {
        let up: Vec<P> = pts.iter().map(|p| (p.0 - w * 0.5, p.1 - w * 0.9)).collect();
        self.stroke(&line(&up), w * 0.9, C(1.0, 0.95, 0.85), 0.22);
        self.stroke(&line(pts), w, C(0.02, 0.02, 0.04), 0.6);
    }
    /// Niete.
    pub fn stud(&mut self, x: f32, y: f32, r: f32, c: C) {
        self.fill(&oval(x + r * 0.25, y + r * 0.35, r * 1.25, r * 1.25), C(0., 0., 0.), 0.45);
        self.fill(&oval(x, y, r, r), c, 1.0);
        self.fill(&oval(x - r * 0.3, y - r * 0.35, r * 0.45, r * 0.45), c.light(0.75), 0.9);
    }
}
fn radial(c: C, a: f32) -> Option<Shader<'static>> {
    let st = vec![
        GradientStop::new(0.0, c.sk(a)),
        GradientStop::new(0.35, c.sk(a * 0.72)),
        GradientStop::new(0.7, c.sk(a * 0.2)),
        GradientStop::new(1.0, c.sk(0.0)),
    ];
    RadialGradient::new(Point::from_xy(0., 0.), 0.0, Point::from_xy(0., 0.), 1.0, st, SpreadMode::Pad, Transform::identity())
}

// ---------------------------------------------------------------- Leinwand

pub struct Cv {
    pub pix: Pixmap,
    pub ts: Transform,
    /// Umrechnung Pixel → Zeicheneinheiten (nur Ansicht, für stabile Struktur)
    inv: (f32, f32, f32),
}
impl Cv {
    pub fn new(w: u32, h: u32, scale: f32, ox: f32, oy: f32) -> Option<Cv> {
        Some(Cv {
            pix: Pixmap::new(w, h)?,
            ts: Transform::from_row(scale, 0.0, 0.0, scale, ox, oy),
            inv: (1.0 / scale, -ox / scale, -oy / scale),
        })
    }
    pub fn at(&mut self, p: P, deg: f32, sx: f32, sy: f32, f: impl FnOnce(&mut Cv)) {
        let old = self.ts;
        self.ts = old.pre_translate(p.0, p.1).pre_concat(Transform::from_rotate(deg)).pre_scale(sx, sy);
        f(self);
        self.ts = old;
    }
    fn unit(&self) -> f32 {
        (self.ts.sx * self.ts.sy - self.ts.kx * self.ts.ky).abs().sqrt()
    }
    /// Unbeleuchtete Form (Leuchten, Glas …).
    pub fn flat(&mut self, p: &Path, c: C, a: f32) {
        self.pix.fill_path(p, &paint(Shader::SolidColor(c.sk(a)), BlendMode::SourceOver), FillRule::Winding, self.ts, None);
    }
    pub fn stroke(&mut self, p: &Path, w: f32, c: C, a: f32) {
        let s = Stroke { width: w, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Default::default() };
        self.pix.stroke_path(p, &paint(Shader::SolidColor(c.sk(a)), BlendMode::SourceOver), &s, self.ts, None);
    }
    /// Additives Leuchten.
    pub fn glow(&mut self, x: f32, y: f32, rx: f32, ry: f32, c: C, a: f32) {
        self.soft(x, y, rx, ry, c, a, BlendMode::Screen);
    }
    #[allow(clippy::too_many_arguments)]
    pub fn soft(&mut self, x: f32, y: f32, rx: f32, ry: f32, c: C, a: f32, m: BlendMode) {
        let ts = self.ts.pre_translate(x, y).pre_scale(rx, ry);
        if let (Some(sh), Some(p)) = (radial(c, a), PathBuilder::from_circle(0.0, 0.0, 1.0)) {
            self.pix.fill_path(&p, &paint(sh, m), FillRule::Winding, ts, None);
        }
    }
    /// Einfaches Teil ohne eigene Details.
    pub fn plain(&mut self, p: &Path, c: C, m: Mat) {
        self.part(p, c, m, |_| {});
    }
    /// Form füllen, Details malen, beleuchten, auf die Figur legen.
    pub fn part(&mut self, path: &Path, col: C, m: Mat, detail: impl FnOnce(&mut Layer)) {
        let sc = self.unit();
        let Some(tp) = path.clone().transform(self.ts) else { return };
        let b = tp.bounds();
        let r = (m.round * sc).max(1.0);
        let off = (r * 0.35, r * 0.6);
        let pad = r * 1.5 + 2.0;
        let (cw, ch) = (self.pix.width() as i32, self.pix.height() as i32);
        let x0 = ((b.left() - pad) as i32).clamp(0, cw);
        let y0 = ((b.top() - pad) as i32).clamp(0, ch);
        let x1 = ((b.right() + pad + off.0) as i32 + 1).clamp(0, cw);
        let y1 = ((b.bottom() + pad + off.1) as i32 + 1).clamp(0, ch);
        // ganz außerhalb des Ausschnitts: nichts zu tun
        if x1 - x0 < 2 || y1 - y0 < 2 || b.right() < 0. || b.bottom() < 0. || b.left() > cw as f32 || b.top() > ch as f32 {
            return;
        }
        let (w, h) = ((x1 - x0) as usize, (y1 - y0) as usize);
        let Some(pix) = Pixmap::new(w as u32, h as u32) else { return };
        let mut l = Layer { pix, ts: self.ts.post_translate(-x0 as f32, -y0 as f32), tone: None, tone_w: (0.0, 0.0) };
        let rule = if m.evenodd { FillRule::EvenOdd } else { FillRule::Winding };
        l.pix.fill_path(path, &paint(Shader::SolidColor(col.sk(1.0)), BlendMode::SourceOver), rule, l.ts, None);
        detail(&mut l);
        if m.outline > 0.0 {
            // Kontur innen, dunkler Ton der Eigenfarbe
            l.stroke(path, m.outline * 2.0, col.mul(0.3).mix(C(0.05, 0.04, 0.08), 0.5), 0.62);
        }
        let soft = l.tone_w.0 / l.tone_w.1.max(1.0) * sc;
        self.light(&l.pix, l.tone.as_ref().map(|t| (t, soft)), (x0, y0), r, off, m);
    }

    fn light(&mut self, lay: &Pixmap, tone: Option<(&Pixmap, f32)>, org: (i32, i32), r: f32, off: (f32, f32), m: Mat) {
        let (w, h) = (lay.width() as usize, lay.height() as usize);
        let src = lay.data();
        // verkleinertes, weichgezeichnetes Höhenfeld
        let k = ((r / 3.0) as usize).clamp(1, 12);
        let (lw, lh) = (w.div_ceil(k) + 1, h.div_ceil(k) + 1);
        let mut hf = vec![0f32; lw * lh];
        for ly in 0..lh {
            let ys = (ly * k).min(h - 1);
            let ye = (ys + k).min(h);
            for lx in 0..lw {
                let xs = (lx * k).min(w - 1);
                let xe = (xs + k).min(w);
                let mut s = 0u32;
                for y in ys..ye {
                    let row = &src[(y * w + xs) * 4..(y * w + xe) * 4];
                    for px in row.as_chunks::<4>().0 {
                        s += px[3] as u32;
                    }
                }
                hf[ly * lw + lx] = s as f32 / (255 * (ye - ys) * (xe - xs)) as f32;
            }
        }
        let br = ((r / k as f32) * 0.62).round().max(1.0) as usize;
        let mut tmp = vec![0f32; lw * lh];
        for _ in 0..2 {
            blur_h(&hf, &mut tmp, lw, lh, br);
            blur_v(&tmp, &mut hf, lw, lh, br);
        }
        // Steigung normiert auf den Radius
        let g = (br as f32 * 2.0 + 1.0) * 0.5 * 1.75;
        let grid: Vec<[f32; 4]> = (0..lw * lh)
            .map(|i| {
                let (x, y) = (i % lw, i / lw);
                let v = |a: usize, b: usize| hf[b * lw + a];
                let gx = v((x + 1).min(lw - 1), y) - v(x.saturating_sub(1), y);
                let gy = v(x, (y + 1).min(lh - 1)) - v(x, y.saturating_sub(1));
                [-gx * g, -gy * g, hf[i], 0.0]
            })
            .collect();
        let tf = tone.map(|(t, soft)| {
            let (tw, th) = (t.width() as usize, t.height() as usize);
            let mut f: Vec<f32> = t.data().as_chunks::<4>().0.iter().map(|p| (p[1] as f32 * 0.55 - p[0] as f32) / 255.0).collect();
            let mut tmp = vec![0f32; tw * th];
            let r = (soft * 0.5 * 0.42).round().max(1.0) as usize;
            for _ in 0..2 {
                blur_h(&f, &mut tmp, tw, th, r);
                blur_v(&tmp, &mut f, tw, th, r);
            }
            (f, tw, th)
        });
        let nz = noise();
        let lut = metal_lut();
        let (iv, ix, iy) = self.inv;
        let ik = 1.0 / k as f32;
        let cw = self.pix.width() as usize;
        let y0 = org.1 as usize;
        let dst = &mut self.pix.data_mut()[y0 * cw * 4..(y0 + h) * cw * 4];
        // Material-Kennwerte: Pinselstärke, Glanz, Härte
        let (br_amp, spec, hard) = match m.kind {
            Kind::Skin => (0.045, 0.08, 0.80),
            Kind::Cloth => (0.11, 0.0, 1.0),
            Kind::Leather => (0.13, 0.20, 1.05),
            Kind::Metal => (0.10, 0.6, 1.0),
            Kind::Hair => (0.06, 0.16, 0.9),
            Kind::Bone => (0.10, 0.10, 1.0),
            Kind::Wood => (0.14, 0.06, 1.0),
        };
        let dim = 1.0 - m.shade;
        // Einblendung als lineare Funktion der Pixel: f = x * fgx + y * fgy + fg0
        let ramp = m.fade.map(|(a, b)| {
            let map = |p: P| {
                let mut q = tiny_skia::Point::from_xy(p.0, p.1);
                self.ts.map_point(&mut q);
                (q.x - org.0 as f32, q.y - org.1 as f32)
            };
            let (a, b) = (map(a), map(b));
            let (dx, dy) = (b.0 - a.0, b.1 - a.1);
            let q = 1.0 / (dx * dx + dy * dy).max(1e-3);
            (dx * q, dy * q, -(a.0 * dx + a.1 * dy) * q)
        });
        let ofx = (off.0 * ik, off.1 * ik);
        dst.chunks_exact_mut(cw * 4).enumerate().for_each(|(y, line)| {
            let fy = (y as f32 + 0.5) * ik - 0.5;
            let row = &src[y * w * 4..(y + 1) * w * 4];
            let drow = &mut line[org.0 as usize * 4..][..w * 4];
            let dy = (y as f32 + org.1 as f32) * iv + iy;
            // Beleuchtung in einem Punkt: Faktor je Kanal und Glanz
            let shade = |x: usize| -> [f32; 4] {
                let fx = (x as f32 + 0.5) * ik - 0.5;
                let dx = (x as f32 + org.0 as f32) * iv + ix;
                let gsm = sample_g(&grid, lw, lh, fx, fy);
                let (mut nx, mut ny) = (gsm[0], gsm[1]);
                let mut tone = nz.brush(dx * 1.6, dy * 1.6) * br_amp;
                if let Some((f, tw, th)) = &tf {
                    let crease = sample_h(f, *tw, *th, x as f32 * 0.5 - 0.25, y as f32 * 0.5 - 0.25);
                    tone += crease * 0.52;
                }
                match m.tex {
                    Tex::Plain => {}
                    Tex::Chain => {
                        // versetzte Ringe
                        let (cxs, cys) = (7.0, 5.0);
                        let ry = (dy / cys).floor();
                        let ox = if (ry as i32) & 1 == 0 { 0.0 } else { cxs * 0.5 };
                        let u = ((dx + ox) / cxs).rem_euclid(1.0) - 0.5;
                        let v = (dy / cys).rem_euclid(1.0) - 0.5;
                        let rad = (u * u * 4.4 + v * v * 3.4).sqrt();
                        let ring = 1.0 - ((rad - 0.72).abs() * 4.2).min(1.0);
                        tone += ring * 0.55 - 0.42;
                        nx += u * ring * 0.8;
                        ny += v * ring * 0.8;
                    }
                    Tex::Scale(sz) => {
                        let rh = sz * 0.62;
                        let ry = (dy / rh).floor();
                        // Schuppe der oberen Reihe überlappt die untere
                        let mut v = dy / rh - ry;
                        let mut row_i = ry as i32;
                        let uo = |ri: i32| ((dx / sz + if ri & 1 == 0 { 0.0 } else { 0.5 }).rem_euclid(1.0) - 0.5) * 2.0;
                        let mut u = uo(row_i);
                        let lim = 0.35 + 0.65 * (1.0 - u * u).max(0.0).sqrt();
                        if v > lim {
                            row_i += 1;
                            v -= 1.0;
                            u = uo(row_i);
                        }
                        let edge = (0.35 + 0.65 * (1.0 - u * u).max(0.0).sqrt()) - v;
                        tone += if edge < 0.16 { -0.32 } else { 0.16 - edge * 0.2 };
                        nx += u * 0.35;
                        ny += (v - 0.3) * 0.4;
                    }
                    Tex::Fur => {
                        let f = nz.brush(dx * 5.0 + dy * 2.6, dy * 1.4 - dx * 2.0);
                        tone += f * 0.42;
                        nx += f * 0.3;
                    }
                    Tex::Weave => {
                        let f = ((dx * 1.3).sin() * (dy * 1.3).sin()).abs();
                        tone += f * 0.14 - 0.07;
                    }
                }
                let inv = 1.0 / (nx * nx + ny * ny + 1.0).sqrt();
                let (nx, ny, nzv) = (nx * inv, ny * inv, inv);
                let blotch = nz.soft(dx * 0.9, dy * 0.9);
                // Licht von links oben
                let dot = nx * -0.52 + ny * -0.60 + nzv * 0.61;
                let mut v;
                let (sr, sg, sb);
                if m.kind == Kind::Metal {
                    let t = (0.42 + ny * 0.42 + nx * 0.26 + blotch * 0.05 + tone * 0.35).clamp(0.0, 1.0);
                    v = lut[(t * 64.0) as usize] + tone * 0.9 - blotch.max(0.0) * 0.12;
                    // kühler Schatten, warmes Licht
                    let c = (v - 0.55).clamp(-0.4, 0.6);
                    sr = 1.0 + c * 0.10;
                    sg = 1.0 + c * 0.03;
                    sb = 1.06 - c * 0.12;
                } else {
                    v = ((dot * hard + 0.18) * 1.08).clamp(0.0, 1.25);
                    v = 0.24 + v * 0.86 + tone + blotch * br_amp * 0.8;
                    let c = (v - 0.62).clamp(-0.5, 0.6);
                    if m.kind == Kind::Skin {
                        // durchscheinende, rötliche Schatten statt grauer
                        v = 0.20 + v * 0.82;
                        if v > 0.96 {
                            v = 0.96 + (v - 0.96) * 0.45;
                        }
                        let t = (0.95 - v).clamp(0.0, 0.5);
                        sr = 1.0 + c * 0.06 + t * 0.30;
                        sg = 1.0 + c * 0.05 - t * 0.04;
                        sb = 1.0 - c * 0.06 - t * 0.08;
                    } else {
                        sr = 1.0 + c * 0.16;
                        sg = 1.0 + c * 0.05;
                        sb = 1.04 - c * 0.20;
                    }
                }
                if m.kind == Kind::Hair {
                    // Haare haben keine Konturlinie, sondern dunkle Ränder
                    let e = ((gsm[2] - 0.45) * 3.2).clamp(0.0, 1.0);
                    v *= 0.66 + 0.34 * e;
                }
                v *= dim;
                let mut sp = 0.0;
                if spec > 0.0 {
                    // Halbvektor zwischen Licht und Blick
                    let hd = (nx * -0.29 + ny * -0.335 + nzv * 0.897).max(0.0);
                    let p2 = hd * hd;
                    let p4 = p2 * p2;
                    let p8 = p4 * p4;
                    let p16 = p8 * p8;
                    let e = if m.kind == Kind::Metal { p16 * p16 } else { p16 };
                    // auf flachen Flächen kein Dauerglanz
                    let bent = 1.0 - nzv * nzv;
                    sp = e * spec * (bent * 6.0).min(1.0) * 255.0 * dim * (1.0 + tone * 2.0);
                }
                [v * sr, v * sg, v * sb, sp]
            };
            // Weiche Flächen werden je zwei Pixel nur einmal beleuchtet
            let pair = m.tex == Tex::Plain && iv < 1.6;
            let (mut lit, mut lit_x) = ([0.0f32; 4], usize::MAX);
            let (mut ahead, mut ahead_x) = ([0.0f32; 4], usize::MAX);
            let (mut q, mut q_x) = (256u32, usize::MAX);
            for x in 0..w {
                let s = &row[x * 4..x * 4 + 4];
                let d = &mut drow[x * 4..x * 4 + 4];
                let a = s[3];
                let vis = match ramp {
                    None => 256,
                    Some((gx, gy, g0)) => {
                        let t = (x as f32 * gx + y as f32 * gy + g0).clamp(0.0, 1.0);
                        (t * t * (3.0 - 2.0 * t) * 256.0) as u32
                    }
                };
                if vis == 0 {
                    continue;
                }
                if a < 255 && d[3] > 0 && m.ao > 0.0 {
                    if q_x != x / 2 {
                        q_x = x / 2;
                        let fx = (x as f32 + 0.5) * ik - 0.5;
                        q = ((1.0 - sample_h(&hf, lw, lh, fx - ofx.0, fy - ofx.1) * m.ao) * 256.0) as u32;
                    }
                    let q = 256 - (((256 - q.min(256)) * vis) >> 8);
                    if q < 255 {
                        d[0] = ((d[0] as u32 * q) >> 8) as u8;
                        d[1] = ((d[1] as u32 * q) >> 8) as u8;
                        d[2] = ((d[2] as u32 * (q + 8).min(256)) >> 8) as u8;
                    }
                }
                if a == 0 {
                    continue;
                }
                if !pair {
                    lit = shade(x);
                } else if ahead_x == x {
                    lit = ahead;
                } else if x & 1 == 0 || lit_x != x - 1 {
                    // gerade Spalten rechnen, ungerade mitteln
                    lit = shade(x);
                } else {
                    ahead = shade(x + 1);
                    ahead_x = x + 1;
                    lit = std::array::from_fn(|i| (lit[i] + ahead[i]) * 0.5);
                }
                lit_x = x;
                let [vr, vg, vb, sp] = lit;
                let af = a as f32 / 255.0;
                let o = [
                    (s[0] as f32 * vr + sp * af).min(a as f32),
                    (s[1] as f32 * vg + sp * 0.95 * af).min(a as f32),
                    (s[2] as f32 * vb + sp * 0.86 * af).min(a as f32),
                ];
                let (o, a) = if vis < 256 {
                    (o.map(|v| v * vis as f32 / 256.0), ((a as u32 * vis) >> 8) as u8)
                } else {
                    (o, a)
                };
                if a == 255 {
                    d[0] = o[0].max(0.0) as u8;
                    d[1] = o[1].max(0.0) as u8;
                    d[2] = o[2].max(0.0) as u8;
                    d[3] = 255;
                } else {
                    let ia = 255 - a as u32;
                    for i in 0..3 {
                        d[i] = (o[i].max(0.0) as u32 + (d[i] as u32 * ia + 127) / 255).min(255) as u8;
                    }
                    d[3] = (a as u32 + (d[3] as u32 * ia + 127) / 255).min(255) as u8;
                }
            }
        });
    }
}

pub fn cores() -> usize {
    static CORES: OnceLock<usize> = OnceLock::new();
    *CORES.get_or_init(|| std::thread::available_parallelism().map_or(1, |n| n.get()).min(6))
}

/// Zeilenweise rechnen; große Flächen (`px` Pixel) auf mehrere Kerne verteilt.
pub fn par_rows(data: &mut [u8], stride: usize, px: usize, f: impl Fn(usize, &mut [u8]) + Sync) {
    let cores = cores();
    let rows = data.len() / stride;
    let n = (px / 14_000).min(cores).min(rows);
    if n < 2 {
        data.chunks_exact_mut(stride).enumerate().for_each(|(y, r)| f(y, r));
        return;
    }
    let step = rows.div_ceil(n);
    std::thread::scope(|s| {
        let mut parts = data.chunks_mut(step * stride).enumerate();
        let first = parts.next();
        for (i, part) in parts {
            let f = &f;
            s.spawn(move || part.chunks_exact_mut(stride).enumerate().for_each(|(y, r)| f(i * step + y, r)));
        }
        if let Some((_, part)) = first {
            part.chunks_exact_mut(stride).enumerate().for_each(|(y, r)| f(y, r));
        }
    });
}

#[inline]
fn cell(lw: usize, lh: usize, fx: f32, fy: f32) -> (usize, f32, f32) {
    let fx = fx.clamp(0.0, lw as f32 - 1.001);
    let fy = fy.clamp(0.0, lh as f32 - 1.001);
    let (ix, iy) = (fx as usize, fy as usize);
    (iy * lw + ix, fx - ix as f32, fy - iy as f32)
}
#[inline]
pub fn sample_h(g: &[f32], lw: usize, lh: usize, fx: f32, fy: f32) -> f32 {
    let (i, tx, ty) = cell(lw, lh, fx, fy);
    lerp(lerp(g[i], g[i + 1], tx), lerp(g[i + lw], g[i + lw + 1], tx), ty)
}
#[inline]
fn sample_g(g: &[[f32; 4]], lw: usize, lh: usize, fx: f32, fy: f32) -> [f32; 4] {
    let (i, tx, ty) = cell(lw, lh, fx, fy);
    let (a, b, c, d) = (g[i], g[i + 1], g[i + lw], g[i + lw + 1]);
    let (wa, wb, wc, wd) = ((1. - tx) * (1. - ty), tx * (1. - ty), (1. - tx) * ty, tx * ty);
    std::array::from_fn(|j| a[j] * wa + b[j] * wb + c[j] * wc + d[j] * wd)
}

pub fn blur_h(s: &[f32], d: &mut [f32], w: usize, h: usize, r: usize) {
    let n = 1.0 / (2 * r + 1) as f32;
    for y in 0..h {
        let s = &s[y * w..(y + 1) * w];
        let d = &mut d[y * w..(y + 1) * w];
        let mut a = s[0] * r as f32;
        for i in 0..=r {
            a += s[i.min(w - 1)];
        }
        for x in 0..w {
            d[x] = a * n;
            a += s[(x + r + 1).min(w - 1)] - s[x.saturating_sub(r)];
        }
    }
}
pub fn blur_v(s: &[f32], d: &mut [f32], w: usize, h: usize, r: usize) {
    let n = 1.0 / (2 * r + 1) as f32;
    let mut acc: Vec<f32> = s[..w].iter().map(|v| v * r as f32).collect();
    for i in 0..=r {
        let o = i.min(h - 1) * w;
        acc.iter_mut().zip(&s[o..o + w]).for_each(|(a, v)| *a += v);
    }
    for y in 0..h {
        d[y * w..(y + 1) * w].iter_mut().zip(&acc).for_each(|(d, a)| *d = a * n);
        let (p, q) = ((y + r + 1).min(h - 1) * w, y.saturating_sub(r) * w);
        for x in 0..w {
            acc[x] += s[p + x] - s[q + x];
        }
    }
}

// ---------------------------------------------------------------- Haare, Fell, Fasern

/// Strähnen zwischen Leitlinien. Jede Leitlinie läuft von der Wurzel zur Spitze.
pub struct Strands<'a> {
    pub guides: &'a [Vec<P>],
    pub n: usize,
    /// halbe Breite einer Strähne
    pub w: f32,
    pub jitter: f32,
    pub seed: u64,
}
impl Strands<'_> {
    fn one(&self, t: f32, r: &mut Rng, j: f32) -> Vec<P> {
        let g = self.guides;
        let f = t.clamp(0.0, 1.0) * (g.len() - 1) as f32;
        let i = (f as usize).min(g.len().saturating_sub(2));
        let b = &g[(i + 1).min(g.len() - 1)];
        let (jx, jl) = (r.s() * j, 1.0 + r.s() * 0.1 * (j / 5.0).min(1.0));
        let n = g[i].len();
        let r0 = lp(g[i][0], b[0], f - i as f32);
        (0..n)
            .map(|k| {
                let p = lp(g[i][k], b[k.min(b.len() - 1)], f - i as f32);
                let u = k as f32 / (n - 1) as f32;
                let q = (r0.0 + (p.0 - r0.0) * jl, r0.1 + (p.1 - r0.1) * jl);
                (q.0 + jx * u * u + r.s() * j * 0.18 * u, q.1)
            })
            .collect()
    }
    pub fn path(&self) -> Path {
        let mut r = Rng::new(self.seed);
        let mut b = Pb::new();
        for i in 0..self.n {
            let c = self.one((i as f32 + 0.5) / self.n as f32, &mut r, self.jitter);
            b.taper(&c, &[self.w * 0.25, self.w * 1.05, self.w * 0.85, self.w * 0.08]);
        }
        b.done()
    }
    /// Feine helle und dunkle Linien im Strähnenverlauf.
    pub fn texture(&self, l: &mut Layer, c: C, n: usize, w: f32) {
        let mut r = Rng::new(self.seed ^ 77);
        let mut p = [Pb::new(), Pb::new(), Pb::new()];
        for i in 0..n {
            let t = r.f();
            let s = self.one(t, &mut r, self.jitter * 0.7);
            let ww = w * r.r(0.6, 1.5);
            p[i % 3].taper(&s, &[ww * 0.3, ww, ww * 0.8, 0.0]);
        }
        l.fill(&p[0].done(), c.dark(0.72), 0.5);
        l.fill(&p[1].done(), c.light(0.28), 0.42);
        l.fill(&p[2].done(), c.dark(0.4), 0.45);
    }
}
impl Cv {
    pub fn strands(&mut self, s: &Strands, under: Option<&Path>, c: C, m: Mat) {
        let mut b = Pb::new();
        b.add(&s.path());
        if let Some(u) = under {
            b.add(u);
        }
        let n = (s.n * 2).clamp(12, 90);
        self.part(&b.done(), c, m, |l| s.texture(l, c, n, s.w * 0.32));
    }
}
