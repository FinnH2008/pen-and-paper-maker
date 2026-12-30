//! Zauber- und Kampfeffekte auf der Karte, dazu die Vorschau beim Zielen. Alles wird je Bild aus der Zeit
//! seit dem Start gerechnet (kein Teilchenzustand) und als ein Netz mit der Schein-Textur gezeichnet.
use super::{MapView, View};
use crate::design::{self, kit, light, unit, Kit};
use crate::theme::{self, bold};
use egui::{pos2, vec2, Align2, Color32, Mesh, Painter, Pos2, Rect, Shape as Sh, Stroke, Vec2};
use pnp_core::{FxHit, Scene};
use pnp_rules::fight::{area_hits, distance, in_range, Area};
use serde_json::{json, Value};
use std::f32::consts::{PI, TAU};
use std::time::Instant;

/// Was beim nächsten Klick auf die Karte passiert.
pub struct Aim {
    pub label: String,
    pub color: Color32,
    /// Figur, von der aus gezielt wird (leer = nirgends, z. B. beim Hinstellen)
    pub from: String,
    pub range: u16,
    pub area: Area,
    /// Ziel muss eine Figur sein
    pub figure: bool,
    /// fertige Aktion; `target` bzw. `point` kommen beim Klick dazu
    pub action: Value,
    /// nach dem Klick weiter zielen (Gegner hinstellen)
    pub repeat: bool,
}

struct Effect {
    scene: String,
    element: String,
    form: String,
    color: Color32,
    from: Vec2,
    to: Vec2,
    size: f32,
    hits: Vec<FxHit>,
    start: Instant,
    seed: u32,
}

impl Effect {
    /// Sekunden seit dem Start; None, solange noch auf die Würfel gewartet wird.
    fn age(&self) -> Option<f32> {
        Instant::now().checked_duration_since(self.start).map(|d| d.as_secs_f32())
    }
}

#[derive(Default)]
pub struct Effects {
    list: Vec<Effect>,
    seq: u32,
}

impl Effects {
    #[allow(clippy::too_many_arguments)]
    pub fn add(&mut self, delay: f32, scene: &str, element: &str, form: &str, color: &str, from: [f64; 2], to: [f64; 2], size: f64, hits: &[FxHit]) {
        self.seq = self.seq.wrapping_add(1);
        let at = |p: [f64; 2]| vec2(p[0] as f32, p[1] as f32);
        self.list.push(Effect {
            scene: scene.into(),
            element: element.into(),
            form: form.into(),
            color: theme::hex(color),
            from: at(from),
            to: at(to),
            size: (size as f32).clamp(0.5, 40.0),
            hits: hits.iter().take(60).cloned().collect(),
            start: Instant::now() + std::time::Duration::from_secs_f32(delay.clamp(0.0, 3.0)),
            seed: self.seq.wrapping_mul(2_654_435_761),
        });
        let n = self.list.len();
        self.list.drain(..n.saturating_sub(12));
    }
}

/// Fester Zufall 0..1 je (Effekt, Teilchen).
fn noise(seed: u32, i: u32) -> f32 {
    let mut x = seed ^ i.wrapping_mul(0x9E37_79B9);
    x ^= x >> 15;
    x = x.wrapping_mul(0x2C1B_3C6D);
    x ^= x >> 12;
    x = x.wrapping_mul(0x297A_2D39);
    x ^= x >> 15;
    (x & 0xffff) as f32 / 65536.0
}

fn ease(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

/// Sammelt Lichtflecken (additiv) in einem Netz, deckende Formen daneben.
struct Brush {
    glow: Mesh,
    shapes: Vec<Sh>,
    /// Punkte je Feld
    s: f32,
    seed: u32,
    color: Color32,
}

impl Brush {
    fn new(kit: &Kit, s: f32, seed: u32, color: Color32) -> Brush {
        Brush { glow: Mesh::with_texture(kit.glow.id()), shapes: Vec::new(), s, seed, color }
    }

    /// Leuchtpunkt; Radius in Feldern.
    fn dot(&mut self, at: Pos2, r: f32, strength: f32, color: Color32) {
        if strength > 0.01 && r > 0.0 {
            self.glow.add_rect_with_uv(Rect::from_center_size(at, Vec2::splat(r * self.s * 2.0)), unit(), light(color, strength.min(1.0)));
        }
    }

    /// Ein Teilchen in der Art des Elements.
    fn particle(&mut self, element: &str, at: Pos2, r: f32, a: f32, spin: f32) {
        if a <= 0.02 {
            return;
        }
        let (c, px) = (self.color, r * self.s);
        let poly = |points: &[f32]| -> Vec<Pos2> { points.chunks(2).map(|p| at + egui::emath::Rot2::from_angle(spin) * vec2(p[0], p[1]) * px).collect() };
        match element {
            // Eissplitter und Kristalle
            "frost" => {
                self.dot(at, r * 1.6, a * 0.5, c);
                let pts = poly(&[0.0, -1.4, 0.35, 0.0, 0.0, 1.4, -0.35, 0.0]);
                self.shapes.push(Sh::convex_polygon(pts, light(Color32::from_rgb(220, 245, 255), a), Stroke::NONE));
            }
            // Gestein
            "erde" => {
                let pts = poly(&[-0.9, -0.5, 0.1, -1.0, 1.0, -0.2, 0.6, 0.8, -0.6, 0.7]);
                self.shapes.push(Sh::convex_polygon(pts, c.gamma_multiply(a), Stroke::new(1.0, Color32::from_black_alpha((a * 200.0) as u8))));
            }
            // Blätter
            "natur" => {
                let pts = poly(&[-1.3, 0.0, -0.2, -0.6, 1.3, 0.0, -0.2, 0.6]);
                self.shapes.push(Sh::convex_polygon(pts, c.gamma_multiply(a), Stroke::new(1.0, Color32::from_rgb(30, 80, 30).gamma_multiply(a))));
                self.dot(at, r, a * 0.3, c);
            }
            // Blasen
            "gift" | "saeure" | "wasser" => {
                self.shapes.push(Sh::circle_stroke(at, px * 0.8, Stroke::new(1.5, light(c, a))));
                self.dot(at, r * 1.5, a * 0.6, c);
                self.dot(at + vec2(-px * 0.25, -px * 0.25), r * 0.35, a, Color32::WHITE);
            }
            // Finsternis: dunkle Kerne
            "schatten" => {
                self.shapes.push(Sh::circle_filled(at, px * 0.8, Color32::from_rgba_unmultiplied(20, 8, 35, (a * 150.0) as u8)));
                self.dot(at, r * 2.0, a * 0.8, c);
            }
            // Sterne und Funken
            "licht" | "kraft" | "klang" | "waffe" => {
                self.dot(at, r * 1.4, a * 0.8, c);
                for k in 0..2 {
                    let d = egui::emath::Rot2::from_angle(spin + k as f32 * PI / 2.0) * vec2(px * 1.6, 0.0);
                    self.shapes.push(Sh::line_segment([at - d, at + d], Stroke::new(1.2, light(c, a))));
                }
            }
            // Feuer, Blitz, Wind, Geist: weiches Leuchten mit heißem Kern
            _ => {
                self.dot(at, r * 1.9, a * 0.85, c);
                self.dot(at, r * 0.7, a, Color32::from_rgb(255, 245, 220));
            }
        }
    }

    /// Gezackter Blitz von a nach b.
    fn bolt(&mut self, a: Pos2, b: Pos2, amp: f32, alpha: f32, tick: u32) {
        if alpha <= 0.02 {
            return;
        }
        let d = b - a;
        let n = ((d.length() / (self.s * 0.5)).ceil() as u32).clamp(3, 24);
        let side = vec2(-d.y, d.x).normalized();
        let pts: Vec<Pos2> = (0..=n)
            .map(|i| {
                let t = i as f32 / n as f32;
                let off = if i == 0 || i == n { 0.0 } else { (noise(self.seed ^ tick.wrapping_mul(7919), i) - 0.5) * amp * self.s };
                a + d * t + side * off
            })
            .collect();
        for (w, c) in [(9.0, light(self.color, alpha * 0.35)), (4.0, light(self.color, alpha)), (1.5, light(Color32::WHITE, alpha))] {
            self.shapes.push(Sh::line(pts.clone(), Stroke::new(w, c)));
        }
    }

    fn ring(&mut self, at: Pos2, r: f32, width: f32, alpha: f32) {
        if alpha > 0.02 {
            self.shapes.push(Sh::circle_stroke(at, r * self.s, Stroke::new(width, light(self.color, alpha))));
        }
    }

    /// Magischer Kreis mit drehenden Zeichen.
    fn circle(&mut self, at: Pos2, r: f32, spin: f32, alpha: f32) {
        if alpha <= 0.02 {
            return;
        }
        self.ring(at, r, 2.0, alpha);
        self.ring(at, r * 0.72, 1.0, alpha * 0.8);
        let p = |a: f32, k: f32| at + Vec2::angled(a) * r * k * self.s;
        let star: Vec<Pos2> = (0..=5).map(|i| p(spin + i as f32 * TAU * 2.0 / 5.0, 0.72)).collect();
        self.shapes.push(Sh::line(star, Stroke::new(1.0, light(self.color, alpha * 0.7))));
        for i in 0..10 {
            let a = -spin * 1.5 + i as f32 * TAU / 10.0;
            let q = p(a, 0.86);
            let t = Vec2::angled(a + PI / 2.0) * r * 0.07 * self.s;
            self.shapes.push(Sh::line_segment([q - t, q + t * (noise(self.seed, i) - 0.3)], Stroke::new(1.5, light(self.color, alpha))));
        }
    }

    fn finish(mut self, p: &Painter) {
        p.extend(std::mem::take(&mut self.shapes));
        if !self.glow.is_empty() {
            p.add(Sh::mesh(self.glow));
        }
    }
}

const TRAVEL: f32 = 0.45;

/// Gesamtdauer in Sekunden.
fn length(form: &str) -> f32 {
    match form {
        "hieb" | "schuss" => 1.4,
        "wand" | "feld" | "aura" => 2.8,
        _ => 2.0,
    }
}

/// Wann der Einschlag sichtbar wird.
fn impact(form: &str) -> f32 {
    match form {
        "strahl" | "geschoss" | "kugel" | "kette" => TRAVEL,
        "schuss" => 0.28,
        "kegel" | "linie" => 0.35,
        _ => 0.12,
    }
}

/// Reisende Kugeln, Strahlen, Flächen und Einschläge eines Effekts.
fn paint(b: &mut Brush, e: &Effect, t: f32, a: Pos2, z: Pos2) {
    let s = b.s;
    let el = e.element.as_str();
    let dir = z - a;
    let side = vec2(-dir.y, dir.x).normalized();
    let angle = dir.angle();
    // Aufsteigen oder fallen, je nach Element (Felder je Sekunde²)
    let gravity = match el {
        "feuer" | "geist" | "licht" | "schatten" => -1.3,
        "erde" | "wasser" | "frost" | "saeure" => 2.4,
        "gift" => -0.5,
        _ => 0.3,
    };
    let fade = |from: f32, to: f32| (1.0 - (t - from) / (to - from)).clamp(0.0, 1.0);
    let tick = (t * 22.0) as u32;
    // Funkenregen ab `t0` aus einem Kreis mit Radius `r` (Felder)
    let burst = |b: &mut Brush, at: Pos2, r: f32, t0: f32, n: u32, salt: u32| {
        let age = t - t0;
        if age < 0.0 {
            return;
        }
        for i in 0..n {
            let (k, q) = (salt.wrapping_add(i * 4), b.seed);
            let life = 0.45 + noise(q, k) * 0.8;
            if age > life {
                continue;
            }
            let ang = noise(q, k + 1) * TAU;
            let reach = r * (0.25 + 0.85 * noise(q, k + 2).sqrt()) * ease(age / (life * 0.6));
            let pos = at + Vec2::angled(ang) * reach * s + vec2(0.0, gravity * age * age * 0.6 * s);
            let size = (0.07 + noise(q, k + 3) * 0.1) * (1.0 + r * 0.06);
            b.particle(el, pos, size, 1.0 - age / life, ang + age * 4.0);
        }
    };
    // Zauberkreis beim Wirkenden
    if !matches!(e.form.as_str(), "hieb" | "schuss" | "aura" | "selbst") && el != "waffe" && (e.from - e.to).length() > 0.2 {
        b.circle(a, 0.75, t * 2.5, (t / 0.12).min(1.0) * fade(0.45, 0.8));
    }
    let hit_points: Vec<Pos2> = e.hits.iter().map(|h| z + (vec2(h.x as f32, h.y as f32) - e.to) * s).collect();
    match e.form.as_str() {
        "strahl" | "geschoss" | "kugel" => {
            let shots = if e.form == "geschoss" { 3 } else { 1 };
            for shot in 0..shots {
                let delay = shot as f32 * 0.07;
                let k = ((t - delay) / (TRAVEL - delay)).clamp(0.0, 1.0);
                if t < delay || k >= 1.0 {
                    continue;
                }
                let bend = if e.form == "geschoss" { (shot as f32 - 1.0) * 1.2 * s } else { 0.0 };
                let at = |k: f32| a + dir * (k * k * (3.0 - 2.0 * k)) + side * (k * PI).sin() * bend;
                for j in 0..14 {
                    let back = k - j as f32 * 0.025;
                    if back < 0.0 {
                        break;
                    }
                    let wob = side * ((noise(b.seed, j + shot * 31 + tick) - 0.5) * 0.18 * s);
                    b.particle(el, at(back) + wob, (if e.form == "kugel" { 0.3 } else { 0.18 }) * (1.0 - j as f32 / 16.0), 1.0 - j as f32 / 14.0, angle + j as f32);
                }
                b.dot(at(k), if e.form == "kugel" { 0.9 } else { 0.55 }, 0.9, b.color);
            }
            if e.form == "strahl" {
                let alpha = (t / 0.1).min(1.0) * fade(TRAVEL, TRAVEL + 0.35);
                if el == "blitz" {
                    b.bolt(a, z, 0.9, alpha, tick);
                } else {
                    for (w, st) in [(0.35, 0.3), (0.12, 0.9)] {
                        b.shapes.push(Sh::line_segment([a, a + dir * ease(t / TRAVEL)], Stroke::new(w * s, light(b.color, alpha * st))));
                    }
                }
            }
            let r = if e.form == "kugel" { e.size } else { 0.9 };
            if t >= TRAVEL {
                b.dot(z, r * 1.4, fade(TRAVEL, TRAVEL + 0.5) * 0.8, b.color);
                b.ring(z, r * ease((t - TRAVEL) / 0.35), 4.0, fade(TRAVEL, TRAVEL + 0.6));
                if el == "klang" {
                    for k in 1..4 {
                        let t0 = TRAVEL + k as f32 * 0.14;
                        if t > t0 {
                            b.ring(z, r * ease((t - t0) / 0.4), 2.5, fade(t0, t0 + 0.5));
                        }
                    }
                }
                burst(b, z, r, TRAVEL, (28.0 + r * r * 9.0).min(150.0) as u32, 11);
                if el == "blitz" && e.form == "kugel" {
                    for i in 0..6 {
                        let ang = i as f32 * TAU / 6.0 + noise(b.seed, tick + i);
                        b.bolt(z, z + Vec2::angled(ang) * r * s, 0.6, fade(TRAVEL, TRAVEL + 0.5), tick + i * 13);
                    }
                }
            }
        }
        "kette" => {
            let mut last = a;
            for (i, &p) in hit_points.iter().enumerate() {
                let t0 = TRAVEL + i as f32 * 0.14;
                if t > t0 - 0.2 {
                    let k = ((t - t0 + 0.2) / 0.2).clamp(0.0, 1.0);
                    b.bolt(last, last + (p - last) * k, 0.8, fade(t0, t0 + 0.45), tick + i as u32 * 31);
                    burst(b, p, 0.8, t0, 18, 101 + i as u32 * 500);
                    b.dot(p, 1.1, fade(t0, t0 + 0.4) * if t > t0 { 0.8 } else { 0.0 }, b.color);
                }
                last = p;
            }
        }
        "kegel" | "linie" => {
            let cone = e.form == "kegel";
            let reach = e.size * s;
            let n = (110.0 + e.size * 34.0).min(420.0) as u32;
            for i in 0..n {
                let born = noise(b.seed, i * 3) * 0.55;
                let age = t - born;
                if !(0.0..0.7).contains(&age) {
                    continue;
                }
                let k = ease(age / 0.6);
                let across = noise(b.seed, i * 3 + 1) - 0.5;
                let along = k * (0.65 + 0.35 * noise(b.seed, i * 3 + 2));
                let pos = if cone {
                    a + Vec2::angled(angle + across * PI / 2.0) * along * reach
                } else {
                    a + Vec2::angled(angle) * along * reach + Vec2::angled(angle + PI / 2.0) * across * 0.9 * s
                };
                b.particle(el, pos + vec2(0.0, gravity * age * age * 0.3 * s), 0.13 + 0.27 * k, 1.0 - age / 0.7, angle + i as f32 + age * 5.0);
            }
            let front = ease(t / 0.5) * reach;
            let alpha = fade(0.3, 1.0);
            if el == "blitz" {
                b.bolt(a, a + Vec2::angled(angle) * front, 1.1, alpha, tick);
            }
            if cone {
                let arc: Vec<Pos2> = (0..=14).map(|i| a + Vec2::angled(angle - PI / 4.0 + PI / 2.0 * i as f32 / 14.0) * front).collect();
                b.shapes.push(Sh::line(arc, Stroke::new(3.0, light(b.color, alpha))));
            } else {
                b.shapes.push(Sh::line_segment([a, a + Vec2::angled(angle) * front], Stroke::new(0.5 * s, light(b.color, alpha * 0.4))));
            }
        }
        "aura" => {
            let alpha = (t / 0.2).min(1.0) * fade(2.0, 2.8);
            let r = e.size * ease(t / 0.5);
            b.circle(a, r.max(0.3), t * 0.9, alpha * 0.8);
            b.dot(a, r * 1.1, alpha * 0.25, b.color);
            for i in 0..(24.0 + e.size * 10.0).min(130.0) as u32 {
                let ang = noise(b.seed, i) * TAU + t * (0.8 + noise(b.seed, i + 500));
                let rr = r * (0.35 + 0.65 * noise(b.seed, i + 900));
                let bob = (t * 3.0 + i as f32).sin() * 0.15;
                b.particle(el, a + Vec2::angled(ang) * rr * s + vec2(0.0, bob * s), 0.12, alpha, ang + t * 2.0);
            }
        }
        "wand" => {
            let alpha = (t / 0.15).min(1.0) * fade(2.1, 2.8);
            let across = if dir.length() > 1.0 { side } else { vec2(1.0, 0.0) };
            let half = e.size / 2.0;
            let n = (e.size * 3.0).clamp(4.0, 40.0) as u32;
            b.shapes.push(Sh::line_segment([z - across * half * s, z + across * half * s], Stroke::new(0.6 * s, light(b.color, alpha * 0.3))));
            for i in 0..n {
                let base = z + across * ((i as f32 + 0.5) / n as f32 - 0.5) * e.size * s;
                for j in 0..6 {
                    let k = (t * (0.9 + noise(b.seed, i * 7 + j)) + noise(b.seed, i * 7 + j + 3)).fract();
                    let pos = base + vec2((noise(b.seed, i + j * 99) - 0.5) * 0.5 * s, -k * 1.3 * s * ease(t / 0.4));
                    b.particle(el, pos, 0.16 * (1.0 - k * 0.5), alpha * (1.0 - k), k * 4.0 + i as f32);
                }
            }
        }
        "feld" => {
            let alpha = (t / 0.3).min(1.0) * fade(2.1, 2.8);
            let r = e.size * ease(t / 0.5);
            b.ring(z, r, 2.0, alpha);
            b.dot(z, r * 1.2, alpha * 0.3, b.color);
            for i in 0..(30.0 + e.size * e.size * 6.0).min(160.0) as u32 {
                let k = (t * (0.5 + noise(b.seed, i)) + noise(b.seed, i + 1000)).fract();
                let pos = z + Vec2::angled(noise(b.seed, i + 2000) * TAU) * noise(b.seed, i + 3000).sqrt() * r * s;
                b.particle(el, pos + vec2(0.0, -k * 0.5 * s), 0.13, alpha * (k * PI).sin(), i as f32 + t);
            }
        }
        "beschwoerung" => {
            let alpha = (t / 0.2).min(1.0) * fade(1.4, 2.0);
            b.circle(z, 1.3 * ease(t / 0.5), t * 3.0, alpha);
            b.dot(z, 1.2, fade(0.6, 1.3) * if t > 0.6 { 0.9 } else { 0.0 }, b.color);
            for i in 0..50 {
                let k = (t * 1.2 + noise(b.seed, i)).fract();
                let pos = z + Vec2::angled(noise(b.seed, i + 100) * TAU + k * 3.0) * (1.0 - k) * 1.1 * s + vec2(0.0, -k * 1.6 * s);
                b.particle(el, pos, 0.1, alpha * (1.0 - k), k * 6.0);
            }
        }
        "selbst" | "beruehrung" => {
            for (i, &p) in hit_points.iter().chain(hit_points.is_empty().then_some(&z)).enumerate() {
                let alpha = (t / 0.1).min(1.0) * fade(0.9, 1.6);
                b.dot(p, 0.9, fade(0.1, 0.9) * 0.6, b.color);
                for j in 0..36u32 {
                    let k = (t * 0.9 + j as f32 / 36.0).fract();
                    let ang = j as f32 * 0.9 + t * 4.0;
                    let pos = p + vec2(ang.cos() * 0.55 * s, ang.sin() * 0.2 * s + (0.45 - k * 1.3) * s);
                    b.particle(el, pos, 0.11 * (1.0 - k * 0.4), alpha * (1.0 - k), ang);
                }
                burst(b, p, 0.7, 0.05, 14, 40 + i as u32 * 300);
            }
        }
        "hieb" => {
            let k = ease(t / 0.22);
            let alpha = fade(0.18, 0.5);
            let start = angle - 1.3 + noise(b.seed, 3) * 0.3;
            let arc: Vec<Pos2> = (0..=16).map(|i| z + Vec2::angled(start + 2.4 * k * i as f32 / 16.0) * 0.55 * s).collect();
            for (w, st) in [(0.2, 0.3), (0.07, 1.0)] {
                b.shapes.push(Sh::line(arc.clone(), Stroke::new(w * s, light(b.color, alpha * st))));
            }
            if e.hits.iter().any(|h| h.kind == "dmg") {
                burst(b, z, 0.8, 0.12, 16, 7);
            }
        }
        "schuss" => {
            let k = t / 0.28;
            if k < 1.0 {
                let tip = a + dir * k;
                let tail = a + dir * (k - 0.25).max(0.0);
                b.shapes.push(Sh::line_segment([tail, tip], Stroke::new(3.0, b.color)));
                b.dot(tip, 0.25, 0.8, b.color);
            } else if e.hits.iter().any(|h| h.kind == "dmg") {
                burst(b, z, 0.7, 0.28, 14, 7);
            }
        }
        _ => burst(b, z, e.size.max(1.0), 0.0, 30, 5),
    }
}

/// Schwebende Zahl mit dunklem Rand.
fn float_text(p: &Painter, at: Pos2, text: &str, color: Color32, size: f32, alpha: f32) {
    let font = bold(size);
    for d in [vec2(-1.5, 0.0), vec2(1.5, 0.0), vec2(0.0, -1.5), vec2(0.0, 1.8)] {
        p.text(at + d, Align2::CENTER_CENTER, text, font.clone(), Color32::from_black_alpha((alpha * 230.0) as u8));
    }
    p.text(at, Align2::CENTER_CENTER, text, font, color.gamma_multiply(alpha));
}

fn outline(p: &Painter, pts: Vec<Pos2>, color: Color32) {
    let mut closed = pts.clone();
    closed.extend(pts.first().copied());
    p.add(Sh::convex_polygon(pts, color.gamma_multiply(0.18), Stroke::NONE));
    p.extend(Sh::dashed_line(&closed, Stroke::new(2.0, color), 8.0, 5.0));
}

fn round(c: Pos2, r: f32) -> Vec<Pos2> {
    (0..48).map(|i| c + Vec2::angled(i as f32 / 48.0 * TAU) * r).collect()
}

/// Umriss einer Fläche in Bildpunkten; `from`/`at` = Zauberer und Zielpunkt, `s` = Punkte je Feld.
fn area_shape(area: Area, from: Pos2, at: Pos2, s: f32) -> Vec<Pos2> {
    let d = at - from;
    let dir = if d.length() < 1.0 { vec2(1.0, 0.0) } else { d.normalized() };
    let side = vec2(-dir.y, dir.x);
    let quad = |c: Pos2, along: f32, across: f32| vec![c - side * across, c + dir * along - side * across, c + dir * along + side * across, c + side * across];
    match area {
        Area::None => Vec::new(),
        Area::Burst(r) => round(at, r as f32 * s),
        Area::Aura(r) => round(from, r as f32 * s),
        Area::Cone(l) => {
            let len = (l as f32 + 0.5) * s;
            let mut v = vec![from];
            v.extend((0..=16).map(|i| from + Vec2::angled(dir.angle() - PI / 4.0 + PI / 2.0 * i as f32 / 16.0) * len));
            v
        }
        Area::Line(l) => quad(from + dir * 0.3 * s, (l as f32 + 0.2) * s, 0.7 * s),
        Area::Wall(l) => quad(at - dir * 0.5 * s, s, (l as f32 / 2.0 + 0.3) * s),
    }
}

impl MapView {
    /// Alles zum Kampf über der Karte: wer dran ist, laufende Effekte, Zielvorschau.
    pub(super) fn draw_combat(&mut self, ctx: &egui::Context, p: &Painter, rect: Rect, v: &View) {
        let kit = kit(ctx);
        let s = self.cam.s;
        let calm = kit.reduced();
        let sc = v.scene;
        let cb = &v.state.combat;
        // Zug: Lichtring unter der Figur, gehobene Schilde
        if cb.on {
            for e in cb.list.values() {
                let token = sc.tokens.get(&e.token).or_else(|| sc.tokens.values().find(|t| !e.char.is_empty() && t.char == e.char));
                let Some(t) = token.filter(|t| self.visible(v, t)) else { continue };
                let (x, y) = self.pos_of(t);
                let c = self.to_screen(rect, vec2(x as f32, y as f32));
                let r = t.size as f32 * s * 0.5;
                if e.id == cb.turn {
                    let time = if calm { 0.0 } else { design::now(ctx) as f32 };
                    let gold = Color32::from_rgb(0xff, 0xd2, 0x6a);
                    for i in 0..3 {
                        let a0 = time * 1.3 + i as f32 * TAU / 3.0;
                        let arc: Vec<Pos2> = (0..=10).map(|k| c + Vec2::angled(a0 + k as f32 * 0.14) * (r + 4.0)).collect();
                        p.add(Sh::line(arc, Stroke::new(3.0, gold)));
                    }
                    p.circle_stroke(c, r + 4.0, Stroke::new(1.0, gold.gamma_multiply(0.5)));
                    design::keep_moving(ctx);
                }
                if e.shield {
                    p.circle_stroke(c, r + 1.0, Stroke::new(3.0, Color32::from_rgb(0x8f, 0xc7, 0xff)));
                }
            }
        }

        self.effects.list.retain(|e| e.age().is_none_or(|t| t < length(&e.form)));
        let mut moving = false;
        for e in self.effects.list.iter().filter(|e| e.scene == sc.id) {
            moving = true;
            let Some(t) = e.age() else { continue };
            let screen = |w: Vec2| rect.center() + (w - self.cam.center) * s;
            let (a, z) = (screen(e.from), screen(e.to));
            let hit_at = if calm { 0.0 } else { impact(&e.form) };
            if calm || !kit.effects() {
                // ohne Bewegung: betroffene Fläche kurz markieren
                let area = match e.form.as_str() {
                    "kugel" | "feld" => Area::Burst(f64::from(e.size)),
                    "aura" => Area::Aura(f64::from(e.size)),
                    "kegel" => Area::Cone(f64::from(e.size)),
                    "linie" => Area::Line(f64::from(e.size)),
                    "wand" => Area::Wall(f64::from(e.size)),
                    _ => Area::Burst(0.6),
                };
                outline(p, area_shape(area, a, z, s), e.color);
            } else {
                let mut brush = Brush::new(&kit, s, e.seed, e.color);
                paint(&mut brush, e, t, a, z);
                brush.finish(p);
            }
            for (i, h) in e.hits.iter().enumerate() {
                let age = t - hit_at - if e.form == "kette" { i as f32 * 0.14 } else { 0.0 };
                if age < 0.0 {
                    continue;
                }
                let color = match h.kind.as_str() {
                    "dmg" => Color32::from_rgb(0xff, 0x6a, 0x55),
                    "heal" => Color32::from_rgb(0x8c, 0xe8, 0x8f),
                    "miss" => Color32::from_rgb(0xc9, 0xc9, 0xd2),
                    _ => Color32::from_rgb(0xd9, 0xb3, 0xff),
                };
                let stack = e.hits[..i].iter().filter(|o| o.x == h.x && o.y == h.y).count() as f32;
                let rise = if calm { 0.5 } else { 0.3 + ease(age / 1.0) * 0.8 };
                let pop = if calm { 1.0 } else { 1.0 + (1.0 - (age / 0.18).min(1.0)) * 0.6 };
                let size = (s * if h.kind == "dmg" { 0.42 } else { 0.3 }).clamp(14.0, 34.0) * pop;
                let at = screen(vec2(h.x as f32, h.y as f32)) - vec2(0.0, (rise * s).max(18.0) + stack * size);
                float_text(p, at, &h.text, color, size, ((length(&e.form) - t) / 0.35).clamp(0.0, 1.0));
            }
        }
        if moving {
            if calm {
                ctx.request_repaint_after(std::time::Duration::from_millis(200));
            } else {
                ctx.request_repaint();
            }
        }
        self.draw_aim(ctx, p, rect, v);
    }

    fn aim_origin(&self, sc: &Scene, aim: &Aim) -> Option<(f64, f64, f64)> {
        let t = sc.tokens.get(&aim.from)?;
        let (x, y) = self.pos_of(t);
        Some((x, y, t.size))
    }

    fn draw_aim(&mut self, ctx: &egui::Context, p: &Painter, rect: Rect, v: &View) {
        let Some(aim) = &self.aim else { return };
        let s = self.cam.s;
        let sc = v.scene;
        let origin = self.aim_origin(sc, aim);
        let screen = |x: f64, y: f64| rect.center() + (vec2(x as f32, y as f32) - self.cam.center) * s;
        let hover = self.hover;
        let from = origin.map(|o| screen(o.0, o.1));
        let directed = matches!(aim.area, Area::Cone(_) | Area::Line(_) | Area::Aura(_));
        if let (Some(c), false) = (from, directed) {
            let r = (f32::from(aim.range.max(1)) + 0.6 + origin.map_or(0.0, |o| (o.2 as f32 - 1.0) / 2.0)) * s;
            let pts = round(c, r);
            let mut closed = pts.clone();
            closed.push(pts[0]);
            p.add(Sh::line(closed.clone(), Stroke::new(3.0, Color32::from_black_alpha(130))));
            p.extend(Sh::dashed_line(&closed, Stroke::new(1.5, aim.color), 6.0, 6.0));
        }
        let mut note = aim.label.clone();
        if let Some(h) = hover {
            let at = screen(f64::from(h.x), f64::from(h.y));
            let target = self.hit(v, h).and_then(|id| sc.tokens.get(&id)).filter(|t| t.layer != "prop");
            let dest = match (aim.area, target) {
                (Area::None, Some(t)) => (t.x, t.y, t.size),
                _ => (f64::from(h.x), f64::from(h.y), 1.0),
            };
            let far = !directed && origin.is_some_and(|o| !in_range(distance(o, dest), aim.range));
            let color = if far { Color32::from_rgb(0xe5, 0x53, 0x3d) } else { aim.color };
            if aim.area != Area::None {
                let start = from.unwrap_or(at);
                outline(p, area_shape(aim.area, start, at, s), color);
                let o = origin.map_or((f64::from(h.x), f64::from(h.y)), |o| (o.0, o.1));
                for t in sc.tokens.values().filter(|t| t.layer != "prop" && !t.char.is_empty() && self.visible(v, t)) {
                    if area_hits(aim.area, o, (f64::from(h.x), f64::from(h.y)), (t.x, t.y)) {
                        p.circle_stroke(screen(t.x, t.y), t.size as f32 * s * 0.52, Stroke::new(2.5, color));
                    }
                }
            } else if let Some(t) = target.filter(|_| aim.figure) {
                p.circle_stroke(screen(t.x, t.y), t.size as f32 * s * 0.55, Stroke::new(3.0, color));
            } else if !aim.figure {
                let cell = screen(f64::from(h.x.floor()) + 0.5, f64::from(h.y.floor()) + 0.5);
                p.rect_stroke(Rect::from_center_size(cell, Vec2::splat(s)), 4, Stroke::new(2.0, color), egui::StrokeKind::Inside);
            }
            if let Some(c) = from {
                if !directed {
                    p.extend(Sh::dashed_line(&[c, at], Stroke::new(2.0, color), 9.0, 6.0));
                }
            }
            if far {
                note = format!("{note} – zu weit");
            }
        }
        let banner = format!("{note}   ·   Klick: ausführen   ·   Esc oder Rechtsklick: abbrechen");
        let pos = pos2(rect.center().x, rect.top() + 26.0);
        let g = p.layout_no_wrap(banner, bold(14.0), theme::INK);
        let back = Rect::from_center_size(pos, g.size() + vec2(22.0, 10.0));
        p.rect(back, 8, Color32::from_rgba_unmultiplied(14, 18, 20, 235), Stroke::new(1.0, aim.color), egui::StrokeKind::Inside);
        p.galley(back.center() - g.size() / 2.0, g, Color32::WHITE);
        ctx.set_cursor_icon(egui::CursorIcon::Crosshair);
    }

    /// Linksklick beim Zielen.
    pub(super) fn aim_click(&mut self, v: &View, w: Vec2, out: &mut Vec<Value>) {
        let Some(aim) = &self.aim else { return };
        let token = self.hit(v, w).filter(|id| v.scene.tokens.get(id).is_some_and(|t| t.layer != "prop"));
        if aim.area == Area::None && aim.figure && token.is_none() {
            return;
        }
        let mut action = aim.action.clone();
        action["point"] = json!([w.x, w.y]);
        if let Some(id) = token.filter(|_| aim.area == Area::None) {
            action["target"] = id.into();
        }
        out.push(action);
        if !aim.repeat {
            self.aim = None;
        }
    }
}
