//! Bewegtes: Dunst, Glut, Funken, Lichtstrahlen, Blitze und das Tor zwischen den Bildschirmen.
use super::math::{ease_back, ease_in_out, ease_out, hash};
use super::{light, now, sprite, tile, Kit};
use crate::theme;
use egui::{epaint::Vertex, pos2, vec2, Color32, Context, Id, LayerId, Mesh, Order, Painter, Pos2, Rect, Shape, Stroke, Vec2, ViewportId};
use std::f32::consts::TAU;

struct Part {
    pos: Pos2,
    vel: Vec2,
    life: f32,
    age: f32,
    size: f32,
    color: Color32,
    /// Funken fallen und leuchten, Staub steht und verdeckt
    spark: bool,
    /// Fenster, in dem sie entstanden, und wann
    home: ViewportId,
    born: f64,
}

#[derive(Default)]
pub struct Fx {
    parts: Vec<Part>,
    flash: Option<(Color32, f32, ViewportId)>,
    seed: i32,
}

impl Kit {
    /// Funkenregen aus einem Punkt.
    pub fn sparks(&self, ctx: &Context, at: Pos2, n: usize, speed: f32, color: Color32) {
        self.spawn(ctx, at, n, speed, color, true);
    }
    /// Staubwolke, z. B. beim Aufprall.
    pub fn dust(&self, ctx: &Context, at: Pos2, n: usize, speed: f32) {
        self.spawn(ctx, at, n, speed, Color32::from_rgb(150, 130, 100), false);
    }

    fn spawn(&self, ctx: &Context, at: Pos2, n: usize, speed: f32, color: Color32, spark: bool) {
        if self.reduced() || !self.effects() {
            return;
        }
        let mut fx = self.fx.lock().unwrap();
        for _ in 0..n.min(400usize.saturating_sub(fx.parts.len())) {
            fx.seed = fx.seed.wrapping_add(1);
            let seed = fx.seed;
            let r = |k: u32| hash(seed, 17, k);
            let a = r(1) * TAU;
            let v = speed * (0.25 + 0.75 * r(2));
            let lift = if spark { -speed * 0.35 } else { 0.0 };
            fx.parts.push(Part {
                pos: at,
                vel: vec2(a.cos() * v, a.sin() * v * if spark { 1.0 } else { 0.35 } + lift),
                life: if spark { 0.5 + r(3) * 0.8 } else { 0.4 + r(3) * 0.4 },
                age: 0.0,
                size: if spark { 1.6 + r(4) * 2.6 } else { 8.0 + r(4) * 12.0 },
                color,
                spark,
                home: ctx.viewport_id(),
                born: now(ctx),
            });
        }
        ctx.request_repaint();
    }

    /// Kurzer Lichtblitz über alles.
    pub fn flash(&self, ctx: &Context, color: Color32, strength: f32) {
        if !self.reduced() && self.effects() {
            self.fx.lock().unwrap().flash = Some((color, strength, ctx.viewport_id()));
            ctx.request_repaint();
        }
    }

    /// Funken und Blitze zeichnen: in jedem Fenster einmal je Bild, ganz am Ende.
    pub fn paint_fx(&self, ctx: &Context) {
        let mut fx = self.fx.lock().unwrap();
        if fx.parts.is_empty() && fx.flash.is_none() {
            return;
        }
        let dt = ctx.input(|i| i.stable_dt).min(0.05);
        let p = ctx.layer_painter(LayerId::new(Order::Tooltip, Id::unique("funken")));
        let (here, t) = (ctx.viewport_id(), now(ctx));
        // abgelaufene auch dann vergessen, wenn ihr Fenster inzwischen zu ist
        fx.parts.retain(|q| t - q.born < f64::from(q.life));
        for q in fx.parts.iter_mut().filter(|q| q.home == here) {
            q.age = (t - q.born) as f32;
            if q.spark {
                q.vel.y += 520.0 * dt;
                q.vel *= 1.0 - 1.4 * dt;
            } else {
                q.vel *= 1.0 - 4.0 * dt;
            }
            q.pos += q.vel * dt;
            let k = (1.0 - q.age / q.life).max(0.0);
            if q.spark {
                let hot = q.color.lerp_to_gamma(Color32::from_rgb(255, 240, 200), k * k);
                p.line_segment([q.pos, q.pos - q.vel * 0.028], Stroke::new(q.size * 0.55 * k.sqrt(), light(hot, k)));
                sprite(&p, &self.glow, q.pos, Vec2::splat(q.size * 7.0), 0.0, light(q.color, k * 0.6));
            } else {
                sprite(&p, &self.glow, q.pos, Vec2::splat(q.size * (3.0 - k)), 0.0, q.color.gamma_multiply(k * 0.22));
            }
        }
        if let Some((c, s, _)) = fx.flash.as_mut().filter(|f| f.2 == here) {
            p.rect_filled(ctx.content_rect(), 0, light(*c, *s * *s));
            *s -= dt * 1.9;
            if *s <= 0.0 {
                fx.flash = None;
            }
        }
        ctx.request_repaint();
    }

    /// Ziehende Schwaden, unten dichter.
    pub fn fog(&self, p: &Painter, r: Rect, t: f64, color: Color32, strength: f32) {
        if !self.effects() {
            return;
        }
        let t = t as f32;
        for (i, (size, vx, vy)) in [(760.0, 13.0, -3.0), (480.0, -19.0, -5.0)].into_iter().enumerate() {
            let origin = r.min + vec2(vx * t + i as f32 * 90.0, vy * t);
            let mut m = Mesh::with_texture(self.smoke.id());
            for y in 0..=6u32 {
                for x in 0..=6 {
                    let (fx, fy) = (x as f32 / 6.0, y as f32 / 6.0);
                    let pos = pos2(egui::lerp(r.x_range(), fx), egui::lerp(r.y_range(), fy));
                    let edge = (fx * 5.0).min((1.0 - fx) * 5.0).min(1.0) * (fy * 1.6).min(1.0);
                    m.vertices.push(Vertex { pos, uv: ((pos - origin) / vec2(size, size * 0.6)).to_pos2(), color: light(color, strength * edge) });
                    if x < 6 && y < 6 {
                        let i = y * 7 + x;
                        m.add_triangle(i, i + 1, i + 8);
                        m.add_triangle(i, i + 8, i + 7);
                    }
                }
            }
            p.add(Shape::mesh(m));
        }
    }

    /// Aufsteigende Glut im Bereich.
    pub fn embers(&self, p: &Painter, r: Rect, t: f64, n: i32) {
        if !self.effects() {
            return;
        }
        for i in 0..n {
            let h = |k: u32| hash(i, 5, k);
            let speed = 0.035 + 0.06 * h(1);
            let run = t * f64::from(speed) + f64::from(h(2));
            let (phase, round) = (run.fract() as f32, run.floor() as i32);
            let t = t as f32;
            let sway = (t * (0.5 + h(3)) + h(4) * TAU).sin() * (12.0 + 26.0 * h(5));
            let x = r.left() + hash(i, round, 9) * r.width() + sway + phase * 60.0 * (h(6) - 0.5);
            let y = r.bottom() + 10.0 - phase * r.height() * (0.7 + 0.5 * h(7));
            let k = (phase * 8.0).min(1.0) * (1.0 - phase).powf(0.8) * (0.65 + 0.35 * (t * (6.0 + 9.0 * h(8)) + h(2) * 9.0).sin());
            let size = 1.0 + 1.9 * h(9);
            let c = Color32::from_rgb(255, 150, 50).lerp_to_gamma(Color32::from_rgb(255, 80, 30), phase);
            sprite(p, &self.glow, pos2(x, y), Vec2::splat(size * 11.0), 0.0, light(c, k * 0.55));
            sprite(p, &self.glow, pos2(x, y), Vec2::splat(size * 3.2), 0.0, light(Color32::from_rgb(255, 225, 160), k));
        }
    }

    /// Drehende Lichtstrahlen hinter etwas Besonderem.
    pub fn rays(&self, p: &Painter, c: Pos2, radius: f32, t: f64, color: Color32, strength: f32) {
        if !self.effects() {
            return;
        }
        let mut m = Mesh::default();
        for i in 0..18 {
            let a = i as f32 / 18.0 * TAU + t as f32 * if i % 2 == 0 { 0.25 } else { 0.16 };
            let w = 0.05 + 0.07 * hash(i, 3, 3);
            let l = radius * (0.65 + 0.35 * hash(i, 4, 4)) * (0.92 + 0.08 * (t as f32 * 3.0 + i as f32).sin());
            let n = m.vertices.len() as u32;
            m.colored_vertex(c, light(color, strength));
            m.colored_vertex(c + Vec2::angled(a - w) * l, Color32::TRANSPARENT);
            m.colored_vertex(c + Vec2::angled(a) * l * 1.02, light(color, strength * 0.12));
            m.colored_vertex(c + Vec2::angled(a + w) * l, Color32::TRANSPARENT);
            m.add_triangle(n, n + 1, n + 2);
            m.add_triangle(n, n + 2, n + 3);
        }
        p.add(Shape::mesh(m));
    }
}

/// Unruhiges Kerzenlicht um 1.
pub fn flicker(t: f64, seed: f32) -> f32 {
    let (t, s) = ((t % 1000.0) as f32, seed * 1.7);
    1.0 + 0.13 * (t * 9.1 + s).sin() + 0.09 * (t * 14.7 + s * 2.0).sin() + 0.08 * (t * 3.3 + s).sin()
}

const CLOSE: f64 = 0.42;
const HOLD: f64 = 0.16;
const OPEN: f64 = 0.7;

/// Schweres Tor zwischen zwei Bildschirmen.
#[derive(Default)]
pub struct Gate {
    start: Option<f64>,
    slammed: bool,
}

impl Gate {
    /// Beginnt zuzufallen.
    pub fn close(&mut self, ctx: &Context) {
        self.start = Some(now(ctx));
        self.slammed = false;
    }
    /// Beginnt geschlossen und öffnet sich.
    pub fn open(&mut self, ctx: &Context) {
        self.start = Some(now(ctx) - CLOSE - HOLD * 0.5);
        self.slammed = true;
    }

    /// Zeichnet das Tor; true, solange es ganz zu ist (dann den Bildschirm wechseln).
    pub fn show(&mut self, ctx: &Context, kit: &Kit) -> bool {
        let Some(start) = self.start else { return true };
        let t = now(ctx) - start;
        if kit.reduced() || t > CLOSE + HOLD + OPEN {
            self.start = None;
            return true;
        }
        ctx.request_repaint();
        let shut = if t < CLOSE {
            ((t / CLOSE) as f32).powi(3)
        } else if t < CLOSE + HOLD {
            1.0
        } else {
            1.0 - ease_in_out(((t - CLOSE - HOLD) / OPEN) as f32)
        };
        let r = ctx.content_rect();
        // Eingaben abfangen, solange das Tor sich bewegt
        egui::Area::new(Id::unique("tor-sperre")).order(Order::Tooltip).fixed_pos(r.min).show(ctx, |ui| ui.allocate_exact_size(r.size(), egui::Sense::click_and_drag()));
        let p = ctx.layer_painter(LayerId::new(Order::Tooltip, Id::unique("tor")));
        let bounce = if (CLOSE..CLOSE + HOLD).contains(&t) { ((t - CLOSE) * 60.0).sin() as f32 * 4.0 * (1.0 - (t - CLOSE) / HOLD) as f32 } else { 0.0 };
        let half = r.width() / 2.0;
        let c = r.center();
        let size = (r.height() * 0.66).min(r.width() * 0.6);
        let turn = ease_out(((t - CLOSE) / 0.6) as f32) * 0.8;
        for side in [-1.0f32, 1.0] {
            let dx = side * ((1.0 - shut) * (half + 60.0) + bounce.abs());
            let door = if side < 0.0 { Rect::from_min_max(r.min, pos2(c.x, r.bottom())) } else { Rect::from_min_max(pos2(c.x, r.top()), r.max) }.translate(vec2(dx, 0.0));
            // Schatten vor der Türkante
            let edge = if side < 0.0 { door.right() } else { door.left() };
            for i in 0..6 {
                let w = 8.0 * (i + 1) as f32;
                p.rect_filled(Rect::from_x_y_ranges(if side < 0.0 { edge..=edge + w } else { edge - w..=edge }, r.y_range()), 0, Color32::from_black_alpha(26));
            }
            let q = p.with_clip_rect(door);
            q.add(tile(&kit.table, door, door.min, 520.0, Color32::from_rgb(190, 175, 165)));
            q.add(super::inner_shadow(door, 160.0, Color32::from_black_alpha(190)));
            q.add(kit.window.shape(door.expand(1.0), 110.0, Color32::WHITE));
            let hub = c + vec2(dx, 0.0);
            kit.shade(&q, hub, Vec2::splat(size * 0.66), 0.9);
            kit.shine(&q, hub, Vec2::splat(size * 0.8), Color32::from_rgb(255, 150, 60), 0.4 * shut);
            sprite(&q, &kit.ring, hub, Vec2::splat(size), turn, Color32::WHITE);
            if let Some(logo) = &kit.pictures.logo {
                kit.shade(&q, hub, Vec2::splat(size * 0.36), 0.9);
                sprite(&q, logo, hub, Vec2::splat(size * 0.46), 0.0, Color32::WHITE);
            } else {
                sprite(&q, &kit.circle, hub, Vec2::splat(size * 0.68), -turn, light(theme::BRASS_HI, 0.6));
            }
        }
        if t >= CLOSE && !self.slammed {
            self.slammed = true;
            for i in 0..9 {
                let y = egui::lerp(r.y_range(), (i as f32 + 0.5) / 9.0);
                kit.dust(ctx, pos2(c.x, y), 7, 260.0);
                kit.sparks(ctx, pos2(c.x, y), 5, 240.0, Color32::from_rgb(255, 160, 60));
            }
        }
        (CLOSE..CLOSE + HOLD).contains(&t)
    }
}

/// Lässt alles, was in diesem Bild auf der Ebene liegt, aufspringen (`t` = 0..1).
pub fn pop(ctx: &Context, layer: LayerId, center: Pos2, t: f32) {
    if t < 1.0 {
        let s = 0.9 + 0.1 * ease_back(t);
        ctx.transform_layer_shapes(layer, egui::emath::TSTransform::new(center.to_vec2() * (1.0 - s), s));
    }
}
