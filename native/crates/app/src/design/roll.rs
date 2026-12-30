//! Ein Wurf auf dem Tisch: Die Würfel rollen herein, bleiben mit dem Ergebnis nach oben liegen, dann erscheint die Summe.
use super::dice3d::{render, Die, Kind, Look};
use super::math::*;
use super::{kit, light, now, rest, sprite, Kit};
use crate::theme::{self, body as text, bold, head};
use egui::{pos2, vec2, Align2, Color32, Context, Id, LayerId, Order, Painter, Pos2, Rect, TextureHandle, TextureOptions, Vec2};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mood {
    Plain,
    Good,
    Bad,
    /// natürliche 20 / kritischer Erfolg
    Triumph,
    /// natürliche 1 / Patzer
    Doom,
}

impl Mood {
    /// Farbe auf Pergament
    pub fn ink(self) -> Color32 {
        match self {
            Mood::Triumph => Color32::from_rgb(0x7a, 0x4a, 0x00),
            Mood::Good => Color32::from_rgb(0x2a, 0x55, 0x24),
            Mood::Bad | Mood::Doom => Color32::from_rgb(0x90, 0x1c, 0x0c),
            Mood::Plain => Color32::from_rgb(0x33, 0x1c, 0x0c),
        }
    }
    /// Farbe auf dunklem Grund
    pub fn glow(self) -> Color32 {
        match self {
            Mood::Triumph => Color32::from_rgb(255, 208, 100),
            Mood::Good => theme::MOSS,
            Mood::Bad => theme::EMBER,
            Mood::Doom => Color32::from_rgb(255, 82, 48),
            Mood::Plain => theme::BRASS_HI,
        }
    }
}

struct Rolling {
    cast: Cast,
    delay: f32,
    time: f32,
    from: Vec2,
    tilt: (f32, f32, f32),
    turns: f32,
    tex: Option<TextureHandle>,
    done: bool,
    hits: usize,
}

/// Was über den Wurf zu sagen ist.
pub struct Caption {
    /// Protokolleintrag, dessen Ergebnis bis zum Liegenbleiben verborgen ist
    pub id: String,
    pub title: String,
    pub total: String,
    pub verdict: String,
    pub mood: Mood,
    pub color: Color32,
}

/// Ein Würfel im Wurf: `drop` = zählt nicht, `star` = trägt den besonderen Effekt.
pub struct Cast {
    pub die: Die,
    pub drop: bool,
    pub star: bool,
}

pub struct RollShow {
    pub caption: Caption,
    dice: Vec<Rolling>,
    more: usize,
    start: Option<f64>,
    burst: bool,
    stamped: bool,
}

const MAX: usize = 18;
/// Zeitpunkte (Anteil der Flugzeit), zu denen der Würfel aufschlägt, und die Sprunghöhe danach
const BOUNCE: [(f32, f32); 5] = [(-0.3, 120.0), (0.32, 74.0), (0.6, 34.0), (0.79, 13.0), (0.92, 4.0)];

fn height(t: f32) -> f32 {
    for (i, &(a, h)) in BOUNCE.iter().enumerate() {
        let b = BOUNCE.get(i + 1).map_or(1.0, |x| x.0);
        if t < b {
            let k = (t - a) / (b - a);
            return 4.0 * h * k * (1.0 - k);
        }
    }
    0.0
}

impl RollShow {
    pub fn new(caption: Caption, mut cast: Vec<Cast>) -> RollShow {
        let more = cast.len().saturating_sub(MAX);
        cast.truncate(MAX);
        let seed = (pnp_core::util::random() * 1e6) as i32;
        let dice = cast
            .into_iter()
            .enumerate()
            .map(|(i, cast)| {
                let r = |k: u32| hash(seed, i as i32, k);
                Rolling {
                    cast,
                    delay: i as f32 * 0.05 + r(1) * 0.08,
                    time: 1.05 + r(2) * 0.35,
                    from: vec2(0.75 + 0.35 * r(3), 0.35 + 0.5 * r(4)),
                    tilt: ((r(5) - 0.5) * 0.16, (r(6) - 0.5) * 0.2, (r(7) - 0.5) * 0.5),
                    turns: 9.0 + 5.0 * r(8),
                    tex: None,
                    done: false,
                    hits: 0,
                }
            })
            .collect();
        RollShow { caption, dice, more, start: None, burst: false, stamped: false }
    }

    fn landed_at(&self) -> f32 {
        self.dice.iter().map(|d| d.delay + d.time).fold(0.0, f32::max)
    }

    /// Sekunden vom Start bis alle Würfel liegen.
    pub fn flight(&self) -> f32 {
        self.landed_at()
    }

    /// Rollen die Würfel noch? (Solange verrät auch das Protokoll nichts.)
    pub fn rolling(&self, ctx: &Context) -> bool {
        !kit(ctx).reduced() && self.start.is_none_or(|s| ((now(ctx) - s) as f32) < self.landed_at())
    }

    /// Zeichnet den Wurf über `area`; false, wenn alles vorbei ist.
    pub fn show(&mut self, ctx: &Context, area: Rect) -> bool {
        let kit = kit(ctx);
        let mood = self.caption.mood;
        let landed = self.landed_at();
        // ohne Animation gleich das Ergebnis zeigen
        let skip = if kit.reduced() { f64::from(landed) } else { 0.0 };
        let start = *self.start.get_or_insert(now(ctx) - skip);
        let t = (now(ctx) - start) as f32;
        let special = matches!(mood, Mood::Triumph | Mood::Doom);
        let stay = landed + if special { 4.2 } else { 2.9 };
        let end = stay + 0.45;
        if t > end {
            return false;
        }
        let mut p = ctx.layer_painter(LayerId::new(Order::Foreground, Id::unique("wurf"))).with_clip_rect(area);
        p.multiply_opacity(1.0 - step(stay, end, t));

        // Aufstellung
        let n = self.dice.len().max(1);
        let cols = if n <= 5 { n } else { n.div_ceil(if n > 12 { 3 } else { 2 }) };
        let rows = n.div_ceil(cols);
        let size = [176.0, 150.0, 132.0, 118.0, 106.0, 104.0, 104.0, 98.0, 98.0, 92.0].get(n - 1).copied().unwrap_or(80.0f32);
        let size = size.min(area.width() / (cols as f32 + 0.6)).min(area.height() * 0.3);
        let top = area.center().y - (rows as f32 * size + 140.0) / 2.0;
        let mid = pos2(area.center().x, top + rows as f32 * size / 2.0);
        let spot = |i: usize| {
            let row = i / cols;
            let in_row = if row + 1 == rows { n - row * cols } else { cols };
            pos2(area.center().x + ((i % cols) as f32 - (in_row as f32 - 1.0) / 2.0) * size, top + (row as f32 + 0.5) * size)
        };

        let accent = if special { mood.glow() } else { self.caption.color.lerp_to_gamma(theme::BRASS_HI, 0.45) };
        let come = ease_out(t / 0.45);
        let done = step(landed, landed + 0.3, t);
        kit.shade(&p, mid + vec2(0.0, 50.0), vec2(area.width() * 0.62, area.height() * 0.66), 0.8 * come);
        let round = (cols as f32 * size * 1.25).max(rows as f32 * size * 1.9).clamp(260.0, area.height() * 1.1);
        let power = 0.16 + if special { 0.5 * done } else { 0.1 * done };
        let turn = if special { t } else { t.min(landed + 0.9) } * 0.35;
        sprite(&p, &kit.circle, mid, Vec2::splat(round * (0.7 + 0.3 * come)), turn, light(accent, power * come));
        if special && t > landed {
            let k = t - landed;
            kit.rays(&p, mid, round * 0.85 * ease_out(k * 1.6), f64::from(t), accent, 0.42 * done);
            let wave = ease_out(k / 0.8);
            p.circle_stroke(mid, round * wave, egui::Stroke::new(7.0 * (1.0 - wave), light(accent, 0.8 * (1.0 - wave))));
            if !self.burst {
                self.burst = true;
                let at = self.dice.iter().position(|d| d.cast.star).map_or(mid, spot);
                if mood == Mood::Triumph {
                    kit.sparks(ctx, at, 150, 620.0, Color32::from_rgb(255, 180, 60));
                    kit.flash(ctx, Color32::from_rgb(255, 205, 120), 0.62);
                } else {
                    kit.sparks(ctx, at, 60, 330.0, Color32::from_rgb(255, 50, 20));
                    kit.dust(ctx, at, 40, 420.0);
                    kit.flash(ctx, Color32::from_rgb(200, 20, 5), 0.6);
                }
            }
        }
        let shake = if mood == Mood::Doom && t > landed && !kit.reduced() { (1.0 - (t - landed) / 0.5).max(0.0) } else { 0.0 };
        let jolt = vec2((t * 91.0).sin(), (t * 77.0).cos()) * 9.0 * shake;

        let ppp = ctx.pixels_per_point();
        let moving = self.dice.iter().filter(|d| !d.done).count().max(1);
        // Rechenzeit begrenzen: in Bewegung gröber, liegend fein
        let limit = (80_000.0 / moving as f32).sqrt().min(232.0);
        let color = Look::of(self.caption.color);
        for (i, d) in self.dice.iter_mut().enumerate() {
            let to = spot(i) + jolt;
            let k = ((t - d.delay) / d.time).clamp(0.0, 1.0);
            if t < d.delay {
                continue;
            }
            let from = area.center() + vec2(d.from.x * area.width() * 0.85, d.from.y * area.height());
            let run = 1.0 - (1.0 - k).powf(2.1);
            let ground = from + (to - from) * run;
            let h = height(k) * size / 110.0;
            let grow = 1.0 + h / 420.0;
            let glow = if d.cast.star && special { done } else { 0.0 };
            let (gold, doom) = if mood == Mood::Doom { (0.0, glow) } else { (glow * 0.8, 0.0) };
            // Nur solange sich Körper oder Glanz ändern; das Pulsieren danach macht der Lichtschein
            let live = k < 1.0 || (glow > 0.0 && glow < 1.0);
            if live || !d.done {
                let want = size * 1.3 * grow * ppp;
                let px = want.min(if k < 1.0 { limit } else if live { 232.0 } else { 384.0 });
                let left = (1.0 - k).powf(1.7) * d.turns;
                let dir = to - from;
                let die = &d.cast.die;
                let base = matmul(&rotation([0.0, 0.0, 1.0], d.tilt.2 * if die.kind == Kind::D6 { 0.6 } else { 0.5 }), &rest(die.kind, d.tilt.0, d.tilt.1));
                let rot = matmul(&rotation([dir.y, dir.x, 0.0], -left), &die.facing(&base));
                let img = render(die, &rot, &Look { glow: gold, doom, ..color }, &kit.marble, px.max(32.0) as usize);
                match &mut d.tex {
                    Some(t) => t.set(img, TextureOptions::LINEAR),
                    None => d.tex = Some(ctx.load_texture("wurf", img, TextureOptions::LINEAR)),
                }
                d.done = !live;
            }
            let hits = BOUNCE.iter().skip(1).filter(|b| b.0 <= k).count();
            if hits > d.hits {
                d.hits = hits;
                if hits <= 3 {
                    kit.dust(ctx, ground + vec2(0.0, size * 0.3), 10 / hits, 190.0);
                }
            }
            let dim = if d.cast.drop { 1.0 - 0.62 * done } else { 1.0 };
            let soft = 1.0 + h / 120.0;
            kit.shade(&p, ground + vec2(size * 0.08 + h * 0.4, size * 0.16 + h * 0.3), vec2(size * 0.62, size * 0.52) * soft, 0.85 / soft * dim);
            if glow > 0.0 {
                let pulse = if kit.reduced() { 0.0 } else { 0.14 * (t * 5.0).sin() };
                kit.shine(&p, ground, Vec2::splat(size * 1.2), accent, (0.55 + pulse) * glow);
            }
            if let Some(tex) = &d.tex {
                sprite(&p, tex, ground - vec2(0.0, h * 0.75), Vec2::splat(size * 1.3 * grow), 0.0, Color32::WHITE.gamma_multiply(dim));
            }
        }
        if t > landed {
            let at = pos2(area.center().x, top + rows as f32 * size + 14.0) + jolt;
            self.plaque(ctx, &kit, &p, at, t - landed, accent, area);
        }
        if t < landed + 0.9 || (special && !kit.reduced()) || t > stay {
            ctx.request_repaint();
        } else {
            ctx.request_repaint_after(std::time::Duration::from_secs_f32(stay - t + 0.01));
        }
        true
    }

    #[allow(clippy::too_many_arguments)]
    fn plaque(&mut self, ctx: &Context, kit: &Kit, p: &Painter, top: Pos2, age: f32, accent: Color32, area: Rect) {
        let k = if kit.reduced() { 1.0 } else { age / 0.38 };
        let cap = &self.caption;
        let mut title = cap.title.clone();
        if self.more > 0 {
            title.push_str(&format!(" (+{} weitere Würfel)", self.more));
        }
        let title = p.layout(title, text(15.5), theme::PARCH_INK, (area.width() - 160.0).clamp(160.0, 400.0));
        let ink = cap.mood.ink();
        let special = matches!(cap.mood, Mood::Triumph | Mood::Doom);
        let verdict = (!cap.verdict.is_empty()).then(|| p.layout_no_wrap(cap.verdict.clone(), bold(17.0), ink));
        let w = title.size().x.max(150.0) + if special { 124.0 } else { 72.0 };
        let h = 82.0 + title.size().y + verdict.as_ref().map_or(0.0, |v| v.size().y);
        let r = Rect::from_center_size(top + vec2(0.0, h / 2.0), vec2(w * ease_back(k).max(0.05), h));
        let show = step(0.35, 1.0, k);
        kit.shade(p, r.center() + vec2(0.0, 10.0), r.size() * 0.62, 0.8);
        if special {
            kit.shine(p, r.center(), r.size() * 0.95, accent, 0.4);
        }
        p.add(super::parchment(kit, r, 34.0));
        let q = p.with_clip_rect(r.intersect(p.clip_rect()));
        let fade = |c: Color32| c.gamma_multiply(show);
        q.galley_with_override_text_color(pos2(r.center().x - title.size().x / 2.0, r.top() + 16.0), title.clone(), fade(theme::PARCH_INK));
        let y = r.top() + 16.0 + title.size().y;
        let s = 50.0 + 26.0 * (1.0 - ease_out(k * 0.8));
        q.text(pos2(r.center().x, y + 25.0), Align2::CENTER_CENTER, &cap.total, head(s), fade(ink));
        if let Some(v) = verdict {
            q.galley_with_override_text_color(pos2(r.center().x - v.size().x / 2.0, y + 48.0), v, fade(ink));
        }
        // Siegel drauf: der kritische Erfolg ist amtlich
        if let (Mood::Triumph, Some(seal)) = (cap.mood, &kit.pictures.seal) {
            let k = if kit.reduced() { 1.0 } else { (age - 0.55) / 0.16 };
            if k > 0.0 {
                let at = r.right_center() + vec2(-14.0, 14.0);
                let size = 82.0 * (1.0 + 1.6 * (1.0 - k.min(1.0)).powi(2));
                kit.shade(p, at + vec2(2.0, 5.0), Vec2::splat(size * 0.6), 0.7);
                sprite(p, seal, at, Vec2::splat(size), 0.18, Color32::WHITE.gamma_multiply(k.min(1.0)));
                if k >= 1.0 && !self.stamped {
                    self.stamped = true;
                    kit.dust(ctx, at, 16, 260.0);
                    kit.sparks(ctx, at, 24, 300.0, Color32::from_rgb(255, 90, 50));
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wuerfel_kommen_zur_ruhe() {
        assert!(height(1.0) == 0.0 && height(0.0) > 50.0);
        for b in &BOUNCE[1..] {
            assert!(height(b.0) < 1.0);
        }
    }
}
