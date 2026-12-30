//! Zurufe und Tagesablauf vom Modell schreiben lassen: eine Figur nach der anderen, nur wenn es gerade nichts
//! Wichtigeres tut. Neu erschaffene Figuren stellen sich von selbst an, die übrigen auf Wunsch.
use super::life_data::{self as data, NpcLife};
use super::{around, walk};
use pnp_core::Campaign;
use serde_json::Value;
use std::collections::{BTreeSet, VecDeque};

/// Was das Modell dafür wissen darf – nichts Geheimes.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct LifeJob {
    /// leer: Entwurf für das offene Fenster
    pub cid: String,
    pub name: String,
    pub desc: String,
    pub persona: String,
    pub place: String,
}

#[derive(Default)]
pub struct Scribe {
    /// schon bekannte Figuren; `None`: noch nicht hingesehen
    known: Option<BTreeSet<String>>,
    queue: VecDeque<String>,
    pub(super) busy: Option<String>,
    /// Stand, bei dem zuletzt hingesehen wurde
    rev: u64,
}

/// Figuren, die reden können und noch keine eigenen Zurufe haben
pub fn lacking(state: &Campaign) -> Vec<String> {
    let own = state.chars.values().filter(|c| c.kind == "npc" && c.ai.is_some() && data::npc(c).rufe.is_empty());
    own.map(|c| c.id.clone()).collect()
}

pub fn job(state: &Campaign, cid: &str) -> Option<LifeJob> {
    let ch = state.chars.get(cid)?;
    let sid = walk::place_of(state, cid).map_or(state.scene.as_str(), |p| p.0);
    let place = state.scenes.get(sid).map_or_else(String::new, |s| s.name.clone());
    let persona = ch.ai.as_ref().map_or_else(String::new, |a| a.persona.clone());
    let identity = around::identity(ch);
    let desc = if identity.is_empty() { ch.desc.clone() } else { format!("{identity}. {}", ch.desc) };
    Some(LifeJob { cid: cid.into(), name: ch.name.clone(), desc, persona, place })
}

impl Scribe {
    /// Neu hinzugekommene Figuren anstellen. `able`: ein Modell ist geladen.
    pub fn watch(&mut self, state: &Campaign, rev: u64, able: bool) {
        if self.known.is_some() && rev == self.rev {
            return;
        }
        self.rev = rev;
        let now: BTreeSet<String> = lacking(state).into_iter().collect();
        let all: BTreeSet<String> = state.chars.keys().cloned().collect();
        let Some(known) = &mut self.known else {
            self.known = Some(all);
            return;
        };
        if able && !data::rules(state).aus {
            let new: Vec<String> = now.into_iter().filter(|c| !known.contains(c)).collect();
            self.add(new);
        }
        self.known = Some(all);
    }

    pub fn add(&mut self, list: impl IntoIterator<Item = String>) {
        for cid in list {
            if self.busy.as_ref() != Some(&cid) && !self.queue.contains(&cid) && self.queue.len() < 60 {
                self.queue.push_back(cid);
            }
        }
    }

    /// Wie viele noch ausstehen
    pub fn waiting(&self) -> usize {
        self.queue.len() + usize::from(self.busy.is_some())
    }

    pub fn clear(&mut self) {
        self.queue.clear();
    }

    pub fn next(&mut self, state: &Campaign) -> Option<LifeJob> {
        if self.busy.is_some() {
            return None;
        }
        while let Some(cid) = self.queue.pop_front() {
            if let Some(job) = job(state, &cid) {
                self.busy = Some(cid);
                return Some(job);
            }
        }
        None
    }

    /// Ergebnis eintragen; was die Spielleitung inzwischen selbst geschrieben hat, bleibt.
    pub fn done(&mut self, state: &Campaign, cid: &str, written: Option<NpcLife>) -> Option<Value> {
        if self.busy.as_deref() == Some(cid) {
            self.busy = None;
        }
        let written = written?;
        let now = data::npc(state.chars.get(cid)?);
        now.rufe.is_empty().then(|| data::set_npc(cid, &merge(now, written)))
    }
}

/// Neu Geschriebenes übernehmen, Einstellungen und Geheimnis behalten
pub fn merge(now: NpcLife, written: NpcLife) -> NpcLife {
    let keep = |new: String, old: String| if new.is_empty() { old } else { new };
    NpcLife {
        rufe: written.rufe,
        freund: written.freund,
        tun: written.tun,
        waffe: keep(written.waffe, now.waffe),
        dieb: keep(written.dieb, now.dieb),
        kampf: keep(written.kampf, now.kampf),
        wunde: keep(written.wunde, now.wunde),
        ..now
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nur_neue_figuren_eine_nach_der_anderen() {
        let mut c = pnp_core::data::demo_campaign();
        let mut s = Scribe::default();
        s.watch(&c, 1, true);
        assert!(s.next(&c).is_none(), "vorhandene Figuren nur auf Wunsch");
        for id in ["neu1", "neu2"] {
            let mut ch = pnp_core::Char::new();
            (ch.id, ch.name, ch.kind) = (id.into(), id.into(), "npc".into());
            ch.ai = Some(pnp_core::Ai { goal: "den Grafen vergiften".into(), knows: "Gold im Keller".into(), ..Default::default() });
            c.chars.insert(id.into(), ch);
        }
        s.watch(&c, 2, true);
        assert_eq!(s.waiting(), 2);
        let j = s.next(&c).unwrap();
        assert!(!format!("{j:?}").contains("Grafen") && !format!("{j:?}").contains("Gold"));
        assert!(s.next(&c).is_none(), "nur eine auf einmal");
        let written = NpcLife { rufe: vec!["Ho!".into(), "He!".into()], ..Default::default() };
        c.chars[&j.cid].extra.insert(data::KEY.into(), serde_json::json!({ "geheim": "bleibt", "aus": true }));
        let action = s.done(&c, &j.cid, Some(written.clone())).unwrap();
        assert_eq!((action["value"]["geheim"].as_str(), action["value"]["aus"].as_bool()), (Some("bleibt"), Some(true)));
        assert_eq!(s.next(&c).unwrap().cid, "neu2");
        // die Spielleitung war schneller
        c.chars["neu2"].extra.insert(data::KEY.into(), serde_json::json!({ "rufe": ["Meins"] }));
        assert!(s.done(&c, "neu2", Some(written)).is_none());
    }
}
