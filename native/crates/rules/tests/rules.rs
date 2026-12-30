use pnp_core::{dice, field_value, FieldValue};
use pnp_rules::approval::{average, price_hint};
use pnp_rules::catalog::{class_template, slug};
use pnp_rules::character::{max_spell_rank, InvItem};
use pnp_rules::core_map::{core_system, key, to_core_char};
use pnp_rules::creation::{self, feat_options, slots, Slot};
use pnp_rules::forge::limit_rank;
use pnp_rules::*;

fn draft(class: &str, level: u8) -> Draft {
    Draft { class: class.into(), level, ..Draft::default() }
}

fn built(cat: &Catalog, class: &str, level: u8, seed: u64) -> Sheet {
    let d = autobuild(draft(class, level), cat, seed);
    Sheet::from_draft(d, cat).unwrap_or_else(|p| panic!("{class} {level} #{seed}: {p:?}"))
}

fn valid(formula: &str) {
    assert_eq!(dice::check(formula), None, "{formula}");
}

#[test]
fn data_is_complete_and_consistent() {
    let c = Catalog::builtin();
    assert!(c.classes.len() >= 12 && c.ancestries.len() >= 8 && c.backgrounds.len() >= 20);
    assert_eq!(c.skills.len(), 16);
    for b in c.backgrounds.values() {
        assert!(c.feats.contains_key(&b.feat), "{} -> {}", b.name, b.feat);
        assert!(c.skills.contains_key(&b.skill));
    }
    for k in c.classes.values() {
        for id in &k.kit {
            assert!(
                c.weapons.contains_key(id) || c.armors.contains_key(id) || c.gear.contains_key(id),
                "{}: {id}",
                k.name
            );
        }
        for s in &k.skills {
            assert!(c.skills.contains_key(s), "{}: {s}", k.name);
        }
    }
    for a in c.ancestries.values() {
        assert!(a.heritages.len() >= 3);
    }
    let owned: usize = c.ancestries.values().map(|a| a.feats.len()).sum::<usize>()
        + c.classes.values().map(|k| k.feats.len()).sum::<usize>();
    assert!(c.feats.len() > owned + 60, "doppelte Talent-ids? {} / {owned}", c.feats.len());
    for w in c.weapons.values() {
        valid(&w.damage);
    }
    assert!(c.spells.len() >= 40);
}

#[test]
fn every_class_builds_at_level_1_and_20() {
    let cat = Catalog::builtin();
    for class in cat.classes.keys() {
        for level in [1, 20] {
            for seed in 0..6 {
                let s = built(&cat, class, level, seed);
                assert!(s.stats.hp_max > 0 && s.stats.ac >= 10 && s.stats.speed > 0);
                for st in &s.stats.strikes {
                    valid(&st.damage);
                }
                for spec in &s.build.spells {
                    let sp = forge(spec, &cat);
                    assert!(sp.rank <= max_spell_rank(level), "{}", sp.name);
                    sp.formulas.iter().for_each(|f| valid(&f.1));
                }
            }
        }
    }
}

#[test]
fn every_ancestry_and_every_level_builds() {
    let cat = Catalog::builtin();
    for (i, a) in cat.ancestries.keys().enumerate() {
        let d = Draft { ancestry: a.clone(), level: 1 + i as u8, ..Draft::default() };
        Sheet::from_draft(autobuild(d, &cat, i as u64), &cat).unwrap();
    }
    for level in 1..=20 {
        built(&cat, "schattenlaeufer", level, u64::from(level));
    }
}

#[test]
fn autobuild_is_deterministic_and_keeps_choices() {
    let cat = Catalog::builtin();
    let start = Draft { name: "Mo".into(), ancestry: "zwerg".into(), level: 3, ..Draft::default() };
    let a = autobuild(start.clone(), &cat, 7);
    assert_eq!(a, autobuild(start, &cat, 7));
    assert_eq!((a.name.as_str(), a.ancestry.as_str()), ("Mo", "zwerg"));
    assert_eq!(autobuild(a.clone(), &cat, 99), a);
}

#[test]
fn steps_validation_and_options() {
    let cat = Catalog::builtin();
    let empty = draft("", 1);
    let problems = validate(&empty, &cat);
    for step in [Step::Idee, Step::Volk, Step::Herkunft, Step::Klasse] {
        assert!(problems.iter().any(|p| p.step == step && p.blocking), "{step:?}");
    }
    assert!(Sheet::from_draft(empty.clone(), &cat).is_err());
    assert!(!creation::steps(&draft("klingenmeister", 1), &cat).contains(&Step::Zauber));
    assert!(creation::steps(&draft("formelweber", 1), &cat).contains(&Step::Zauber));
    assert!(creation::options(&empty, &cat, Step::Klasse).len() >= 12);
    let mut d = autobuild(draft("klingenmeister", 1), &cat, 1);
    d.free_boosts = vec![Attr::Kra; 4];
    assert!(validate(&d, &cat).iter().any(|p| p.step == Step::Attribute));
    let mut d = autobuild(draft("klingenmeister", 1), &cat, 1);
    d.choices.get_mut(&1).unwrap().class_feat = Some("gibt-es-nicht".into());
    assert!(validate(&d, &cat).iter().any(|p| p.step == Step::Talente));
}

#[test]
fn attributes_and_hp() {
    let cat = Catalog::builtin();
    let s = built(&cat, "zorntraeger", 20, 3);
    // Schlüsselattribut bekommt jede Stärke: hoch, aber nicht über +7
    assert!((4..=7).contains(&s.stats.attrs[Attr::Kra as usize]), "{:?}", s.stats.attrs);
    let anc = &cat.ancestries[&s.build.ancestry];
    assert!(s.stats.hp_max >= anc.hp + 20 * 12);
    assert_eq!(s.stats.attack.rank, 4);
}

#[test]
fn level_up_from_1_to_20() {
    let cat = Catalog::builtin();
    let mut sheet = built(&cat, "lichtrufer", 1, 4);
    for level in 2..=20 {
        assert!(sheet.level_up(LevelChoice::default(), &cat).is_err());
        let mut next = sheet.build.clone();
        next.level = level;
        let filled = autobuild(next, &cat, u64::from(level));
        let hp = sheet.stats.hp_max;
        sheet.level_up(filled.choices[&level].clone(), &cat).unwrap_or_else(|p| panic!("{level}: {p:?}"));
        assert!(sheet.stats.hp_max > hp);
        assert_eq!(sheet.play.hp, sheet.stats.hp_max);
    }
    assert!(sheet.level_up(LevelChoice::default(), &cat).is_err());
    assert_eq!(sheet.stats.slots[10], 1);
    let json = serde_json::to_string(&sheet).unwrap();
    assert_eq!(serde_json::from_str::<Sheet>(&json).unwrap(), sheet);
}

#[test]
fn feat_slots_always_have_options() {
    let cat = Catalog::builtin();
    for class in cat.classes.keys() {
        let d = autobuild(draft(class, 20), &cat, 11);
        for level in 1..=20 {
            for slot in slots(&d, &cat, level) {
                if !matches!(slot, Slot::SkillIncrease | Slot::Boosts) {
                    assert!(!feat_options(&d, &cat, level, slot).is_empty(), "{class} {level} {slot:?}");
                }
            }
        }
    }
}

#[test]
fn custom_content() {
    let mut cat = Catalog::builtin();
    let mut klasse = class_template("Sternenkoch");
    klasse.skills = vec!["handwerk".into()];
    let volk = Ancestry { name: "Pilzling".into(), hp: 8, speed: 5, ..Ancestry::default() };
    let bg = Background { name: "Mondbäckerei".into(), skill: "handwerk".into(), ..Background::default() };
    let problems = cat.add(Homebrew {
        classes: vec![klasse],
        ancestries: vec![volk],
        backgrounds: vec![bg],
        ..Homebrew::default()
    });
    assert!(problems.is_empty(), "{problems:?}");
    let d = Draft {
        class: slug("Sternenkoch"),
        ancestry: "pilzling".into(),
        background: "mondbaeckerei".into(),
        level: 20,
        ..Draft::default()
    };
    Sheet::from_draft(autobuild(d, &cat, 5), &cat).unwrap();
    assert_eq!(cat.add(Homebrew { ancestries: vec![Ancestry::default()], ..Homebrew::default() }).len(), 1);
}

#[test]
fn degrees_actions_conditions() {
    assert_eq!(degree(10, 25, 15), Degree::KritErfolg);
    assert_eq!(degree(10, 15, 15), Degree::Erfolg);
    assert_eq!(degree(10, 6, 15), Degree::Fehlschlag);
    assert_eq!(degree(10, 5, 15), Degree::KritFehlschlag);
    assert_eq!(degree(20, 6, 15), Degree::Erfolg);
    assert_eq!(degree(1, 25, 15), Degree::Erfolg);
    let cat = Catalog::builtin();
    let mut conds = play::Conditions::new();
    conds.insert("verlangsamt".into(), 1);
    let mut t = Turn::start(&conds, &cat);
    assert_eq!(t.actions, 2);
    assert_eq!(t.strike(false), Ok(0));
    assert_eq!(t.strike(false), Ok(-5));
    assert!(t.spend("1").is_err());
    assert!(t.spend("R").is_ok() && t.spend("R").is_err());
    conds.insert("veraengstigt".into(), 2);
    conds.insert("kraenkelnd".into(), 1);
    assert_eq!(play::condition_modifier(&conds, &cat, "rk", None), -2, "Status stapelt nicht");
    conds.insert("liegend".into(), 1);
    assert_eq!(play::condition_modifier(&conds, &cat, "rk", None), -4);
    play::end_turn(&mut conds, &cat);
    assert_eq!(conds["veraengstigt"], 1);
    let mut down = play::Conditions::new();
    play::knock_out(&mut down, false);
    play::recovery_check(&mut down, 20);
    assert_eq!(down.get("verwundet"), Some(&1));
    play::knock_out(&mut down, true);
    assert_eq!(down["sterbend"], 3);
    play::recovery_check(&mut down, 2);
    assert!(play::is_dead(&down));
}

#[test]
fn forge_cost_formula_description() {
    let cat = Catalog::builtin();
    let fire = forge(&cat.spells["Feuerball"], &cat);
    assert_eq!((fire.rank, fire.formula.as_str(), fire.effect_id.as_str()), (3, "6d6", "fx:feuer:kugel"));
    assert!(fire.description.contains("6W6") && fire.description.contains("Rang 3"));
    for (name, s) in &cat.spells {
        let sp = forge(s, &cat);
        assert_eq!(&sp.name, name);
        assert!(!sp.overloaded, "{name}");
        sp.formulas.iter().for_each(|f| valid(&f.1));
        assert!(!sp.description.contains('{'), "{}", sp.description);
    }
    // mehr ist teurer
    let mut s = cat.spells["Feuerlanze"].clone();
    let base = forge(&s, &cat).points;
    s.effects[0].strength += 2;
    let strong = forge(&s, &cat).points;
    assert!(strong > base);
    s.side_effects = vec!["chaos".into()];
    assert!(forge(&s, &cat).points < strong);
    let junk = forge(&SpellSpec::default(), &cat);
    assert!(!junk.name.is_empty() && junk.rank >= 1);
}

#[test]
fn random_spells() {
    let cat = Catalog::builtin();
    for seed in 0..600 {
        let max = 1 + (seed % 10) as u8;
        let spec = random_spec(&cat, seed, max, None);
        assert_eq!(spec, random_spec(&cat, seed, max, None));
        let sp = forge(&spec, &cat);
        assert!(sp.rank <= max && !sp.overloaded, "{seed}: {} {}", sp.rank, sp.points);
        sp.formulas.iter().for_each(|f| valid(&f.1));
    }
    let wish = limit_rank(&cat.spells["Wunsch"], &cat, 1);
    assert!(forge(&wish, &cat).rank <= 1);
}

#[test]
fn approval_flow() {
    let cat = Catalog::builtin();
    let sword = Content::Item(CustomItem {
        name: "Sonnenklinge".into(),
        kind: "waffe".into(),
        damage: "6d12".into(),
        effects: vec![Effect::new("angriff", 3)],
        ..CustomItem::default()
    });
    assert_eq!(assess(&sword, 1, &cat).verdict, Verdict::ZuStark);
    let weak = weaken(&sword, 1, &cat);
    assert!(assess(&weak, 1, &cat).verdict <= Verdict::Passend);
    assert_eq!(average("2d6+3"), 10.0);
    assert!(price_hint(5) > price_hint(1));
    let spell = Content::Spell(cat.spells["Meteorschauer"].clone());
    assert_eq!(assess(&spell, 1, &cat).verdict, Verdict::ZuStark);
    assert!(assess(&weaken(&spell, 3, &cat), 3, &cat).verdict <= Verdict::Passend);
    let feat =
        Content::Feat(Feat { name: "Übermensch".into(), effects: vec![Effect::new("rk", 4)], ..Feat::default() });
    assert_eq!(assess(&feat, 1, &cat).verdict, Verdict::ZuStark);

    let mut sheet = built(&cat, "klingenmeister", 1, 2);
    let mut p = Proposal::new("v1", "p1", "c1", 1, sword, "bitte!");
    assert!(p.apply(&mut sheet, &cat).is_err());
    p.modify(weak, "etwas kleiner").unwrap();
    assert!(p.approve("").is_err() && p.accepted() && p.original.is_some());
    let strikes = sheet.stats.strikes.len();
    p.apply(&mut sheet, &cat).unwrap();
    assert_eq!(sheet.stats.strikes.len(), strikes + 1);
    let mut no = Proposal::new("v2", "p1", "c1", 1, feat, "");
    no.reject("nein").unwrap();
    assert!(!no.accepted());
    let back: Proposal = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
    assert_eq!(back, p);
}

#[test]
fn core_mapping_matches_sheet() {
    let cat = Catalog::builtin();
    let system = core_system(&cat);
    for f in &system.fields {
        for formula in f.formula.iter().chain(&f.roll) {
            valid(formula);
        }
    }
    for class in cat.classes.keys() {
        for level in [1, 20] {
            let mut sheet = built(&cat, class, level, 8);
            sheet.play.inventory.push(InvItem {
                id: "schutzring".into(),
                name: "Schutzring".into(),
                qty: 1,
                equipped: true,
                custom: None,
            });
            sheet.refresh(&cat);
            let mut camp = pnp_core::new_campaign("t", Some(system.clone()));
            camp.chars.insert("c".into(), to_core_char(&sheet, &cat, "c"));
            let get = |k: &str| match field_value(&camp, "c", k) {
                Some(FieldValue::Num(v)) => v as i32,
                other => panic!("{k}: {other:?}"),
            };
            let s = &sheet.stats;
            for (k, v) in [
                ("wahrnehmung", s.perception.total),
                ("zaeh", s.fortitude.total),
                ("reflex", s.reflex.total),
                ("wille", s.will.total),
                ("rk", s.ac),
                ("initiative", s.initiative),
                ("klassen_sg", s.class_dc.total),
                ("zauber", s.spell_attack),
                ("zauber_sg", s.spell_dc),
            ] {
                assert_eq!(get(k), v, "{class} {level} {k}");
            }
            for (id, st) in &s.skills {
                assert_eq!(get(&key(id)), st.total, "{class} {level} {id}");
            }
            for item in camp.chars["c"].items.values().filter(|i| !i.roll.is_empty()) {
                valid(&item.roll);
            }
        }
    }
}
