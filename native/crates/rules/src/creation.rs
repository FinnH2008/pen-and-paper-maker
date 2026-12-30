//! Charaktererstellung und Stufenaufstieg als reine Schritt-Logik: Optionen, Prüfung, Zufallsfüllung.
use crate::catalog::Catalog;
use crate::character::{max_skill_rank, max_spell_rank, spell_slots, Draft, LevelChoice, START_SILVER};
use crate::forge::{forge, random_spec, SpellSpec};
use crate::model::*;
use crate::rng::Rng;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Step {
    Idee,
    Volk,
    Erbe,
    Herkunft,
    Klasse,
    Attribute,
    Fertigkeiten,
    Talente,
    Zauber,
    Ausruestung,
    Aussehen,
    Geschichte,
    Bogen,
}

impl Step {
    pub const ALL: [Step; 13] = [
        Step::Idee,
        Step::Volk,
        Step::Erbe,
        Step::Herkunft,
        Step::Klasse,
        Step::Attribute,
        Step::Fertigkeiten,
        Step::Talente,
        Step::Zauber,
        Step::Ausruestung,
        Step::Aussehen,
        Step::Geschichte,
        Step::Bogen,
    ];
    pub fn title(self) -> &'static str {
        [
            "Idee",
            "Volk",
            "Erbe",
            "Herkunft",
            "Klasse",
            "Attribute",
            "Fertigkeiten",
            "Talente",
            "Zauber",
            "Ausrüstung",
            "Aussehen",
            "Geschichte",
            "Bogen",
        ][self as usize]
    }
}

/// Die Schritte für diesen Entwurf (ohne „Zauber“, wenn die Klasse nicht zaubert).
pub fn steps(d: &Draft, cat: &Catalog) -> Vec<Step> {
    let caster = cat.classes.get(&d.class).is_some_and(|c| c.casting.is_some());
    Step::ALL.into_iter().filter(|s| *s != Step::Zauber || caster).collect()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Problem {
    pub step: Step,
    pub text: String,
    /// false = nur ein Hinweis
    pub blocking: bool,
}

impl Problem {
    pub fn blocking(step: Step, text: impl Into<String>) -> Problem {
        Problem { step, text: text.into(), blocking: true }
    }
    fn hint(step: Step, text: impl Into<String>) -> Problem {
        Problem { step, text: text.into(), blocking: false }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Slot {
    /// Steigern kommt vor dem Fertigkeitstalent, weil das Talent den neuen Grad nutzen darf.
    SkillIncrease,
    AncestryFeat,
    ClassFeat,
    SkillFeat,
    GeneralFeat,
    Boosts,
}

/// Was auf dieser Stufe zu wählen ist.
pub fn slots(d: &Draft, cat: &Catalog, level: u8) -> Vec<Slot> {
    let every = cat.classes.get(&d.class).is_some_and(|c| c.skill_every_level);
    let mut s = Vec::new();
    if matches!(level, 5 | 10 | 15 | 20) {
        s.push(Slot::Boosts);
    }
    if level >= 2 && (every || level % 2 == 1) {
        s.push(Slot::SkillIncrease);
    }
    if level % 4 == 1 {
        s.push(Slot::AncestryFeat);
    }
    if level == 1 || level.is_multiple_of(2) {
        s.push(Slot::ClassFeat);
    }
    if every || level.is_multiple_of(2) {
        s.push(Slot::SkillFeat);
    }
    if level % 4 == 3 {
        s.push(Slot::GeneralFeat);
    }
    s
}

fn feat_field(c: &mut LevelChoice, slot: Slot) -> Option<&mut Option<String>> {
    match slot {
        Slot::AncestryFeat => Some(&mut c.ancestry_feat),
        Slot::ClassFeat => Some(&mut c.class_feat),
        Slot::SkillFeat => Some(&mut c.skill_feat),
        Slot::GeneralFeat => Some(&mut c.general_feat),
        Slot::SkillIncrease | Slot::Boosts => None,
    }
}

/// Alle zulässigen Talente für einen Platz (bereits gewählte fehlen, außer sie sind wiederholbar).
pub fn feat_options<'a>(d: &Draft, cat: &'a Catalog, level: u8, slot: Slot) -> Vec<&'a Feat> {
    let kind = match slot {
        Slot::AncestryFeat => FeatKind::Volk,
        Slot::ClassFeat => FeatKind::Klasse,
        Slot::SkillFeat => FeatKind::Fertigkeit,
        Slot::GeneralFeat => FeatKind::Allgemein,
        _ => return Vec::new(),
    };
    let mut others = d.clone();
    if let Some(f) = others.choices.get_mut(&level).and_then(|c| feat_field(c, slot)) {
        *f = None;
    }
    let taken = others.feat_ids(cat, 20);
    let ranks = (slot == Slot::SkillFeat).then(|| others.skill_ranks(cat, level));
    cat.feats
        .values()
        .filter(|f| f.kind == kind && f.level <= level && (f.repeatable || !taken.contains(&f.id)))
        .filter(|f| match kind {
            FeatKind::Volk => f.owner == d.ancestry || f.owner == "*",
            FeatKind::Klasse => f.owner == d.class || f.owner == "*",
            FeatKind::Fertigkeit => {
                let need = if f.level >= 15 {
                    3
                } else if f.level >= 7 {
                    2
                } else {
                    1
                };
                f.owner == "*" || ranks.as_ref().is_some_and(|r| r.get(&f.owner).is_some_and(|&x| x >= need))
            }
            FeatKind::Allgemein => true,
        })
        .collect()
}

/// Fertigkeiten, die auf dieser Stufe gesteigert werden dürfen.
pub fn increase_options(d: &Draft, cat: &Catalog, level: u8) -> Vec<String> {
    let mut before = d.clone();
    if let Some(c) = before.choices.get_mut(&level) {
        c.skill_increase = None;
        c.skill_feat = None;
    }
    before.skill_ranks(cat, level).into_iter().filter(|(_, r)| *r < max_skill_rank(level)).map(|(k, _)| k).collect()
}

/// Wie viele Fertigkeiten am Anfang frei gewählt werden.
pub fn free_skill_count(d: &Draft, cat: &Catalog) -> usize {
    let Some(class) = cat.classes.get(&d.class) else { return 0 };
    let overlap = cat.backgrounds.get(&d.background).is_some_and(|b| class.skills.contains(&b.skill));
    let ver = d.attributes(cat, 1)[Attr::Ver as usize].max(0) as usize;
    let n = usize::from(class.free_skills) + ver + usize::from(overlap);
    n.min(free_skill_options(d, cat).len())
}

pub fn free_skill_options(d: &Draft, cat: &Catalog) -> Vec<String> {
    let fixed = cat.classes.get(&d.class).map(|c| c.skills.as_slice()).unwrap_or_default();
    let bg = cat.backgrounds.get(&d.background).map(|b| b.skill.as_str());
    cat.skills.keys().filter(|k| !fixed.contains(k) && bg != Some(k.as_str())).cloned().collect()
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Choice {
    pub id: String,
    pub name: String,
    pub text: String,
}

/// Auswahlliste eines Schritts (Volk, Erbe, Herkunft, Klasse, Fertigkeiten, Ausrüstung, Zauber).
/// Talente: `feat_options`. Eigene Inhalte vorher mit `Catalog::add` aufnehmen.
pub fn options(d: &Draft, cat: &Catalog, step: Step) -> Vec<Choice> {
    let c = |id: &str, name: &str, text: &str| Choice { id: id.into(), name: name.into(), text: text.into() };
    match step {
        Step::Volk => cat.ancestries.values().map(|a| c(&a.id, &a.name, &a.text)).collect(),
        Step::Erbe => cat
            .ancestries
            .get(&d.ancestry)
            .map_or_else(Vec::new, |a| a.heritages.iter().map(|h| c(&h.id, &h.name, &h.text)).collect()),
        Step::Herkunft => cat.backgrounds.values().map(|b| c(&b.id, &b.name, &b.text)).collect(),
        Step::Klasse => cat.classes.values().map(|k| c(&k.id, &k.name, &k.text)).collect(),
        Step::Fertigkeiten => free_skill_options(d, cat)
            .iter()
            .filter_map(|id| cat.skills.get(id))
            .map(|s| c(&s.id, &s.name, &s.text))
            .collect(),
        Step::Ausruestung => cat
            .weapons
            .values()
            .filter(|w| w.id != "faust")
            .map(|w| c(&w.id, &w.name, &format!("{} {}, {} Silber", w.damage, w.damage_type, w.price)))
            .chain(cat.armors.values().map(|a| c(&a.id, &a.name, &format!("Rüstung +{}, {} Silber", a.ac, a.price))))
            .chain(cat.gear.values().map(|g| c(&g.id, &g.name, &format!("{} ({} Silber)", g.text, g.price))))
            .collect(),
        Step::Zauber => cat.spells.iter().map(|(name, s)| c(name, name, &forge(s, cat).description)).collect(),
        _ => Vec::new(),
    }
}

fn distinct(a: &[Attr]) -> bool {
    a.iter().enumerate().all(|(i, x)| !a[..i].contains(x))
}

/// Prüft den Entwurf. Ohne blockierende Probleme lässt sich der Bogen bauen.
pub fn validate(d: &Draft, cat: &Catalog) -> Vec<Problem> {
    use Step::*;
    let mut p = Vec::new();
    macro_rules! need {
        ($ok:expr, $step:expr, $text:expr) => {
            if !$ok {
                p.push(Problem::blocking($step, $text));
            }
        };
    }
    need!(!d.name.trim().is_empty(), Idee, "Deine Figur braucht einen Namen.");
    need!((1..=20).contains(&d.level), Idee, "Stufe 1 bis 20.");
    let anc = cat.ancestries.get(&d.ancestry);
    need!(anc.is_some(), Volk, "Wähle ein Volk.");
    if let Some(a) = anc {
        need!(a.heritages.is_empty() || d.heritage(cat).is_some(), Erbe, "Wähle ein Erbe.");
        let n = if a.boost.is_empty() { 2 } else { 1 };
        let ok = d.ancestry_boosts.len() == n
            && distinct(&d.ancestry_boosts)
            && d.ancestry_boosts.iter().all(|x| x.key() != a.boost);
        need!(ok, Attribute, "Freie Stärke(n) des Volkes wählen (verschieden von der festen).");
    }
    let bg = cat.backgrounds.get(&d.background);
    need!(bg.is_some(), Herkunft, "Wähle eine Herkunft.");
    if let Some(b) = bg {
        need!(
            d.background_boost.is_some_and(|x| b.boosts.is_empty() || b.boosts.contains(&x)),
            Attribute,
            "Stärke aus der Herkunft wählen."
        );
        need!(
            d.background_free.is_some() && d.background_free != d.background_boost,
            Attribute,
            "Zweite, andere Stärke der Herkunft wählen."
        );
    }
    let class = cat.classes.get(&d.class);
    need!(class.is_some(), Klasse, "Wähle eine Klasse.");
    let Some(class) = class else { return p };
    need!(d.key_attr.is_some_and(|k| class.key.contains(&k)), Attribute, "Schlüsselattribut der Klasse wählen.");
    need!(d.free_boosts.len() == 4 && distinct(&d.free_boosts), Attribute, "Vier verschiedene freie Stärken wählen.");

    let free = free_skill_options(d, cat);
    let n = free_skill_count(d, cat);
    let ok =
        d.skills.len() == n && d.skills.iter().enumerate().all(|(i, s)| free.contains(s) && !d.skills[..i].contains(s));
    need!(ok, Fertigkeiten, format!("Wähle {n} zusätzliche Fertigkeiten."));

    for level in 1..=d.level.min(20) {
        let empty = LevelChoice::default();
        let c = d.choice(level).unwrap_or(&empty);
        for slot in slots(d, cat, level) {
            match slot {
                Slot::Boosts => need!(
                    c.boosts.len() == 4 && distinct(&c.boosts),
                    Attribute,
                    format!("Stufe {level}: vier verschiedene Stärken.")
                ),
                Slot::SkillIncrease => {
                    let ok = c.skill_increase.as_ref().is_some_and(|s| increase_options(d, cat, level).contains(s));
                    need!(ok, Fertigkeiten, format!("Stufe {level}: Fertigkeit steigern."));
                }
                _ => {
                    let mut copy = c.clone();
                    let chosen = feat_field(&mut copy, slot).and_then(|f| f.clone());
                    let ok = chosen.is_some_and(|id| feat_options(d, cat, level, slot).iter().any(|f| f.id == id));
                    let what = match slot {
                        Slot::AncestryFeat => "Volkstalent",
                        Slot::ClassFeat => "Klassentalent",
                        Slot::SkillFeat => "Fertigkeitstalent",
                        _ => "allgemeines Talent",
                    };
                    need!(ok, Talente, format!("Stufe {level}: {what} wählen."));
                }
            }
        }
        let wanted = [&c.ancestry_feat, &c.class_feat, &c.skill_feat, &c.general_feat]
            .into_iter()
            .flatten()
            .filter_map(|id| cat.feats.get(id))
            .filter(|f| f.effects.iter().any(|e| e.target == "wahlfertigkeit"))
            .count();
        if c.extra_skills.len() < wanted && d.skill_ranks(cat, level).values().any(|&r| r == 0) {
            p.push(Problem::hint(Fertigkeiten, format!("Stufe {level}: aus Talenten ist noch eine Fertigkeit frei.")));
        }
        if c.extra_skills.len() > wanted {
            p.push(Problem::blocking(Fertigkeiten, format!("Stufe {level}: zu viele Zusatzfertigkeiten.")));
        }
    }

    validate_spells(d, class, cat, &mut p);

    let mut kit = class.kit.clone();
    let mut cost = 0;
    for id in &d.equipment {
        let price = cat
            .weapons
            .get(id)
            .map(|w| w.price)
            .or_else(|| cat.armors.get(id).map(|a| a.price))
            .or_else(|| cat.gear.get(id).map(|g| g.price));
        match price {
            None => p.push(Problem::blocking(Ausruestung, format!("Unbekannter Gegenstand „{id}“."))),
            Some(price) => match kit.iter().position(|k| k == id) {
                Some(i) => {
                    kit.remove(i);
                }
                None => cost += price,
            },
        }
    }
    if cost > START_SILVER {
        p.push(Problem::hint(Ausruestung, format!("Ausrüstung kostet {cost} Silber, Startgeld sind {START_SILVER}.")));
    }
    p
}

fn validate_spells(d: &Draft, class: &Class, cat: &Catalog, p: &mut Vec<Problem>) {
    if d.spells.is_empty() {
        return;
    }
    let Some(casting) = &class.casting else {
        p.push(Problem::blocking(Step::Zauber, "Diese Klasse wirkt keine Zauber."));
        return;
    };
    let level = d.level.clamp(1, 20);
    let (mut cantrips, mut ranked) = (0, 0);
    for s in &d.spells {
        let spell = forge(s, cat);
        if spell.rank == 0 {
            cantrips += 1;
        } else {
            ranked += 1;
        }
        if spell.rank > max_spell_rank(level) || spell.overloaded {
            p.push(Problem::blocking(Step::Zauber, format!("„{}“ (Rang {}) ist zu mächtig.", spell.name, spell.rank)));
        }
        if s.tradition != casting.tradition {
            p.push(Problem::hint(Step::Zauber, format!("„{}“ stammt aus einer anderen Tradition.", spell.name)));
        }
    }
    let max_ranked: u8 = if casting.slots { spell_slots(level)[1..].iter().sum() } else { casting.focus };
    if cantrips > 5 {
        p.push(Problem::blocking(Step::Zauber, "Höchstens 5 Kniffe."));
    }
    if ranked > u32::from(max_ranked) {
        p.push(Problem::blocking(Step::Zauber, format!("Höchstens {max_ranked} Zauber mit Rang.")));
    }
}

const NAMES: [&str; 24] = [
    "Alrik", "Brenna", "Corvin", "Dela", "Eskil", "Fenja", "Gorm", "Hedda", "Ivo", "Jorunn", "Kaspar", "Liv", "Mirko",
    "Nele", "Oda", "Perrin", "Quill", "Runa", "Sverre", "Tjark", "Ulla", "Veit", "Wenke", "Yara",
];

fn attrs_without(skip: &[Attr]) -> Vec<Attr> {
    Attr::ALL.into_iter().filter(|a| !skip.contains(a)).collect()
}

fn fill_boosts(rng: &mut Rng, have: &mut Vec<Attr>, n: usize, prefer: Option<Attr>, skip: &[Attr]) {
    if have.len() != n || !distinct(have) || have.iter().any(|a| skip.contains(a)) {
        have.clear();
        have.extend(prefer.filter(|a| !skip.contains(a)));
        let mut pool = attrs_without(skip);
        pool.retain(|a| !have.contains(a));
        while have.len() < n {
            let Some(a) = rng.take(&mut pool) else { break };
            have.push(a);
        }
    }
}

/// Füllt alle offenen Wahlen zufällig, aber regelgerecht („Würfle mir eine Figur“).
/// Bereits Eingetragenes bleibt, soweit es gültig ist. Gleicher Seed, gleiche Figur.
pub fn autobuild(mut d: Draft, cat: &Catalog, seed: u64) -> Draft {
    let mut rng = Rng::new(seed);
    d.level = d.level.clamp(1, 20);
    if d.name.trim().is_empty() {
        d.name = (*rng.pick(&NAMES).unwrap_or(&"Namenlos")).into();
    }
    if !cat.ancestries.contains_key(&d.ancestry) {
        let ids: Vec<&String> = cat.ancestries.keys().collect();
        d.ancestry = rng.pick(&ids).map(|s| s.to_string()).unwrap_or_default();
    }
    if !cat.classes.contains_key(&d.class) {
        let ids: Vec<&String> = cat.classes.keys().collect();
        d.class = rng.pick(&ids).map(|s| s.to_string()).unwrap_or_default();
    }
    if !cat.backgrounds.contains_key(&d.background) {
        let ids: Vec<&String> = cat.backgrounds.keys().collect();
        d.background = rng.pick(&ids).map(|s| s.to_string()).unwrap_or_default();
    }
    let (Some(anc), Some(class), Some(bg)) =
        (cat.ancestries.get(&d.ancestry), cat.classes.get(&d.class), cat.backgrounds.get(&d.background))
    else {
        return d;
    };
    if d.heritage(cat).is_none() {
        d.heritage = rng.pick(&anc.heritages).map(|h| h.id.clone()).unwrap_or_default();
    }
    if !d.key_attr.is_some_and(|k| class.key.contains(&k)) {
        d.key_attr = rng.pick(&class.key).copied();
    }
    let fixed: Vec<Attr> = Attr::ALL.into_iter().filter(|a| a.key() == anc.boost).collect();
    fill_boosts(&mut rng, &mut d.ancestry_boosts, if fixed.is_empty() { 2 } else { 1 }, d.key_attr, &fixed);
    if !d.background_boost.is_some_and(|x| bg.boosts.is_empty() || bg.boosts.contains(&x)) {
        d.background_boost =
            d.key_attr.filter(|k| bg.boosts.contains(k)).or_else(|| rng.pick(&bg.boosts).copied()).or(Some(Attr::Kra));
    }
    if d.background_free.is_none() || d.background_free == d.background_boost {
        let pool = attrs_without(&d.background_boost.into_iter().collect::<Vec<_>>());
        d.background_free = d.key_attr.filter(|k| pool.contains(k)).or_else(|| rng.pick(&pool).copied());
    }
    fill_boosts(&mut rng, &mut d.free_boosts, 4, d.key_attr, &[]);

    let free = free_skill_options(&d, cat);
    let n = free_skill_count(&d, cat);
    let mut chosen: Vec<String> = Vec::new();
    for s in &d.skills {
        if free.contains(s) && !chosen.contains(s) && chosen.len() < n {
            chosen.push(s.clone());
        }
    }
    let mut pool: Vec<String> = free.into_iter().filter(|s| !chosen.contains(s)).collect();
    while chosen.len() < n {
        let Some(s) = rng.take(&mut pool) else { break };
        chosen.push(s);
    }
    d.skills = chosen;

    for level in 1..=d.level {
        d.choices.entry(level).or_default();
        for slot in slots(&d, cat, level) {
            match slot {
                Slot::Boosts => {
                    let mut b = d.choices[&level].boosts.clone();
                    fill_boosts(&mut rng, &mut b, 4, d.key_attr, &[]);
                    d.choices.entry(level).or_default().boosts = b;
                }
                Slot::SkillIncrease => {
                    let opts = increase_options(&d, cat, level);
                    if !d.choices[&level].skill_increase.as_ref().is_some_and(|s| opts.contains(s)) {
                        // bereits Geübtes bevorzugen
                        let ranks = d.skill_ranks(cat, level - 1);
                        let trained: Vec<&String> =
                            opts.iter().filter(|s| ranks.get(*s).is_some_and(|&r| r > 0)).collect();
                        let pick = rng.pick(&trained).map(|s| s.to_string()).or_else(|| rng.pick(&opts).cloned());
                        d.choices.entry(level).or_default().skill_increase = pick;
                    }
                }
                _ => {
                    let opts = feat_options(&d, cat, level, slot);
                    let current = feat_field(d.choices.entry(level).or_default(), slot).and_then(|f| f.clone());
                    if current.is_some_and(|id| opts.iter().any(|f| f.id == id)) {
                        continue;
                    }
                    let unique: Vec<&&Feat> = opts.iter().filter(|f| !f.repeatable).collect();
                    let pick =
                        rng.pick(&unique).map(|f| f.id.clone()).or_else(|| rng.pick(&opts).map(|f| f.id.clone()));
                    if let Some(f) = feat_field(d.choices.entry(level).or_default(), slot) {
                        *f = pick;
                    }
                }
            }
        }
        let c = &d.choices[&level];
        let wanted = [&c.ancestry_feat, &c.class_feat, &c.skill_feat, &c.general_feat]
            .into_iter()
            .flatten()
            .filter_map(|id| cat.feats.get(id))
            .filter(|f| f.effects.iter().any(|e| e.target == "wahlfertigkeit"))
            .count();
        d.choices.entry(level).or_default().extra_skills.truncate(wanted);
        while d.choices[&level].extra_skills.len() < wanted {
            let ranks = d.skill_ranks(cat, level);
            let untrained: Vec<&String> = ranks.iter().filter(|(_, r)| **r == 0).map(|(k, _)| k).collect();
            let Some(s) = rng.pick(&untrained).map(|s| s.to_string()) else { break };
            d.choices.entry(level).or_default().extra_skills.push(s);
        }
    }

    if d.equipment.is_empty() {
        d.equipment = class.kit.clone();
    }
    if let (Some(casting), true) = (&class.casting, d.spells.is_empty()) {
        d.spells = pick_spells(&mut rng, cat, casting, d.level);
    }
    d
}

fn pick_spells(rng: &mut Rng, cat: &Catalog, casting: &Casting, level: u8) -> Vec<SpellSpec> {
    let mut ranked_left = if casting.slots {
        spell_slots(level)[1..].iter().map(|&s| usize::from(s)).sum::<usize>().min(3 + usize::from(level) / 2)
    } else {
        usize::from(casting.focus)
    };
    let mut cantrips_left = 4;
    let mut pool: Vec<SpellSpec> = cat.spells.values().filter(|s| s.tradition == casting.tradition).cloned().collect();
    let mut out = Vec::new();
    while let Some(s) = rng.take(&mut pool) {
        let spell = forge(&s, cat);
        let left = if spell.rank == 0 { &mut cantrips_left } else { &mut ranked_left };
        if *left > 0 && spell.rank <= max_spell_rank(level) && !spell.overloaded {
            *left -= 1;
            out.push(s);
        }
    }
    // Reste mit frisch geschmiedeten Zaubern auffüllen
    while ranked_left > 0 {
        out.push(random_spec(cat, rng.next_u64(), max_spell_rank(level), Some(&casting.tradition)));
        let last = out.last().map(|s| forge(s, cat).rank);
        if last == Some(0) {
            out.pop();
        }
        ranked_left -= 1;
    }
    out
}
