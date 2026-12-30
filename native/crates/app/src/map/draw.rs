//! Zeichnen der Karte: Gelände, Gitter, Figuren, Licht, Nebel, Beschriftungen und Überlagerungen.
use super::*;
use crate::terrain::Job;
use crate::theme::{self, bold};
use egui::{pos2, vec2, Align2, Color32, CornerRadius, Painter, Pos2, Rect, Shape as Sh, Stroke, StrokeKind, TextureOptions, Ui, Vec2};


const N: i32 = 8; // Zellen je Geländekachel
const PING_MS: f32 = 2200.0;

fn uv() -> Rect {
    Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0))
}

fn circle_points(c: Pos2, r: f32) -> Vec<Pos2> {
    (0..=48).map(|i| c + Vec2::angled(i as f32 / 48.0 * std::f32::consts::TAU) * r).collect()
}

fn chip(p: &Painter, text: &str, at: Pos2) {
    let g = p.layout_no_wrap(text.to_string(), bold(14.0), Color32::from_rgb(0xff, 0xf4, 0xd6));
    let r = Rect::from_center_size(at, g.size() + vec2(14.0, 6.0));
    p.rect(r, CornerRadius::same(6), Color32::from_rgba_unmultiplied(12, 18, 20, 232), Stroke::new(1.0, Color32::from_rgba_unmultiplied(255, 240, 200, 128)), StrokeKind::Inside);
    p.galley(r.center() - g.size() / 2.0, g, Color32::WHITE);
}

fn distance(sc: &Scene, cells: f32) -> String {
    let v = f64::from(cells) * sc.grid.size;
    let n = format!("{:.1}", v).replace(".0", "").replace('.', ",");
    format!("{n} {}", sc.grid.unit)
}

impl MapView {
    pub(super) fn draw(&mut self, ui: &mut Ui, rect: Rect, art: &mut Art, v: &View) {
        let ctx = ui.ctx().clone();
        let p = ui.painter_at(rect);
        let sc = v.scene;
        let world = Rect::from_min_size(self.to_screen(rect, Vec2::ZERO), vec2(sc.w as f32, sc.h as f32) * self.cam.s);
        // Die Karte liegt gerahmt auf der Tischplatte
        let kit = crate::design::kit(&ctx);
        let size = (self.cam.s * 16.0).clamp(420.0, 900.0);
        p.add(crate::design::tile(&kit.table, rect, world.min, size, Color32::from_rgb(168, 154, 144)));
        p.add(crate::design::inner_shadow(rect, 150.0, Color32::from_black_alpha(170)));
        p.add(egui::epaint::Shadow { offset: [0, 12], blur: 44, spread: 8, color: Color32::from_black_alpha(210) }.as_shape(world, 0));
        p.rect_filled(world, 0, theme::VOID);
        self.draw_terrain(&ctx, &p, rect, world, sc);
        self.draw_grid(&p, rect, sc);

        let tokens = self.tokens(v);
        for t in &tokens {
            let pos = self.pos_of(t);
            // Beim Ziehen bleibt am Ausgangsort ein Schatten mit Weg stehen.
            if (pos.0 - t.x).abs() + (pos.1 - t.y).abs() > 0.01 && self.drag.is_some() {
                let a = self.to_screen(rect, vec2(t.x as f32, t.y as f32));
                let b = self.to_screen(rect, vec2(pos.0 as f32, pos.1 as f32));
                self.draw_token(&ctx, &p, art, t, a, 90);
                p.extend(Sh::dashed_line(&[a, b], Stroke::new(2.5, Color32::from_rgb(255, 248, 225)), 8.0, 6.0));
            }
        }
        for t in &tokens {
            let (x, y) = self.pos_of(t);
            let c = self.to_screen(rect, vec2(x as f32, y as f32));
            if rect.expand(self.cam.s * (t.size as f32 + 1.0)).contains(c) {
                self.draw_token(&ctx, &p, art, t, c, if t.hidden { 128 } else { 255 });
                if t.hidden {
                    p.extend(Sh::dashed_line(&circle_points(c, self.cam.s * t.size as f32 * 0.49), Stroke::new(1.5, Color32::from_rgb(230, 240, 255)), 6.0, 4.0));
                }
            }
        }

        self.draw_light(&ctx, &p, world, sc, &tokens);
        self.draw_shapes(&p, rect, sc);
        self.draw_fog(&ctx, &p, world, sc, v.gm);
        self.draw_exits(&p, rect, art, v);
        for t in &tokens {
            self.draw_decor(&p, rect, art, v, t);
        }
        self.draw_weather(&ctx, &p, rect, &sc.weather);
        let corner = (self.cam.s * 2.2).clamp(40.0, 84.0);
        let rail = corner * 0.15;
        p.add(kit.window.shape(world.expand(rail), corner, Color32::WHITE));
        self.draw_overlay(&ctx, &p, rect, art, v, &tokens);
        self.draw_combat(&ctx, &p, rect, v);
    }

    fn draw_terrain(&mut self, ctx: &egui::Context, p: &Painter, rect: Rect, world: Rect, sc: &Scene) {
        let done: Vec<_> = self.worker.poll().collect();
        for (key, img) in done {
            if let Some((ck, hash)) = self.jobs.remove(&key) {
                let chunk = self.chunks.entry(ck).or_default();
                chunk.tex = Some(ctx.load_texture("gelände", img, TextureOptions::LINEAR));
                chunk.hash = hash;
                chunk.pending = None;
            }
        }
        if let Some(o) = &self.overview {
            p.image(o.id(), world, uv(), Color32::WHITE);
        }
        let px = self.cam.s * ctx.pixels_per_point();
        let res: u32 = if px <= 38.0 { 32 } else if px <= 86.0 { 64 } else { 96 };
        let a = self.to_world(rect, rect.left_top());
        let b = self.to_world(rect, rect.right_bottom());
        let (cw, ch) = ((sc.w as i32 + N - 1) / N, (sc.h as i32 + N - 1) / N);
        for cy in (a.y as i32 / N).max(0)..=(b.y as i32 / N).min(ch - 1) {
            for cx in (a.x as i32 / N).max(0)..=(b.x as i32 / N).min(cw - 1) {
                let key = (res, cx, cy);
                let chunk = self.chunks.entry(key).or_default();
                chunk.used = self.frame;
                if chunk.seen.0 != self.rows_rev {
                    // Inhalt samt Umfeld (verschneites Dickicht wirkt 5 Zellen weit)
                    let area: Vec<&[char]> = self.rows[(cy * N - 5).max(0) as usize..((cy + 1) * N + 5).min(self.rows.len() as i32).max(0) as usize]
                        .iter()
                        .map(|r| &r[(cx * N - 5).max(0) as usize..(((cx + 1) * N + 5).max(0) as usize).min(r.len())])
                        .collect();
                    chunk.seen = (self.rows_rev, hash_of((&area, sc.w, sc.h)));
                }
                let hash = chunk.seen.1;
                let (w, h) = ((sc.w as i32 - cx * N).min(N), (sc.h as i32 - cy * N).min(N));
                if (chunk.tex.is_none() || chunk.hash != hash) && chunk.pending != Some(hash) {
                    chunk.pending = Some(hash);
                    self.job_seq += 1;
                    self.jobs.insert(self.job_seq, (key, hash));
                    self.worker.request(Job { key: self.job_seq, rows: self.rows.clone(), x: cx * N, y: cy * N, w, h, res });
                }
                let tex = self.chunks[&key].tex.clone().or_else(|| [64, 32, 96].iter().find_map(|r| self.chunks.get(&(*r, cx, cy))?.tex.clone()));
                if let Some(t) = tex {
                    let min = self.to_screen(rect, vec2((cx * N) as f32, (cy * N) as f32));
                    p.image(t.id(), Rect::from_min_size(min, vec2(w as f32, h as f32) * self.cam.s), uv(), Color32::WHITE);
                }
            }
        }
        if self.chunks.len() > 160 {
            let frame = self.frame;
            self.chunks.retain(|_, c| c.used == frame || c.pending.is_some());
        }
    }

    fn draw_grid(&self, p: &Painter, rect: Rect, sc: &Scene) {
        let s = self.cam.s;
        if !sc.grid.on || s < 9.0 {
            return;
        }
        let alpha = (sc.grid.alpha as f32).clamp(0.0, 1.0) * ((s - 9.0) / 16.0).clamp(0.25, 1.0);
        let stroke = Stroke::new(1.0, Color32::from_hex(&sc.grid.color).unwrap_or(Color32::BLACK).gamma_multiply(alpha));
        let open = |x: i32, y: i32| layers::cell(&self.rows, x, y).is_some_and(|c| !matches!(c, '.' | '?' | 'V' | '#' | 'B' | 'T' | 'X' | 'F'));
        // zusammenhängende Stücke als je eine Linie
        for (outer, inner, horizontal) in [(sc.h as i32, sc.w as i32, true), (sc.w as i32, sc.h as i32, false)] {
            for a in 0..=outer {
                let mut from = None;
                for b in 0..=inner {
                    let on = b < inner && if horizontal { open(b, a) || open(b, a - 1) } else { open(a, b) || open(a - 1, b) };
                    match (on, from) {
                        (true, None) => from = Some(b),
                        (false, Some(f)) => {
                            let pt = |b: i32| if horizontal { vec2(b as f32, a as f32) } else { vec2(a as f32, b as f32) };
                            p.line_segment([self.to_screen(rect, pt(f)), self.to_screen(rect, pt(b))], stroke);
                            from = None;
                        }
                        _ => {}
                    }
                }
            }
        }
    }

    fn draw_token(&self, ctx: &egui::Context, p: &Painter, art: &mut Art, t: &Token, c: Pos2, alpha: u8) {
        let side = t.size as f32 * self.cam.s;
        let tint = Color32::from_white_alpha(alpha);
        let ppp = ctx.pixels_per_point();
        if crate::map::is_bag(t) {
            // eigener Sockel mit Goldring, damit man Hingelegtes auf jedem Boden erkennt
            let fade = f32::from(alpha) / 255.0;
            p.circle_filled(c, side * 0.78, Color32::from_rgb(0xff, 0xd8, 0x70).gamma_multiply(0.16 * fade));
            p.circle_filled(c, side * 0.56, Color32::from_rgba_unmultiplied(18, 14, 8, 220).gamma_multiply(fade));
            p.circle_stroke(c, side * 0.56, Stroke::new((side * 0.07).max(1.5), Color32::from_rgb(0xf0, 0xc4, 0x5a).gamma_multiply(fade)));
            let icon = Rect::from_center_size(c, Vec2::splat(side * 0.82));
            let color = if t.art.starts_with("up:") { tint } else { Color32::from_rgb(0xff, 0xe9, 0xb0).gamma_multiply(fade) };
            art.paint(p, &t.art, icon, color);
            return;
        }
        if t.layer == "prop" && art.draw_prop(p, &t.art, &t.color, c, side, t.rot as f32, t.flip, tint) {
            return;
        }
        let d = side * if t.layer == "prop" { 0.8 } else { 0.92 };
        if let Some(tex) = art.disc(ctx, &t.art, &t.color, d * 1.3 * ppp, t.rot as f32, t.flip) {
            p.image(tex.id(), Rect::from_center_size(c, Vec2::splat(d * 1.3)), uv(), tint);
        }
        if crate::art::wants_initials(&t.art) {
            let text = t.art.strip_prefix("tx:").map(str::to_string).unwrap_or_else(|| t.name.split_whitespace().filter_map(|w| w.chars().next()).collect());
            let text: String = text.chars().take(2).collect::<String>().to_uppercase();
            p.text(c, Align2::CENTER_CENTER, text, bold(d * 0.42), theme::INK.gamma_multiply(f32::from(alpha) / 255.0));
        }
    }

    fn draw_light(&mut self, ctx: &egui::Context, p: &Painter, world: Rect, sc: &Scene, tokens: &[&Token]) {
        let lit: Vec<(&Token, (f64, f64))> = tokens.iter().filter(|t| t.light > 0.0).map(|t| (*t, self.pos_of(t))).collect();
        let key = hash_of((
            &sc.tint,
            &sc.id,
            self.rows_rev,
            lit.iter().map(|(t, pos)| (pos.0.to_bits(), pos.1.to_bits(), t.light.to_bits(), &t.color)).collect::<Vec<_>>(),
        ));
        if self.light.as_ref().is_none_or(|l| l.0 != key) {
            let lights = lit
                .iter()
                .map(|(t, pos)| {
                    let color = (t.layer == "prop" && t.art.starts_with("gi:")).then(|| theme::hex(&t.color));
                    layers::Light {
                        x: pos.0 as f32,
                        y: pos.1 as f32,
                        r: t.light as f32 + 0.5,
                        color: color.map(|c| (f32::from(c.r()), f32::from(c.g()), f32::from(c.b()))),
                        terrain: false,
                    }
                })
                .collect();
            let (shade, glow) = layers::lightmaps(sc, &self.rows, lights);
            let load = |i: Option<egui::ColorImage>| i.map(|i| ctx.load_texture("licht", i, TextureOptions::LINEAR));
            self.light = Some((key, load(shade), load(glow)));
        }
        if let Some((_, shade, glow)) = &self.light {
            for t in [shade, glow].into_iter().flatten() {
                p.image(t.id(), world, uv(), Color32::WHITE);
            }
        }
    }

    /// Zeichnungen (aus der Web-Version oder von anderen).
    fn draw_shapes(&self, p: &Painter, rect: Rect, sc: &Scene) {
        for d in sc.draws.values() {
            let pts: Vec<Pos2> = d.pts.as_chunks::<2>().0.iter().map(|c| self.to_screen(rect, vec2(c[0] as f32, c[1] as f32))).collect();
            let Some(&first) = pts.first() else { continue };
            let color = theme::hex(&d.color);
            let width = d.width.max(1.0) as f32 / 64.0 * self.cam.s;
            let stroke = Stroke::new(width, color);
            match (d.kind.as_str(), pts.get(1)) {
                ("text", _) => {
                    let size = (d.width as f32 * 0.09).max(0.3) * self.cam.s;
                    p.text(first + vec2(1.5, 1.5), Align2::CENTER_CENTER, &d.text, bold(size), Color32::from_black_alpha(200));
                    p.text(first, Align2::CENTER_CENTER, &d.text, bold(size), color);
                }
                ("rect", Some(&b)) => {
                    if super::sketch::filled(d) {
                        p.rect_filled(Rect::from_two_pos(first, b), 0, color.gamma_multiply(0.4));
                    }
                    p.rect_stroke(Rect::from_two_pos(first, b), 0, stroke, StrokeKind::Middle);
                }
                ("circle", Some(&b)) => {
                    if super::sketch::filled(d) {
                        p.circle_filled(first, first.distance(b), color.gamma_multiply(0.4));
                    }
                    p.circle_stroke(first, first.distance(b), stroke);
                }
                _ => {
                    p.add(Sh::line(pts, stroke));
                }
            }
        }
    }

    fn draw_fog(&mut self, ctx: &egui::Context, p: &Painter, world: Rect, sc: &Scene, gm: bool) {
        let key = hash_of((&sc.id, &sc.fog.mode, &sc.fog.rows, gm, self.rows_rev));
        if self.fog.as_ref().is_none_or(|f| f.0 != key) {
            self.fog = Some((key, layers::fog_mask(sc, &self.rows, gm).map(|i| ctx.load_texture("nebel", i, TextureOptions::LINEAR))));
        }
        if let Some((_, Some(t))) = &self.fog {
            p.image(t.id(), world, uv(), Color32::WHITE);
        }
    }

    /// Lebensbalken, Zustände und Name: über Licht und Nebel.
    fn draw_decor(&self, p: &Painter, rect: Rect, art: &mut Art, v: &View, t: &Token) {
        let (x, y) = self.pos_of(t);
        let cell = self.cam.s;
        let c = self.to_screen(rect, vec2(x as f32, y as f32));
        let size = t.size as f32;
        let r = size / 2.0 * 0.92 * cell;
        if !rect.expand(cell * (size + 1.0)).contains(c) {
            return;
        }
        let label = |p: &Painter, text: &str, at: Pos2| {
            let fs = (cell * 0.23).clamp(11.0, 15.0);
            let mut s: String = text.chars().take(23).collect();
            if text.chars().count() > 23 {
                s.push('…');
            }
            let g = p.layout_no_wrap(s, bold(fs), Color32::from_rgb(0xf3, 0xee, 0xe2));
            let back = Rect::from_center_size(at + vec2(0.0, fs * 0.65), vec2(g.size().x + fs * 0.8, fs * 1.35));
            p.rect_filled(back, CornerRadius::same(9), Color32::from_rgba_unmultiplied(10, 14, 16, 190));
            p.galley(back.center() - g.size() / 2.0, g, Color32::WHITE);
        };
        if t.layer == "prop" {
            let over = crate::map::is_bag(t) && self.hover.and_then(|w| self.hit(v, w)).as_deref() == Some(t.id.as_str());
            let name = match t.loot.as_ref().filter(|_| over) {
                Some(l) if !l.items.is_empty() => l.items.values().map(|i| if i.qty == 1.0 { i.name.clone() } else { format!("{}× {}", pnp_core::util::fmt_num(i.qty), i.name) }).collect::<Vec<_>>().join(", "),
                _ => t.name.clone(),
            };
            if (over || self.selection.contains(&t.id)) && !name.is_empty() {
                label(p, &name, c + vec2(0.0, size / 2.0 * cell + 8.0));
            }
            return;
        }
        if let Some((cur, max)) = health(v.state, &t.char) {
            if cell >= 14.0 {
                let w = r * 1.6;
                let h = (0.085 * cell).max(4.0) * size.sqrt().min(1.6);
                let back = Rect::from_min_size(pos2(c.x - w / 2.0, c.y + r * 0.74), vec2(w, h));
                p.rect_filled(back.expand(1.5), CornerRadius::same(4), Color32::from_rgba_unmultiplied(8, 10, 10, 230));
                let f = (cur / max).clamp(0.0, 1.0) as f32;
                let color = if f > 0.6 { Color32::from_rgb(0x6f, 0xbf, 0x73) } else if f > 0.3 { Color32::from_rgb(0xe9, 0xb9, 0x49) } else { Color32::from_rgb(0xe5, 0x53, 0x3d) };
                if f > 0.0 {
                    p.rect_filled(Rect::from_min_size(back.min, vec2((w * f).max(h), h)), CornerRadius::same(3), color);
                }
            }
        }
        let conds: Vec<&String> = t.conds.iter().filter(|c| *c.1).map(|c| c.0).collect();
        if !conds.is_empty() && cell >= 16.0 {
            let br = (0.17 * size.sqrt()).clamp(0.12, 0.26) * cell;
            let n = conds.len().min(8);
            let step = (std::f32::consts::TAU / n as f32).min(br * 2.05 / r);
            for (i, id) in conds.iter().take(8).enumerate() {
                // Regelwerke ohne die Kampfzustände leihen sich Farbe und Symbol aus dem Kampf-Katalog
                let def = v.state.system.conditions.iter().find(|c| &c.id == *id).or_else(|| crate::fight::condition(id));
                let a = -std::f32::consts::FRAC_PI_2 + (i as f32 - (n as f32 - 1.0) / 2.0) * step;
                let at = c + Vec2::angled(a) * r * 1.02;
                p.circle(at, br, def.map_or(Color32::from_rgb(0xb0, 0x5a, 0xd0), |d| theme::hex(&d.color)), Stroke::new(br * 0.22, Color32::from_black_alpha(235)));
                if let Some(d) = def {
                    art.paint(p, &d.icon, Rect::from_center_size(at, Vec2::splat(br * 1.44)), Color32::WHITE);
                }
            }
        }
        if !t.name.is_empty() && cell >= 24.0 {
            label(p, &t.name, c + vec2(0.0, size / 2.0 * cell + 1.0));
        }
    }

    fn draw_weather(&self, ctx: &egui::Context, p: &Painter, rect: Rect, weather: &str) {
        if weather == "none" || weather.is_empty() || !crate::design::kit(ctx).effects() {
            return;
        }
        let t = if crate::design::kit(ctx).reduced() { 3.0 } else { self.started.elapsed().as_secs_f32() };
        let r = |i: usize, k: u32| pnp_core::util::seeded((i as u32).wrapping_mul(7919).wrapping_add(k * 104_729))() as f32;
        let (w, h) = (rect.width(), rect.height());
        let area = w * h;
        let at = |x: f32, y: f32| rect.min + vec2(x, y);
        match weather {
            "rain" | "storm" => {
                let storm = weather == "storm";
                p.rect_filled(rect, 0, if storm { Color32::from_rgba_unmultiplied(14, 24, 48, 66) } else { Color32::from_rgba_unmultiplied(30, 48, 76, 30) });
                let n = (area / if storm { 2500.0 } else { 4500.0 }).min(600.0) as usize;
                let slant = if storm { 0.38 } else { 0.14 };
                for i in 0..n {
                    let speed = if storm { 1050.0 } else { 720.0 } * (0.8 + r(i, 1) * 0.4);
                    let len = if storm { 26.0 } else { 18.0 };
                    let y = (r(i, 2) * (h + 60.0) + t * speed).rem_euclid(h + 60.0) - 30.0;
                    let x = (r(i, 3) * (w + 200.0) + t * speed * slant).rem_euclid(w + 200.0) - 100.0;
                    p.line_segment([at(x, y), at(x - len * slant, y - len)], Stroke::new(1.1, Color32::from_rgba_unmultiplied(190, 212, 250, 90)));
                }
            }
            "snow" | "embers" | "leaves" => {
                let n = (area / 4500.0).min(420.0) as usize;
                for i in 0..n {
                    let depth = 0.35 + r(i, 1) * 0.65;
                    let fall = if weather == "embers" { -1.0 } else { 1.0 };
                    let y = (r(i, 2) * (h + 20.0) + fall * t * (24.0 + depth * 46.0)).rem_euclid(h + 20.0) - 10.0;
                    let x = (r(i, 3) * (w + 40.0) + t * 14.0 * depth + (t * (0.6 + r(i, 4)) + i as f32).sin() * 14.0).rem_euclid(w + 40.0) - 20.0;
                    let color = match weather {
                        "embers" => Color32::from_rgba_unmultiplied(255, 150, 60, (90.0 + depth * 140.0) as u8),
                        "leaves" => Color32::from_rgba_unmultiplied(170, 120, 50, (120.0 + depth * 120.0) as u8),
                        _ => Color32::from_rgba_unmultiplied(244, 250, 255, (90.0 + depth * 140.0) as u8),
                    };
                    p.circle_filled(at(x, y), 0.8 + depth * depth * 2.4, color);
                }
            }
            "fog" => {
                p.rect_filled(rect, 0, Color32::from_rgba_unmultiplied(196, 210, 214, 34));
            }
            "stars" => {
                for i in 0..(area / 9000.0).min(200.0) as usize {
                    let a = (80.0 + 100.0 * (t * (0.5 + r(i, 5)) + i as f32).sin().abs()) as u8;
                    p.circle_filled(at(r(i, 2) * w, r(i, 3) * h), 1.0 + r(i, 1), Color32::from_rgba_unmultiplied(255, 250, 230, a));
                }
            }
            _ => return,
        }
        crate::design::keep_moving(ctx);
    }

    fn draw_overlay(&mut self, ctx: &egui::Context, p: &Painter, rect: Rect, art: &mut Art, v: &View, tokens: &[&Token]) {
        let sc = v.scene;
        let s = self.cam.s;
        // Auswahl
        for t in tokens.iter().filter(|t| self.selection.contains(&t.id)) {
            let (x, y) = self.pos_of(t);
            let c = self.to_screen(rect, vec2(x as f32, y as f32));
            let r = t.size as f32 / 2.0 * s;
            let pts = if t.layer == "prop" {
                let q = Rect::from_center_size(c, Vec2::splat(r * 2.0));
                vec![q.left_top(), q.right_top(), q.right_bottom(), q.left_bottom(), q.left_top()]
            } else {
                circle_points(c, r + 1.0)
            };
            p.add(Sh::line(pts.clone(), Stroke::new(4.0, Color32::from_black_alpha(150))));
            p.extend(Sh::dashed_line(&pts, Stroke::new(2.0, Color32::from_rgb(0xff, 0xf6, 0xd8)), 7.0, 4.0));
            if v.gm && self.selection.len() == 1 {
                for (radius, color) in [(t.light, Color32::from_rgb(255, 196, 90)), (t.vision, Color32::from_rgb(130, 200, 255))] {
                    if radius > 0.0 {
                        p.extend(Sh::dashed_line(&circle_points(c, (radius as f32 + 0.5) * s), Stroke::new(1.5, color.gamma_multiply(0.8)), 4.0, 6.0));
                    }
                }
            }
        }
        // Vorschau beim Malen
        if self.preview.as_ref().is_some_and(|pv| pv.3.elapsed().as_millis() > 500) {
            self.preview = None;
        }
        let center = self.cam.center;
        let cell_rect = move |x: i32, y: i32| Rect::from_min_size(rect.center() + (vec2(x as f32, y as f32) - center) * s, Vec2::splat(s));
        let live = match &self.drag {
            Some(Drag { kind: DragKind::Stroke { cells, .. }, .. }) => Some((cells, (self.opts.tool == Tool::Paint).then_some(self.opts.terrain), self.opts.fog_reveal)),
            _ => self.preview.as_ref().map(|pv| (&pv.0, pv.1, pv.2)),
        };
        if let Some((cells, ch, reveal)) = live {
            let fill = match ch {
                Some(c) => pnp_core::data::terrain().get(&c).map_or(theme::VOID, |t| theme::hex(&t.c[0])).gamma_multiply(0.85),
                None if reveal => Color32::from_rgba_unmultiplied(255, 235, 170, 76),
                None => Color32::from_rgba_unmultiplied(5, 8, 20, 166),
            };
            for &i in cells {
                p.rect_filled(cell_rect((i % sc.w) as i32, (i / sc.w) as i32), 0, fill);
            }
            ctx.request_repaint_after(std::time::Duration::from_millis(100));
        }
        let light = Color32::from_rgb(0xff, 0xf5, 0xd2);
        match &self.drag {
            Some(d @ Drag { kind: DragKind::Box | DragKind::Area, moved: true, .. }) => {
                let area = matches!(d.kind, DragKind::Area);
                let (mut a, mut b) = (d.from.min(d.to), d.from.max(d.to));
                if area {
                    a = vec2(a.x.floor(), a.y.floor());
                    b = vec2(b.x.floor() + 1.0, b.y.floor() + 1.0);
                }
                let q = Rect::from_min_max(self.to_screen(rect, a), self.to_screen(rect, b));
                p.rect_filled(q, 0, Color32::from_rgba_unmultiplied(255, 240, 190, 36));
                p.extend(Sh::dashed_line(&[q.left_top(), q.right_top(), q.right_bottom(), q.left_bottom(), q.left_top()], Stroke::new(2.0, light), 6.0, 4.0));
                if area {
                    chip(p, &format!("{} × {}", (b.x - a.x) as i32, (b.y - a.y) as i32), pos2(q.center().x, q.top() - 14.0));
                }
            }
            Some(Drag { kind: DragKind::Tokens { primary, pos, .. }, moved: true, .. }) => {
                if let (Some(t), Some(q)) = (sc.tokens.get(primary), pos.get(primary)) {
                    let d = ((q.0 - t.x) as f32).hypot((q.1 - t.y) as f32);
                    if d > 0.05 {
                        let c = self.to_screen(rect, vec2(q.0 as f32, q.1 as f32));
                        chip(p, &distance(sc, d), c - vec2(0.0, t.size as f32 / 2.0 * s + 16.0));
                    }
                }
            }
            None => {
                let shape = if self.opts.tool == Tool::Fog { self.opts.fog_shape } else { self.opts.paint_shape };
                if let Some(h) = self.hover.filter(|_| v.gm && matches!(self.opts.tool, Tool::Paint | Tool::Fog)) {
                    let cells = if shape == Shape::Brush {
                        self.brush(sc, h)
                    } else {
                        let (x, y) = cell_of(h);
                        if x >= 0 && y >= 0 && (x as usize) < sc.w && (y as usize) < sc.h { vec![y as usize * sc.w + x as usize] } else { Vec::new() }
                    };
                    for i in cells {
                        p.rect(cell_rect((i % sc.w) as i32, (i / sc.w) as i32), 0, Color32::from_rgba_unmultiplied(255, 245, 200, 40), Stroke::new(1.0, light), StrokeKind::Inside);
                    }
                }
            }
            _ => {}
        }
        if let Some((a, b)) = self.measure.filter(|m| m.0 != m.1) {
            let (sa, sb) = (self.to_screen(rect, a), self.to_screen(rect, b));
            let gold = Color32::from_rgb(0xff, 0xd2, 0x7a);
            let (d, len) = (sb - sa, sb.distance(sa));
            let area = match self.opts.measure {
                MeasureShape::Line => Vec::new(),
                MeasureShape::Circle => circle_points(sa, len),
                MeasureShape::Cone => {
                    let half = 0.5f32.atan();
                    let mut v = vec![sa];
                    v.extend((0..=16).map(|i| sa + Vec2::angled(d.angle() - half + 2.0 * half * i as f32 / 16.0) * len));
                    v.push(sa);
                    v
                }
                MeasureShape::Square => {
                    let k = d.x.abs().max(d.y.abs());
                    let q = Rect::from_center_size(sa, Vec2::splat(k * 2.0));
                    vec![q.left_top(), q.right_top(), q.right_bottom(), q.left_bottom(), q.left_top()]
                }
            };
            if area.len() > 2 {
                p.add(Sh::convex_polygon(area[..area.len() - 1].to_vec(), Color32::from_rgba_unmultiplied(255, 190, 70, 50), Stroke::NONE));
                p.add(Sh::line(area, Stroke::new(2.0, gold)));
            }
            p.line_segment([sa, sb], Stroke::new(5.0, Color32::from_black_alpha(165)));
            p.extend(Sh::dashed_line(&[sa, sb], Stroke::new(2.5, gold), 9.0, 5.0));
            for q in [sa, sb] {
                p.circle(q, 4.5, gold, Stroke::new(1.5, Color32::BLACK));
            }
            chip(p, &distance(sc, (b - a).length()), sb - vec2(0.0, 20.0));
        }
        self.pings.retain(|g| (g.at.elapsed().as_millis() as f32) < PING_MS);
        for g in &self.pings {
            let age = g.at.elapsed().as_millis() as f32 / PING_MS;
            let c = self.to_screen(rect, vec2(g.x as f32, g.y as f32));
            let inside = rect.shrink(24.0);
            let c2 = inside.clamp(c);
            let fade = (1.0 - age).min(0.4) / 0.4;
            for k in 0..3 {
                let phase = (age * 3.0 + k as f32 / 3.0).fract();
                p.circle_stroke(c2, 8.0 + phase * 46.0, Stroke::new(3.0, g.color.gamma_multiply((1.0 - phase) * fade)));
            }
            p.circle_filled(c2, 6.0, g.color.gamma_multiply(fade));
            chip(p, &g.name, c2 - vec2(0.0, 30.0));
        }
        if !self.pings.is_empty() {
            ctx.request_repaint();
        }
        let _ = art;
    }
}

/// Aktueller und höchster Wert des ersten Balkenfelds (bevorzugt Lebenspunkte).
pub fn health(state: &Campaign, cid: &str) -> Option<(f64, f64)> {
    if !state.chars.contains_key(cid) {
        return None;
    }
    let bars = || state.system.fields.iter().filter(|f| f.kind == "bar");
    let f = bars().find(|f| ["lp", "hp", "tp", "leben", "health"].iter().any(|k| f.key.to_lowercase().starts_with(k))).or_else(|| bars().next())?;
    state.chars[cid].values.get(&f.id)?;
    match pnp_core::field_value(state, cid, &f.id)? {
        pnp_core::FieldValue::Bar { cur, max } if max > 0.0 => Some((cur, max)),
        _ => None,
    }
}
