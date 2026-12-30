use super::*;
use pnp_core::{Actor, Env};

fn apply(c: &mut Campaign, a: &Value) -> Result<(), String> {
    pnp_rules::fight::apply(c, a, &Actor::Gm, &mut Env::new(), &|_, _| None).map(drop)
}

/// Hof bei Nacht: ein Held, zwei Figuren, ein Wolf, ein verborgener Räuber, eine verborgene Truhe, eine Tür, ein Handout.
fn table() -> Campaign {
    let mut c = pnp_core::data::demo_campaign();
    let sid = c.scene.clone();
    let hero = c.chars.values().find(|x| x.kind == "pc").unwrap().id.clone();
    for (id, name, kind) in [("jost", "Jost Krummbein", "npc"), ("hedda", "Hedda", "npc"), ("wolf", "Grauwolf", "monster"), ("dieb", "Räuber", "monster")] {
        let mut ch = Char::new();
        (ch.id, ch.name, ch.kind, ch.desc, ch.shared) = (id.into(), name.into(), kind.into(), "aus dem Hof".into(), true);
        ch.ai = (kind == "npc").then(|| pnp_core::Ai { on: true, persona: "brummig".into(), knows: "Der Schatz liegt im Brunnen.".into(), goal: "reich werden".into(), ..Default::default() });
        c.chars.insert(id.into(), ch);
    }
    c.handouts.clear();
    c.handouts.insert("h1".into(), pnp_core::state::Handout { id: "h1".into(), title: "Zerrissener Brief".into(), ..Default::default() });
    let sc = &mut c.scenes[&sid];
    sc.tokens.clear();
    sc.weather.clear();
    sc.tint.clear();
    sc.fog.mode = "off".into();
    let mut rows = vec!["f".repeat(sc.w); sc.h];
    rows[2].replace_range(5..6, "D");
    sc.rows = rows;
    for (id, cid, layer, name, x, y, hidden) in [
        ("th", hero.as_str(), "token", "Held", 2, 2, false),
        ("tj", "jost", "token", "Jost", 9, 2, false),
        ("te", "hedda", "token", "Hedda", 3, 4, false),
        ("tw", "wolf", "token", "Grauwolf", 4, 8, false),
        ("td", "dieb", "token", "Räuber", 6, 6, true),
        ("tk", "", "prop", "Truhe", 2, 5, true),
    ] {
        let t = Token { id: id.into(), char: cid.into(), layer: layer.into(), name: name.into(), x: x as f64 + 0.5, y: y as f64 + 0.5, hidden, ..Token::new() };
        sc.tokens.insert(id.into(), t);
    }
    c
}

#[test]
fn jedes_angebot_laesst_sich_ausfuehren() {
    let c = table();
    let mut kinds = [false; 7];
    for seed in 0..60 {
        let offers = offers(&c, seed);
        for (i, list) in offers.iter().enumerate() {
            assert!((2..=LIST).contains(&list.len()), "{i}: {list:?}");
            assert!(list.iter().any(|o| o.mv.is_none()), "{list:?}");
            let mut keys: Vec<&str> = list.iter().map(|o| o.key.as_str()).collect();
            keys.sort_unstable();
            keys.dedup();
            assert_eq!(keys.len(), list.len(), "{list:?}");
            for offer in list {
                assert!(!sentence(&c, offer, seed).is_empty());
                let Some(mv) = &offer.mv else { continue };
                let plan = plan(&c, mv).unwrap_or_else(|e| panic!("{offer:?}: {e}"));
                let mut sim = c.clone();
                for a in plan.actions.iter().chain(plan.walk.iter().flat_map(|w| &w.1)) {
                    apply(&mut sim, a).unwrap_or_else(|e| panic!("{offer:?}: {e}: {a}"));
                }
                match mv {
                    Move::Npc { .. } => kinds[0] = true,
                    Move::Talk { .. } => kinds[1] = true,
                    Move::Weather { .. } | Move::Tint { .. } => kinds[2] = true,
                    Move::Door { .. } => kinds[3] = true,
                    Move::Reveal { .. } => kinds[4] = true,
                    Move::Handout { .. } => kinds[5] = true,
                    Move::Check { .. } | Move::Fight | Move::Way { .. } => kinds[6] = true,
                }
            }
        }
    }
    assert_eq!(kinds, [true; 7]);
}

#[test]
fn ohne_figuren_und_karte_bleibt_das_erzaehlen() {
    let mut c = table();
    c.scene = "weg".into();
    let offers = offers(&c, 3);
    let ideas = suggest(&c, &offers, &[], 3);
    assert_eq!(ideas.len(), 3);
    assert!(ideas.iter().all(|i| !i.text.is_empty()), "{ideas:?}");
    assert!(ideas[1].offer.mv.is_none());
    assert!(!brief(&c).contains("Anwesende"));
    assert!(!incident(&c, &[], 5).text.is_empty());
}

#[test]
fn drei_verschiedene_und_nicht_dieselben_noch_einmal() {
    let c = table();
    let offers = offers(&c, 7);
    let first = suggest(&c, &offers, &[], 7);
    assert_eq!(first.iter().map(|i| i.offer.cat).collect::<Vec<_>>(), [Category::Trouble, Category::Figure, Category::Discovery]);
    let recent: Vec<String> = first.iter().map(|i| i.offer.key.clone()).collect();
    let second = suggest(&c, &offers, &recent, 8);
    assert!(second.iter().all(|i| !recent.contains(&i.offer.key)), "{second:?}");
}

#[test]
fn das_modell_waehlt_nur_aus_der_liste() {
    let c = table();
    let offers = offers(&c, 1);
    let base = suggest(&c, &offers, &[], 1);
    let pick = offers[2].iter().find(|o| o.mv.is_some()).unwrap().clone();
    let raw = [
        RawIdea { kind: 0, choice: "Drache_erscheint".into(), text: "Ein Drache verbrennt alles.".into(), says: String::new() },
        RawIdea { kind: 2, choice: pick.key.to_uppercase(), text: "Ihr entdeckt etwas Glänzendes im Staub.".into(), says: "Unsinn".into() },
    ];
    let ideas = from_model(&c, &offers, &base, &raw, 1);
    assert_eq!(ideas[0], base[0], "Erfundenes ändert nichts");
    assert_eq!(ideas[1], base[1]);
    assert_eq!((&ideas[2].offer, ideas[2].ai, ideas[2].says.as_str()), (&pick, true, ""));
}

#[test]
fn ausfuehren_prueft_den_jetzigen_stand() {
    let mut c = table();
    let sid = c.scene.clone();
    let chest = Move::Reveal { scene: sid.clone(), token: "tk".into() };
    let gate = Move::Door { scene: sid.clone(), x: 5, y: 2, open: true };
    let brief = Move::Handout { id: "h1".into() };
    for mv in [&chest, &gate, &brief] {
        for a in plan(&c, mv).unwrap().actions {
            apply(&mut c, &a).unwrap();
        }
        assert!(plan(&c, mv).is_err(), "nicht zweimal: {mv:?}");
    }
    // Die Gruppe ist weitergezogen
    let rain = Move::Weather { scene: sid, weather: "rain" };
    assert!(plan(&c, &rain).is_ok());
    c.scene = "anderswo".into();
    assert!(plan(&c, &rain).is_err() && plan(&c, &Move::Fight).is_err());
    assert!(plan(&c, &Move::Talk { a: "jost".into(), b: "hedda".into() }).is_err());
}

#[test]
fn was_alle_hoeren_kennt_keine_geheimnisse() {
    let c = table();
    let about = about(&c, "jost");
    assert!(about.contains("brummig"), "{about}");
    assert!(!about.contains("Schatz") && !about.contains("reich"), "{about}");
    assert!(!brief(&c).contains("Schatz"));
    assert!(!place(&c).contains("Räuber"));
}

#[test]
fn gespraech_ohne_modell_und_was_davon_bleibt() {
    let mut c = table();
    for n in 0..5 {
        let d = fallback_dialog(&c, "jost", "hedda", if n == 4 { "der Brunnen" } else { "" }, n);
        assert_eq!(d.lines.len(), 4);
        assert_eq!((d.lines[0].0.as_str(), d.lines[1].0.as_str()), ("jost", "hedda"));
        assert!(d.lines.iter().all(|l| l.1.chars().count() <= 140), "{d:?}");
    }
    let d = dialog_from("jost", "hedda", &[(true, "Still.".into()), (false, "Warum?".into())]);
    assert_eq!(d.lines, [("hedda".to_string(), "Still.".to_string()), ("jost".into(), "Warum?".into())]);
    let actions = remember(&c, "jost", "hedda", &d.lines);
    assert_eq!(actions.len(), 2);
    for a in &actions {
        apply(&mut c, a).unwrap();
    }
    assert!(c.chars["jost"].ai.as_ref().unwrap().memory.contains("Hedda"));
    assert!(remember(&c, "jost", "hedda", &[]).is_empty());
}
