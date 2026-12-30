//! Wege für Figuren der Spielleitung: Die KI wählt nur ein Ziel, den Weg sucht das Spiel.
use serde_json::{json, Value};
use pnp_core::data::{is_walkable, terrain};
use pnp_core::vision::{cell, visible_cells, SIGHT};
use pnp_core::{Campaign, Scene, Token};
use std::collections::{HashMap, HashSet, VecDeque};

pub type Cell = (i64, i64);

/// Längster Weg in Feldern
const FAR: usize = 60;

pub fn cell_of(t: &Token) -> Cell {
    (t.x.floor() as i64, t.y.floor() as i64)
}

pub fn centre(c: Cell) -> (f64, f64) {
    (c.0 as f64 + 0.5, c.1 as f64 + 0.5)
}

/// Schritte zwischen zwei Feldern, schräg zählt wie gerade
pub fn steps(a: Cell, b: Cell) -> i64 {
    (a.0 - b.0).abs().max((a.1 - b.1).abs())
}

/// Die Karte, auf der die Figur steht (die aktive zuerst)
pub fn place_of<'a>(state: &'a Campaign, cid: &str) -> Option<(&'a str, &'a Scene, &'a Token)> {
    let on = |(id, sc): (&'a String, &'a Scene)| sc.tokens.values().find(|t| t.char == cid && t.layer != "prop").map(|t| (id.as_str(), sc, t));
    state.scenes.get_key_value(&state.scene).and_then(on).or_else(|| state.scenes.iter().find_map(on))
}

fn floor(scene: &Scene, c: Cell) -> bool {
    cell(&scene.rows, c.0, c.1).is_some_and(|ch| terrain().contains_key(&ch) && (is_walkable(ch) || (ch == '.' && !scene.bg.art.is_empty())))
}

/// Felder, auf denen andere Figuren stehen
fn taken(scene: &Scene, mover: &str) -> HashSet<Cell> {
    let mut out = HashSet::new();
    for t in scene.tokens.values().filter(|t| t.layer != "prop" && t.id != mover) {
        let size = t.size.max(1.0).round() as i64;
        let (x, y) = cell_of(t);
        for dx in 0..size {
            for dy in 0..size {
                out.insert((x - (size - 1) / 2 + dx, y - (size - 1) / 2 + dy));
            }
        }
    }
    out
}

/// Alle erreichbaren Felder mit dem Weg dorthin (Vorgänger), nach Entfernung geordnet
struct Reach {
    order: Vec<Cell>,
    from: HashMap<Cell, Cell>,
}

impl Reach {
    fn new(scene: &Scene, mover: &Token, max: usize) -> Reach {
        Reach::avoiding(scene, mover, max, taken(scene, &mover.id))
    }

    /// Wie `new`, aber mit eigener Liste gesperrter Felder
    fn avoiding(scene: &Scene, mover: &Token, max: usize, busy: HashSet<Cell>) -> Reach {
        let start = cell_of(mover);
        let free = |c: Cell| floor(scene, c) && !busy.contains(&c);
        let mut out = Reach { order: vec![start], from: HashMap::new() };
        let mut queue = VecDeque::from([(start, 0)]);
        while let Some((at, depth)) = queue.pop_front() {
            if depth >= max {
                continue;
            }
            // gerade Schritte zuerst, dann sieht der Weg natürlicher aus
            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1), (1, 1), (1, -1), (-1, 1), (-1, -1)] {
                let next = (at.0 + dx, at.1 + dy);
                // nicht um Ecken herum quetschen
                if next == start || out.from.contains_key(&next) || !free(next) || (dx != 0 && dy != 0 && !(free((at.0 + dx, at.1)) && free((at.0, at.1 + dy)))) {
                    continue;
                }
                out.from.insert(next, at);
                out.order.push(next);
                queue.push_back((next, depth + 1));
            }
        }
        out
    }

    fn path(&self, mut to: Cell) -> Vec<Cell> {
        let mut out = Vec::new();
        while let Some(&before) = self.from.get(&to) {
            out.push(to);
            to = before;
        }
        out.reverse();
        out
    }
}

/// Neben das Ziel (oder darauf, wenn es frei begehbar ist und `onto` gilt). Leer: steht schon da. `None`: kein Weg.
pub fn towards(scene: &Scene, mover: &Token, goal: Cell, onto: bool) -> Option<Vec<Cell>> {
    let reach = Reach::new(scene, mover, FAR);
    let there = |c: &&Cell| if onto { **c == goal } else { steps(**c, goal) == 1 };
    let found = reach.order.iter().find(there).or_else(|| reach.order.iter().find(|c| steps(**c, goal) <= 1))?;
    Some(reach.path(*found))
}

/// Felder, die beim gemütlichen Umhergehen tabu sind: Figuren, Möbel und Türrahmen.
fn cluttered(scene: &Scene, mover: &str) -> HashSet<Cell> {
    let mut out = taken(scene, mover);
    out.extend(scene.tokens.values().filter(|t| t.layer == "prop").map(cell_of));
    for (y, row) in scene.rows.iter().enumerate() {
        out.extend(row.chars().enumerate().filter(|(_, c)| terrain().get(c).is_some_and(|t| t.door.is_some())).map(|(x, _)| (x as i64, y as i64)));
    }
    out
}

/// Wege eines Spaziergangs: alle in höchstens `max` Schritten erreichbaren, freien Felder mit dem Weg dorthin.
pub fn strolls(scene: &Scene, mover: &Token, max: usize) -> Vec<Vec<Cell>> {
    let reach = Reach::avoiding(scene, mover, max, cluttered(scene, &mover.id));
    reach.order.iter().skip(1).map(|c| reach.path(*c)).collect()
}

/// Gemütlich zu `goal` oder direkt daneben. Leer: steht schon dort oder es gibt keinen Weg.
pub fn stroll_to(scene: &Scene, mover: &Token, goal: Cell) -> Vec<Cell> {
    let reach = Reach::avoiding(scene, mover, FAR, cluttered(scene, &mover.id));
    let found = reach.order.iter().find(|c| **c == goal).or_else(|| reach.order.iter().find(|c| steps(**c, goal) <= 1));
    found.map_or_else(Vec::new, |c| reach.path(*c))
}

/// Ein paar Schritte weg von `threats`; `max` Felder weit.
pub fn away(scene: &Scene, mover: &Token, threats: &[Cell], max: usize) -> Vec<Cell> {
    let reach = Reach::new(scene, mover, max);
    let near = |c: Cell| threats.iter().map(|t| steps(c, *t)).min().unwrap_or(0);
    let best = reach.order.iter().rev().max_by_key(|c| near(**c));
    best.filter(|c| near(**c) > near(cell_of(mover))).map_or_else(Vec::new, |c| reach.path(*c))
}

/// Der nächste Platz, den keiner der Helden sieht
pub fn hide(state: &Campaign, scene: &Scene, mover: &Token) -> Option<Vec<Cell>> {
    hide_from(scene, mover, scene.tokens.values().filter(|t| state.chars.get(&t.char).is_some_and(|c| c.kind == "pc")))
}

/// Der nächste Platz, den keiner aus `watchers` sieht
pub fn hide_from<'a>(scene: &Scene, mover: &Token, watchers: impl Iterator<Item = &'a Token>) -> Option<Vec<Cell>> {
    let mut seen = HashSet::new();
    for t in watchers {
        seen.extend(visible_cells(scene, t.x, t.y, SIGHT));
    }
    let reach = Reach::new(scene, mover, 14);
    let hidden = |c: &&Cell| !seen.contains(&((c.1 as usize) * scene.w + c.0 as usize));
    reach.order.iter().find(hidden).map(|c| reach.path(*c))
}

/// Passt der nächste Schritt noch? Ein Feld weiter; die Tür nur, wenn sie noch zu ist.
pub fn fits(state: &Campaign, step: &Value) -> bool {
    let Some(scene) = step["scene"].as_str().and_then(|s| state.scenes.get(s)) else { return false };
    let num = |k: &str| step[k].as_f64().unwrap_or(-1.0).floor() as i64;
    let to = (num("x"), num("y"));
    if step["type"] == "door" {
        return pnp_core::vision::cell(&scene.rows, to.0, to.1) == Some('D');
    }
    step["id"].as_str().and_then(|id| scene.tokens.get(id)).is_some_and(|t| steps(cell_of(t), to) <= 1)
}

/// Schritte, um wieder zur Gruppe aufzuschließen – nur, wenn die Figur merklich zurückliegt.
pub fn follow(state: &Campaign, npc: &str) -> Option<Vec<Value>> {
    let (sid, scene, me) = place_of(state, npc)?;
    let here = cell_of(me);
    let goal = scene.tokens.values().filter(|t| state.chars.get(&t.char).is_some_and(|c| c.kind == "pc")).map(cell_of).min_by_key(|c| steps(here, *c))?;
    if steps(here, goal) <= 3 {
        return None;
    }
    let path = towards(scene, me, goal, false).filter(|p| !p.is_empty())?;
    Some(walking(sid, &me.id, &path))
}

pub fn walking(scene: &str, token: &str, path: &[Cell]) -> Vec<Value> {
    path.iter()
        .map(|&c| {
            let (x, y) = centre(c);
            json!({ "type": "token.move", "scene": scene, "id": token, "x": x, "y": y })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scene(rows: &[&str]) -> Scene {
        let mut s = Scene::new(rows[0].len(), rows.len(), 'f');
        s.rows = rows.iter().map(|r| r.to_string()).collect();
        s
    }

    fn token(id: &str, x: i64, y: i64) -> Token {
        Token { id: id.into(), layer: "token".into(), x: x as f64 + 0.5, y: y as f64 + 0.5, ..Token::new() }
    }

    #[test]
    fn geht_um_mauern_herum_und_nie_durch_sie() {
        let s = scene(&["ffffff", "ffWWff", "ffWfff", "ffWfff", "ffffff"]);
        assert!(floor(&s, (0, 0)), "Boden-Zeichen prüfen");
        let me = token("a", 0, 2);
        let path = towards(&s, &me, (4, 2), false).unwrap();
        assert!(!path.is_empty() && path.iter().all(|&c| floor(&s, c)));
        assert_eq!(steps(*path.last().unwrap(), (4, 2)), 1);
        assert!(path.windows(2).all(|w| steps(w[0], w[1]) == 1));
        assert!(towards(&s, &me, (99, 99), false).is_none());
    }

    #[test]
    fn weicht_zurueck() {
        let s = scene(&["ffffffff"]);
        let path = away(&s, &token("a", 2, 0), &[(1, 0)], 3);
        assert_eq!(path.last(), Some(&(5, 0)));
    }
}
