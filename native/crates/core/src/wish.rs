//! Freie Spieleraktionen („Vorhaben“): Jemand sagt, was seine Figur tut; die Spielleitung bestätigt, gewürfelt
//! wird wie bei jeder Probe. Geändert wird in `pnp_rules::wish`. Die Folgen ([`PLANS`]) kennt nur die Spielleitung.
use crate::state::Campaign;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use serde_json::Value;

/// `extra`: Liste der [`Wish`].
pub const KEY: &str = "vorhaben";
/// `extra`: Vorhaben-Kennung → Folgen (nur Spielleitung, nie in Spielersichten).
pub const PLANS: &str = "vorhabenPlaene";

/// Wartet auf die Spielleitung.
pub const OPEN: &str = "offen";
/// Die Probe liegt bei der Figur.
pub const ROLL: &str = "wuerfeln";
/// Ohne Probe angenommen, die Folgen stehen noch aus.
pub const READY: &str = "bereit";
pub const DONE: &str = "fertig";
pub const REFUSED: &str = "abgelehnt";

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Wish {
    pub id: String,
    /// wer es gesagt hat: Spieler-id oder "gm"
    pub by: String,
    /// die handelnde Figur
    pub char: String,
    pub text: String,
    pub scene: String,
    /// angeklicktes Ziel: Spielstein …
    #[serde(skip_serializing_if = "String::is_empty")]
    pub token: String,
    /// … oder Feld (Tür, leere Stelle)
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cell: Option<(i64, i64)>,
    pub status: String,
    #[serde(skip_serializing_if = "String::is_empty")]
    pub probe: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub success: Option<bool>,
    /// was geschehen ist, für alle
    #[serde(skip_serializing_if = "String::is_empty")]
    pub result: String,
    /// laufende Nummer
    pub n: u32,
}

impl Wish {
    pub fn settled(&self) -> bool {
        self.status == DONE || self.status == REFUSED
    }
}

pub fn list(state: &Campaign) -> Vec<Wish> {
    state.extra.get(KEY).and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default()
}

pub fn plans(state: &Campaign) -> IndexMap<String, Value> {
    state.extra.get(PLANS).and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default()
}

/// Was `pid` sieht: das Eigene ganz, von Helden der anderen nur, was sie tun – ohne Ziel.
pub(crate) fn view(state: &Campaign, pid: &str) -> Option<Value> {
    let shown: Vec<Wish> = list(state)
        .into_iter()
        .filter_map(|mut w| {
            let ch = state.chars.get(&w.char)?;
            if w.by == pid || ch.owners.get(pid) == Some(&true) {
                return Some(w);
            }
            // was die Spielleitung selbst tun lässt, bleibt bis zum Ergebnis bei ihr
            let public = ch.kind == "pc" && (w.by != "gm" || w.status == DONE) && w.status != REFUSED;
            (w.token, w.cell) = (String::new(), None);
            public.then_some(w)
        })
        .collect();
    (!shown.is_empty()).then(|| serde_json::to_value(shown).unwrap_or(Value::Null))
}
