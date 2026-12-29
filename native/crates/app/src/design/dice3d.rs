//! Echte Würfelkörper: konvexe Polyeder, je Bildpunkt per Strahl getroffen und beleuchtet
//! (Marmorharz mit Messingkanten und eingelegten Ziffern). Ohne Grafikkarten-Tricks, damit es überall gleich aussieht.
use super::math::*;
use egui::{Color32, ColorImage};
use std::collections::HashMap;
use std::sync::{Arc, Mutex, OnceLock};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Kind {
    D4,
    D6,
    D8,
    D10,
    D12,
    D20,
}

struct Edge {
    n: V3,
    d: f32,
    /// 1 / Sinus des Flächenwinkels: macht aus dem Ebenenabstand den Abstand zur Kante
    k: f32,
}

struct Face {
    n: V3,
    right: V3,
    up: V3,
    center: V3,
    /// Inkreis der Fläche
    rad: f32,
    edges: Vec<Edge>,
    /// Ecken (Nummer, Richtung vom Mittelpunkt)
    corners: Vec<(usize, V3)>,
}

pub struct Body {
    inr: f32,
    faces: Vec<Face>,
    pub kind: Kind,
}

impl Body {
    fn new(kind: Kind) -> Body {
        let phi = std::f32::consts::GOLDEN_RATIO;
        let mut n: Vec<V3> = Vec::new();
        let signs = [-1.0f32, 1.0];
        let inr = match kind {
            Kind::D4 => {
                n = vec![[1.0, 1.0, 1.0], [1.0, -1.0, -1.0], [-1.0, 1.0, -1.0], [-1.0, -1.0, 1.0]];
                0.4
            }
            Kind::D6 => {
                for s in signs {
                    n.extend([[s, 0.0, 0.0], [0.0, s, 0.0], [0.0, 0.0, s]]);
                }
                0.62
            }
            Kind::D8 => {
                for a in signs {
                    for b in signs {
                        n.extend([[a, b, 1.0], [a, b, -1.0]]);
                    }
                }
                0.61
            }
            Kind::D10 => {
                for i in 0..10 {
                    let a = i as f32 * std::f32::consts::TAU / 10.0;
                    n.push([a.cos() * 0.75, if i % 2 == 0 { 0.662 } else { -0.662 }, a.sin() * 0.75]);
                }
                0.69
            }
            Kind::D12 => {
                for a in signs {
                    for b in signs {
                        n.extend([[0.0, a, b * phi], [a, b * phi, 0.0], [b * phi, 0.0, a]]);
                    }
                }
                0.8
            }
            Kind::D20 => {
                for a in signs {
                    for b in signs {
                        n.extend([[a, b, 1.0], [a, b, -1.0], [0.0, a / phi, b * phi], [a / phi, b * phi, 0.0], [b * phi, 0.0, a / phi]]);
                    }
                }
                0.81
            }
        };
        let n: Vec<V3> = n.into_iter().map(norm).collect();
        // Ecken = Schnittpunkte von je drei Ebenen, die in keiner anderen Ebene hinausragen
        let mut verts: Vec<V3> = Vec::new();
        for i in 0..n.len() {
            for j in i + 1..n.len() {
                for k in j + 1..n.len() {
                    let det = dot(n[i], cross(n[j], n[k]));
                    if det.abs() < 1e-3 {
                        continue;
                    }
                    let v = mul(add(add(cross(n[j], n[k]), cross(n[k], n[i])), cross(n[i], n[j])), inr / det);
                    if n.iter().all(|m| dot(*m, v) < inr + 1e-3) && verts.iter().all(|w| len(sub(*w, v)) > 1e-2) {
                        verts.push(v);
                    }
                }
            }
        }
        let faces = n
            .iter()
            .map(|&f| {
                let own: Vec<(usize, V3)> = verts.iter().copied().enumerate().filter(|(_, v)| dot(*v, f) > inr - 1e-2).collect();
                let center = mul(own.iter().fold([0.0; 3], |a, v| add(a, v.1)), 1.0 / own.len() as f32);
                let edges: Vec<Edge> = n
                    .iter()
                    .filter(|m| own.iter().filter(|v| dot(v.1, **m) > inr - 1e-2).count() == 2)
                    .map(|&m| Edge { n: m, d: inr, k: 1.0 / (1.0 - dot(m, f).powi(2)).sqrt() })
                    .collect();
                let up = match kind {
                    Kind::D6 => {
                        if f[1].abs() > 0.5 { [0.0, 0.0, -f[1]] } else { [0.0, 1.0, 0.0] }
                    }
                    // oben ist die Polspitze des Drachenvierecks
                    Kind::D10 => [0.0, f[1].signum(), 0.0],
                    _ => sub(own[0].1, center),
                };
                let up = norm(sub(up, mul(f, dot(up, f))));
                let rad = edges.iter().map(|e| (e.d - dot(e.n, center)) * e.k).fold(9.0, f32::min);
                let corners = own.iter().map(|(i, v)| (*i, sub(*v, center))).collect();
                Face { n: f, right: cross(up, f), up, center, rad, edges, corners }
            })
            .collect();
        Body { inr, faces, kind }
    }

    /// Ausrichtung, in der Fläche (W4: Spitze) `target` dem Betrachter das Ergebnis zeigt.
    pub fn facing(&self, target: usize, tilt: &M3) -> M3 {
        let (f, up) = if self.kind == Kind::D4 {
            let f = self.faces.iter().find(|f| f.corners.iter().any(|c| c.0 == target)).unwrap_or(&self.faces[0]);
            (f, f.corners.iter().find(|c| c.0 == target).map_or(f.up, |c| norm(c.1)))
        } else {
            let f = &self.faces[target.min(self.faces.len() - 1)];
            (f, f.up)
        };
        matmul(tilt, &[cross(up, f.n), up, f.n])
    }

    fn slots(&self) -> usize {
        self.faces.len()
    }
}

pub fn body(kind: Kind) -> &'static Body {
    static ALL: OnceLock<Vec<Body>> = OnceLock::new();
    let all = ALL.get_or_init(|| [Kind::D4, Kind::D6, Kind::D8, Kind::D10, Kind::D12, Kind::D20].map(Body::new).into());
    all.iter().find(|b| b.kind == kind).expect("Körper")
}

const GLYPH: usize = 96;

/// Ziffernbild: Deckung und weichgezeichnete Höhe für die Gravur.
pub struct Glyph {
    a: Vec<f32>,
    soft: Vec<f32>,
}

struct Pen(tiny_skia::PathBuilder);
impl skrifa::outline::OutlinePen for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to(x, -y);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to(x, -y);
    }
    fn quad_to(&mut self, a: f32, b: f32, x: f32, y: f32) {
        self.0.quad_to(a, -b, x, -y);
    }
    fn curve_to(&mut self, a: f32, b: f32, c: f32, d: f32, x: f32, y: f32) {
        self.0.cubic_to(a, -b, c, -d, x, -y);
    }
    fn close(&mut self) {
        self.0.close();
    }
}

fn draw_glyph(text: &str) -> Glyph {
    use skrifa::MetadataProvider;
    let font = skrifa::FontRef::new(include_bytes!("../../assets/fonts/barlow-semi-condensed-latin-700-normal.ttf")).expect("Schrift");
    let size = skrifa::instance::Size::new(64.0);
    let loc = skrifa::instance::LocationRef::default();
    let metrics = font.glyph_metrics(size, loc);
    let outlines = font.outline_glyphs();
    let mut all = tiny_skia::PathBuilder::new();
    let mut x = 0.0;
    for ch in text.chars() {
        let Some(id) = font.charmap().map(ch) else { continue };
        let mut pen = Pen(tiny_skia::PathBuilder::new());
        if let Some(g) = outlines.get(id) {
            let _ = g.draw(skrifa::outline::DrawSettings::unhinted(size, loc), &mut pen);
        }
        if let Some(p) = pen.0.finish().and_then(|p| p.transform(tiny_skia::Transform::from_translate(x, 0.0))) {
            all.push_path(&p);
        }
        x += metrics.advance_width(id).unwrap_or(30.0);
    }
    let mut a = vec![0.0; GLYPH * GLYPH];
    if let (Some(path), Some(mut pm)) = (all.finish(), tiny_skia::Pixmap::new(GLYPH as u32, GLYPH as u32)) {
        let b = path.bounds();
        // Punkt hinter 6 und 9 soll die Ziffer nicht aus der Mitte schieben
        let s = (76.0 / b.width()).min(70.0 / b.height());
        let t = tiny_skia::Transform::from_translate(-(b.left() + b.right()) / 2.0, -(b.top() + b.bottom()) / 2.0).post_scale(s, s).post_translate(48.0, 48.0);
        let paint = tiny_skia::Paint { anti_alias: true, ..Default::default() };
        pm.fill_path(&path, &paint, tiny_skia::FillRule::Winding, t, None);
        for (v, p) in a.iter_mut().zip(pm.pixels()) {
            *v = f32::from(p.alpha()) / 255.0;
        }
    }
    let soft = super::forge::blur(&a, GLYPH, GLYPH, 2, false);
    Glyph { a, soft }
}

fn glyph(text: &str) -> Arc<Glyph> {
    static CACHE: OnceLock<Mutex<HashMap<String, Arc<Glyph>>>> = OnceLock::new();
    let mut c = CACHE.get_or_init(Default::default).lock().unwrap();
    if c.len() > 600 {
        c.clear();
    }
    c.entry(text.to_owned()).or_insert_with(|| Arc::new(draw_glyph(text))).clone()
}

/// Ein Würfel mit Beschriftung; `target` ist die Fläche, die oben liegen soll.
#[derive(Clone)]
pub struct Die {
    pub kind: Kind,
    labels: Vec<Arc<Glyph>>,
    pub target: usize,
}

impl Die {
    fn with(kind: Kind, value: usize, label: impl Fn(usize) -> String) -> Die {
        let n = body(kind).slots();
        // Gegenüberliegende Flächen ergänzen sich wie beim echten Würfel
        let mut order = vec![0; n];
        if kind == Kind::D4 {
            order = (0..4).collect();
        } else {
            let faces = &body(kind).faces;
            let mut done = vec![false; n];
            let mut k = 0;
            for i in 0..n {
                if done[i] {
                    continue;
                }
                let j = (0..n).find(|&j| dot(faces[i].n, faces[j].n) < -0.999).unwrap_or(i);
                let v = (k * 7) % (n / 2);
                let (a, b) = if k % 2 == 0 { (v, n - 1 - v) } else { (n - 1 - v, v) };
                (order[i], order[j]) = (a, b);
                (done[i], done[j]) = (true, true);
                k += 1;
            }
        }
        let target = order.iter().position(|&v| v == value).unwrap_or(0);
        Die { kind, labels: order.iter().map(|&v| glyph(&label(v))).collect(), target }
    }

    /// Würfel mit `sides` Seiten, der `value` zeigt. Unübliche Seitenzahlen bekommen den nächstgrößeren Körper.
    pub fn new(sides: u32, value: i64) -> Die {
        let mark = |v: usize| if v == 6 || v == 9 { format!("{v}.") } else { v.to_string() };
        let kind = match sides {
            4 => Kind::D4,
            0..=6 => Kind::D6,
            7 | 8 => Kind::D8,
            9 | 10 => Kind::D10,
            11 | 12 => Kind::D12,
            _ => Kind::D20,
        };
        let n = body(kind).slots();
        if sides as usize == n {
            return Self::with(kind, (value - 1).clamp(0, n as i64 - 1) as usize, |i| if n > 6 { mark(i + 1) } else { (i + 1).to_string() });
        }
        let own = value;
        let mut d = Self::with(kind, 0, |i| (1 + (i as i64 * 13 + own) % i64::from(sides.max(1))).to_string());
        d.labels[d.target] = glyph(&value.to_string());
        d
    }

    /// Zehner- und Einerwürfel eines W100.
    pub fn percent(value: i64) -> [Die; 2] {
        let v = value.rem_euclid(100) as usize;
        [Self::with(Kind::D10, v / 10, |i| format!("{i}0")), Self::with(Kind::D10, v % 10, |i| i.to_string())]
    }

    pub fn fate(value: i64) -> Die {
        let sign = |v: i64| ["−", " ", "+"][(v.clamp(-1, 1) + 1) as usize];
        let mut d = Self::with(Kind::D6, 0, |i| sign(i as i64 / 2 - 1).into());
        d.labels[d.target] = glyph(sign(value));
        d
    }

    pub fn body(&self) -> &'static Body {
        body(self.kind)
    }

    pub fn facing(&self, tilt: &M3) -> M3 {
        self.body().facing(self.target, tilt)
    }
}

/// Aussehen: Harzfarbe, goldenes Leuchten (kritisch gut) und Glutrisse (kritisch schlecht), je 0..1.
#[derive(Clone, Copy)]
pub struct Look {
    pub color: V3,
    pub glow: f32,
    pub doom: f32,
}

impl Look {
    pub fn of(c: Color32) -> Look {
        // Goldgelb verschluckt die Messingziffern: stattdessen Obsidian mit Goldkanten
        if c.r() > 180 && c.g() > 145 && c.b() < 125 {
            return Look { color: [0.012, 0.03, 0.034], glow: 0.0, doom: 0.0 };
        }
        let mut v = [c.r(), c.g(), c.b()].map(|v| to_linear(f32::from(v) / 255.0));
        // Sattes, nicht zu helles Harz, damit die Messingziffern sich abheben
        let l = dot(v, [0.3, 0.55, 0.15]).max(0.004);
        v = mix([l, l, l], v, 1.35).map(|x| x.max(0.0));
        Look { color: mul(v, (0.13 / l).min(1.6)), glow: 0.0, doom: 0.0 }
    }
}

/// Oberfläche: gerechnete Marmorierung oder eigenes wuerfel.png.
pub struct Material {
    size: [usize; 2],
    px: Vec<V3>,
    own: bool,
}

impl Material {
    pub fn new(img: &ColorImage, own: bool) -> Material {
        let f = |v: u8| if own { to_linear(f32::from(v) / 255.0) } else { f32::from(v) / 255.0 };
        Material { size: img.resolution(), px: img.pixels().iter().map(|c| [f(c.r()), f(c.g()), f(c.b())]).collect(), own }
    }

    fn at(&self, u: f32, v: f32) -> V3 {
        let [w, h] = self.size;
        let (x, y) = (u.rem_euclid(1.0) * w as f32, v.rem_euclid(1.0) * h as f32);
        let (xi, yi) = (x as usize, y as usize);
        let (fx, fy) = (x - xi as f32, y - yi as f32);
        let p = |dx: usize, dy: usize| self.px[(yi + dy) % h * w + (xi + dx) % w];
        mix(mix(p(0, 0), p(1, 0), fx), mix(p(0, 1), p(1, 1), fx), fy)
    }
}

const CAM: f32 = 5.2;
/// Halbe Bildkante in Körpermaßen (Umkreis etwa 1,1).
pub const VIEW: f32 = 1.3;

struct Hit {
    /// Dicke entlang des Strahls; negativ = vorbei
    thick: f32,
    t: f32,
    face: usize,
}

fn trace(b: &Body, o: V3, d: V3) -> Hit {
    let (mut t0, mut t1, mut face) = (-1e9f32, 1e9f32, 0);
    for (i, f) in b.faces.iter().enumerate() {
        let dn = dot(f.n, d);
        let dist = b.inr - dot(f.n, o);
        if dn.abs() < 1e-6 {
            continue;
        }
        let t = dist / dn;
        if dn < 0.0 {
            if t > t0 {
                (t0, face) = (t, i);
            }
        } else if t < t1 {
            t1 = t;
        }
    }
    Hit { thick: t1 - t0, t: t0, face }
}

/// Rechnet ein Bild der Kantenlänge `size`.
pub fn render(die: &Die, rot: &M3, look: &Look, mat: &Material, size: usize) -> ColorImage {
    let b = die.body();
    let inv = transpose(rot);
    let eye = apply(&inv, [0.0, 0.0, CAM]);
    let ray = |x: f32, y: f32| {
        let s = 2.0 * VIEW / size as f32;
        norm(apply(&inv, [(x + 0.5) * s - VIEW, VIEW - (y + 0.5) * s, -CAM]))
    };
    let w = size + 1;
    let thick = super::forge::par(w, w, |x, y| trace(b, eye, ray(x as f32, y as f32)).thick.clamp(-4.0, 4.0));
    let px = super::forge::par(size, size, |x, y| {
        let f = thick[y * w + x];
        let grad = ((thick[y * w + x + 1] - f).powi(2) + (thick[(y + 1) * w + x] - f).powi(2)).sqrt().max(1e-5);
        let a = (0.5 + f / grad).clamp(0.0, 1.0);
        if a <= 0.0 {
            return Color32::TRANSPARENT;
        }
        let d = ray(x as f32, y as f32);
        let hit = trace(b, eye, d);
        let c = shade(die, b, rot, look, mat, eye, d, &hit);
        let s = |v: f32| (f32::from(display(v)) * a).round() as u8;
        Color32::from_rgba_premultiplied(s(c[0]), s(c[1]), s(c[2]), (a * 255.0).round() as u8)
    });
    ColorImage::new([size, size], px)
}

#[allow(clippy::too_many_arguments)]
fn shade(die: &Die, b: &Body, rot: &M3, look: &Look, mat: &Material, eye: V3, dir: V3, hit: &Hit) -> V3 {
    let f = &b.faces[hit.face];
    let p = add(eye, mul(dir, hit.t));
    let q = sub(p, f.center);
    let (u, v) = (dot(q, f.right), dot(q, f.up));
    // Kanten: gerundete Messingfassung
    const EDGE: f32 = 0.05;
    let mut near = 9.0f32;
    let mut n = f.n;
    for e in &f.edges {
        let dist = (e.d - dot(e.n, p)) * e.k;
        near = near.min(dist);
        if dist < EDGE {
            let t = 1.0 - dist.max(0.0) / EDGE;
            n = add(n, mul(e.n, t * t));
        }
    }
    let metal = step(EDGE + 0.006, EDGE - 0.006, near);
    let groove = step(EDGE + 0.03, EDGE + 0.004, near) * (1.0 - metal);

    // Ziffer
    let (mut ink, mut slope, mut rim) = (0.0, [0.0f32; 2], 0.0);
    let mut stamp = |g: &Glyph, u: f32, v: f32, up: (f32, f32), half: f32| {
        let (x, y) = ((u * up.1 - v * up.0) / half, (u * up.0 + v * up.1) / half);
        if x.abs() >= 0.98 || y.abs() >= 0.98 {
            return;
        }
        let (gx, gy) = ((x + 1.0) * 0.5 * (GLYPH - 2) as f32, (1.0 - y) * 0.5 * (GLYPH - 2) as f32);
        let (xi, yi) = (gx as usize, gy as usize);
        let (fx, fy) = (gx - xi as f32, gy - yi as f32);
        let bil = |m: &[f32]| {
            let i = yi * GLYPH + xi;
            lerp(lerp(m[i], m[i + 1], fx), lerp(m[i + GLYPH], m[i + GLYPH + 1], fx), fy)
        };
        ink = f32::max(ink, bil(&g.a));
        rim = f32::max(rim, bil(&g.soft));
        let i = yi.max(1) * GLYPH + xi.max(1);
        let (sx, sy) = (g.soft[i + 1] - g.soft[i - 1], g.soft[i + GLYPH] - g.soft[i - GLYPH]);
        // zurück in Flächenrichtungen drehen
        slope[0] += sx * up.1 - sy * up.0;
        slope[1] += -sx * up.0 - sy * up.1;
    };
    if b.kind == Kind::D4 {
        for (i, c) in &f.corners {
            let (cu, cv) = (dot(*c, f.right), dot(*c, f.up));
            let l = (cu * cu + cv * cv).sqrt();
            let up = (cu / l, cv / l);
            stamp(&die.labels[*i], u - cu * 0.44, v - cv * 0.44, up, f.rad * 0.5);
        }
    } else {
        let (half, dy) = match b.kind {
            Kind::D6 => (f.rad * 0.72, 0.0),
            Kind::D8 => (f.rad * 0.86, -0.02),
            Kind::D10 => (f.rad * 0.82, -0.03),
            Kind::D12 => (f.rad * 0.72, 0.0),
            _ => (f.rad * 0.84, -0.015),
        };
        stamp(&die.labels[hit.face], u, v - dy, (0.0, 1.0), half);
    }
    let ink = ink * (1.0 - metal);
    let gold = metal.max(ink);
    n = add(n, add(mul(f.right, slope[0] * 0.9 * (1.0 - metal)), mul(f.up, slope[1] * 0.9 * (1.0 - metal))));
    let n = apply(rot, norm(n));
    let d = apply(rot, dir);
    let r = reflect(d, n);
    let facing = (-dot(d, n)).clamp(0.0, 1.0);
    let light = env(r);

    // Harz: zwei Tiefen der Marmorierung, Licht schimmert durch dünne Stellen
    let seed = hit.face as f32 * 0.37;
    let view = apply(&[f.right, f.up, f.n], dir);
    let shift = (view[0] / view[2].min(-0.25) * 0.12, view[1] / view[2].min(-0.25) * 0.12);
    let resin = if mat.own {
        // eigener Stein, von innen in der Spielerfarbe durchleuchtet
        let stone = mat.at(u * 0.4 + seed, seed - v * 0.4);
        let deep = mat.at((u - shift.0) * 0.55 + seed * 1.7, (v - shift.1) * 0.55 - seed);
        let base = add(mul(stone, 2.2), mul(deep, 0.8));
        add(base, mul(look.color, 0.42 + 0.35 * dot(deep, [2.0, 2.0, 2.0]).min(1.0)))
    } else {
        let m = mat.at(u * 0.42 + seed, v * 0.42 + seed);
        let deep = mat.at((u - shift.0) * 0.6 + seed * 1.7, (v - shift.1) * 0.6 - seed);
        let base = mul(look.color, 0.16 + 0.95 * m[0]);
        let base = add(base, mul(look.color, deep[1] * 0.9));
        let base = add(base, mul(mix(look.color, [0.5, 0.45, 0.35], 0.6), m[1] * 0.35));
        add(base, mul([0.9, 0.75, 0.45], deep[2] * 0.5 * facing))
    };
    let key = dot(n, [-0.4915, 0.6881, 0.5338]).max(0.0);
    let fill = dot(n, [0.8207, -0.2565, 0.5129]).max(0.0);
    let lit = add(add(mul([1.75, 1.45, 1.05], key), mul([0.12, 0.3, 0.34], fill)), [0.24, 0.23, 0.24]);
    let thin = (-hit.thick.max(0.0) * 1.7).exp();
    let mut c = add(tint(resin, lit), mul(look.color, thin * 0.9));
    let fres = 0.045 + 0.7 * (1.0 - facing).powi(5);
    c = add(c, mul(light, fres * if mat.own { 0.8 } else { 1.15 }));
    c = mul(c, 1.0 - 0.75 * groove.max((rim - ink).clamp(0.0, 1.0) * 1.3).min(1.0));

    if look.doom > 0.0 {
        let m = mat.at(u * 0.8 + seed, v * 0.8 - seed);
        let crack = if mat.own { step(0.4, 0.8, m[0]) } else { m[1] };
        c = mix(c, mul(c, 0.25), look.doom * 0.8);
        c = add(c, mul([3.4, 0.55, 0.08], crack * look.doom));
        c = add(c, mul([0.5, 0.03, 0.01], look.doom * (1.0 - facing)));
    }
    if gold > 0.0 {
        let base = super::forge::BRASS;
        let bright = add(light, mul([0.42, 0.37, 0.3], 0.55 + 0.9 * key));
        let mut g = add(tint(bright, base), mul(base, ink * 0.28));
        if look.doom > 0.0 {
            g = mix(g, [1.5, 0.35, 0.1], look.doom * 0.55);
        }
        g = add(g, mul([2.6, 1.7, 0.6], look.glow * (0.35 + 0.65 * ink)));
        c = mix(c, g, gold);
    }
    if look.glow > 0.0 {
        c = add(c, mul([1.0, 0.62, 0.2], look.glow * (0.12 + 0.75 * (1.0 - facing))));
    }
    c
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn koerper_stimmen() {
        for (k, faces, corners, verts) in [(Kind::D4, 4, 3, 4), (Kind::D6, 6, 4, 8), (Kind::D8, 8, 3, 6), (Kind::D10, 10, 4, 12), (Kind::D12, 12, 5, 20), (Kind::D20, 20, 3, 12)] {
            let b = body(k);
            assert_eq!(b.faces.len(), faces);
            let all: std::collections::HashSet<usize> = b.faces.iter().flat_map(|f| f.corners.iter().map(|c| c.0)).collect();
            assert_eq!(all.len(), verts, "{k:?}");
            for f in &b.faces {
                assert_eq!((f.corners.len(), f.edges.len()), (corners, corners), "{k:?}");
            }
        }
    }

    #[test]
    fn das_gewuerfelte_ergebnis_liegt_oben() {
        let flat = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        for sides in [6u32, 8, 10, 12, 20, 3, 30] {
            for v in 1..=i64::from(sides) {
                let d = Die::new(sides, v);
                let hit = trace(d.body(), apply(&transpose(&d.facing(&flat)), [0.0, 0.0, CAM]), apply(&transpose(&d.facing(&flat)), [0.0, 0.0, -1.0]));
                assert_eq!(hit.face, d.target);
                let want = if sides > 6 && [6, 8, 10, 12, 20].contains(&sides) && (v == 6 || v == 9) { format!("{v}.") } else { v.to_string() };
                assert!(Arc::ptr_eq(&d.labels[hit.face], &glyph(&want)), "W{sides} {v}");
            }
        }
        let [z, e] = Die::percent(100);
        assert!(Arc::ptr_eq(&z.labels[z.target], &glyph("00")) && Arc::ptr_eq(&e.labels[e.target], &glyph("0")));
        let [z, e] = Die::percent(47);
        assert!(Arc::ptr_eq(&z.labels[z.target], &glyph("40")) && Arc::ptr_eq(&e.labels[e.target], &glyph("7")));
    }

    #[test]
    fn jede_zahl_kommt_genau_einmal_vor() {
        for sides in [6u32, 8, 10, 12, 20] {
            let all: std::collections::HashSet<usize> = (1..=i64::from(sides)).map(|v| Die::new(sides, v).target).collect();
            assert_eq!(all.len(), sides as usize);
        }
    }
}
