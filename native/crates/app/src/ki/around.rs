//! Was eine Figur von ihrem Platz aus weiß: Ort, Umgebung, Anwesende, Wege, eigene Aufträge. Spieler können
//! alles herausfragen, deshalb nur Sichtbares – nichts Verstecktes, keine Notizen, kein Kisteninhalt.
use super::walk::{self, cell_of, steps, Cell};
use pnp_core::data::terrain;
use pnp_core::persona::{guess_age, guess_gender};
use pnp_core::vision::cell;
use pnp_core::{Campaign, Char, Scene};
use serde_json::Value;

/// So weit (Felder) nimmt eine Figur Dinge und Leute wahr
const AROUND: i64 = 10;

fn cut(text: &str, max: usize) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(max).collect()
}

/// „ein alter Mann“ …
pub fn identity(ch: &Char) -> String {
    let ai = ch.ai.as_ref();
    let texts = [ch.name.as_str(), ch.desc.as_str()];
    let gender = ai.map(|a| a.gender.as_str()).filter(|g| !g.is_empty()).unwrap_or_else(|| guess_gender(&texts));
    let age = ai.map(|a| a.age.as_str()).filter(|a| !a.is_empty()).unwrap_or_else(|| guess_age(&texts));
    match (gender, age) {
        ("m", "alt") => "ein alter Mann",
        ("f", "alt") => "eine alte Frau",
        ("m", "jung") => "ein junger Mann",
        ("f", "jung") => "eine junge Frau",
        ("m", "kind") => "ein Junge",
        ("f", "kind") => "ein Mädchen",
        ("m", _) => "ein Mann",
        ("f", _) => "eine Frau",
        _ => "",
    }
    .into()
}

fn visible_monster(scene: &Scene, at: Cell) -> bool {
    scene.fog.mode == "off" || cell(&scene.fog.rows, at.0, at.1) == Some('1')
}

/// Womit die Figur etwas anfangen kann: (Name, Feld, darf man darauf stehen)
pub fn targets(state: &Campaign, npc: &str) -> Vec<(String, Cell, bool)> {
    let Some((sid, scene, me)) = walk::place_of(state, npc) else { return Vec::new() };
    let here = cell_of(me);
    let mut list: Vec<(i64, String, Cell, bool)> = Vec::new();
    let mut add = |rank: i64, name: String, at: Cell, onto: bool| {
        if !name.trim().is_empty() && !list.iter().any(|t| t.1 == name) {
            list.push((rank * 1000 + steps(here, at), name, at, onto));
        }
    };
    for t in scene.tokens.values().filter(|t| !t.hidden && t.char != npc) {
        let at = cell_of(t);
        match state.chars.get(&t.char) {
            Some(c) if c.kind == "pc" => add(0, cut(&c.name, 60), at, false),
            Some(c) if c.kind == "npc" && steps(here, at) <= 3 * AROUND => add(1, cut(&c.name, 60), at, false),
            Some(_) => {}
            None if t.layer == "prop" && steps(here, at) <= AROUND => add(3, cut(&t.name, 60), at, false),
            None => {}
        }
    }
    for e in state.world.exits_of(sid).filter(|e| !e.hidden) {
        let to = state.scenes.get(&e.to).map_or("", |s| s.name.as_str());
        let name = match (e.name.is_empty(), to.is_empty()) {
            (false, false) => format!("{} (nach {})", cut(&e.name, 40), cut(to, 40)),
            (false, true) => cut(&e.name, 40),
            (true, false) => format!("Weg nach {}", cut(to, 40)),
            (true, true) => continue,
        };
        add(2, name, (e.x.floor() as i64, e.y.floor() as i64), true);
    }
    if let Some(door) = closed_door(scene, here) {
        add(2, "die Tür".into(), door, false);
    }
    list.sort();
    list.into_iter().take(14).map(|(_, name, at, onto)| (name, at, onto)).collect()
}

/// Die nächste zugezogene (nicht abgeschlossene) Tür in der Nähe
pub fn closed_door(scene: &Scene, from: Cell) -> Option<Cell> {
    let is_closed = |c: &Cell| cell(&scene.rows, c.0, c.1).and_then(|ch| terrain().get(&ch)).and_then(|t| t.door.as_deref()) == Some("closed");
    (-8..=8i64)
        .flat_map(|dy| (-8..=8i64).map(move |dx| (from.0 + dx, from.1 + dy)))
        .filter(is_closed)
        .min_by_key(|c| steps(from, *c))
}

/// Ein Text für den Prompt; `partner`: id des Gegenübers, falls bekannt.
pub fn surroundings(state: &Campaign, npc: &str, partner: &str) -> String {
    let Some((sid, scene, me)) = walk::place_of(state, npc) else { return String::new() };
    let here = cell_of(me);
    let mut lines = Vec::new();
    if sid != state.scene {
        lines.push(format!("Ort: {}.", cut(&scene.name, 80)));
    }
    if let Some(about) = scene.extra.get("about").and_then(Value::as_str).filter(|a| !a.trim().is_empty()) {
        lines.push(cut(about, 500));
    }
    let (mut people, mut things, mut beasts, mut heroes) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for t in scene.tokens.values().filter(|t| !t.hidden && t.char != npc && steps(here, cell_of(t)) <= AROUND) {
        match state.chars.get(&t.char) {
            Some(c) if c.id == partner => {}
            // Namen von Fremden kennt die Figur nicht
            Some(c) if c.kind == "pc" => heroes.push(cut(&c.name, 40)),
            Some(c) if c.kind == "monster" => {
                if visible_monster(scene, cell_of(t)) {
                    beasts.push(cut(&c.name, 40));
                }
            }
            Some(c) => people.push(match c.desc.trim() {
                "" => cut(&c.name, 60),
                d => format!("{} ({})", cut(&c.name, 60), cut(d, 80)),
            }),
            None => things.push(cut(&t.name, 40)),
        }
    }
    for (label, mut list, max) in [("In deiner Nähe", things, 10), ("Auch hier", people, 6), ("Gefahr in Sicht", beasts, 6)] {
        list.retain(|x| !x.is_empty());
        list.sort();
        list.dedup();
        if !list.is_empty() {
            lines.push(format!("{label}: {}.", list.into_iter().take(max).collect::<Vec<_>>().join(", ")));
        }
    }
    if !heroes.is_empty() {
        heroes.sort();
        lines.push(match partner {
            "" => "Bei deinem Gegenüber stehen noch weitere Fremde.".to_string(),
            _ => format!("Gefährten deines Gegenübers: {}.", heroes.join(", ")),
        });
    }
    let ways: Vec<String> = state
        .world
        .exits_of(sid)
        .filter(|e| !e.hidden)
        .filter_map(|e| {
            let to = state.scenes.get(&e.to).map_or_else(String::new, |s| cut(&s.name, 60));
            match (cut(&e.name, 60), to) {
                (n, t) if !n.is_empty() && !t.is_empty() => Some(format!("{n} führt nach {t}")),
                (n, t) if !t.is_empty() && n.is_empty() => Some(format!("ein Weg nach {t}")),
                (n, _) => Some(n).filter(|n| !n.is_empty()),
            }
        })
        .take(6)
        .collect();
    if !ways.is_empty() {
        lines.push(format!("Wege von hier: {}.", ways.join("; ")));
    }
    if let Some(ch) = state.chars.get(npc) {
        if ch.ai.as_ref().is_some_and(|a| a.follow) {
            lines.push("Du ziehst gerade mit der Gruppe mit.".into());
        }
        // Was die Figur bei sich hat
        let own: Vec<String> = ch.items.values().filter(|i| i.cat != "skill").take(12).map(|i| cut(&i.name, 60)).collect();
        if !own.is_empty() {
            lines.push(format!("Du trägst bei dir: {}.", own.join(", ")));
        }
    }
    if state.combat.on {
        lines.push("Gerade wird gekämpft.".into());
    }
    lines.join("\n")
}

/// Der laufende Abschnitt des Abenteuers – nur, wenn die Figur davon wissen kann: gezeigt, oder sie kommt darin vor.
pub fn chapter(state: &Campaign, npc: &str) -> Option<(String, String)> {
    let node = state.story.nodes.get(&state.story.current)?;
    let name = state.chars.get(npc)?.name.to_lowercase();
    let listed = node.extra.get("npcs").and_then(Value::as_array).is_some_and(|l| l.iter().filter_map(Value::as_str).any(|n| n.to_lowercase() == name));
    let fill = |t: &str| pnp_core::story::fill_vars(t, &state.story.vars);
    (state.story.shown || listed || node.text.to_lowercase().contains(&name)).then(|| (fill(&node.title), fill(&node.text)))
}

/// Was die Figur der Gruppe aufgetragen hat
pub fn tasks(state: &Campaign, npc: &str) -> String {
    let mut mine: Vec<_> = state.quests.values().filter(|q| q.by == npc).collect();
    mine.sort_by(|a, b| (a.state != "open").cmp(&(b.state != "open")).then(b.n.total_cmp(&a.n)));
    mine.iter()
        .take(4)
        .map(|q| {
            let status = match q.state.as_str() {
                "done" => "erledigt",
                "failed" => "gescheitert",
                _ => "noch offen",
            };
            let reward = if q.reward.is_empty() { String::new() } else { format!(" Belohnung: {}.", cut(&q.reward, 100)) };
            format!("- {} ({status}): {}{reward}", cut(&q.title, 80), cut(&q.text, 200))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kennt_nur_sichtbares() {
        let mut c = pnp_core::data::demo_campaign();
        let sid = c.scene.clone();
        let npc = c.chars.values().find(|x| x.kind == "npc" && c.scenes[&sid].tokens.values().any(|t| t.char == x.id)).unwrap().id.clone();
        let me = c.scenes[&sid].tokens.values().find(|t| t.char == npc).unwrap().clone();
        let sc = &mut c.scenes[&sid];
        for (id, name, hidden) in [("p1", "Brunnen", false), ("p2", "GEHEIMFALLE", true)] {
            let t = pnp_core::Token { id: id.into(), layer: "prop".into(), name: name.into(), x: me.x + 1.0, y: me.y, hidden, info: "GEHEIMINFO".into(), ..pnp_core::Token::new() };
            sc.tokens.insert(id.into(), t);
        }
        let text = surroundings(&c, &npc, "");
        assert!(text.contains("Brunnen") && !text.contains("GEHEIM"), "{text}");
        assert!(targets(&c, &npc).iter().any(|t| t.0 == "Brunnen"));
    }
}
