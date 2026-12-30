//! Die Welt: wo die Karten (Szenen) im Atlas liegen, wie ihre Ausgänge zusammenhängen, Regionen und Notizen.
//! Gereist wird mit der Aktion `exit.use` (`travel.rs`). Die Spielleitung ändert alles mit `set`/`merge`/`del`
//! unter `world.…`; Spieler bekommen aus `view` nur, was sie sehen dürfen.
use crate::data::is_walkable;
use crate::state::{Campaign, Coll, Flags, Scene, Token};
use crate::util::{cut, hypot, is_color, safe_key};
use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashSet;

pub const MAX_PLACES: usize = 1000;
pub const MAX_EXITS: usize = 2000;
const MAX_REGIONS: usize = 100;
const MAX_PINS: usize = 500;
/// äußerster Abstand vom Ursprung des Atlas, in Kartenfeldern
pub const LIMIT: f64 = 1_000_000.0;
/// Abstand, den neue Karten zu ihren Nachbarn halten
pub const GAP: f64 = 6.0;
/// So nah müssen die Helden der Mitspieler am Ausgang stehen, damit ein Spieler die Gruppe weiterführen kann.
pub const GATHER: f64 = 3.6;
pub const REGION_COLORS: [&str; 6] = ["#c8a24a", "#6f9e5a", "#5b9bd5", "#b0524a", "#8d6cb5", "#5aa7a0"];

fn no(b: &bool) -> bool {
    !*b
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct World {
    /// Spieler dürfen besuchte Orte im Atlas sehen
    #[serde(skip_serializing_if = "no")]
    pub show: bool,
    /// Lage und Angaben je Szene (Schlüssel = Szenen-id)
    pub places: Coll<Place>,
    pub exits: Coll<Exit>,
    pub regions: Coll<Region>,
    pub pins: Coll<Pin>,
    /// besuchte Szenen
    pub visited: Flags,
}

/// Lage einer Karte im Atlas; Einheit sind Kartenfelder.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Place {
    pub x: f64,
    pub y: f64,
    /// Notiz der Spielleitung
    #[serde(skip_serializing_if = "String::is_empty")]
    pub note: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub region: String,
    // Die folgenden Felder stehen nur in Spielersichten.
    #[serde(skip_serializing_if = "String::is_empty")]
    pub name: String,
    pub w: usize,
    pub h: usize,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub rows: Vec<String>,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub art: String,
}

/// Ein Weg von einem Feld einer Karte auf ein Feld einer anderen.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Exit {
    pub id: String,
    pub from: String,
    pub x: f64,
    pub y: f64,
    /// Zielkarte; leer = noch nicht verbunden
    pub to: String,
    pub tx: f64,
    pub ty: f64,
    pub name: String,
    /// Spieler sehen diesen Weg nicht
    #[serde(skip_serializing_if = "no")]
    pub hidden: bool,
    /// Spieler dürfen die Gruppe selbst hindurchführen
    #[serde(skip_serializing_if = "no")]
    pub open: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Region {
    pub id: String,
    pub name: String,
    pub color: String,
}

/// Notizzettel irgendwo im Atlas (nur Spielleitung).
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Pin {
    pub id: String,
    pub x: f64,
    pub y: f64,
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Edge {
    North,
    East,
    South,
    West,
}

impl Edge {
    pub const ALL: [Edge; 4] = [Edge::North, Edge::East, Edge::South, Edge::West];

    pub fn opposite(self) -> Edge {
        match self {
            Edge::North => Edge::South,
            Edge::East => Edge::West,
            Edge::South => Edge::North,
            Edge::West => Edge::East,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Edge::North => "Norden",
            Edge::East => "Osten",
            Edge::South => "Süden",
            Edge::West => "Westen",
        }
    }
}

/// Fläche im Atlas.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Area {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

impl Area {
    pub fn overlaps(&self, o: &Area, gap: f64) -> bool {
        self.x < o.x + o.w + gap && o.x < self.x + self.w + gap && self.y < o.y + o.h + gap && o.y < self.y + self.h + gap
    }
}

impl World {
    pub fn is_default(&self) -> bool {
        *self == World::default()
    }

    pub fn exits_of<'a>(&'a self, scene: &'a str) -> impl Iterator<Item = &'a Exit> {
        self.exits.values().filter(move |e| e.from == scene)
    }
}

/// Lage aller Karten. Gespeicherte Plätze gelten; Karten ohne Platz werden der Reihe nach daneben gelegt.
pub fn layout(c: &Campaign) -> Coll<Area> {
    let mut out: Coll<Area> = Coll::new();
    let area = |sc: &Scene, x: f64, y: f64| Area { x, y, w: sc.w as f64, h: sc.h as f64 };
    for (id, sc) in &c.scenes {
        if let Some(p) = c.world.places.get(id) {
            out.insert(id.clone(), area(sc, p.x, p.y));
        }
    }
    // Zeilen unter allem, was schon liegt
    let left = out.values().map(|a| a.x).fold(f64::INFINITY, f64::min);
    let below = out.values().map(|a| a.y + a.h + GAP).fold(f64::NEG_INFINITY, f64::max);
    let (left, mut y) = if out.is_empty() { (0.0, 0.0) } else { (left, below) };
    let (mut x, mut row) = (left, 0.0f64);
    let columns = (c.scenes.len().saturating_sub(out.len()) as f64).sqrt().ceil().max(3.0);
    let mut n = 0.0;
    for (id, sc) in &c.scenes {
        if out.contains_key(id) {
            continue;
        }
        if n >= columns {
            (x, y, row, n) = (left, y + row + GAP, 0.0, 0.0);
        }
        out.insert(id.clone(), area(sc, x, y));
        x += sc.w as f64 + GAP;
        row = row.max(sc.h as f64);
        n += 1.0;
    }
    out
}

/// Freier Platz für eine w × h große Karte an der Kante `edge` von `from`; rückt weiter weg, bis nichts überlappt.
pub fn beside(taken: &Coll<Area>, from: Area, edge: Edge, w: f64, h: f64) -> Area {
    let mut a = match edge {
        Edge::North => Area { x: from.x + ((from.w - w) / 2.0).round(), y: from.y - h - GAP, w, h },
        Edge::South => Area { x: from.x + ((from.w - w) / 2.0).round(), y: from.y + from.h + GAP, w, h },
        Edge::West => Area { x: from.x - w - GAP, y: from.y + ((from.h - h) / 2.0).round(), w, h },
        Edge::East => Area { x: from.x + from.w + GAP, y: from.y + ((from.h - h) / 2.0).round(), w, h },
    };
    for _ in 0..=taken.len() {
        let Some(o) = taken.values().find(|o| a.overlaps(o, GAP * 0.5)) else { break };
        match edge {
            Edge::North => a.y = o.y - h - GAP,
            Edge::South => a.y = o.y + o.h + GAP,
            Edge::West => a.x = o.x - w - GAP,
            Edge::East => a.x = o.x + o.w + GAP,
        }
    }
    a
}

fn walkable(sc: &Scene, x: i64, y: i64) -> bool {
    crate::vision::cell(&sc.rows, x, y).is_some_and(|c| is_walkable(c) || (c == '.' && !sc.bg.art.is_empty()))
}

/// Mitte des begehbaren Feldes, das der Mitte der Kante am nächsten liegt.
pub fn edge_spot(sc: &Scene, edge: Edge) -> (f64, f64) {
    let (w, h) = (sc.w as i64, sc.h as i64);
    let (mx, my) = match edge {
        Edge::North => (w / 2, 0),
        Edge::South => (w / 2, h - 1),
        Edge::West => (0, h / 2),
        Edge::East => (w - 1, h / 2),
    };
    // Die Tiefe (Abstand zur Kante) wiegt doppelt, damit der Weg am Rand bleibt.
    let cost = |x: i64, y: i64| {
        let (along, depth) = match edge {
            Edge::North | Edge::South => ((x - mx).abs(), (y - my).abs()),
            Edge::West | Edge::East => ((y - my).abs(), (x - mx).abs()),
        };
        along + depth * 2
    };
    let best = (0..h).flat_map(|y| (0..w).map(move |x| (x, y))).filter(|&(x, y)| walkable(sc, x, y)).min_by_key(|&(x, y)| cost(x, y));
    let (x, y) = best.unwrap_or((mx, my));
    (x as f64 + 0.5, y as f64 + 0.5)
}

/// `n` freie, begehbare Felder ab (x, y) nach außen, zuerst das Ziel selbst.
pub fn arrival(sc: &Scene, x: f64, y: f64, n: usize, taken: &HashSet<(i64, i64)>) -> Vec<(f64, f64)> {
    let (w, h) = (sc.w as i64, sc.h as i64);
    let x0 = (x.floor() as i64).clamp(0, (w - 1).max(0));
    let y0 = (y.floor() as i64).clamp(0, (h - 1).max(0));
    let mut out = Vec::new();
    for r in 0..w.max(h) {
        let mut ring: Vec<(i64, i64)> = (y0 - r..=y0 + r)
            .flat_map(|cy| (x0 - r..=x0 + r).map(move |cx| (cx, cy)))
            .filter(|&(cx, cy)| (cx - x0).abs().max((cy - y0).abs()) == r && walkable(sc, cx, cy) && !taken.contains(&(cx, cy)))
            .collect();
        ring.sort_by_key(|&(cx, cy)| (cx - x0).pow(2) + (cy - y0).pow(2));
        out.extend(ring.into_iter().map(|(cx, cy)| (cx as f64 + 0.5, cy as f64 + 0.5)));
        if out.len() >= n {
            break;
        }
    }
    out.resize(n, (x0 as f64 + 0.5, y0 as f64 + 0.5));
    out
}

/// Abstand (in Feldern) vom Rand der Figur zum Ausgang.
pub fn distance_to(t: &Token, e: &Exit) -> f64 {
    hypot(t.x - e.x, t.y - e.y) - (t.size.max(1.0) - 1.0) / 2.0
}

/// Steht die Figur direkt am Ausgang?
pub fn at_exit(t: &Token, e: &Exit) -> bool {
    distance_to(t, e) <= 1.6
}

fn num(v: &Value, k: &str) -> f64 {
    v.get(k).and_then(Value::as_f64).filter(|x| x.is_finite()).unwrap_or(0.0).clamp(-LIMIT, LIMIT)
}

fn text(v: &Value, k: &str, max: usize) -> String {
    v.get(k).and_then(Value::as_str).map_or_else(String::new, |s| cut(s, max))
}

fn flag(v: &Value, k: &str) -> bool {
    v.get(k).and_then(Value::as_bool).unwrap_or(false)
}

fn entries(v: Option<&Value>, max: usize) -> impl Iterator<Item = (&String, &Value)> {
    v.and_then(Value::as_object).into_iter().flatten().filter(|(k, v)| safe_key(k) && v.is_object()).take(max)
}

/// Import und Aktionen der Spielleitung: alles neu aufbauen; Verweise auf fehlende Szenen fallen weg.
pub(crate) fn fix(v: &Value, scenes: &Coll<Scene>) -> World {
    let regions: Coll<Region> = entries(v.get("regions"), MAX_REGIONS)
        .map(|(k, x)| {
            let color = text(x, "color", 20);
            let color = if is_color(&color) { color } else { REGION_COLORS[0].into() };
            (k.clone(), Region { id: k.clone(), name: text(x, "name", 100), color })
        })
        .collect();
    let places = entries(v.get("places"), MAX_PLACES)
        .filter(|(k, _)| scenes.contains_key(*k))
        .map(|(k, x)| {
            let region = text(x, "region", 100);
            let region = if regions.contains_key(&region) { region } else { String::new() };
            (k.clone(), Place { x: num(x, "x"), y: num(x, "y"), note: text(x, "note", 4000), region, ..Place::default() })
        })
        .collect();
    let exits = entries(v.get("exits"), MAX_EXITS)
        .filter_map(|(k, x)| {
            let from = text(x, "from", 100);
            let sc = scenes.get(&from)?;
            let mut to = text(x, "to", 100);
            let target = scenes.get(&to);
            if target.is_none() {
                to.clear();
            }
            let inside = |v: f64, n: usize| v.clamp(0.0, (n as f64 - 0.5).max(0.0));
            let (tx, ty) = target.map_or((0.0, 0.0), |t| (inside(num(x, "tx"), t.w), inside(num(x, "ty"), t.h)));
            let e = Exit { id: k.clone(), x: inside(num(x, "x"), sc.w), y: inside(num(x, "y"), sc.h), from, to, tx, ty, name: text(x, "name", 100), hidden: flag(x, "hidden"), open: flag(x, "open") };
            Some((k.clone(), e))
        })
        .collect();
    let pins = entries(v.get("pins"), MAX_PINS).map(|(k, x)| (k.clone(), Pin { id: k.clone(), x: num(x, "x"), y: num(x, "y"), text: text(x, "text", 1000) })).collect();
    let visited = v.get("visited").and_then(Value::as_object).into_iter().flatten().filter(|(k, v)| v.as_bool() == Some(true) && scenes.contains_key(*k)).map(|(k, _)| (k.clone(), true)).collect();
    World { show: flag(v, "show"), places, exits, regions, pins, visited }
}

/// Nebel wie in der Kartensicht: Verdecktes wird `?`, Geheimtüren sehen wie Mauern aus.
fn masked_rows(sc: &Scene) -> Vec<String> {
    let fog = sc.fog.mode != "off";
    sc.rows
        .iter()
        .enumerate()
        .map(|(y, r)| {
            r.chars()
                .enumerate()
                .map(|(x, c)| if fog && crate::vision::cell(&sc.fog.rows, x as i64, y as i64) != Some('1') { '?' } else if c == 'Q' { 'D' } else { c })
                .collect()
        })
        .collect()
}

fn lit(sc: &Scene, x: f64, y: f64) -> bool {
    sc.fog.mode == "off" || crate::vision::cell(&sc.fog.rows, x.floor() as i64, y.floor() as i64) == Some('1')
}

/// Was ein Spieler von der Welt sieht: immer die sichtbaren Wege der aktiven Karte, besuchte Orte nur nach Freigabe.
pub(crate) fn view(state: &Campaign) -> World {
    let w = &state.world;
    let known = |sid: &str| w.show && (sid == state.scene || w.visited.get(sid) == Some(&true)) && state.scenes.contains_key(sid);
    let exits = w
        .exits
        .iter()
        .filter(|(_, e)| !e.hidden && (e.from == state.scene || known(&e.from)))
        .filter(|(_, e)| state.scenes.get(&e.from).is_some_and(|sc| lit(sc, e.x, e.y)))
        .map(|(k, e)| {
            let mut e = e.clone();
            if !known(&e.to) {
                (e.to, e.tx, e.ty) = (String::new(), 0.0, 0.0);
            }
            (k.clone(), e)
        })
        .collect();
    let mut places = Coll::new();
    if w.show {
        for (id, a) in layout(state) {
            let Some(sc) = state.scenes.get(&id).filter(|_| known(&id)) else { continue };
            let art = if sc.fog.mode == "off" { sc.bg.art.clone() } else { String::new() };
            places.insert(id, Place { x: a.x, y: a.y, name: sc.name.clone(), w: sc.w, h: sc.h, rows: masked_rows(sc), art, ..Place::default() });
        }
    }
    World { show: w.show, places, exits, ..World::default() }
}

#[cfg(test)]
#[path = "world_tests.rs"]
mod tests;
