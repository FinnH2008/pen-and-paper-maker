//! Alle Regelbausteine. `Catalog::builtin()` lädt die JSON-Daten; `add` ergänzt oder ersetzt mit eigenen Inhalten.
use crate::forge::SpellSpec;
use crate::model::*;
use indexmap::IndexMap;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

/// Eigene Inhalte (auch als Speicherdatei). Gleiche id ersetzt den mitgelieferten Eintrag.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Homebrew {
    pub ancestries: Vec<Ancestry>,
    pub backgrounds: Vec<Background>,
    pub classes: Vec<Class>,
    pub feats: Vec<Feat>,
    pub skills: Vec<Skill>,
    pub equipment: Equipment,
    pub conditions: Vec<ConditionDef>,
    pub actions: Vec<ActionDef>,
    pub elements: Vec<Element>,
    pub forms: Vec<Form>,
    pub effects: Vec<EffectKind>,
    pub spells: Vec<SpellSpec>,
}

#[derive(Debug, Clone, Default)]
pub struct Catalog {
    pub ancestries: IndexMap<String, Ancestry>,
    pub backgrounds: IndexMap<String, Background>,
    pub classes: IndexMap<String, Class>,
    pub skills: IndexMap<String, Skill>,
    /// alle Talente (auch die aus Völkern und Klassen)
    pub feats: IndexMap<String, Feat>,
    pub weapons: IndexMap<String, Weapon>,
    pub armors: IndexMap<String, Armor>,
    pub gear: IndexMap<String, Gear>,
    pub conditions: IndexMap<String, ConditionDef>,
    pub actions: IndexMap<String, ActionDef>,
    pub elements: IndexMap<String, Element>,
    pub forms: IndexMap<String, Form>,
    pub effects: IndexMap<String, EffectKind>,
    /// fertige Zauber, Schlüssel = Name
    pub spells: IndexMap<String, SpellSpec>,
}

fn load<T: serde::de::DeserializeOwned>(json: &str, what: &str) -> T {
    serde_json::from_str(json).unwrap_or_else(|e| panic!("{what}: {e}"))
}

static BUILTIN: LazyLock<Catalog> = LazyLock::new(|| {
    let mut c = Catalog::default();
    let problems = c.add(Homebrew {
        ancestries: load(include_str!("../data/ancestries.json"), "ancestries"),
        backgrounds: load(include_str!("../data/backgrounds.json"), "backgrounds"),
        classes: load(include_str!("../data/classes.json"), "classes"),
        feats: load(include_str!("../data/feats.json"), "feats"),
        skills: load(include_str!("../data/skills.json"), "skills"),
        equipment: load(include_str!("../data/equipment.json"), "equipment"),
        conditions: load(include_str!("../data/conditions.json"), "conditions"),
        actions: load(include_str!("../data/actions.json"), "actions"),
        elements: load(include_str!("../data/elements.json"), "elements"),
        forms: load(include_str!("../data/forms.json"), "forms"),
        effects: load(include_str!("../data/effects.json"), "effects"),
        spells: load(include_str!("../data/spells.json"), "spells"),
    });
    assert!(problems.is_empty(), "Regeldaten: {problems:?}");
    let wirkungen = crate::talent::builtin();
    let of = |id: &str| wirkungen.get(id).cloned().unwrap_or_default();
    for f in c.feats.values_mut() {
        f.wirkungen = of(&f.id);
    }
    for f in c.ancestries.values_mut().flat_map(|a| &mut a.feats) {
        f.wirkungen = of(&f.id);
    }
    for k in c.classes.values_mut() {
        for f in &mut k.feats {
            f.wirkungen = of(&f.id);
        }
        for f in &mut k.features {
            f.wirkungen = of(&crate::talent::feature_id(&k.id, &f.name));
        }
    }
    c
});

/// id aus einem Namen: klein, Umlaute aufgelöst, Bindestriche.
pub fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.to_lowercase().chars() {
        match c {
            'ä' => out.push_str("ae"),
            'ö' => out.push_str("oe"),
            'ü' => out.push_str("ue"),
            'ß' => out.push_str("ss"),
            c if c.is_ascii_alphanumeric() => out.push(c),
            _ if !out.is_empty() && !out.ends_with('-') => out.push('-'),
            _ => {}
        }
    }
    out.trim_end_matches('-').to_string()
}

/// Gerüst für eine eigene Klasse: ausgewogene Werte, sofort spielbar.
pub fn class_template(name: &str) -> Class {
    let mut c = BUILTIN.classes["klingenmeister"].clone();
    c.id = slug(name);
    c.name = name.into();
    c.text = "Eigene Klasse.".into();
    c.hp = 8;
    c.key = Attr::ALL.to_vec();
    c.skills.clear();
    c.free_skills = 4;
    c.armor = "mittel".into();
    c.kit = vec!["dolch".into(), "lederwams".into()];
    c.features.clear();
    c.feats.clear();
    c
}

impl Catalog {
    pub fn builtin() -> Catalog {
        BUILTIN.clone()
    }

    /// Nimmt eigene Inhalte auf. Fehlende ids werden aus dem Namen gebildet;
    /// fehlerhafte Einträge werden übersprungen und gemeldet.
    pub fn add(&mut self, h: Homebrew) -> Vec<String> {
        let mut bad = Vec::new();
        macro_rules! put {
            ($items:expr, $map:expr) => {
                for mut x in $items {
                    if x.id.is_empty() {
                        x.id = slug(&x.name);
                    }
                    if x.id.is_empty() {
                        bad.push("Eintrag ohne Namen".to_string());
                        continue;
                    }
                    $map.insert(x.id.clone(), x);
                }
            };
        }
        put!(h.skills, self.skills);
        put!(h.elements, self.elements);
        put!(h.forms, self.forms);
        put!(h.effects, self.effects);
        put!(h.conditions, self.conditions);
        put!(h.actions, self.actions);
        put!(h.backgrounds, self.backgrounds);
        put!(h.equipment.armors, self.armors);
        put!(h.equipment.gear, self.gear);
        for mut w in h.equipment.weapons {
            if w.id.is_empty() {
                w.id = slug(&w.name);
            }
            match pnp_core::dice::check(&w.damage) {
                Some(e) => bad.push(format!("Waffe „{}“: {e}", w.name)),
                None => {
                    self.weapons.insert(w.id.clone(), w);
                }
            }
        }
        for mut a in h.ancestries {
            if a.id.is_empty() {
                a.id = slug(&a.name);
            }
            if a.id.is_empty() || a.hp <= 0 || a.speed <= 0 {
                bad.push(format!("Volk „{}“: Name, Lebenspunkte und Tempo nötig", a.name));
                continue;
            }
            for h in &mut a.heritages {
                if h.id.is_empty() {
                    h.id = format!("{}-{}", a.id, slug(&h.name));
                }
            }
            for f in std::mem::take(&mut a.feats) {
                let f = self.put_feat(f, FeatKind::Volk, &a.id);
                a.feats.push(f);
            }
            self.ancestries.insert(a.id.clone(), a);
        }
        for mut k in h.classes {
            if k.id.is_empty() {
                k.id = slug(&k.name);
            }
            if k.id.is_empty() || k.hp <= 0 || k.key.is_empty() {
                bad.push(format!("Klasse „{}“: Name, Lebenspunkte und Schlüsselattribut nötig", k.name));
                continue;
            }
            // fehlende Übungsverläufe: geübt ab Stufe 1, Experte ab 7, Meister ab 15
            for key in ["wahr", "zaeh", "reflex", "wille", "angriff", "ruestung", "sg", "zauber"] {
                k.prof.entry(key.into()).or_insert_with(|| vec![[1, 1], [7, 2], [15, 3]]);
            }
            for f in std::mem::take(&mut k.feats) {
                let f = self.put_feat(f, FeatKind::Klasse, &k.id);
                k.feats.push(f);
            }
            self.classes.insert(k.id.clone(), k);
        }
        for f in h.feats {
            let (kind, owner) = (f.kind, if f.owner.is_empty() { "*".to_string() } else { f.owner.clone() });
            self.put_feat(f, kind, &owner);
        }
        for s in h.spells {
            let spell = crate::forge::forge(&s, self);
            self.spells.insert(spell.name, s);
        }
        bad
    }

    fn put_feat(&mut self, mut f: Feat, kind: FeatKind, owner: &str) -> Feat {
        f.kind = kind;
        f.owner = owner.into();
        f.level = f.level.clamp(1, 20);
        if f.id.is_empty() {
            f.id = format!("{}-{}-{}", slug(&format!("{kind:?}")), slug(owner), slug(&f.name));
        }
        self.feats.insert(f.id.clone(), f.clone());
        f
    }
}
