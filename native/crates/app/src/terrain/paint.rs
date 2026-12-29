//! Geländemaler, Portierung von `paintTerrain` aus js/map/textures.js.
use super::canvas::*;
use super::tiles::tile;
use pnp_core::data::{terrain, Terrain};
use pnp_core::util::seeded;
use std::collections::HashMap;
use std::f32::consts::{PI, TAU};
use tiny_skia::*;

const N4: [(i32, i32); 4] = [(0, -1), (-1, 0), (1, 0), (0, 1)];
const N8: [(i32, i32); 8] = [(0, -1), (-1, 0), (1, 0), (0, 1), (-1, -1), (1, -1), (-1, 1), (1, 1)];

fn info(c: char) -> Option<&'static Terrain> {
    terrain().get(&c)
}
fn is_void(c: char) -> bool {
    c == '.' || c == '?' || info(c).is_none()
}
fn is_soft(c: char) -> bool {
    info(c).is_some_and(|t| t.soft)
}
fn is_wall(c: char) -> bool {
    matches!(c, '#' | 'B' | 'T' | 'X' | 'F')
}
fn is_door(c: char) -> bool {
    matches!(c, 'D' | 'O' | 'Q')
}
fn is_floor(c: char) -> bool {
    !is_void(c) && !is_wall(c) && !is_door(c)
}
fn connects(c: char) -> bool {
    is_wall(c) || is_door(c)
}
fn order(c: char) -> i32 {
    info(c).map_or(0, |t| t.order)
}
fn liquid_rim(c: char) -> Option<(f32, f32, f32, f32)> {
    Some(match c {
        'w' => (225.0, 245.0, 250.0, 0.42),
        'W' => (160.0, 210.0, 230.0, 0.3),
        'l' => (30.0, 10.0, 4.0, 0.85),
        'm' => (24.0, 30.0, 10.0, 0.55),
        'Y' => (36.0, 58.0, 12.0, 0.8),
        _ => return None,
    })
}

/// Zwischenspeicher für Kacheln und Laubbüschel.
#[derive(Default)]
pub struct Painter {
    tiles: HashMap<(char, u32), Pixmap>,
    clumps: HashMap<(u32, u32, bool), Pixmap>,
}

fn blend(dst: &mut [u8], src: [u8; 4], a: u32) {
    // src premultipliziert, a = zusätzliche Deckung 0..=255
    let sa = u32::from(src[3]) * a / 255;
    for k in 0..4 {
        dst[k] = ((u32::from(src[k]) * a + u32::from(dst[k]) * (255 - sa)) / 255).min(255) as u8;
    }
}

/// Zeilen der Karte mit fortgesetzten Rändern; verdeckte `?` übernehmen einen sichtbaren Nachbarn.
struct Reader<'a> {
    rows: &'a [Vec<char>],
}

impl Reader<'_> {
    fn raw(&self, x: i32, y: i32) -> char {
        let h = self.rows.len() as i32;
        let w = self.rows.first().map_or(0, Vec::len) as i32;
        if h == 0 || w == 0 {
            return '.';
        }
        self.rows[y.clamp(0, h - 1) as usize].get(x.clamp(0, w - 1) as usize).copied().unwrap_or('.')
    }
    fn get(&self, x: i32, y: i32) -> char {
        let c = self.raw(x, y);
        if c != '?' {
            return c;
        }
        N8.iter().map(|(dx, dy)| self.raw(x + dx, y + dy)).find(|n| *n != '?' && *n != '.').unwrap_or('.')
    }
}

fn floor_under(get: &Reader, x: i32, y: i32) -> char {
    for list in [&N4[..], &N8[..]] {
        let mut count: Vec<(char, i32)> = Vec::new();
        for (dx, dy) in list {
            let n = get.get(x + dx, y + dy);
            if is_floor(n) && n != 'S' && info(n).is_some_and(|t| !t.blocks && !t.solid) {
                match count.iter_mut().find(|c| c.0 == n) {
                    Some(c) => c.1 += 1,
                    None => count.push((n, 1)),
                }
            }
        }
        if let Some(best) = count.iter().max_by_key(|c| (c.1, order(c.0))) {
            return best.0;
        }
    }
    'c'
}

/// Ausschnitt inklusive Rand.
struct Grid {
    ax: i32,
    ay: i32,
    aw: i32,
    ah: i32,
    gx: i32,
    gy: i32,
    gw: i32,
    gh: i32,
    raw: Vec<char>,
    floor: Vec<char>,
    res: f32,
}

impl Grid {
    fn at(&self, x: i32, y: i32) -> char {
        let (i, j) = (x - self.gx, y - self.gy);
        if i < 0 || j < 0 || i >= self.gw || j >= self.gh {
            return '.';
        }
        self.raw[(j * self.gw + i) as usize]
    }
    fn fl(&self, x: i32, y: i32) -> char {
        let (i, j) = (x - self.gx, y - self.gy);
        if i < 0 || j < 0 || i >= self.gw || j >= self.gh {
            return '.';
        }
        self.floor[(j * self.gw + i) as usize]
    }
    fn cells(&self) -> impl Iterator<Item = (i32, i32)> + '_ {
        (self.ay..self.ay + self.ah).flat_map(move |y| (self.ax..self.ax + self.aw).map(move |x| (x, y)))
    }
}

/// Kachel (in Weltkoordinaten verankert) in eine Zelle kopieren.
fn copy_cell(cv: &mut Cv, g: &Grid, tile: &Pixmap, x: i32, y: i32) {
    let res = g.res as i32;
    let s = tile.width() as i32;
    let w = cv.pm.width() as i32;
    let (lx, ly) = ((x - g.ax) * res, (y - g.ay) * res);
    let data = cv.pm.data_mut();
    for j in 0..res {
        let ty = (y * res + j).rem_euclid(s);
        for i in 0..res {
            let tx = (x * res + i).rem_euclid(s);
            let d = ((ly + j) * w + lx + i) as usize * 4;
            let t = (ty * s + tx) as usize * 4;
            blend(&mut data[d..d + 4], [tile.data()[t], tile.data()[t + 1], tile.data()[t + 2], tile.data()[t + 3]], 255);
        }
    }
}

enum Fill<'a> {
    Tile(&'a Pixmap),
    Solid(f32, f32, f32, f32),
}

/// Weiche, verzerrte Masken für organische Ränder.
struct Masks {
    mr: i32,
    mw: usize,
    mh: usize,
    warp: Vec<(f32, f32)>,
}

impl Masks {
    fn new(g: &Grid) -> Masks {
        let res = g.res as i32;
        let mr = if res >= 96 { 32 } else if res >= 64 { 24 } else { 16 };
        let (mw, mh) = ((g.aw * mr) as usize, (g.ah * mr) as usize);
        let (cw, ch) = ((mw >> 1) + 2, (mh >> 1) + 2);
        let mut c = vec![(0.0f32, 0.0f32); cw * ch];
        for j in 0..ch {
            for k in 0..cw {
                let u = g.ax as f32 + (k as f32 * 2.0 + 0.5) / mr as f32;
                let v = g.ay as f32 + (j as f32 * 2.0 + 0.5) / mr as f32;
                c[j * cw + k] = (
                    (vnoise(u * 2.1, v * 2.1, 201, 0) - 0.5) * 0.52 + (vnoise(u * 5.5, v * 5.5, 202, 0) - 0.5) * 0.2,
                    (vnoise(u * 2.1, v * 2.1, 203, 0) - 0.5) * 0.52 + (vnoise(u * 5.5, v * 5.5, 204, 0) - 0.5) * 0.2,
                );
            }
        }
        let mut warp = Vec::with_capacity(mw * mh);
        for j in 0..mh {
            for k in 0..mw {
                let p = (j >> 1) * cw + (k >> 1);
                let (fx, fy) = ((k & 1) as f32 * 0.5, (j & 1) as f32 * 0.5);
                let at = |s: fn(&(f32, f32)) -> f32| {
                    (s(&c[p]) * (1.0 - fx) + s(&c[p + 1]) * fx) * (1.0 - fy) + (s(&c[p + cw]) * (1.0 - fx) + s(&c[p + cw + 1]) * fx) * fy
                };
                warp.push((
                    g.ax as f32 + (k as f32 + 0.5) / mr as f32 - 0.5 + at(|v| v.0),
                    g.ay as f32 + (j as f32 + 0.5) / mr as f32 - 0.5 + at(|v| v.1),
                ));
            }
        }
        Masks { mr, mw, mh, warp }
    }

    fn sample(&self, g: &Grid, field: &[u8]) -> Vec<f32> {
        let gw = g.gw as usize;
        self.warp
            .iter()
            .map(|&(wx, wy)| {
                let u = (wx - g.gx as f32).clamp(0.0, (g.gw - 2) as f32);
                let v = (wy - g.gy as f32).clamp(0.0, (g.gh - 2) as f32);
                let (xi, yi) = (u as usize, v as usize);
                let (xf, yf) = (u - xi as f32, v - yi as f32);
                let p = yi * gw + xi;
                let f = |i: usize| f32::from(field[i]);
                let top = f(p) + (f(p + 1) - f(p)) * xf;
                let bot = f(p + gw) + (f(p + gw + 1) - f(p + gw)) * xf;
                top + (bot - top) * yf
            })
            .collect()
    }

    /// Maske des Felds (Schwelle `th`) mit Füllung auf das Ziel legen, optional versetzt.
    #[allow(clippy::too_many_arguments)]
    fn stamp(&self, cv: &mut Cv, g: &Grid, val: &[f32], th: f32, fill: &Fill, ox: f32, oy: f32) {
        let soft = 1.1 / self.mr as f32;
        let mask: Vec<f32> = val.iter().map(|v| ((v - th + soft) / (2.0 * soft)).clamp(0.0, 1.0)).collect();
        let res = g.res as i32;
        let k = self.mr as f32 / g.res;
        let (w, h) = (cv.pm.width() as i32, cv.pm.height() as i32);
        let (ox, oy) = (ox.round() as i32, oy.round() as i32);
        let data = cv.pm.data_mut();
        // Maskenzelle für Maskenzelle, damit leere Gebiete billig sind.
        for my in 0..self.mh {
            for mx in 0..self.mw {
                let x0 = (mx as i32 * res) / self.mr;
                let x1 = ((mx as i32 + 1) * res) / self.mr;
                let y0 = (my as i32 * res) / self.mr;
                let y1 = ((my as i32 + 1) * res) / self.mr;
                let near = [
                    mask[my * self.mw + mx],
                    mask[my * self.mw + mx.saturating_sub(1)],
                    mask[my * self.mw + (mx + 1).min(self.mw - 1)],
                    mask[my.saturating_sub(1) * self.mw + mx],
                    mask[(my + 1).min(self.mh - 1) * self.mw + mx],
                ];
                if near.iter().all(|&a| a <= 0.0) {
                    continue;
                }
                for py in y0..y1 {
                    let fy = ((py as f32 + 0.5) * k - 0.5).clamp(0.0, self.mh as f32 - 1.0);
                    let (j, ty) = (fy as usize, fy - fy.floor());
                    let dy = py + oy;
                    if dy < 0 || dy >= h {
                        continue;
                    }
                    for px in x0..x1 {
                        let fx = ((px as f32 + 0.5) * k - 0.5).clamp(0.0, self.mw as f32 - 1.0);
                        let (i, tx) = (fx as usize, fx - fx.floor());
                        let dx = px + ox;
                        if dx < 0 || dx >= w {
                            continue;
                        }
                        let (i1, j1) = ((i + 1).min(self.mw - 1), (j + 1).min(self.mh - 1));
                        let a = (mask[j * self.mw + i] * (1.0 - tx) + mask[j * self.mw + i1] * tx) * (1.0 - ty)
                            + (mask[j1 * self.mw + i] * (1.0 - tx) + mask[j1 * self.mw + i1] * tx) * ty;
                        if a <= 0.0 {
                            continue;
                        }
                        let src = match fill {
                            Fill::Solid(r, gr, b, al) => [(r * al) as u8, (gr * al) as u8, (b * al) as u8, (al * 255.0) as u8],
                            Fill::Tile(t) => {
                                let s = t.width() as i32;
                                let n = ((g.ay * res + py).rem_euclid(s) * s + (g.ax * res + px).rem_euclid(s)) as usize * 4;
                                let d = t.data();
                                [d[n], d[n + 1], d[n + 2], d[n + 3]]
                            }
                        };
                        let o = (dy * w + dx) as usize * 4;
                        blend(&mut data[o..o + 4], src, (a * 255.0) as u32);
                    }
                }
            }
        }
    }
}

impl Painter {
    fn ensure_tile(&mut self, c: char, res: u32) {
        self.tiles.entry((c, res)).or_insert_with(|| tile(c, res));
    }

    /// Malt `[x0, x0+cols) × [y0, y0+rows)` mit `res` px je Zelle. Leere Zellen bleiben durchsichtig.
    pub fn paint(&mut self, rows: &[Vec<char>], x0: i32, y0: i32, cols: i32, nrows: i32, res: u32) -> Pixmap {
        const M: i32 = 1;
        let reader = Reader { rows };
        let (ax, ay, aw, ah) = (x0 - M, y0 - M, cols + 2 * M, nrows + 2 * M);
        let mut g = Grid { ax, ay, aw, ah, gx: ax - 2, gy: ay - 2, gw: aw + 4, gh: ah + 4, raw: Vec::new(), floor: Vec::new(), res: res as f32 };
        for y in 0..g.gh {
            for x in 0..g.gw {
                let c = reader.get(g.gx + x, g.gy + y);
                g.raw.push(c);
                g.floor.push(if is_door(c) || c == 'S' { floor_under(&reader, g.gx + x, g.gy + y) } else { c });
            }
        }
        let r = res as f32;
        let mut cv = Cv::new(aw as u32 * res, ah as u32 * res);
        cv.t = Transform::from_translate(-ax as f32 * r, -ay as f32 * r);

        let mut present: Vec<char> = Vec::new();
        for y in ay - 1..=ay + ah {
            for x in ax - 1..=ax + aw {
                let c = g.fl(x, y);
                if is_floor(c) && !present.contains(&c) {
                    present.push(c);
                }
            }
        }
        present.sort_by_key(|&c| order(c));
        for &c in &present {
            self.ensure_tile(c, res);
        }
        for &c in &g.raw {
            if is_wall(c) || is_door(c) {
                self.ensure_tile(c, res);
            }
        }
        self.ensure_tile('#', res);

        // Grundfüllung unter weichen Zellen, damit keine Löcher entstehen
        if let Some(&first) = present.iter().find(|&&c| is_soft(c)) {
            for (x, y) in g.cells() {
                if is_soft(g.fl(x, y)) && !N4.iter().any(|(dx, dy)| is_void(g.at(x + dx, y + dy))) {
                    copy_cell(&mut cv, &g, &self.tiles[&(first, res)], x, y);
                }
            }
        }

        let masks = Masks::new(&g);
        let liquid = present.iter().rev().find(|&&c| liquid_rim(c).is_some()).copied();
        let mut rim_done = false;
        for &ch in &present {
            let t = info(ch).expect("Gelände");
            if !t.soft {
                for (x, y) in g.cells() {
                    if g.fl(x, y) == ch {
                        copy_cell(&mut cv, &g, &self.tiles[&(ch, res)], x, y);
                    }
                }
                continue;
            }
            let mut field = vec![0u8; (g.gw * g.gh) as usize];
            let (mut has, mut full) = (false, true);
            for y in 1..g.gh - 1 {
                for x in 1..g.gw - 1 {
                    let i = (y * g.gw + x) as usize;
                    let c = g.floor[i];
                    if !is_void(c) {
                        let tc = info(c).expect("Gelände");
                        field[i] = u8::from(if tc.soft {
                            tc.order >= t.order
                        } else {
                            tc.order > t.order
                                && N8.iter().any(|(dx, dy)| {
                                    let n = g.floor[((y + dy) * g.gw + x + dx) as usize];
                                    is_soft(n) && order(n) >= t.order
                                })
                        });
                    }
                    if field[i] != 0 {
                        has = true;
                    } else {
                        full = false;
                    }
                }
            }
            if !has {
                continue;
            }
            if full {
                for (x, y) in g.cells() {
                    copy_cell(&mut cv, &g, &self.tiles[&(ch, res)], x, y);
                }
                continue;
            }
            let val = masks.sample(&g, &field);
            if !rim_done && liquid_rim(ch).is_none() {
                if let Some((cr, cg, cb, ca)) = liquid.and_then(liquid_rim) {
                    rim_done = true;
                    masks.stamp(&mut cv, &g, &val, 0.22, &Fill::Solid(cr, cg, cb, ca * 0.45), 0.0, 0.0);
                    masks.stamp(&mut cv, &g, &val, 0.36, &Fill::Solid(cr, cg, cb, ca), 0.0, 0.0);
                }
            }
            let fill = Fill::Tile(&self.tiles[&(ch, res)]);
            if ch == 'R' || ch == 'b' {
                masks.stamp(&mut cv, &g, &val, 0.4, &Fill::Solid(0.0, 0.0, 0.0, 0.2), r * 0.16, r * 0.22);
                masks.stamp(&mut cv, &g, &val, 0.47, &Fill::Solid(0.0, 0.0, 0.0, 0.28), r * 0.08, r * 0.11);
                masks.stamp(&mut cv, &g, &val, 0.43, &Fill::Solid(14.0, 12.0, 9.0, 0.85), 0.0, 0.0);
                masks.stamp(&mut cv, &g, &val, 0.54, &fill, 0.0, 0.0);
            } else {
                if t.order > 10 {
                    masks.stamp(&mut cv, &g, &val, 0.43, &Fill::Solid(20.0, 16.0, 6.0, 0.24), r * 0.015, r * 0.03);
                }
                masks.stamp(&mut cv, &g, &val, 0.5, &fill, 0.0, 0.0);
            }
        }

        // Kanten zwischen verschiedenen gebauten Böden
        let edge = (r * 0.035).max(1.0);
        for (x, y) in g.cells() {
            let a = g.fl(x, y);
            if !is_floor(a) || is_soft(a) {
                continue;
            }
            for (dx, dy) in N4 {
                let b = g.fl(x + dx, y + dy);
                if !is_floor(b) || b == a || (!is_soft(b) && order(b) == order(a) && dx + dy < 0) {
                    continue;
                }
                cv.rect(
                    x as f32 * r + if dx > 0 { r - edge } else { 0.0 },
                    y as f32 * r + if dy > 0 { r - edge } else { 0.0 },
                    if dx != 0 { edge } else { r },
                    if dy != 0 { edge } else { r },
                    rgba(15.0, 10.0, 5.0, 0.3),
                );
            }
        }
        // Teppichborten
        for (x, y) in g.cells() {
            let c = g.fl(x, y);
            if c == 'k' || c == 'K' {
                carpet_edge(&mut cv, &g, x, y, c);
            }
        }
        // Uferkante gebauter Böden an Flüssigkeiten
        for (x, y) in g.cells() {
            let c = g.fl(x, y);
            if liquid_rim(c).is_none() {
                continue;
            }
            for (dx, dy) in N4 {
                let n = g.fl(x + dx, y + dy);
                if !is_floor(n) || is_soft(n) {
                    continue;
                }
                let (px, py, k) = (x as f32 * r, y as f32 * r, r * 0.22);
                let edge_x = px + if dx > 0 { r } else { 0.0 };
                let edge_y = py + if dy > 0 { r } else { 0.0 };
                let a = if dx != 0 { (edge_x, py) } else { (px, edge_y) };
                let b = (a.0 - dx as f32 * k, a.1 - dy as f32 * k);
                if let Some(sh) = linear(a, b, &[(0.0, rgba(0.0, 0.0, 0.0, 0.55)), (1.0, rgba(0.0, 0.0, 0.0, 0.0))]) {
                    cv.rect_paint(px, py, r, r, &shader_paint(sh));
                }
            }
        }

        decorate(&mut cv, &g);
        macro_shade(&mut cv, &g);
        cliff_depth(&mut cv, &g);
        wall_shadows(&mut cv, &g);
        for (x, y) in g.cells() {
            if g.at(x, y) == 'S' {
                stairs(&mut cv, &g, x, y);
            }
        }
        for (x, y) in g.cells() {
            let c = g.at(x, y);
            if is_wall(c) {
                self.wall(&mut cv, &g, x, y, c);
            }
        }
        for (x, y) in g.cells() {
            let c = g.at(x, y);
            if is_door(c) {
                door(&mut cv, &g, x, y, c);
            }
        }
        for (x, y) in g.cells() {
            if g.at(x, y) == 'b' {
                self.canopy(&mut cv, &g, x, y);
            }
        }
        glow(&mut cv, &g);

        // Rand abschneiden
        let mut out = Pixmap::new(cols as u32 * res, nrows as u32 * res).expect("Pixmap");
        let (ow, iw, off) = (out.width() as usize, cv.pm.width() as usize, (M as u32 * res) as usize);
        for y in 0..out.height() as usize {
            let s = ((y + off) * iw + off) * 4;
            out.data_mut()[y * ow * 4..(y + 1) * ow * 4].copy_from_slice(&cv.pm.data()[s..s + ow * 4]);
        }
        out
    }

    fn wall(&mut self, cv: &mut Cv, g: &Grid, x: i32, y: i32, ch: char) {
        let r = g.res;
        let (px, py) = (x as f32 * r, y as f32 * r);
        let tex = if ch == 'F' { N4.iter().map(|(dx, dy)| g.at(x + dx, y + dy)).find(|&n| is_wall(n) && n != 'F').unwrap_or('#') } else { ch };
        self.ensure_tile(tex, r as u32);
        let open = |dx: i32, dy: i32| !connects(g.at(x + dx, y + dy));
        let front = open(0, 1) && !is_void(g.at(x, y + 1));
        copy_cell(cv, g, &self.tiles[&(tex, r as u32)], x, y);
        let interior = !N8.iter().any(|(dx, dy)| {
            let n = g.at(x + dx, y + dy);
            !is_void(n) && !is_wall(n)
        });
        cv.rect(px, py, r, r, if interior { rgba(0.0, 0.0, 0.0, 0.42) } else { rgba(255.0, 245.0, 225.0, 0.07) });
        let fh = r * 0.32;
        if front {
            cv.rect(px, py + r - fh, r, fh, rgba(6.0, 4.0, 6.0, 0.52));
            if let Some(sh) = linear((0.0, py + r - fh), (0.0, py + r), &[(0.0, rgba(0.0, 0.0, 0.0, 0.0)), (1.0, rgba(0.0, 0.0, 0.0, 0.4))]) {
                cv.rect_paint(px, py + r - fh, r, fh, &shader_paint(sh));
            }
            cv.rect(px, py + r - fh - r * 0.02, r, r * 0.045, rgba(255.0, 240.0, 215.0, 0.34));
        }
        let lw = (r * 0.06).max(1.2);
        let hl = (r * 0.04).max(1.0);
        let dark = rgba(12.0, 9.0, 8.0, 0.88);
        if open(0, -1) {
            cv.rect(px, py, r, lw, dark);
        }
        if open(-1, 0) {
            cv.rect(px, py, lw, r, dark);
        }
        if open(1, 0) {
            cv.rect(px + r - lw, py, lw, r, dark);
        }
        if open(0, 1) {
            cv.rect(px, py + r - lw * 0.8, r, lw * 0.8, dark);
        }
        let light = rgba(255.0, 240.0, 215.0, 0.2);
        let hh = if front { r - fh } else { r - lw };
        let l = if open(-1, 0) { lw } else { 0.0 };
        if open(0, -1) {
            cv.rect(px + l, py + lw, r - l - if open(1, 0) { lw } else { 0.0 }, hl, light);
        }
        if open(-1, 0) {
            let t = if open(0, -1) { lw } else { 0.0 };
            cv.rect(px + lw, py + t, hl, hh - t, light);
        }
        if ch == 'F' {
            let horiz = connects(g.at(x - 1, y)) || connects(g.at(x + 1, y));
            let base = cv.t;
            cv.t = base.pre_translate(px + r / 2.0, py + r / 2.0);
            if !horiz {
                cv.t = cv.t.pre_rotate(90.0);
            }
            let (w, h) = (r * 0.78, r * 0.26);
            let oy = if horiz && front { r * 0.18 } else { 0.0 };
            cv.rect(-w / 2.0 - r * 0.04, oy - h / 2.0 - r * 0.04, w + r * 0.08, h + r * 0.08, rgba(42.0, 33.0, 26.0, 1.0));
            let stops = [(0.0, col(hex("#d8f0f8"), 1.0)), (0.45, col(hex("#8fc3d6"), 1.0)), (0.55, col(hex("#c4e6f2"), 1.0)), (1.0, col(hex("#5d93ac"), 1.0))];
            if let Some(sh) = linear((-w / 2.0, -h), (w / 2.0, h), &stops) {
                cv.rect_paint(-w / 2.0, oy - h / 2.0, w, h, &shader_paint(sh));
            }
            cv.rect(-r * 0.02, oy - h / 2.0, r * 0.04, h, rgba(74.0, 58.0, 42.0, 1.0));
            cv.t = base;
        }
    }

    fn clump(&mut self, res: u32, variant: u32, snowy: bool) -> &Pixmap {
        self.clumps.entry((res, variant, snowy)).or_insert_with(|| {
            let t = super::tiles::colors(info('b').expect("Dickicht"));
            let mut rng = seeded(977 + variant * 131);
            let mut rnd = move || rng() as f32;
            let r = res as f32 * 0.5;
            let s = (r * 3.0).ceil() as u32;
            let mut cv = Cv::new(s, s);
            let mid = s as f32 / 2.0;
            let base = match variant % 3 {
                0 => t[0],
                1 => mix(t[0], t[2], 0.55),
                _ => mix(t[0], t[1], 0.4),
            };
            cv.radial(mid + r * 0.26, mid + r * 0.34, r * 1.15, rgba(0.0, 0.0, 0.0, 0.52), 0.45, false);
            for _ in 0..54 {
                let a = rnd() * TAU;
                let d = rnd().sqrt() * r * 0.9;
                let (lx, ly) = (mid + a.cos() * d, mid + a.sin() * d);
                let light = -((lx - mid) * 0.6 + (ly - mid) * 0.8) / r + (rnd() - 0.5) * 0.5;
                let mut c = tone(base, mix(t[1], Rgb(0.0, 0.0, 0.0), 0.25), mix(t[2], Rgb(190.0, 214.0, 110.0), 0.4), light * 0.95);
                if snowy && light > 0.08 {
                    c = mix(c, Rgb(236.0, 244.0, 248.0), (0.35 + light * 0.9).min(0.92));
                }
                cv.ellipse(lx, ly, r * 0.2, r * 0.13, rnd() * TAU, col(c, 1.0));
            }
            cv.pm
        })
    }

    /// Baumkronen ragen leicht über die Zelle.
    fn canopy(&mut self, cv: &mut Cv, g: &Grid, x: i32, y: i32) {
        let r = g.res;
        let mut snowy = false;
        'outer: for j in (-4..=4).step_by(2) {
            for i in (-4..=4).step_by(2) {
                if g.at(x + i, y + j) == 'n' || g.at(x + i + 1, y + j + 1) == 'n' {
                    snowy = true;
                    break 'outer;
                }
            }
        }
        let inner = N4.iter().all(|(dx, dy)| g.at(x + dx, y + dy) == 'b');
        let mut rng = seeded(((x + 101).wrapping_mul(73856093) ^ (y + 303).wrapping_mul(19349663)) as u32);
        for _ in 0..if inner { 2 } else { 3 } {
            let cx = (x as f32 + 0.5 + (rng() as f32 - 0.5) * 0.62) * r;
            let cy = (y as f32 + 0.5 + (rng() as f32 - 0.5) * 0.62) * r;
            let variant = (rng() * 9.0) as u32;
            let scale = 0.62 + rng() as f32 * 0.42;
            let img = self.clump(r as u32, variant, snowy);
            let size = img.width() as f32 * scale;
            let t = cv.t.pre_translate(cx - size / 2.0, cy - size / 2.0).pre_scale(scale, scale);
            let paint = PixmapPaint { quality: FilterQuality::Bilinear, ..PixmapPaint::default() };
            cv.pm.draw_pixmap(0, 0, img.as_ref(), &paint, t, None);
        }
    }
}

/// Großflächige Helligkeitsschwankungen brechen die Kachelwiederholung.
fn macro_shade(cv: &mut Cv, g: &Grid) {
    const K: i32 = 4;
    let (w, h) = ((g.aw * K) as usize, (g.ah * K) as usize);
    let mut map = vec![0.0f32; w * h];
    for j in 0..h {
        for i in 0..w {
            let u = g.ax as f32 + (i as f32 + 0.5) / K as f32;
            let v = g.ay as f32 + (j as f32 + 0.5) / K as f32;
            map[j * w + i] = vnoise(u * 0.23, v * 0.23, 301, 0) * 0.65 + vnoise(u * 0.7, v * 0.7, 302, 0) * 0.35 - 0.5;
        }
    }
    let pw = cv.pm.width() as usize;
    let scale = K as f32 / g.res;
    for (p, px) in cv.pm.data_mut().as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let a = px[3];
        if a == 0 {
            continue;
        }
        let fx = (((p % pw) as f32 + 0.5) * scale - 0.5).clamp(0.0, w as f32 - 1.0);
        let fy = (((p / pw) as f32 + 0.5) * scale - 0.5).clamp(0.0, h as f32 - 1.0);
        let (i, j, tx, ty) = (fx as usize, fy as usize, fx - fx.floor(), fy - fy.floor());
        let (i1, j1) = ((i + 1).min(w - 1), (j + 1).min(h - 1));
        let n = (map[j * w + i] * (1.0 - tx) + map[j * w + i1] * tx) * (1.0 - ty) + (map[j1 * w + i] * (1.0 - tx) + map[j1 * w + i1] * tx) * ty;
        let (col, k) = if n > 0.0 { ([255.0, 244.0, 200.0], n * 62.0 / 255.0) } else { ([6.0, 10.0, 30.0], -n * 120.0 / 255.0) };
        let af = f32::from(a) / 255.0;
        for c in 0..3 {
            px[c] = (f32::from(px[c]) * (1.0 - k) + col[c] * af * k).clamp(0.0, f32::from(a)) as u8;
        }
    }
}

/// Felsmassive zur Mitte hin abdunkeln.
fn cliff_depth(cv: &mut Cv, g: &Grid) {
    for (x, y) in g.cells() {
        if g.at(x, y) != 'R' {
            continue;
        }
        let mut depth = 0;
        for k in 1..=2 {
            let open = (-k..=k).any(|j| {
                (-k..=k).any(|i| {
                    let n = g.at(x + i, y + j);
                    n != 'R' && n != '.'
                })
            });
            if open {
                break;
            }
            depth = k;
        }
        if depth > 0 {
            cv.rect(x as f32 * g.res, y as f32 * g.res, g.res, g.res, rgba(8.0, 6.0, 5.0, depth as f32 * 0.29));
        }
    }
}

/// Kleinkram pro Zelle: Blumen, Steine, Pilze, Seerosen …
fn decorate(cv: &mut Cv, g: &Grid) {
    let res = g.res;
    for (x, y) in g.cells() {
        let c = g.fl(x, y);
        let h = hash2(x, y, 401);
        let px = (x as f32 + 0.2 + hash2(x, y, 402) * 0.6) * res;
        let py = (y as f32 + 0.2 + hash2(x, y, 403) * 0.6) * res;
        let r = |i: i32, j: i32| hash2(x * 7 + i, y * 7 + j, 404);
        if c == 'g' && h < 0.1 {
            let color = hex(["#f4f0da", "#f1cf4e", "#c79ae0", "#f08a6a"][((r(0, 0) * 4.0) as usize).min(3)]);
            for i in 0..(2.0 + r(1, 1) * 4.0).ceil() as i32 {
                let fx = px + (r(i, 2) - 0.5) * res * 0.34;
                let fy = py + (r(i, 3) - 0.5) * res * 0.34;
                cv.ellipse(fx + res * 0.012, fy + res * 0.022, res * 0.03, res * 0.026, 0.0, rgba(10.0, 30.0, 5.0, 0.4));
                cv.ellipse(fx, fy, res * 0.03, res * 0.028, 0.0, col(color, 1.0));
                cv.ellipse(fx, fy, res * 0.011, res * 0.011, 0.0, col(hex("#d98a1f"), 1.0));
            }
        } else if (c == 'g' && h > 0.86) || (c == 'G' && h > 0.93) {
            for i in 0..6 {
                let mut pb = PathBuilder::new();
                pb.move_to(px, py);
                pb.quad_to(px + (i as f32 - 2.5) * res * 0.02, py - res * 0.09, px + (i as f32 - 2.5) * res * 0.055, py - res * (0.08 + r(i, 1) * 0.09));
                cv.stroke(pb.finish(), rgba(146.0, 180.0, 90.0, 0.9), (res * 0.024).max(0.8));
            }
        } else if matches!(c, 'g' | 'e' | 'p' | 'r' | 's' | 'a') && h > 0.62 && h < if c == 'r' { 0.8 } else { 0.66 } {
            for i in 0..3 {
                let rr = res * (0.03 + r(i, 4) * if c == 'r' { 0.09 } else { 0.05 }) * if i > 0 { 0.65 } else { 1.0 };
                let fx = px + if i > 0 { (r(i, 5) - 0.5) * res * 0.35 } else { 0.0 };
                let fy = py + if i > 0 { (r(i, 6) - 0.5) * res * 0.3 } else { 0.0 };
                cv.ellipse(fx + rr * 0.35, fy + rr * 0.5, rr, rr * 0.75, r(i, 7), rgba(0.0, 0.0, 0.0, 0.32));
                cv.ellipse(fx, fy, rr, rr * 0.75, r(i, 7), col(hex(if c == 's' { "#c9ab80" } else { "#8f8a80" }), 1.0));
                cv.ellipse(fx - rr * 0.25, fy - rr * 0.25, rr * 0.5, rr * 0.3, r(i, 7), rgba(255.0, 255.0, 255.0, 0.28));
            }
        } else if c == 'f' && h < 0.05 {
            for i in 0..3 {
                let fx = px + (r(i, 8) - 0.5) * res * 0.25;
                let fy = py + (r(i, 9) - 0.5) * res * 0.25;
                let rr = res * (0.035 + r(i, 10) * 0.03);
                cv.ellipse(fx + rr * 0.4, fy + rr * 0.6, rr, rr * 0.8, 0.0, rgba(0.0, 0.0, 0.0, 0.35));
                cv.ellipse(fx, fy, rr, rr * 0.85, 0.0, col(hex(if r(0, 11) < 0.5 { "#b5452f" } else { "#c9a878" }), 1.0));
                cv.ellipse(fx - rr * 0.3, fy - rr * 0.3, rr * 0.22, rr * 0.2, 0.0, col(hex("#f4ead4"), 1.0));
            }
        } else if (c == 'm' && h < 0.14) || (c == 'w' && h < 0.035) {
            for i in 0..2 {
                let fx = px + i as f32 * res * 0.2;
                let fy = py + i as f32 * res * 0.12;
                let rr = res * if i > 0 { 0.08 } else { 0.13 };
                let a = r(i, 12) * TAU;
                cv.ellipse(fx + res * 0.02, fy + res * 0.035, rr, rr * 0.9, 0.0, rgba(0.0, 0.0, 0.0, 0.25));
                let mut pts = vec![(fx, fy)];
                pts.extend(arc_points(fx, fy, rr, a + 0.35, a + TAU - 0.1, 20));
                cv.fill(polygon(&pts), &fill_paint(col(hex("#5f8a44"), 1.0)));
                cv.stroke(polygon(&pts), rgba(200.0, 230.0, 140.0, 0.45), (res * 0.012).max(0.7));
                if i == 0 && r(1, 13) < 0.4 {
                    cv.ellipse(fx, fy, rr * 0.35, rr * 0.35, 0.0, col(hex("#f0d7e6"), 1.0));
                    cv.ellipse(fx, fy, rr * 0.12, rr * 0.12, 0.0, col(hex("#e8b93a"), 1.0));
                }
            }
        } else if c == 'c' && h < 0.05 {
            for i in 0..14 {
                cv.ellipse(
                    px + (r(i, 14) - 0.5) * res * 0.6,
                    py + (r(i, 15) - 0.5) * res * 0.5,
                    res * (0.02 + r(i, 16) * 0.04),
                    res * 0.025,
                    r(i, 17) * 3.0,
                    rgba(88.0, 112.0, 52.0, 0.38),
                );
            }
        }
    }
}

fn carpet_edge(cv: &mut Cv, g: &Grid, x: i32, y: i32, ch: char) {
    let res = g.res;
    let gold = hex(&info(ch).expect("Teppich").c[2]);
    let (px, py) = (x as f32 * res, y as f32 * res);
    for (dx, dy) in N4 {
        if g.fl(x + dx, y + dy) == ch {
            continue;
        }
        let mut band = |off: f32, w: f32, color: Color| {
            if dy != 0 {
                cv.rect(px, if dy < 0 { py + off } else { py + res - off - w }, res, w, color);
            } else {
                cv.rect(if dx < 0 { px + off } else { px + res - off - w }, py, w, res, color);
            }
        };
        band(0.0, res * 0.05, rgba(0.0, 0.0, 0.0, 0.45));
        band(res * 0.08, res * 0.07, col(gold, 0.95));
        band(res * 0.2, res * 0.022, col(gold, 0.75));
    }
}

fn wall_shadows(cv: &mut Cv, g: &Grid) {
    let res = g.res;
    let grad = |cv: &mut Cv, x: f32, y: f32, w: f32, h: f32, a: (f32, f32), b: (f32, f32), alpha: f32| {
        if let Some(sh) = linear(a, b, &[(0.0, rgba(5.0, 4.0, 8.0, alpha)), (1.0, rgba(5.0, 4.0, 8.0, 0.0))]) {
            cv.rect_paint(x, y, w, h, &shader_paint(sh));
        }
    };
    for (x, y) in g.cells() {
        let c = g.at(x, y);
        if is_void(c) || is_wall(c) {
            continue;
        }
        let (px, py) = (x as f32 * res, y as f32 * res);
        let n = is_wall(g.at(x, y - 1));
        let w = is_wall(g.at(x - 1, y));
        if n {
            grad(cv, px, py, res, res * 0.55, (px, py), (px, py + res * 0.55), 0.52);
        }
        if w {
            grad(cv, px, py, res * 0.42, res, (px, py), (px + res * 0.42, py), 0.42);
        }
        if is_wall(g.at(x + 1, y)) {
            grad(cv, px + res * 0.8, py, res * 0.2, res, (px + res, py), (px + res * 0.8, py), 0.25);
        }
        if is_wall(g.at(x, y + 1)) {
            grad(cv, px, py + res * 0.82, res, res * 0.18, (px, py + res), (px, py + res * 0.82), 0.22);
        }
        if !n && !w && is_wall(g.at(x - 1, y - 1)) {
            let r = res * 0.45;
            if let Some(sh) = radial_shader(px, py, r, vec![GradientStop::new(0.0, rgba(5.0, 4.0, 8.0, 0.42)), GradientStop::new(1.0, rgba(5.0, 4.0, 8.0, 0.0))]) {
                cv.rect_paint(px, py, r, r, &shader_paint(sh));
            }
        }
    }
}

fn door(cv: &mut Cv, g: &Grid, x: i32, y: i32, ch: char) {
    let horiz = connects(g.at(x - 1, y)) || connects(g.at(x + 1, y)) || !(connects(g.at(x, y - 1)) || connects(g.at(x, y + 1)));
    let s = g.res;
    let t = info(ch).expect("Tür");
    let base = cv.t;
    cv.t = base.pre_translate((x as f32 + 0.5) * s, (y as f32 + 0.5) * s);
    if !horiz {
        cv.t = cv.t.pre_rotate(90.0);
    }
    let thin = (s * 0.035).max(1.0);
    let post = |cv: &mut Cv, px: f32| {
        cv.rect(px - s * 0.07, -s * 0.18, s * 0.17, s * 0.43, rgba(0.0, 0.0, 0.0, 0.35));
        cv.rect(px - s * 0.085, -s * 0.22, s * 0.17, s * 0.42, col(hex("#6b665e"), 1.0));
        cv.stroke(rect_path(px - s * 0.085, -s * 0.22, s * 0.17, s * 0.42), col(hex("#17120e"), 1.0), thin);
        cv.rect(px - s * 0.06, -s * 0.19, s * 0.12, s * 0.06, rgba(255.0, 240.0, 215.0, 0.25));
    };
    let leaf = |cv: &mut Cv, len: f32, thick: f32| {
        cv.rect(0.0, -thick / 2.0, len, thick, col(hex(&t.c[0]), 1.0));
        cv.rect(0.0, -thick / 2.0, len, thick * 0.3, rgba(255.0, 225.0, 180.0, 0.22));
        cv.rect(0.0, thick * 0.18, len, thick * 0.32, rgba(0.0, 0.0, 0.0, 0.28));
        for i in 1..5 {
            cv.rect(len * i as f32 / 5.0, -thick / 2.0, (s * 0.016).max(1.0), thick, col(hex(&t.c[1]), 1.0));
        }
        for k in [0.1, 0.82] {
            cv.rect(len * k, -thick / 2.0, len * 0.08, thick, col(hex("#3b3f43"), 1.0));
        }
        cv.stroke(rect_path(0.0, -thick / 2.0, len, thick), col(hex("#1a0f07"), 1.0), thin);
    };
    if ch == 'O' {
        cv.rect(-s * 0.42, -s * 0.06, s * 0.84, s * 0.12, rgba(0.0, 0.0, 0.0, 0.22));
        let arc = arc_points(-s * 0.42, 0.0, s * 0.72, 0.0, PI / 2.0, 16);
        let dash = StrokeDash::new(vec![s * 0.05, s * 0.05], 0.0);
        cv.stroke_paint(polyline(&arc), &fill_paint(rgba(255.0, 235.0, 200.0, 0.45)), Stroke { width: (s * 0.018).max(1.0), dash, ..Stroke::default() });
        let keep = cv.t;
        cv.t = keep.pre_translate(-s * 0.36, 0.0).pre_rotate(90.0 - 0.12f32.to_degrees());
        cv.rect(s * 0.04, -s * 0.14, s * 0.74, s * 0.18, rgba(0.0, 0.0, 0.0, 0.3));
        leaf(cv, s * 0.74, s * 0.17);
        cv.t = keep;
    } else {
        cv.rect(-s * 0.4, -s * 0.05, s * 0.84, s * 0.32, rgba(0.0, 0.0, 0.0, 0.34));
        let keep = cv.t;
        cv.t = keep.pre_translate(-s * 0.43, 0.0);
        leaf(cv, s * 0.86, s * 0.3);
        cv.t = keep;
        if ch == 'D' {
            cv.ellipse(s * 0.2, s * 0.02, s * 0.045, s * 0.045, 0.0, col(hex(&t.c[2]), 1.0));
        } else {
            cv.line(&arc_points(0.0, -s * 0.05, s * 0.09, PI, TAU, 12), col(hex("#8b7326"), 1.0), s * 0.045);
            cv.rect(-s * 0.13, -s * 0.05, s * 0.26, s * 0.2, col(hex(&t.c[2]), 1.0));
            let ink = col(hex("#2b2008"), 1.0);
            cv.stroke(rect_path(-s * 0.13, -s * 0.05, s * 0.26, s * 0.2), ink, (s * 0.025).max(1.0));
            cv.ellipse(0.0, s * 0.035, s * 0.028, s * 0.028, 0.0, ink);
            cv.rect(-s * 0.012, s * 0.04, s * 0.024, s * 0.07, ink);
        }
    }
    post(cv, -s * 0.43);
    post(cv, s * 0.43);
    cv.t = base;
}

fn stairs(cv: &mut Cv, g: &Grid, x: i32, y: i32) {
    let vert = g.at(x - 1, y) == 'S' || g.at(x + 1, y) == 'S' || !(g.at(x, y - 1) == 'S' || g.at(x, y + 1) == 'S');
    let s = g.res;
    let base = cv.t;
    cv.t = base.pre_translate((x as f32 + 0.5) * s, (y as f32 + 0.5) * s);
    if !vert {
        cv.t = cv.t.pre_rotate(-90.0);
    }
    let c = super::tiles::colors(info('S').expect("Treppe"));
    cv.rect(-s * 0.47, -s * 0.47, s * 0.94, s * 0.94, rgba(0.0, 0.0, 0.0, 0.4));
    for i in 0..5 {
        let t = i as f32 / 4.0;
        let inset = s * (0.05 + t * 0.05);
        let h = s * 0.9 / 5.0;
        let yy = -s * 0.45 + i as f32 * h;
        cv.rect(-s / 2.0 + inset, yy, s - 2.0 * inset, h, col(mix(c[2], mix(c[1], Rgb(0.0, 0.0, 0.0), 0.5), t), 1.0));
        cv.rect(-s / 2.0 + inset, yy, s - 2.0 * inset, s * 0.028, rgba(255.0, 255.0, 255.0, 0.28));
        cv.rect(-s / 2.0 + inset, yy + h - s * 0.04, s - 2.0 * inset, s * 0.04, rgba(0.0, 0.0, 0.0, 0.5));
    }
    cv.t = base;
}

/// Glutschein leuchtender Gelände.
fn glow(cv: &mut Cv, g: &Grid) {
    let res = g.res;
    for (x, y) in g.cells() {
        let c = g.fl(x, y);
        let Some(glow) = info(c).and_then(|t| t.glow.as_deref()) else { continue };
        let rim = N4.iter().any(|(dx, dy)| g.fl(x + dx, y + dy) != c);
        if !rim && (x + y) % 2 != 0 {
            continue;
        }
        cv.radial((x as f32 + 0.5) * res, (y as f32 + 0.5) * res, res * if rim { 1.15 } else { 0.85 }, col(hex(glow), if c == 'N' { 0.05 } else { 0.13 }), 0.0, true);
    }
}
