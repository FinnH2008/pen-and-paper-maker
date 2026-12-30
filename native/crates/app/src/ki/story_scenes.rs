//! Szenen zu Story-Abschnitten und die Prüfung aller Szenen-Entwürfe. Ob der Entwurf vom Modell oder aus
//! Stichworten stammt: Was die Eingabe nennt (Ort, Gegner, Boss, Fallen, Händler), kommt vor; Unbekanntes
//! wird durch Vorhandenes ersetzt und alles auf die Gruppe zugeschnitten.
use super::draft::{self, scene_actions, BeastD, ChestD, SceneDraft};
use pnp_core::mapgen::generators;
use pnp_core::util::{hash_str, uid};
use pnp_core::world::{self, Area, Edge, Exit};
use pnp_core::{Actor, Campaign, Env, Node};
use pnp_rules::monsters::{self, Monster};
use serde_json::{json, Value};
use std::collections::HashSet;

/// Woraus eine Szene entsteht: Texte mit den Stichworten, das Wichtigste zuerst.
#[derive(Debug, Clone, Default)]
pub struct Brief {
    pub texts: Vec<String>,
    /// Abschnitt der Art „Kampf“
    pub fight: bool,
}

impl Brief {
    pub fn wish(text: &str) -> Brief {
        Brief { texts: vec![text.to_string()], fight: false }
    }

    pub fn node(n: &Node) -> Brief {
        let place = n.extra.get("place").and_then(Value::as_str).unwrap_or("");
        let texts = [place, &n.title, &n.text, &n.gm].into_iter().filter(|t| !t.trim().is_empty()).map(str::to_string).collect();
        Brief { texts, fight: n.kind == "fight" }
    }

    fn words(&self) -> impl Iterator<Item = &str> {
        self.texts.iter().flat_map(|t| words(t))
    }
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty())
}

/// (Wortstamm, auch am Ende zusammengesetzter Wörter, Kartentyp, Thema)
const PLACES: &[(&str, bool, &str, &str)] = &[
    ("taverne", true, "tavern", "tavern"),
    ("wirtshaus", true, "tavern", "tavern"),
    ("gasthaus", true, "tavern", "tavern"),
    ("gasthof", true, "tavern", "tavern"),
    ("schenke", false, "tavern", "tavern"),
    ("schänke", false, "tavern", "tavern"),
    ("bibliothek", true, "tavern", "library"),
    ("herrenhaus", true, "tavern", "manor"),
    ("anwesen", false, "tavern", "manor"),
    ("gruft", true, "dungeon", "crypt"),
    ("krypta", true, "dungeon", "crypt"),
    ("friedhof", true, "dungeon", "crypt"),
    ("grabkammer", true, "dungeon", "crypt"),
    ("katakombe", true, "dungeon", "crypt"),
    ("tempel", true, "dungeon", "temple"),
    ("schrein", false, "dungeon", "temple"),
    ("kanalisation", true, "dungeon", "sewer"),
    ("abwasser", false, "dungeon", "sewer"),
    ("verlies", true, "dungeon", "fortress"),
    ("kerker", true, "dungeon", "fortress"),
    ("festung", true, "dungeon", "fortress"),
    ("burg", true, "dungeon", "fortress"),
    ("bergwerk", true, "cave", "mine"),
    ("stollen", true, "cave", "mine"),
    ("minen", false, "cave", "mine"),
    ("lavahöhle", true, "cave", "lava"),
    ("kristallhöhle", true, "cave", "crystal"),
    ("höhle", true, "cave", "natural"),
    ("höhlen", false, "cave", "natural"),
    ("grotte", true, "cave", "natural"),
    ("sumpf", true, "forest", "swamp"),
    ("moor", true, "forest", "swamp"),
    ("winterwald", true, "forest", "winter"),
    ("herbstwald", true, "forest", "autumn"),
    ("wald", true, "forest", "summer"),
    ("lichtung", true, "forest", "summer"),
    ("forst", false, "forest", "summer"),
    ("wüstendorf", true, "village", "desert"),
    ("winterdorf", true, "village", "winter"),
    ("oase", false, "village", "desert"),
    ("dorf", true, "village", "farm"),
    ("stadt", true, "city", "medieval"),
    ("altstadt", true, "city", "medieval"),
    ("gasse", false, "city", "medieval"),
    ("neonviertel", true, "city", "cyber"),
    ("hafen", false, "island", "coast"),
    ("küste", true, "island", "coast"),
    ("strand", true, "island", "coast"),
    ("vulkan", false, "island", "volcano"),
    ("insel", false, "island", "tropical"),
    ("raumschiff", true, "spaceship", "freighter"),
    ("raumstation", true, "spaceship", "station"),
];

/// Zusammensetzungen, die eine Person meinen und keinen Ort
const PEOPLE: [&str; 6] = ["bewohner", "wache", "läufer", "ritter", "älteste", "vorsteher"];

/// Der zuerst genannte Ort: (Kartentyp, Thema).
pub fn place_of(text: &str) -> Option<(&'static str, &'static str)> {
    words(text).find_map(|w| {
        let w = w.to_lowercase();
        if PEOPLE.iter().any(|p| w.contains(p)) {
            return None;
        }
        let ends = |stem: &str| ["", "n", "s", "es"].iter().any(|e| w.ends_with(&format!("{stem}{e}")));
        PLACES.iter().find(|p| w.starts_with(p.0) || (p.1 && ends(p.0))).map(|p| (p.2, p.3))
    })
}

fn place_in(brief: &Brief) -> Option<(&'static str, &'static str)> {
    brief.texts.iter().find_map(|t| place_of(t))
}

pub fn theme_name(kind: &str, theme: &str) -> String {
    let g = generators().iter().find(|g| g.id == kind);
    g.and_then(|g| g.themes.iter().find(|t| t.id == theme).map(|t| t.name.clone()).or_else(|| Some(g.name.clone()))).unwrap_or_else(|| "Neue Szene".into())
}

/// (Wortstämme, Gegner aus dem Bestiarium); Speziellere zuerst
const ENEMIES: &[(&[&str], &str)] = &[
    (&["drache", "drachin"], "jungdrache"),
    (&["wyvern", "lindwurm", "lindwürmer"], "wyvern"),
    (&["golem"], "steingolem"),
    (&["oger"], "oger"),
    (&["troll"], "troll"),
    (&["werwolf", "werwölf"], "werwolf"),
    (&["wolf", "wölf"], "grauwolf"),
    (&["keiler", "wildschwein"], "keiler"),
    (&["spinne"], "netzspinne"),
    (&["ratte"], "sumpfratte"),
    (&["skelett", "gerippe", "untot", "untote"], "klappergerippe"),
    (&["zombie", "ghul", "moderleiche"], "moderleiche"),
    (&["räuber", "bandit", "wegelagerer", "strauchdieb"], "strauchdieb"),
    (&["goblin", "kobold", "wichtel"], "wichtel"),
    (&["ork", "orkkrieger", "orkhäuptling"], "ork"),
    (&["kultist"], "kultist"),
    (&["schleim"], "schleim"),
    (&["hexe", "moorhexe"], "moorhexe"),
    (&["nachtmahr", "geist", "geister", "gespenst"], "nachtmahr"),
];

/// Welcher Gegner steckt in diesem Wort („Höhlendrachen“, „Wölfe“)? „Drachenblut“ oder „Orkan“ nicht.
fn enemy_word(word: &str) -> Option<&'static str> {
    let w = word.to_lowercase();
    ENEMIES
        .iter()
        .find(|(stems, _)| {
            stems.iter().any(|s| {
                ["", "n", "en", "e", "s"].iter().any(|e| {
                    let form = format!("{s}{e}");
                    // kurze Stämme nur als ganzes Wort („Borke“ ist kein Ork)
                    w == form || (s.chars().count() >= 4 && w.ends_with(&form))
                })
            })
        })
        .map(|e| e.1)
}

#[derive(Debug, Default)]
struct Wanted {
    /// ausdrücklich genannte Gegner
    named: Vec<&'static str>,
    boss: bool,
    /// „Gegner“, „Kampf“ …
    any: bool,
    peaceful: bool,
}

fn wanted(brief: &Brief) -> Wanted {
    let mut w = Wanted { any: brief.fight, ..Wanted::default() };
    let mut last = String::new();
    for word in brief.words() {
        let low = word.to_lowercase();
        let negated = matches!(last.as_str(), "kein" | "keine" | "keinen" | "ohne");
        let general = ["gegner", "monster", "feinde", "kampf", "bestie", "ungeheuer", "kreaturen"].iter().any(|g| low.starts_with(g));
        if low.starts_with("friedlich") || (negated && (general || enemy_word(&low).is_some())) {
            w.peaceful |= general || low.starts_with("friedlich");
        } else {
            w.any |= general;
            w.boss |= ["boss", "endboss", "endgegner", "endkampf"].contains(&low.as_str()) || low.ends_with("boss");
            if let Some(id) = enemy_word(&low).filter(|id| !w.named.contains(id)) {
                w.named.push(id);
            }
        }
        last = low;
    }
    w.peaceful &= w.named.is_empty() && !w.boss;
    w
}

/// Helden und ihre Stufe
pub fn party(state: &Campaign) -> (u32, i32) {
    let heroes: Vec<_> = state.chars.values().filter(|c| c.kind == "pc").collect();
    let levels: Vec<i32> = heroes.iter().filter_map(|c| crate::sheet::Bogen::parse(&c.sheet)).map(|b| i32::from(b.build.level)).collect();
    let level = if levels.is_empty() { 1 } else { (levels.iter().sum::<i32>() as f64 / levels.len() as f64).round() as i32 };
    (heroes.len().clamp(1, 8) as u32, level.clamp(1, 20))
}

fn monster(id: &str) -> Option<&'static Monster> {
    monsters::builtin().iter().find(|m| m.id == id)
}

/// Gegner, die zu Ort und Stufe passen.
fn fitting(kind: &str, level: i32, seed: u32) -> &'static str {
    let list: &[&str] = match kind {
        "cave" => &["sumpfratte", "netzspinne", "klappergerippe", "schleim", "troll", "steingolem"],
        "dungeon" => &["klappergerippe", "moderleiche", "kultist", "nachtmahr", "steingolem"],
        "forest" => &["grauwolf", "keiler", "netzspinne", "werwolf"],
        _ => &["strauchdieb", "kultist", "ork", "oger"],
    };
    // so nah an der Stufe wie möglich, aber nicht darüber
    let near: Vec<&str> = list.iter().copied().filter(|id| monster(id).is_some_and(|m| m.level <= level && m.level >= level - 3)).collect();
    if near.is_empty() {
        let under = list.iter().filter_map(|id| monster(id)).filter(|m| m.level <= level).max_by_key(|m| m.level);
        return monsters::builtin().iter().find(|m| under.is_some_and(|u| u.id == m.id)).map_or(list[0], |m| m.id.as_str());
    }
    near[seed as usize % near.len()]
}

/// Höchstzahl eines Gegners, je stärker im Vergleich zur Gruppe, desto weniger.
fn most(id: &str, heroes: u32, level: i32) -> u32 {
    match monster(id).map_or(0, |m| m.level - level) {
        d if d >= 2 => 1,
        1 => heroes.div_ceil(2),
        d if d <= -2 => heroes + 2,
        _ => heroes,
    }
}

fn beasts(d: &SceneDraft, brief: &Brief, heroes: u32, level: i32, seed: u32) -> Vec<BeastD> {
    let w = wanted(brief);
    let calm = matches!(d.kind.as_str(), "village" | "tavern" | "city");
    if w.peaceful {
        return Vec::new();
    }
    let mut out: Vec<BeastD> = Vec::new();
    // was die Eingabe nennt, mit dem Namen aus dem Bestiarium
    for id in &w.named {
        let Some(m) = monster(id) else { continue };
        out.push(BeastD { id: m.id.clone(), name: String::new(), count: most(id, heroes, level).min(if w.boss { 2 } else { 4 }), boss: false });
    }
    if w.boss {
        let level_of = |b: &BeastD| monster(&b.id).map_or(0, |m| m.level);
        let strongest = (0..out.len()).max_by_key(|&i| level_of(&out[i]));
        match strongest {
            Some(i) => (out[i].boss, out[i].count) = (true, 1),
            None => {
                let m = monsters::builtin().iter().filter(|m| m.level <= level + 3).max_by_key(|m| m.level);
                if let Some(m) = m {
                    out.push(BeastD { id: m.id.clone(), name: String::new(), count: 1, boss: true });
                }
            }
        }
    }
    // Vorschläge des Modells; Unbekanntes bekommt Werte eines passenden Gegners
    if !calm || w.any || !w.named.is_empty() {
        for s in &d.monsters {
            let known = words(&s.name).find_map(enemy_word);
            // ein zweiter Drache neben dem verlangten wäre zu viel
            if known.is_some_and(|id| out.iter().any(|b| b.id == id)) {
                continue;
            }
            let id = known.filter(|id| monster(id).is_some_and(|m| m.level <= level + 3)).unwrap_or_else(|| fitting(&d.kind, level, hash_str(&s.name)));
            let name: String = s.name.chars().take(40).collect();
            out.push(BeastD { id: id.to_string(), name, count: s.count.clamp(1, most(id, heroes, level).max(1)), boss: false });
        }
    }
    if (w.any && out.iter().all(|b| b.boss)) || (w.any && out.is_empty()) {
        let id = fitting(&d.kind, level - i32::from(w.boss), seed);
        out.push(BeastD { id: id.into(), name: String::new(), count: most(id, heroes, level).min(if w.boss { 2 } else { heroes }), boss: false });
    }
    // höchstens drei Arten und nicht viel mehr Köpfe als Helden
    out.truncate(3.max(w.named.len().min(4)));
    let mut left = heroes + 3;
    for b in &mut out {
        b.count = b.count.min(left).max(1);
        left = left.saturating_sub(b.count);
    }
    out
}

/// Kisteninhalt aus dem Pool; Geld, Schlüssel und Schriftstücke dürfen bleiben, wie sie heißen.
fn chest_items(state: &Campaign, items: &[(String, u32)], level: i32, seed: u32) -> Vec<(String, u32)> {
    let pool = pnp_rules::pool::all(state);
    let mut rng = pnp_rules::rng::Rng::new(u64::from(seed));
    let rarity = if level < 4 { "ungewoehnlich" } else { "selten" };
    let mut out: Vec<(String, u32)> = Vec::new();
    for (name, qty) in items.iter().take(6) {
        let low = name.to_lowercase();
        let found = pool.iter().find(|i| i.name.to_lowercase() == low).or_else(|| {
            words(&low).find_map(|w| pool.iter().find(|i| i.name.to_lowercase() == w))
        });
        let keep = ["gold", "silber", "münze", "schlüssel", "brief", "karte", "zettel", "notiz"].iter().any(|k| low.contains(k));
        let (name, qty) = match found {
            Some(i) => (i.name.clone(), (*qty).clamp(1, 5)),
            None if keep => (name.clone(), (*qty).clamp(1, 60)),
            None => match pnp_rules::pool::roll(state, 1, rarity, &mut rng).first() {
                Some(i) => (i.name.clone(), 1),
                None => continue,
            },
        };
        if !out.iter().any(|o| o.0 == name) {
            out.push((name, qty));
        }
    }
    if out.is_empty() {
        out = pnp_rules::pool::roll(state, 3, rarity, &mut rng).into_iter().map(|i| (i.name, 1)).collect();
        out.dedup();
    }
    out
}

fn mentions(brief: &Brief, any: &[&str]) -> bool {
    brief.words().any(|w| {
        let w = w.to_lowercase();
        any.iter().any(|a| w.starts_with(a))
    })
}

/// Prüft und ergänzt einen Entwurf; `brief` ist die Eingabe, die Vorrang hat.
pub fn fit(d: &mut SceneDraft, brief: &Brief, state: &Campaign, seed: u32) {
    let (heroes, level) = party(state);
    if let Some((kind, theme)) = place_in(brief) {
        let other = |t: &str| place_of(t).is_some_and(|p| p != (kind, theme));
        // Name oder Vorlesetext von einem anderen Ort passen nicht zur Karte
        if other(&d.name) {
            d.name = theme_name(kind, theme);
        }
        if other(&d.description) && place_of(&d.description).is_some_and(|p| p.0 != kind) {
            d.description.clear();
        }
        (d.kind, d.theme) = (kind.into(), theme.into());
    }
    if !generators().iter().any(|g| g.id == d.kind) {
        (d.kind, d.theme) = ("forest".into(), "summer".into());
    }
    d.w = d.w.clamp(20, 48);
    d.h = d.h.clamp(16, 36);

    let night = mentions(brief, &["nacht", "mitternacht"]);
    let inside = matches!(d.kind.as_str(), "cave" | "dungeon" | "tavern" | "spaceship");
    if d.kind == "cave" {
        d.tint = "cave".into();
    } else if night {
        d.tint = "night".into();
    } else if mentions(brief, &["dämmer", "abend"]) {
        d.tint = "dusk".into();
    }
    let weather = [("gewitter", "storm"), ("sturm", "storm"), ("regen", "rain"), ("schnee", "snow"), ("nebel", "fog")];
    if let Some(w) = weather.iter().find(|w| mentions(brief, &[w.0])) {
        d.weather = w.1.into();
    }
    if inside {
        d.weather = "none".into();
    }
    d.amb = match (d.weather.as_str(), d.kind.as_str()) {
        ("storm", _) => "storm",
        ("rain", _) => "rain",
        (_, "cave") => "cave",
        (_, "dungeon") => "horror",
        (_, "tavern") => "tavern",
        (_, "city") => "city",
        (_, "island") => "sea",
        (_, "spaceship") => "spaceship",
        (_, "forest") if night || d.theme == "swamp" => "night",
        (_, "forest") => "forest",
        _ => "wind",
    }
    .into();

    d.beasts = beasts(d, brief, heroes, level, seed);
    d.monsters.clear();

    let mut total = 0;
    d.objects.retain(|o| words(&o.name).all(|w| enemy_word(w).is_none()));
    d.objects.truncate(10);
    for o in &mut d.objects {
        o.count = o.count.clamp(1, 6).min(30u32.saturating_sub(total).max(1));
        total += o.count;
    }

    d.chests.truncate(3);
    if d.chests.is_empty() {
        d.chests.push(ChestD { art: "gi:chest".into(), name: "Truhe".into(), locked: seed.is_multiple_of(3), items: Vec::new() });
    }
    for (i, c) in d.chests.iter_mut().enumerate() {
        c.items = chest_items(state, &c.items, level, seed.wrapping_add(i as u32 * 7919 + 1));
    }

    // wen es schon gibt, der wird nicht verdoppelt
    let mut names: HashSet<String> = state.chars.values().map(|c| c.name.to_lowercase()).collect();
    d.npcs.retain(|n| names.insert(n.name.to_lowercase()) && words(&n.name).all(|w| enemy_word(w).is_none()));
    let room: usize = if matches!(d.kind.as_str(), "village" | "tavern" | "city") { 4 } else { 2 };
    d.npcs.truncate(room.saturating_sub(d.figures.len()));

    let asked = mentions(brief, &["händler", "markt", "kraemer", "krämer", "basar", "marktplatz"]) || brief.words().any(|w| w.eq_ignore_ascii_case("laden"));
    let town = matches!(d.kind.as_str(), "village" | "city");
    d.market = asked || (town && (d.market || !pnp_rules::shop::merchants_for(&d.kind, u64::from(seed)).is_empty()));
    if !d.market {
        d.merchants.clear();
    }
    d.merchants.truncate(2);

    // „Falle“ als Hauptwort, nicht das Verb „fallen“
    let traps = brief.words().filter(|w| matches!(*w, "Falle" | "Fallen" | "Fallgrube" | "Fallgruben")).count();
    let many = brief.words().any(|w| w == "Fallen" || w == "Fallgruben");
    let count = if many { 2 } else if traps > 0 || (d.kind == "dungeon" && !d.beasts.is_empty()) { 1 } else { 0 };
    d.traps = vec!["Falle".to_string(); count];
}

/// Ersatz ohne Modell: Karte aus dem Generator, Inhalt nach den Stichworten.
pub fn from_keywords(brief: &Brief, state: &Campaign, seed: u32) -> SceneDraft {
    let (kind, theme) = place_in(brief).unwrap_or(if brief.fight { ("dungeon", "crypt") } else { ("forest", "summer") });
    let (w, h) = if matches!(kind, "village" | "city") { (40, 30) } else { (32, 24) };
    let mut d = SceneDraft { name: theme_name(kind, theme), kind: kind.into(), theme: theme.into(), w, h, ..SceneDraft::default() };
    fit(&mut d, brief, state, seed);
    d
}

/// Was in der Vorschau über die Grundlage steht.
pub fn basis(d: &SceneDraft, brief: &Brief, level: i32) -> Vec<String> {
    let mut out = Vec::new();
    let mut known = Vec::new();
    if place_in(brief).is_some() {
        known.push(theme_name(&d.kind, &d.theme));
    }
    let w = wanted(brief);
    for b in d.beasts.iter().filter(|b| b.boss || w.named.contains(&b.id.as_str())) {
        if let Some(m) = monster(&b.id) {
            let boss = if b.boss { "Boss " } else { "" };
            known.push(format!("{boss}{}", m.name));
        }
    }
    if !known.is_empty() {
        out.push(format!("Erkannt: {}", known.join(", ")));
    }
    if d.beasts.iter().any(|b| monster(&b.id).is_some_and(|m| m.level >= level + 4)) {
        out.push(format!("Achtung: Das ist für eine Gruppe der Stufe {level} sehr gefährlich."));
    }
    out
}

/// Vom Anfang aus den Entscheidungen nach; was nicht erreichbar ist, kommt am Ende.
pub fn story_order(state: &Campaign) -> Vec<&Node> {
    let story = &state.story;
    let mut list: Vec<&Node> = story.nodes.get(&story.start).into_iter().collect();
    let mut seen: HashSet<&str> = list.iter().map(|n| n.id.as_str()).collect();
    let mut at = 0;
    while let Some(n) = list.get(at).copied() {
        for id in targets(n) {
            if let Some(n) = story.nodes.get(id).filter(|n| seen.insert(n.id.as_str())) {
                list.push(n);
            }
        }
        at += 1;
    }
    let mut rest: Vec<&Node> = story.nodes.values().filter(|n| !seen.contains(n.id.as_str())).collect();
    rest.sort_by(|a, b| a.y.total_cmp(&b.y).then(a.x.total_cmp(&b.x)));
    list.extend(rest);
    list
}

fn targets(n: &Node) -> impl Iterator<Item = &String> {
    n.choices.iter().flat_map(|c| std::iter::once(&c.to).chain(c.check.as_ref().map(|k| &k.fail)))
}

pub fn has_scene(state: &Campaign, n: &Node) -> bool {
    state.scenes.contains_key(&n.scene)
}

/// Vorhandene Figuren, die im Abschnitt vorkommen.
pub fn figures_of(state: &Campaign, n: &Node) -> Vec<String> {
    let listed: Vec<String> = n.extra.get("npcs").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_str).map(str::to_lowercase).collect();
    let text = format!(" {} ", Brief::node(n).words().collect::<Vec<_>>().join(" ").to_lowercase());
    let named = |name: &str| {
        let name = words(name).collect::<Vec<_>>().join(" ").to_lowercase();
        name.chars().count() >= 3 && (text.contains(&format!(" {name} ")) || text.contains(&format!(" {name}s ")))
    };
    state.chars.values().filter(|c| c.kind == "npc" && (listed.contains(&c.name.to_lowercase()) || named(&c.name))).map(|c| c.id.clone()).take(6).collect()
}

fn cut(text: &str, max: usize) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ").chars().take(max).collect()
}

/// Die Eingabe für das Modell: nur dieser Abschnitt.
pub fn section_wish(state: &Campaign, n: &Node) -> String {
    let mut out = String::new();
    if let Some(p) = n.extra.get("place").and_then(Value::as_str) {
        out += &format!("Ort: {}. ", cut(p, 160));
    }
    out += &format!("{}. {}", cut(&n.title, 80), cut(&n.text, 420));
    if !n.gm.trim().is_empty() {
        out += &format!(" Geheim, nicht vorlesen: {}", cut(&n.gm, 200));
    }
    let names: Vec<&str> = figures_of(state, n).iter().filter_map(|id| state.chars.get(id)).map(|c| c.name.as_str()).collect();
    if !names.is_empty() {
        out += &format!(" Schon bekannte Figuren (nicht neu erfinden): {}.", names.join(", "));
    }
    out
}

/// Nur das Nötigste über die Runde, ohne Story.
pub fn plain_context(state: &Campaign) -> String {
    let (heroes, level) = party(state);
    let system = if state.system.name.is_empty() { "frei" } else { &state.system.name };
    format!("Regelwerk: {system}. Die Gruppe: {heroes} Helden, Stufe {level}.")
}

/// Fertiger Entwurf zu einem Abschnitt: `drawn` kommt vom Modell, sonst entsteht er aus Stichworten.
pub fn section_draft(state: &Campaign, n: &Node, drawn: Option<SceneDraft>, seed: u32) -> SceneDraft {
    let brief = Brief::node(n);
    let figures = figures_of(state, n);
    let by_model = drawn.is_some();
    let mut d = match drawn {
        Some(mut d) => {
            d.figures = figures.clone();
            fit(&mut d, &brief, state, seed);
            d
        }
        None => from_keywords(&brief, state, seed),
    };
    d.figures = figures;
    d.veiled = true;
    d.seed = seed;
    if d.name.is_empty() || d.name == "Neue Szene" || (!by_model && !n.title.is_empty()) {
        d.name = n.title.chars().take(80).collect();
    }
    if d.description.is_empty() {
        d.description = n.text.clone();
    }
    if !n.amb.is_empty() {
        d.amb = n.amb.clone();
    }
    let how = if by_model { "erdacht von der KI" } else { "aus dem Kartengenerator nach Stichworten" };
    d.basis = std::iter::once(format!("Grundlage: Abschnitt „{}“, {how}.", n.title)).chain(basis(&d, &brief, party(state).1)).collect();
    let known: Vec<&str> = d.figures.iter().filter_map(|id| state.chars.get(id)).map(|c| c.name.as_str()).collect();
    if !known.is_empty() {
        d.basis.push(format!("Mit dabei: {}", known.join(", ")));
    }
    d
}

type Areas = pnp_core::Coll<Area>;

/// Wo die neue Karte im Atlas liegt: rechts vom Vorgänger, sonst links vom Nachfolger, sonst darunter.
fn area_for(state: &Campaign, areas: &mut Areas, node: &str, w: f64, h: f64) -> Area {
    let order = story_order(state);
    let at = order.iter().position(|n| n.id == node).unwrap_or(order.len());
    let lies = |n: &&&Node| areas.contains_key(&n.scene);
    let before = &order[..at];
    let prev = before.iter().rev().filter(lies).find(|n| targets(n).any(|t| t == node)).or_else(|| before.iter().rev().find(lies));
    if let Some(p) = prev {
        let from = areas[&p.scene];
        let spot = Area { x: from.x + from.w + world::GAP, y: from.y + ((from.h - h) / 2.0).round(), w, h };
        // Steht dort schon ein späterer Abschnitt, rückt alles ab hier nach Osten: Lücke für diesen.
        let later = order.iter().skip(at + 1).filter_map(|n| areas.get(&n.scene)).any(|a| a.overlaps(&spot, world::GAP * 0.5) && a.x >= from.x);
        if later {
            for a in areas.values_mut().filter(|a| a.x >= from.x + from.w) {
                a.x += w + world::GAP;
            }
        }
        return world::beside(areas, from, Edge::East, w, h);
    }
    if let Some(next) = order.iter().skip(at + 1).find(lies) {
        return world::beside(areas, areas[&next.scene], Edge::West, w, h);
    }
    if areas.is_empty() {
        return Area { x: 0.0, y: 0.0, w, h };
    }
    let x = areas.values().map(|a| a.x).fold(f64::INFINITY, f64::min);
    let y = areas.values().map(|a| a.y + a.h + world::GAP).fold(f64::NEG_INFINITY, f64::max);
    Area { x, y, w, h }
}

/// Paare von Abschnitten, zwischen deren Karten ein Weg gehört.
fn links(state: &Campaign) -> Vec<(&Node, &Node)> {
    let order = story_order(state);
    let mut out: Vec<(&Node, &Node)> = Vec::new();
    for n in &order {
        out.extend(targets(n).filter_map(|t| state.story.nodes.get(t)).map(|t| (*n, t)));
    }
    // ohne Entscheidungen (selbst geschrieben) gilt die Reihenfolge
    for (i, n) in order.iter().enumerate().skip(1) {
        if !out.iter().any(|(a, b)| a.id == n.id || b.id == n.id) {
            out.push((order[i - 1], n));
        }
    }
    out.retain(|(a, b)| a.scene != b.scene && has_scene(state, a) && has_scene(state, b));
    out
}

fn side(from: Area, to: Area) -> Edge {
    let dx = (to.x + to.w / 2.0) - (from.x + from.w / 2.0);
    let dy = (to.y + to.h / 2.0) - (from.y + from.h / 2.0);
    match (dx.abs() >= dy.abs(), dx >= 0.0, dy >= 0.0) {
        (true, true, _) => Edge::East,
        (true, false, _) => Edge::West,
        (false, _, true) => Edge::South,
        (false, _, false) => Edge::North,
    }
}

/// Freies Feld am Rand in Richtung `edge`.
fn gate(state: &Campaign, exits: &[Exit], scene: &str, edge: Edge) -> (f64, f64) {
    let sc = &state.scenes[scene];
    let taken: HashSet<(i64, i64)> = state.world.exits.values().chain(exits).filter(|e| e.from == scene).map(|e| (e.x.floor() as i64, e.y.floor() as i64)).collect();
    let (x, y) = world::edge_spot(sc, edge);
    world::arrival(sc, x, y, 1, &taken)[0]
}

/// Wege zu den Nachbarabschnitten (hin und zurück), die die neue Karte `sid` betreffen.
fn ways(state: &Campaign, areas: &Areas, sid: &str) -> Vec<Exit> {
    let mut out: Vec<Exit> = Vec::new();
    for (a, b) in links(state).into_iter().filter(|(a, b)| a.scene == sid || b.scene == sid) {
        let joined = |e: &Exit| (e.from == a.scene && e.to == b.scene) || (e.from == b.scene && e.to == a.scene);
        if state.world.exits.values().chain(&out).any(joined) {
            continue;
        }
        let (Some(&at), Some(&bt)) = (areas.get(&a.scene), areas.get(&b.scene)) else { continue };
        let pa = gate(state, &out, &a.scene, side(at, bt));
        let pb = gate(state, &out, &b.scene, side(bt, at));
        for (from, (x, y), to, (tx, ty), secret) in [(a, pa, b, pb, b.kind == "secret"), (b, pb, a, pa, a.kind == "secret")] {
            let id = uid("w", 10);
            out.push(Exit { id, from: from.scene.clone(), x, y, to: to.scene.clone(), tx, ty, name: "Weg".into(), hidden: secret, ..Exit::default() });
        }
    }
    out
}

/// Entwurf übernehmen: Szene anlegen, mit dem Abschnitt verknüpfen, im Atlas einordnen und verbinden.
/// Die Szene wird nicht aktiv. Gibt (id der Szene, Aktionen) zurück.
pub fn accept(state: &Campaign, node: &str, d: &SceneDraft) -> Option<(String, Vec<Value>)> {
    let n = state.story.nodes.get(node)?;
    let (sid, mut actions) = scene_actions(d, state, d.seed);
    actions.push(json!({ "type": "set", "path": ["story", "nodes", node, "scene"], "value": sid }));
    // leeren Vorlesetext füllen – aber nie aus einem Entwurf, der Geheimnisse kannte
    if n.text.trim().is_empty() && n.gm.trim().is_empty() && !d.description.is_empty() {
        actions.push(json!({ "type": "set", "path": ["story", "nodes", node, "text"], "value": d.description }));
    }
    // Probelauf: erst die fertige Karte zeigt, wo die Wege liegen können
    let mut next = state.clone();
    for a in &actions {
        let _ = pnp_rules::fight::apply(&mut next, a, &Actor::Gm, &mut Env::new(), &|_, _| None);
    }
    let Some(sc) = next.scenes.get(&sid) else { return Some((sid, actions)) };
    let (w, h) = (sc.w as f64, sc.h as f64);
    let mut areas = world::layout(state);
    let area = area_for(&next, &mut areas, node, w, h);
    areas.insert(sid.clone(), area);
    let places: serde_json::Map<String, Value> = areas
        .iter()
        .map(|(id, a)| {
            let old = state.world.places.get(id);
            let note = if *id == sid { note(n, d) } else { old.map_or_else(String::new, |p| p.note.clone()) };
            (id.clone(), json!({ "x": a.x, "y": a.y, "note": note, "region": old.map_or("", |p| &p.region) }))
        })
        .collect();
    actions.push(json!({ "type": "set", "path": ["world", "places"], "value": places }));
    for e in ways(&next, &areas, &sid) {
        actions.push(json!({ "type": "set", "path": ["world", "exits", e.id], "value": e }));
    }
    Some((sid, actions))
}

/// Notiz für die Spielleitung an der Karte im Atlas.
fn note(n: &Node, d: &SceneDraft) -> String {
    let mut out = vec![format!("Abschnitt „{}“", n.title)];
    if !d.description.is_empty() {
        out.push(format!("Vorlesen: {}", cut(&d.description, 600)));
    }
    let foes: Vec<String> = d.beasts.iter().map(draft::beast_text).collect();
    if !foes.is_empty() {
        out.push(format!("Gegner: {}", foes.join(", ")));
    }
    if !d.traps.is_empty() {
        out.push(format!("Fallen: {}", d.traps.len()));
    }
    out.join("\n")
}

#[cfg(test)]
#[path = "story_scenes_tests.rs"]
mod tests;
