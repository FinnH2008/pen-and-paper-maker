//! Feste Daten (Gelände, Regelwerke, Tabellen, Beispielabenteuer), erzeugt von tools/export-data.mjs.
use crate::state::{Campaign, System, Table};
use crate::util::{now_ms, uid};
use indexmap::IndexMap;
use serde::Deserialize;
use std::sync::LazyLock;

/// Gelände: ein Zeichen pro Kartenzelle.
#[derive(Debug, Deserialize, Default)]
#[serde(default)]
pub struct Terrain {
    pub name: String,
    pub group: String,
    /// Texturart
    pub tex: String,
    /// Grundfarbe, dunkler, heller
    pub c: [String; 3],
    /// höhere Werte überlappen niedrigere
    pub order: i32,
    /// organischer Rand
    pub soft: bool,
    /// versperrt Sicht und Weg
    pub blocks: bool,
    /// versperrt nur den Weg
    pub solid: bool,
    /// "closed" | "open" | "locked"
    pub door: Option<String>,
    pub glow: Option<String>,
}

pub const TERRAIN_GROUPS: [&str; 5] = ["Natur", "Gebäude", "Mauern", "Zukunft", "Basis"];

static TERRAIN: LazyLock<IndexMap<char, Terrain>> = LazyLock::new(|| serde_json::from_str(include_str!("../data/terrain.json")).expect("terrain.json"));
static SYSTEMS: LazyLock<Vec<System>> = LazyLock::new(|| serde_json::from_str(include_str!("../data/systems.json")).expect("systems.json"));
static TABLES: LazyLock<Vec<Table>> = LazyLock::new(|| {
    let mut list: Vec<Table> = serde_json::from_str(include_str!("../data/tables.json")).expect("tables.json");
    list.extend(plain_tables(include_str!("../data/tables-mehr.txt")));
    list
});

/// Format der Zusatzvorlagen: `# Gruppe | Name | id`, darunter ein Eintrag je Zeile.
fn plain_tables(text: &str) -> Vec<Table> {
    let mut list: Vec<Table> = Vec::new();
    for line in text.lines().map(str::trim).filter(|l| !l.is_empty()) {
        if let Some(head) = line.strip_prefix("# ") {
            let mut parts = head.split('|').map(str::trim);
            let (Some(group), Some(name), Some(id)) = (parts.next(), parts.next(), parts.next()) else { panic!("tables-mehr.txt: {line}") };
            list.push(Table { id: id.into(), name: name.into(), group: group.into(), entries: String::new() });
        } else {
            let t = list.last_mut().expect("tables-mehr.txt beginnt ohne Kopfzeile");
            if !t.entries.is_empty() {
                t.entries.push('\n');
            }
            t.entries.push_str(line);
        }
    }
    list
}
static DEMO: LazyLock<Campaign> = LazyLock::new(|| {
    crate::migrate::migrate(&serde_json::from_str(include_str!("../data/demo.json")).expect("demo.json")).expect("demo.json")
});

/// Alle Geländearten in der Reihenfolge der Palette.
pub fn terrain() -> &'static IndexMap<char, Terrain> {
    &TERRAIN
}

pub fn is_blocking(ch: char) -> bool {
    terrain().get(&ch).is_some_and(|t| t.blocks)
}

pub fn is_walkable(ch: char) -> bool {
    terrain().get(&ch).is_some_and(|t| !t.blocks && !t.solid)
}

/// Mitgelieferte Regelwerke.
pub fn systems() -> &'static [System] {
    &SYSTEMS
}

pub fn system(id: &str) -> Option<&'static System> {
    systems().iter().find(|s| s.id == id)
}

/// Mitgelieferte Zufallstabellen.
pub fn tables() -> &'static [Table] {
    &TABLES
}

/// Das Beispielabenteuer „Die Glocke im Krähenmoor“ als neue Kampagne.
pub fn demo_campaign() -> Campaign {
    let mut c = DEMO.clone();
    let now = now_ms();
    c.id = uid("k", 10);
    c.created = now;
    c.updated = now;
    for j in c.journal.values_mut() {
        j.at = now;
    }
    c
}
