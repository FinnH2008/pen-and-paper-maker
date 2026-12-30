use super::*;
use crate::ki::draft::{adventure_actions, Adventure, ChoiceD, MonsterD, NodeD, NpcSeed};

const WISH: &str = "eine alte Höhle mit Drachen am Ende als Boss";

fn apply(c: &mut Campaign, actions: &[Value]) {
    for a in actions {
        pnp_rules::fight::apply(c, a, &Actor::Gm, &mut Env::new(), &|_, _| None).unwrap_or_else(|e| panic!("{e}: {a}"));
    }
}

fn story() -> Campaign {
    let mut c = pnp_core::data::demo_campaign();
    let node = |key: usize, to: usize, title: &str, place: &str| NodeD {
        key,
        kind: if key == 3 { "fight".into() } else { "scene".into() },
        title: title.into(),
        text: format!("Ihr seid hier: {title}."),
        choices: if to > 0 { vec![ChoiceD { text: "weiter".into(), to, check: None }] } else { Vec::new() },
        npcs: if key == 1 { vec![NpcSeed { name: "Irma".into(), persona: "mürrisch".into(), ..NpcSeed::default() }] } else { Vec::new() },
        place: place.into(),
        gm: "GEHEIM: Irma ist die Hexe".into(),
        ..NodeD::default()
    };
    let a = Adventure { title: "Moor".into(), nodes: vec![node(1, 2, "Das Dorf", "ein Dorf am Rand"), node(2, 3, "Der Weg zum Sumpf", "ein Sumpfpfad"), node(3, 0, "Die Höhle", "eine Höhle")] };
    let actions = adventure_actions(&a, &c, true);
    apply(&mut c, &actions);
    c
}

#[test]
fn die_eingabe_hat_vorrang() {
    assert_eq!(place_of(WISH), Some(("cave", "natural")));
    assert_eq!(place_of("Der Weg zum Sumpf"), Some(("forest", "swamp")));
    assert_eq!(place_of("Die Dorfbewohner tuscheln in der Taverne"), Some(("tavern", "tavern")));
    assert_eq!(place_of("Sie hören Kamine knistern und Pinsel kratzen"), None);
    assert_eq!((enemy_word("Drachen"), enemy_word("Höhlendrache"), enemy_word("Drachenblut"), enemy_word("Borke"), enemy_word("Orkan")), (Some("jungdrache"), Some("jungdrache"), None, None, None));
    // Das Modell hat ein Moor geliefert: Ort, Name, Text und Boss richten sich trotzdem nach der Eingabe
    let c = story();
    let mut d = SceneDraft {
        name: "Moor des Fluches".into(),
        description: "Nebel liegt über dem Sumpf.".into(),
        kind: "forest".into(),
        theme: "swamp".into(),
        w: 80,
        h: 12,
        monsters: vec![MonsterD { name: "Irrlicht".into(), count: 40, ..MonsterD::default() }],
        ..SceneDraft::default()
    };
    fit(&mut d, &Brief::wish(WISH), &c, 5);
    assert_eq!((d.kind.as_str(), d.theme.as_str(), d.w, d.h), ("cave", "natural", 48, 16));
    assert_eq!((d.name.as_str(), d.description.as_str(), d.tint.as_str()), ("Tropfsteinhöhle", "", "cave"));
    let boss: Vec<_> = d.beasts.iter().filter(|b| b.boss).collect();
    assert_eq!((boss.len(), boss[0].id.as_str(), boss[0].count), (1, "jungdrache", 1));
    assert!(d.beasts.iter().map(|b| b.count).sum::<u32>() <= party(&c).0 + 3, "{:?}", d.beasts);
    assert!(basis(&d, &Brief::wish(WISH), 1).join(" ").contains("Boss Junger Glutdrache"));
    let pool = pnp_rules::pool::all(&c);
    assert!(!d.chests.is_empty() && d.chests.iter().flat_map(|c| &c.items).all(|i| pool.iter().any(|p| p.name == i.0)), "{:?}", d.chests);
}

#[test]
fn boss_steht_am_fernsten_ende() {
    let mut c = story();
    let d = from_keywords(&Brief::wish(WISH), &c, 11);
    assert_eq!(d.kind, "cave");
    let (sid, actions) = scene_actions(&d, &c, 11);
    apply(&mut c, &actions);
    let spawn = pnp_core::mapgen::generate_map(&pnp_core::mapgen::Options { kind: d.kind.clone(), theme: d.theme.clone(), w: d.w, h: d.h, seed: Some(11), fill: 0.7 }).spawn;
    let sc = &c.scenes[&sid];
    let dist = |t: &pnp_core::Token| (t.x - spawn.x).hypot(t.y - spawn.y);
    let dragon = sc.tokens.values().find(|t| t.name == "Junger Glutdrache").expect("Drache");
    assert!(sc.tokens.values().filter(|t| !t.char.is_empty()).all(|t| dist(t) <= dist(dragon) + 1.5));
    assert_eq!(sc.tokens.values().filter(|t| t.name.starts_with("Junger Glutdrache")).count(), 1);
    // jeder hat seinen Platz, niemand steht unter dem Drachen
    assert!(dist(dragon) > 10.0);
    let foes: Vec<_> = sc.tokens.values().filter(|t| c.chars.get(&t.char).is_some_and(|x| x.kind == "monster")).collect();
    for (i, a) in foes.iter().enumerate() {
        assert!(foes[i + 1..].iter().all(|b| (a.x - b.x).abs().max((a.y - b.y).abs()) >= (a.size.max(1.0) + b.size.max(1.0)) / 2.0 - 0.51), "{foes:?}");
    }
}

#[test]
fn friedlich_und_fallen() {
    let c = story();
    assert!(from_keywords(&Brief::wish("eine friedliche Waldlichtung ohne Gegner"), &c, 1).beasts.is_empty());
    assert!(from_keywords(&Brief::wish("eine Taverne, in der Gläser fallen"), &c, 1).traps.is_empty());
    let d = from_keywords(&Brief::wish("ein Verlies voller Fallen und Skelette"), &c, 1);
    assert!(d.traps.len() == 2 && d.beasts.iter().any(|b| b.id == "klappergerippe"), "{d:?}");
}

#[test]
fn szenen_je_abschnitt_verknuepft_und_geheim() {
    let mut c = story();
    let pid = "spieler";
    let active = c.scene.clone();
    let order: Vec<String> = story_order(&c).iter().map(|n| n.id.clone()).collect();
    // zuerst der letzte, dann der Rest: die Reihenfolge im Atlas stimmt trotzdem
    for (i, id) in [&order[2], &order[0], &order[1]].into_iter().enumerate() {
        let d = section_draft(&c, &c.story.nodes[id], None, 20 + i as u32);
        let (_, actions) = accept(&c, id, &d).unwrap();
        apply(&mut c, &actions);
    }
    assert_eq!(c.scene, active, "keine neue Szene wird aktiv");
    let owned: Vec<String> = order.iter().map(|id| c.story.nodes[id].scene.clone()).collect();
    let scenes: Vec<&str> = owned.iter().map(String::as_str).collect();
    let x: Vec<f64> = scenes.iter().map(|s| c.world.places[*s].x).collect();
    assert!(x[0] < x[1] && x[1] < x[2], "{x:?}");
    let way = |a: &str, b: &str| c.world.exits.values().filter(|e| e.from == a && e.to == b).count();
    assert_eq!((way(scenes[0], scenes[1]), way(scenes[1], scenes[0]), way(scenes[1], scenes[2]), way(scenes[0], scenes[2])), (1, 1, 1, 0));
    assert!(c.scenes[scenes[1]].name.contains("Sumpf") && c.world.places[scenes[2]].note.contains("Die Höhle"));
    assert!(c.scenes[scenes[0]].extra["sound"]["amb"].is_object());
    // Irma steht im Dorf, wird nicht verdoppelt und bleibt der Gruppe unbekannt, bis sie dort war
    let irma: Vec<_> = c.chars.values().filter(|x| x.name == "Irma").map(|x| x.id.clone()).collect();
    assert_eq!(irma.len(), 1);
    assert!(c.scenes[scenes[0]].tokens.values().any(|t| t.char == irma[0]));
    let view = pnp_core::view_for(&c, pid);
    assert!(!view.chars.contains_key(&irma[0]) && view.scenes.len() == 1);
    let wire = serde_json::to_string(&view).unwrap();
    for secret in ["GEHEIM", "Irma", "Die Höhle", "Abschnitt „", scenes[2]] {
        assert!(!wire.contains(secret), "{secret}");
    }
    apply(&mut c, &[json!({ "type": "scene.activate", "id": scenes[0] })]);
    assert!(pnp_core::view_for(&c, pid).chars.contains_key(&irma[0]));
    // vorhandene Szenen werden nicht noch einmal angelegt
    assert!(order.iter().all(|id| has_scene(&c, &c.story.nodes[id])));
}

#[test]
fn selbst_geschriebene_abschnitte_in_reihenfolge_verbunden() {
    let mut c = pnp_core::data::demo_campaign();
    for (i, t) in ["In der Taverne", "Im Wald"].iter().enumerate() {
        let id = format!("n{i}");
        apply(&mut c, &[json!({ "type": "set", "path": ["story", "nodes", id], "value": { "id": id, "title": t, "y": i * 100, "text": "" } })]);
    }
    for id in ["n0", "n1"] {
        let d = section_draft(&c, &c.story.nodes[id], None, 3);
        let (_, actions) = accept(&c, id, &d).unwrap();
        apply(&mut c, &actions);
    }
    let (a, b) = (&c.story.nodes["n0"].scene, &c.story.nodes["n1"].scene);
    assert!(c.world.exits.values().any(|e| &e.from == a && &e.to == b));
    assert!(c.scenes[a].name == "In der Taverne");
}
