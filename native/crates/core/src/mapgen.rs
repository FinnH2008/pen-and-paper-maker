//! Karten-Generatoren, Zeile für Zeile wie js/core/mapgen.js: gleicher Seed ergibt dieselbe Karte.
//! Die Reihenfolge der Zufallszahlen ist Teil des Ergebnisses – beim Umstellen die Referenzwerte im Test beachten.
use crate::data::{is_walkable, terrain};
use crate::state::Token;
use crate::util::{hash_str, hypot, js_round, random, seeded};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::sync::LazyLock;

#[derive(Debug, Clone, Deserialize)]
pub struct Theme {
    pub id: String,
    pub name: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Generator {
    pub id: String,
    pub name: String,
    pub desc: String,
    pub themes: Vec<Theme>,
}

/// [art, Name, Farbe, Größe, Lichtradius]
#[derive(Deserialize)]
struct Prop(String, String, String, f64, #[serde(default)] Option<f64>);

#[derive(Deserialize)]
struct Data {
    generators: Vec<Generator>,
    props: IndexMap<String, Prop>,
    ships: IndexMap<String, Vec<String>>,
}

static DATA: LazyLock<Data> = LazyLock::new(|| serde_json::from_str(include_str!("../data/mapgen.json")).expect("mapgen.json"));

pub fn generators() -> &'static [Generator] {
    &DATA.generators
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Room {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub name: String,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GeneratedMap {
    pub w: usize,
    pub h: usize,
    pub rows: Vec<String>,
    /// Gegenstände ohne id
    pub tokens: Vec<Token>,
    pub spawn: Point,
    pub tint: String,
    pub weather: String,
    pub rooms: Vec<Room>,
    pub seed: u32,
}

#[derive(Debug, Clone)]
pub struct Options {
    pub kind: String,
    pub theme: String,
    /// 12…80
    pub w: usize,
    pub h: usize,
    /// None = zufällig; Texte über `seed_of`
    pub seed: Option<u32>,
    /// Dichte der Gegenstände 0…2
    pub fill: f64,
}

impl Default for Options {
    fn default() -> Self {
        Options { kind: "dungeon".into(), theme: String::new(), w: 32, h: 24, seed: None, fill: 1.0 }
    }
}

/// Zahl aus einem Seed-Wort.
pub fn seed_of(word: &str) -> u32 {
    hash_str(word)
}

pub fn is_passable(ch: char) -> bool {
    is_walkable(ch) || ch == 'D' || ch == 'O'
}

fn blocks(ch: char) -> bool {
    terrain().get(&ch).is_some_and(|t| t.blocks)
}

const N4: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];
const N8: [(i32, i32); 8] = [(0, -1), (1, 0), (0, 1), (-1, 0), (-1, -1), (1, -1), (1, 1), (-1, 1)];

fn walk(ch: Option<char>) -> bool {
    ch.is_some_and(is_walkable)
}
fn floor(v: f64) -> i32 {
    v.floor() as i32
}
fn ceil(v: f64) -> i32 {
    v.ceil() as i32
}
fn round(v: f64) -> i32 {
    js_round(v) as i32
}
fn clampi(v: i32, lo: i32, hi: i32) -> i32 {
    hi.min(lo.max(v))
}
fn clampf(v: f64, lo: f64, hi: f64) -> f64 {
    hi.min(lo.max(v))
}

/* ---------- Zufall und Rauschen ---------- */
struct Rng(Box<dyn FnMut() -> f64>);

impl Rng {
    fn f(&mut self) -> f64 {
        (self.0)()
    }
    fn int(&mut self, a: i32, b: i32) -> i32 {
        a + floor(self.f() * f64::from(b - a + 1))
    }
    fn index(&mut self, len: usize) -> usize {
        ((self.f() * len as f64) as usize).min(len.saturating_sub(1))
    }
    fn pick<T: Copy>(&mut self, l: &[T]) -> T {
        l[self.index(l.len())]
    }
    fn chance(&mut self, p: f64) -> bool {
        self.f() < p
    }
    fn shuffle<T>(&mut self, l: &mut [T]) {
        for i in (1..l.len()).rev() {
            let j = (self.f() * (i + 1) as f64) as usize;
            l.swap(i, j.min(i));
        }
    }
}

#[derive(Clone, Copy)]
struct Noise(i32);

impl Noise {
    fn hash(self, x: i32, y: i32) -> f64 {
        let v = x.wrapping_mul(374_761_393) ^ y.wrapping_mul(668_265_263) ^ self.0.wrapping_mul(1_442_695_041);
        let v = (v ^ ((v as u32 >> 13) as i32)).wrapping_mul(1_274_126_177);
        f64::from((v ^ ((v as u32 >> 16) as i32)) as u32) / 4_294_967_296.0
    }
    fn smooth(self, x: f64, y: f64) -> f64 {
        let (xi, yi) = (floor(x), floor(y));
        let (xf, yf) = (x - f64::from(xi), y - f64::from(yi));
        let (u, v) = (xf * xf * (3.0 - 2.0 * xf), yf * yf * (3.0 - 2.0 * yf));
        let (a, b, c, d) = (self.hash(xi, yi), self.hash(xi + 1, yi), self.hash(xi, yi + 1), self.hash(xi + 1, yi + 1));
        a + (b - a) * u + (c - a) * v + (a - b - c + d) * u * v
    }
    fn at(self, x: f64, y: f64, f: f64) -> f64 {
        self.smooth(x * f, y * f) * 0.65 + self.smooth(x * f * 2.3 + 17.0, y * f * 2.3 + 5.0) * 0.25 + self.smooth(x * f * 5.0 + 3.0, y * f * 5.0 + 31.0) * 0.1
    }
    fn i(self, x: i32, y: i32, f: f64) -> f64 {
        self.at(f64::from(x), f64::from(y), f)
    }
}

/* ---------- Raster ---------- */
struct Grid {
    w: i32,
    h: i32,
    a: Vec<char>,
}

impl Grid {
    fn inside(&self, x: i32, y: i32) -> bool {
        x >= 0 && y >= 0 && x < self.w && y < self.h
    }
    fn idx(&self, x: i32, y: i32) -> usize {
        (y * self.w + x) as usize
    }
    fn get(&self, x: i32, y: i32) -> Option<char> {
        self.inside(x, y).then(|| self.a[self.idx(x, y)])
    }
    fn set(&mut self, x: i32, y: i32, ch: char) {
        if self.inside(x, y) {
            let i = self.idx(x, y);
            self.a[i] = ch;
        }
    }
    fn rect(&mut self, x: i32, y: i32, w: i32, h: i32, ch: char) {
        for j in y..y + h {
            for i in x..x + w {
                self.set(i, j, ch);
            }
        }
    }
    fn disc(&mut self, cx: f64, cy: f64, r: f64, ch: char, noise: Option<Noise>, rough: f64) {
        let mut y = floor(cy - r - 2.0);
        while f64::from(y) <= cy + r + 2.0 {
            let mut x = floor(cx - r - 2.0);
            while f64::from(x) <= cx + r + 2.0 {
                let d = hypot(f64::from(x) - cx, f64::from(y) - cy) + noise.map_or(0.0, |n| (n.i(x, y, 0.4) - 0.5) * rough);
                if d <= r {
                    self.set(x, y, ch);
                }
                x += 1;
            }
            y += 1;
        }
    }
    fn cells(&self) -> impl Iterator<Item = (i32, i32)> {
        let (w, h) = (self.w, self.h);
        (0..h).flat_map(move |y| (0..w).map(move |x| (x, y)))
    }
    /// Zeilenweise; Änderungen wirken sofort auf die folgenden Zellen.
    fn each(&mut self, mut f: impl FnMut(&mut Grid, i32, i32, char)) {
        for (x, y) in self.cells() {
            let ch = self.a[self.idx(x, y)];
            f(self, x, y, ch);
        }
    }
    fn near(&self, x: i32, y: i32, f: impl Fn(Option<char>) -> bool) -> bool {
        N4.iter().any(|(dx, dy)| f(self.get(x + dx, y + dy)))
    }
    fn rows(&self) -> Vec<String> {
        self.a.chunks(self.w as usize).map(|r| r.iter().collect()).collect()
    }
}

fn components(g: &Grid) -> (Vec<i32>, Vec<Vec<usize>>) {
    let w = g.w as usize;
    let mut label = vec![-1i32; g.a.len()];
    let mut comps: Vec<Vec<usize>> = Vec::new();
    for i in 0..g.a.len() {
        if label[i] >= 0 || !is_passable(g.a[i]) {
            continue;
        }
        let id = comps.len() as i32;
        let mut cells = vec![i];
        label[i] = id;
        let mut k = 0;
        while k < cells.len() {
            let (x, y) = ((cells[k] % w) as i32, (cells[k] / w) as i32);
            for (dx, dy) in N4 {
                let (nx, ny) = (x + dx, y + dy);
                if g.inside(nx, ny) {
                    let n = g.idx(nx, ny);
                    if label[n] < 0 && is_passable(g.a[n]) {
                        label[n] = id;
                        cells.push(n);
                    }
                }
            }
            k += 1;
        }
        comps.push(cells);
    }
    (label, comps)
}

// Verbindet getrennte Gebiete: winzige werden zugeschüttet, größere über den billigsten Weg angeschlossen.
// cost: Aufwand, ein Hindernis zu durchbrechen (None = nie); carve: neues Zeichen; fill: Zeichen zum Zuschütten.
struct Connect<'a> {
    cost: &'a dyn Fn(char, i32, i32) -> Option<usize>,
    carve: &'a dyn Fn(char) -> char,
    fill: &'a dyn Fn(char) -> char,
    min_size: usize,
}

fn connect(g: &mut Grid, o: Connect, after: Option<&dyn Fn(&mut Grid)>) {
    let w = g.w as usize;
    for _ in 0..400 {
        let (label, comps) = components(g);
        if comps.len() <= 1 {
            return;
        }
        let mut main = 0;
        for (i, c) in comps.iter().enumerate() {
            if c.len() > comps[main].len() {
                main = i;
            }
        }
        let mut did = false;
        for (i, c) in comps.iter().enumerate() {
            if i != main && c.len() < o.min_size {
                for &k in c {
                    g.a[k] = (o.fill)(g.a[k]);
                }
                did = true;
            }
        }
        if did {
            continue;
        }
        let other = usize::from(main == 0);
        // Dijkstra mit kleinen Kosten (Eimer-Warteschlange)
        let mut dist = vec![usize::MAX; g.a.len()];
        let mut prev = vec![usize::MAX; g.a.len()];
        let mut buckets: Vec<Vec<usize>> = vec![comps[other].clone()];
        for &k in &comps[other] {
            dist[k] = 0;
        }
        let mut hit = None;
        let mut d = 0;
        while d < buckets.len() && hit.is_none() {
            let mut q = 0;
            while q < buckets[d].len() {
                let k = buckets[d][q];
                q += 1;
                if dist[k] != d {
                    continue;
                }
                if label[k] >= 0 && label[k] as usize != other {
                    hit = Some(k);
                    break;
                }
                let (x, y) = ((k % w) as i32, (k / w) as i32);
                for (dx, dy) in N4 {
                    let (nx, ny) = (x + dx, y + dy);
                    if !g.inside(nx, ny) {
                        continue;
                    }
                    let n = g.idx(nx, ny);
                    let ch = g.a[n];
                    let cost = if is_passable(ch) { Some(1) } else { (o.cost)(ch, nx, ny) };
                    let Some(cost) = cost else { continue };
                    if d + cost < dist[n] {
                        dist[n] = d + cost;
                        prev[n] = k;
                        if buckets.len() <= d + cost {
                            buckets.resize(d + cost + 1, Vec::new());
                        }
                        buckets[d + cost].push(n);
                    }
                }
            }
            d += 1;
        }
        let Some(hit) = hit else {
            for &k in &comps[other] {
                g.a[k] = (o.fill)(g.a[k]);
            }
            continue;
        };
        let mut k = hit;
        while k != usize::MAX {
            if !is_passable(g.a[k]) {
                g.a[k] = (o.carve)(g.a[k]);
                if let Some(after) = after {
                    after(g);
                }
            }
            k = prev[k];
        }
    }
}

/* ---------- Kontext ---------- */
#[derive(Clone, Copy, Default)]
struct Extra {
    jitter: f64,
    size: Option<f64>,
    rot: f64,
    flip: bool,
    any: bool,
    color: Option<&'static str>,
}

#[derive(Clone, Copy)]
struct Rect {
    x: i32,
    y: i32,
    w: i32,
    h: i32,
}

fn rc(x: i32, y: i32, w: i32, h: i32) -> Rect {
    Rect { x, y, w, h }
}

impl Rect {
    fn cx(self) -> i32 {
        self.x + (self.w >> 1)
    }
    fn cy(self) -> i32 {
        self.y + (self.h >> 1)
    }
    fn has(self, x: i32, y: i32) -> bool {
        x >= self.x && x < self.x + self.w && y >= self.y && y < self.y + self.h
    }
}

// Überlappungsfreie Rechtecke
fn overlaps(a: Rect, b: Rect, pad: i32) -> bool {
    a.x < b.x + b.w + pad && a.x + a.w + pad > b.x && a.y < b.y + b.h + pad && a.y + a.h + pad > b.y
}

type Cells = Vec<(i32, i32)>;
struct Slots {
    wall: Cells,
    mid: Cells,
    corner: Cells,
}

struct Ctx {
    w: i32,
    h: i32,
    g: Grid,
    rng: Rng,
    noise: Noise,
    density: f64,
    tokens: Vec<Token>,
    rooms: Vec<Room>,
    used: HashSet<i32>,
    spawn: Point,
    tint: &'static str,
    weather: &'static str,
}

impl Ctx {
    fn room(&mut self, r: Rect, name: &str) {
        self.rooms.push(Room { x: r.x, y: r.y, w: r.w, h: r.h, name: name.into() });
    }

    fn free(&self, x: i32, y: i32, size: f64, any: bool) -> bool {
        let n = 1.max(round(size));
        (0..n).all(|j| {
            (0..n).all(|i| {
                let (i, j) = (x + i, y + j);
                self.g.get(i, j).is_some_and(|c| (any || is_walkable(c)) && c != 'S' && c != 'D' && c != 'O')
                    && !self.used.contains(&(j * self.w + i))
                    && !self.g.near(i, j, |c| matches!(c, Some('D' | 'O')))
            })
        })
    }

    // Setzt ein Prop mit linker oberer Zelle (x,y); gibt true zurück, wenn Platz war.
    fn put_x(&mut self, key: &str, x: i32, y: i32, e: Extra) -> bool {
        let Prop(art, name, color, size, light) = &DATA.props[key];
        let s = e.size.filter(|s| *s != 0.0).unwrap_or(*size);
        let n = 1.max(round(s));
        if self.density == 0.0 || self.tokens.len() >= 600 || !self.free(x, y, s, e.any) {
            return false;
        }
        for j in 0..n {
            for i in 0..n {
                self.used.insert((y + j) * self.w + x + i);
            }
        }
        let tx = f64::from(x) + f64::from(n) / 2.0 + (self.rng.f() - 0.5) * e.jitter;
        let ty = f64::from(y) + f64::from(n) / 2.0 + (self.rng.f() - 0.5) * e.jitter;
        self.tokens.push(Token {
            layer: "prop".into(),
            name: name.clone(),
            art: art.clone(),
            color: e.color.map_or_else(|| color.clone(), String::from),
            x: tx,
            y: ty,
            size: s,
            rot: e.rot,
            flip: e.flip,
            light: light.unwrap_or(0.0),
            ..Token::default()
        });
        true
    }
    fn put(&mut self, key: &str, x: i32, y: i32) -> bool {
        self.put_x(key, x, y, Extra::default())
    }

    // Verstreut `count` Props auf zufällige passende Zellen.
    fn sprinkle_x(&mut self, keys: &[&str], count: f64, test: impl Fn(&Grid, i32, i32, char) -> bool, mut extra: impl FnMut(&mut Rng) -> Extra) {
        let count = js_round(count * self.density);
        let (mut i, mut tries) = (0.0, 0.0);
        while i < count && tries < count * 30.0 {
            tries += 1.0;
            let x = self.rng.int(0, self.w - 1);
            let y = self.rng.int(0, self.h - 1);
            let Some(ch) = self.g.get(x, y) else { continue };
            if test(&self.g, x, y, ch) {
                let key = self.rng.pick(keys);
                let e = extra(&mut self.rng);
                if self.put_x(key, x, y, e) {
                    i += 1.0;
                }
            }
        }
    }
    fn sprinkle(&mut self, keys: &[&str], count: f64, test: impl Fn(&Grid, i32, i32, char) -> bool) {
        self.sprinkle_x(keys, count, test, |_| Extra::default());
    }

    // Zellen eines Raums, getrennt nach Wandplätzen und freier Mitte.
    fn slots(&mut self, r: Rect) -> Slots {
        let mut s = Slots { wall: vec![], mid: vec![], corner: vec![] };
        for y in r.y..r.y + r.h {
            for x in r.x..r.x + r.w {
                if !walk(self.g.get(x, y)) {
                    continue;
                }
                let blocked: Vec<(i32, i32)> = N4.iter().copied().filter(|(dx, dy)| !self.g.get(x + dx, y + dy).is_some_and(is_passable)).collect();
                if blocked.len() >= 2 && blocked.iter().any(|b| b.0 != 0) && blocked.iter().any(|b| b.1 != 0) {
                    s.corner.push((x, y));
                }
                if blocked.is_empty() { s.mid.push((x, y)) } else { s.wall.push((x, y)) }
            }
        }
        self.rng.shuffle(&mut s.wall);
        self.rng.shuffle(&mut s.mid);
        self.rng.shuffle(&mut s.corner);
        s
    }

    fn along_x(&mut self, list: &[(i32, i32)], key: &str, count: f64, e: Extra) {
        let mut n = js_round(count * self.density);
        for &(x, y) in list {
            if n <= 0.0 {
                break;
            }
            if self.put_x(key, x, y, e) {
                n -= 1.0;
            }
        }
    }
    fn along(&mut self, list: &[(i32, i32)], key: &str, count: f64) {
        self.along_x(list, key, count, Extra::default());
    }
}

fn mst(points: &[(f64, f64)], rng: &mut Rng, extra: usize) -> Vec<(usize, usize)> {
    let mut edges: Vec<(usize, usize)> = vec![];
    let mut tree = vec![0];
    let mut rest: Vec<usize> = (1..points.len()).collect();
    let d = |a: usize, b: usize| hypot(points[a].0 - points[b].0, points[a].1 - points[b].1);
    while !rest.is_empty() {
        let mut best: Option<(usize, usize, f64)> = None;
        for &a in &tree {
            for &b in &rest {
                if best.is_none_or(|x| d(a, b) < x.2) {
                    best = Some((a, b, d(a, b)));
                }
            }
        }
        let Some((a, b, _)) = best else { break };
        edges.push((a, b));
        tree.push(b);
        rest.retain(|&x| x != b);
    }
    let mut more = vec![];
    for a in 0..points.len() {
        for b in a + 1..points.len() {
            if !edges.contains(&(a, b)) && !edges.contains(&(b, a)) {
                more.push((a, b, d(a, b)));
            }
        }
    }
    more.sort_by(|a, b| a.2.total_cmp(&b.2));
    more.truncate(extra * 3);
    rng.shuffle(&mut more);
    edges.extend(more.iter().take(extra).map(|e| (e.0, e.1)));
    edges
}

// Umrandet alle Bodenzellen, die an Leere grenzen, mit Mauern.
fn wall_around(g: &mut Grid, wall: char, void: char) {
    let add: Cells = g
        .cells()
        .filter(|&(x, y)| g.get(x, y) == Some(void) && N8.iter().any(|(dx, dy)| g.get(x + dx, y + dy).is_some_and(|n| n != void && !blocks(n))))
        .collect();
    for (x, y) in add {
        g.set(x, y, wall);
    }
}

// Brunnenbecken aus Wasser mit Figur in der Mitte.
fn basin(c: &mut Ctx, x: i32, y: i32) {
    for j in -1..=1 {
        for i in -1..=1 {
            if i != 0 || j != 0 {
                c.g.set(x + i, y + j, 'w');
            }
        }
    }
    c.put_x("bust", x, y, Extra { any: true, ..Extra::default() });
}

/* ================= Dungeon ================= */
fn dungeon(c: &mut Ctx, theme: &str) {
    let (w, h) = (c.w, c.h);
    let (floor_ch, alt, wall, tint) = match theme {
        "crypt" => ('c', 'r', '#', "cave"),
        "fortress" => ('c', 'h', '#', "dusk"),
        "temple" => ('t', 'c', '#', "cave"),
        _ => ('c', 'C', 'B', "toxic"),
    };
    c.tint = tint;
    let mut rooms: Vec<Rect> = vec![];
    let max_side = clampi(w.min(h) / 3, 4, 11);
    let target = 2.max(round(f64::from(w * h) / 95.0)) as usize;
    let mut i = 0;
    while i < target * 25 && rooms.len() < target {
        i += 1;
        let rw = c.rng.int(4.min(max_side), max_side);
        let rh = c.rng.int(4.min(max_side), 4.max(max_side - 1));
        if w - rw - 2 < 1 || h - rh - 2 < 1 {
            continue;
        }
        let x = c.rng.int(1, w - rw - 1);
        let y = c.rng.int(1, h - rh - 1);
        let r = rc(x, y, rw, rh);
        if !rooms.iter().any(|&o| overlaps(r, o, 2)) {
            rooms.push(r);
        }
    }
    if rooms.len() < 2 {
        rooms = vec![rc(1, 1, 3.max((w >> 1) - 2), 3.max((h >> 1) - 1)), rc((w >> 1) + 1, (h >> 1) + 1, 3.max(w - (w >> 1) - 2), 3.max(h - (h >> 1) - 2))];
    }
    let centers: Vec<(i32, i32)> = rooms.iter().map(|r| (r.cx(), r.cy())).collect();
    let in_room = |x: i32, y: i32| rooms.iter().any(|r| r.has(x, y));
    for &r in &rooms {
        let f = if c.rng.chance(0.2) && theme != "temple" { alt } else { floor_ch };
        c.g.rect(r.x, r.y, r.w, r.h, f);
        if r.w >= 7 && r.h >= 7 && c.rng.chance(0.4) {
            for (i, j) in [(0, 0), (1, 0), (0, 1)] {
                for (sx, sy) in [(1, 1), (-1, 1), (1, -1), (-1, -1)] {
                    c.g.set(if sx > 0 { r.x + i } else { r.x + r.w - 1 - i }, if sy > 0 { r.y + j } else { r.y + r.h - 1 - j }, '.');
                }
            }
        }
    }
    let points: Vec<(f64, f64)> = centers.iter().map(|p| (f64::from(p.0), f64::from(p.1))).collect();
    for (a, b) in mst(&points, &mut c.rng, 1.max(rooms.len() >> 3)) {
        let (mut x, mut y) = centers[a];
        let (tx, ty) = centers[b];
        let x_first = c.rng.chance(0.5);
        for pass in 0..2 {
            let horizontal = (pass == 0) == x_first;
            while (horizontal && x != tx) || (!horizontal && y != ty) {
                if horizontal { x += (tx - x).signum() } else { y += (ty - y).signum() }
                if c.g.get(x, y) == Some('.') {
                    c.g.set(x, y, floor_ch);
                }
            }
        }
    }
    wall_around(&mut c.g, wall, '.');
    // Türen an Raumeingängen
    let rng = &mut c.rng;
    c.g.each(|g, x, y, ch| {
        if ch != floor_ch || in_room(x, y) {
            return;
        }
        let solid = |x, y| g.get(x, y).is_none_or(|ch| ch == wall || ch == '.');
        let horiz = solid(x - 1, y) && solid(x + 1, y) && (in_room(x, y - 1) || in_room(x, y + 1));
        let vert = solid(x, y - 1) && solid(x, y + 1) && (in_room(x - 1, y) || in_room(x + 1, y));
        if (horiz || vert) && !g.near(x, y, |c| matches!(c, Some('D' | 'O'))) && rng.chance(0.82) {
            let door = if rng.chance(0.78) { 'D' } else { 'O' };
            g.set(x, y, door);
        }
    });

    let mut start = 0;
    for i in 1..rooms.len() {
        if rooms[start].x + rooms[start].y >= rooms[i].x + rooms[i].y {
            start = i;
        }
    }
    let far = |i: usize| hypot(f64::from(rooms[i].cx() - rooms[start].cx()), f64::from(rooms[i].cy() - rooms[start].cy()));
    let mut boss = 0;
    for i in 1..rooms.len() {
        if far(boss) <= far(i) {
            boss = i;
        }
    }
    let (sx, sy) = (rooms[start].cx(), rooms[start].cy());
    c.g.set(sx, sy, 'S');
    c.spawn = Point { x: f64::from(sx) + 1.5, y: f64::from(sy) + 0.5 };
    if !walk(c.g.get(sx + 1, sy)) {
        c.spawn = Point { x: f64::from(sx) + 0.5, y: f64::from(sy) + 0.5 };
    }

    let kinds: &[&str] = match theme {
        "crypt" => &["Grabkammer", "Beinhaus", "Kapelle", "Gruft"],
        "fortress" => &["Wachstube", "Schlafsaal", "Waffenkammer", "Lager", "Folterkammer"],
        "temple" => &["Gebetshalle", "Bibliothek", "Ritualraum", "Novizenzellen"],
        _ => &["Becken", "Pumpenraum", "Versteck", "Sammelkanal"],
    };
    for (i, &r) in rooms.iter().enumerate() {
        let name = if i == start {
            "Eingang"
        } else if i == boss {
            if theme == "temple" { "Allerheiligstes" } else { "Schatzkammer" }
        } else {
            kinds[(i + c.rng.int(0, 9) as usize) % kinds.len()]
        };
        c.room(r, name);
        // Säulen in großen Hallen
        if i != start && r.w >= 7 && r.h >= 6 && c.rng.chance(0.65) {
            for px in [r.x + 2, r.x + r.w - 3] {
                let mut py = r.y + 2;
                while py <= r.y + r.h - 3 {
                    c.g.set(px, py, wall);
                    py += 3;
                }
            }
        }
        if theme == "temple" && (i == boss || c.rng.chance(0.4)) {
            let carpet = if i == boss { 'k' } else { c.rng.pick(&['k', 'K']) };
            c.g.rect(r.cx() - i32::from(r.w > 5), r.y + 1, if r.w > 5 { 2 } else { 1 }, r.h - 2, carpet);
        }
        if theme == "sewer" && i != start && r.w >= 5 && r.h >= 5 && c.rng.chance(0.6) {
            let liquid = if c.rng.chance(0.3) { 'Y' } else { 'w' };
            for y in r.y + 1..r.y + r.h - 1 {
                for x in r.x + 1..r.x + r.w - 1 {
                    if walk(c.g.get(x, y)) {
                        c.g.set(x, y, liquid);
                    }
                }
            }
            if r.w > 5 {
                c.g.rect(r.cx(), r.y + 1, 1, r.h - 2, 'h');
            }
        }
        let s = c.slots(r);
        let big = f64::from(r.w * r.h);
        let lights = if i == boss { 4 } else { c.rng.int(1, 2) };
        let light = match theme {
            "temple" => "brazier",
            _ => "torch",
        };
        c.along(&s.corner, light, f64::from(lights));
        if i == start {
            c.along(&s.wall, "crate", 1.0);
            continue;
        }
        if i == boss {
            let temple = theme == "temple";
            if !c.put(if temple { "altar" } else { "throne" }, r.cx() - i32::from(temple), r.y) {
                c.put("altar", r.cx(), r.cy());
            }
            c.along(&s.wall, "treasure", 1.0);
            c.along(&s.wall, "coins", 4.0);
            c.along(&s.wall, "lockedChest", 1.0);
            c.along(&s.mid, "gem", 2.0);
            continue;
        }
        match name {
            "Grabkammer" | "Gruft" => {
                let mut y = r.y + 1;
                while y < r.y + r.h - 1 {
                    let mut x = r.x + 1;
                    while x < r.x + r.w - 1 {
                        c.put("sarcophagus", x, y);
                        x += 3;
                    }
                    y += 3;
                }
                c.along(&s.wall, "candles", 1.0);
            }
            "Beinhaus" => {
                c.along(&s.wall, "bones", big / 6.0);
                c.along(&s.wall, "skull", big / 9.0);
                c.along(&s.corner, "web", 2.0);
                c.along(&s.mid, "coffin", 1.0);
            }
            "Kapelle" | "Ritualraum" | "Gebetshalle" => {
                if !c.put("altar", r.cx(), r.y + 1) {
                    c.put("altar", r.cx(), r.cy());
                }
                c.along(&s.wall, "candelabra", 2.0);
                c.along(&s.wall, "bust", 2.0);
            }
            "Wachstube" => {
                c.put("table", r.cx(), r.cy());
                c.put("chair", r.cx() - 1, r.cy());
                c.put("chair", r.cx() + 1, r.cy());
                c.along(&s.wall, "weapons", 2.0);
                c.along(&s.wall, "barrel", 2.0);
            }
            "Schlafsaal" | "Novizenzellen" => {
                c.along(&s.wall, "bed", big / 8.0);
                c.along(&s.wall, "chest", 2.0);
            }
            "Waffenkammer" => {
                c.along(&s.wall, "weapons", big / 7.0);
                c.along(&s.wall, "anvil", 1.0);
                c.along(&s.mid, "crate", 2.0);
            }
            "Lager" | "Versteck" => {
                c.along(&s.wall, "crate", big / 8.0);
                c.along(&s.wall, "barrel", big / 10.0);
                c.along(&s.wall, "chest", 1.0);
            }
            "Folterkammer" => {
                c.along(&s.wall, "bones", 3.0);
                c.along(&s.mid, "cauldron", 1.0);
                c.along(&s.wall, "skull", 2.0);
                c.along(&s.mid, "longtable", 1.0);
            }
            "Bibliothek" => {
                c.along(&s.wall, "shelf", big / 6.0);
                c.put("table", r.cx(), r.cy());
                c.along(&s.mid, "books", 2.0);
                c.along(&s.wall, "scroll", 1.0);
            }
            _ => {
                c.along(&s.wall, "barrel", 3.0);
                c.along(&s.wall, "bones", 2.0);
                c.along(&s.corner, "web", 1.0);
                c.along(&s.wall, "pipes", 2.0);
            }
        }
        if c.rng.chance(0.25) {
            c.along(&s.corner, "web", 1.0);
        }
    }
    c.sprinkle(&["bones", "skull"], rooms.len() as f64 * 0.5, |_, x, y, _| !in_room(x, y));
    connect(&mut c.g, Connect { cost: &|ch, _, _| Some(if ch == wall { 6 } else { 10 }), carve: &|_| floor_ch, fill: &|_| wall, min_size: 6 }, None);
}

/* ================= Höhle ================= */
fn cave(c: &mut Ctx, theme: &str) {
    let (w, h, noise) = (c.w, c.h, c.noise);
    let (floor_ch, patch, pool, deep) = match theme {
        "natural" => ('r', 'e', 'w', 'W'),
        "crystal" => ('r', 'a', 'i', 'w'),
        "lava" => ('a', 'r', 'l', 'l'),
        _ => ('e', 'p', 'w', 'w'),
    };
    c.tint = "cave";
    if theme == "lava" {
        c.weather = "embers";
    }
    let mine = theme == "mine";
    let mut chambers: Vec<(i32, i32, f64)> = vec![];
    let target = 3.max(round(f64::from(w * h) / 140.0)) as usize;
    let max_r = clampf(f64::from(w.min(h)) / 7.0, 2.0, 6.0);
    let mut i = 0;
    while i < target * 30 && chambers.len() < target {
        i += 1;
        let r = if mine { f64::from(c.rng.int(2, 3)) } else { 2.0 + c.rng.f() * (max_r - 2.0) };
        let x = c.rng.int(3, w - 4);
        let y = c.rng.int(3, h - 4);
        if !chambers.iter().any(|o| hypot(f64::from(o.0 - x), f64::from(o.1 - y)) < o.2 + r + 1.5) {
            chambers.push((x, y, r));
        }
    }
    if chambers.len() < 2 {
        chambers.push((3, 3, 2.0));
        chambers.push((w - 4, h - 4, 2.0));
    }
    for &(x, y, r) in &chambers {
        c.g.disc(f64::from(x), f64::from(y), r, floor_ch, (!mine).then_some(noise), r * 1.4);
    }
    let points: Vec<(f64, f64)> = chambers.iter().map(|p| (f64::from(p.0), f64::from(p.1))).collect();
    for (a, b) in mst(&points, &mut c.rng, chambers.len() >> 2) {
        let ((ax, ay), (bx, by)) = (points[a], points[b]);
        let len = ceil(hypot(bx - ax, by - ay) * 1.5);
        for i in 0..=len {
            let t = f64::from(i) / f64::from(len);
            let wob = if mine { 0.0 } else { libm::sin(t * std::f64::consts::PI) };
            let mut x = ax + (bx - ax) * t + (noise.i(i, a as i32 * 9 + 3, 0.18) - 0.5) * 6.0 * wob;
            let mut y = ay + (by - ay) * t + (noise.i(i, b as i32 * 9 + 50, 0.18) - 0.5) * 6.0 * wob;
            if mine {
                let half = f64::from(i) <= f64::from(len) / 2.0;
                x = if half { ax + (bx - ax) * t * 2.0 } else { bx };
                y = if half { ay } else { ay + (by - ay) * (t - 0.5) * 2.0 };
            }
            let r = if mine { 0.8 } else { 1.0 + noise.i(i, 7, 0.2) * 0.8 };
            c.g.disc(x, y, r, floor_ch, None, 0.0);
        }
    }
    let edge = |x: i32, y: i32| x == 0 || y == 0 || x == w - 1 || y == h - 1;
    // Rand schließen, restlicher Stein ist Fels
    c.g.each(|g, x, y, ch| {
        if ch == '.' || edge(x, y) {
            g.set(x, y, 'R');
        }
    });
    // Glätten
    if !mine {
        let mut next = c.g.a.clone();
        for (x, y) in c.g.cells() {
            if edge(x, y) {
                continue;
            }
            let walls = N8.iter().filter(|(dx, dy)| c.g.get(x + dx, y + dy) == Some('R')).count();
            let ch = c.g.get(x, y);
            if ch == Some('R') && walls <= 2 {
                next[c.g.idx(x, y)] = floor_ch;
            } else if ch != Some('R') && walls >= 6 {
                next[c.g.idx(x, y)] = 'R';
            }
        }
        c.g.a = next;
    }
    // Untergrundflecken und Teiche
    c.g.each(|g, x, y, ch| {
        if ch == floor_ch && noise.i(x + 100, y, 0.17) > 0.62 {
            g.set(x, y, patch);
        }
    });
    let level = match theme {
        "lava" => 0.62,
        "mine" => 0.8,
        _ => 0.66,
    } + if w.min(h) < 18 { 0.14 } else { 0.0 }; // kleine Höhlen: kaum Teiche
    c.g.each(|g, x, y, ch| {
        if ch == 'R' {
            return;
        }
        let n = noise.i(x, y + 200, 0.14);
        if n > level {
            g.set(x, y, if n > level + 0.08 { deep } else { pool });
        }
    });
    if mine {
        c.g.each(|g, x, y, ch| {
            if ch != 'R' && (x * 7 + y * 3) % 11 == 0 && noise.i(x, y, 0.3) > 0.5 {
                g.set(x, y, 'h');
            }
        });
    }
    let cost = |ch: char, x: i32, y: i32| (!edge(x, y)).then_some(if ch == 'R' { 6 } else { 3 });
    let carve = |ch: char| if ch == 'l' || ch == 'W' { if theme == "lava" { 'r' } else { 'w' } } else { floor_ch };
    let join = |min_size| Connect { cost: &cost, carve: &carve, fill: &|_| 'R', min_size };
    connect(&mut c.g, join(6), None);
    // Eingang: am weitesten links liegende Kammer bis zum Rand
    let mut entry = 0;
    for i in 1..chambers.len() {
        if chambers[entry].0 >= chambers[i].0 {
            entry = i;
        }
    }
    let ey = clampi(chambers[entry].1, 1, h - 2);
    let ey2 = ey + if ey < h - 2 { 1 } else { -1 };
    for x in 0..=chambers[entry].0 {
        for yy in [ey, ey2] {
            if !c.g.get(x, yy).is_some_and(is_passable) {
                c.g.set(x, yy, floor_ch);
            }
        }
    }
    connect(&mut c.g, join(0), None);
    // Zu wenig Platz (kleine Karten): tiefe Teiche trockenlegen und Kammern weiten
    let room = |g: &Grid| g.a.iter().filter(|c| is_passable(**c)).count() as f64;
    let wanted = f64::from(w * h) * 0.2;
    if room(&c.g) < wanted {
        c.g.each(|g, x, y, ch| {
            if ch == 'l' || ch == 'W' {
                g.set(x, y, patch);
            }
        });
        let mut i = 0;
        while i < 12 && room(&c.g) < wanted {
            let x = c.rng.int(3, w - 4);
            let y = c.rng.int(3, h - 4);
            c.g.disc(f64::from(x), f64::from(y), 2.0, floor_ch, None, 0.0);
            i += 1;
        }
        c.g.each(|g, x, y, _| {
            if edge(x, y) && !(x == 0 && (y == ey || y == ey2)) {
                g.set(x, y, 'R');
            }
        });
        connect(&mut c.g, join(0), None);
    }
    c.spawn = Point { x: 1.5, y: f64::from(ey) + 0.5 };
    for (i, &(x, y, radius)) in chambers.iter().enumerate() {
        let r = ceil(radius);
        let mut room = rc(clampi(x - r, 0, w - 1), clampi(y - r, 0, h - 1), 0, 0);
        room.w = (w - room.x).min(r * 2 + 1);
        room.h = (h - room.y).min(r * 2 + 1);
        let name = if i == entry { "Eingang".to_string() } else { format!("{} {}", if mine { "Stollen" } else { "Kammer" }, i + 1) };
        c.room(room, &name);
        let s = c.slots(room);
        if i == entry {
            c.along(&s.wall, "torch", 1.0);
            continue;
        }
        match theme {
            "crystal" => {
                let n = c.rng.int(2, 4);
                c.along(&s.wall, "crystal", n.into());
                let n = c.rng.int(1, 3);
                c.along(&s.wall, "crystal2", n.into());
                c.along(&s.wall, "rock", 2.0);
            }
            "lava" => {
                let n = c.rng.int(2, 4);
                c.along(&s.wall, "rock", n.into());
                c.along(&s.wall, "bones", 1.0);
                if c.rng.chance(0.3) {
                    c.along(&s.mid, "brazier", 1.0);
                }
            }
            "mine" => {
                c.along(&s.corner, "torch", 2.0);
                c.along(&s.mid, "minecart", 1.0);
                c.along(&s.wall, "crate", 2.0);
                let n = c.rng.int(0, 2);
                c.along(&s.wall, "gem", n.into());
                c.along(&s.wall, "barrel", 1.0);
            }
            _ => {
                let n = c.rng.int(2, 4);
                c.along(&s.wall, "rock", n.into());
                let n = c.rng.int(0, 2);
                c.along(&s.wall, "mushrooms", n.into());
                let n = c.rng.int(0, 2);
                c.along(&s.wall, "mushroom", n.into());
                if c.rng.chance(0.3) {
                    c.along(&s.mid, "campfire", 1.0);
                    c.along(&s.mid, "bones", 2.0);
                } else if c.rng.chance(0.3) {
                    c.along(&s.wall, "chest", 1.0);
                }
            }
        }
    }
    let keys: &[&str] = if theme == "crystal" { &["gem", "rock"] } else { &["rock", "bones", "rock", "skull"] };
    c.sprinkle(keys, f64::from(w * h) / 110.0, |g, x, y, _| g.near(x, y, |c| c == Some('R')));
}

/* ================= Wald ================= */
fn wander_path(c: &mut Ctx, vertical: bool, offset: f64, amp: f64, width: i32, mut paint: impl FnMut(&mut Grid, i32, i32)) {
    let (len, span) = if vertical { (c.h, c.w) } else { (c.w, c.h) };
    let mut prev = None;
    for i in 0..len {
        let fi = f64::from(i);
        let p = clampi(
            round(offset * f64::from(span) + (c.noise.at(fi, offset * 97.0, 0.11) - 0.5) * amp * 1.7 + libm::sin(fi * 0.21 + offset * 9.0) * amp * 0.24),
            1,
            span - 2,
        );
        let last = prev.unwrap_or(p);
        for k in last.min(p)..=last.max(p) + width - 1 {
            if vertical { paint(&mut c.g, k, i) } else { paint(&mut c.g, i, k) }
        }
        prev = Some(p);
    }
}

fn forest(c: &mut Ctx, theme: &str) {
    let (w, h, noise) = (c.w, c.h, c.noise);
    let (base, alt, floor_ch, path, water, tree, tree2) = match theme {
        "summer" => ('g', 'G', 'f', 'p', 'w', "oak", "pine"),
        "autumn" => ('f', 'g', 'e', 'p', 'w', "oak", "pine"),
        "winter" => ('n', 'n', 'r', 'p', 'i', "pine", "pine"),
        _ => ('f', 'm', 'G', 'e', 'm', "oak", "pine"),
    };
    c.weather = match theme {
        "autumn" => "leaves",
        "winter" => "snow",
        "swamp" => "fog",
        _ => "none",
    };
    c.tint = if theme == "swamp" { "toxic" } else { "day" };
    c.g.each(|g, x, y, _| {
        let a = noise.i(x, y, 0.13);
        let b = noise.i(x + 300, y + 120, 0.11);
        g.set(x, y, if a > 0.63 { alt } else if b > 0.6 { floor_ch } else { base });
    });
    if theme == "swamp" {
        c.g.each(|g, x, y, _| {
            let n = noise.i(x + 77, y + 9, 0.14);
            if n > 0.66 {
                g.set(x, y, 'W');
            } else if n > 0.55 {
                g.set(x, y, 'w');
            }
        });
    }
    // Dickicht, am Kartenrand dichter
    c.g.each(|g, x, y, ch| {
        let edge = f64::from(x.min(y).min(w - 1 - x).min(h - 1 - y)) / (f64::from(w.min(h)) * 0.22).max(4.0);
        let n = noise.i(x + 500, y + 41, 0.19) + (1.0 - edge).max(0.0) * 0.2;
        if n > 0.66 && ch != 'W' && ch != 'w' {
            g.set(x, y, 'b');
        }
    });
    // Lichtung
    let cx = c.rng.int(floor(f64::from(w) * 0.3), floor(f64::from(w) * 0.7));
    let cy = c.rng.int(floor(f64::from(h) * 0.3), floor(f64::from(h) * 0.7));
    let cr = clampf(f64::from(w.min(h)) * 0.16, 3.0, 8.0);
    c.g.disc(cx.into(), cy.into(), cr, base, Some(noise), 3.0);
    c.g.disc(cx.into(), cy.into(), 1.6, if path == 'p' { 'e' } else { path }, Some(noise), 2.0);
    // Fluss
    let vert = c.rng.chance(0.5);
    let river_at = if c.rng.chance(0.5) { 0.18 + c.rng.f() * 0.1 } else { 0.72 + c.rng.f() * 0.1 };
    let mut river: Vec<usize> = vec![];
    let mut wet: HashSet<usize> = HashSet::new();
    if theme != "swamp" || c.rng.chance(0.5) {
        let rw = if w >= 28 && h >= 28 { 3 } else { 2 };
        wander_path(c, vert, river_at, f64::from(w.min(h)) * 0.3, rw, |g, x, y| {
            if g.inside(x, y) {
                g.set(x, y, water);
                let i = g.idx(x, y);
                if wet.insert(i) {
                    river.push(i);
                }
            }
        });
        for &i in &river {
            let (x, y) = (i as i32 % w, i as i32 / w);
            for (dx, dy) in N4 {
                if c.g.get(x + dx, y + dy).is_some_and(|n| n != water) && c.rng.chance(0.4) {
                    c.g.set(x + dx, y + dy, match theme {
                        "winter" => 'n',
                        "swamp" => 'm',
                        _ => 's',
                    });
                }
            }
        }
    }
    // Weg quer zum Fluss, mit Brücke
    let mut cells: Cells = vec![];
    let at = 0.3 + c.rng.f() * 0.4;
    wander_path(c, !vert, at, f64::from(w.min(h)) * 0.35, 2, |g, x, y| {
        if g.inside(x, y) {
            let i = g.idx(x, y);
            g.set(x, y, if wet.contains(&i) { 'h' } else { path });
            cells.push((x, y));
        }
    });
    // Brücke als sauberes Rechteck über den Fluss
    let span: Vec<usize> = (0..c.g.a.len()).filter(|i| c.g.a[*i] == 'h' && wet.contains(i)).collect();
    if !span.is_empty() {
        let w_ = w as usize;
        let along = |i: &usize| (if vert { i % w_ } else { i / w_ }) as i32;
        let across = |i: &usize| (if vert { i / w_ } else { i % w_ }) as i32;
        let (a0, a1) = (span.iter().map(along).min().unwrap_or(0), span.iter().map(along).max().unwrap_or(0));
        let c0 = span.iter().map(across).min().unwrap_or(0);
        let c1 = span.iter().map(across).max().unwrap_or(0).min(c0 + 3);
        for &i in &span {
            c.g.a[i] = water;
        }
        for a in a0..=a1 {
            for b in c0..=c1 {
                if vert { c.g.set(a, b, 'h') } else { c.g.set(b, a, 'h') }
            }
        }
    }
    // Stichweg zur Lichtung
    let dist = |p: (i32, i32)| hypot(f64::from(p.0 - cx), f64::from(p.1 - cy));
    let (mut sx, mut sy) = cells.iter().copied().reduce(|b, p| if dist(p) < dist(b) { p } else { b }).unwrap_or((cx, cy));
    while sx != cx || sy != cy {
        if sx != cx && (sy == cy || c.rng.chance(0.5)) {
            sx += (cx - sx).signum();
        } else {
            sy += (cy - sy).signum();
        }
        if c.g.get(sx, sy) != Some('h') && dist((sx, sy)) > 1.6 {
            let bridge = c.g.inside(sx, sy) && wet.contains(&c.g.idx(sx, sy));
            c.g.set(sx, sy, if bridge { 'h' } else { path });
        }
    }
    connect(
        &mut c.g,
        Connect { cost: &|ch, _, _| Some(if ch == 'b' { 4 } else { 6 }), carve: &|ch| if ch == 'W' { 'w' } else { floor_ch }, fill: &|ch| if ch == 'W' { 'W' } else { 'b' }, min_size: 6 },
        None,
    );
    let first = cells.iter().copied().find(|&(x, y)| walk(c.g.get(x, y))).unwrap_or((cx, cy));
    c.spawn = Point { x: f64::from(first.0) + 0.5, y: f64::from(first.1) + 0.5 };
    c.room(rc(0.max(cx - round(cr)), 0.max(cy - round(cr)), round(cr * 2.0), round(cr * 2.0)), "Lichtung");
    // Lager auf der Lichtung
    c.put("campfire", cx, cy);
    if !c.put("tent", cx - 4, cy - 3) {
        c.put("tent", cx + 2, cy - 3);
    }
    if c.rng.chance(0.6) {
        c.put("tent", cx + 2, cy + 1);
    }
    c.put("log", cx - 2, cy + 1);
    c.put_x("log", cx + 2, cy, Extra { rot: 90.0, ..Extra::default() });
    c.put("crate", cx - 3, cy + 1);
    c.put("stump", cx + 1, cy - 2);
    let open = |_: &Grid, x: i32, y: i32, ch: char| ch != path && ch != 'h' && ch != 'w' && ch != 'i' && dist((x, y)) > cr;
    let jitter = |j: f64| move |_: &mut Rng| Extra { jitter: j, ..Extra::default() };
    let area = f64::from(w * h);
    c.sprinkle_x(&[tree, tree, tree2], area / 38.0, open, |rng| Extra { jitter: 0.5, size: Some(1.5 + rng.f() * 0.7), any: true, ..Extra::default() });
    c.sprinkle_x(&["rock"], area / 160.0, open, jitter(0.4));
    let brush: &[&str] = if theme == "winter" { &["rock", "log"] } else { &["bush", "bush", "log"] };
    c.sprinkle_x(brush, area / 110.0, open, |rng| Extra { jitter: 0.4, rot: rng.int(-30, 30).into(), ..Extra::default() });
    let small: &[&str] = match theme {
        "autumn" => &["toadstool", "mushroom", "leaf"],
        "winter" => &["bones"],
        _ => &["toadstool", "mushroom", "flower"],
    };
    c.sprinkle_x(small, area / 130.0, open, jitter(0.5));
}

/* ================= Gebäude-Helfer ================= */
// Haus mit Mauern, Boden, Tür an der gewünschten Seite (0 oben,1 rechts,2 unten,3 links) und Fenstern.
fn house(c: &mut Ctx, r: Rect, wall: char, floor_ch: char, side: usize) -> ([i32; 2], Rect) {
    c.g.rect(r.x, r.y, r.w, r.h, wall);
    c.g.rect(r.x + 1, r.y + 1, r.w - 2, r.h - 2, floor_ch);
    let mid = [[r.cx(), r.y], [r.x + r.w - 1, r.cy()], [r.cx(), r.y + r.h - 1], [r.x, r.cy()]];
    let [dx, dy] = mid[side];
    let door = if c.rng.chance(0.75) { 'D' } else { 'O' };
    c.g.set(dx, dy, door);
    let mut i = 2;
    while i < r.w - 2 {
        for y in [r.y, r.y + r.h - 1] {
            if c.g.get(r.x + i, y) == Some(wall) && !((r.x + i - dx).abs() < 2 && y == dy) && c.rng.chance(0.7) {
                c.g.set(r.x + i, y, 'F');
            }
        }
        i += 2;
    }
    let mut j = 2;
    while j < r.h - 2 {
        for x in [r.x, r.x + r.w - 1] {
            if c.g.get(x, r.y + j) == Some(wall) && !(x == dx && (r.y + j - dy).abs() < 2) && c.rng.chance(0.7) {
                c.g.set(x, r.y + j, 'F');
            }
        }
        j += 2;
    }
    ([dx, dy], rc(r.x + 1, r.y + 1, r.w - 2, r.h - 2))
}
const OUT: [(i32, i32); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

fn table_set(c: &mut Ctx, x: i32, y: i32) {
    c.put("table", x, y);
    c.put("chair", x - 1, y);
    if c.rng.chance(0.7) {
        c.put_x("chair", x + 1, y, Extra { flip: true, ..Extra::default() });
    }
    if c.rng.chance(0.3) {
        c.put("chair", x, y - 1);
    }
}

fn furnish(c: &mut Ctx, room: Rect, kind: &str) {
    let s = c.slots(room);
    let big = f64::from(room.w * room.h);
    let (cx, cy) = (room.cx(), room.cy());
    macro_rules! along {
        ($list:expr, $key:expr, $n:expr) => {
            c.along(&$list, $key, f64::from($n))
        };
    }
    match kind {
        "Wohnhaus" => {
            along!(s.corner, "bed", 1);
            along!(s.wall, "hearth", 1);
            if big >= 9.0 {
                table_set(c, cx, cy);
            }
            along!(s.wall, "chest", 1);
            let n = c.rng.int(0, 1);
            along!(s.wall, "shelf", n);
            let n = c.rng.int(0, 1);
            along!(s.wall, "barrel", n);
        }
        "Schmiede" => {
            along!(s.wall, "hearth", 1);
            c.along(if s.mid.is_empty() { &s.wall } else { &s.mid }, "anvil", 1.0);
            along!(s.wall, "weapons", 2);
            along!(s.wall, "barrel", 2);
        }
        "Laden" => {
            along!(s.wall, "shelf", 3);
            along!(s.wall, "crate", 2);
            along!(s.wall, "barrel", 2);
            along!(s.mid, "longtable", 1);
            along!(s.wall, "potion", 2);
        }
        "Lager" | "Vorratsraum" => {
            c.along(&s.wall, "crate", big / 5.0);
            c.along(&s.wall, "barrel", big / 7.0);
            along!(s.wall, "barrels", 1);
            c.along(&s.mid, "crate", big / 14.0);
        }
        "Schankraum" => {
            let mut y = room.y + 1;
            while y < room.y + room.h - 1 {
                let mut x = room.x + 2;
                while x < room.x + room.w - 2 {
                    if c.rng.chance(0.85) {
                        table_set(c, x, y);
                        if c.rng.chance(0.5) {
                            c.put("beer", x, y + 1);
                        }
                    }
                    x += 4;
                }
                y += 3;
            }
            along!(s.corner, "barrel", 2);
            along!(s.wall, "hearth", 1);
            along!(s.wall, "candelabra", 2);
            along!(s.wall, "barrels", 1);
        }
        "Küche" => {
            along!(s.wall, "hearth", 1);
            along!(s.wall, "cauldron", 1);
            along!(s.wall, "stove", 1);
            along!(s.wall, "barrel", 2);
            c.put("longtable", cx, cy);
            along!(s.mid, "bread", 1);
            along!(s.mid, "meat", 1);
        }
        "Gästezimmer" | "Schlafgemach" => {
            along!(s.corner, "bed", if big > 14.0 { 2 } else { 1 });
            along!(s.wall, "chest", 1);
            along!(s.wall, "candles", 1);
            if big >= 12.0 {
                along!(s.mid, "chair", 1);
            }
        }
        "Schreibstube" | "Studierzimmer" => {
            along!(s.wall, "shelf", 2);
            c.put("desk", cx, cy);
            c.put("chair", cx, cy + 1);
            along!(s.wall, "lockedChest", 1);
            along!(s.wall, "globe", 1);
            along!(s.wall, "candles", 1);
        }
        "Speisesaal" => {
            let len = clampi(room.w - 6, 3, 9);
            let from = cx - (len >> 1);
            let lines = if room.h >= 11 { vec![room.y + room.h / 3, room.y + (room.h * 2) / 3] } else { vec![cy] };
            for ty in lines {
                for x in from..from + len {
                    c.put("longtable", x, ty);
                    c.put("chair", x, ty - 1);
                    c.put("chair", x, ty + 1);
                    if c.rng.chance(0.3) {
                        c.put_x("candles", x, ty, Extra { any: true, ..Extra::default() });
                    }
                }
            }
            along!(s.corner, "candelabra", 4);
            along!(s.wall, "bust", 4);
            along!(s.wall, "hearth", 2);
            along!(s.wall, "shelf", 2);
        }
        "Salon" => {
            along!(s.wall, "sofa", 2);
            c.put("table", cx, cy);
            along!(s.wall, "piano", 1);
            along!(s.wall, "hearth", 1);
            along!(s.corner, "herb", 3);
        }
        "Bibliothek" | "Archiv" => {
            let mut y = room.y + 1;
            while y < room.y + room.h - 1 {
                for x in room.x + 1..room.x + room.w - 1 {
                    if (x - room.x) % 6 != 0 && (x - room.x) % 6 != 5 {
                        c.put("shelf", x, y);
                    }
                }
                y += 3;
            }
            c.along(&s.wall, "shelf", big / 9.0);
            along!(s.mid, "books", 3);
            along!(s.corner, "candelabra", 2);
        }
        "Lesesaal" => {
            let mut y = room.y + 2;
            while y < room.y + room.h - 2 {
                let mut x = room.x + 2;
                while x < room.x + room.w - 2 {
                    c.put("desk", x, y);
                    c.put("chair", x, y + 1);
                    if c.rng.chance(0.5) {
                        c.put("books", x + 1, y);
                    }
                    x += 4;
                }
                y += 3;
            }
            c.along(&s.wall, "shelf", big / 7.0);
            along!(s.corner, "globe", 1);
            along!(s.corner, "candelabra", 3);
        }
        "Alchemielabor" => {
            along!(s.wall, "alembic", 2);
            along!(s.wall, "cauldron", 1);
            along!(s.wall, "potion", 3);
            c.put("longtable", cx, cy);
            along!(s.wall, "shelf", 2);
        }
        "Flur" => {
            along!(s.corner, "herb", 2);
            along!(s.wall, "bust", 2);
            along!(s.corner, "candelabra", 2);
        }
        _ => {}
    }
}

/* ================= Dorf ================= */
fn village(c: &mut Ctx, theme: &str) {
    let (w, h, noise) = (c.w, c.h, c.noise);
    let (base, alt, road, square, walls, floor_ch, tree, field): (char, char, char, char, &[char], char, &str, char) = match theme {
        "farm" => ('g', 'G', 'p', 'C', &['T', 'T', '#', 'B'], 'h', "oak", 'e'),
        "winter" => ('n', 'n', 'p', 'C', &['T', 'T', '#'], 'h', "pine", 'r'),
        _ => ('s', 's', 'p', 'c', &['B', '#'], 'c', "palm", 'e'),
    };
    if theme == "winter" {
        c.weather = "snow";
    }
    c.g.each(|g, x, y, _| g.set(x, y, if noise.i(x, y, 0.16) > 0.64 { alt } else { base }));
    let sw = clampi(round(f64::from(w) * 0.22), 5, 11);
    let sh = clampi(round(f64::from(h) * 0.22), 5, 9);
    let sqx = ((w - sw) >> 1) + c.rng.int(-2, 2);
    let sqy = ((h - sh) >> 1) + c.rng.int(-2, 2);
    let sq = rc(sqx, sqy, sw, sh);
    let (cx, cy) = (sq.cx(), sq.cy());
    let road_w = 2;
    // zwei Hauptstraßen, leicht geschwungen
    for vertical in [true, false] {
        let (len, mid, centre) = if vertical { (h, cx, cy) } else { (w, cy, cx) };
        for i in 0..len {
            let bend = round((noise.i(i, if vertical { 11 } else { 63 }, 0.08) - 0.5) * 9.0 * clampf(f64::from((i - centre).abs() - 4) / 8.0, 0.0, 1.0));
            for k in -1..road_w {
                if k >= 0 || noise.i(i, k + 90, 0.3) > 0.55 {
                    if vertical { c.g.set(mid + bend + k, i, road) } else { c.g.set(i, mid + bend + k, road) }
                }
            }
        }
    }
    c.g.rect(sq.x, sq.y, sq.w, sq.h, square);
    for (x, y) in [(sq.x, sq.y), (sq.x + sq.w - 1, sq.y), (sq.x, sq.y + sq.h - 1), (sq.x + sq.w - 1, sq.y + sq.h - 1)] {
        c.g.set(x, y, road);
    }
    // Häuser
    let blocked = |g: &Grid, r: Rect| {
        if r.x < 1 || r.y < 1 || r.x + r.w > w - 1 || r.y + r.h > h - 1 || overlaps(r, sq, 1) {
            return true;
        }
        (r.y - 1..=r.y + r.h).any(|y| (r.x - 1..=r.x + r.w).any(|x| g.get(x, y) == Some(road)))
    };
    let mut houses: Vec<Rect> = vec![];
    let target = 2.max(round(f64::from(w * h) / 170.0)) as usize;
    let mut i = 0;
    while i < target * 60 && houses.len() < target {
        i += 1;
        let x = c.rng.int(1, w - 6);
        let y = c.rng.int(1, h - 6);
        let rw = c.rng.int(5, if w < 24 { 6 } else { 9 });
        let rh = c.rng.int(5, if h < 24 { 6 } else { 8 });
        let r = rc(x, y, rw, rh);
        if blocked(&c.g, r) || houses.iter().any(|&o| overlaps(r, o, 2)) {
            continue;
        }
        // nicht zu weit vom Weg entfernt
        let off = (f64::from(r.x) + f64::from(r.w) / 2.0 - f64::from(cx)).abs().min((f64::from(r.y) + f64::from(r.h) / 2.0 - f64::from(cy)).abs());
        if i - 1 < target * 40 && off > f64::from(9.max(r.w + 2)) {
            continue;
        }
        houses.push(r);
    }
    let kinds = ["Schmiede", "Laden", "Lager", "Wohnhaus", "Wohnhaus", "Wohnhaus", "Wohnhaus", "Schankraum"];
    for (i, &r) in houses.iter().enumerate() {
        let dx = f64::from(cx) - (f64::from(r.x) + f64::from(r.w) / 2.0);
        let dy = f64::from(cy) - (f64::from(r.y) + f64::from(r.h) / 2.0);
        let side = if dx.abs() / f64::from(r.w) < dy.abs() / f64::from(r.h) && dx.abs() < dy.abs() {
            if dy > 0.0 { 2 } else { 0 }
        } else if dx > 0.0 {
            1
        } else {
            3
        };
        let wall = c.rng.pick(walls);
        let inner_floor = if wall == 'T' { floor_ch } else { c.rng.pick(&[floor_ch, 'c']) };
        let (door, inner) = house(c, r, wall, inner_floor, side);
        // Weg von der Tür zum Platz
        let (mut px, mut py) = (door[0] + OUT[side].0, door[1] + OUT[side].1);
        for _ in 0..w + h {
            match c.g.get(px, py) {
                Some(ch) if ch != road && ch != square => {}
                _ => break,
            }
            c.g.set(px, py, road);
            let (tx, ty) = (cx - px, cy - py);
            let or1 = |v: i32| if v == 0 { 1 } else { v };
            let opts = if tx.abs() > ty.abs() { [(tx.signum(), 0), (0, or1(ty.signum()))] } else { [(0, ty.signum()), (or1(tx.signum()), 0)] };
            let step = opts.iter().find(|(a, b)| !houses.iter().any(|o| o.has(px + a, py + b)));
            let Some(&(a, b)) = step else { break };
            px += a;
            py += b;
        }
        let name = kinds[i % kinds.len()];
        c.room(r, name);
        furnish(c, inner, name);
    }
    // Teich und Felder
    let (mut n, mut tries) = (0, 0);
    while theme != "winter" && f64::from(n) < (f64::from(w * h) / 700.0).max(1.0) && tries < 200 {
        tries += 1;
        let x = c.rng.int(1, w - 8);
        let y = c.rng.int(1, h - 7);
        let rw = c.rng.int(4, 7);
        let rh = c.rng.int(3, 6);
        let r = rc(x, y, rw, rh);
        if blocked(&c.g, r) || houses.iter().any(|&o| overlaps(r, o, 1)) {
            continue;
        }
        houses.push(r);
        n += 1;
        c.g.rect(r.x, r.y, r.w, r.h, field);
        let crop = c.rng.pick(&["wheat", "wheat", "pumpkin"]);
        for y in r.y..r.y + r.h {
            for x in r.x..r.x + r.w {
                if (y - r.y) % 2 == 0 {
                    c.put_x(if theme == "desert" { "herb" } else { crop }, x, y, Extra { jitter: 0.15, ..Extra::default() });
                }
            }
        }
        c.room(r, "Feld");
    }
    for _ in 0..60 {
        let x = c.rng.int(4, 4.max(w - 5));
        let y = c.rng.int(4, 4.max(h - 5));
        let r = rc(x - 3, y - 3, 7, 7);
        if blocked(&c.g, r) || houses.iter().any(|&o| overlaps(r, o, 0)) {
            continue;
        }
        c.g.disc(x.into(), y.into(), 2.8, if theme == "winter" { 'i' } else { 'w' }, Some(noise), 2.4);
        break;
    }
    connect(
        &mut c.g,
        Connect {
            cost: &|ch, _, _| Some(if blocks(ch) { 30 } else { 3 }),
            carve: &|ch| if blocks(ch) { 'O' } else { road },
            fill: &|ch| if ch == 'w' || ch == 'i' { ch } else { walls[0] },
            min_size: 6,
        },
        None,
    );
    c.room(sq, "Dorfplatz");
    c.spawn = Point { x: f64::from(cx) + 0.5, y: f64::from((h - 1).min(sq.y + sq.h)) - 0.5 };
    if theme == "desert" {
        basin(c, cx, cy);
    } else {
        c.put("well", cx - 1, cy - 1);
    }
    c.put("wagon", sq.x, sq.y + 1);
    c.put("barrel", sq.x + sq.w - 1, sq.y + 1);
    c.put("barrel", sq.x + sq.w - 1, sq.y + 2);
    c.put("crate", sq.x + sq.w - 2, sq.y + 1);
    c.put("bench", sq.x + 1, sq.y + sq.h - 1);
    c.put("lamp", sq.x + sq.w - 1, sq.y + sq.h - 2);
    c.put("lamp", sq.x, sq.y);
    let outside = |ch: char| ch == base || ch == alt;
    let clear = |_: &Grid, x: i32, y: i32, ch: char| outside(ch) && !houses.iter().any(|o| x >= o.x - 1 && x <= o.x + o.w && y >= o.y - 1 && y <= o.y + o.h);
    let area = f64::from(w * h);
    c.sprinkle_x(&[tree], area / 55.0, clear, |rng| Extra { jitter: 0.4, size: Some(1.4 + rng.f() * 0.6), ..Extra::default() });
    let green: &[&str] = match theme {
        "desert" => &["cactus", "rock"],
        "winter" => &["rock", "log"],
        _ => &["bush", "flower", "bush"],
    };
    c.sprinkle_x(green, area / 90.0, clear, |_| Extra { jitter: 0.4, ..Extra::default() });
    c.sprinkle(&["barrel", "crate", "stump"], houses.len() as f64, |g, x, y, ch| outside(ch) && g.near(x, y, |c| c.is_some_and(blocks)));
    if theme == "winter" {
        c.sprinkle(&["snowman"], 2.0, clear);
    }
}

/* ================= Innenraum ================= */
struct Split {
    vert: bool,
    at: i32,
    from: i32,
    to: i32,
    double: bool,
}

struct Splitter<'a> {
    c: &'a mut Ctx,
    wall: char,
    max_size: f64,
    leaves: Vec<Rect>,
    splits: Vec<Split>,
}

impl Splitter<'_> {
    fn split(&mut self, r: Rect, depth: u32) {
        let (can_v, can_h) = (r.w >= 9, r.h >= 9);
        if depth > 4 || (!can_v && !can_h) || (f64::from(r.w * r.h) <= self.max_size && self.c.rng.chance(0.85)) {
            self.leaves.push(r);
            return;
        }
        let vert = can_v && (!can_h || f64::from(r.w) > f64::from(r.h) * 1.1 || (f64::from(r.w) * 1.1 >= f64::from(r.h) && self.c.rng.chance(0.5)));
        let size = if vert { r.w } else { r.h };
        let at = self.c.rng.int(4, size - 5);
        if vert {
            self.splits.push(Split { vert: true, at: r.x + at, from: r.y, to: r.y + r.h, double: false });
            self.c.g.rect(r.x + at, r.y, 1, r.h, self.wall);
            self.split(rc(r.x, r.y, at, r.h), depth + 1);
            self.split(rc(r.x + at + 1, r.y, r.w - at - 1, r.h), depth + 1);
        } else {
            self.splits.push(Split { vert: false, at: r.y + at, from: r.x, to: r.x + r.w, double: false });
            self.c.g.rect(r.x, r.y + at, r.w, 1, self.wall);
            self.split(rc(r.x, r.y, r.w, at), depth + 1);
            self.split(rc(r.x, r.y + at + 1, r.w, r.h - at - 1), depth + 1);
        }
    }
}

fn tavern(c: &mut Ctx, theme: &str) {
    let (w, h, noise) = (c.w, c.h, c.noise);
    let (wall, outer, floor_ch, ground, tint) = match theme {
        "tavern" => ('T', '#', 'h', 'g', "dusk"),
        "manor" => ('#', '#', 'h', 'g', "day"),
        _ => ('#', '#', 'H', 'C', "dusk"),
    };
    c.tint = tint;
    c.g.each(|g, x, y, _| g.set(x, y, if ground == 'g' && noise.i(x, y, 0.2) > 0.62 { 'G' } else { ground }));
    let m = if w.min(h) < 18 { 1 } else { 3 };
    let b = rc(m, m, w - 2 * m, h - 2 * m - i32::from(m > 1));
    c.g.rect(b.x, b.y, b.w, b.h, outer);
    c.g.rect(b.x + 1, b.y + 1, b.w - 2, b.h - 2, floor_ch);
    // Aufteilung: Haupthalle links/oben, Rest rekursiv
    let inner = rc(b.x + 1, b.y + 1, b.w - 2, b.h - 2);
    let max_size = clampf(f64::from(inner.w * inner.h) / 9.0, 24.0, 80.0);
    let mut sp = Splitter { c, wall, max_size, leaves: vec![], splits: vec![] };
    if inner.w >= 16 && inner.h >= 8 {
        let hall = rc(inner.x, inner.y, round(f64::from(inner.w) * 0.56), inner.h);
        let wx = hall.x + hall.w;
        sp.c.g.rect(wx, inner.y, 1, inner.h, wall);
        sp.splits.push(Split { vert: true, at: wx, from: inner.y, to: inner.y + inner.h, double: true });
        sp.leaves.push(hall);
        sp.split(rc(wx + 1, inner.y, inner.w - hall.w - 1, inner.h), 1);
    } else {
        sp.split(inner, 0);
    }
    let (leaves, splits) = (sp.leaves, sp.splits);
    // Türen: in jeder Trennwand dort, wo beide Seiten begehbar sind
    for s in &splits {
        let spots: Cells = (s.from..s.to)
            .map(|i| if s.vert { (s.at, i) } else { (i, s.at) })
            .filter(|&(x, y)| {
                if s.vert { walk(c.g.get(x - 1, y)) && walk(c.g.get(x + 1, y)) } else { walk(c.g.get(x, y - 1)) && walk(c.g.get(x, y + 1)) }
            })
            .collect();
        if spots.is_empty() {
            continue;
        }
        let n = if s.double && spots.len() > 8 { 2 } else { 1 };
        for k in 0..n {
            let part = &spots[spots.len() * k / n..spots.len() * (k + 1) / n];
            let len = part.len() as i32;
            let j = c.rng.int(1.min(len - 1), 0.max(len - 2));
            let (x, y) = part.get(j as usize).copied().unwrap_or(part[0]);
            let door = if c.rng.chance(0.7) { 'D' } else { 'O' };
            c.g.set(x, y, door);
        }
    }
    // Fenster
    let outer_win = |g: &mut Grid, x: i32, y: i32, ix: i32, iy: i32| {
        if g.get(x, y) == Some(outer) && walk(g.get(ix, iy)) {
            g.set(x, y, 'F');
        }
    };
    let mut x = b.x + 2;
    while x < b.x + b.w - 2 {
        outer_win(&mut c.g, x, b.y, x, b.y + 1);
        outer_win(&mut c.g, x, b.y + b.h - 1, x, b.y + b.h - 2);
        x += 3;
    }
    let mut y = b.y + 2;
    while y < b.y + b.h - 2 {
        outer_win(&mut c.g, b.x, y, b.x + 1, y);
        outer_win(&mut c.g, b.x + b.w - 1, y, b.x + b.w - 2, y);
        y += 3;
    }
    // Haupteingang an der größten Halle unten
    let mut by_size: Vec<usize> = (0..leaves.len()).collect();
    by_size.sort_by_key(|&i| -(leaves[i].w * leaves[i].h));
    let bottom = inner.y + inner.h;
    let main_i = by_size.iter().copied().find(|&i| leaves[i].y + leaves[i].h == bottom).unwrap_or(by_size[0]);
    let main = leaves[main_i];
    let (ex, ey) = (main.cx(), b.y + b.h - 1);
    let mut entry = [ex, ey];
    if main.y + main.h != bottom {
        entry = [b.x, main.cy()];
    }
    c.g.set(entry[0], entry[1], 'O');
    for (dx, dy) in N4 {
        if c.g.get(entry[0] + dx, entry[1] + dy) == Some('F') {
            c.g.set(entry[0] + dx, entry[1] + dy, outer);
        }
    }
    // Weg zum Eingang
    let front = entry[1] == ey;
    if front {
        for y in ey + 1..h {
            c.g.set(ex, y, 'p');
            c.g.set(ex - 1, y, 'p');
        }
    } else {
        for x in (0..entry[0]).rev() {
            c.g.set(x, entry[1], 'p');
            c.g.set(x, entry[1] - 1, 'p');
        }
    }

    let names: &[&str] = match theme {
        "tavern" => &["Schankraum", "Küche", "Vorratsraum", "Gästezimmer", "Gästezimmer", "Schreibstube", "Gästezimmer", "Gästezimmer", "Gästezimmer"],
        "manor" => &["Speisesaal", "Salon", "Bibliothek", "Küche", "Schlafgemach", "Studierzimmer", "Schlafgemach", "Vorratsraum", "Flur"],
        _ => &["Lesesaal", "Bibliothek", "Archiv", "Studierzimmer", "Alchemielabor", "Bibliothek", "Schreibstube", "Archiv"],
    };
    let order = std::iter::once(main_i).chain(by_size.iter().copied().filter(|&i| i != main_i));
    for (i, leaf) in order.enumerate() {
        let r = leaves[leaf];
        let name = names[i % names.len()];
        c.room(r, name);
        let (rw, rh) = (1.max(r.w - 2), 1.max(r.h - 2));
        // Teppiche als Mittelstück, nicht wandfüllend
        let rug = |g: &mut Grid, mw: i32, mh: i32, ch: char| {
            let (a, b) = (rw.min(mw), rh.min(mh));
            g.rect(r.x + ((r.w - a) >> 1), r.y + ((r.h - b) >> 1), a, b, ch);
        };
        match name {
            "Salon" => rug(&mut c.g, 5, 4, 'k'),
            "Schlafgemach" => rug(&mut c.g, 3, 4, 'K'),
            "Speisesaal" => rug(&mut c.g, 11, if r.h >= 11 { r.h - 4 } else { 5 }, 'k'),
            "Lesesaal" => rug(&mut c.g, 3, rh, 'K'),
            "Küche" | "Vorratsraum" | "Alchemielabor" => c.g.rect(r.x, r.y, r.w, r.h, 'c'),
            _ => {}
        }
        if name == "Schankraum" && r.w >= 7 && r.h >= 7 {
            // Theke mit Zapffässern
            let len = (r.w - 3).min(7);
            let ty = r.y + 2;
            c.g.rect(r.x + 1, ty, len, 1, 'H');
            for k in 0..len {
                if k % 2 == 1 {
                    let key = c.rng.pick(&["beer", "beer", "bread", "candles"]);
                    c.put(key, r.x + 1 + k, ty);
                }
                if k % 2 == 0 {
                    c.put("stool", r.x + 1 + k, ty + 1);
                }
                c.put(if k % 3 == 2 { "barrels" } else { "barrel" }, r.x + 1 + k, r.y);
            }
            furnish(c, rc(r.x, ty + 2, r.w, r.y + r.h - ty - 2), name);
        } else {
            furnish(c, r, name);
        }
    }
    connect(&mut c.g, Connect { cost: &|ch, _, _| Some(if blocks(ch) { 8 } else { 3 }), carve: &|ch| if blocks(ch) { 'O' } else { floor_ch }, fill: &|_| wall, min_size: 6 }, None);
    c.spawn = if front { Point { x: f64::from(ex) + 0.5, y: f64::from(ey) - 0.5 } } else { Point { x: f64::from(entry[0]) + 1.5, y: f64::from(entry[1]) + 0.5 } };
    if !walk(c.g.get(floor(c.spawn.x), floor(c.spawn.y))) {
        c.spawn = Point { x: f64::from(entry[0]) + 0.5, y: f64::from(entry[1]) + 0.5 };
    }
    let garden = |_: &Grid, x: i32, y: i32, ch: char| matches!(ch, 'g' | 'G' | 'C') && (x < b.x - 1 || y < b.y - 1 || x > b.x + b.w || y > b.y + b.h);
    let keys: &[&str] = if ground == 'g' { &["oak", "bush", "bush", "flower"] } else { &["barrel", "crate", "lamp"] };
    c.sprinkle_x(keys, f64::from(w * h) / 60.0, garden, |_| Extra { jitter: 0.3, ..Extra::default() });
    if m > 1 && front {
        c.put("lamp", ex - 3, ey + 1);
        c.put("lamp", ex + 2, ey + 1);
    }
}

/* ================= Stadtviertel ================= */
fn cuts(rng: &mut Rng, len: i32, street: i32) -> Vec<(i32, i32)> {
    let mut blocks = vec![];
    let mut p = rng.int(0, 2);
    while p < len {
        let mut size = rng.int(8, 13);
        if len - p - size < 7 {
            size = len - p;
        }
        if size >= 5 {
            blocks.push((p, size.min(len - p)));
        }
        p += size + street;
    }
    blocks
}

fn cut_block(rng: &mut Rng, r: Rect, d: u32, parts: &mut Vec<Rect>) {
    let (can_v, can_h) = (r.w >= 11, r.h >= 11);
    if d > 2 || (!can_v && !can_h) {
        parts.push(r);
        return;
    }
    let vert = can_v && (!can_h || r.w >= r.h);
    let at = rng.int(5, (if vert { r.w } else { r.h }) - 6);
    if vert {
        cut_block(rng, rc(r.x, r.y, at, r.h), d + 1, parts);
        cut_block(rng, rc(r.x + at + 1, r.y, r.w - at - 1, r.h), d + 1, parts);
    } else {
        cut_block(rng, rc(r.x, r.y, r.w, at), d + 1, parts);
        cut_block(rng, rc(r.x, r.y + at + 1, r.w, r.h - at - 1), d + 1, parts);
    }
}

fn city(c: &mut Ctx, theme: &str) {
    let (w, h) = (c.w, c.h);
    let (street, walkway, walls, floors, lamp, tint): (char, char, &[char], &[char], &str, &str) = match theme {
        "medieval" => ('C', 'p', &['B', 'T', '#', 'B'], &['h', 'h', 'c', 'H'], "lamp", "dusk"),
        "modern" => ('A', 'c', &['B', '#', 'B'], &['t', 'h', 'L'], "lamp", "day"),
        _ => ('A', 'M', &['X'], &['M', 'L', 'M'], "neonlamp", "neon"),
    };
    c.tint = tint;
    if theme == "cyber" {
        c.weather = "rain";
    }
    c.g.each(|g, x, y, _| g.set(x, y, street));
    let street_w = if w.min(h) >= 30 { 3 } else { 2 };
    let xs = cuts(&mut c.rng, w, street_w);
    let ys = cuts(&mut c.rng, h, street_w);
    let plaza = (c.rng.int(0, xs.len() as i32 - 1) as usize, c.rng.int(0, ys.len() as i32 - 1) as usize);
    let names: &[&str] = match theme {
        "medieval" => &["Wohnhaus", "Laden", "Schmiede", "Schankraum", "Lager", "Wohnhaus"],
        "modern" => &["Büro", "Laden", "Wohnung", "Café", "Lager", "Wohnung"],
        _ => &["Nudelbar", "Werkstatt", "Wohnkapsel", "Serverraum", "Club", "Lager"],
    };
    let mut lots: Vec<(Rect, Rect)> = vec![];
    for (i, &(bx, bw)) in xs.iter().enumerate() {
        for (j, &(by, bh)) in ys.iter().enumerate() {
            c.g.rect(bx, by, bw, bh, walkway);
            if (i, j) == plaza {
                c.g.rect(bx + 1, by + 1, bw - 2, bh - 2, match theme {
                    "cyber" => 'N',
                    "modern" => 'g',
                    _ => 'c',
                });
                if theme == "modern" {
                    c.g.rect(bx + (bw >> 1), by + 1, 1, bh - 2, walkway);
                    c.g.rect(bx + 1, by + (bh >> 1), bw - 2, 1, walkway);
                }
                c.room(rc(bx, by, bw, bh), if theme == "modern" { "Park" } else { "Marktplatz" });
                c.spawn = Point { x: f64::from(bx) + 1.5, y: f64::from(by) + 1.5 };
                let (mx, my) = (bx + (bw >> 1), by + (bh >> 1));
                if theme == "cyber" {
                    c.put_x("reactor", mx - 1, my - 1, Extra { color: Some("#f070d8"), ..Extra::default() });
                } else {
                    basin(c, mx, my);
                }
                for (x, y) in [(bx + 1, by + 1), (bx + bw - 2, by + 1), (bx + 1, by + bh - 2), (bx + bw - 2, by + bh - 2)] {
                    c.put(if theme == "modern" { "oak" } else { lamp }, x, y);
                }
                if theme == "medieval" {
                    let mut x = bx + 2;
                    while x < bx + bw - 2 {
                        let k = c.rng.pick(&["longtable", "crate", "wagon"]);
                        c.put(k, x, by + 1);
                        let k = c.rng.pick(&["barrel", "crate", "bread"]);
                        c.put(k, x, by + bh - 2);
                        x += 2;
                    }
                } else {
                    c.sprinkle(&["bench"], 4.0, |_, x, y, _| x > bx && x < bx + bw - 1 && y > by && y < by + bh - 1);
                }
                continue;
            }
            // Block in Häuser teilen (mit schmalen Gassen)
            let mut parts = vec![];
            let inner = rc(bx + i32::from(bw > 6), by + i32::from(bh > 6), if bw > 6 { bw - 2 } else { bw }, if bh > 6 { bh - 2 } else { bh });
            cut_block(&mut c.rng, inner, 0, &mut parts);
            lots.extend(parts.into_iter().filter(|r| r.w >= 4 && r.h >= 4).map(|r| (r, rc(bx, by, bw, bh))));
        }
    }
    for (n, &(r, block)) in lots.iter().enumerate() {
        let space = [r.y - block.y, block.x + block.w - (r.x + r.w), block.y + block.h - (r.y + r.h), r.x - block.x];
        let min = space.iter().copied().min().unwrap_or(0);
        let sides: Vec<usize> = (0..4).filter(|&s| space[s] == min).collect();
        let side = c.rng.pick(&sides);
        let wall = c.rng.pick(walls);
        let floor_ch = c.rng.pick(floors);
        let (_, inner) = house(c, r, wall, floor_ch, side);
        let name = names[n % names.len()];
        c.room(r, name);
        if theme == "medieval" {
            furnish(c, inner, name);
        } else {
            let s = c.slots(inner);
            let set: &[(&str, i32)] = match name {
                "Büro" => &[("desk", 3), ("chair", 2), ("console", 2), ("herb", 1)],
                "Laden" => &[("shelf", 4), ("crate", 2), ("longtable", 1)],
                "Wohnung" => &[("bed", 1), ("sofa", 1), ("table", 1), ("herb", 1), ("stove", 1)],
                "Café" => &[("table", 3), ("chair", 4), ("stove", 1)],
                "Lager" => &[("cargo", 4), ("crate", 3), ("barrel", 2)],
                "Nudelbar" => &[("stool", 4), ("longtable", 3), ("stove", 2), ("pot", 1)],
                "Werkstatt" => &[("anvil", 1), ("pipes", 3), ("cargo", 2), ("console", 1)],
                "Wohnkapsel" => &[("bunk", 3), ("console", 1), ("crate", 1)],
                "Serverraum" => &[("server", 8), ("console", 2)],
                "Club" => &[("sofa", 3), ("table", 3), ("reactor", 1)],
                _ => &[],
            };
            for &(key, count) in set {
                if key == "table" || key == "longtable" {
                    let all: Cells = s.mid.iter().chain(&s.wall).copied().collect();
                    c.along(&all, key, count.into());
                } else {
                    c.along(&s.wall, key, count.into());
                }
            }
        }
    }
    if c.rooms.is_empty() {
        house(c, rc(2, 2, w - 4, h - 4), walls[0], floors[0], 2);
    }
    connect(&mut c.g, Connect { cost: &|ch, _, _| Some(if blocks(ch) { 20 } else { 3 }), carve: &|ch| if blocks(ch) { 'O' } else { walkway }, fill: &|_| walls[0], min_size: 6 }, None);
    let area = f64::from(w * h);
    c.sprinkle(&[lamp], area / 110.0, |g, x, y, ch| ch == walkway && g.near(x, y, |c| c == Some(street)));
    let by_wall = |g: &Grid, x: i32, y: i32, ch: char| ch == walkway && g.near(x, y, |c| c.is_some_and(blocks));
    if theme == "medieval" {
        c.sprinkle(&["barrel", "crate", "wagon", "trash", "barrel"], area / 90.0, by_wall);
    } else {
        let junk: &[&str] = if theme == "cyber" { &["cargo", "trash", "trash", "fuel"] } else { &["trash", "bench", "herb"] };
        c.sprinkle(junk, area / 100.0, by_wall);
        c.sprinkle_x(
            &["car", "car", "taxi", "truck"],
            area / 220.0,
            |g, x, y, ch| ch == street && g.get(x + 1, y + 1) == Some(street) && g.get(x, y - 1) == Some(walkway),
            |rng| Extra { flip: rng.chance(0.5), ..Extra::default() },
        );
    }
    if theme == "cyber" {
        let noise = c.noise;
        c.g.each(|g, x, y, ch| {
            if ch == 'A' && noise.i(x, y, 0.22) > 0.66 {
                g.set(x, y, 'N');
            }
        });
    }
    if !walk(c.g.get(floor(c.spawn.x), floor(c.spawn.y))) {
        if let Some((x, y)) = c.g.cells().find(|&(x, y)| c.g.get(x, y) == Some(street)) {
            c.spawn = Point { x: f64::from(x) + 0.5, y: f64::from(y) + 0.5 };
        }
    }
}

/* ================= Insel & Küste ================= */
fn island(c: &mut Ctx, theme: &str) {
    let (w, h, noise) = (c.w, c.h, c.noise);
    let (arctic, coast, volcano) = (theme == "arctic", theme == "coast", theme == "volcano");
    if arctic {
        c.weather = "snow";
    }
    if volcano {
        c.weather = "embers";
    }
    let side = c.rng.int(0, 3) as usize;
    let (fw, fh) = (f64::from(w), f64::from(h));
    let height = |x: i32, y: i32| {
        let n = (noise.i(x, y, 0.09) - 0.5) * 0.75 + (noise.i(x + 91, y + 13, 0.2) - 0.5) * 0.3;
        let (x, y) = (f64::from(x), f64::from(y));
        if coast {
            let t = [y / fh, 1.0 - x / fw, 1.0 - y / fh, x / fw][side];
            return t * 1.25 - 0.22 + n * 0.8;
        }
        let d = hypot((x + 0.5 - fw / 2.0) / (fw / 2.0), (y + 0.5 - fh / 2.0) / (fh / 2.0));
        0.92 - d * d * 0.95 + n * if arctic { 1.1 } else { 0.95 }
    };
    c.g.each(|g, x, y, _| {
        let e = height(x, y);
        let m = noise.i(x + 40, y + 160, 0.16);
        let mut ch = if e < 0.06 { 'W' } else if e < 0.22 { 'w' } else { 'g' };
        if arctic {
            if e >= 0.22 {
                ch = if m > 0.67 && e > 0.45 { 'R' } else { 'n' };
            } else if e > -0.1 && m > 0.6 {
                ch = 'i';
            }
        } else if volcano {
            if e >= 0.22 {
                ch = if e < 0.34 {
                    's'
                } else if e < 0.55 {
                    if m > 0.55 { 'b' } else { 'g' }
                } else if e < 0.68 {
                    'a'
                } else if e < 0.8 {
                    if m > 0.45 { 'R' } else { 'r' }
                } else if e < 0.86 {
                    'R'
                } else {
                    'l'
                };
            }
        } else if e >= 0.22 {
            ch = if e < 0.36 {
                's'
            } else if m > 0.6 && e > 0.45 {
                'b'
            } else if e > 0.9 && m < 0.4 {
                'R'
            } else if noise.i(x + 7, y + 7, 0.2) > 0.6 {
                'G'
            } else {
                'g'
            };
        }
        g.set(x, y, ch);
    });
    let (mx, my) = (fw / 2.0, fh / 2.0);
    if volcano {
        let r = clampf(f64::from(w.min(h)) * 0.11, 1.6, 6.0);
        c.g.disc(mx, my, r + 2.6, 'a', Some(noise), 3.0);
        c.g.disc(mx, my, r + 1.2, 'R', Some(noise), 2.0);
        c.g.disc(mx, my, r, 'l', Some(noise), 2.5);
    }
    connect(
        &mut c.g,
        Connect {
            cost: &|ch, _, _| {
                Some(match ch {
                    'W' => 3,
                    'b' => 5,
                    'l' => 14,
                    _ => 8,
                })
            },
            carve: &|ch| match ch {
                'W' => if arctic { 'i' } else { 'w' },
                'R' | 'l' => 'r',
                _ => if arctic { 'n' } else { 'g' },
            },
            fill: &|ch| match ch {
                'w' | 'i' | 's' => 'W',
                'R' => 'R',
                _ => 'b',
            },
            min_size: 14,
        },
        None,
    );
    // Strandpunkt suchen
    let mut beach: Cells = c
        .g
        .cells()
        .filter(|&(x, y)| {
            let ch = c.g.get(x, y);
            (ch == Some('s') || (arctic && ch == Some('n'))) && c.g.near(x, y, |c| c == Some('w'))
        })
        .collect();
    if beach.is_empty() {
        beach = c.g.cells().filter(|&(x, y)| walk(c.g.get(x, y))).collect();
    }
    if beach.is_empty() {
        c.g.disc(mx, my, 4.0, if arctic { 'n' } else { 's' }, None, 0.0);
        beach.push((w >> 1, h >> 1));
    }
    c.rng.shuffle(&mut beach);
    let mut land = beach[0];
    // außerhalb der Karte zählt als Wasser (wie `''` in der Web-Version)
    let water = |ch: Option<char>, set: &str| ch.is_none_or(|c| set.contains(c));
    if coast {
        // Steg mit Booten
        let dir = [(0, -1), (1, 0), (0, 1), (-1, 0)][side];
        let mut best: Option<(i32, i32, i32)> = None;
        for &(x, y) in beach.iter().take(80) {
            let mut k = 1;
            while k < 12 && water(c.g.get(x + dir.0 * k, y + dir.1 * k), "wW") {
                k += 1;
            }
            if best.is_none_or(|b| k > b.2) {
                best = Some((x, y, k));
            }
        }
        if let Some((x, y, len)) = best {
            land = (x, y);
            for k in -1..len.min(8) {
                for o in 0..2 {
                    c.g.set(x + dir.0 * k + if dir.1 != 0 { o } else { 0 }, y + dir.1 * k + if dir.0 != 0 { o } else { 0 }, 'h');
                }
            }
            let tip = len.min(8) - 2;
            let (px, py) = (x + dir.0 * tip, y + dir.1 * tip);
            c.put_x("boat", px + if dir.1 != 0 { 2 } else { 0 }, py + if dir.0 != 0 { 2 } else { 0 }, Extra { any: true, ..Extra::default() });
            c.put("barrel", x + dir.0 * 2, y + dir.1 * 2);
            c.put("crate", x + dir.0 * 3 + i32::from(dir.1 != 0), y + dir.1 * 3 + i32::from(dir.0 != 0));
            c.put("lamp", x, y);
            // Hütten am Hafen
            let mut huts: Vec<Rect> = vec![];
            let wanted = (fw * fh / 450.0).max(2.0);
            let mut i = 0;
            while i < 400 && (huts.len() as f64) < wanted {
                i += 1;
                let rx = c.rng.int(1, w - 8);
                let ry = c.rng.int(1, h - 8);
                let rw = c.rng.int(5, 7);
                let rh = c.rng.int(5, 6);
                let r = rc(rx, ry, rw, rh);
                if huts.iter().any(|&o| overlaps(r, o, 2)) {
                    continue;
                }
                let ok = (r.y - 1..=r.y + r.h).all(|j| (r.x - 1..=r.x + r.w).all(|k| c.g.get(k, j).is_some_and(|c| "sgGbR".contains(c))));
                if !ok || hypot(f64::from(r.x - x), f64::from(r.y - y)) > (fw / 2.0).max(16.0) {
                    continue;
                }
                huts.push(r);
                c.g.rect(r.x - 1, r.y - 1, r.w + 2, r.h + 2, 'p');
                let (_, inner) = house(c, r, 'T', 'h', (side + 2) % 4);
                let name = ["Schankraum", "Wohnhaus", "Lager", "Laden"][huts.len() % 4];
                c.room(r, name);
                furnish(c, inner, name);
            }
        }
    } else if !arctic {
        let wreck = beach.iter().copied().find(|&(x, y)| water(c.g.get(x, y + 1), "w") && x > 2 && y < h - 4);
        if let Some((x, y)) = wreck {
            let rot = c.rng.int(-25, 25).into();
            c.put_x("wreck", x - 1, y + 1, Extra { any: true, rot, ..Extra::default() });
        }
    }
    connect(
        &mut c.g,
        Connect {
            cost: &|ch, _, _| Some(if blocks(ch) { 6 } else { 3 }),
            carve: &|ch| {
                if ch == 'W' {
                    'w'
                } else if blocks(ch) && "TBF#".contains(ch) {
                    'O'
                } else if arctic {
                    'n'
                } else if ch == 'R' || ch == 'l' {
                    'r'
                } else {
                    'g'
                }
            },
            fill: &|ch| if ch == 'w' || ch == 'i' { 'W' } else { 'b' },
            min_size: 8,
        },
        None,
    );
    if !walk(c.g.get(land.0, land.1)) {
        land = beach.iter().copied().find(|&(x, y)| walk(c.g.get(x, y))).unwrap_or(land);
    }
    if !walk(c.g.get(land.0, land.1)) {
        land = c.g.cells().find(|&(x, y)| walk(c.g.get(x, y))).unwrap_or(land);
    }
    c.spawn = Point { x: f64::from(land.0) + 0.5, y: f64::from(land.1) + 0.5 };
    c.room(rc(clampi(land.0 - 3, 0, w - 6), clampi(land.1 - 3, 0, h - 6), 6, 6), "Landeplatz");
    let inland = |_: &Grid, _: i32, _: i32, ch: char| matches!(ch, 'g' | 'G' | 'n');
    let sand = |_: &Grid, _: i32, _: i32, ch: char| ch == 's';
    let jitter = |j: f64| move |_: &mut Rng| Extra { jitter: j, ..Extra::default() };
    let area = f64::from(w * h);
    if arctic {
        c.sprinkle_x(&["pine"], area / 120.0, inland, jitter(0.4));
        c.sprinkle(&["rock", "rock", "bones"], area / 100.0, inland);
        c.sprinkle(&["igloo"], 2.0, |g, x, y, ch| ch == 'n' && g.get(x + 1, y + 1) == Some('n'));
    } else {
        let trees: &[&str] = if coast { &["oak", "oak", "pine"] } else { &["palm", "palm", "oak"] };
        c.sprinkle_x(trees, area / if coast { 70.0 } else { 55.0 }, inland, |rng| Extra { jitter: 0.5, size: Some(1.5 + rng.f() * 0.7), ..Extra::default() });
        c.sprinkle_x(&["palm"], if coast { 0.0 } else { area / 130.0 }, sand, jitter(0.4));
        c.sprinkle_x(&["shell", "shell", "crab", "rock"], area / 90.0, sand, jitter(0.6));
        c.sprinkle_x(&["rock", "bush"], area / 110.0, inland, jitter(0.4));
        if !coast {
            c.sprinkle(&["treasure"], 1.0, inland);
            c.sprinkle(&["campfire"], 1.0, sand);
        }
        if volcano {
            c.sprinkle(&["rock", "skull", "bones"], area / 150.0, |_, _, _, ch| ch == 'a' || ch == 'r');
        }
    }
}

/* ================= Raumschiff ================= */
fn deck_room(c: &mut Ctx, r: Rect, name: &str, theme: &str) {
    let s = c.slots(r);
    let (cx, cy) = (r.cx(), r.cy());
    let floor_with = |g: &mut Grid, ch: char| {
        for y in r.y..r.y + r.h {
            for x in r.x..r.x + r.w {
                if walk(g.get(x, y)) {
                    g.set(x, y, ch);
                }
            }
        }
    };
    let k = (f64::from(r.w * r.h) / 40.0).max(1.0);
    macro_rules! a {
        ($key:expr, $n:expr) => {
            c.along(&s.wall, $key, f64::from($n) * k)
        };
    }
    let alien = theme == "alien";
    match name {
        "Brücke" => {
            floor_with(&mut c.g, if alien { 'M' } else { 'N' });
            if !c.put("radar", cx, cy - 1) {
                c.put("radar", cx, cy);
            }
            a!("console", 6);
            c.put("chair", cx, cy + 1);
            c.along(&s.mid, "chair", 2.0 * k);
        }
        "Maschinenraum" => {
            if !c.put("reactor", cx - 1, cy - 1) {
                c.put("reactor", cx, cy);
            }
            a!("pipes", 4);
            a!("fuel", 3);
            a!("console", 2);
        }
        "Frachtraum" => {
            let mut y = r.y;
            while y < r.y + r.h {
                let mut x = r.x;
                while x < r.x + r.w {
                    if c.rng.chance(0.45) {
                        let key = c.rng.pick(&["cargo", "cargo", "crate", "barrel"]);
                        c.put(key, x, y);
                    }
                    x += 2;
                }
                y += 2;
            }
        }
        "Quartiere" => {
            floor_with(&mut c.g, 'h');
            a!("bunk", 3);
            a!("chest", 2);
            a!("herb", 1);
        }
        "Messe" => {
            c.put("longtable", cx - 1, cy);
            c.put("longtable", cx, cy);
            c.put("chair", cx - 1, cy - 1);
            c.put("chair", cx, cy - 1);
            c.put("chair", cx - 1, cy + 1);
            c.put("chair", cx, cy + 1);
            a!("stove", 2);
            a!("crate", 1);
        }
        "Krankenstation" => {
            floor_with(&mut c.g, 'L');
            a!("bed", 3);
            a!("microscope", 1);
            a!("console", 1);
        }
        "Labor" => {
            floor_with(&mut c.g, 'L');
            c.put("longtable", cx, cy);
            a!("microscope", 2);
            a!("console", 3);
            a!("biohazard", 1);
            a!("alembic", 1);
        }
        "Serverraum" => {
            floor_with(&mut c.g, if theme == "lab" { 'N' } else { 'M' });
            let mut y = r.y + 1;
            while y < r.y + r.h - 1 {
                for x in r.x + 1..r.x + r.w - 1 {
                    c.put("server", x, y);
                }
                y += 2;
            }
            a!("console", 1);
        }
        "Kryokammer" => {
            floor_with(&mut c.g, 'L');
            a!("cryo", 6);
            a!("console", 1);
        }
        "Quarantäne" => {
            floor_with(&mut c.g, 'L');
            if r.w >= 4 && r.h >= 4 {
                c.g.rect(cx - 1, cy - 1, 2, 2, 'Y');
            }
            a!("biohazard", 3);
            a!("cryo", 1);
        }
        "Kommunikation" => {
            a!("radar", 1);
            a!("console", 4);
            a!("server", 2);
        }
        "Probenlager" => {
            a!("cryo", 2);
            a!("cargo", 3);
            a!("biohazard", 1);
        }
        "Brutkammer" => {
            a!("egg", 7);
            a!("pod", 2);
            c.along(&s.mid, "egg", 4.0);
        }
        "Nährbecken" => {
            if r.w >= 4 && r.h >= 4 {
                c.g.rect(r.x + 1, r.y + 1, r.w - 2, r.h - 2, 'Y');
            }
            a!("pod", 3);
        }
        "Kokonlager" => {
            a!("pod", 6);
            a!("web", 2);
            a!("bones", 2);
        }
        "Seziersaal" => {
            c.put_x("longtable", cx, cy, Extra { color: Some("#c8ccd4"), ..Extra::default() });
            a!("bones", 2);
            a!("cryo", 1);
            a!("alembic", 2);
        }
        "Steuerorgan" => {
            c.put_x("reactor", cx - 1, cy - 1, Extra { color: Some("#d27cf0"), ..Extra::default() });
            a!("pod", 3);
        }
        "Werkstatt" => {
            a!("anvil", 1);
            a!("pipes", 3);
            a!("crate", 2);
            c.put("longtable", cx, cy);
        }
        _ => {
            a!("crate", 4);
            a!("barrel", 2);
            a!("cargo", 2);
        }
    }
}

fn spaceship(c: &mut Ctx, theme: &str) {
    let (w, h, noise) = (c.w, c.h, c.noise);
    let alien = theme == "alien";
    c.tint = if alien { "toxic" } else { "day" };
    c.g.each(|g, x, y, _| g.set(x, y, 'V'));
    let (floor_ch, wall) = ('M', 'X');
    let mut rooms: Vec<(Rect, String)> = vec![];
    let mut names: Vec<&str> = DATA.ships.get(theme).map(|l| l.iter().map(String::as_str).collect()).unwrap_or_default();
    c.rng.shuffle(&mut names);
    let mut ni = 0;
    let mut next_name = || {
        ni += 1;
        names.get((ni - 1) % names.len().max(1)).copied().unwrap_or("Lager").to_string()
    };
    let mut windows: Cells = vec![];
    if theme == "station" {
        let (cx, cy) = (w >> 1, h >> 1);
        let big_r = clampi(floor(f64::from(w.min(h)) * 0.17), 2, 8);
        c.g.disc(cx.into(), cy.into(), f64::from(big_r) + 0.3, floor_ch, None, 0.0);
        let mut rects = vec![];
        for (dx, dy) in N4 {
            let reach = if dx != 0 { (w >> 1) - 2 } else { (h >> 1) - 2 };
            let len = clampi(floor(f64::from(reach - big_r) * 0.7), 3, 14);
            let wide = clampi(floor(f64::from(if dx != 0 { h } else { w }) * 0.36), 3, 15);
            let start = reach - len + 1;
            for k in big_r - 1..=start {
                let (x, y) = (cx + dx * k, cy + dy * k);
                c.g.set(x, y, floor_ch);
                c.g.set(x + dy.abs(), y + dx.abs(), floor_ch);
            }
            let (a, b) = (start, start + len - 1);
            rects.push(if dx != 0 {
                rc(if dx > 0 { cx + a } else { cx - b }, cy - (wide >> 1), len, wide)
            } else {
                rc(cx - (wide >> 1), if dy > 0 { cy + a } else { cy - b }, wide, len)
            });
        }
        // Ringkorridor
        let ring = round(f64::from(big_r + (w.min(h) >> 1) - 3) / 2.0);
        if ring > big_r + 2 && w.min(h) >= 30 {
            let pts = [(cx, cy - ring), (cx + ring, cy), (cx, cy + ring), (cx - ring, cy)];
            for (ax, ay) in pts {
                let steps = ring * 4;
                let a0 = libm::atan2(f64::from(ay - cy), f64::from(ax - cx));
                for s in 0..=steps {
                    let an = a0 + (f64::from(s) / f64::from(steps)) * (std::f64::consts::PI / 2.0);
                    c.g.disc(f64::from(cx) + libm::cos(an) * f64::from(ring), f64::from(cy) + libm::sin(an) * f64::from(ring), 0.8, floor_ch, None, 0.0);
                }
            }
        }
        for (i, r) in rects.into_iter().enumerate() {
            let x = clampi(r.x, 1, w - 4);
            let y = clampi(r.y, 1, h - 4);
            let rr = rc(x, y, r.w.min(w - 1 - x), r.h.min(h - 1 - y));
            c.g.rect(rr.x - 1, rr.y - 1, rr.w + 2, rr.h + 2, wall);
            c.g.rect(rr.x, rr.y, rr.w, rr.h, floor_ch);
            // Schleuse zum Korridor
            let (dx, dy) = N4[i];
            let bx = if dx != 0 { if dx > 0 { rr.x - 1 } else { rr.x + rr.w } } else { cx };
            let by = if dy != 0 { if dy > 0 { rr.y - 1 } else { rr.y + rr.h } } else { cy };
            c.g.set(bx, by, 'D');
            c.g.set(bx + dy.abs(), by + dx.abs(), 'D');
            let name = match i {
                0 => "Brücke".to_string(),
                2 => "Maschinenraum".to_string(),
                _ => next_name(),
            };
            rooms.push((rr, name));
        }
        rooms.push((rc(cx - big_r + 1, cy - big_r + 1, big_r * 2 - 1, big_r * 2 - 1), "Zentrale".into()));
        c.g.set(cx, cy, 'S');
        c.spawn = Point { x: f64::from(cx) + 1.5, y: f64::from(cy) + 0.5 };
    } else {
        let horiz = w >= h;
        let (len, breadth) = if horiz { (w, h) } else { (h, w) };
        // a=0 ist der Bug
        let at = move |a: i32, b: i32| if horiz { (len - 1 - a, b) } else { (b, a) };
        let set = |g: &mut Grid, a: i32, b: i32, ch: char| {
            let (x, y) = at(a, b);
            g.set(x, y, ch);
        };
        let get = |g: &Grid, a: i32, b: i32| {
            let (x, y) = at(a, b);
            g.get(x, y)
        };
        let mid = f64::from(breadth - 1) / 2.0;
        let max_half = (breadth / 2 - 1).min(16);
        let (a0, a1) = (1, len - 2);
        let freighter = theme == "freighter";
        let half = move |a: i32| {
            let t = f64::from(a - a0) / f64::from(a1 - a0);
            let mut k = if t < 0.3 { 0.36 + (t / 0.3) * 0.56 } else if t < 0.78 { 0.92 } else { 0.92 - (t - 0.78) * 0.5 };
            if freighter && t > 0.36 && t < 0.7 {
                k = 1.0;
            }
            if alien {
                k *= 0.8 + noise.i(a, 3, 0.22) * 0.45;
            }
            f64::from(max_half).min((k * f64::from(max_half)).max(2.0))
        };
        for a in a0..=a1 {
            for b in 0..breadth {
                if (f64::from(b) - mid).abs() <= half(a) + 0.01 && b > 0 && b < breadth - 1 {
                    set(&mut c.g, a, b, floor_ch);
                }
            }
        }
        // Aufteilung in Abschnitte
        let c_lo = floor(mid);
        let corr = [c_lo, if ceil(mid) == c_lo { c_lo + 1 } else { ceil(mid) }];
        let bridge_len = clampi(floor(f64::from(len) * 0.17), 3, 9);
        let eng_len = bridge_len;
        let mut bounds = vec![a0, a0 + bridge_len];
        let mut p = a0 + bridge_len + 1;
        let end = a1 - eng_len - 1;
        while end - p > 9 {
            let step = c.rng.int(5, 7);
            p += step;
            bounds.push(p);
            p += 1;
        }
        bounds.push(end + 1);
        for &a in &bounds[1..] {
            for b in 0..breadth {
                if get(&c.g, a, b) == Some(floor_ch) {
                    set(&mut c.g, a, b, wall);
                }
            }
        }
        let sections: Cells = (1..bounds.len() - 1).map(|i| (bounds[i] + 1, bounds[i + 1] - 1)).collect();
        let has_sides = max_half >= 5;
        if has_sides {
            for &(from, to) in &sections {
                for a in from..=to {
                    for b in [corr[0] - 1, corr[1] + 1] {
                        if get(&c.g, a, b) == Some(floor_ch) {
                            set(&mut c.g, a, b, wall);
                        }
                    }
                }
            }
        }
        // Hülle
        let hull: Cells = c
            .g
            .cells()
            .filter(|&(x, y)| {
                c.g.get(x, y) == Some(floor_ch) && (x == 0 || y == 0 || x == w - 1 || y == h - 1 || N8.iter().any(|(dx, dy)| c.g.get(x + dx, y + dy) == Some('V')))
            })
            .collect();
        for (x, y) in hull {
            c.g.set(x, y, wall);
        }
        let to_rect = |from: i32, to: i32, b_from: i32, b_to: i32| {
            if horiz { rc(len - 1 - to, b_from, to - from + 1, b_to - b_from + 1) } else { rc(b_from, from, b_to - b_from + 1, to - from + 1) }
        };
        let extent = |g: &Grid, from: i32, to: i32, sgn: i32| {
            let mut best = 0;
            for a in from..=to {
                for k in 0..breadth {
                    let b = if sgn < 0 { corr[0] - k } else { corr[1] + k };
                    let ch = get(g, a, b);
                    if ch == Some(floor_ch) || (b != corr[0] && b != corr[1] && ch == Some(wall) && get(g, a, b + sgn) == Some(floor_ch)) {
                        best = best.max(k);
                    }
                }
            }
            best
        };
        // Schleusen in den Querwänden
        for &a in &bounds[1..] {
            for b in corr {
                if walk(get(&c.g, a - 1, b)) && walk(get(&c.g, a + 1, b)) {
                    set(&mut c.g, a, b, 'D');
                }
            }
        }
        for &(from, to) in &sections {
            for sgn in [-1, 1] {
                let k = extent(&c.g, from, to, sgn);
                if !has_sides || k < 3 {
                    continue;
                }
                let b0 = if sgn < 0 { corr[0] - k } else { corr[1] + 2 };
                let b1 = if sgn < 0 { corr[0] - 2 } else { corr[1] + k };
                let bw = if sgn < 0 { corr[0] - 1 } else { corr[1] + 1 };
                let am = from + ((to - from) >> 1);
                let spot = [am, am + 1, am - 1, from, to].into_iter().find(|&a| walk(get(&c.g, a, bw - sgn)) && walk(get(&c.g, a, bw + sgn)));
                let Some(spot) = spot else { continue };
                set(&mut c.g, spot, bw, 'D');
                rooms.push((to_rect(from, to, b0, b1), next_name()));
            }
        }
        let front = half(a0 + bridge_len - 1);
        rooms.insert(0, (to_rect(a0 + 1, a0 + bridge_len - 1, floor(mid - front) + 1, ceil(mid + front) - 1), "Brücke".into()));
        let back = half(a1 - 1);
        rooms.push((to_rect(end + 2, a1 - 1, floor(mid - back) + 1, ceil(mid + back) - 1), "Maschinenraum".into()));
        // Bugfenster und Seitenfenster
        for a in a0..=a1 - eng_len {
            for b in 0..breadth {
                if get(&c.g, a, b) == Some(wall) && (a < a0 + bridge_len - 1 || a % 4 == 2) {
                    let (x, y) = at(a, b);
                    if c.g.near(x, y, |c| c == Some('V')) && N4.iter().any(|(da, db)| walk(get(&c.g, a + da, b + db))) {
                        windows.push((x, y));
                    }
                }
            }
        }
        // Triebwerke am Heck
        let eh = 1.max(floor(half(a1) * 0.6));
        for off in [-eh, eh] {
            for b in -1..=1 {
                set(&mut c.g, a1 + 1, round(mid + f64::from(off) + f64::from(b) * 0.9), wall);
            }
        }
        for off in [-eh, eh] {
            let b = round(mid + f64::from(off));
            let (tx, ty) = if horiz { (0, b) } else { (b, h - 1) };
            c.put_x("thruster", tx, ty, Extra { any: true, size: Some(1.0), rot: if horiz { 45.0 } else { -45.0 }, ..Extra::default() });
        }
        let (x, y) = at(a0 + bridge_len + 2, corr[0]);
        c.spawn = Point { x: f64::from(x) + 0.5, y: f64::from(y) + 0.5 };
    }
    for (x, y) in windows {
        c.g.set(x, y, 'F');
    }
    wall_around(&mut c.g, wall, 'V');
    connect(
        &mut c.g,
        Connect {
            cost: &|ch, _, _| {
                Some(if ch == wall || ch == 'F' { 8 } else if ch == 'V' { 14 } else { 6 })
            },
            carve: &|ch| if ch == wall || ch == 'F' { 'D' } else { floor_ch },
            fill: &|_| wall,
            min_size: 6,
        },
        Some(&|g| wall_around(g, wall, 'V')),
    );
    if !walk(c.g.get(floor(c.spawn.x), floor(c.spawn.y))) {
        if let Some((x, y)) = c.g.cells().find(|&(x, y)| walk(c.g.get(x, y))) {
            c.spawn = Point { x: f64::from(x) + 0.5, y: f64::from(y) + 0.5 };
        }
    }
    if alien {
        c.g.each(|g, x, y, ch| {
            if ch == floor_ch && noise.i(x, y, 0.25) > 0.65 {
                g.set(x, y, 'Y');
            }
        });
    }
    for (r, name) in rooms {
        c.room(r, &name);
        if name == "Zentrale" {
            let s = c.slots(r);
            c.along(&s.wall, "console", 6.0);
            let s = c.slots(r);
            c.along(&s.mid, "chair", 3.0);
            continue;
        }
        deck_room(c, r, &name, theme);
    }
    if alien {
        c.sprinkle(&["egg", "pod", "web", "bones"], f64::from(w * h) / 80.0, |g, x, y, _| g.near(x, y, |c| c == Some(wall)));
    }
}

/// Erzeugt eine Karte. Unbekannte Art/Stil fällt auf den ersten zurück.
pub fn generate_map(o: &Options) -> GeneratedMap {
    let gen = generators().iter().find(|g| g.id == o.kind).unwrap_or(&generators()[0]);
    let theme = gen.themes.iter().find(|t| t.id == o.theme).unwrap_or(&gen.themes[0]).id.as_str();
    let dim = |v: usize, d: usize| if v == 0 { d } else { v.clamp(12, 80) } as i32;
    let (w, h) = (dim(o.w, 32), dim(o.h, 24));
    let seed = o.seed.unwrap_or_else(|| (random() * 1e9) as u32);
    let rng = Rng(Box::new(seeded(seed ^ hash_str(&format!("{}/{theme}", gen.id)))));
    let (run, empty): (fn(&mut Ctx, &str), char) = match gen.id.as_str() {
        "cave" => (cave, '.'),
        "forest" => (forest, 'g'),
        "village" => (village, 'g'),
        "tavern" => (tavern, 'g'),
        "city" => (city, 'C'),
        "island" => (island, 'W'),
        "spaceship" => (spaceship, 'V'),
        _ => (dungeon, '.'),
    };
    let mut c = Ctx {
        w,
        h,
        g: Grid { w, h, a: vec![empty; (w * h) as usize] },
        rng,
        noise: Noise(seed as i32),
        density: if o.fill.is_finite() { o.fill.clamp(0.0, 2.0) } else { 1.0 },
        tokens: vec![],
        rooms: vec![],
        used: HashSet::new(),
        spawn: Point { x: 1.0, y: 1.0 },
        tint: "day",
        weather: "none",
    };
    run(&mut c, theme);
    GeneratedMap {
        w: w as usize,
        h: h as usize,
        rows: c.g.rows(),
        tokens: c.tokens,
        spawn: c.spawn,
        tint: c.tint.into(),
        weather: c.weather.into(),
        rooms: c.rooms,
        seed,
    }
}
