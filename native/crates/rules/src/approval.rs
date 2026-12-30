//! Vorschläge der Spieler (Gegenstand, Zauber, Talent): einschätzen, genehmigen, ändern, ablehnen.
use crate::talent::{Tat, Wirkung};
use crate::catalog::{slug, Catalog};
use crate::character::{max_spell_rank, InvItem, Sheet};
use crate::forge::{forge, limit_rank, SpellSpec};
use crate::model::*;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "typ", content = "daten", rename_all = "lowercase")]
pub enum Content {
    Item(CustomItem),
    Spell(SpellSpec),
    Feat(Feat),
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    #[default]
    Offen,
    Genehmigt,
    Geaendert,
    Abgelehnt,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Proposal {
    pub id: String,
    /// Spieler-id
    pub from: String,
    /// Figur-id
    pub character: String,
    /// Stufe der Figur beim Einreichen
    pub level: u8,
    pub content: Content,
    #[serde(default)]
    pub note: String,
    #[serde(default)]
    pub status: Status,
    #[serde(default)]
    pub gm_comment: String,
    /// ursprüngliche Fassung, falls die Spielleitung geändert hat
    #[serde(default)]
    pub original: Option<Content>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Verdict {
    Schwach,
    Passend,
    Stark,
    ZuStark,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Assessment {
    pub verdict: Verdict,
    /// Machtpunkte bzw. Zauberrang
    pub score: f32,
    /// für die Stufe angemessen
    pub budget: f32,
    pub hints: Vec<String>,
}

fn weight(target: &str) -> f32 {
    match target {
        "rk" | "angriff" => 5.0,
        "zaeh" | "reflex" | "wille" | "zauber" | "alles" => 3.0,
        "wahrnehmung" | "schaden" | "tempo" | "lp_stufe" => 2.0,
        "lp" => 0.25,
        t if t.starts_with("resistenz:") => 0.6,
        _ => 1.5,
    }
}

fn effects_score(effects: &[Effect]) -> f32 {
    effects.iter().map(|e| e.value.max(0) as f32 * weight(&e.target)).sum()
}

/// Grobe Stärke der Wirkungen eines Talents, im selben Maß wie Zahlenboni.
fn actions_score(wirkungen: &[Wirkung]) -> f32 {
    let often = |per: &str| match per {
        "tag" => 0.5,
        "kampf" => 0.8,
        _ => 1.5,
    };
    let steps = |tun: &[Tat]| -> f32 {
        tun.iter()
            .map(|t| match t {
                Tat::Schaden { w, .. } | Tat::Heilen { w, .. } | Tat::Schutz { w, .. } => average(w) / 2.0,
                Tat::Hieb { mal, wuerfel, w, .. } => f32::from((*mal).max(1)) + f32::from(*wuerfel) * 2.0 + (*w).max(0) as f32,
                _ => 2.0,
            })
            .sum()
    };
    wirkungen
        .iter()
        .map(|w| match w {
            Wirkung::Bonus { z, w } => (*w).max(0) as f32 * weight(z),
            Wirkung::Angriff { w, schaden, .. } => (*w).max(0) as f32 * 5.0 + average(schaden),
            Wirkung::Probe { art, w, .. } => if art.is_empty() { (*w).max(0) as f32 } else { 2.0 },
            Wirkung::Nutzen { tun, pro, .. } | Wirkung::Wenn { tun, pro, .. } => steps(tun) * often(pro),
        })
        .sum()
}

/// Durchschnitt einer Würfelformel (W20-unabhängig, ohne @-Werte).
pub fn average(formula: &str) -> f32 {
    if formula.trim().is_empty() {
        return 0.0;
    }
    // Zufall 0.5 liefert bei jedem Würfel die obere Mitte; Mittel aus Minimum und Maximum ist exakt.
    let at = |r: f64| pnp_core::dice::roll(formula, &mut |_| 0.0, &mut || r).map_or(0.0, |x| x.total);
    ((at(0.0) + at(0.999_999)) / 2.0) as f32
}

fn item_budget(level: u8) -> f32 {
    3.0 + 1.2 * f32::from(level)
}

/// Üblicher Waffenschaden der Stufe (mit mehr Würfeln ab 4, 12, 19).
fn weapon_average(level: u8) -> f32 {
    4.5 * match level {
        0..=3 => 1.0,
        4..=11 => 2.0,
        12..=18 => 3.0,
        _ => 4.0,
    }
}

fn verdict(score: f32, budget: f32) -> Verdict {
    match score / budget.max(0.1) {
        r if r < 0.4 => Verdict::Schwach,
        r if r <= 1.0 => Verdict::Passend,
        r if r <= 1.5 => Verdict::Stark,
        _ => Verdict::ZuStark,
    }
}

/// Richtpreis in Silber für einen Gegenstand der Stufe.
pub fn price_hint(level: u8) -> u32 {
    let l = u32::from(level.clamp(1, 20));
    20 * l * l + 20 * l
}

/// Wie stark ist der Vorschlag für eine Figur dieser Stufe?
pub fn assess(content: &Content, level: u8, cat: &Catalog) -> Assessment {
    let level = level.clamp(1, 20);
    let mut hints = Vec::new();
    let (v, score, budget) = match content {
        Content::Item(i) => {
            let mut score = effects_score(&i.effects);
            let base = if i.kind == "waffe" { weapon_average(level) } else { 0.0 };
            let extra = average(&i.damage) - base;
            score += extra.max(0.0) * if i.kind == "trank" { 0.3 } else { 1.0 };
            let budget = item_budget(level);
            if let Some(e) = pnp_core::dice::check(&i.damage).filter(|_| !i.damage.is_empty()) {
                hints.push(format!("Würfelformel fehlerhaft: {e}"));
            }
            if i.level > level {
                hints.push(format!("Gegenstand der Stufe {} für eine Figur der Stufe {level}.", i.level));
            }
            if i.price < price_hint(i.level.max(1)) / 2 && !i.effects.is_empty() {
                hints.push(format!("Richtpreis: etwa {} Silber.", price_hint(i.level.max(1))));
            }
            (verdict(score, budget), score, budget)
        }
        Content::Spell(s) => {
            let spell = forge(s, cat);
            let max = max_spell_rank(level);
            let v = if spell.overloaded || spell.rank > max + 1 {
                Verdict::ZuStark
            } else if spell.rank > max {
                Verdict::Stark
            } else if spell.rank > 0 && spell.rank + 2 < max {
                Verdict::Schwach
            } else {
                Verdict::Passend
            };
            hints.push(format!("Rang {} – auf Stufe {level} ist bis Rang {max} üblich.", spell.rank));
            hints.extend(spell.hints);
            (v, f32::from(spell.rank), f32::from(max))
        }
        Content::Feat(f) => {
            let score = effects_score(&f.effects) + actions_score(&f.wirkungen);
            let budget = 4.0 + 0.3 * f32::from(level);
            let mut v = verdict(score, budget);
            if let Some(problem) = crate::talent::check(&f.wirkungen, cat) {
                v = Verdict::ZuStark;
                hints.push(problem);
            }
            if f.effects.is_empty() && f.wirkungen.is_empty() {
                v = Verdict::Passend;
                hints.push("Ohne Zahlenwirkung: Stärke nach dem Text beurteilen.".into());
            }
            if f.level > level {
                v = v.max(Verdict::Stark);
                hints.push(format!("Talent ab Stufe {}, Figur ist Stufe {level}.", f.level));
            }
            (v, score, budget)
        }
    };
    hints.push(
        match v {
            Verdict::Schwach => "Eher schwach – ruhig genehmigen.",
            Verdict::Passend => "Passt zur Stufe.",
            Verdict::Stark => "Stark für die Stufe – vielleicht etwas abschwächen.",
            Verdict::ZuStark => "Viel zu stark für die Stufe.",
        }
        .into(),
    );
    Assessment { verdict: v, score, budget, hints }
}

/// Schwächt so weit ab, dass es zur Stufe passt.
pub fn weaken(content: &Content, level: u8, cat: &Catalog) -> Content {
    let level = level.clamp(1, 20);
    let mut c = content.clone();
    for _ in 0..200 {
        if assess(&c, level, cat).verdict <= Verdict::Passend {
            break;
        }
        match &mut c {
            Content::Spell(s) => {
                *s = limit_rank(s, cat, max_spell_rank(level));
                break;
            }
            Content::Item(i) => {
                i.level = i.level.min(level);
                if !lower(&mut i.effects) {
                    if i.damage.is_empty() {
                        break;
                    }
                    i.damage = weaker_dice(&i.damage);
                }
            }
            Content::Feat(f) => {
                f.level = f.level.min(level);
                if !lower(&mut f.effects) && f.wirkungen.pop().is_none() {
                    break;
                }
            }
        }
    }
    c
}

/// Senkt den größten Bonus um 1; false, wenn nichts mehr zu senken ist.
fn lower(effects: &mut Vec<Effect>) -> bool {
    let Some(i) = (0..effects.len()).filter(|&i| effects[i].value > 0).max_by(|&a, &b| {
        let w = |i: usize| effects[i].value as f32 * weight(&effects[i].target);
        w(a).total_cmp(&w(b))
    }) else {
        return false;
    };
    effects[i].value -= 1;
    if effects[i].value == 0 {
        effects.remove(i);
    }
    true
}

/// Ein Würfel weniger bzw. kleinerer Würfel; sonst leer.
fn weaker_dice(formula: &str) -> String {
    let base = formula.split(['+', '-']).next().unwrap_or("").trim();
    if base != formula.trim() {
        return base.to_string();
    }
    let Some((n, sides)) = base.split_once(['d', 'W', 'w']) else { return String::new() };
    let n: u32 = n.parse().unwrap_or(1);
    let sides: u32 = sides.parse().unwrap_or(0);
    match (n, sides) {
        (n, s) if n > 1 => format!("{}d{s}", n - 1),
        (_, s) if s > 4 => format!("1d{}", s - 2),
        _ => String::new(),
    }
}

impl Proposal {
    pub fn new(id: &str, from: &str, character: &str, level: u8, content: Content, note: &str) -> Proposal {
        Proposal {
            id: id.into(),
            from: from.into(),
            character: character.into(),
            level,
            content,
            note: note.into(),
            status: Status::Offen,
            gm_comment: String::new(),
            original: None,
        }
    }

    fn decide(&mut self, status: Status, comment: &str) -> Result<(), String> {
        if self.status != Status::Offen {
            return Err("Über diesen Vorschlag wurde schon entschieden.".into());
        }
        self.status = status;
        self.gm_comment = comment.into();
        Ok(())
    }

    pub fn approve(&mut self, comment: &str) -> Result<(), String> {
        self.decide(Status::Genehmigt, comment)
    }

    /// Genehmigt in geänderter Fassung.
    pub fn modify(&mut self, content: Content, comment: &str) -> Result<(), String> {
        self.decide(Status::Geaendert, comment)?;
        self.original = Some(std::mem::replace(&mut self.content, content));
        Ok(())
    }

    pub fn reject(&mut self, comment: &str) -> Result<(), String> {
        self.decide(Status::Abgelehnt, comment)
    }

    pub fn accepted(&self) -> bool {
        matches!(self.status, Status::Genehmigt | Status::Geaendert)
    }

    /// Trägt einen angenommenen Vorschlag in den Bogen ein.
    pub fn apply(&self, sheet: &mut Sheet, cat: &Catalog) -> Result<(), String> {
        if !self.accepted() {
            return Err("Noch nicht genehmigt.".into());
        }
        match &self.content {
            Content::Item(i) => sheet.play.inventory.push(InvItem {
                id: String::new(),
                name: i.name.clone(),
                qty: 1,
                equipped: true,
                custom: Some(i.clone()),
            }),
            Content::Spell(s) => sheet.build.spells.push(forge(s, cat).spec),
            Content::Feat(f) => {
                let mut f = f.clone();
                if f.id.is_empty() {
                    f.id = format!("eigen-{}", slug(&f.name));
                }
                sheet.play.granted_feats.push(f);
            }
        }
        sheet.refresh(cat);
        Ok(())
    }
}
