//! Entwürfe der KI (Abenteuer, Szene, Figur) und wie daraus Aktionen werden. Ohne Modell und prüfbar.
use pnp_core::mapgen::{generate_map, GeneratedMap, Options};
use pnp_core::util::{cut, seeded, uid};
use pnp_core::Campaign;
use serde_json::{json, Map, Value};
use std::collections::HashSet;

/// Eine Figur mit allem, was sie zum Reden braucht
#[derive(Debug, Clone, Default, PartialEq)]
pub struct NpcSeed {
    pub name: String,
    pub desc: String,
    pub persona: String,
    pub knows: String,
    pub goal: String,
    pub story: String,
    /// "f2-tief@1.10"
    pub voice: String,
    pub fx: String,
    /// "f", "m", "x" (egal) oder ""
    pub gender: String,
    /// "kind", "jung", "alt" oder ""
    pub age: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Thing {
    pub art: String,
    pub name: String,
    pub count: u32,
    pub note: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ChestD {
    pub art: String,
    pub name: String,
    pub locked: bool,
    pub items: Vec<(String, u32)>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct MonsterD {
    pub name: String,
    pub count: u32,
    pub desc: String,
    pub behaviour: String,
}

/// Gegner mit Werten aus dem Bestiarium
#[derive(Debug, Clone, Default, PartialEq)]
pub struct BeastD {
    pub id: String,
    /// eigener Name; leer = der aus dem Bestiarium
    pub name: String,
    pub count: u32,
    /// steht am weitesten vom Eingang
    pub boss: bool,
}

fn beast_size(id: &str) -> f64 {
    pnp_rules::monsters::builtin().iter().find(|m| m.id == id).map_or(1.0, |m| m.size)
}

pub fn beast_text(b: &BeastD) -> String {
    let base = pnp_rules::monsters::builtin().iter().find(|m| m.id == b.id).map_or(b.id.as_str(), |m| m.name.as_str());
    let name = if b.name.is_empty() || b.name == base { base.to_string() } else { format!("{} (Werte: {base})", b.name) };
    let boss = if b.boss { "Boss: " } else { "" };
    format!("{boss}{} × {name}", b.count)
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct SceneDraft {
    pub name: String,
    pub description: String,
    pub kind: String,
    pub theme: String,
    pub w: usize,
    pub h: usize,
    pub tint: String,
    pub weather: String,
    pub objects: Vec<Thing>,
    pub chests: Vec<ChestD>,
    pub npcs: Vec<NpcSeed>,
    pub monsters: Vec<MonsterD>,
    /// hier wird gehandelt
    pub market: bool,
    /// (Art des Ladens, Figur)
    pub merchants: Vec<(String, NpcSeed)>,
    // ── ab hier füllt `story_scenes::fit` ──
    pub beasts: Vec<BeastD>,
    /// Namen verborgener Fallen
    pub traps: Vec<String>,
    /// vorhandene Figuren (ids), die hier stehen
    pub figures: Vec<String>,
    /// vorbereitet: Die Gruppe kennt die neuen Figuren erst, wenn sie dort war
    pub veiled: bool,
    /// Atmosphäre
    pub amb: String,
    /// worauf die Szene beruht (Vorschau)
    pub basis: Vec<String>,
    /// Startwert der Karte; 0 = beim Bauen wählen
    pub seed: u32,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct ChoiceD {
    pub text: String,
    /// Knotennummer ab 1
    pub to: usize,
    /// (Formel, Schwierigkeit, Ziel bei Misserfolg)
    pub check: Option<(String, u32, Option<usize>)>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct NodeD {
    pub key: usize,
    pub kind: String,
    pub title: String,
    pub text: String,
    pub gm: String,
    pub choices: Vec<ChoiceD>,
    pub npcs: Vec<NpcSeed>,
    pub handouts: Vec<(String, String)>,
    pub items: Vec<String>,
    /// Wunsch für eine passende Karte
    pub place: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Adventure {
    pub title: String,
    pub nodes: Vec<NodeD>,
}

/// "f2@1.10" → ("f2", 1.1)
pub fn split_voice(spec: &str) -> (&str, f32) {
    let (id, speed) = spec.split_once('@').unwrap_or((spec, "1"));
    (id, speed.parse::<f32>().ok().filter(|s| s.is_finite()).unwrap_or(1.0).clamp(0.6, 1.6))
}

pub fn join_voice(id: &str, speed: f32) -> String {
    if (speed - 1.0).abs() < 0.01 {
        id.to_string()
    } else {
        format!("{id}@{speed:.2}")
    }
}

/// Stimmen, die schon vergeben sind: (Stimme, Filter)
pub fn taken_voices(state: &Campaign) -> Vec<(String, String)> {
    state.chars.values().filter_map(|c| c.ai.as_ref()).filter(|a| !a.voice.is_empty()).map(|a| (a.voice.clone(), a.voice_fx.clone())).collect()
}

/// Was die KI über die Runde wissen soll (nur für die Werkzeuge der Spielleitung, Geheimnisse inbegriffen).
pub fn context(state: &Campaign) -> String {
    let short = |t: &str, n: usize| t.chars().take(n).collect::<String>();
    let system = if state.system.name.is_empty() { "frei" } else { &state.system.name };
    let mut lines = vec![format!("Kampagne: {}. Regelwerk: {system}.", short(&state.name, 80))];
    if let Some(s) = state.scenes.get(&state.scene) {
        lines.push(format!("Aktueller Ort: {}.", short(&s.name, 80)));
    }
    let heroes: Vec<&str> = state.chars.values().filter(|c| c.kind == "pc").map(|c| c.name.as_str()).collect();
    if !heroes.is_empty() {
        lines.push(format!("Helden: {}.", short(&heroes.join(", "), 200)));
    }
    if let Some(n) = state.story.nodes.get(&state.story.current) {
        lines.push(format!("Aktuelle Story-Szene: {}", short(&format!("{}. {} (Geheim: {})", n.title, n.text, n.gm), 700)));
    }
    if let Some(j) = state.journal.values().filter(|j| j.by.is_empty()).max_by(|a, b| a.n.total_cmp(&b.n)) {
        lines.push(format!("Bisher geschah: {}", short(&j.text, 900)));
    }
    lines.join("\n")
}

/// Proben des Regelwerks: (Name, Formel)
pub fn skills(state: &Campaign) -> Vec<(String, String)> {
    let roll = |f: &pnp_core::Field| f.roll.clone().filter(|r| !r.is_empty()).map(|r| (f.name.clone(), r));
    state.system.fields.iter().filter_map(roll).take(24).collect()
}

/// Protokoll seit dem letzten Eintrag im Journal und die höchste Nummer darin. Nur, was alle erfahren durften.
pub fn unrecorded(state: &Campaign) -> (Vec<String>, i64) {
    let since = state.journal.values().map(|j| j.until).max().unwrap_or(0);
    let mut entries: Vec<_> = state.log.values().filter(|e| e.n > since).collect();
    entries.sort_by_key(|e| e.n);
    let until = entries.last().map_or(since, |e| e.n);
    let lines = entries
        .into_iter()
        .filter(|e| !e.hidden && e.to.is_none() && e.kind != "sys" && !(e.name.is_empty() && e.text.is_empty()))
        .filter_map(|e| {
            let text = e.text.split_whitespace().collect::<Vec<_>>().join(" ");
            let line = match (e.kind.as_str(), &e.roll) {
                ("roll", Some(r)) => {
                    let label = r.label.clone().filter(|_| text.is_empty()).unwrap_or(text);
                    let result = match r.ok {
                        Some(true) => " (geschafft)",
                        Some(false) => " (misslungen)",
                        None => "",
                    };
                    (!label.is_empty()).then(|| format!("{} würfelt {label}: {}{result}", e.name, r.total))?
                }
                ("story", _) if e.name == pnp_core::NARRATOR => format!("Erzählt: {text}"),
                ("story", _) => format!("Szene „{}“: {text}", e.name),
                _ => format!("{}: {text}", e.name),
            };
            Some(line.chars().take(500).collect())
        })
        .collect();
    (lines, until)
}

/// Offene Aufgaben, die alle kennen, als eine Zeile
pub fn open_threads(state: &Campaign) -> Option<String> {
    let mut open: Vec<_> = state.quests.values().filter(|q| q.shared && q.state == "open").collect();
    open.sort_by(|a, b| a.n.total_cmp(&b.n));
    let titles: Vec<&str> = open.iter().map(|q| q.title.as_str()).filter(|t| !t.is_empty()).take(8).collect();
    (!titles.is_empty()).then(|| format!("Noch offene Aufgaben: {}", titles.join("; ")))
}

/// Rückblick ohne Modell: aus dem öffentlichen Protokoll seit dem letzten Eintrag zusammengestellt, zum Nachbessern.
pub fn digest(state: &Campaign) -> String {
    let since = state.journal.values().map(|j| j.until).max().unwrap_or(0);
    let mut entries: Vec<_> = state.log.values().filter(|e| e.n > since && !e.hidden && e.to.is_none() && e.kind != "sys").collect();
    entries.sort_by_key(|e| e.n);
    let (mut places, mut met, mut happened) = (Vec::new(), Vec::new(), Vec::new());
    let note = |list: &mut Vec<String>, item: String| {
        if !item.is_empty() && !list.contains(&item) {
            list.push(item);
        }
    };
    for e in &entries {
        let text = || cut(&e.text.split_whitespace().collect::<Vec<_>>().join(" "), 200);
        if e.kind == "story" {
            // „Figur: Tat“ ist ein gelungenes oder misslungenes Vorhaben, sonst eine Station der Story
            match (e.name == pnp_core::NARRATOR, e.name.contains(':')) {
                (true, _) => note(&mut happened, text()),
                (false, true) => note(&mut happened, format!("{} – {}", e.name, text())),
                (false, false) => note(&mut places, e.name.clone()),
            }
        }
        let talked = [&e.as_char, &e.to_npc].into_iter().filter_map(|c| state.chars.get(c)).filter(|c| c.kind == "npc");
        for c in talked {
            note(&mut met, c.name.clone());
        }
    }
    let mut out = Vec::new();
    if let Some(scene) = state.scenes.get(&state.scene).filter(|_| !entries.is_empty()) {
        out.push(format!("Zuletzt waren wir hier: {}.", scene.name));
    }
    if !places.is_empty() {
        out.push(format!("Stationen: {}.", places.join(" → ")));
    }
    if !met.is_empty() {
        out.push(format!("Gesprochen mit: {}.", met.join(", ")));
    }
    if !happened.is_empty() {
        let last: Vec<String> = happened.iter().skip(happened.len().saturating_sub(8)).map(|h| format!("• {h}")).collect();
        out.push(format!("Was geschah:\n{}", last.join("\n")));
    }
    let quests = |done: bool| {
        let mut list: Vec<_> = state.quests.values().filter(|q| q.shared && (q.state == "done") == done && (done || q.state == "open")).collect();
        list.sort_by(|a, b| a.n.total_cmp(&b.n));
        list.iter().map(|q| q.title.clone()).filter(|t| !t.is_empty()).collect::<Vec<_>>().join(", ")
    };
    for (label, done) in [("Erledigt", true), ("Offene Fäden", false)] {
        let list = quests(done);
        if !list.is_empty() {
            out.push(format!("{label}: {list}."));
        }
    }
    out.join("\n\n")
}

pub fn journal_entry(state: &Campaign, title: &str, text: &str, until: i64, shared: bool, now: i64) -> Value {
    let id = uid("j", 8);
    let n = state.journal.values().fold(0.0f64, |m, j| m.max(j.n)) + 1.0;
    json!({ "type": "set", "path": ["journal", id], "value": { "id": id, "n": n, "at": now, "title": title, "text": text, "until": until, "shared": shared } })
}

fn monster_art(name: &str) -> &'static str {
    let n = name.to_lowercase();
    let pick = [
        ("wolf", "gi:wolf-head"),
        ("hund", "gi:wolf-head"),
        ("skelett", "gi:skull-crossed-bones"),
        ("untot", "gi:skull-crossed-bones"),
        ("zombie", "gi:skull-crossed-bones"),
        ("goblin", "gi:goblin-head"),
        ("ork", "gi:orc-head"),
        ("spinne", "gi:spider-face"),
        ("drach", "gi:dragon-head"),
        ("geist", "gi:ghost"),
        ("troll", "gi:troll"),
        ("hexe", "gi:witch-face"),
        ("räuber", "gi:hood"),
        ("bandit", "gi:hood"),
        ("kult", "gi:cultist"),
    ];
    pick.iter().find(|(k, _)| n.contains(k)).map_or("gi:orc-head", |p| p.1)
}

/// `{"type": "set", "path": ["chars", id], …}` für eine neue Figur mit KI.
pub fn npc_action(seed: &NpcSeed, id: &str, shared: bool) -> Value {
    let art = match seed.gender.as_str().chars().next().filter(|g| *g != 'x').or_else(|| seed.voice.chars().next()) {
        Some('f') => "gi:witch-face",
        _ => "gi:hood",
    };
    json!({ "type": "set", "path": ["chars", id], "value": {
        "id": id, "name": seed.name, "kind": "npc", "art": art, "color": "#c9a227", "desc": seed.desc, "shared": shared,
        "ai": { "on": true, "persona": seed.persona, "knows": seed.knows, "goal": seed.goal, "story": seed.story, "memory": "", "voice": seed.voice, "voiceFx": seed.fx, "gender": seed.gender, "age": seed.age },
    } })
}

/// Freie, begehbare Felder; Räume zuerst, je Lauf anders gemischt.
struct Spots {
    cells: Vec<(usize, usize)>,
    /// Felder an einer Wand (für Kisten)
    edge: HashSet<(usize, usize)>,
}

impl Spots {
    fn new(map: &GeneratedMap, seed: u32) -> Spots {
        let rows: Vec<Vec<char>> = map.rows.iter().map(|r| r.chars().collect()).collect();
        let free = |x: i32, y: i32| {
            x >= 0 && y >= 0 && rows.get(y as usize).and_then(|r| r.get(x as usize)).is_some_and(|&c| pnp_core::data::is_walkable(c))
        };
        let taken: HashSet<(i32, i32)> = map.tokens.iter().map(|t| (t.x.floor() as i32, t.y.floor() as i32)).collect();
        let mut rng = seeded(seed);
        let in_room = |x: i32, y: i32| map.rooms.iter().any(|r| x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h);
        let mut cells = Vec::new();
        let mut edge = HashSet::new();
        for y in 0..map.h as i32 {
            for x in 0..map.w as i32 {
                if !free(x, y) || taken.contains(&(x, y)) {
                    continue;
                }
                let rank = rng() + if in_room(x, y) { 0.0 } else { 1.0 };
                cells.push((rank, (x as usize, y as usize)));
                if [(0, -1), (1, 0), (0, 1), (-1, 0)].iter().any(|(dx, dy)| !free(x + dx, y + dy)) {
                    edge.insert((x as usize, y as usize));
                }
            }
        }
        cells.sort_by(|a, b| a.0.total_cmp(&b.0));
        Spots { cells: cells.into_iter().map(|c| c.1).collect(), edge }
    }

    fn take(&mut self, at_edge: bool) -> Option<(f64, f64)> {
        let i = self.cells.iter().position(|c| !at_edge || self.edge.contains(c)).or_else(|| (!self.cells.is_empty()).then_some(0))?;
        let (x, y) = self.cells.remove(i);
        Some((x as f64 + 0.5, y as f64 + 0.5))
    }

    /// Platz für eine Figur mit `size` Feldern Kantenlänge: mit `from` so weit davon weg wie möglich, sonst der
    /// nächste in der gemischten Reihenfolge. Die ganze Fläche ist danach vergeben.
    fn room(&mut self, size: f64, from: Option<(f64, f64)>) -> Option<(f64, f64)> {
        let r = (size.round().max(1.0) as i64) / 2;
        let free: HashSet<(usize, usize)> = self.cells.iter().copied().collect();
        let fits = |c: &(usize, usize)| (-r..=r).all(|dy| (-r..=r).all(|dx| free.contains(&((c.0 as i64 + dx) as usize, (c.1 as i64 + dy) as usize))));
        let dist = |c: &(usize, usize), p: (f64, f64)| (c.0 as f64 + 0.5 - p.0).powi(2) + (c.1 as f64 + 0.5 - p.1).powi(2);
        let pick = |all: bool| {
            let mut open = self.cells.iter().filter(|c| all || fits(c));
            match from {
                Some(p) => open.max_by(|a, b| dist(a, p).total_cmp(&dist(b, p))).copied(),
                None => open.next().copied(),
            }
        };
        let (x, y) = pick(false).or_else(|| pick(true))?;
        self.cells.retain(|c| (c.0 as i64 - x as i64).abs() > r || (c.1 as i64 - y as i64).abs() > r);
        Some((x as f64 + 0.5, y as f64 + 0.5))
    }

    /// Das freie Feld, das `p` am nächsten liegt.
    fn near(&mut self, p: (f64, f64)) -> Option<(f64, f64)> {
        let dist = |c: &(usize, usize)| (c.0 as f64 + 0.5 - p.0).powi(2) + (c.1 as f64 + 0.5 - p.1).powi(2);
        let i = (0..self.cells.len()).min_by(|&a, &b| dist(&self.cells[a]).total_cmp(&dist(&self.cells[b])))?;
        let (x, y) = self.cells.remove(i);
        Some((x as f64 + 0.5, y as f64 + 0.5))
    }
}

/// Die neue Szene samt Karte, Kisten, Figuren und Monstern. Gibt (id der Szene, Aktionen) zurück.
pub fn scene_actions(draft: &SceneDraft, state: &Campaign, seed: u32) -> (String, Vec<Value>) {
    let sid = uid("s", 8);
    let map = generate_map(&Options { kind: draft.kind.clone(), theme: draft.theme.clone(), w: draft.w, h: draft.h, seed: Some(seed), fill: 0.7 });
    let mut spots = Spots::new(&map, seed);
    let mut tokens = Map::new();
    let mut chars = Vec::new();
    let mut put_trap = Vec::new();
    let mut put = |mut t: Value, at: (f64, f64)| {
        let id = uid("t", 10);
        t["id"] = id.clone().into();
        t["x"] = at.0.into();
        t["y"] = at.1.into();
        tokens.insert(id, t);
    };
    for t in &map.tokens {
        let at = (t.x, t.y);
        if let Ok(v) = serde_json::to_value(t) {
            put(v, at);
        }
    }
    // Die Gruppe kommt am Eingang an
    let spawn = (map.spawn.x, map.spawn.y);
    let party = state.scenes.get(&state.scene).into_iter().flat_map(|s| s.tokens.values());
    // mit den Helden kommen die Figuren, die ihnen folgen
    for t in party.filter(|t| state.chars.get(&t.char).is_some_and(|c| c.kind == "pc" || c.ai.as_ref().is_some_and(|a| a.follow))) {
        let (Some(at), Ok(v)) = (spots.near(spawn), serde_json::to_value(t)) else { continue };
        put(v, at);
    }
    // zuerst der Boss, damit der fernste Platz frei ist
    let mut bosses = Vec::new();
    for b in draft.beasts.iter().filter(|b| b.boss) {
        bosses.extend(spots.room(beast_size(&b.id), Some(spawn)).map(|at| (b, at)));
    }
    for o in &draft.objects {
        for _ in 0..o.count.clamp(1, 12) {
            let Some(at) = spots.take(false) else { break };
            let art = if o.art.is_empty() { "gi:wooden-crate" } else { &o.art };
            put(json!({ "layer": "prop", "name": o.name, "art": art, "info": o.note }), at);
        }
    }
    let pool = pnp_rules::pool::all(state);
    for c in &draft.chests {
        let Some(at) = spots.take(true) else { break };
        let items: Map<String, Value> = c
            .items
            .iter()
            .enumerate()
            .map(|(n, (name, qty))| {
                let id = uid("i", 10);
                // aus dem Pool mit allen Werten
                let pooled = pool.iter().find(|i| i.name == *name).and_then(|i| serde_json::to_value(i).ok());
                let mut item = pooled.unwrap_or_else(|| json!({ "name": name }));
                (item["id"], item["qty"], item["n"]) = (id.clone().into(), (*qty).into(), (n + 1).into());
                (id, item)
            })
            .collect();
        let art = if c.art.is_empty() { "gi:chest" } else { &c.art };
        let lid = if c.locked { "locked" } else { "closed" };
        put(json!({ "layer": "prop", "name": c.name, "art": art, "loot": { "state": lid, "items": items } }), at);
    }
    for c in draft.figures.iter().filter_map(|id| state.chars.get(id)) {
        let Some(at) = spots.take(false) else { break };
        put(json!({ "layer": "token", "name": c.name, "art": c.art, "color": c.color, "char": c.id }), at);
        // bisher unbekannte Figuren werden ansprechbar, sobald die Gruppe hier ist
        let elsewhere = state.scenes.values().any(|s| s.tokens.values().any(|t| t.char == c.id));
        if draft.veiled && !c.shared && !elsewhere {
            chars.push(json!({ "type": "merge", "path": ["chars", c.id], "value": { "shared": true, "ort": sid } }));
        }
    }
    for n in &draft.npcs {
        let Some(at) = spots.take(false) else { break };
        let cid = uid("c", 10);
        let mut action = npc_action(n, &cid, true);
        if draft.veiled {
            action["value"]["ort"] = sid.clone().into();
        }
        put(json!({ "layer": "token", "name": n.name, "art": action["value"]["art"], "color": "#c9a227", "char": cid }), at);
        chars.push(action);
    }
    for m in &draft.monsters {
        let cid = uid("c", 10);
        let art = monster_art(&m.name);
        let mut placed = false;
        for i in 1..=m.count.clamp(1, 12) {
            let Some(at) = spots.take(false) else { break };
            let name = if m.count > 1 { format!("{} {i}", m.name) } else { m.name.clone() };
            put(json!({ "layer": "token", "name": name, "art": art, "color": "#c2452d", "char": cid }), at);
            placed = true;
        }
        if placed {
            chars.push(json!({ "type": "set", "path": ["chars", cid], "value": { "id": cid, "name": m.name, "kind": "monster", "art": art, "color": "#c2452d", "desc": m.desc, "gm": m.behaviour } }));
        }
    }
    // Händler: Figur und Platz; den Laden richtet der Gastgeber danach ein
    let mut traders: Vec<(String, NpcSeed)> = draft.merchants.clone();
    if traders.is_empty() && draft.market {
        let art = pnp_rules::shop::merchants_for(&draft.kind, u64::from(seed)).first().copied().unwrap_or("kraemer");
        traders.push((art.into(), NpcSeed::default()));
    }
    let mut shops = Vec::new();
    for (art, n) in traders {
        let Some((x, y)) = spots.take(false) else { break };
        let mut shop = json!({ "type": "shop.add", "scene": sid, "x": x, "y": y, "art": art,
            "name": n.name, "desc": n.desc, "persona": n.persona, "knows": n.knows, "goal": n.goal, "voice": n.voice, "voiceFx": n.fx, "gender": n.gender, "age": n.age });
        if draft.veiled {
            let cid = uid("c", 10);
            let kind = pnp_rules::shop::kind(&art);
            let name = if n.name.is_empty() { kind.name.to_string() } else { n.name.clone() };
            put(json!({ "layer": "token", "name": name, "art": kind.icon, "color": "#c9a227", "char": cid }), (x, y));
            let mut value = json!({ "id": cid, "name": name, "kind": "npc", "art": kind.icon, "color": "#c9a227", "desc": n.desc, "shared": true, "ort": sid });
            if !n.persona.is_empty() {
                value["ai"] = npc_action(&n, &cid, true)["value"]["ai"].clone();
            }
            chars.push(json!({ "type": "set", "path": ["chars", cid], "value": value }));
            shop["char"] = cid.into();
        }
        shops.push(shop);
    }
    // Gegner mit Werten aus dem Bestiarium
    let mut foes = Vec::new();
    let mut foe = |b: &BeastD, at: (f64, f64)| foes.push(json!({ "type": "fight.spawn", "monster": b.id, "name": b.name, "scene": sid, "point": [at.0, at.1] }));
    for (b, at) in bosses {
        foe(b, at);
    }
    for b in draft.beasts.iter().filter(|b| !b.boss) {
        for _ in 0..b.count.clamp(1, 12) {
            let Some(at) = spots.room(beast_size(&b.id), None) else { break };
            foe(b, at);
        }
    }
    // Fallen: verborgene Stellen abseits vom Eingang
    let mut traps = Vec::new();
    for name in draft.traps.iter().take(4) {
        let Some(at) = spots.take(false) else { break };
        let id = uid("t", 10);
        put_trap.push((id.clone(), json!({ "id": id, "x": at.0, "y": at.1, "layer": "prop", "name": name, "art": "gi:mantrap", "hidden": true })));
        traps.push(json!({ "type": "probe.lock", "scene": sid, "token": id, "trap": true, "damage": "1d8", "save": "reflex" }));
    }
    tokens.extend(put_trap);
    let tint = if draft.tint.is_empty() { map.tint.clone() } else { draft.tint.clone() };
    let weather = if draft.weather.is_empty() { map.weather.clone() } else { draft.weather.clone() };
    let name = if draft.name.is_empty() { "Neue Szene" } else { &draft.name };
    let mut scene = json!({ "id": sid, "name": name, "w": map.w, "h": map.h, "rows": map.rows, "tint": tint, "weather": weather, "tokens": tokens });
    // der Vorlesetext: daraus wissen Figuren, wo sie sind
    if !draft.description.trim().is_empty() {
        scene["about"] = draft.description.clone().into();
    }
    if !draft.amb.is_empty() {
        scene["sound"] = json!({ "amb": { draft.amb.clone(): 0.6 } });
    }
    let mut actions = chars;
    actions.push(json!({ "type": "set", "path": ["scenes", sid], "value": scene }));
    let mut out = vec![json!({ "type": "batch", "actions": actions })];
    out.extend(shops);
    out.extend(foes);
    out.extend(traps);
    (sid, out)
}

/// Aus dem Abenteuer werden Story-Karte, Handzettel und Figuren. `replace` wirft die alte Story weg.
pub fn adventure_actions(a: &Adventure, state: &Campaign, replace: bool) -> Vec<Value> {
    let ids: Vec<(usize, String)> = a.nodes.iter().map(|n| (n.key, uid("n", 8))).collect();
    let id_of = |key: usize| ids.iter().find(|x| x.0 == key).map_or(String::new(), |x| x.1.clone());
    let base = if replace { 0.0 } else { state.story.nodes.values().fold(-200.0f64, |m, n| m.max(n.y)) + 200.0 };
    let mut handout_n = state.handouts.values().fold(0.0f64, |m, h| m.max(h.n));
    let mut actions = Vec::new();
    let mut nodes = Map::new();
    let mut known: HashSet<String> = state.chars.values().map(|c| c.name.to_lowercase()).collect();
    for (i, n) in a.nodes.iter().enumerate() {
        let mut fx = Vec::new();
        for (title, text) in &n.handouts {
            let hid = uid("h", 8);
            handout_n += 1.0;
            actions.push(json!({ "type": "set", "path": ["handouts", hid], "value": { "id": hid, "title": title, "text": text, "to": "none", "n": handout_n } }));
            fx.push(json!({ "t": "handout", "id": hid }));
        }
        fx.extend(n.items.iter().map(|name| json!({ "t": "item", "name": name, "art": "" })));
        for npc in &n.npcs {
            if known.insert(npc.name.to_lowercase()) {
                actions.push(npc_action(npc, &uid("c", 10), false));
            }
        }
        let choices: Vec<Value> = n
            .choices
            .iter()
            .map(|c| {
                let mut v = json!({ "id": uid("o", 8), "text": c.text, "to": id_of(c.to) });
                if let Some((formula, dc, fail)) = &c.check {
                    v["check"] = json!({ "formula": formula, "dc": dc, "fail": fail.map(id_of).unwrap_or_default() });
                }
                v
            })
            .collect();
        let id = id_of(n.key);
        let mut node = json!({ "id": id, "title": n.title, "kind": n.kind, "x": (i % 4) as f64 * 260.0, "y": base + (i / 4) as f64 * 180.0,
            "text": n.text, "gm": n.gm, "choices": choices, "fx": fx });
        if !n.place.is_empty() {
            node["place"] = n.place.clone().into();
        }
        if !n.npcs.is_empty() {
            node["npcs"] = n.npcs.iter().map(|p| p.name.clone()).collect::<Vec<_>>().into();
        }
        nodes.insert(id, node);
    }
    let first = ids.first().map(|x| x.1.clone()).unwrap_or_default();
    if replace {
        actions.push(json!({ "type": "set", "path": ["story"], "value": { "nodes": nodes, "start": first, "current": "", "shown": false, "vars": state.story.vars } }));
    } else {
        actions.extend(nodes.into_iter().map(|(id, v)| json!({ "type": "set", "path": ["story", "nodes", id], "value": v })));
        if !state.story.nodes.contains_key(&state.story.start) {
            actions.push(json!({ "type": "set", "path": ["story", "start"], "value": first }));
        }
    }
    vec![json!({ "type": "batch", "actions": actions })]
}

#[cfg(test)]
mod tests {
    use super::*;
    use pnp_core::{apply_json, Actor, Env};

    fn apply(c: &mut Campaign, actions: &[Value]) {
        for a in actions {
            apply_json(c, a, &Actor::Gm, &mut Env::new()).unwrap();
        }
    }

    fn npc(name: &str) -> NpcSeed {
        NpcSeed { name: name.into(), persona: "mürrisch".into(), story: "Kam übers Moor.".into(), voice: "f2@1.10".into(), ..NpcSeed::default() }
    }

    #[test]
    fn szene_wird_gebaut_mit_kisten_und_figuren() {
        let mut c = pnp_core::data::demo_campaign();
        let draft = SceneDraft {
            name: "Keller".into(),
            kind: "dungeon".into(),
            w: 24,
            h: 18,
            tint: "cave".into(),
            objects: vec![Thing { art: "gi:barrel".into(), name: "Fass".into(), count: 2, note: "leer".into() }],
            chests: vec![ChestD { name: "Truhe".into(), locked: true, items: vec![("Goldmünze".into(), 12)], ..ChestD::default() }],
            npcs: vec![npc("Irma")],
            monsters: vec![MonsterD { name: "Kellerspinne".into(), count: 3, ..MonsterD::default() }],
            ..SceneDraft::default()
        };
        let (sid, actions) = scene_actions(&draft, &c, 7);
        apply(&mut c, &actions);
        let sc = &c.scenes[&sid];
        assert_eq!((sc.name.as_str(), sc.tint.as_str()), ("Keller", "cave"));
        let chest = sc.tokens.values().find(|t| t.name == "Truhe").unwrap().loot.as_ref().unwrap();
        assert_eq!((chest.state.as_str(), chest.items.values().next().unwrap().qty), ("locked", 12.0));
        assert_eq!(sc.tokens.values().filter(|t| t.name.starts_with("Kellerspinne")).count(), 3);
        let irma = c.chars.values().find(|x| x.name == "Irma").unwrap();
        assert!(irma.shared && irma.ai.as_ref().is_some_and(|a| a.on && a.story == "Kam übers Moor." && a.voice == "f2@1.10"));
        // jede Figur auf eigenem, begehbarem Feld; die Helden sind mitgekommen
        let cells: Vec<(i64, i64)> = sc.tokens.values().filter(|t| !t.char.is_empty()).map(|t| (t.x.floor() as i64, t.y.floor() as i64)).collect();
        assert_eq!(cells.len(), cells.iter().collect::<HashSet<_>>().len());
        assert!(cells.iter().all(|&(x, y)| pnp_core::data::is_walkable(sc.rows[y as usize].chars().nth(x as usize).unwrap())));
        assert!(sc.tokens.values().any(|t| c.chars.get(&t.char).is_some_and(|x| x.kind == "pc")));
    }

    #[test]
    fn haendler_ziehen_ins_dorf() {
        let mut c = pnp_core::data::demo_campaign();
        let draft = SceneDraft { kind: "village".into(), w: 30, h: 24, market: true, merchants: vec![("schmied".into(), npc("Bodo"))], ..SceneDraft::default() };
        let (sid, actions) = scene_actions(&draft, &c, 7);
        for a in &actions {
            pnp_rules::fight::apply(&mut c, a, &pnp_core::Actor::Gm, &mut pnp_core::Env::new(), &|_, _| None).unwrap_or_else(|e| panic!("{e}: {a}"));
        }
        let (id, shop) = pnp_core::shop::list(&c).into_iter().next().unwrap();
        assert_eq!((shop.art.as_str(), c.chars[&id].name.as_str()), ("schmied", "Bodo"));
        assert!(c.scenes[&sid].tokens.values().any(|t| t.char == id));
    }

    #[test]
    fn abenteuer_wird_zur_story() {
        let mut c = pnp_core::data::demo_campaign();
        let node = |key: usize, to: usize| NodeD {
            key,
            kind: "scene".into(),
            title: format!("Knoten {key}"),
            choices: vec![ChoiceD { text: "weiter".into(), to, check: Some(("1d20".into(), 12, Some(1))) }],
            npcs: vec![npc("Irma")],
            handouts: vec![("Brief".into(), "Komm allein.".into())],
            items: vec!["Seil".into()],
            place: "ein Steg im Moor".into(),
            ..NodeD::default()
        };
        let a = Adventure { title: "Moor".into(), nodes: vec![node(1, 2), node(2, 1)] };
        let actions = adventure_actions(&a, &c, true);
        apply(&mut c, &actions);
        assert_eq!(c.story.nodes.len(), 2);
        let first = &c.story.nodes[&c.story.start];
        assert_eq!(c.story.nodes[&first.choices[0].to].title, "Knoten 2");
        assert_eq!(first.choices[0].check.as_ref().unwrap().fail, c.story.start);
        assert_eq!(first.extra["place"], "ein Steg im Moor");
        assert_eq!(c.chars.values().filter(|x| x.name == "Irma").count(), 1);
        assert!(c.handouts.values().any(|h| h.title == "Brief"));
        let before = c.story.nodes.len();
        let more = adventure_actions(&a, &c, false);
        apply(&mut c, &more);
        assert_eq!(c.story.nodes.len(), before + 2);
    }

    #[test]
    fn rueckblick_ohne_geheimnisse() {
        let mut c = pnp_core::data::demo_campaign();
        for a in [json!({ "type": "chat", "text": "Wir gehen los" }), json!({ "type": "roll", "formula": "1d20", "hidden": true, "label": "heimlich" })] {
            apply(&mut c, &[a]);
        }
        let (lines, until) = unrecorded(&c);
        assert!(lines.iter().any(|l| l.contains("Wir gehen los")) && !lines.iter().any(|l| l.contains("heimlich")));
        let entry = journal_entry(&c, "Abend 1", "Sie gingen los.", until, true, 5);
        apply(&mut c, &[entry]);
        assert!(unrecorded(&c).0.is_empty());
        assert_eq!(split_voice("m3-tief@9"), ("m3-tief", 1.6));
        assert_eq!(split_voice(&join_voice("f1", 1.0)), ("f1", 1.0));
    }
}
