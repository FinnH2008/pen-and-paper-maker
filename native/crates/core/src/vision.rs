//! Sichtlinien, Aufdecken und Laufwege auf dem Zellraster. Positionen sind Zellkoordinaten.
use crate::data::{is_blocking, is_walkable, terrain};
use crate::state::*;
use crate::util::hypot;
use std::collections::BTreeSet;

pub const SIGHT: f64 = 8.0; // Sichtweite einer Figur ohne eigene Angabe (Zellen)
const EPS: f64 = 1e-9;

/// Besucht jede Zelle, die die Strecke schneidet. Geht sie genau durch eine Ecke, entscheidet `corner`
/// über die beiden Nachbarzellen. false = abgebrochen.
fn line(x0: f64, y0: f64, x1: f64, y1: f64, visit: &dyn Fn(i64, i64) -> bool, corner: &dyn Fn((i64, i64), (i64, i64)) -> bool) -> bool {
    let (mut x, mut y) = (x0.floor() as i64, y0.floor() as i64);
    let (ex, ey) = (x1.floor() as i64, y1.floor() as i64);
    let (dx, dy) = (x1 - x0, y1 - y0);
    let sign = |v: f64| if v > 0.0 { 1 } else if v < 0.0 { -1 } else { 0 };
    let (sx, sy) = (sign(dx), sign(dy));
    let step = |d: f64| if d != 0.0 { (1.0 / d).abs() } else { f64::INFINITY };
    let (step_x, step_y) = (step(dx), step(dy));
    let mut tx = if dx != 0.0 { (if sx > 0 { x as f64 + 1.0 - x0 } else { x0 - x as f64 }) * step_x } else { f64::INFINITY };
    let mut ty = if dy != 0.0 { (if sy > 0 { y as f64 + 1.0 - y0 } else { y0 - y as f64 }) * step_y } else { f64::INFINITY };
    if !visit(x, y) {
        return false;
    }
    for _ in 0..1000 {
        if (x == ex && y == ey) || tx.min(ty) > 1.0 + EPS {
            return true;
        }
        if (tx - ty).abs() < EPS {
            if !corner((x + sx, y), (x, y + sy)) {
                return false;
            }
            x += sx;
            y += sy;
            tx += step_x;
            ty += step_y;
        } else if tx < ty {
            x += sx;
            tx += step_x;
        } else {
            y += sy;
            ty += step_y;
        }
        if !visit(x, y) {
            return false;
        }
    }
    false
}

pub fn cell(rows: &[String], x: i64, y: i64) -> Option<char> {
    let row = rows.get(usize::try_from(y).ok()?)?;
    row.as_bytes().get(usize::try_from(x).ok()?).map(|b| *b as char)
}

/// Alle von (x, y) aus sichtbaren Zellen als Index y*w+x. Mauern stoppen den Blick, sind aber selbst sichtbar.
pub fn visible_cells(scene: &Scene, x: f64, y: f64, radius: f64) -> BTreeSet<usize> {
    let mut out = BTreeSet::new();
    let (w, h) = (scene.w as i64, scene.h as i64);
    let (wf, hf) = (w as f64, h as f64);
    if ![x, y, radius].iter().all(|v| v.is_finite()) || radius < 0.0 || x < 0.0 || y < 0.0 || x > wf || y > hf || w < 1 || h < 1 {
        return out;
    }
    let r = radius.min(120.0);
    let (ox, oy) = ((w - 1).min(x.floor() as i64), (h - 1).min(y.floor() as i64));
    let (px, py) = (x.min(wf - EPS * 10.0), y.min(hf - EPS * 10.0));
    let blocks = |cx: i64, cy: i64| cell(&scene.rows, cx, cy).is_some_and(is_blocking);
    let corner = |a: (i64, i64), b: (i64, i64)| !blocks(a.0, a.1) || !blocks(b.0, b.1);
    for cy in ((py - r).floor() as i64).max(0)..=((py + r).floor() as i64).min(h - 1) {
        for cx in ((px - r).floor() as i64).max(0)..=((px + r).floor() as i64).min(w - 1) {
            if hypot(cx as f64 + 0.5 - px, cy as f64 + 0.5 - py) > r + 0.5 {
                continue;
            }
            let open = |a: i64, b: i64| (a == cx && b == cy) || (a == ox && b == oy) || !blocks(a, b);
            // Bei Mauern zusätzlich die Seitenmitten anpeilen, sonst bleiben schräg gesehene Wände lückenhaft.
            let aims: &[(f64, f64)] = if blocks(cx, cy) { &[(0.5, 0.5), (0.02, 0.5), (0.98, 0.5), (0.5, 0.02), (0.5, 0.98)] } else { &[(0.5, 0.5)] };
            if aims.iter().any(|(u, v)| line(px, py, cx as f64 + u, cy as f64 + v, &open, &corner)) {
                out.insert((cy * w + cx) as usize);
            }
        }
    }
    out.insert((oy * w + ox) as usize);
    out
}

/// Neue fog.rows: Alles, was Tokens mit PC-Figur sehen, wird aufgedeckt (Entdecktes bleibt).
pub fn reveal(scene: &Scene, state: &Campaign) -> Vec<String> {
    let (w, h) = (scene.w, scene.h);
    let old = &scene.fog.rows;
    let fits = old.len() == h && old.iter().all(|r| r.len() == w && r.is_ascii());
    let mut rows: Vec<Vec<u8>> = if fits { old.iter().map(|r| r.clone().into_bytes()).collect() } else { fit_fog(old, w, h).into_iter().map(String::into_bytes).collect() };
    for t in scene.tokens.values() {
        if state.chars.get(&t.char).is_none_or(|c| c.kind != "pc") {
            continue;
        }
        let own = t.vision.max(t.light);
        for i in visible_cells(scene, t.x, t.y, if own != 0.0 { own } else { SIGHT }) {
            rows[i / w][i % w] = b'1';
        }
    }
    rows.into_iter().map(|r| String::from_utf8_lossy(&r).into_owned()).collect()
}

/// Die Zellen, die man auf gerader Linie von `from` nach `to` der Reihe nach betritt (samt Startzelle).
pub fn path_cells(from: (f64, f64), to: (f64, f64)) -> Vec<(i64, i64)> {
    let out = std::cell::RefCell::new(Vec::new());
    if [from.0, from.1, to.0, to.1].iter().all(|v| v.is_finite()) {
        line(from.0, from.1, to.0, to.1, &|x, y| {
            out.borrow_mut().push((x, y));
            true
        }, &|_, _| true);
    }
    out.into_inner()
}

/// Kommt man in gerader Linie von `from` nach `to`? Die versperrte Startzelle darf man verlassen.
pub fn can_walk(scene: &Scene, from: (f64, f64), to: (f64, f64)) -> bool {
    let ((x0, y0), (x1, y1)) = (from, to);
    if ![x0, y0, x1, y1].iter().all(|v| v.is_finite()) || x1 < 0.0 || y1 < 0.0 || x1 >= scene.w as f64 || y1 >= scene.h as f64 {
        return false;
    }
    let (sx, sy) = (x0.floor() as i64, y0.floor() as i64);
    // Auf Bild-Karten ist leeres Gelände begehbar: Der Boden steckt im Bild.
    let free = |x: i64, y: i64| cell(&scene.rows, x, y).is_some_and(|c| terrain().contains_key(&c) && (is_walkable(c) || (c == '.' && !scene.bg.art.is_empty())));
    line(x0, y0, x1, y1, &|x, y| (x == sx && y == sy) || free(x, y), &|a, b| free(a.0, a.1) || free(b.0, b.1))
}
