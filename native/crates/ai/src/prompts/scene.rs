//! Szenenbau: Die KI beschreibt eine Karte samt Inhalt, die App setzt sie mit pnp-core um.
//! Zwei kleine Schritte (erst der Ort, dann die Wesen), damit auch kleine Modelle mitkommen.

use super::lines::{counted, entries, field, fields, list, norm, npc, numbers, tidy};
use super::{clip, msg, Message, NpcDraft, Role};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use std::sync::LazyLock;

#[derive(Debug, Clone, Deserialize)]
struct Theme {
    id: String,
    name: String,
}

#[derive(Debug, Clone, Deserialize)]
struct Generator {
    id: String,
    name: String,
    themes: Vec<Theme>,
}

#[derive(Deserialize)]
struct MapData {
    generators: Vec<Generator>,
    /// Kennung → [art, Name, …]
    props: HashMap<String, Vec<serde_json::Value>>,
}

/// Dieselbe Datei wie der Karten-Generator in pnp-core, damit die Kennungen zusammenpassen
static MAP: LazyLock<MapData> =
    LazyLock::new(|| serde_json::from_str(include_str!("../../../core/data/mapgen.json")).expect("mapgen.json"));

/// (art, Name) eines Gegenstands
fn prop(key: &str) -> Option<(&'static str, &'static str)> {
    let p = MAP.props.get(key)?;
    Some((p.first()?.as_str()?, p.get(1)?.as_str()?))
}

const MIN_SIZE: usize = 12;
const MAX_SIZE: usize = 80;
const TINTS: [(&str, &str); 7] = [
    ("day", "Tag"),
    ("dusk", "Dämmerung"),
    ("night", "Nacht"),
    ("cave", "Höhle"),
    ("blood", "Rot"),
    ("toxic", "Giftig"),
    ("neon", "Neon"),
];
const WEATHERS: [(&str, &str); 8] = [
    ("none", "keins"),
    ("rain", "Regen"),
    ("storm", "Sturm"),
    ("snow", "Schnee"),
    ("fog", "Nebel"),
    ("embers", "Funken"),
    ("leaves", "Blätter"),
    ("stars", "Sterne"),
];

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ObjectSpec {
    /// Kennung wie "gi:barrel"; leer, wenn es dafür kein Bild gibt
    pub art: String,
    pub name: String,
    pub count: u32,
    /// Was man beim Untersuchen findet
    pub note: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ItemSpec {
    pub name: String,
    pub qty: u32,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct ChestSpec {
    pub art: String,
    pub name: String,
    pub locked: bool,
    pub items: Vec<ItemSpec>,
}

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MonsterSpec {
    pub name: String,
    pub count: u32,
    pub desc: String,
    pub behaviour: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MerchantSpec {
    /// Art des Ladens, wie das Modell sie nennt („Schmied“, „Krämer“ …)
    pub kind: String,
    pub npc: NpcDraft,
}

/// Alles, was die App zum Bauen braucht. `kind`/`theme` passen zu `pnp_core::mapgen`.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SceneSpec {
    pub name: String,
    /// Vorlesetext
    pub description: String,
    pub kind: String,
    pub theme: String,
    pub w: usize,
    pub h: usize,
    /// Lichtstimmung wie im Spielstand
    pub tint: String,
    pub weather: String,
    pub objects: Vec<ObjectSpec>,
    pub chests: Vec<ChestSpec>,
    pub npcs: Vec<NpcDraft>,
    pub monsters: Vec<MonsterSpec>,
    /// Gehört an diesen Ort ein Händler? (etwa 8 von 10 Dörfern und Städten)
    pub market: bool,
    pub merchants: Vec<MerchantSpec>,
}

const PLACE_KEYS: &[(&str, &str)] = &[
    ("name", "name"),
    ("titel", "name"),
    ("typ", "kind"),
    ("art", "kind"),
    ("generator", "kind"),
    ("thema", "theme"),
    ("groesse", "size"),
    ("licht", "tint"),
    ("stimmung", "tint"),
    ("wetter", "weather"),
    ("beschreibung", "text"),
    ("objekt", "object"),
    ("gegenstand", "object"),
    ("kiste", "chest"),
    ("truhe", "chest"),
];

const BEING_KEYS: &[(&str, &str)] =
    &[("npc", "npc"), ("figur", "npc"), ("person", "npc"), ("monster", "monster"), ("gegner", "monster"), ("haendler", "merchant"), ("händler", "merchant")];

/// Erster Schritt: Ort, Gegenstände und Kisten.
pub fn scene_place_messages(wish: &str, context: &str) -> Vec<Message> {
    let types: Vec<String> = MAP
        .generators
        .iter()
        .map(|g| {
            let themes: Vec<&str> = g.themes.iter().map(|t| t.id.as_str()).collect();
            format!("{} ({}): {}", g.id, g.name, themes.join(", "))
        })
        .collect();
    let mut objects: Vec<&str> = MAP.props.keys().filter_map(|k| prop(k).map(|p| p.1)).collect();
    objects.sort_unstable();
    objects.dedup();
    let tints: Vec<&str> = TINTS.iter().map(|t| t.0).collect();
    let weathers: Vec<&str> = WEATHERS.iter().map(|t| t.0).collect();
    let system = format!(
        "Du baust eine Spielkarte für ein Pen-&-Paper auf Deutsch. Kartentypen mit ihren Themen:\n{}\n\n\
         Mögliche Gegenstände: {}.\n\n\
         Antworte nur in diesem Format, eine Angabe je Zeile:\n\
         NAME: Name des Ortes\n\
         TYP: einer der Kartentypen\n\
         THEMA: eines seiner Themen\n\
         GRÖSSE: Breite x Höhe, {MIN_SIZE} bis {MAX_SIZE} (klein 24x18, groß 48x36)\n\
         LICHT: {}\n\
         WETTER: {}\n\
         BESCHREIBUNG: 2-3 Sätze zum Vorlesen\n\
         OBJEKT: Gegenstand | Anzahl | was man dabei entdeckt\n\
         KISTE: Name | offen oder verschlossen | Inhalt, durch Kommas getrennt, mit Anzahl\n\
         Gib 3 bis 8 OBJEKT-Zeilen und 1 bis 3 KISTE-Zeilen an.\n\
         Wichtig: Der Wunsch hinter „Baue:“ hat immer Vorrang. Name, Typ, Thema und Beschreibung richten sich nach ihm. \
         Der Hintergrund gibt nur Farbe; passt er nicht zum Wunsch, lass ihn weg.",
        types.join("\n"),
        objects.join(", "),
        tints.join(", "),
        weathers.join(", "),
    );
    let wish = if wish.trim().is_empty() { "ein spannender Ort für ein Abenteuer".into() } else { clip(wish, 800) };
    let context = clip(context, 1500);
    let background = if context.trim().is_empty() { String::new() } else { format!("Hintergrund (nur Farbe):\n{context}\n\n") };
    vec![msg(Role::System, system), msg(Role::User, format!("{background}Baue: {wish}"))]
}

/// Ob hier gehandelt wird: immer, wenn es gewünscht ist, sonst in etwa 8 von 10 Dörfern und Städten.
fn market(kind: &str, wish: &str, name: &str) -> bool {
    let wished = norm(wish);
    if ["haendler", "markt", "laden", "kraemer", "schmied", "basar"].iter().any(|w| wished.contains(w)) {
        return true;
    }
    // fest je Ort und Wunsch (FNV)
    let hash = norm(&format!("{name}|{wish}")).bytes().fold(0xcbf2_9ce4_8422_2325u64, |h, b| (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3));
    matches!(kind, "village" | "city") && (hash >> 17) % 10 < 8
}

/// Zweiter Schritt: Figuren und Monster für den Ort.
pub fn scene_being_messages(wish: &str, place: &SceneSpec, context: &str) -> Vec<Message> {
    let system = "Du bevölkerst einen Ort in einem Pen-&-Paper auf Deutsch. Antworte nur in diesem Format, eine Figur je Zeile:\n\
                  NPC: Name | Aussehen | Persönlichkeit und Sprechweise | was die Figur weiß | was sie will | w, m oder d\n\
                  MONSTER: Name | Anzahl | Aussehen | wie es sich verhält\n\
                  Nimm nur, was zum Ort passt: höchstens 4 NPC und 3 MONSTER.\n\
                  Händler gehören meist in Dörfer und Städte, aber nicht in jedes.";
    let trade = if place.market {
        "Hier wird gehandelt. Gib außerdem 1 bis 2 Zeilen an:\n\
         HÄNDLER: Name | Krämer, Schmied, Alchemistin, Zauberkrämer, fahrender Händler oder Wirtin | Aussehen | Persönlichkeit und Sprechweise | w, m oder d"
    } else {
        "An diesem Ort gibt es keinen Händler."
    };
    let system = format!("{system}\n{trade}");
    let user = format!(
        "{}\n\nOrt: {}. {}\nWunsch: {}",
        clip(context, 1500),
        place.name,
        clip(&place.description, 500),
        clip(wish, 800)
    );
    vec![msg(Role::System, system), msg(Role::User, user.trim().to_string())]
}

/// Liest „dungeon“, „Höhle“, „Gruft“ … → (Generator, Thema), immer gültig.
fn pick_map(kind: &str, theme: &str, hint: &str) -> (String, String) {
    let (kind, theme) = (norm(kind), norm(theme));
    let same = |text: &str, id: &str, name: &str| {
        !text.is_empty() && (text == norm(id) || text == norm(name) || text.contains(&norm(name)) || text.starts_with(&norm(id)))
    };
    let by_theme = |wanted: &str| {
        MAP.generators.iter().find(|g| g.themes.iter().any(|t| same(wanted, &t.id, &t.name)))
    };
    let hint = norm(hint);
    let found = MAP
        .generators
        .iter()
        .find(|g| same(&kind, &g.id, &g.name))
        .or_else(|| by_theme(&theme))
        .or_else(|| by_theme(&kind))
        .or_else(|| MAP.generators.iter().find(|g| hint.contains(&norm(&g.name))))
        .or_else(|| MAP.generators.iter().find(|g| g.themes.iter().any(|t| hint.contains(&norm(&t.name)))))
        .unwrap_or(&MAP.generators[0]);
    let chosen = found
        .themes
        .iter()
        .find(|t| same(&theme, &t.id, &t.name))
        .or_else(|| found.themes.iter().find(|t| same(&kind, &t.id, &t.name)))
        .or_else(|| found.themes.first());
    (found.id.clone(), chosen.map(|t| t.id.clone()).unwrap_or_default())
}

fn size(value: &str) -> (usize, usize) {
    let n = numbers(value);
    let (w, h) = match (n.first(), n.get(1)) {
        (Some(&w), Some(&h)) => (w, h),
        (Some(&w), None) => (w, w * 3 / 4),
        _ => match norm(value).as_str() {
            "klein" => (24, 18),
            "gross" => (48, 36),
            "riesig" => (64, 48),
            _ => (32, 24),
        },
    };
    (w.clamp(MIN_SIZE, MAX_SIZE), h.clamp(MIN_SIZE, MAX_SIZE))
}

fn mood(value: &str, table: &[(&str, &str)]) -> String {
    let value = norm(value);
    let hit = table.iter().find(|(id, name)| value == *id || value.contains(&norm(name)) || value.starts_with(id));
    hit.unwrap_or(&table[0]).0.to_string()
}

/// Passendes Bild zum Namen: (art, Name); auch für die Mehrzahl.
fn find_prop(name: &str) -> Option<(&'static str, &'static str)> {
    let wanted = norm(name);
    if wanted.len() < 3 {
        return None;
    }
    let mut keys: Vec<&String> = MAP.props.keys().collect();
    keys.sort_unstable();
    let all: Vec<(&String, (&str, &str))> = keys.into_iter().filter_map(|k| Some((k, prop(k)?))).collect();
    let exact = all.iter().find(|(k, p)| norm(p.1) == wanted || norm(k) == wanted);
    let plural = || {
        let ends = ["", "n", "en", "e", "er", "s"];
        all.iter().find(|(_, p)| ends.iter().any(|e| wanted == format!("{}{e}", norm(p.1))))
    };
    // zusammengesetzte Wörter: „Eichentruhe“ → Truhe
    let ending = || all.iter().filter(|(_, p)| norm(p.1).len() >= 4 && wanted.ends_with(&norm(p.1))).max_by_key(|(_, p)| p.1.len());
    exact.or_else(plural).or_else(ending).map(|(_, p)| *p)
}

fn chest(value: &str) -> Option<ChestSpec> {
    let f = fields(value);
    let name = field(&f, 0, 80);
    if name.is_empty() {
        return None;
    }
    let is_state = |s: &String| {
        let s = norm(s);
        s.len() < 40 && ["offen", "verschlossen", "abgeschlossen", "unverschlossen", "zu"].iter().any(|w| s.starts_with(w))
    };
    let state = f.iter().skip(1).find(|s| is_state(s)).map(|s| norm(s)).unwrap_or_default();
    let locked = state.starts_with("verschlossen") || state.starts_with("abgeschlossen") || state == "zu";
    let mut items = Vec::new();
    for part in f.iter().skip(1).filter(|s| !is_state(s)).flat_map(|s| list(s)) {
        let (name, qty) = counted(&part);
        if !name.is_empty() && items.len() < 20 {
            items.push(ItemSpec { name: clip(&name, 120), qty: qty.min(10_000) });
        }
    }
    let art = prop(if locked { "lockedChest" } else { "chest" }).map(|p| p.0).unwrap_or_default();
    Some(ChestSpec { art: art.into(), name, locked, items })
}

fn object(value: &str) -> Option<ObjectSpec> {
    let f = fields(value);
    let (name, mut count) = counted(f.first()?);
    if name.is_empty() {
        return None;
    }
    let mut note = 1;
    if let Some(n) = f.get(1).filter(|s| s.len() <= 6).and_then(|s| numbers(s).first().copied()) {
        count = n as u32;
        note = 2;
    }
    let found = find_prop(&name);
    Some(ObjectSpec {
        art: found.map(|p| p.0).unwrap_or_default().into(),
        name: clip(&name, 80),
        count: count.clamp(1, 20),
        note: field(&f, note, 500),
    })
}

/// Liest den ersten Schritt. `None`, wenn nichts Brauchbares dabei war.
pub fn parse_scene_place(text: &str, wish: &str) -> Option<SceneSpec> {
    let found = entries(text, PLACE_KEYS, &["text"]);
    if found.is_empty() {
        return None;
    }
    let get = |key| found.iter().find(|(k, v)| *k == key && !v.is_empty()).map_or("", |(_, v)| v.as_str());
    let (kind, theme) = pick_map(get("kind"), get("theme"), &format!("{wish} {}", get("name")));
    let (w, h) = size(get("size"));
    let name = tidy(get("name"));
    let mut spec = SceneSpec {
        name: if name.is_empty() { "Neue Szene".into() } else { clip(&name, 80) },
        description: clip(get("text"), 1500),
        kind,
        theme,
        w,
        h,
        tint: mood(get("tint"), &TINTS),
        weather: mood(get("weather"), &WEATHERS),
        ..SceneSpec::default()
    };
    let mut total = 0;
    for (key, value) in &found {
        match *key {
            "chest" if spec.chests.len() < 6 => spec.chests.extend(chest(value)),
            "object" => {
                if let Some(o) = object(value).filter(|o| total + o.count <= 80) {
                    total += o.count;
                    spec.objects.push(o);
                }
            }
            _ => {}
        }
    }
    Some(spec)
}

/// Liest den zweiten Schritt in `spec` hinein.
pub fn parse_scene_beings(text: &str, spec: &mut SceneSpec) {
    let mut seen: HashSet<String> = HashSet::new();
    for (key, value) in entries(text, BEING_KEYS, &[]) {
        if key == "merchant" {
            let mut f = fields(&value);
            let kind = if f.len() > 1 { f.remove(1) } else { String::new() };
            if let Some(n) = npc(&f.join(" | ")).filter(|n| spec.merchants.len() < 3 && seen.insert(norm(&n.name))) {
                spec.merchants.push(MerchantSpec { kind: clip(&kind, 60), npc: n });
            }
            continue;
        }
        if key == "npc" {
            if let Some(n) = npc(&value).filter(|n| spec.npcs.len() < 6 && seen.insert(norm(&n.name))) {
                spec.npcs.push(n);
            }
            continue;
        }
        let f = fields(&value);
        let (name, mut count) = counted(f.first().map_or("", String::as_str));
        let mut at = 1;
        if let Some(n) = f.get(1).filter(|s| s.len() <= 6).and_then(|s| numbers(s).first().copied()) {
            count = n as u32;
            at = 2;
        }
        if !name.is_empty() && spec.monsters.len() < 6 && seen.insert(norm(&name)) {
            spec.monsters.push(MonsterSpec {
                name: clip(&name, 60),
                count: count.clamp(1, 12),
                desc: field(&f, at, 600),
                behaviour: field(&f, at + 1, 600),
            });
        }
    }
}

/// Beide Schritte. `ask(nachrichten, max_tokens)` ruft das Modell; `progress(schritt, von, was)`
/// gibt `false` zurück, um abzubrechen. `must` = (Kartentyp, Thema), die der Wunsch eindeutig nennt:
/// Sie stehen in der Frage und gelten auch, wenn das Modell etwas anderes antwortet.
pub fn write_scene(
    wish: &str,
    context: &str,
    must: Option<(&str, &str)>,
    mut ask: impl FnMut(Vec<Message>, u32) -> Result<String, String>,
    mut progress: impl FnMut(usize, usize, &str) -> bool,
) -> Result<SceneSpec, String> {
    let aborted = || "Abgebrochen.".to_string();
    if !progress(1, 2, "Ort und Kisten") {
        return Err(aborted());
    }
    let mut spec = None;
    for _ in 0..2 {
        let mut messages = scene_place_messages(wish, context);
        if let (Some((kind, theme)), Some(last)) = (must, messages.last_mut()) {
            last.content.push_str(&format!("\nVorgabe: TYP: {kind}, THEMA: {theme}"));
        }
        spec = parse_scene_place(&ask(messages, 600)?, wish);
        if spec.is_some() || !progress(1, 2, "Ort und Kisten (neuer Versuch)") {
            break;
        }
    }
    let mut spec = spec.ok_or("Das Modell hat keine brauchbare Szene geliefert. Bitte erneut versuchen.")?;
    if !progress(2, 2, "Figuren und Monster") {
        return Err(aborted());
    }
    if let Some((kind, theme)) = must {
        (spec.kind, spec.theme) = pick_map(kind, theme, "");
    }
    spec.market = market(&spec.kind, wish, &spec.name);
    let answer = ask(scene_being_messages(wish, &spec, context), 600)?;
    parse_scene_beings(&answer, &mut spec);
    if !spec.market {
        spec.merchants.clear();
    }
    Ok(spec)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLACE: &str = "<think>hm</think>\n**NAME:** Die alte Gruft\nTYP: Dungeon\n- THEMA: Gruft\nGRÖSSE: 200 x 8\nLICHT: Nacht\n\
        WETTER: Nebel\nBESCHREIBUNG: Kalter Stein.\nEs tropft.\nOBJEKT: Fackeln | 4 | -\nOBJEKT: 2x Sarkophag\n\
        OBJEKT: Sprechender Spiegel | 1 | Er lügt: immer.\nKISTE: Eichentruhe | verschlossen | 30 Gold, Heiltrank x2, Schlüssel (rostig, alt)";

    #[test]
    fn reads_place_and_repairs_values() {
        let s = parse_scene_place(PLACE, "").unwrap();
        assert_eq!((s.name.as_str(), s.kind.as_str(), s.theme.as_str()), ("Die alte Gruft", "dungeon", "crypt"));
        assert_eq!((s.w, s.h, s.tint.as_str(), s.weather.as_str()), (80, 12, "night", "fog"));
        assert_eq!(s.description, "Kalter Stein. Es tropft.");
        let objects: Vec<_> = s.objects.iter().map(|o| (o.art.as_str(), o.count)).collect();
        assert_eq!(objects, [("gi:torch", 4), ("gi:sarcophagus", 2), ("", 1)]);
        assert_eq!(s.objects[2].note, "Er lügt: immer.");
        let c = &s.chests[0];
        assert_eq!((c.locked, c.art.as_str()), (true, "gi:locked-chest"));
        let items: Vec<_> = c.items.iter().map(|i| (i.name.as_str(), i.qty)).collect();
        assert_eq!(items, [("Gold", 30), ("Heiltrank", 2), ("Schlüssel (rostig, alt)", 1)]);
    }

    #[test]
    fn unknown_type_still_gives_a_map() {
        assert_eq!(pick_map("Kerker", "Lavahöhle", "").0, "cave");
        assert_eq!(pick_map("", "", "eine Taverne am Fluss"), ("tavern".into(), "tavern".into()));
        assert_eq!(pick_map("Quatsch", "", ""), ("dungeon".into(), "crypt".into()));
        assert_eq!(size("groß"), (48, 36));
        assert!(parse_scene_place("Gern! Hier ist deine Karte.", "").is_none());
    }

    #[test]
    fn merchants_in_most_villages() {
        let with = (0..1000).filter(|i| market("village", "ein Dorf", &format!("Ort {i}"))).count();
        assert!((720..=880).contains(&with), "{with}");
        assert!(!market("dungeon", "eine Gruft", "x") && market("dungeon", "Gruft mit Händler", "x"));
        let mut s = SceneSpec::default();
        parse_scene_beings("HÄNDLER: Bodo | Schmied | rußig | brummig | m", &mut s);
        assert_eq!((s.merchants[0].kind.as_str(), s.merchants[0].npc.name.as_str(), s.merchants[0].npc.gender), ("Schmied", "Bodo", "m"));
    }

    #[test]
    fn der_wunsch_geht_vor() {
        let mut asked = Vec::new();
        let answers = ["NAME: Moor des Fluches\nTYP: forest\nTHEMA: swamp\nOBJEKT: Schilf | 3", "MONSTER: Drache | 1"];
        let ask = |m: Vec<Message>, _| {
            asked.push(m);
            Ok(answers[asked.len() - 1].to_string())
        };
        let s = write_scene("eine alte Höhle", "Kapitel 2: Der Weg zum Sumpf", Some(("cave", "natural")), ask, |_, _, _| true).unwrap();
        assert_eq!((s.kind.as_str(), s.theme.as_str()), ("cave", "natural"));
        assert!(asked[0][0].content.contains("Vorrang") && asked[0][1].content.ends_with("Vorgabe: TYP: cave, THEMA: natural"));
        assert!(asked[0][1].content.find("Sumpf") < asked[0][1].content.find("Baue: eine alte Höhle"));
    }

    #[test]
    fn writes_scene_in_two_steps() {
        let mut answers = vec![
            "NPC: Ilse | graue Kutte | mürrisch | kennt den Geheimgang | Ruhe | w\nMONSTER: Skelett | 3 | klappernd | greift an\nMONSTER: 2x Ratte",
            PLACE,
            "Entschuldigung?",
        ];
        let s = write_scene("Gruft", "", None, |_, _| Ok(answers.pop().unwrap().into()), |_, _, _| true).unwrap();
        assert_eq!((s.npcs[0].name.as_str(), s.npcs[0].gender, s.npcs[0].goal.as_str()), ("Ilse", "f", "Ruhe"));
        let m: Vec<_> = s.monsters.iter().map(|m| (m.name.as_str(), m.count)).collect();
        assert_eq!(m, [("Skelett", 3), ("Ratte", 2)]);
        assert!(write_scene("x", "", None, |_, _| Ok(String::new()), |_, _, _| false).is_err());
    }
}
