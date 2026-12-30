//! Angeforderte Proben: Daten und Spielersicht. Gewürfelt und gerechnet wird in `pnp_rules::probe`.
//! Sie stehen in `Campaign.extra`; `view_for` gibt Spielern nur das, was hier freigegeben wird.
use crate::state::{Campaign, Extra};
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// `extra`: Liste der [`Probe`]n.
pub const KEY: &str = "proben";
/// `extra`: Schlösser und Fallen (nur Spielleitung), Schlüssel → [`Lock`].
pub const LOCKS: &str = "schloesser";
/// nur in Spielersichten: Kennungen sichtbarer Gegenstände, die als Falle zu erkennen sind.
pub const TRAPS: &str = "fallen";

/// Was bei einem Erfolg geschieht.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Goal {
    /// "tuer" | "kiste" | "falle" | "entdecken" | "ausloesen" (Rettungswurf gegen eine Falle) | "vorhaben" (`token`)
    pub art: String,
    pub scene: String,
    pub x: i64,
    pub y: i64,
    pub token: String,
    /// bei "ausloesen": Schadensformel und Zustand der zugeschnappten Falle
    #[serde(skip_serializing_if = "String::is_empty")]
    pub damage: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub cond: String,
}

/// Ergebnis einer Figur.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Outcome {
    /// gezählter Würfel (0 = für diese Sicht geheim)
    pub die: u8,
    /// zweiter Würfel bei Vorteil (0 = keiner)
    pub other: u8,
    pub bonus: i32,
    pub total: i32,
    /// Zielwert bzw. Gesamtwurf des Gegners (0 = geheim oder ohne)
    pub dc: i32,
    /// 0 kritischer Fehlschlag … 3 kritischer Erfolg; None = geheim oder ohne Zielwert
    pub degree: Option<u8>,
    /// woher der Bonus kommt
    pub parts: Vec<(String, i32)>,
    /// eingesetzte Fähigkeiten
    pub used: Vec<String>,
    /// laufende Nummer (ändert sich beim Wiederholen)
    pub n: u32,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Probe {
    pub id: String,
    /// Grund, z. B. „Schloss knacken“
    pub reason: String,
    /// "fertigkeit" | "rettung" | "attribut" | "wahrnehmung"
    pub kind: String,
    /// Fertigkeits-id, "zaeh"/"reflex"/"wille" oder Attributskürzel
    pub what: String,
    /// Lage, für die Fähigkeiten von selbst gelten (z. B. "klettern")
    pub tag: String,
    pub dc: Option<i32>,
    /// Zielwert bleibt geheim
    pub secret: bool,
    /// Ergebnis sieht nur die Spielleitung
    pub blind: bool,
    pub chars: Vec<String>,
    pub results: IndexMap<String, Outcome>,
    /// Gegner einer vergleichenden Probe (Figur), sein Name und womit er dagegenhält
    pub vs: String,
    pub vs_name: String,
    pub vs_what: String,
    /// Wurf des Gegners (einmal je Probe)
    pub vs_total: Option<i32>,
    pub goal: Option<Goal>,
    /// die Folgen sind nicht zurückzunehmen: kein zweiter Wurf
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub once: bool,
    /// wer sie begonnen hat ("gm" oder Spieler-id)
    pub by: String,
}

impl Probe {
    pub fn pending(&self, cid: &str) -> bool {
        self.chars.iter().any(|c| c == cid) && !self.results.contains_key(cid)
    }

    pub fn done(&self) -> bool {
        self.chars.iter().all(|c| self.results.contains_key(c))
    }
}

/// Schloss oder Falle: Zielwerte und wer es schon versucht hat.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Lock {
    /// Zielwert zum Knacken bzw. Entschärfen; 0 = passend zur Stufe
    pub pick: i32,
    /// Zielwert zum Aufbrechen; 0 = passend zur Stufe
    pub force: i32,
    pub trap: bool,
    /// Schaden der Falle (leer = 2W6, "0" = keiner)
    pub damage: String,
    /// Falle löst beim Betreten nicht aus
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub off: bool,
    /// Rettungswurf beim Auslösen: "reflex" | "zaeh" | "wille", leer = keiner
    #[serde(skip_serializing_if = "String::is_empty")]
    pub save: String,
    /// Zielwert des Rettungswurfs; 0 = passend zur Stufe
    pub save_dc: i32,
    /// Zustand, den die Falle hinterlässt (Kennung), leer = keiner
    #[serde(skip_serializing_if = "String::is_empty")]
    pub cond: String,
    /// "figur:methode"
    pub tried: Vec<String>,
}

pub fn list(state: &Campaign) -> Vec<Probe> {
    state.extra.get(KEY).and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default()
}

pub fn locks(state: &Campaign) -> IndexMap<String, Lock> {
    state.extra.get(LOCKS).and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default()
}

/// Schlüssel einer Tür in `schloesser`.
pub fn door_key(scene: &str, x: i64, y: i64) -> String {
    format!("{scene}:{x}:{y}")
}

/// Kennungen der Fallen, die in dieser Sicht sichtbar sind (beim Gastgeber alle).
pub fn traps(state: &Campaign) -> Vec<String> {
    if state.view {
        return state.extra.get(TRAPS).and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default();
    }
    locks(state).into_iter().filter(|(_, l)| l.trap).map(|(k, _)| k).collect()
}

/// Was der Spieler `pid` von den Proben sieht; `visible` sind die Kennungen seiner Gegenstände auf der Karte.
pub(crate) fn view(state: &Campaign, pid: &str, visible: &[&str]) -> Extra {
    let mine = |cid: &str| state.chars.get(cid).and_then(|c| c.owners.get(pid)) == Some(&true);
    let mut out = Extra::new();
    let shown: Vec<Probe> = list(state)
        .into_iter()
        // verdeckte Proben anderer gehen niemanden an
        .filter(|p| !p.blind || p.chars.iter().any(|c| mine(c)))
        .map(|mut p| {
            p.goal = None;
            p.vs.clear();
            if p.blind {
                p.chars.retain(|c| mine(c));
                p.results.retain(|c, _| mine(c));
            }
            if p.secret || p.blind {
                p.dc = None;
                p.vs_total = None;
            }
            for o in p.results.values_mut() {
                if p.blind {
                    *o = Outcome { n: o.n, ..Outcome::default() };
                } else if p.secret {
                    o.dc = 0;
                }
            }
            p
        })
        .collect();
    if !shown.is_empty() {
        out.insert(KEY.into(), serde_json::to_value(shown).unwrap_or(Value::Null));
    }
    let known: Vec<String> = locks(state).into_iter().filter(|(k, l)| l.trap && visible.contains(&k.as_str())).map(|(k, _)| k).collect();
    if !known.is_empty() {
        out.insert(TRAPS.into(), serde_json::to_value(known).unwrap_or(Value::Null));
    }
    out
}
