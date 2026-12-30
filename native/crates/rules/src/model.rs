//! Datentypen der Regelbausteine. Dasselbe Format gilt für mitgelieferte JSON-Dateien und eigene Inhalte.
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

/// Die sechs Attribute; ihr Wert ist zugleich der Bonus auf den Wurf.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize, Default)]
#[serde(rename_all = "lowercase")]
pub enum Attr {
    #[default]
    Kra,
    Ges,
    Zae,
    Ver,
    Gsp,
    Aus,
}

impl Attr {
    pub const ALL: [Attr; 6] = [Attr::Kra, Attr::Ges, Attr::Zae, Attr::Ver, Attr::Gsp, Attr::Aus];
    pub fn key(self) -> &'static str {
        ["kra", "ges", "zae", "ver", "gsp", "aus"][self as usize]
    }
    pub fn name(self) -> &'static str {
        ["Kraft", "Geschick", "Zähigkeit", "Verstand", "Gespür", "Ausstrahlung"][self as usize]
    }
}

/// Maschinenlesbarer Bonus. `target` z. B. `lp`, `lp_stufe`, `tempo`, `rk`, `angriff`, `schaden`,
/// `zaeh`, `reflex`, `wille`, `wahrnehmung`, `initiative`, Fertigkeits-id, `ueben:<fertigkeit>`,
/// `wahlfertigkeit`, `resistenz:<element>`; in Zuständen auch `alles`, `aktionen`, `attr:<attribut>`.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Effect {
    #[serde(rename = "z")]
    pub target: String,
    #[serde(rename = "w")]
    pub value: i32,
    /// "" | "status" | "umstand" | "gegenstand"
    #[serde(rename = "art", default, skip_serializing_if = "String::is_empty")]
    pub kind: String,
}

impl Effect {
    pub fn new(target: &str, value: i32) -> Self {
        Effect { target: target.into(), value, kind: String::new() }
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum FeatKind {
    Volk,
    Klasse,
    Fertigkeit,
    #[default]
    Allgemein,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Feat {
    pub id: String,
    pub name: String,
    pub kind: FeatKind,
    /// Volks-, Klassen- oder Fertigkeits-id; "*" = für alle
    pub owner: String,
    /// Mindeststufe
    pub level: u8,
    /// "" (passiv) | "1" | "2" | "3" | "R" (Reaktion) | "F" (frei)
    pub actions: String,
    pub text: String,
    pub effects: Vec<Effect>,
    /// was die App selbst anwendet (siehe `talent`)
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub wirkungen: Vec<crate::talent::Wirkung>,
    pub repeatable: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Heritage {
    pub id: String,
    pub name: String,
    pub text: String,
    pub effects: Vec<Effect>,
}

/// Ein Volk mit Erbe und Volkstalenten.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Ancestry {
    pub id: String,
    pub name: String,
    pub text: String,
    pub hp: i32,
    /// Tempo in Feldern
    pub speed: i32,
    /// feste Attributsstärke (Kürzel) oder "" = zwei freie
    pub boost: String,
    /// Schwäche (Kürzel) oder ""
    pub flaw: String,
    pub senses: String,
    pub heritages: Vec<Heritage>,
    pub feats: Vec<Feat>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Background {
    pub id: String,
    pub name: String,
    pub text: String,
    /// zwei Attribute, eines davon wird gewählt
    pub boosts: Vec<Attr>,
    pub skill: String,
    /// Wissensgebiet (freier Text)
    pub lore: String,
    /// id eines Fertigkeitstalents, das man geschenkt bekommt
    pub feat: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Casting {
    /// "arkan" | "heilig" | "seele" | "natur"
    pub tradition: String,
    pub attr: Attr,
    /// volle Zauberplätze nach Rang
    pub slots: bool,
    /// Fokuspunkte
    pub focus: u8,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Feature {
    pub level: u8,
    pub name: String,
    pub text: String,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub wirkungen: Vec<crate::talent::Wirkung>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Class {
    pub id: String,
    pub name: String,
    pub text: String,
    pub hp: i32,
    /// mögliche Schlüsselattribute
    pub key: Vec<Attr>,
    /// fest geübte Fertigkeiten
    pub skills: Vec<String>,
    pub free_skills: u8,
    /// schwerste geübte Rüstung: keine | leicht | mittel | schwer
    pub armor: String,
    /// einfach | krieg
    pub weapons: String,
    /// Startausrüstung (ids)
    pub kit: Vec<String>,
    /// Übungsgrad-Verläufe: Schlüssel (wahr, zaeh, reflex, wille, angriff, ruestung, sg, zauber) -> [[Stufe, Rang]]
    pub prof: IndexMap<String, Vec<[u8; 2]>>,
    pub features: Vec<Feature>,
    pub feats: Vec<Feat>,
    pub casting: Option<Casting>,
    /// Fertigkeitstalent und -steigerung auf jeder Stufe
    pub skill_every_level: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Skill {
    pub id: String,
    pub name: String,
    pub attr: Attr,
    pub text: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Weapon {
    pub id: String,
    pub name: String,
    pub damage: String,
    pub damage_type: String,
    pub category: String,
    pub hands: u8,
    /// Felder; 0 = Nahkampf
    pub range: u16,
    pub traits: Vec<String>,
    /// in Silber
    pub price: u32,
    pub level: u8,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Armor {
    pub id: String,
    pub name: String,
    /// keine | leicht | mittel | schwer | schild
    pub category: String,
    pub ac: i32,
    pub dex_cap: i32,
    pub str_req: i32,
    pub speed_penalty: i32,
    pub price: u32,
    pub text: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Gear {
    pub id: String,
    pub name: String,
    pub price: u32,
    pub kind: String,
    pub level: u8,
    pub text: String,
    pub effects: Vec<Effect>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Equipment {
    pub weapons: Vec<Weapon>,
    pub armors: Vec<Armor>,
    pub gear: Vec<Gear>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Rarity {
    #[default]
    Gewoehnlich,
    Ungewoehnlich,
    Selten,
    Einzigartig,
}

/// Selbst angelegter Gegenstand. Bild hochladen/zuschneiden macht die App; hier steht nur die Kennung.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct CustomItem {
    pub name: String,
    /// waffe | ruestung | trank | wunder | gegenstand
    pub kind: String,
    pub rarity: Rarity,
    pub level: u8,
    pub price: u32,
    pub text: String,
    /// Würfelformel (Schaden oder Wirkung), darf leer sein
    pub damage: String,
    pub effects: Vec<Effect>,
    /// Asset-Kennung eines eigenen Bildes
    pub image: String,
    pub icon: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ConditionDef {
    pub id: String,
    pub name: String,
    pub color: String,
    pub icon: String,
    /// hat eine Stufe (Wirkung × Stufe)
    pub valued: bool,
    /// Stufe sinkt am Zugende um 1
    pub decays: bool,
    pub effects: Vec<Effect>,
    pub text: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ActionDef {
    pub id: String,
    pub name: String,
    /// "1" | "2" | "3" | "R" | "F"
    pub cost: String,
    pub category: String,
    /// Fertigkeits-id, "wahrnehmung" oder ""
    pub skill: String,
    pub text: String,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Element {
    pub id: String,
    pub name: String,
    pub color: String,
    /// Vorsilben für Zaubernamen
    pub prefixes: Vec<String>,
    pub traditions: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Form {
    pub id: String,
    pub name: String,
    /// Kostenfaktor in Prozent
    pub factor: u32,
    pub area: bool,
    /// erzwungene Reichweite (z. B. "selbst") oder ""
    pub fixed_range: String,
    pub text: String,
    pub suffixes: Vec<String>,
}

/// Wirkungsart der Zauberschmiede. `formula`/`text` kennen {s} {2s} {4s} {5s} {8s} {10s} {s+3} {v} {W} {E}.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct EffectKind {
    pub id: String,
    pub name: String,
    /// Punkte je Stärke
    pub cost: u32,
    pub formula: String,
    pub text: String,
    /// Rettungswurf sinnvoll
    pub save: bool,
    /// Dauer verteuert die Wirkung
    pub lasting: bool,
}
