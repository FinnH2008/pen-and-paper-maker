//! Zustand der Kampagne als serde-Typen, JSON-kompatibel zur Web-Version.
//! Sammlungen sind nach id geschlüsselt und behalten ihre Reihenfolge. Fremde Dateien immer über `migrate()` laden.
//! `extra` hält unbekannte Felder, damit beim Speichern nichts verloren geht.
use crate::data::terrain;
use crate::dice::RollResult;
use crate::util::{uid, COLORS};
use indexmap::IndexMap;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use serde_json::{Map, Value};

pub const VERSION: u32 = 1;
pub const MAX_MAP: usize = 80;
pub const LOG_MAX: usize = 1500;
pub const TEXT_MAX: usize = 4000;
/// Höchstgröße des gespeicherten Charakterbogens (bleibt unter der Netzgrenze für Aktionen).
pub const SHEET_MAX: usize = 60_000;
/// höchstens so viele Einträge in einer Kiste
pub const MAX_LOOT: usize = 100;
pub const MAX_LIBRARY: usize = 500;
pub const TINTS: [&str; 7] = ["day", "dusk", "night", "cave", "blood", "toxic", "neon"];
pub const WEATHER: [&str; 8] = ["none", "rain", "storm", "snow", "fog", "embers", "leaves", "stars"];
pub const FIELD_TYPES: [&str; 9] = ["num", "bar", "text", "long", "check", "pips", "select", "calc", "dice"];
pub const DRAW_KINDS: [&str; 5] = ["free", "line", "rect", "circle", "text"];

pub type Coll<T> = IndexMap<String, T>;
pub type Flags = IndexMap<String, bool>;
pub type Extra = Map<String, Value>;

fn zero(n: &u8) -> bool {
    *n == 0
}

fn zero_u(n: &u32) -> bool {
    *n == 0
}

fn zero_f(n: &f64) -> bool {
    *n == 0.0
}

fn no(b: &bool) -> bool {
    !*b
}

macro_rules! record {
    ($(#[$m:meta])* $name:ident { $($(#[$fm:meta])* $f:ident : $t:ty),* $(,)? }) => {
        $(#[$m])*
        #[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
        #[serde(default, rename_all = "camelCase")]
        pub struct $name { $($(#[$fm])* pub $f: $t),* }
    };
}
/// wie `record!`, aber mit eigenen Vorgabewerten.
macro_rules! record_with {
    ($(#[$m:meta])* $name:ident { $($(#[$fm:meta])* $f:ident : $t:ty = $d:expr),* $(,)? }) => {
        $(#[$m])*
        #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
        #[serde(default, rename_all = "camelCase")]
        pub struct $name { $($(#[$fm])* pub $f: $t),* }
        impl Default for $name {
            fn default() -> Self { $name { $($f: $d),* } }
        }
    };
}

record_with!(Campaign {
    v: u32 = VERSION,
    id: String = String::new(),
    name: String = String::new(),
    created: i64 = 0,
    updated: i64 = 0,
    /// true bei Spielersichten aus `view_for`.
    #[serde(skip_serializing_if = "no")] view: bool = false,
    settings: Settings = Settings::default(),
    system: System = System::default(),
    players: Coll<Player> = Coll::new(),
    chars: Coll<Char> = Coll::new(),
    scenes: Coll<Scene> = Coll::new(),
    /// für Spieler aktive Szene
    scene: String = String::new(),
    story: Story = Story::default(),
    handouts: Coll<Handout> = Coll::new(),
    notes: Coll<Note> = Coll::new(),
    tables: Coll<Table> = Coll::new(),
    combat: Combat = Combat::default(),
    audio: Audio = Audio::default(),
    log: Coll<LogEntry> = Coll::new(),
    journal: Coll<JournalEntry> = Coll::new(),
    #[serde(skip_serializing_if = "IndexMap::is_empty")] quests: Coll<Quest> = Coll::new(),
    vc: Coll<Vc> = Coll::new(),
    voice_fx: Coll<String> = Coll::new(),
    board: Coll<BoardKey> = Coll::new(),
    /// Vorratskammer der Spielleitung: selbst angelegte Gegenstände (nie in Spielersichten).
    #[serde(skip_serializing_if = "IndexMap::is_empty")] library: Coll<Item> = Coll::new(),
    /// offene Angebote zwischen Figuren (Weitergeben und Tauschen).
    #[serde(skip_serializing_if = "IndexMap::is_empty")] deals: Coll<Deal> = Coll::new(),
    /// Vorschläge der Spieler; jeder sieht nur seine eigenen.
    #[serde(skip_serializing_if = "IndexMap::is_empty")] proposals: Coll<Proposal> = Coll::new(),
    /// Atlas der Spielleitung: Lage der Karten, Ausgänge, Regionen.
    #[serde(skip_serializing_if = "crate::world::World::is_default")] world: crate::world::World = Default::default(),
    #[serde(flatten)] extra: Extra = Extra::new(),
});

record_with!(Settings {
    create_chars: bool = true,
    draw: bool = true,
    doors: bool = true,
    locked: bool = false,
    gm_rolls_hidden: bool = false,
    npc_chat: bool = true,
    /// Spieler dürfen ihren Bogen frei ändern (Standard: aus, siehe `pnp_rules::guard`)
    free_sheets: bool = false,
    #[serde(flatten)] extra: Extra = Extra::new(),
});

record!(System {
    #[serde(skip_serializing_if = "String::is_empty")] id: String,
    name: String,
    desc: String,
    fields: Vec<Field>,
    initiative: String,
    quick: Vec<String>,
    conditions: Vec<Condition>,
    #[serde(flatten)] extra: Extra,
});

record!(Field {
    id: String,
    key: String,
    name: String,
    group: String,
    #[serde(rename = "type")] kind: String,
    #[serde(skip_serializing_if = "Value::is_null")] def: Value,
    #[serde(skip_serializing_if = "Option::is_none")] formula: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")] roll: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")] max: Option<f64>,
    #[serde(skip_serializing_if = "Option::is_none")] color: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")] options: Option<Vec<String>>,
    #[serde(flatten)] extra: Extra,
});

record!(Condition {
    id: String,
    name: String,
    icon: String,
    color: String,
    #[serde(skip_serializing_if = "Option::is_none")] voice: Option<String>,
    #[serde(flatten)] extra: Extra,
});

record!(Player {
    id: String,
    name: String,
    color: String,
    #[serde(skip_serializing_if = "String::is_empty")] secret: String,
    online: bool,
    seen: i64,
    #[serde(flatten)] extra: Extra,
});

record_with!(Char {
    id: String = String::new(),
    name: String = "Neue Figur".into(),
    /// "pc" | "npc" | "monster"
    kind: String = "pc".into(),
    art: String = String::new(),
    color: String = COLORS[4].into(),
    owners: Flags = Flags::new(),
    desc: String = String::new(),
    #[serde(skip_serializing_if = "String::is_empty")] gm: String = String::new(),
    values: IndexMap<String, Value> = IndexMap::new(),
    items: Coll<Item> = Coll::new(),
    /// Charakterbogen der App (JSON); gehört dem Besitzer
    #[serde(skip_serializing_if = "String::is_empty")] sheet: String = String::new(),
    /// Entscheidungen der Spielleitung über eigene Zauber/Talente (JSON); setzt nur sie
    #[serde(skip_serializing_if = "String::is_empty")] grants: String = String::new(),
    shared: bool = false,
    #[serde(skip_serializing_if = "String::is_empty")] folder: String = String::new(),
    #[serde(skip_serializing_if = "Option::is_none")] ai: Option<Ai> = None,
    /// nur in Spielersichten: mit der Figur kann geredet werden.
    #[serde(skip_serializing_if = "no")] talk: bool = false,
    /// nur in Spielersichten: gekürzte fremde Figur.
    #[serde(skip_serializing_if = "no")] partial: bool = false,
    #[serde(flatten)] extra: Extra = Extra::new(),
});

record!(Ai {
    on: bool,
    persona: String,
    knows: String,
    goal: String,
    memory: String,
    /// Stimme aus `pnp-ai`, optional mit Tempo: "f2-tief@1.10"
    voice: String,
    voice_fx: String,
    /// Lebensgeschichte
    #[serde(skip_serializing_if = "String::is_empty")] story: String,
    /// "f", "m", "x" (egal); leer: noch nicht bestimmt
    #[serde(skip_serializing_if = "String::is_empty")] gender: String,
    /// "kind" | "jung" | "alt"; leer: erwachsen
    #[serde(skip_serializing_if = "String::is_empty")] age: String,
    /// Haltung zur Gruppe: "freundlich" | "misstrauisch" | "feindlich"; leer: neutral
    #[serde(skip_serializing_if = "String::is_empty")] attitude: String,
    /// zieht mit der Gruppe mit
    #[serde(skip_serializing_if = "no")] follow: bool,
});

record_with!(Item {
    id: String = String::new(),
    name: String = String::new(),
    qty: f64 = 1.0,
    art: String = String::new(),
    text: String = String::new(),
    roll: String = String::new(),
    /// "item" | "skill"
    cat: String = "item".into(),
    n: f64 = 0.0,
    /// Eigenschaften selbst angelegter Gegenstände
    #[serde(skip_serializing_if = "Option::is_none")] props: Option<ItemProps> = None,
});

record!(ItemProps {
    /// "waffe" | "ruestung" | "trank" | "wunder" | "gegenstand"
    kind: String,
    /// "gewoehnlich" | "ungewoehnlich" | "selten" | "einzigartig"
    rarity: String,
    level: u32,
    /// in Silber
    price: u32,
    effects: Vec<ItemEffect>,
    /// kg je Stück; ohne Angabe die Vorgabe aus [`crate::carry`]
    #[serde(skip_serializing_if = "Option::is_none")] weight: Option<f64>,
    /// Plätze je Stapel
    #[serde(skip_serializing_if = "Option::is_none")] slots: Option<u32>,
    /// Stück je Stapel (0 = Vorgabe)
    #[serde(skip_serializing_if = "zero_u")] stack: u32,
    /// als Tasche: zusätzliche Plätze
    #[serde(skip_serializing_if = "zero_u")] bag: u32,
    /// wer den Gegenstand benutzen oder anlegen darf; ohne Angabe jeder
    #[serde(skip_serializing_if = "Option::is_none")] need: Option<Need>,
    /// Verbrauchsgegenstand: der Wurf heilt
    #[serde(skip_serializing_if = "no")] heal: bool,
    /// Verbrauchsgegenstand: diese Zustände hebt er auf
    #[serde(skip_serializing_if = "Vec::is_empty")] cures: Vec<String>,
    /// verbraucht sich beim Benutzen (wie ein Trank)
    #[serde(skip_serializing_if = "no")] once: bool,
    /// "essen" | "trinken" | "benutzen"; leer = Tränke trinkt man, alles andere benutzt man
    #[serde(skip_serializing_if = "String::is_empty")] use_as: String,
    /// Wirkungen beim Benutzen, Anlegen oder Tragen
    #[serde(skip_serializing_if = "Vec::is_empty")] powers: Vec<Power>,
});

record!(Power {
    /// Auslöser: "nutzen" (essen, trinken, benutzen) | "anlegen" | "tragen"
    when: String,
    /// "zustand" | "entfernen" | "heilen" | "schaden" | "bonus"
    art: String,
    /// Zustand bzw. worauf der Bonus zählt ("attr:kra", "athletik", "angriff" …)
    #[serde(skip_serializing_if = "String::is_empty")] target: String,
    /// Würfelformel für Heilen und Schaden
    #[serde(skip_serializing_if = "String::is_empty")] formula: String,
    /// Stufe des Zustands bzw. Höhe des Bonus
    value: i32,
    /// Runden im Kampf; 0 = bis aufgehoben oder gerastet
    #[serde(skip_serializing_if = "zero_u")] rounds: u32,
    /// Rettungswurf dagegen: "zaeh" | "reflex" | "wille"
    #[serde(skip_serializing_if = "String::is_empty")] save: String,
    #[serde(skip_serializing_if = "zero_u")] dc: u32,
    /// Mitspieler sehen sie erst nach dem Benutzen oder wenn die Spielleitung sie enthüllt
    #[serde(skip_serializing_if = "no")] secret: bool,
});

impl Item {
    /// Womit man ihn auslöst: "essen" | "trinken" | "benutzen".
    pub fn verb(&self) -> &str {
        match self.props.as_ref() {
            Some(p) if p.use_as == "essen" || p.use_as == "trinken" => &p.use_as,
            Some(p) if p.use_as.is_empty() && p.kind == "trank" => "trinken",
            _ => "benutzen",
        }
    }

    pub fn powers(&self) -> &[Power] {
        self.props.as_ref().map_or(&[], |p| &p.powers)
    }

    /// Ist nach dem Benutzen ein Stück weg?
    pub fn used_up(&self) -> bool {
        self.props.as_ref().is_some_and(|p| p.kind == "trank" || p.once)
    }

    /// So, wie Mitspieler ihn sehen: ohne geheime Wirkungen.
    pub fn without_secrets(&self) -> Item {
        let mut i = self.clone();
        if let Some(p) = &mut i.props {
            p.powers.retain(|w| !w.secret);
        }
        i
    }
}

record!(Need {
    /// Klassen-ids (leer = alle)
    #[serde(skip_serializing_if = "Vec::is_empty")] classes: Vec<String>,
    /// Völker-ids (leer = alle)
    #[serde(skip_serializing_if = "Vec::is_empty")] ancestries: Vec<String>,
    /// Mindeststufe (0 = keine)
    #[serde(skip_serializing_if = "zero_u")] level: u32,
    /// Attribut ("kra", "ges", …), leer = keins
    #[serde(skip_serializing_if = "String::is_empty")] attr: String,
    /// Mindestwert des Attributs
    min: i32,
});

record!(Deal {
    id: String,
    /// Spieler-id, die den Handel begonnen hat
    from: String,
    /// zählt bei jeder Änderung; die Annahme muss denselben Stand nennen
    rev: u32,
    /// Figur, die gerade zustimmen muss
    turn: String,
    a: DealSide,
    b: DealSide,
    /// Kampfzug, in dem die Aktion bezahlt wurde
    #[serde(skip_serializing_if = "String::is_empty")] paid: String,
    n: f64,
});

record!(DealSide {
    char: String,
    /// Abbild der angebotenen Gegenstände (`qty` = angebotene Menge)
    items: Vec<Item>,
    silver: u32,
});

record!(ItemEffect {
    /// Ziel wie in pnp-rules ("rk", "angriff", …)
    z: String,
    w: i32,
});

record!(Proposal {
    id: String,
    /// Spieler-id
    from: String,
    char: String,
    item: Item,
    note: String,
    /// "open" | "ok" | "changed" | "no"
    status: String,
    comment: String,
    /// Fassung des Spielers, falls die Spielleitung geändert hat
    #[serde(skip_serializing_if = "Option::is_none")] original: Option<Item>,
    n: f64,
});

/// Arten eigener Gegenstände; die erste gilt, wenn nichts Gültiges angegeben ist.
pub const ITEM_KINDS_DEFAULT: [&str; 5] = ["gegenstand", "waffe", "ruestung", "trank", "wunder"];
pub const RARITIES: [&str; 4] = ["gewoehnlich", "ungewoehnlich", "selten", "einzigartig"];

record_with!(Scene {
    id: String = String::new(),
    name: String = "Neue Szene".into(),
    w: usize = 30,
    h: usize = 20,
    /// ein Zeichen je Zelle, siehe `data::terrain()`; `?` = verdeckt (nur in Sichten)
    rows: Vec<String> = Vec::new(),
    bg: Bg = Bg::default(),
    grid: Grid = Grid::default(),
    fog: Fog = Fog::default(),
    tint: String = "day".into(),
    weather: String = "none".into(),
    tokens: Coll<Token> = Coll::new(),
    draws: Coll<Draw> = Coll::new(),
    #[serde(flatten)] extra: Extra = Extra::new(),
});

record!(Bg { art: String, x: f64, y: f64, w: f64, h: f64 });
record_with!(Grid { on: bool = true, color: String = "#000000".into(), alpha: f64 = 0.25, unit: String = "m".into(), size: f64 = 1.5 });
record_with!(Fog {
    /// "off" | "manual" | "auto"
    mode: String = "off".into(),
    rows: Vec<String> = Vec::new(),
});

record_with!(Token {
    id: String = String::new(),
    /// "token" | "prop"
    layer: String = "token".into(),
    name: String = String::new(),
    art: String = String::new(),
    color: String = COLORS[8].into(),
    x: f64 = 0.5,
    y: f64 = 0.5,
    size: f64 = 1.0,
    rot: f64 = 0.0,
    flip: bool = false,
    char: String = String::new(),
    hidden: bool = false,
    locked: bool = false,
    conds: Flags = Flags::new(),
    light: f64 = 0.0,
    vision: f64 = 0.0,
    info: String = String::new(),
    #[serde(skip_serializing_if = "Option::is_none")] link: Option<Link> = None,
    /// Inhalt einer Kiste, eines Regals … (siehe `loot`); ohne ist es ein gewöhnlicher Gegenstand.
    #[serde(skip_serializing_if = "Option::is_none")] loot: Option<Loot> = None,
    z: f64 = 0.0,
    #[serde(flatten)] extra: Extra = Extra::new(),
});

record_with!(Loot {
    /// "closed" | "open" | "locked"
    state: String = "closed".into(),
    items: Coll<Item> = Coll::new(),
});

record!(Link {
    /// "scene" | "node" | "handout"
    t: String,
    id: String,
});

record!(Draw {
    id: String,
    by: String,
    kind: String,
    pts: Vec<f64>,
    color: String,
    width: f64,
    text: String,
    /// bool oder Farbe
    fill: Value,
});

record!(Story {
    nodes: Coll<Node>,
    start: String,
    current: String,
    shown: bool,
    vars: IndexMap<String, Value>,
    trail: Vec<String>,
    votes: IndexMap<String, String>,
    /// nur in Spielersichten: die sichtbare Story-Karte.
    #[serde(skip_serializing_if = "Option::is_none")] card: Option<Card>,
});

record_with!(Node {
    id: String = String::new(),
    title: String = "Neue Szene".into(),
    kind: String = "scene".into(),
    x: f64 = 0.0,
    y: f64 = 0.0,
    text: String = String::new(),
    gm: String = String::new(),
    art: String = String::new(),
    scene: String = String::new(),
    amb: String = String::new(),
    choices: Vec<Choice> = Vec::new(),
    fx: Vec<Fx> = Vec::new(),
    seen: bool = false,
    #[serde(flatten)] extra: Extra = Extra::new(),
});

record!(Choice { id: String, text: String, to: String, cond: Vec<Cond>, check: Option<Check>, fx: Vec<Fx> });
record!(Cond { v: String, op: String, val: Value });
record!(Check { formula: String, dc: f64, fail: String });
record!(Card { id: String, title: String, text: String, art: String, kind: String, choices: Vec<CardChoice> });
record!(CardChoice { id: String, text: String });

/// Effekt eines Story-Knotens oder einer Entscheidung.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "lowercase")]
pub enum Fx {
    Var { v: String, op: String, val: Value },
    Scene { id: String },
    Handout { id: String },
    Amb { id: String },
    Sfx { id: String },
    Item { name: String, art: String },
    Log { text: String },
}

/// Empfänger eines Handouts: "none", "all" oder { pid: true }.
#[derive(Debug, Clone, Default, PartialEq)]
pub enum Audience {
    #[default]
    None,
    All,
    Some(Flags),
}

impl Audience {
    pub fn includes(&self, pid: &str) -> bool {
        match self {
            Audience::All => true,
            Audience::Some(f) => f.get(pid) == Some(&true),
            Audience::None => false,
        }
    }
}

impl Serialize for Audience {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            Audience::None => s.serialize_str("none"),
            Audience::All => s.serialize_str("all"),
            Audience::Some(f) => f.serialize(s),
        }
    }
}

impl<'de> Deserialize<'de> for Audience {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        Ok(match Value::deserialize(d)? {
            Value::String(s) if s == "all" => Audience::All,
            Value::Object(o) => Audience::Some(o.into_iter().filter(|(_, v)| *v == Value::Bool(true)).map(|(k, _)| (k, true)).collect()),
            _ => Audience::None,
        })
    }
}

record!(Handout {
    id: String,
    title: String,
    text: String,
    art: String,
    /// fehlt in Spielersichten
    #[serde(skip_serializing_if = "Option::is_none")] to: Option<Audience>,
    n: f64,
});
record!(Note { id: String, title: String, text: String, n: f64 });
record!(Table { id: String, name: String, group: String, entries: String });
record!(Combat { on: bool, round: i64, turn: String, list: Coll<Combatant> });
record!(Combatant {
    id: String, name: String, init: Option<f64>, art: String, color: String, char: String, token: String, hidden: bool,
    /// Zugzustand (setzt der Kampf in pnp-rules): übrige Aktionen, Reaktion, Angriffe in diesem Zug, Schild oben
    #[serde(skip_serializing_if = "zero")] actions: u8,
    #[serde(skip_serializing_if = "no")] reaction: bool,
    #[serde(skip_serializing_if = "zero")] attacks: u8,
    #[serde(skip_serializing_if = "no")] shield: bool,
    /// Felder je Aktion (0 = keine Grenze) und schon bezahlte, noch nicht gegangene Felder
    #[serde(skip_serializing_if = "zero")] speed: u8,
    #[serde(skip_serializing_if = "zero_f")] steps: f64,
});
record!(Audio { amb: IndexMap<String, f64>, music: Option<Music> });
record!(Music { asset: String, name: String, vol: f64, #[serde(rename = "loop")] looped: bool, at: f64, on: bool });

record!(LogEntry {
    id: String,
    /// laufende Nummer
    n: i64,
    at: i64,
    /// "chat" | "roll" | "sys" | "story" | "table"
    #[serde(rename = "type")] kind: String,
    /// pid oder "gm"
    from: String,
    name: String,
    color: String,
    /// Figur (cid), als die gesprochen wird
    #[serde(rename = "as")] as_char: String,
    text: String,
    /// Flüstern; None = alle
    to: Option<Flags>,
    hidden: bool,
    #[serde(skip_serializing_if = "no")] emote: bool,
    #[serde(skip_serializing_if = "Option::is_none")] roll: Option<RollResult>,
    #[serde(skip_serializing_if = "String::is_empty")] to_npc: String,
    /// worauf „Zeigen“ führt (Gegenstände: wer sie bekam bzw. wo sie liegen)
    #[serde(skip_serializing_if = "Option::is_none")] show: Option<Place>,
});

record!(Place {
    /// Figur, die etwas bekommen hat
    #[serde(skip_serializing_if = "String::is_empty")] char: String,
    /// Karte und Gegenstand darauf, dazu die Stelle
    #[serde(skip_serializing_if = "String::is_empty")] scene: String,
    #[serde(skip_serializing_if = "String::is_empty")] token: String,
    x: f64,
    y: f64,
});

record!(JournalEntry {
    id: String, n: f64, at: i64, title: String, text: String, until: i64, shared: bool,
    /// pid der Person, die den Eintrag schrieb; leer = Spielleitung
    #[serde(skip_serializing_if = "String::is_empty")] by: String,
});
record!(Quest {
    id: String,
    n: f64,
    title: String,
    text: String,
    reward: String,
    /// Notiz der Spielleitung; fehlt in Spielersichten
    #[serde(skip_serializing_if = "String::is_empty")] gm: String,
    /// "open" | "done" | "failed"
    state: String,
    shared: bool,
    steps: Vec<Step>,
    /// id der Figur, die die Aufgabe im Gespräch vergeben hat
    #[serde(skip_serializing_if = "String::is_empty")] by: String,
});
record!(Step {
    text: String,
    done: bool,
    /// noch geheim; fehlt in Spielersichten
    #[serde(skip_serializing_if = "no")] hidden: bool,
});
record!(Vc { peer: String, muted: bool });
record!(BoardKey { id: String, name: String, icon: String, sfx: String, asset: String, vol: f64, n: f64 });

// ───────────── Neue Einträge ─────────────

/// Bringt Zeilen auf w × h; Zeichen, die `ok` nicht erfüllen, werden zu `fill`.
pub fn fit_rows<S: AsRef<str>>(rows: &[S], w: usize, h: usize, fill: char, ok: impl Fn(char) -> bool) -> Vec<String> {
    (0..h)
        .map(|y| {
            let mut r = rows.get(y).map(|r| r.as_ref().chars()).into_iter().flatten();
            (0..w).map(|_| r.next().filter(|c| ok(*c)).unwrap_or(fill)).collect()
        })
        .collect()
}

pub(crate) fn fit_fog(rows: &[String], w: usize, h: usize) -> Vec<String> {
    fit_rows(rows, w, h, '0', |c| c == '1')
}

pub(crate) fn fit_terrain(rows: &[String], w: usize, h: usize, fill: char) -> Vec<String> {
    fit_rows(rows, w, h, fill, |c| terrain().contains_key(&c))
}

impl Scene {
    /// Leere Szene, gefüllt mit dem Gelände `fill`.
    pub fn new(w: usize, h: usize, fill: char) -> Scene {
        let w = w.clamp(1, MAX_MAP);
        let h = h.clamp(1, MAX_MAP);
        let fill = if terrain().contains_key(&fill) { fill } else { 'g' };
        Scene {
            id: uid("s", 10),
            w,
            h,
            rows: fit_terrain(&[], w, h, fill),
            bg: Bg { w: w as f64, h: h as f64, ..Bg::default() },
            fog: Fog { rows: fit_fog(&[], w, h), ..Fog::default() },
            ..Scene::default()
        }
    }
}

impl Token {
    pub fn new() -> Token {
        Token { id: uid("t", 10), ..Token::default() }
    }
}

impl Char {
    pub fn new() -> Char {
        Char { id: uid("c", 10), ..Char::default() }
    }
}

impl Node {
    pub fn new() -> Node {
        Node { id: uid("n", 10), ..Node::default() }
    }
}

pub fn minimal_system() -> System {
    let field = |id: &str, name: &str, kind: &str, def: Value| Field {
        id: id.into(),
        key: id.into(),
        name: name.into(),
        group: "Werte".into(),
        kind: kind.into(),
        def,
        ..Field::default()
    };
    let mut hp = field("hp", "Lebenspunkte", "bar", Value::from(10));
    hp.max = Some(10.0);
    hp.color = Some("#e5533d".into());
    System {
        name: "Frei".into(),
        desc: "Schlichtes Regelwerk: Lebenspunkte, Notizen und Würfel.".into(),
        fields: vec![hp, field("notizen", "Notizen", "long", Value::from(""))],
        initiative: "1d20".into(),
        quick: ["1d20", "1d6", "2d6", "1d100"].map(String::from).to_vec(),
        ..System::default()
    }
}

/// Neue Kampagne mit einer leeren Szene. `system = None` nimmt das schlichte Regelwerk.
pub fn new_campaign(name: &str, system: Option<System>) -> Campaign {
    let now = crate::util::now_ms();
    let mut scene = Scene::new(30, 20, 'g');
    scene.name = "Erste Szene".into();
    Campaign {
        id: uid("k", 10),
        name: if name.is_empty() { "Neue Kampagne".into() } else { name.into() },
        created: now,
        updated: now,
        system: system.unwrap_or_else(minimal_system),
        scene: scene.id.clone(),
        scenes: Coll::from([(scene.id.clone(), scene)]),
        ..Campaign::default()
    }
}

/// Hängt einen Log-Eintrag an (laufende Nummer, höchstens `LOG_MAX`) und gibt seine id und Nummer zurück.
pub fn add_log(state: &mut Campaign, mut entry: LogEntry, now: i64) -> (String, i64) {
    let mut n = state.log.values().map(|e| e.n).max().unwrap_or(0).max(0);
    n = state.journal.values().map(|j| j.until).fold(n, i64::max);
    entry.id = uid("l", 10);
    entry.n = n + 1;
    entry.at = now;
    if entry.kind.is_empty() {
        entry.kind = "chat".into();
    }
    if entry.from.is_empty() {
        entry.from = "gm".into();
    }
    entry.text = crate::util::cut(&entry.text, TEXT_MAX);
    let out = (entry.id.clone(), entry.n);
    state.log.insert(entry.id.clone(), entry);
    trim_log(&mut state.log);
    out
}

pub(crate) fn trim_log(log: &mut Coll<LogEntry>) {
    if log.len() > LOG_MAX {
        let mut ns: Vec<(i64, String)> = log.values().map(|e| (e.n, e.id.clone())).collect();
        ns.sort_by_key(|e| e.0);
        let gone: std::collections::HashSet<String> = ns.into_iter().take(log.len() - LOG_MAX).map(|e| e.1).collect();
        log.retain(|k, _| !gone.contains(k));
    }
}

/// Ablaufzeiten befristeter Stimmfilter (ms) in `Campaign::extra`; Mitspieler bekommen sie nicht.
const VOICE_UNTIL: &str = "voiceUntil";

/// Legt einen Stimmfilter auf eine Person (`""` hebt ihn auf), `secs` > 0 befristet ihn.
pub fn set_voice_fx(state: &mut Campaign, id: &str, effect: &str, secs: u32, now: i64) {
    let mut until = state.extra.get(VOICE_UNTIL).and_then(|v| v.as_object().cloned()).unwrap_or_default();
    until.remove(id);
    if effect.is_empty() {
        state.voice_fx.shift_remove(id);
    } else {
        state.voice_fx.insert(id.to_string(), effect.to_string());
        if secs > 0 {
            until.insert(id.to_string(), (now + i64::from(secs.min(86_400)) * 1000).into());
        }
    }
    if until.is_empty() {
        state.extra.remove(VOICE_UNTIL);
    } else {
        state.extra.insert(VOICE_UNTIL.to_string(), until.into());
    }
}

/// Wann der Filter dieser Person ausläuft (ms); `None` = unbefristet oder keiner.
pub fn voice_until(state: &Campaign, id: &str) -> Option<i64> {
    state.extra.get(VOICE_UNTIL)?.get(id)?.as_i64()
}

/// Wessen befristeter Filter abgelaufen ist.
pub fn expired_voices(state: &Campaign, now: i64) -> Vec<String> {
    let until = state.extra.get(VOICE_UNTIL).and_then(|v| v.as_object());
    until.into_iter().flatten().filter(|(_, t)| t.as_i64().is_none_or(|t| t <= now)).map(|(id, _)| id.clone()).collect()
}

/// Wirksamer Stimmfilter: von der GM gesetzt, sonst durch einen Zustand auf einer eigenen Figur der aktiven Szene.
pub fn voice_effect_for(state: &Campaign, id: &str) -> String {
    if let Some(fx) = state.voice_fx.get(id).filter(|f| !f.is_empty()) {
        return fx.clone();
    }
    for t in state.scenes.get(&state.scene).into_iter().flat_map(|s| s.tokens.values()) {
        if state.chars.get(&t.char).and_then(|c| c.owners.get(id)) != Some(&true) {
            continue;
        }
        let voice = state.system.conditions.iter().find_map(|c| c.voice.as_ref().filter(|v| !v.is_empty() && t.conds.get(&c.id) == Some(&true)));
        if let Some(v) = voice {
            return v.clone();
        }
    }
    String::new()
}
