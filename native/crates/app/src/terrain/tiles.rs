//! Nahtlose Kacheltexturen (4×4 Zellen), Portierung der Generatoren aus js/map/textures.js.
use super::canvas::*;
use pnp_core::data::{terrain, Terrain};
use pnp_core::util::{hash_str, seeded};
use std::f32::consts::{PI, TAU};
use tiny_skia::*;

pub const SPAN: i32 = 4;

type Rng<'a> = dyn FnMut() -> f64 + 'a;

fn r01(rng: &mut Rng) -> f32 {
    rng() as f32
}

fn fbm(x: f32, y: f32, s: i32, mut f: i32, oct: i32) -> f32 {
    let (mut sum, mut amp, mut norm) = (0.0, 0.5, 0.0);
    for o in 0..oct {
        sum += amp * vnoise(x * f as f32, y * f as f32, s + o * 31, SPAN * f);
        norm += amp;
        amp *= 0.55;
        f *= 2;
    }
    sum / norm
}

#[derive(Default)]
struct Cell {
    f1: f32,
    f2: f32,
    id: f32,
    dx: f32,
    dy: f32,
}

fn worley(x: f32, y: f32, n: i32, seed: i32) -> Cell {
    let (xi, yi) = (x.floor() as i32, y.floor() as i32);
    let mut c = Cell { f1: 9.0, f2: 9.0, ..Cell::default() };
    for j in -1..=1 {
        for i in -1..=1 {
            let (gx, gy) = (xi + i, yi + j);
            let (wx, wy) = (gx.rem_euclid(n), gy.rem_euclid(n));
            let dx = x - (gx as f32 + 0.12 + 0.76 * hash2(wx, wy, seed));
            let dy = y - (gy as f32 + 0.12 + 0.76 * hash2(wx, wy, seed + 5));
            let d = (dx * dx + dy * dy).sqrt();
            if d < c.f1 {
                c.f2 = c.f1;
                c.f1 = d;
                c.id = hash2(wx, wy, seed + 9);
                c.dx = dx;
                c.dy = dy;
            } else if d < c.f2 {
                c.f2 = d;
            }
        }
    }
    c
}

/// Pixelweise füllen; `f(u, v, px, py)` mit u, v in Zellen.
fn pixels(cv: &mut Cv, res: f32, f: impl Fn(f32, f32, i32, i32) -> Rgb) {
    let (w, h) = (cv.pm.width() as i32, cv.pm.height() as i32);
    let d = cv.pm.data_mut();
    let mut i = 0;
    for y in 0..h {
        for x in 0..w {
            let c = f(x as f32 / res, y as f32 / res, x, y);
            d[i] = c.0.clamp(0.0, 255.0) as u8;
            d[i + 1] = c.1.clamp(0.0, 255.0) as u8;
            d[i + 2] = c.2.clamp(0.0, 255.0) as u8;
            d[i + 3] = 255;
            i += 4;
        }
    }
}

/// Addiert je Pixel einen Helligkeitswert (nur auf deckende Flächen).
fn shift(cv: &mut Cv, f: impl Fn(i32, i32) -> f32) {
    let w = cv.pm.width() as i32;
    for (i, px) in cv.pm.data_mut().as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let n = f(i as i32 % w, i as i32 / w);
        let a = px[3];
        for c in &mut px[..3] {
            *c = (f32::from(*c) + n).clamp(0.0, f32::from(a)) as u8;
        }
    }
}

fn grain(cv: &mut Cv, amount: f32, seed: i32) {
    shift(cv, |x, y| (hash2(x, y, seed) - 0.5) * amount);
}

/// Zeichnet an (x, y) und allen umlaufenden Kopien.
fn wrap(s: f32, x: f32, y: f32, r: f32, mut f: impl FnMut(f32, f32)) {
    let xs = [Some(0.0), (x - r < 0.0).then_some(s), (x + r > s).then_some(-s)];
    let ys = [Some(0.0), (y - r < 0.0).then_some(s), (y + r > s).then_some(-s)];
    for dx in xs.iter().flatten() {
        for dy in ys.iter().flatten() {
            f(x + dx, y + dy);
        }
    }
}

fn scatter(s: f32, rng: &mut Rng, count: f32, r: f32, mut f: impl FnMut(f32, f32, [f32; 4])) {
    for _ in 0..count.ceil() as i32 {
        let x = r01(rng) * s;
        let y = r01(rng) * s;
        let p = [r01(rng), r01(rng), r01(rng), r01(rng)];
        wrap(s, x, y, r, |a, b| f(a, b, p));
    }
}

/// Stein mit Fase: helle Kante oben/links, dunkle unten/rechts.
#[allow(clippy::too_many_arguments)]
fn block(cv: &mut Cv, x: f32, y: f32, w: f32, h: f32, fill: Color, bevel: f32, jit: f32, rng: &mut Rng) {
    let mut j = |v: f32| v + (r01(rng) - 0.5) * jit;
    let p = [(j(x), j(y)), (j(x + w), j(y)), (j(x + w), j(y + h)), (j(x), j(y + h))];
    let lerp = |a: (f32, f32), b: (f32, f32), k: f32| (a.0 + (b.0 - a.0) * k, a.1 + (b.1 - a.1) * k);
    let k = |a: (f32, f32), b: (f32, f32)| (bevel * 2.2 / (b.0 - a.0).hypot(b.1 - a.1).max(1.0)).min(0.45);
    let mut pb = PathBuilder::new();
    for i in 0..4 {
        let (a, b) = (p[i], p[(i + 1) % 4]);
        let s = lerp(a, b, k(a, b));
        let e = lerp(b, a, k(a, b));
        if i == 0 {
            pb.move_to(s.0, s.1);
        } else {
            pb.quad_to(a.0, a.1, s.0, s.1);
        }
        pb.line_to(e.0, e.1);
    }
    let s = lerp(p[0], p[1], k(p[0], p[1]));
    pb.quad_to(p[0].0, p[0].1, s.0, s.1);
    pb.close();
    cv.fill(pb.finish(), &fill_paint(fill));
    // Fase
    let bw = bevel.max(1.0);
    cv.line(&[(x + bw * 0.5, y + h - bw), (x + bw * 0.5, y + bw * 0.5), (x + w - bw, y + bw * 0.5)], rgba(255.0, 255.0, 255.0, 0.16), bw);
    cv.line(&[(x + w - bw * 0.5, y + bw), (x + w - bw * 0.5, y + h - bw * 0.5), (x + bw, y + h - bw * 0.5)], rgba(0.0, 0.0, 0.0, 0.28), bw);
}

/// Reihen aus Blöcken mit zufälligen Breiten, umlaufend.
fn courses(cv: &mut Cv, s: f32, rng: &mut Rng, rows: &[f32], min_w: f32, max_w: f32, mut draw: impl FnMut(&mut Cv, f32, f32, f32, f32, u32)) {
    let mut y = 0.0;
    for &h in rows {
        let mut widths = Vec::new();
        let mut sum = 0.0;
        while sum < s - min_w {
            let w = min_w + r01(rng) * (max_w - min_w);
            widths.push(w);
            sum += w;
        }
        let scale = s / sum;
        let mut x = r01(rng) * s;
        for raw in widths {
            let w = raw * scale;
            let seed = (rng() * 1e9) as u32;
            let bx = x.rem_euclid(s);
            draw(cv, bx, y, w, h, seed);
            if bx + w > s {
                draw(cv, bx - s, y, w, h, seed);
            }
            x += w;
        }
        y += h;
    }
}

#[allow(clippy::too_many_arguments)]
fn generate(tex: &str, cv: &mut Cv, s: f32, res: f32, [b, d, l]: [Rgb; 3], rng: &mut Rng, seed: u32) {
    let black = Rgb(0.0, 0.0, 0.0);
    let span = SPAN as f32;
    match tex {
        "grass" => {
            pixels(cv, res, |u, v, _, _| tone(b, d, l, (fbm(u, v, 1, 1, 4) - 0.5) * 2.6 + (vnoise(u * 8.0, v * 8.0, 2, 32) - 0.5) * 0.6));
            scatter(s, rng, 16.0 * 70.0, res * 0.14, |x, y, [a, c, e, _]| {
                let len = res * (0.05 + c * 0.08);
                let ang = -PI / 2.0 + (a - 0.5) * 1.8;
                let color = if e < 0.45 { mix(b, l, 0.4 + e) } else { mix(b, d, e) };
                cv.line(&[(x, y), (x + ang.cos() * len, y + ang.sin() * len)], col(color, 0.85), (res * 0.022).max(0.8));
            });
        }
        "tallgrass" => {
            pixels(cv, res, |u, v, _, _| tone(b, d, l, (fbm(u, v, 3, 1, 4) - 0.55) * 2.4));
            scatter(s, rng, 16.0 * 11.0, res * 0.4, |x, y, [a, c, _, _]| {
                cv.ellipse(x, y + res * 0.04, res * 0.14, res * 0.07, 0.0, rgba(10.0, 20.0, 5.0, 0.28));
                for k in 0..9 {
                    let ang = -PI / 2.0 + (k - 4) as f32 * 0.28 + (a - 0.5) * 0.5;
                    let len = res * (0.16 + hash2(k, (a * 999.0) as i32, 4) * 0.16);
                    let mut pb = PathBuilder::new();
                    pb.move_to(x, y);
                    pb.quad_to(x + ang.cos() * len * 0.6, y + ang.sin() * len * 0.8, x + ang.cos() * len * 1.15, y + ang.sin() * len * 0.75);
                    cv.stroke(pb.finish(), col(mix(d, l, 0.25 + hash2(k, (c * 999.0) as i32, 5) * 0.85), 1.0), (res * 0.028).max(0.9));
                }
            });
        }
        "leaves" => {
            pixels(cv, res, |u, v, _, _| tone(b, d, l, (fbm(u, v, 5, 1, 4) - 0.5) * 2.0 + (vnoise(u * 12.0, v * 12.0, 6, 48) - 0.5) * 0.8));
            let cols = [l, mix(l, Rgb(150.0, 100.0, 40.0), 0.6), mix(b, l, 0.4), Rgb(112.0, 76.0, 38.0), mix(d, b, 0.5), Rgb(128.0, 108.0, 48.0)];
            scatter(s, rng, 16.0 * 24.0, res * 0.16, |x, y, [a, c, e, _]| {
                let r = res * (0.055 + c * 0.05);
                let rot = a * TAU;
                cv.ellipse(x + res * 0.015, y + res * 0.025, r, r * 0.5, rot, rgba(0.0, 0.0, 0.0, 0.22));
                cv.ellipse(x, y, r, r * 0.5, rot, col(cols[((e * 6.0) as usize).min(5)], 0.93));
                let (cx, cy) = (rot.cos() * r, rot.sin() * r);
                cv.line(&[(x - cx, y - cy), (x + cx, y + cy)], rgba(30.0, 20.0, 5.0, 0.35), (res * 0.012).max(0.6));
            });
            scatter(s, rng, 16.0 * 2.0, res * 0.25, |x, y, [a, c, _, _]| {
                let (dx, dy) = ((a * TAU).cos() * res * 0.18, (a * TAU).sin() * res * 0.18);
                let mut pb = PathBuilder::new();
                pb.move_to(x - dx, y - dy);
                pb.quad_to(x + dy * (c - 0.5), y - dx * (c - 0.5), x + dx, y + dy);
                cv.stroke(pb.finish(), rgba(48.0, 32.0, 14.0, 0.7), (res * 0.022).max(0.8));
            });
        }
        "dirt" => {
            pixels(cv, res, |u, v, _, _| tone(b, d, l, (fbm(u, v, 7, 1, 5) - 0.5) * 2.4 + (vnoise(u * 16.0, v * 16.0, 8, 64) - 0.5) * 0.7));
            scatter(s, rng, 16.0 * 9.0, res * 0.1, |x, y, [a, c, e, _]| {
                let r = res * (0.018 + c * c * 0.05);
                cv.ellipse(x + r * 0.4, y + r * 0.5, r, r * 0.75, a * 3.0, rgba(0.0, 0.0, 0.0, 0.28));
                cv.ellipse(x, y, r, r * 0.75, a * 3.0, col(mix(b, l, e), 1.0));
                cv.ellipse(x - r * 0.3, y - r * 0.3, r * 0.4, r * 0.25, a * 3.0, col(l, 0.6));
            });
            grain(cv, 16.0, 9);
        }
        "gravel" => {
            pixels(cv, res, |u, v, _, _| mix(b, d, 0.45 + (fbm(u, v, 11, 2, 4) - 0.5)));
            scatter(s, rng, 16.0 * 62.0, res * 0.14, |x, y, [a, c, e, f]| {
                let r = res * (0.035 + c * c * 0.055);
                cv.ellipse(x + r * 0.25, y + r * 0.45, r, r * 0.8, a * 3.0, rgba(30.0, 22.0, 10.0, 0.35));
                cv.ellipse(x, y, r, r * (0.6 + f * 0.3), a * 3.0, col(tone(b, d, l, (e - 0.45) * 1.6), 1.0));
                cv.ellipse(x - r * 0.25, y - r * 0.3, r * 0.45, r * 0.3, a * 3.0, rgba(255.0, 250.0, 235.0, 0.22));
            });
        }
        "sand" => {
            pixels(cv, res, |u, v, _, _| {
                let wob = fbm(u, v, 13, 1, 4) * 3.2;
                let rip = ((v * 2.5 + u * 0.5 + wob) * TAU).sin() * 0.5 + 0.5;
                tone(b, d, l, (fbm(u, v, 14, 1, 4) - 0.5) * 1.3 + rip.powi(3) * 0.5 - 0.16)
            });
            grain(cv, 22.0, 15);
        }
        "snow" => {
            pixels(cv, res, |u, v, _, _| {
                let a = fbm(u, v, 17, 1, 5);
                let e = fbm(u + 0.12, v + 0.16, 17, 1, 5);
                tone(b, d, l, (e - a) * 7.0 + (a - 0.5) * 0.9 + 0.12)
            });
            scatter(s, rng, 16.0 * 10.0, 3.0, |x, y, [a, ..]| cv.ellipse(x, y, res * 0.011, res * 0.011, 0.0, rgba(255.0, 255.0, 255.0, 0.5 + a * 0.5)));
            grain(cv, 9.0, 18);
        }
        "ice" => {
            pixels(cv, res, |u, v, _, _| {
                let wx = u + (fbm(u, v, 19, 2, 4) - 0.5) * 0.7;
                let wy = v + (fbm(u, v, 20, 2, 4) - 0.5) * 0.7;
                let w = worley(wx * 1.25, wy * 1.25, 5, 21);
                let c = tone(b, d, l, (fbm(u, v, 22, 1, 4) - 0.5) * 2.4);
                if w.f2 - w.f1 < 0.03 {
                    mix(c, Rgb(240.0, 252.0, 255.0), 0.55)
                } else {
                    c
                }
            });
            scatter(s, rng, 16.0 * 1.4, res * 0.7, |x, y, [a, c, _, _]| {
                let k = res * (0.2 + c * 0.3);
                cv.line(&[(x, y), (x + k, y - k)], rgba(255.0, 255.0, 255.0, 0.1 + a * 0.15), res * (0.02 + c * 0.07));
            });
        }
        "water" => {
            let deep = b.1 < 100.0;
            pixels(cv, res, |u, v, _, _| {
                let wx = u + (fbm(u, v, 23, 1, 4) - 0.5) * 1.3;
                let wy = v + (fbm(u, v, 24, 1, 4) - 0.5) * 1.3;
                let w = worley(wx * 1.5, wy * 1.5, 6, 25 + (seed % 7) as i32);
                let line = (1.0 - (w.f2 - w.f1) * 3.2).max(0.0).powi(3);
                let w = worley(wy * 2.5 + 0.3, wx * 2.5, 10, 77);
                let fine = (1.0 - (w.f2 - w.f1) * 3.5).max(0.0).powi(3);
                let c = tone(b, d, l, (fbm(u, v, 26, 1, 4) - 0.5) * 2.0);
                mix(c, l, line * if deep { 0.34 } else { 0.6 } + fine * if deep { 0.08 } else { 0.18 })
            });
        }
        "swamp" => {
            let toxic = b.1 > 130.0;
            pixels(cv, res, |u, v, _, _| {
                let n = fbm(u, v, 29, 1, 5);
                let m = fbm(u, v, 30, 2, 4);
                let c = tone(b, d, l, (n - 0.5) * 3.0);
                if m > 0.6 {
                    mix(c, l, ((m - 0.6) * 5.0).min(1.0) * 0.55)
                } else {
                    c
                }
            });
            scatter(s, rng, 16.0 * if toxic { 5.0 } else { 3.0 }, res * 0.15, |x, y, [a, c, _, _]| {
                let r = res * (0.02 + a * c * 0.09);
                cv.ellipse(x, y, r, r, 0.0, col(l, if toxic { 0.55 } else { 0.25 }));
                cv.stroke(ellipse_path(x, y, r, r, 0.0), col(d, 0.6), (res * 0.015).max(0.8));
                cv.ellipse(x - r * 0.35, y - r * 0.35, r * 0.25, r * 0.25, 0.0, rgba(255.0, 255.0, 220.0, if toxic { 0.8 } else { 0.4 }));
            });
            scatter(s, rng, 16.0 * 14.0, res * 0.06, |x, y, [a, c, _, _]| cv.ellipse(x, y, res * 0.016, res * 0.012, a * 3.0, col(if c < 0.5 { l } else { d }, 0.6)));
        }
        "lava" => {
            pixels(cv, res, |u, v, _, _| {
                let wx = u + (fbm(u, v, 33, 1, 4) - 0.5) * 1.1;
                let wy = v + (fbm(u, v, 34, 1, 4) - 0.5) * 1.1;
                let w = worley(wx * 1.5, wy * 1.5, 6, 35);
                let gap = w.f2 - w.f1;
                let heat = fbm(u, v, 36, 1, 4);
                let limit = 0.12 + heat * heat * 0.75;
                if gap < limit {
                    let t = 1.0 - gap / limit;
                    return if t > 0.6 { mix(b, l, (t - 0.6) * 2.5) } else { mix(d, b, t / 0.6) };
                }
                let crust = mix(Rgb(46.0, 20.0, 15.0), Rgb(84.0, 38.0, 26.0), vnoise(u * 9.0, v * 9.0, 37, 36));
                mix(crust, d, (1.0 - (gap - limit) * 4.0).max(0.0) * 0.8)
            });
            grain(cv, 16.0, 38);
        }
        "rock" => {
            pixels(cv, res, |u, v, _, _| {
                let wx = u + (fbm(u, v, 41, 2, 4) - 0.5) * 0.5;
                let wy = v + (fbm(u, v, 42, 2, 4) - 0.5) * 0.5;
                let w = worley(wx * 1.75, wy * 1.75, 7, 43);
                let c = tone(b, d, l, (w.id - 0.5) * 0.45 + (fbm(u, v, 44, 2, 5) - 0.5) * 2.2 - (w.dx + w.dy) * 0.22);
                if w.f2 - w.f1 < 0.05 && vnoise(u * 2.0, v * 2.0, 45, 8) > 0.42 {
                    mix(c, d, 0.75)
                } else {
                    c
                }
            });
            grain(cv, 20.0, 46);
        }
        "cliff" => {
            pixels(cv, res, |u, v, _, _| {
                let wx = u + (fbm(u, v, 51, 2, 4) - 0.5) * 0.55;
                let wy = v + (fbm(u, v, 52, 2, 4) - 0.5) * 0.55;
                let w = worley(wx * 1.5, wy * 1.5, 6, 53);
                let lit = -(w.dx * 0.6 + w.dy * 0.8);
                let c = tone(b, d, l, lit * 1.15 + (w.id - 0.5) * 0.4 + (fbm(u, v, 54, 4, 4) - 0.5) * 1.3);
                let gap = w.f2 - w.f1;
                if gap < 0.16 {
                    mix(c, Rgb(18.0, 16.0, 14.0), (1.0 - gap / 0.16) * 0.8)
                } else {
                    c
                }
            });
            grain(cv, 18.0, 55);
        }
        "bush" => {
            cv.rect(0.0, 0.0, s, s, col(mix(d, black, 0.25), 1.0));
            scatter(s, rng, 16.0 * 46.0, res * 0.2, |x, y, [a, c, e, _]| {
                let r = res * (0.06 + c * 0.07);
                cv.ellipse(x + r * 0.3, y + r * 0.45, r, r * 0.65, a * TAU, rgba(0.0, 0.0, 0.0, 0.3));
                cv.ellipse(x, y, r, r * 0.62, a * TAU, col(tone(b, d, l, (e - 0.45) * 2.0), 1.0));
            });
        }
        "flagstone" => {
            cv.rect(0.0, 0.0, s, s, col(mix(d, black, 0.3), 1.0));
            let mut rows: Vec<i32> = Vec::new();
            let mut left = SPAN * 4;
            while left > 0 {
                let k = left.min(if left == 5 { 2 } else { 2 + (r01(rng) * 2.0) as i32 });
                if k == 1 {
                    if let Some(last) = rows.last_mut() {
                        *last += 1;
                    }
                } else {
                    rows.push(k);
                }
                left -= k;
            }
            let rows: Vec<f32> = rows.iter().map(|k| *k as f32 * res / 4.0).collect();
            courses(cv, s, rng, &rows, res * 0.55, res * 1.15, |cv, x, y, w, h, seed| {
                let mut r = seeded(seed);
                let g = res * 0.022;
                let fill = col(tone(b, d, l, (r() as f32 - 0.5) * 1.1), 1.0);
                block(cv, x + g, y + g, w - 2.0 * g, h - 2.0 * g, fill, res * 0.035, res * 0.05, &mut r);
                if r() < 0.22 {
                    let mut cx = x + w * r() as f32;
                    let mut cy = y + g;
                    let mut pts = vec![(cx, cy)];
                    for _ in 0..3 {
                        cx += (r() as f32 - 0.5) * res * 0.25;
                        cy += h * 0.22;
                        pts.push((cx, cy));
                    }
                    cv.line(&pts, col(d, 0.75), (res * 0.012).max(0.7));
                }
            });
            shift(cv, |x, y| (fbm(x as f32 / res, y as f32 / res, 61, 2, 4) - 0.5) * 44.0 + (hash2(x, y, 62) - 0.5) * 12.0);
        }
        "cobble" => {
            pixels(cv, res, |u, v, _, _| {
                let wx = u + (vnoise(u * 4.0, v * 4.0, 63, 16) - 0.5) * 0.14;
                let wy = v + (vnoise(u * 4.0, v * 4.0, 64, 16) - 0.5) * 0.14;
                let w = worley(wx * 3.5, wy * 3.5, 14, 65);
                let gap = w.f2 - w.f1;
                let mortar = mix(d, Rgb(20.0, 18.0, 14.0), 0.45);
                if gap < 0.09 {
                    return mortar;
                }
                let c = tone(b, d, l, (w.id - 0.5) * 1.3 - (w.dx + w.dy) * 0.95 + (vnoise(u * 14.0, v * 14.0, 66, 56) - 0.5) * 0.5);
                if gap < 0.2 {
                    mix(mortar, c, (gap - 0.09) / 0.11)
                } else {
                    c
                }
            });
            grain(cv, 14.0, 67);
        }
        "planks" => {
            let rows = vec![res / 3.0; (SPAN * 3) as usize];
            courses(cv, s, rng, &rows, res * 1.2, res * 2.7, |cv, x, y, w, h, seed| {
                let mut r = seeded(seed);
                let base = tone(b, d, l, (r() as f32 - 0.5) * 0.9);
                if let Some(sh) = linear((0.0, y), (0.0, y + h), &[(0.0, col(mix(base, l, 0.18), 1.0)), (0.5, col(base, 1.0)), (1.0, col(mix(base, d, 0.25), 1.0))]) {
                    cv.rect_paint(x, y, w, h, &shader_paint(sh));
                }
                for _ in 0..6 {
                    let yy = y + h * r() as f32;
                    let ph = r() as f32 * TAU;
                    let amp = h * 0.07 * r() as f32;
                    let color = col(if r() < 0.7 { d } else { l }, 0.22 + r() as f32 * 0.35);
                    let width = (res * (0.006 + r() as f32 * 0.014)).max(0.6);
                    let mut pts = Vec::new();
                    let mut px = x;
                    while px <= x + w {
                        pts.push((px, yy + (px / res * 3.0 + ph).sin() * amp));
                        px += res * 0.18;
                    }
                    cv.line(&pts, color, width);
                }
                if r() < 0.45 {
                    let kx = x + w * (0.2 + r() as f32 * 0.6);
                    let ky = y + h * (0.3 + r() as f32 * 0.4);
                    cv.ellipse(kx, ky, res * 0.055, res * 0.032, 0.0, col(mix(d, black, 0.2), 0.85));
                    cv.stroke(ellipse_path(kx, ky, res * 0.1, res * 0.06, 0.0), col(d, 0.5), (res * 0.01).max(0.6));
                }
                let dark = col(mix(d, black, 0.55), 0.9);
                cv.rect(x, y, (res * 0.02).max(1.0), h, dark);
                cv.rect(x, y + h - (res * 0.024).max(1.0), w, (res * 0.024).max(1.0), dark);
                cv.rect(x, y, w, (res * 0.014).max(1.0), rgba(255.0, 230.0, 200.0, 0.13));
                for nx in [x + res * 0.07, x + w - res * 0.07] {
                    for ny in [y + h * 0.28, y + h * 0.7] {
                        cv.ellipse(nx, ny, res * 0.014, res * 0.014, 0.0, rgba(20.0, 12.0, 5.0, 0.7));
                    }
                }
            });
            grain(cv, 10.0, 68);
        }
        "tiles" => {
            let lab = b.2 > b.0 + 8.0;
            let t = if lab { res / 2.0 } else { res };
            pixels(cv, res, |u, v, x, y| {
                let (ix, iy) = ((x as f32 / t).floor() as i32, (y as f32 / t).floor() as i32);
                let check = if !lab && (ix + iy) % 2 != 0 { -0.42 } else { 0.12 };
                let c = tone(b, d, l, (hash2(ix, iy, 71) - 0.5) * if lab { 0.35 } else { 0.3 } + check);
                if lab {
                    return mix(c, l, (vnoise(u * 6.0, v * 6.0, 72, 24) - 0.5) * 0.4 + 0.1);
                }
                let n = fbm(u + ix as f32 * 1.7, v + iy as f32 * 2.3, 73, 2, 5);
                let vein = (1.0 - (n - 0.5).abs() * 16.0).max(0.0).powi(2);
                mix(mix(c, d, vein * 0.55), l, (fbm(u, v, 74, 1, 4) - 0.5) * 1.1)
            });
            let g = (res * 0.018).max(1.0);
            let white = rgba(255.0, 255.0, 255.0, 0.3);
            let mut y = 0.0;
            while y < s {
                let mut x = 0.0;
                while x < s {
                    cv.rect(x, y, t, g, col(d, 0.85));
                    cv.rect(x, y, g, t, col(d, 0.85));
                    cv.rect(x + g, y + g, t - g, g, white);
                    cv.rect(x + g, y + g, g, t - g, white);
                    x += t;
                }
                y += t;
            }
            grain(cv, 8.0, 75);
        }
        "carpet" => {
            pixels(cv, res, |u, v, x, y| {
                let weave = if ((x >> 1) + (y >> 1)) % 2 != 0 { -0.12 } else { 0.02 };
                tone(b, d, l, (fbm(u, v, 77, 1, 4) - 0.5) * 0.9 + (hash2(x, y, 78) - 0.5) * 0.5 + weave)
            });
            let lw = (res * 0.025).max(1.0);
            for k in -SPAN * 2..=SPAN * 4 {
                let x = k as f32 * res / 2.0;
                cv.line(&[(x, 0.0), (x + s, s)], col(l, 0.2), lw);
                cv.line(&[(x, 0.0), (x - s, s)], col(l, 0.2), lw);
            }
            for row in 0..=SPAN * 2 {
                let y = row as f32 * res / 2.0;
                let mut x = if row % 2 != 0 { res / 4.0 } else { 0.0 };
                while x <= s {
                    cv.ellipse(x, y, res * 0.03, res * 0.03, 0.0, col(l, 0.4));
                    x += res / 2.0;
                }
            }
        }
        "wall" => {
            cv.rect(0.0, 0.0, s, s, col(mix(d, black, 0.2), 1.0));
            let rows = vec![res / 2.0; (SPAN * 2) as usize];
            courses(cv, s, rng, &rows, res * 0.45, res * 0.9, |cv, x, y, w, h, seed| {
                let mut r = seeded(seed);
                let g = res * 0.018;
                let fill = col(tone(b, d, l, (r() as f32 - 0.5) * 0.85 + 0.12), 1.0);
                block(cv, x + g, y + g, w - 2.0 * g, h - 2.0 * g, fill, res * 0.045, res * 0.04, &mut r);
            });
            grain(cv, 26.0, 81);
        }
        "brick" => {
            cv.rect(0.0, 0.0, s, s, rgba(141.0, 123.0, 108.0, 1.0));
            let h = res / 4.0;
            for row in 0..SPAN * 4 {
                for i in 0..SPAN * 2 {
                    let w = res / 2.0;
                    let x = i as f32 * w + (row % 2) as f32 * w / 2.0;
                    let y = row as f32 * h;
                    let t = hash2(i, row, 82) - 0.5;
                    let g = res * 0.016;
                    wrap(s, x + w / 2.0, y + h / 2.0, w / 2.0, |cx, cy| {
                        block(cv, cx - w / 2.0 + g, cy - h / 2.0 + g, w - 2.0 * g, h - 2.0 * g, col(tone(b, d, l, t * 1.3), 1.0), res * 0.02, res * 0.015, rng);
                    });
                }
            }
            grain(cv, 26.0, 83);
        }
        "woodwall" => {
            pixels(cv, res, |u, v, _, _| {
                let k = v * 3.0;
                let f = k - k.floor();
                let row = k.floor() as i32;
                let round = (f * PI).sin();
                let gr = vnoise(u * 2.0, v * 24.0 + vnoise(u * 3.0, v * 3.0, 85, 12) * 3.0, 86 + (row % 3), 0);
                tone(b, d, l, (round - 0.65) * 1.9 + (vnoise(u * 3.0, k * 6.0, 87, 12) - 0.5) * 0.9 + (gr - 0.5) * 0.3)
            });
            grain(cv, 14.0, 88);
        }
        "metal" => {
            pixels(cv, res, |u, v, _, _| {
                let (ix, iy) = (u.floor() as i32, v.floor() as i32);
                tone(b, d, l, (hash2(ix, iy, 91) - 0.5) * 0.5 + (fbm(u, v, 92, 1, 4) - 0.5) * 0.9 + (vnoise(u * 2.0, v * 48.0, 93 + ix % 2, 0) - 0.5) * 0.3)
            });
            let g = (res * 0.022).max(1.0);
            for j in 0..SPAN {
                for i in 0..SPAN {
                    let (x, y) = (i as f32 * res, j as f32 * res);
                    let dark = col(mix(d, black, 0.45), 1.0);
                    cv.rect(x, y, res, g, dark);
                    cv.rect(x, y, g, res, dark);
                    cv.rect(x + g, y + g, res - g, g * 0.7, col(l, 0.55));
                    cv.rect(x + g, y + g, g * 0.7, res - g, col(l, 0.55));
                    for (a, c) in [(0.12, 0.12), (0.88, 0.12), (0.12, 0.88), (0.88, 0.88)] {
                        cv.ellipse(x + a * res, y + c * res + res * 0.012, res * 0.028, res * 0.028, 0.0, rgba(0.0, 0.0, 0.0, 0.45));
                        cv.ellipse(x + a * res, y + c * res, res * 0.024, res * 0.024, 0.0, col(l, 1.0));
                    }
                    if hash2(x as i32, y as i32, 94) < 0.14 {
                        for k in 0..5 {
                            cv.rect(x + res * 0.22, y + res * (0.26 + k as f32 * 0.11), res * 0.56, res * 0.045, rgba(0.0, 0.0, 0.0, 0.42));
                        }
                    }
                }
            }
            grain(cv, 8.0, 95);
        }
        "metalwall" => {
            cv.rect(0.0, 0.0, s, s, col(b, 1.0));
            let t = res / 2.0;
            for j in 0..SPAN * 2 {
                for i in 0..SPAN * 2 {
                    let (x, y) = (i as f32 * t, j as f32 * t);
                    if let Some(sh) = linear((x, y), (x + t, y + t), &[(0.0, col(mix(b, l, 0.45), 1.0)), (0.55, col(b, 1.0)), (1.0, col(mix(b, d, 0.6), 1.0))]) {
                        cv.rect_paint(x + t * 0.04, y + t * 0.04, t * 0.92, t * 0.92, &shader_paint(sh));
                    }
                    cv.ellipse(x + t * 0.18, y + t * 0.18, res * 0.022, res * 0.022, 0.0, col(l, 1.0));
                    cv.ellipse(x + t * 0.82, y + t * 0.82, res * 0.022, res * 0.022, 0.0, col(d, 1.0));
                }
            }
            grain(cv, 14.0, 96);
        }
        "neon" => {
            pixels(cv, res, |u, v, _, _| tone(b, d, mix(b, l, 0.18), (fbm(u, v, 97, 2, 4) - 0.5) * 2.2));
            for i in 0..=SPAN * 4 {
                let p = i as f32 * res / 4.0;
                let w = (res * 0.012).max(0.7);
                cv.line(&[(p, 0.0), (p, s)], col(l, 0.13), w);
                cv.line(&[(0.0, p), (s, p)], col(l, 0.13), w);
            }
            for i in 0..=SPAN {
                for (w, a) in [(0.12, 0.1), (0.05, 0.22), (0.016, 0.85)] {
                    let p = i as f32 * res;
                    cv.line(&[(p, 0.0), (p, s)], col(l, a), res * w);
                    cv.line(&[(0.0, p), (s, p)], col(l, a), res * w);
                }
            }
            scatter(s, rng, 14.0, res * 0.2, |x, y, [a, ..]| {
                cv.ellipse(x, y, res * 0.035, res * 0.035, 0.0, if a < 0.5 { rgba(240.0, 80.0, 200.0, 0.8) } else { col(l, 0.9) });
            });
        }
        "asphalt" => {
            pixels(cv, res, |u, v, x, y| {
                let q = hash2(x >> 1, y >> 1, 101);
                let speck = if q > 0.88 { 0.7 } else if q < 0.1 { -0.8 } else { 0.0 };
                tone(b, d, l, (fbm(u, v, 102, 1, 4) - 0.5) * 1.6 + speck * 0.8)
            });
            scatter(s, rng, 7.0, res, |x, y, [a, c, _, _]| {
                let (mut cx, mut cy) = (x, y);
                let mut pts = vec![(cx, cy)];
                for i in 0..5 {
                    let k = a * TAU + (hash2(i, (c * 999.0) as i32, 103) - 0.5) * 2.0;
                    cx += k.cos() * res * 0.14;
                    cy += k.sin() * res * 0.14;
                    pts.push((cx, cy));
                }
                cv.line(&pts, col(mix(d, black, 0.4), 0.6), (res * 0.012).max(0.7));
            });
        }
        "space" => {
            pixels(cv, res, |u, v, _, _| {
                let n = fbm(u, v, 105, 1, 5);
                let m = fbm(u, v, 106, 1, 5);
                let c = mix(d, b, n);
                let c = mix(c, Rgb(78.0, 44.0, 118.0), (n - 0.48).max(0.0) * 1.5);
                mix(c, Rgb(30.0, 80.0, 120.0), (m - 0.52).max(0.0) * 1.5)
            });
            scatter(s, rng, 16.0 * 16.0, 3.0, |x, y, [a, c, _, _]| {
                let r = res * (0.006 + c * c * 0.016);
                cv.ellipse(x, y, r, r, 0.0, col(l, 0.25 + a * 0.75));
            });
            scatter(s, rng, span + 3.0, res * 0.2, |x, y, [a, ..]| {
                let tint = if a < 0.5 { rgba(170.0, 200.0, 255.0, 0.55) } else { rgba(255.0, 220.0, 170.0, 0.55) };
                cv.radial(x, y, res * 0.12, tint, 0.2, false);
                cv.ellipse(x, y, res * 0.022, res * 0.022, 0.0, rgba(255.0, 255.0, 255.0, 1.0));
            });
        }
        _ => cv.rect(0.0, 0.0, s, s, col(b, 1.0)),
    }
}

pub fn colors(t: &Terrain) -> [Rgb; 3] {
    [hex(&t.c[0]), hex(&t.c[1]), hex(&t.c[2])]
}

/// Nahtlose Kachel für ein Geländezeichen, `res` Pixel pro Zelle.
pub fn tile(ch: char, res: u32) -> Pixmap {
    let all = terrain();
    let t = all.get(&ch).or_else(|| all.get(&'.')).expect("Gelände");
    let tex = match t.tex.as_str() {
        "door" | "dooropen" | "doorlock" => "planks",
        "window" => "wall",
        "stairs" => "flagstone",
        other => other,
    };
    let s = res * SPAN as u32;
    let mut cv = Cv::new(s, s);
    let mut rng = seeded(hash_str(&t.tex));
    generate(tex, &mut cv, s as f32, res as f32, colors(t), &mut rng, hash_str(&t.c[0]));
    cv.pm
}
