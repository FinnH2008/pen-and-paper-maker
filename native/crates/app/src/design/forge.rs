//! Die Schmiede: Alle Schmuckbilder werden beim Start aus Höhenfeldern gerechnet und beleuchtet.
//! Liegen eigene PNGs vor (siehe assets/ui/README.md), ersetzen sie das jeweilige Bild.
use super::math::*;
use egui::{Color32, ColorImage};
use std::f32::consts::TAU;

pub const BRASS: V3 = [0.86, 0.56, 0.2];

/// Rechnet ein Feld zeilenweise auf mehreren Kernen.
pub fn par<T: Send + Clone + Default>(w: usize, h: usize, f: impl Fn(usize, usize) -> T + Sync) -> Vec<T> {
    let mut out = vec![T::default(); w * h];
    let threads = std::thread::available_parallelism().map_or(2, |n| n.get()).min(8);
    let rows = h.div_ceil(threads).max(1);
    std::thread::scope(|s| {
        for (i, part) in out.chunks_mut(rows * w).enumerate() {
            let f = &f;
            s.spawn(move || {
                for (j, v) in part.iter_mut().enumerate() {
                    *v = f(j % w, i * rows + j / w);
                }
            });
        }
    });
    out
}

/// Punkt eines Reliefs: Höhe in Pixeln, Deckung, Material.
#[derive(Clone, Copy, Default)]
pub struct Px {
    h: f32,
    a: f32,
    /// 0 = Messing, 1 = Edelstein, 2 = Eisen
    m: u8,
}

impl Px {
    fn over(self, o: Px) -> Px {
        if o.a <= 0.0 {
            return self;
        }
        if self.a <= 0.0 || o.h >= self.h { Px { h: o.h, a: self.a.max(o.a), m: o.m } } else { Px { a: self.a.max(o.a), ..self } }
    }
}

/// Runder Stab: `d` = Abstand zur Mittellinie, `hw` = halbe Breite.
fn bead(d: f32, hw: f32, lift: f32) -> Px {
    let t = d.abs() / hw;
    Px { h: lift + hw * (1.0 - t * t).max(0.0).sqrt(), a: step(hw + 0.8, hw - 0.8, d.abs()), m: 0 }
}

/// Flache Platte mit gefaster Kante; `d` < 0 innen.
fn plate(d: f32, height: f32, bevel: f32) -> Px {
    Px { h: height * step(0.0, 1.0, (-d / bevel).clamp(0.0, 1.0)), a: step(0.8, -0.8, d), m: 0 }
}

pub(super) fn blur(src: &[f32], w: usize, h: usize, r: usize, wrap: bool) -> Vec<f32> {
    let idx = |v: isize, n: usize| if wrap { v.rem_euclid(n as isize) as usize } else { v.clamp(0, n as isize - 1) as usize };
    let mut a = src.to_vec();
    let mut b = vec![0.0; w * h];
    let k = 1.0 / (2 * r + 1) as f32;
    for _ in 0..2 {
        for y in 0..h {
            let row = &a[y * w..(y + 1) * w];
            let mut s: f32 = (-(r as isize)..=r as isize).map(|i| row[idx(i, w)]).sum();
            for x in 0..w {
                b[y * w + x] = s * k;
                s += row[idx((x + r + 1) as isize, w)] - row[idx(x as isize - r as isize, w)];
            }
        }
        for x in 0..w {
            let mut s: f32 = (-(r as isize)..=r as isize).map(|i| b[idx(i, h) * w + x]).sum();
            for y in 0..h {
                a[y * w + x] = s * k;
                s += b[idx((y + r + 1) as isize, h) * w + x] - b[idx(y as isize - r as isize, h) * w + x];
            }
        }
    }
    a
}

fn premul(c: V3, a: f32) -> Color32 {
    let a = a.clamp(0.0, 1.0);
    let s = |v: f32| (f32::from(display(v)) * a).round() as u8;
    Color32::from_rgba_premultiplied(s(c[0]), s(c[1]), s(c[2]), (a * 255.0).round() as u8)
}

fn image(w: usize, h: usize, px: Vec<Color32>) -> ColorImage {
    ColorImage::new([w, h], px)
}

/// Relief → beleuchtetes Metall mit Patina in den Vertiefungen und Schlagschatten.
fn cast(w: usize, h: usize, shadow: f32, f: impl Fn(f32, f32) -> Px + Sync) -> ColorImage {
    let px = par(w, h, |x, y| f(x as f32 + 0.5, y as f32 + 0.5));
    let heights: Vec<f32> = px.iter().map(|p| p.h * p.a).collect();
    let low = blur(&heights, w, h, 4, false);
    let mask: Vec<f32> = px.iter().map(|p| p.a).collect();
    let soft = blur(&mask, w, h, 5, false);
    let at = |x: isize, y: isize| heights[y.clamp(0, h as isize - 1) as usize * w + x.clamp(0, w as isize - 1) as usize];
    let out = par(w, h, |x, y| {
        let i = y * w + x;
        let p = px[i];
        let (xi, yi) = (x as isize, y as isize);
        let sh = if y >= 3 { soft[i - 3 * w] } else { soft[i] } * shadow * (1.0 - p.a);
        if p.a <= 0.0 {
            return Color32::from_black_alpha((sh * 255.0) as u8);
        }
        let grain = (noise(x as f32 * 0.21, y as f32 * 0.21, 4096, 5) - 0.5) * 0.35 + (hash(xi as i32, yi as i32, 9) - 0.5) * 0.12;
        let n = norm([at(xi - 1, yi) - at(xi + 1, yi) + grain, at(xi, yi + 1) - at(xi, yi - 1) + grain, 1.6]);
        let r = reflect([0.0, 0.0, -1.0], n);
        let cavity = ((low[i] - heights[i]) * 0.35 + 0.12).clamp(0.0, 1.0);
        let c = match p.m {
            1 => {
                // Cabochon: tiefes Glas mit Glanzpunkt
                let glow = (1.0 - n[2]).powi(2) * 1.6 + 0.12;
                add(mul([0.75, 0.06, 0.03], glow + 0.25 * dot(n, norm([0.5, -0.7, 0.4])).max(0.0)), mul(env(r), 0.5))
            }
            m => {
                let base = if m == 2 { [0.2, 0.2, 0.21] } else { BRASS };
                let spot = 0.82 + 0.3 * fbm(x as f32 / 512.0, y as f32 / 512.0, 9, 3, 31);
                let light = add(env(r), mul([0.2, 0.17, 0.13], n[2]));
                mix(mul(tint(light, base), spot), [0.012, 0.012, 0.008], cavity * 0.85)
            }
        };
        let c = premul(c, p.a);
        Color32::from_rgba_premultiplied(c.r(), c.g(), c.b(), c.a().saturating_add((sh * 255.0) as u8))
    });
    image(w, h, out)
}

/// Fensterrahmen 512 × 512, Ecken 96 px: Schiene, Zierlinie, Eckbeschlag mit Edelstein und Ranken.
pub fn window_frame() -> ColorImage {
    cast(512, 512, 0.75, |x, y| {
        let (u, v) = (x.min(512.0 - x), y.min(512.0 - y));
        let d = u.min(v);
        let cut = (u + v - 22.0) * std::f32::consts::FRAC_1_SQRT_2; // abgeschrägte Außenecke
        let d = d.min(cut);
        let mut p = bead(d - 14.0, 8.5, 0.0);
        p.h = p.h.min(6.0) - 2.6 * step(2.6, 0.6, (d - 14.0).abs());
        p = p.over(bead(d - 31.0, 2.2, 0.0));
        // Eckbeschlag: Raute auf Schild, Arme laufen entlang der Schiene aus
        let (a, b) = (u.max(v), u.min(v));
        let arm = 13.0 - 7.0 * step(34.0, 92.0, a);
        if a < 94.0 {
            p = p.over(Px { h: 3.0, ..plate((b.min(cut) - 14.0).abs() - arm, 9.0, 5.0) }.lift(plate((b.min(cut) - 14.0).abs() - arm, 9.0, 5.0)));
        }
        let c = 33.0;
        let raute = ((u - c).abs() + (v - c).abs() - 27.0) * std::f32::consts::FRAC_1_SQRT_2;
        p = p.over(plate(raute, 13.0, 5.0));
        p = p.over(bead(raute + 5.0, 1.6, 11.5));
        // Ranken: Ringe, die sich an den Beschlag schmiegen
        for (cx, cy) in [(66.0, 37.0), (37.0, 66.0)] {
            let q = ((u - cx).powi(2) + (v - cy).powi(2)).sqrt();
            p = p.over(bead(q - 9.0, 2.6, 4.0));
            p = p.over(Px { h: 6.0 + (3.6 - q).max(0.0), ..plate(q - 3.4, 3.0, 2.0) });
        }
        // Nieten am Ende der Arme
        for (cx, cy) in [(84.0, 14.0), (14.0, 84.0)] {
            let q = ((u - cx).powi(2) + (v - cy).powi(2)).sqrt();
            if q < 5.5 {
                p = p.over(bead(q, 4.6, 7.0));
            }
        }
        let q = ((u - c).powi(2) + (v - c).powi(2)).sqrt();
        p = p.over(bead(q - 12.0, 2.6, 13.0));
        if q < 11.0 {
            p = Px { h: 12.0 + (121.0 - q * q).max(0.0).sqrt() * 0.8, a: 1.0, m: 1 };
        }
        p
    })
}

impl Px {
    fn lift(self, o: Px) -> Px {
        Px { h: self.h + o.h, a: o.a, m: o.m }
    }
}

/// Umriss des Knopfs: Rechteck mit einwärts gerundeten Ecken (Maße in Pixeln der 96er-Vorlage).
pub const NOTCH: f32 = 15.0;

/// Knopfrahmen 256 × 96, Ecken 32 px.
pub fn button_frame() -> ColorImage {
    cast(256, 96, 0.7, |x, y| {
        let (u, v) = (x.min(256.0 - x), y.min(96.0 - y));
        let d = (u.min(v) - 1.5).min((u * u + v * v).sqrt() - NOTCH);
        let mut p = bead(d - 5.0, 4.4, 0.0);
        p = p.over(bead(d - 13.0, 1.5, 0.0));
        let q = ((u - 7.0).powi(2) + (v - 7.0).powi(2)).sqrt();
        if q < 7.0 {
            p = p.over(bead(q, 5.2, 1.0));
        }
        p
    })
}

type Seg = (f32, f32, f32, f32);
/// Runen aus geraden Kerben im Einheitsfeld (0..1, y nach unten).
const RUNES: [&[Seg]; 14] = [
    &[(0.3, 0.0, 0.3, 1.0), (0.3, 0.0, 0.8, 0.25), (0.3, 0.3, 0.8, 0.55)],
    &[(0.2, 0.0, 0.2, 1.0), (0.2, 0.0, 0.8, 0.3), (0.8, 0.3, 0.8, 1.0)],
    &[(0.3, 0.0, 0.3, 1.0), (0.3, 0.25, 0.75, 0.5), (0.75, 0.5, 0.3, 0.75)],
    &[(0.25, 0.0, 0.25, 1.0), (0.25, 0.0, 0.75, 0.22), (0.75, 0.22, 0.25, 0.48), (0.25, 0.48, 0.8, 1.0)],
    &[(0.8, 0.05, 0.25, 0.5), (0.25, 0.5, 0.8, 0.95)],
    &[(0.15, 0.0, 0.85, 1.0), (0.85, 0.0, 0.15, 1.0)],
    &[(0.2, 0.0, 0.2, 1.0), (0.8, 0.0, 0.8, 1.0), (0.2, 0.35, 0.8, 0.65)],
    &[(0.5, 0.0, 0.5, 1.0), (0.25, 0.35, 0.75, 0.65)],
    &[(0.5, 0.0, 0.5, 1.0), (0.5, 0.0, 0.15, 0.3), (0.5, 0.0, 0.85, 0.3)],
    &[(0.2, 0.0, 0.2, 1.0), (0.2, 0.0, 0.75, 0.22), (0.75, 0.22, 0.2, 0.48), (0.2, 0.48, 0.75, 0.74), (0.75, 0.74, 0.2, 1.0)],
    &[(0.2, 1.0, 0.2, 0.0), (0.2, 0.0, 0.5, 0.35), (0.5, 0.35, 0.8, 0.0), (0.8, 0.0, 0.8, 1.0)],
    &[(0.5, 0.0, 0.85, 0.35), (0.85, 0.35, 0.15, 1.0), (0.5, 0.0, 0.15, 0.35), (0.15, 0.35, 0.85, 1.0)],
    &[(0.15, 0.0, 0.15, 1.0), (0.85, 0.0, 0.85, 1.0), (0.15, 0.0, 0.85, 1.0), (0.85, 0.0, 0.15, 1.0)],
    &[(0.5, 0.0, 0.5, 1.0), (0.15, 0.0, 0.5, 0.4), (0.85, 0.0, 0.5, 0.4)],
];

fn seg(px: f32, py: f32, s: &Seg) -> f32 {
    let (dx, dy) = (s.2 - s.0, s.3 - s.1);
    let t = (((px - s.0) * dx + (py - s.1) * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
    ((px - s.0 - dx * t).powi(2) + (py - s.1 - dy * t).powi(2)).sqrt()
}

/// Abstand (in Pixeln) zur Rune im Ring: `n` Runen bei Radius `mid`, Höhe `size`.
fn rune_ring(a: f32, r: f32, n: usize, mid: f32, size: f32, seed: u32) -> f32 {
    let t = (a / TAU).rem_euclid(1.0) * n as f32;
    let k = t.floor();
    let x = (t - k - 0.5) * TAU / n as f32 * r / (size * 0.72) + 0.5;
    let y = (mid - r) / size + 0.5;
    let rune = RUNES[(hash(k as i32, n as i32, seed) * 13.99) as usize];
    rune.iter().map(|s| seg(x * 0.72, y, &(s.0 * 0.72, s.1, s.2 * 0.72, s.3))).fold(9.0, f32::min) * size
}

/// Äußerer Astrolabring mit eingravierten Runen, 768 × 768.
pub fn ring_outer() -> ColorImage {
    cast(768, 768, 0.6, |x, y| {
        let (dx, dy) = (x - 384.0, y - 384.0);
        let r = (dx * dx + dy * dy).sqrt();
        if !(270.0..380.0).contains(&r) {
            return Px::default();
        }
        let a = dy.atan2(dx);
        let mut p = plate((r - 326.0).abs() - 36.0, 7.0, 5.0);
        let rune = rune_ring(a, r, 24, 326.0, 38.0, 3);
        p.h -= 4.5 * step(4.0, 1.5, rune);
        let cell = ((a / TAU * 24.0).rem_euclid(1.0) - 0.5).abs() * TAU / 24.0 * r;
        let half = TAU / 48.0 * r;
        p.h -= 3.0 * step(2.4, 0.8, half - cell) * step(24.0, 20.0, (r - 326.0).abs());
        p = p.over(bead(r - 361.0, 5.0, 3.0)).over(bead(r - 291.0, 4.0, 3.0));
        for i in 0..8 {
            let t = i as f32 * TAU / 8.0;
            let q = ((dx - t.cos() * 361.0).powi(2) + (dy - t.sin() * 361.0).powi(2)).sqrt();
            if q < 13.0 {
                p = p.over(bead(q - 9.5, 2.6, 8.0));
                if q < 8.0 {
                    p = Px { h: 8.0 + (64.0 - q * q).max(0.0).sqrt() * 0.8, a: 1.0, m: 1 };
                }
            }
        }
        p
    })
}

/// Leuchtender Beschwörungskreis (weiß, zum Einfärben), 768 × 768.
pub fn circle() -> ColorImage {
    let px = par(768, 768, |x, y| {
        let (dx, dy) = (x as f32 + 0.5 - 384.0, y as f32 + 0.5 - 384.0);
        let r = (dx * dx + dy * dy).sqrt();
        let a = dy.atan2(dx);
        let mut d: f32 = 99.0;
        for ring in [368.0, 358.0, 300.0, 214.0, 208.0] {
            d = d.min((r - ring).abs());
        }
        d = d.min(rune_ring(a, r, 28, 329.0, 34.0, 7) + if (r - 329.0).abs() < 24.0 { 0.0 } else { 99.0 });
        // Siebenstern zwischen den Ringen
        for i in 0..7 {
            let (p, q) = (i as f32 / 7.0 * TAU - TAU / 4.0, (i + 3) as f32 / 7.0 * TAU - TAU / 4.0);
            d = d.min(seg(dx, dy, &(p.cos() * 300.0, p.sin() * 300.0, q.cos() * 300.0, q.sin() * 300.0)) + if r < 214.0 { 99.0 } else { 0.0 });
        }
        let v = step(2.2, 0.8, d) + 0.4 * (-d * 0.16).exp();
        let v = v.min(1.0) * step(383.0, 372.0, r);
        Color32::from_white_alpha((v * 255.0) as u8)
    });
    image(768, 768, px)
}

/// Weicher Lichtfleck, 128 × 128.
pub fn glow() -> ColorImage {
    let px = par(128, 128, |x, y| {
        let r = ((x as f32 - 63.5).powi(2) + (y as f32 - 63.5).powi(2)).sqrt() / 63.5;
        let v = (1.0 - r).max(0.0);
        Color32::from_white_alpha((v * v * (3.0 - 2.0 * v) * v.sqrt() * 255.0) as u8)
    });
    image(128, 128, px)
}

/// Kachelbarer Dunst, 256 × 256.
pub fn smoke() -> ColorImage {
    let px = par(256, 256, |x, y| {
        let (u, v) = (x as f32 / 256.0, y as f32 / 256.0);
        let q = fbm(u, v, 3, 3, 71);
        let n = fbm(u + q * 0.25, v + q * 0.18, 4, 5, 77);
        Color32::from_white_alpha((step(0.42, 0.85, n) * 255.0) as u8)
    });
    image(256, 256, px)
}

/// Dunkle Eichenbohlen, 512 × 512, kachelbar; Fugen waagerecht.
pub fn wood() -> ColorImage {
    let f = |x: usize, y: usize| -> (f32, V3) {
        let (u, v) = (x as f32 / 512.0, y as f32 / 512.0);
        let plank = (v * 4.0).floor() as i32;
        let ey = ((v * 4.0).fract().min(1.0 - (v * 4.0).fract())) * 128.0;
        let off = hash(plank, 3, 4);
        let bend = (fbm(u + off, v, 3, 3, 14 + plank as u32) - 0.5) * 0.12;
        let grain = fbm(u + off, (v + bend) * 1.0, 4, 2, 17) * 0.4 + noise(u * 6.0, (v + bend) * 96.0, 96 * 6, 19) * 0.35 + noise(u * 14.0, (v + bend) * 220.0, 220 * 14, 20) * 0.25;
        let seam = step(4.5, 1.0, ey);
        let c = mix([0.026, 0.0165, 0.0105], [0.082, 0.049, 0.026], grain);
        let c = mul(c, 0.75 + 0.5 * hash(plank, 9, 4));
        (grain * 3.0 - seam * 6.0, mix(c, [0.004, 0.003, 0.002], seam))
    };
    let field = par(512, 512, f);
    let at = |x: usize, y: usize| field[(y % 512) * 512 + x % 512].0;
    let px = par(512, 512, |x, y| {
        let n = norm([at(x + 511, y) - at(x + 1, y), at(x, y + 1) - at(x, y + 511), 3.0]);
        let r = reflect([0.0, 0.0, -1.0], n);
        premul(add(mul(field[y * 512 + x].1, 0.6 + 0.9 * dot(n, norm([-0.4, 0.8, 0.6]))), mul(env(r), 0.012)), 1.0)
    });
    image(512, 512, px)
}

/// Geprägtes dunkles Leder für Seitenleiste und Fenster, 256 × 256, kachelbar.
pub fn leather() -> ColorImage {
    let f = |x: usize, y: usize| -> f32 {
        let (u, v) = (x as f32 / 256.0, y as f32 / 256.0);
        let grain = 1.0 - 2.0 * (fbm(u, v, 40, 2, 3) - 0.5).abs();
        // Rautenprägung mit kleinen Sternen
        let (a, b) = ((u * 4.0 + v * 4.0).fract(), (u * 4.0 - v * 4.0 + 8.0).fract());
        let line = a.min(1.0 - a).min(b.min(1.0 - b)) * 45.0;
        let (sa, sb) = (a - 0.5, b - 0.5);
        let star = (sa.abs() * sb.abs()).sqrt() * 60.0 + (sa * sa + sb * sb).sqrt() * 14.0;
        grain * 1.1 - 1.1 * step(2.2, 0.5, line) - 0.9 * step(2.6, 1.2, star)
    };
    let field = par(256, 256, f);
    let at = |x: usize, y: usize| field[(y % 256) * 256 + x % 256];
    let px = par(256, 256, |x, y| {
        let n = norm([at(x + 255, y) - at(x + 1, y), at(x, y + 1) - at(x, y + 255), 2.2]);
        let l = 0.55 + 0.55 * dot(n, norm([-0.4, 0.75, 0.6]));
        let shade = 0.8 + 0.4 * fbm(x as f32 / 256.0, y as f32 / 256.0, 3, 4, 8);
        premul(mul([0.0105, 0.0142, 0.0132], l * shade), 1.0)
    });
    image(256, 256, px)
}

/// Altes Pergament, 512 × 512, kachelbar.
pub fn parchment() -> ColorImage {
    let px = par(512, 512, |x, y| {
        let (u, v) = (x as f32 / 512.0, y as f32 / 512.0);
        let cloud = fbm(u, v, 4, 5, 100);
        let fibre = fbm(u, v, 60, 3, 110);
        let stain = step(0.56, 0.75, fbm(u, v, 3, 5, 120));
        let c = mix([0.68, 0.55, 0.33], [0.86, 0.75, 0.52], cloud * 0.8 + fibre * 0.3);
        premul(mix(c, [0.5, 0.35, 0.17], stain * 0.45), 1.0)
    });
    image(512, 512, px)
}

/// Marmorierung der Würfel (R = Schlieren, G = Adern, B = Sprenkel), 256 × 256, kachelbar.
pub fn dice_marble() -> ColorImage {
    let px = par(256, 256, |x, y| {
        let (u, v) = (x as f32 / 256.0, y as f32 / 256.0);
        let q = fbm(u, v, 3, 4, 200);
        let r = fbm(u + 0.4 * q, v + 0.3 * q, 4, 5, 210);
        let vein = step(0.05, 0.0, (fbm(u + 0.3 * r, v - 0.2 * q, 3, 5, 220) - 0.5).abs());
        let speck = step(0.988, 1.0, hash(x as i32, y as i32, 230));
        let b = |t: f32| (t.clamp(0.0, 1.0) * 255.0) as u8;
        Color32::from_rgb(b(step(0.25, 0.75, r)), b(vein), b(speck))
    });
    image(256, 256, px)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rahmen_haben_die_dokumentierten_masse_und_eine_offene_mitte() {
        let f = window_frame();
        assert_eq!(f.resolution(), [512, 512]);
        assert_eq!(f.pixels()[256 * 512 + 256].a(), 0);
        assert!(f.pixels()[256 * 512 + 14].a() > 200, "Schiene");
        let b = button_frame();
        assert_eq!(b.resolution(), [256, 96]);
        assert_eq!(b.pixels()[48 * 256 + 128].a(), 0);
    }

    #[test]
    fn kacheln_gehen_nahtlos_ineinander() {
        for (name, img) in [("Holz", wood()), ("Leder", leather()), ("Pergament", parchment())] {
            let [w, h] = img.resolution();
            let diff = |a: Color32, b: Color32| i32::from(a.g()).abs_diff(i32::from(b.g()));
            let seam: u32 = (0..h).map(|y| diff(img.pixels()[y * w], img.pixels()[y * w + w - 1])).sum::<u32>() / h as u32;
            let inner: u32 = (0..h).map(|y| diff(img.pixels()[y * w + 100], img.pixels()[y * w + 101])).sum::<u32>() / h as u32;
            assert!(seam <= inner * 3 + 4, "{name}: Naht {seam}, innen {inner}");
        }
    }
}
