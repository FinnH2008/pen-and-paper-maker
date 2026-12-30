//! Hintergrund, Aura und Zusammenbau des Bildes.

use crate::appearance::*;
use crate::canvas::*;
use crate::item::bolt;
use crate::rig::*;
use crate::wear::{spec, Ctx};
use std::sync::Mutex;
use tiny_skia::{BlendMode, Pixmap};

/// Bildausschnitt: Maßstab und Verschiebung vom Zeichenraum in Pixel.
#[derive(Clone, Copy, PartialEq)]
pub struct View {
    pub w: u32,
    pub h: u32,
    pub scale: f32,
    pub ox: f32,
    pub oy: f32,
}

/// Figur in waagerechten Streifen auf mehreren Kernen. Jeder Streifen wird mit Überstand gemalt,
/// weil das Licht jeder Form von ihrer Umgebung abhängt; an den Nähten wird übergeblendet.
fn figure_bands(a: &Appearance, r: &Rig, q: &Pal, v: View, bands: u32) -> Option<Pixmap> {
    let margin = (r.u * v.scale * MARGIN) as u32 + 8;
    let n = bands.min(v.h / (margin * 2)).max(1);
    if n == 1 {
        return figure(a, r, q, v);
    }
    // Kopf und Oberkörper kosten am meisten: dort schmalere Streifen
    let full = v.h as f32 * 0.9 > (GROUND - r.top()) * v.scale;
    let cut = |i: u32| if n == 4 && full { v.h * [0, 27, 44, 63, 100][i as usize] / 100 } else { v.h * i / n };
    let range = |i: u32| (cut(i).saturating_sub(margin), (cut(i + 1) + margin).min(v.h));
    let work = |i: u32| {
        let (y0, y1) = range(i);
        figure(a, r, q, View { h: y1 - y0, oy: v.oy - y0 as f32, ..v })
    };
    let parts: Vec<Option<Pixmap>> = std::thread::scope(|s| {
        let work = &work;
        let rest: Vec<_> = (1..n).map(|i| s.spawn(move || work(i))).collect();
        let mut out = vec![work(0)];
        out.extend(rest.into_iter().map(|t| t.join().ok().flatten()));
        out
    });
    let mut out = Pixmap::new(v.w, v.h)?;
    let row = v.w as usize * 4;
    const FADE: u32 = 6;
    for (i, part) in parts.into_iter().enumerate() {
        let (part, i) = (part?, i as u32);
        let y0 = range(i).0;
        let from = if i == 0 { 0 } else { cut(i) - FADE };
        for y in from..cut(i + 1) + if i + 1 < n { FADE } else { 0 } {
            let src = &part.data()[(y - y0) as usize * row..][..row];
            let dst = &mut out.data_mut()[y as usize * row..][..row];
            if i > 0 && y < cut(i) + FADE {
                let t = (y - from) * 256 / (FADE * 2);
                for (d, s) in dst.iter_mut().zip(src) {
                    *d = ((*d as u32 * (256 - t) + *s as u32 * t) >> 8) as u8;
                }
            } else {
                dst.copy_from_slice(src);
            }
        }
    }
    Some(out)
}
/// Überstand der Streifen in Kopfhöhen.
const MARGIN: f32 = 0.45;

/// Malt nur die Figur auf durchsichtigen Grund.
fn figure(a: &Appearance, r: &Rig, q: &Pal, v: View) -> Option<Pixmap> {
    let mut cv = Cv::new(v.w, v.h, v.scale, v.ox, v.oy)?;
    let s = spec(a, q);
    let x = Ctx { a, r, q, s: &s };
    let cv = &mut cv;
    x.wings(cv);
    x.tail(cv);
    x.cloak_back(cv);
    x.in_head(cv, |cv| {
        x.hat_back(cv);
        x.hair_back(cv);
    });
    x.skirt_back(cv);
    x.legs(cv);
    x.torso(cv);
    x.skirt(cv);
    x.belt(cv);
    x.collar(cv, false);
    for g in &r.arms {
        x.arm_with_item(cv, g);
    }
    x.collar(cv, true);
    x.shoulders(cv);
    x.cloak_front(cv);
    x.in_head(cv, |cv| {
        x.horns(cv, true);
        x.ears(cv);
        x.head(cv);
        x.beard(cv);
        x.hair_front(cv);
        x.growth(cv);
        x.cat_ears(cv);
        if a.headgear != Headgear::Kapuze {
            x.horns(cv, false);
        }
        x.hat(cv);
        if a.headgear == Headgear::Kapuze {
            x.horns(cv, false);
        }
    });
    Some(std::mem::replace(&mut cv.pix, Pixmap::new(1, 1)?))
}

fn aura_color(a: &Appearance) -> C {
    match a.aura {
        Aura::Feuer => C(1.0, 0.42, 0.10),
        Aura::Eis => C(0.55, 0.85, 1.0),
        Aura::Gift => C(0.45, 0.95, 0.25),
        Aura::Licht => C(1.0, 0.82, 0.42),
        Aura::Schatten => C(0.36, 0.16, 0.55),
        Aura::Natur => C(0.45, 0.85, 0.35),
        Aura::Blut => C(0.85, 0.08, 0.12),
        Aura::Wind => C(0.70, 0.90, 0.88),
        _ => a.magic_color.into(),
    }
}

fn aura(cv: &mut Cv, a: &Appearance, r: &Rig, front: bool) {
    if a.aura == Aura::Keine || a.aura_strength <= 0.01 {
        return;
    }
    let c = aura_color(a);
    let k = a.aura_strength;
    let mut g = Rng::new(if front { 101 } else { 100 });
    let u = r.u;
    let (cx, top) = (r.cx, r.top());
    let hgt = GROUND - top;
    if !front {
        let m = if a.aura == Aura::Schatten { BlendMode::SourceOver } else { BlendMode::Screen };
        let gc = if a.aura == Aura::Schatten { C(0.05, 0.01, 0.10) } else { c };
        cv.soft(cx, top + hgt * 0.45, 2.5 * u, hgt * 0.62, gc, 0.62 * k, m);
        cv.soft(cx, top + hgt * 0.35, 1.5 * u, hgt * 0.42, c, 0.40 * k, BlendMode::Screen);
        cv.soft(cx, GROUND, 2.4 * u, 0.55 * u, c, 0.55 * k, BlendMode::Screen);
    }
    let n = |v: f32| (v * lerp(0.4, 1.3, k)) as usize;
    // vordere Funken nicht mitten ins Gesicht setzen
    let on_face = |x: f32, y: f32| front && (x - r.head.0).hypot(y - r.head.1) < 0.62 * u;
    let side = |g: &mut Rng| { let s = if g.chance(0.5) { 1.0 } else { -1.0 }; cx + s * g.r(0.7, 2.2) * u };
    match a.aura {
        Aura::Keine => {}
        Aura::Feuer | Aura::Schatten | Aura::Blut | Aura::Gift => {
            // Zungen vom Boden aufwärts, vorn nur niedrig
            let cnt = n(if front { 13.0 } else { 26.0 });
            for i in 0..cnt {
                let t = (i as f32 + g.f()) / cnt as f32 * 2.0 - 1.0;
                let x = cx + t * 2.0 * u;
                let h = g.r(0.45, if front { 0.95 } else { 2.9 }) * u * (1.15 - t.abs() * 0.55);
                let y = GROUND + g.r(0.0, 0.14) * u;
                let sw = g.s() * 0.13 * u;
                let w = (0.07 + 0.05 * h / u) * u * g.r(0.8, 1.3);
                let v = [(x, y), (x + sw * 0.4, y - h * 0.16), (x + sw, y - h * 0.38), (x - sw * 0.4, y - h * 0.68), (x + sw * 0.8, y - h)];
                let ws = |k: f32| [0.0, w * k, w * 0.86 * k, w * 0.4 * k, 0.0];
                let (o, m) = if a.aura == Aura::Schatten { (C(0.10, 0.03, 0.18), C(0.35, 0.12, 0.55)) } else { (c.mul(0.8), c.light(0.35)) };
                cv.flat(&taper(&v, &ws(1.6)), o, 0.16 * k + 0.04);
                cv.flat(&taper(&v, &ws(1.0)), o, 0.30 * k + 0.05);
                cv.flat(&taper(&v, &ws(0.5)), m, 0.42 * k + 0.05);
            }
            for _ in 0..n(26.0) {
                let (x, y) = (cx + g.s() * 2.3 * u, top + g.f() * hgt);
                if on_face(x, y) {
                    continue;
                }
                let s = g.r(1.2, 3.4);
                if a.aura == Aura::Gift {
                    cv.stroke(&oval(x, y, s * 1.8, s * 1.8), 1.0, c.light(0.4), 0.8);
                    cv.flat(&oval(x - s * 0.6, y - s * 0.6, s * 0.4, s * 0.4), C(1., 1., 1.), 0.8);
                } else {
                    cv.glow(x, y, s * 4., s * 4., c, 0.6);
                    cv.flat(&oval(x, y, s * 0.7, s), c.light(if a.aura == Aura::Feuer { 0.5 } else { 0.2 }), 0.9);
                }
            }
        }
        Aura::Eis => {
            for _ in 0..n(if front { 10.0 } else { 26.0 }) {
                let (x, y, s) = (cx + g.s() * 2.3 * u, top + g.f() * hgt, g.r(4., 11.));
                if on_face(x, y) {
                    continue;
                }
                let mut b = Pb::new();
                for j in 0..3 {
                    let t = j as f32 * std::f32::consts::FRAC_PI_3;
                    b.taper(&[(x - t.cos() * s, y - t.sin() * s), (x, y), (x + t.cos() * s, y + t.sin() * s)], &[0.2, 1.0, 0.2]);
                }
                cv.flat(&b.done(), c.light(0.6), 0.75);
            }
            if front {
                for i in 0..n(13.0) {
                    let x = cx + (i as f32 / 6.0 - 1.0) * 1.9 * u;
                    let h = g.r(0.12, 0.42) * u;
                    let x = x + g.s() * 0.12 * u;
                    let y = GROUND + g.r(0.02, 0.2) * u;
                    let p = taper(&[(x, y), (x + g.s() * 14., y - h)], &[0.055 * u, 0.0]);
                    cv.plain(&p, c.light(0.3), Mat::metal(0.05 * u).line(0.8));
                }
            }
        }
        Aura::Blitz => {
            for i in 0..n(if front { 2.0 } else { 7.0 }) {
                let (x, y) = (side(&mut g), top + g.r(0.0, 0.5) * hgt);
                let e = (x + g.s() * 0.9 * u, y + g.r(0.9, 2.4) * u);
                bolt(cv, (x, y), e, 130 + i as u64, 2.0, c);
                bolt(cv, lp((x, y), e, 0.5), (e.0 + g.s() * u, e.1 - 0.2 * u), 160 + i as u64, 1.1, c);
            }
        }
        Aura::Licht => {
            if !front {
                for i in 0..14 {
                    let t = (i as f32 + 0.5) / 14.0 * std::f32::consts::TAU;
                    let o = (cx, top + 0.6 * u);
                    let l = g.r(2.6, 4.6) * u;
                    let e = (o.0 + t.sin() * l, o.1 - t.cos() * l);
                    cv.flat(&taper(&[o, e], &[0.02 * u, 0.24 * u]), c.light(0.4), 0.09 * k + 0.02);
                }
            }
            for _ in 0..n(24.0) {
                let (x, y, s) = (cx + g.s() * 2.2 * u, top + g.f() * hgt, g.r(1.0, 2.8));
                if on_face(x, y) {
                    continue;
                }
                cv.glow(x, y, s * 5., s * 5., c, 0.6);
                cv.flat(&oval(x, y, s * 0.6, s * 0.6), C(1., 1., 0.9), 0.95);
            }
        }
        Aura::Natur => {
            for _ in 0..n(if front { 10.0 } else { 26.0 }) {
                let (x, y, t) = (cx + g.s() * 2.3 * u, top + g.f() * hgt, g.f() * std::f32::consts::TAU);
                if on_face(x, y) {
                    continue;
                }
                let s = g.r(7., 15.);
                let e = (x + t.cos() * s, y + t.sin() * s);
                let lc = c.mix(C(0.75, 0.6, 0.2), g.f() * 0.6).mul(g.r(0.6, 1.0));
                cv.plain(&taper(&[(x, y), lp((x, y), e, 0.5), e], &[0.3, s * 0.27, 0.]), lc, Mat::cloth(3.).line(0.7));
            }
            for _ in 0..n(14.0) {
                let (x, y) = (cx + g.s() * 2.3 * u, top + g.f() * hgt);
                if on_face(x, y) {
                    continue;
                }
                cv.glow(x, y, 9., 9., c, 0.8);
                cv.flat(&oval(x, y, 1.4, 1.4), C(1., 1., 0.8), 0.9);
            }
        }
        Aura::Arkan => {
            let y0 = top + hgt * 0.45;
            for (rr, w) in [(2.05f32, 2.4f32), (1.86, 1.2)] {
                // hinten der obere, vorn der untere Bogen
                let half: Vec<P> = (0..=24)
                    .map(|i| {
                        let t = i as f32 / 24.0 * std::f32::consts::PI + if front { 0.0 } else { std::f32::consts::PI };
                        (cx + t.cos() * rr * u, y0 + hgt * 0.40 + t.sin() * rr * 0.30 * u)
                    })
                    .collect();
                cv.stroke(&line(&half), w * 3.0, c, 0.25 * k);
                cv.stroke(&line(&half), w, c.light(0.5), 0.85 * k + 0.1);
            }
            for i in 0..n(12.0) {
                if (i % 2 == 0) == front {
                    let (x, y) = (side(&mut g), top + g.f() * hgt * 0.9);
                    cv.glow(x, y, 20., 20., c, 0.5);
                    glyph(cv, (x, y), g.r(5., 9.), i, c.light(0.5), 0.9);
                }
            }
        }
        Aura::Wind => {
            for i in 0..n(if front { 5.0 } else { 9.0 }) {
                let y = top + g.f() * hgt;
                let w = g.r(1.5, 2.3) * u;
                let v: Vec<P> = (0..=12)
                    .map(|j| {
                        let t = j as f32 / 12.0 * std::f32::consts::PI + if front { 0.0 } else { std::f32::consts::PI };
                        (cx + t.cos() * w, y + t.sin() * 0.36 * u - t.cos() * 0.16 * u + i as f32)
                    })
                    .collect();
                cv.flat(&taper(&v, &[0., 1.8, 2.8, 1.6, 0.]), c.light(0.5), 0.55 * k + 0.1);
            }
        }
        Aura::Sterne => {
            for _ in 0..n(if front { 18.0 } else { 46.0 }) {
                let (x, y, s) = (cx + g.s() * 2.4 * u, top + g.f() * hgt, g.r(1.5, 7.) * g.r(0.4, 1.0));
                if on_face(x, y) {
                    continue;
                }
                cv.glow(x, y, s * 2.4, s * 2.4, c, 0.6);
                let mut b = Pb::new();
                b.taper(&[(x - s, y), (x, y), (x + s, y)], &[0.1, s * 0.16, 0.1]);
                b.taper(&[(x, y - s * 1.3), (x, y), (x, y + s * 1.3)], &[0.1, s * 0.16, 0.1]);
                cv.flat(&b.done(), c.light(0.75), 0.95);
            }
        }
    }
}
fn glyph(cv: &mut Cv, k: P, s: f32, i: usize, c: C, a: f32) {
    let v: &[P] = match i % 4 {
        0 => &[(0., -1.), (0., 1.), (0.7, 0.4), (-0.6, -0.4), (0., -1.)],
        1 => &[(-0.6, 1.), (-0.6, -1.), (0.6, 0.), (-0.6, 0.4)],
        2 => &[(0., -1.), (0.7, 0.), (0., 1.), (-0.7, 0.), (0., -1.)],
        _ => &[(-0.6, -1.), (0.6, 1.), (0., 0.), (0.6, -1.), (-0.6, 1.)],
    };
    for w in v.windows(2) {
        cv.stroke(&line(&[(k.0 + w[0].0 * s, k.1 + w[0].1 * s), (k.0 + w[1].0 * s, k.1 + w[1].1 * s)]), 1.5, c, a);
    }
}

// ---------------------------------------------------------------- Hintergrund

fn background(kind: Background, v: View) -> Option<Pixmap> {
    if kind == Background::Keine {
        return Pixmap::new(v.w, v.h);
    }
    // Der Hintergrund ist beim Einstellen fast immer derselbe: letzten behalten.
    static LAST: Mutex<Vec<(Background, View, Pixmap)>> = Mutex::new(Vec::new());
    if let Ok(c) = LAST.lock() {
        if let Some(e) = c.iter().find(|e| e.0 == kind && e.1 == v) {
            return Some(e.2.clone());
        }
    }
    let p = paint_background(kind, v)?;
    if v.w as usize * v.h as usize <= 2_000_000 {
        if let Ok(mut c) = LAST.lock() {
            if c.len() >= 4 {
                c.remove(0);
            }
            c.push((kind, v, p.clone()));
        }
    }
    Some(p)
}

fn paint_background(kind: Background, v: View) -> Option<Pixmap> {
    use Background as B;
    // oben, Mitte, unten, Lichtfleck
    let (t, m, b, l, lx, ly) = match kind {
        B::Kerker => (C(0.05, 0.06, 0.08), C(0.13, 0.13, 0.15), C(0.07, 0.065, 0.07), C(0.50, 0.30, 0.13), 0.2, 0.3),
        B::Wald => (C(0.06, 0.12, 0.11), C(0.12, 0.21, 0.17), C(0.05, 0.08, 0.06), C(0.38, 0.50, 0.32), 0.42, 0.25),
        B::Taverne => (C(0.09, 0.055, 0.04), C(0.22, 0.13, 0.08), C(0.09, 0.055, 0.04), C(0.68, 0.38, 0.14), 0.75, 0.35),
        B::Gebirge => (C(0.14, 0.21, 0.29), C(0.40, 0.42, 0.44), C(0.15, 0.17, 0.18), C(0.78, 0.66, 0.50), 0.35, 0.36),
        B::Vulkan => (C(0.07, 0.03, 0.04), C(0.27, 0.09, 0.06), C(0.08, 0.03, 0.03), C(0.92, 0.36, 0.10), 0.5, 0.50),
        B::Mondnacht => (C(0.03, 0.05, 0.12), C(0.09, 0.15, 0.27), C(0.04, 0.06, 0.10), C(0.40, 0.52, 0.68), 0.76, 0.17),
        B::Turm => (C(0.05, 0.05, 0.11), C(0.13, 0.12, 0.24), C(0.07, 0.05, 0.09), C(0.30, 0.34, 0.66), 0.5, 0.28),
        B::Friedhof => (C(0.05, 0.08, 0.10), C(0.13, 0.21, 0.21), C(0.05, 0.07, 0.06), C(0.36, 0.50, 0.42), 0.3, 0.3),
        B::Tempel => (C(0.15, 0.12, 0.10), C(0.33, 0.27, 0.20), C(0.15, 0.115, 0.09), C(0.88, 0.74, 0.46), 0.5, 0.2),
        B::Winter => (C(0.21, 0.28, 0.36), C(0.44, 0.53, 0.60), C(0.52, 0.58, 0.63), C(0.78, 0.82, 0.84), 0.4, 0.3),
        B::Pergament => (C(0.67, 0.56, 0.39), C(0.74, 0.64, 0.46), C(0.62, 0.50, 0.33), C(0.88, 0.79, 0.60), 0.45, 0.4),
        _ => (C(0.05, 0.10, 0.12), C(0.10, 0.19, 0.21), C(0.05, 0.07, 0.085), C(0.23, 0.38, 0.39), 0.42, 0.32),
    };
    let nz = noise();
    let mut cv = Cv::new(v.w, v.h, v.scale, v.ox, v.oy)?;
    // Wolkiger Farbgrund grob berechnet, Pinselstruktur fein darüber
    let (w, h) = (v.w as usize, v.h as usize);
    let inv = 1.0 / v.scale;
    let st = 6usize;
    let (gw, gh) = (w / st + 2, h / st + 2);
    let grid: Vec<[f32; 3]> = (0..gw * gh)
        .map(|i| {
            let x = ((i % gw * st) as f32 - v.ox) * inv;
            let y = ((i / gw * st) as f32 - v.oy) * inv;
            let f = (y / H).clamp(0.0, 1.0);
            let mut c = if f < 0.55 { t.mix(m, f / 0.55) } else { m.mix(b, (f - 0.55) / 0.45) };
            let n = nz.smooth(x * 0.13 + 40.0, y * 0.10 + 9.0) + 0.6 * nz.smooth(x * 0.33, y * 0.26 + 70.0);
            let d = (((x / W - lx) / 0.62).powi(2) + ((y / H - ly) / 0.44).powi(2)).sqrt();
            let glow = (1.0 - d).max(0.0);
            c = c.mix(l, (glow * glow * 0.85 + n * 0.14 * glow.max(0.3)).clamp(0.0, 1.0));
            let k = 1.0 + n * 0.20;
            [c.0 * k * 255.0, c.1 * k * 255.0, c.2 * k * 255.0]
        })
        .collect();
    let data = cv.pix.data_mut();
    for y in 0..h {
        let (gy, fy) = (y / st, (y % st) as f32 / st as f32);
        let dy = (y as f32 - v.oy) * inv;
        for x in 0..w {
            let (gx, fx) = (x / st, (x % st) as f32 / st as f32);
            let i = gy * gw + gx;
            let dx = (x as f32 - v.ox) * inv;
            let br = 1.0 + nz.brush(dx * 0.55, dy * 0.55) * 0.10 + nz.brush(dx * 1.7 + 31., dy * 1.7) * 0.05;
            let o = (y * w + x) * 4;
            for j in 0..3 {
                let a = lerp(grid[i][j], grid[i + 1][j], fx);
                let q = lerp(grid[i + gw][j], grid[i + gw + 1][j], fx);
                data[o + j] = (lerp(a, q, fy) * br).clamp(0.0, 255.0) as u8;
            }
            data[o + 3] = 255;
        }
    }
    let mut g = Rng::new(kind.index() as u64 + 500);
    let floor = 800.0;
    let ground = |cv: &mut Cv, c: C, a: f32| {
        cv.soft(W / 2., GROUND + 40., 520., 130., c, a, BlendMode::SourceOver);
    };
    let far = -120.0;
    let cv = &mut cv;
    match kind {
        B::Nebel | B::Keine => {
            for _ in 0..7 {
                cv.soft(g.r(0., W), g.r(500., 940.), g.r(140., 260.), g.r(30., 60.), l, 0.16, BlendMode::Screen);
            }
        }
        B::Kerker => {
            // Mauerwerk mit Bogen und Fackeln
            for row in 0..14 {
                let y = row as f32 * 60.0 - 10.0;
                for i in -1..7 {
                    let x = i as f32 * 118. + if row % 2 == 0 { 0. } else { 58. } + g.s() * 6.;
                    let k = g.r(0.75, 1.25);
                    cv.plain(&poly(&[(x + 3., y + 3.), (x + 113., y + 4. + g.s() * 2.), (x + 112., y + 56.), (x + 4., y + 55.)]), m.mul(k * 1.05), Mat::wood(7.).ao(0.).line(1.2));
                }
            }
            cv.soft(W / 2., 420., 420., 520., C(0.02, 0.02, 0.04), 0.55, BlendMode::SourceOver);
            for x in [72.0f32, 572.] {
                cv.plain(&taper(&[(x, 330.), (x, 410.)], &[8., 5.]), C(0.25, 0.16, 0.1), Mat::wood(5.));
                cv.glow(x, 300., 230., 260., C(1., 0.5, 0.16), 0.55);
                for (s, c) in [(1.0f32, C(1., 0.45, 0.1)), (0.6, C(1., 0.8, 0.4))] {
                    cv.flat(&taper(&[(x, 335.), (x - 3., 335. - 34. * s), (x + 3., 335. - 82. * s)], &[9. * s, 14. * s, 0.]), c, 0.85);
                }
            }
            ground(cv, C(0.10, 0.09, 0.09), 0.9);
        }
        B::Wald => {
            for (k, n, w0) in [(0.75f32, 9usize, 13.0f32), (0.42, 6, 26.)] {
                for i in 0..n {
                    let x = (i as f32 + g.f()) / n as f32 * W * 1.1 - 20.;
                    if k < 0.5 && (x - W / 2.).abs() < 130. { continue; }
                    let w = w0 * g.r(0.7, 1.3);
                    let c = C(0.10, 0.16, 0.14).mul(k * 1.1);
                    let bx = x + g.s() * 34.;
                    cv.part(&taper(&[(bx, far), (x + g.s() * 14., 300.), (x, 700.), (x, floor + 70.)], &[w * 0.6, w * 0.8, w, w * 1.7]), c, Mat::wood(w * 0.8).ao(0.), |_| {});
                    for _ in 0..3 {
                        let y = g.r(40., 430.);
                        let s = if g.chance(0.5) { 1. } else { -1. };
                        cv.flat(&taper(&[(x, y), (x + s * 50., y - 34.), (x + s * g.r(80., 140.), y - g.r(40., 110.))], &[w * 0.32, w * 0.2, 0.]), c, 1.0);
                    }
                }
                cv.soft(W / 2., 560., 460., 260., l, 0.13, BlendMode::Screen);
            }
            for _ in 0..90 {
                let (x, y) = (g.r(-10., 650.), g.r(770., 940.));
                let h = g.r(14., 46.);
                cv.flat(&taper(&[(x, y), (x + g.s() * 8., y - h * 0.6), (x + g.s() * 18., y - h)], &[2.6, 1.8, 0.]), C(0.12, 0.2, 0.11).mul(g.r(0.5, 1.2)), 0.9);
            }
            ground(cv, C(0.05, 0.08, 0.05), 0.7);
        }
        B::Taverne => {
            for i in 0..9 {
                let x = i as f32 * 78. - 10.;
                cv.plain(&poly(&[(x, far), (x + 76., far), (x + 76., floor), (x, floor)]), m.mul(g.r(0.65, 1.05)), Mat::wood(5.).ao(0.));
            }
            // Regal mit Flaschen, Balken
            for y in [250.0f32, 390.] {
                for (x0, n) in [(20.0f32, 5usize), (470., 5)] {
                    for i in 0..n {
                        let x = x0 + 14. + i as f32 * 30.;
                        let c = [C(0.35, 0.12, 0.08), C(0.15, 0.3, 0.2), C(0.45, 0.32, 0.12), C(0.2, 0.2, 0.3)][g.below(4)];
                        let hh = g.r(34., 58.);
                        cv.plain(&edges(&[&[(x - 9., y), (x - 10., y - hh * 0.6), (x - 3.5, y - hh * 0.8), (x - 3.5, y - hh)], &[(x + 3.5, y - hh), (x + 3.5, y - hh * 0.8), (x + 10., y - hh * 0.6), (x + 9., y)]]), c, Mat::metal(5.).ao(0.));
                    }
                    cv.plain(&poly(&[(x0 - 8., y), (x0 + 158., y), (x0 + 158., y + 12.), (x0 - 8., y + 12.)]), m.mul(0.9), Mat::wood(4.));
                }
            }
            cv.plain(&poly(&[(-20., 96.), (660., 80.), (660., 124.), (-20., 140.)]), m.mul(0.6), Mat::wood(12.));
            cv.soft(W * 0.5, 480., 330., 500., C(0.05, 0.02, 0.01), 0.45, BlendMode::SourceOver);
            cv.glow(545., 330., 300., 320., C(1., 0.55, 0.2), 0.45);
            cv.glow(60., 200., 160., 180., C(1., 0.55, 0.2), 0.35);
            for i in 0..7 {
                let y = floor + i as f32 * 26.;
                cv.stroke(&line(&[(-20., y), (660., y)]), 2.0, C(0.02, 0.01, 0.), 0.6);
            }
        }
        B::Gebirge | B::Winter | B::Vulkan => {
            let sets: &[(f32, f32, f32)] = &[(430., 190., 0.95), (570., 170., 0.62), (700., 120., 0.36)];
            for (li, &(y0, amp, k)) in sets.iter().enumerate() {
                let mut v = vec![(-60., 1100.), (-60., y0)];
                let mut x = -40.0;
                while x < 700. {
                    let edge = ((x - W / 2.).abs() / 320.).min(1.);
                    v.push((x, y0 - amp * g.r(0.2, 1.0) * (0.55 + 0.6 * edge)));
                    x += g.r(34., 74.);
                }
                v.push((700., y0));
                v.push((700., 1100.));
                let c = match kind {
                    B::Winter => C(0.40, 0.48, 0.56).mul(0.55 + k * 0.6),
                    B::Vulkan => C(0.20, 0.09, 0.08).mul(0.3 + k * 0.7),
                    _ => C(0.33, 0.38, 0.44).mul(0.35 + k * 0.65),
                };
                let vv = v.clone();
                cv.part(&poly(&v), c, Mat::wood(16.).ao(0.0).line(0.6), |l0| {
                    for p in vv.windows(3) {
                        if p[1].1 < p[0].1 && p[1].1 < p[2].1 && kind != B::Vulkan && li < 2 {
                            // Schneekappe, so groß wie der Gipfel hergibt
                            let t = p[1];
                            let d = (p[0].1.min(p[2].1) - t.1) * 0.9;
                            if d < 24. {
                                continue;
                            }
                            let q = |x: f32, y: f32| (t.0 + x * d, t.1 + y * d);
                            let (e0, e1) = (lp(t, p[0], 0.62 * d / (p[0].1 - t.1)), lp(t, p[2], 0.62 * d / (p[2].1 - t.1)));
                            l0.fill(&poly(&[t, e0, q(-0.16, 0.44), q(-0.04, 0.66), q(0.08, 0.42), q(0.18, 0.60), e1]), C(0.85, 0.88, 0.92), 0.75);
                        }
                    }
                });
                cv.soft(W / 2., y0 + 90., 520., 110., l, 0.22, BlendMode::Screen);
            }
            if kind == B::Vulkan {
                for _ in 0..16 {
                    let (x, y) = (g.r(-20., 660.), g.r(740., 930.));
                    let mut v = vec![(x, y)];
                    for i in 1..5 {
                        v.push((x + i as f32 * g.r(14., 26.), y + g.s() * 13.));
                    }
                    cv.flat(&taper(&v, &[0., 7., 6., 0.]), C(1., 0.28, 0.05), 0.35);
                    cv.flat(&taper(&v, &[0., 2.4, 1.8, 0.]), C(1., 0.8, 0.35), 0.95);
                }
                cv.glow(W / 2., 900., 480., 260., C(1., 0.3, 0.06), 0.5);
                for _ in 0..50 {
                    cv.flat(&oval(g.r(0., W), g.r(0., 900.), 1.8, 1.8), C(1., 0.55, 0.2), g.r(0.3, 0.9));
                }
            }
            if kind == B::Winter {
                ground(cv, C(0.72, 0.77, 0.82), 0.95);
                for _ in 0..130 {
                    let s = g.r(1., 3.6);
                    cv.flat(&oval(g.r(0., W), g.r(-60., 960.), s, s), C(0.95, 0.97, 1.), g.r(0.25, 0.8));
                }
            } else {
                ground(cv, if kind == B::Vulkan { C(0.10, 0.045, 0.04) } else { C(0.16, 0.17, 0.16) }, 0.9);
            }
        }
        B::Mondnacht | B::Friedhof => {
            let moon = if kind == B::Mondnacht { (486., 165., 62.) } else { (180., 250., 44.) };
            for _ in 0..70 {
                let s = g.r(0.5, 1.7);
                cv.flat(&oval(g.r(0., W), g.r(-60., 560.), s, s), C(0.9, 0.93, 1.), g.r(0.3, 0.9));
            }
            cv.glow(moon.0, moon.1, 260., 260., l, 0.6);
            cv.part(&oval(moon.0, moon.1, moon.2, moon.2), C(0.86, 0.87, 0.80), Mat::bone(16.).line(0.), |l0| {
                for (x, y, s) in [(-20., -10., 15.), (16., 14., 20.), (8., -26., 10.), (-24., 24., 9.)] {
                    l0.soft(moon.0 + x, moon.1 + y, s, s, C(0.5, 0.54, 0.56), 0.6);
                }
            });
            for _ in 0..7 {
                cv.soft(g.r(0., W), g.r(120., 420.), g.r(120., 240.), g.r(14., 30.), t, 0.55, BlendMode::SourceOver);
            }
            if kind == B::Mondnacht {
                // Dächer der schlafenden Stadt
                for k in [0.85f32, 0.45] {
                    let mut x = -40.0;
                    while x < 680. {
                        let bw = g.r(56., 110.);
                        let y = lerp(690., 590., k) - g.r(0., 90.);
                        let c = C(0.10, 0.14, 0.22).mul(k);
                        cv.flat(&poly(&[(x, 1100.), (x, y), (x + bw / 2., y - g.r(40., 90.)), (x + bw, y), (x + bw, 1100.)]), c, 1.0);
                        for _ in 0..3 {
                            if g.chance(0.6) {
                                let (wx, wy) = (x + g.r(12., bw - 22.), y + g.r(16., 120.));
                                cv.flat(&poly(&[(wx, wy), (wx + 9., wy), (wx + 9., wy + 14.), (wx, wy + 14.)]), C(1., 0.72, 0.32), 0.8 * k + 0.1);
                                cv.glow(wx + 4., wy + 7., 24., 24., C(1., 0.6, 0.2), 0.35);
                            }
                        }
                        x += bw * 0.9;
                    }
                }
            } else {
                for i in 0..9 {
                    let near = i > 4;
                    let mut x = g.r(-10., 640.);
                    if near && (x - 320.).abs() < 170. { x = if x < 320. { x * 0.45 } else { 640. - (640. - x) * 0.45 }; }
                    let s = if near { 1.0 } else { 0.55 };
                    let y = if near { 850. } else { 740. };
                    let c = C(0.24, 0.28, 0.28).mul(if near { 0.9 } else { 0.65 });
                    let p = if i % 3 == 0 {
                        poly(&[(x - 9. * s, y), (x - 9. * s, y - 78. * s), (x - 36. * s, y - 78. * s), (x - 36. * s, y - 98. * s), (x - 9. * s, y - 98. * s), (x - 9. * s, y - 134. * s), (x + 9. * s, y - 134. * s), (x + 9. * s, y - 98. * s), (x + 36. * s, y - 98. * s), (x + 36. * s, y - 78. * s), (x + 9. * s, y - 78. * s), (x + 9. * s, y)])
                    } else {
                        edges(&[&[(x - 34. * s, y), (x - 34. * s, y - 66. * s), (x, y - 104. * s), (x + 34. * s, y - 66. * s), (x + 34. * s, y)]])
                    };
                    cv.plain(&p, c, Mat::wood(8. * s).ao(0.));
                }
                ground(cv, C(0.05, 0.08, 0.07), 0.9);
                for _ in 0..8 {
                    cv.soft(g.r(0., W), g.r(700., 900.), g.r(130., 240.), g.r(18., 40.), l, 0.22, BlendMode::Screen);
                }
            }
        }
        B::Turm => {
            // Bogenfenster mit Sternenhimmel, Bücherwände
            for (x0, x1) in [(-10.0f32, 128.0f32), (512., 650.)] {
                for r0 in 0..8 {
                    let y = 90. + r0 as f32 * 92.;
                    cv.flat(&poly(&[(x0, y - 80.), (x1, y - 80.), (x1, y), (x0, y)]), C(0.05, 0.035, 0.05), 0.9);
                    let mut x = x0 + 4.;
                    while x < x1 - 12. {
                        let (bw, bh) = (g.r(9., 18.), g.r(48., 74.));
                        let c = [C(0.35, 0.12, 0.12), C(0.14, 0.2, 0.36), C(0.36, 0.26, 0.12), C(0.16, 0.27, 0.2), C(0.26, 0.15, 0.32)][g.below(5)].mul(0.8);
                        cv.plain(&poly(&[(x, y), (x, y - bh), (x + bw - 1.5, y - bh), (x + bw - 1.5, y)]), c, Mat::leather(4.).ao(0.).line(0.8));
                        x += bw;
                    }
                    cv.plain(&poly(&[(x0, y), (x1, y), (x1, y + 11.), (x0, y + 11.)]), C(0.22, 0.14, 0.1), Mat::wood(4.));
                }
            }
            let win = |k: f32| edges(&[&[(320. - 128. * k, 620.), (320. - 128. * k, 250.), (320. - 92. * k, 250. - 108. * k), (320., 250. - 170. * k), (320. + 92. * k, 250. - 108. * k), (320. + 128. * k, 250.), (320. + 128. * k, 620.)]]);
            cv.plain(&win(1.13), C(0.27, 0.25, 0.32), Mat::wood(9.));
            cv.part(&win(1.0), C(0.07, 0.09, 0.24), Mat::cloth(10.).ao(0.).shade(0.05), |l0| {
                l0.soft(350., 260., 160., 210., C(0.30, 0.25, 0.62), 0.8);
                for _ in 0..60 {
                    let s = g.r(0.7, 2.2);
                    l0.fill(&oval(g.r(190., 450.), g.r(80., 620.), s, s), C(1., 1., 1.), g.r(0.4, 1.0));
                }
                for x in [277., 363.] {
                    l0.stroke(&line(&[(x, 60.), (x, 640.)]), 5., C(0.05, 0.05, 0.07), 1.0);
                }
                for y in [240., 400., 540.] {
                    l0.stroke(&line(&[(180., y), (460., y)]), 5., C(0.05, 0.05, 0.07), 1.0);
                }
            });
            cv.soft(W / 2., 500., 200., 420., C(0.02, 0.02, 0.06), 0.35, BlendMode::SourceOver);
            ground(cv, C(0.08, 0.06, 0.09), 0.95);
        }
        B::Tempel => {
            for (i, x) in [40.0f32, 168., 472., 600.].into_iter().enumerate() {
                let near = i == 0 || i == 3;
                let (w, k) = if near { (46., 1.0) } else { (28., 0.72) };
                let c = C(0.52, 0.45, 0.35).mul(k);
                cv.part(&poly(&[(x - w, far), (x + w, far), (x + w * 1.05, 830.), (x - w * 1.05, 830.)]), c, Mat::bone(w * 0.8).ao(0.), |l0| {
                    for j in -2..3 {
                        l0.fold(&[(x + j as f32 * w * 0.42, -140.), (x + j as f32 * w * 0.42, 400.), (x + j as f32 * w * 0.42, 860.)], w * 0.2, 1.0);
                    }
                });
                cv.plain(&poly(&[(x - w * 1.3, 800.), (x + w * 1.3, 800.), (x + w * 1.4, 842.), (x - w * 1.4, 842.)]), c, Mat::bone(8.));
            }
            for i in 0..5 {
                let x = 200. + i as f32 * 60.;
                cv.flat(&poly(&[(x, far), (x + 34., far), (x + 34. + (i as f32 - 2.) * 90., 900.), (x - 30. + (i as f32 - 2.) * 90., 900.)]), C(1., 0.86, 0.55), 0.07);
            }
            cv.glow(W / 2., 200., 330., 380., l, 0.4);
            ground(cv, C(0.24, 0.19, 0.14), 0.9);
        }
        B::Pergament => {
            for _ in 0..26 {
                let s = g.r(20., 90.);
                cv.soft(g.r(0., W), g.r(0., H), s, s * 0.8, C(0.45, 0.30, 0.15), 0.18, BlendMode::SourceOver);
            }
            let c = C(0.35, 0.22, 0.12);
            for r0 in [250.0f32, 236., 180.] {
                cv.stroke(&oval(320., 470., r0, r0), if r0 > 240. { 3. } else { 1.4 }, c, 0.35);
            }
            for i in 0..16 {
                let a = i as f32 / 16. * std::f32::consts::TAU;
                let ln = if i % 4 == 0 { 300. } else if i % 2 == 0 { 230. } else { 150. };
                cv.flat(&taper(&[(320., 470.), (320. + a.sin() * ln * 0.3, 470. - a.cos() * ln * 0.3), (320. + a.sin() * ln, 470. - a.cos() * ln)], &[1., if i % 4 == 0 { 16. } else { 8. }, 0.]), c, 0.22);
            }
        }
    }
    // Vignette
    let data = cv.pix.data_mut();
    for y in 0..h {
        let ny = (y as f32 / h as f32 * 2.0 - 1.0).abs();
        for x in 0..w {
            let nx = (x as f32 / w as f32 * 2.0 - 1.0).abs();
            let d = nx * nx * 0.55 + ny * ny * 0.45;
            let q = (256.0 * (1.0 - 0.62 * d * d)) as u32;
            let o = (y * w + x) * 4;
            for j in 0..3 {
                data[o + j] = ((data[o + j] as u32 * q) >> 8) as u8;
            }
        }
    }
    Some(std::mem::replace(&mut cv.pix, Pixmap::new(1, 1)?))
}

/// Streulicht des Hintergrunds für die Kantenbeleuchtung.
fn rim_color(a: &Appearance) -> (C, f32) {
    use Background as B;
    if a.aura != Aura::Keine && a.aura_strength > 0.05 {
        return (aura_color(a), 0.35 + 0.55 * a.aura_strength);
    }
    match a.background {
        B::Kerker | B::Taverne => (C(1.0, 0.55, 0.22), 0.5),
        B::Vulkan => (C(1.0, 0.36, 0.12), 0.75),
        B::Mondnacht | B::Turm => (C(0.45, 0.60, 1.0), 0.55),
        B::Tempel => (C(1.0, 0.82, 0.5), 0.5),
        B::Winter | B::Gebirge => (C(0.70, 0.85, 1.0), 0.5),
        B::Pergament => (C(0.9, 0.75, 0.5), 0.25),
        _ => (C(0.30, 0.65, 0.68), 0.55),
    }
}

/// Fertiges Bild in vormultipliziertem RGBA.
pub fn compose(a: &Appearance, v: View, r: &Rig) -> Option<Pixmap> {
    let q = Pal::new(a);
    let behind = || {
        let mut cv = Cv::new(1, 1, v.scale, v.ox, v.oy)?;
        cv.pix = background(a.background, v)?;
        aura(&mut cv, a, r, false);
        Some(cv.pix)
    };
    let cores = cores() as u32;
    let (fig, bg) = if cores > 1 {
        std::thread::scope(|s| {
            let t = s.spawn(behind);
            (figure_bands(a, r, &q, v, cores.min(4)), t.join().ok().flatten())
        })
    } else {
        (figure(a, r, &q, v), behind())
    };
    let fig = fig?;
    let mut cv = Cv::new(1, 1, v.scale, v.ox, v.oy)?;
    cv.pix = bg?;
    // Schatten am Boden
    let feet = (r.legs[1].toe.0 - r.legs[0].toe.0) * 0.5 + 0.55 * r.u;
    let light = if a.background == Background::Keine { 0.45 } else { 0.8 };
    cv.soft(r.cx + 14., GROUND + 5., feet * 1.25, 0.24 * r.u, C(0., 0., 0.02), light, BlendMode::SourceOver);

    let (w, h) = (v.w as usize, v.h as usize);
    let (rc, rk) = rim_color(a);
    // weichgezeichnete Deckung der Figur, versetzt abgetastet = Kantenlicht
    let f = fig.data();
    let k = ((2.2 * v.scale) as usize).clamp(1, 8);
    let (lw, lh) = (w / k + 2, h / k + 2);
    let mut al: Vec<f32> = (0..lw * lh)
        .map(|i| f[((i / lw * k).min(h - 1) * w + (i % lw * k).min(w - 1)) * 4 + 3] as f32 / 255.0)
        .collect();
    let mut tmp = vec![0f32; lw * lh];
    let br = ((3.2 * v.scale / k as f32).round() as usize).max(1);
    for _ in 0..2 {
        blur_h(&al, &mut tmp, lw, lh, br);
        blur_v(&tmp, &mut al, lw, lh, br);
    }
    let ik = 1.0 / k as f32;
    let sh = 4.6 * v.scale;
    let dst = cv.pix.data_mut();
    let inv = 1.0 / v.scale;
    let rim = [rc.0, rc.1, rc.2].map(|c| c * rk * 260.0);
    let top = r.top();
    par_rows(dst, w * 4, w * h / 4, |y, line| {
        let dy = (y as f32 - v.oy) * inv;
        // Gesicht im Licht, zu den Füßen hin dunkler und kühler
        let t = ((dy - top) / (GROUND - top)).clamp(0.0, 1.0);
        let br = 1.10 - 0.34 * t * t - 0.06 * t;
        let ch = [br, br * (1.0 - 0.02 * t), br * (1.0 + 0.05 * t)];
        for x in 0..w {
            let o = (y * w + x) * 4;
            let ap = f[o + 3];
            if ap == 0 {
                continue;
            }
            let mut c = [f[o] as f32 * ch[0], f[o + 1] as f32 * ch[1], f[o + 2] as f32 * ch[2]];
            // Kantenlicht von rechts hinten
            let e = 1.0 - sample_h(&al, lw, lh, (x as f32 + sh) * ik, (y as f32 - sh * 0.45) * ik);
            if e > 0.3 {
                let e = (e - 0.3) * 1.43;
                let e = e * e * ap as f32 / 255.0;
                for j in 0..3 {
                    c[j] += rim[j] * e * (1.0 - c[j] / 330.0).max(0.0);
                }
            }
            let ia = 255 - ap as u32;
            for j in 0..3 {
                let s = c[j].clamp(0.0, ap as f32) as u32;
                line[x * 4 + j] = (s + (line[x * 4 + j] as u32 * ia + 127) / 255).min(255) as u8;
            }
            line[x * 4 + 3] = (ap as u32 + (line[x * 4 + 3] as u32 * ia + 127) / 255).min(255) as u8;
        }
    });
    aura(&mut cv, a, r, true);
    Some(cv.pix)
}
