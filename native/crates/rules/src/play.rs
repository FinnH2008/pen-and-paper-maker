//! Spielablauf: Übungsgrade, Erfolgsgrade, drei Aktionen + Reaktion, Zustände, Sterben.
use crate::catalog::Catalog;
use crate::model::Attr;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};

/// Zustand -> Stufe (bei Zuständen ohne Stufe 1).
pub type Conditions = IndexMap<String, u8>;

pub const RANKS: [&str; 5] = ["Ungeübt", "Geübt", "Experte", "Meister", "Legende"];

/// Übungsbonus: ungeübt 0, sonst Stufe + 2 · Grad.
pub fn prof_bonus(rank: u8, level: u8) -> i32 {
    if rank == 0 {
        0
    } else {
        i32::from(level) + 2 * i32::from(rank.min(4))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Degree {
    KritFehlschlag,
    Fehlschlag,
    Erfolg,
    KritErfolg,
}

impl Degree {
    pub fn name(self) -> &'static str {
        ["Kritischer Fehlschlag", "Fehlschlag", "Erfolg", "Kritischer Erfolg"][self as usize]
    }
    fn shift(self, by: i32) -> Degree {
        [Degree::KritFehlschlag, Degree::Fehlschlag, Degree::Erfolg, Degree::KritErfolg]
            [(self as i32 + by).clamp(0, 3) as usize]
    }
    /// Schadensfaktor in Prozent bei einem Rettungswurf gegen Schaden (aus Sicht des Rettenden).
    pub fn save_damage_percent(self) -> u32 {
        [200, 100, 50, 0][self as usize]
    }
}

/// Erfolgsgrad: 10 über dem SG = kritisch, 10 darunter = kritischer Fehlschlag;
/// eine natürliche 20 hebt, eine natürliche 1 senkt den Grad um eins.
pub fn degree(natural: u8, total: i32, dc: i32) -> Degree {
    let diff = total - dc;
    let base = match diff {
        d if d >= 10 => Degree::KritErfolg,
        d if d >= 0 => Degree::Erfolg,
        d if d > -10 => Degree::Fehlschlag,
        _ => Degree::KritFehlschlag,
    };
    match natural {
        20 => base.shift(1),
        1 => base.shift(-1),
        _ => base,
    }
}

/// Abzug für den 1., 2., 3. Angriff im selben Zug (`nr` zählt ab 0).
pub fn multiple_attack_penalty(nr: u8, agile: bool) -> i32 {
    -i32::from(nr.min(2)) * if agile { 4 } else { 5 }
}

/// Summe der Zustands-Abzüge und -Boni auf ein Ziel. Gleiche Art (Status/Umstand) stapelt nicht:
/// es zählt je Art der größte Bonus und der größte Abzug. `attr` ist das Attribut der Probe.
pub fn condition_modifier(conds: &Conditions, cat: &Catalog, target: &str, attr: Option<Attr>) -> i32 {
    let is_check = !matches!(target, "aktionen" | "tempo" | "schaden");
    let by_attr = attr.map(|a| format!("attr:{}", a.key()));
    let mut best: IndexMap<&str, (i32, i32)> = IndexMap::new();
    for (id, &stage) in conds {
        let Some(def) = cat.conditions.get(id) else { continue };
        let factor = if def.valued { i32::from(stage) } else { 1 };
        for e in &def.effects {
            let hit = e.target == target
                || (is_check && (e.target == "alles" || by_attr.as_deref() == Some(e.target.as_str())));
            if hit {
                let v = e.value * factor;
                let slot = best.entry(e.kind.as_str()).or_default();
                slot.0 = slot.0.max(v);
                slot.1 = slot.1.min(v);
            }
        }
    }
    best.values().map(|(plus, minus)| plus + minus).sum()
}

/// Ein Zug: drei Aktionen und eine Reaktion.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Turn {
    pub actions: u8,
    pub reaction: bool,
    pub attacks: u8,
}

impl Turn {
    pub fn start(conds: &Conditions, cat: &Catalog) -> Turn {
        let actions = (3 + condition_modifier(conds, cat, "aktionen", None)).clamp(0, 4) as u8;
        let out = conds.contains_key("bewusstlos") || conds.contains_key("sterbend");
        Turn { actions, reaction: !out, attacks: 0 }
    }

    /// Verbraucht die Kosten einer Aktion ("1", "2", "3", "R", "F").
    pub fn spend(&mut self, cost: &str) -> Result<(), String> {
        match cost {
            "F" | "" => Ok(()),
            "R" if self.reaction => {
                self.reaction = false;
                Ok(())
            }
            "R" => Err("Die Reaktion ist schon verbraucht.".into()),
            n => {
                let n: u8 = n.parse().map_err(|_| format!("Unbekannte Kosten „{n}“"))?;
                if n > self.actions {
                    return Err(format!("Nur noch {} Aktion(en) übrig.", self.actions));
                }
                self.actions -= n;
                Ok(())
            }
        }
    }

    /// Verbraucht eine Aktion für einen Angriff und liefert den Mehrfachangriffs-Abzug.
    pub fn strike(&mut self, agile: bool) -> Result<i32, String> {
        self.spend("1")?;
        let penalty = multiple_attack_penalty(self.attacks, agile);
        self.attacks += 1;
        Ok(penalty)
    }
}

/// Zugende: abklingende Zustände verlieren eine Stufe.
pub fn end_turn(conds: &mut Conditions, cat: &Catalog) {
    conds.retain(|id, stage| {
        if cat.conditions.get(id).is_some_and(|c| c.decays) {
            *stage = stage.saturating_sub(1);
        }
        *stage > 0
    });
}

/// Auf 0 Lebenspunkte gefallen.
pub fn knock_out(conds: &mut Conditions, crit: bool) {
    let wounded = conds.get("verwundet").copied().unwrap_or(0);
    let stage = conds.get("sterbend").copied().unwrap_or(0);
    let add = 1 + u8::from(crit) + if stage == 0 { wounded } else { 0 };
    conds.insert("sterbend".into(), (stage + add).min(4));
    conds.insert("bewusstlos".into(), 1);
}

pub fn is_dead(conds: &Conditions) -> bool {
    let marked = conds.get("gezeichnet").copied().unwrap_or(0);
    conds.get("sterbend").is_some_and(|&s| s >= 4u8.saturating_sub(marked).max(1))
}

/// Erholungswurf eines Sterbenden (flacher W20 gegen 10 + Stufe). Bei 0 ist man stabil und „Verwundet“.
pub fn recovery_check(conds: &mut Conditions, d20: u8) -> Degree {
    let stage = conds.get("sterbend").copied().unwrap_or(0);
    let deg = degree(d20, i32::from(d20), 10 + i32::from(stage));
    let new = match deg {
        Degree::KritErfolg => stage.saturating_sub(2),
        Degree::Erfolg => stage.saturating_sub(1),
        Degree::Fehlschlag => stage + 1,
        Degree::KritFehlschlag => stage + 2,
    };
    if stage > 0 && new == 0 {
        conds.shift_remove("sterbend");
        *conds.entry("verwundet".into()).or_insert(0) += 1;
    } else if stage > 0 {
        conds.insert("sterbend".into(), new.min(4));
    }
    deg
}
