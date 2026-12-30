//! Kampf beim Gastgeber: Formen, Gegner gegen Gegner, Züge, Rückgängig und Feindseliges von Spielern.
use pnp_core::{apply_json, Actor, Campaign, Env, EventKind, Player, Scene};
use pnp_rules::core_map::core_system;
use pnp_rules::fight::{self, apply, area_hits, distance, in_range, Area};
use pnp_rules::Catalog;
use serde_json::{json, Value};

fn table() -> Campaign {
    let mut c = pnp_core::new_campaign("t", Some(core_system(&Catalog::builtin())));
    c.players.insert("p1".into(), Player { id: "p1".into(), name: "A".into(), ..Player::default() });
    let mut s = Scene::new(20, 12, 'g');
    s.id = "s1".into();
    c.scenes.clear();
    c.scenes.insert("s1".into(), s);
    c.scene = "s1".into();
    c
}

fn run(c: &mut Campaign, a: Value, who: &Actor, chance: f64) -> Result<pnp_core::Applied, String> {
    apply(c, &a, who, &mut Env::with(1, move || chance), &|_, _| None)
}

/// (Figur, Spielstein)
fn spawn(c: &mut Campaign, monster: &str, x: f64, y: f64) -> (String, String) {
    let r = run(c, json!({ "type": "fight.spawn", "scene": "s1", "monster": monster, "point": [x, y] }), &Actor::Gm, 0.5).unwrap();
    let tid = r.result.unwrap().as_str().unwrap().to_string();
    (c.scenes["s1"].tokens[&tid].char.clone(), tid)
}

fn hp(c: &Campaign, cid: &str) -> i32 {
    fight::health(c, cid).unwrap().0
}

#[test]
fn formen_und_entfernungen() {
    let from = (5.5, 5.5);
    assert!(area_hits(Area::Burst(2.5), from, (10.5, 5.5), (12.5, 5.5)));
    assert!(!area_hits(Area::Burst(2.5), from, (10.5, 5.5), (13.5, 5.5)));
    assert!(area_hits(Area::Cone(4.0), from, (8.0, 5.5), (8.5, 7.5)));
    assert!(!area_hits(Area::Cone(4.0), from, (8.0, 5.5), (3.5, 5.5)), "nicht nach hinten");
    assert!(area_hits(Area::Line(6.0), from, (6.0, 5.5), (11.5, 5.5)));
    assert!(!area_hits(Area::Line(6.0), from, (6.0, 5.5), (8.5, 7.5)));
    assert!(area_hits(Area::Wall(4.0), from, (9.5, 5.5), (9.5, 7.0)));
    assert!(!area_hits(Area::Wall(4.0), from, (9.5, 5.5), (11.5, 5.5)));
    assert!(in_range(distance((1.5, 1.5, 1.0), (2.5, 2.5, 1.0)), 1), "schräg daneben ist Nahkampf");
    assert!(!in_range(distance((1.5, 1.5, 1.0), (3.5, 1.5, 1.0)), 1));
    assert!(in_range(distance((1.5, 1.5, 1.0), (4.0, 2.0, 2.0)), 2), "große Figuren zählen ab dem Rand");
}

#[test]
fn angriff_zug_und_rueckgaengig() {
    let mut c = table();
    let (a, _) = spawn(&mut c, "ork", 3.5, 3.5);
    let (b, tb) = spawn(&mut c, "strauchdieb", 4.5, 3.5);
    assert_eq!(c.chars[&a].kind, "monster");
    run(&mut c, json!({ "type": "fight.start", "scene": "s1" }), &Actor::Gm, 0.5).unwrap();
    assert!(c.combat.on && c.combat.list.values().all(|e| e.init.is_some()));
    let before = hp(&c, &b);
    let hit = json!({ "type": "fight.attack", "who": a, "scene": "s1", "attack": 0, "target": tb });
    let r = run(&mut c, hit.clone(), &Actor::Gm, 0.99).unwrap();
    assert!(hp(&c, &b) < before);
    assert!(r.events.iter().any(|e| matches!(&e.kind, EventKind::Fx { hits, .. } if hits[0].kind == "dmg")));
    let entry = |c: &Campaign| c.combat.list.values().find(|e| e.char == a).unwrap().clone();
    assert_eq!(entry(&c).attacks, 1);
    // zweiter Angriff: −5
    run(&mut c, hit, &Actor::Gm, 0.5).unwrap();
    assert!(c.log.values().last().unwrap().roll.as_ref().unwrap().formula.ends_with("+7"));
    run(&mut c, json!({ "type": "fight.undo" }), &Actor::Gm, 0.5).unwrap();
    run(&mut c, json!({ "type": "fight.undo" }), &Actor::Gm, 0.5).unwrap();
    assert_eq!((hp(&c, &b), entry(&c).attacks), (before, 0));
    assert!(run(&mut c, json!({ "type": "fight.undo" }), &Actor::Gm, 0.5).is_err());
    // Schild heben zählt zur RK und verfällt am nächsten eigenen Zug
    run(&mut c, json!({ "type": "fight.act", "who": a, "what": "schild" }), &Actor::Gm, 0.5).unwrap();
    assert!(entry(&c).shield);
    run(&mut c, json!({ "type": "combat.next" }), &Actor::Gm, 0.5).unwrap();
    run(&mut c, json!({ "type": "combat.next" }), &Actor::Gm, 0.5).unwrap();
    assert!(!entry(&c).shield || c.combat.turn != entry(&c).id);
}

#[test]
fn flaechenzauber_zustaende_und_niederlage() {
    let mut c = table();
    let (drache, _) = spawn(&mut c, "jungdrache", 3.0, 5.0);
    let (w1, t1) = spawn(&mut c, "wichtel", 7.5, 5.5);
    let (w2, _) = spawn(&mut c, "wichtel", 8.5, 6.5);
    let (fern, _) = spawn(&mut c, "wichtel", 18.5, 1.5);
    assert_eq!(c.chars[&w2].name, "Zankwichtel 2");
    let cast = json!({ "type": "fight.cast", "who": drache, "scene": "s1", "spell": 0, "point": [8.0, 5.5] });
    run(&mut c, cast.clone(), &Actor::Gm, 0.4).unwrap();
    assert!(hp(&c, &w1) == 0 && hp(&c, &w2) == 0 && hp(&c, &fern) > 0);
    assert!(fight::conditions(&c.chars[&w1]).contains_key("bewusstlos"));
    assert_eq!(c.scenes["s1"].tokens[&t1].conds.get("bewusstlos"), Some(&true));
    assert_eq!(fight::fighter(&c, &drache, &|_, _| None).unwrap().powers[0].left, Some(2));
    run(&mut c, json!({ "type": "fight.cond", "who": fern, "cond": "brennend", "stage": 3 }), &Actor::Gm, 0.5).unwrap();
    // Besiegte werden übersprungen, Brennen schadet am Zugende
    run(&mut c, json!({ "type": "fight.start", "scene": "s1" }), &Actor::Gm, 0.5).unwrap();
    let start = hp(&c, &fern);
    for _ in 0..4 {
        run(&mut c, json!({ "type": "combat.next" }), &Actor::Gm, 0.1).unwrap();
        let turn = &c.combat.list[&c.combat.turn].char;
        assert!(turn != &w1 && turn != &w2);
    }
    assert!(hp(&c, &fern) < start);
    run(&mut c, json!({ "type": "fight.cleanup" }), &Actor::Gm, 0.5).unwrap();
    assert!(!c.chars.contains_key(&w1) && !c.scenes["s1"].tokens.contains_key(&t1) && c.chars.contains_key(&drache));
}

#[test]
fn spieler_duerfen_nur_das_eigene() {
    let mut c = table();
    let (me, tm) = spawn(&mut c, "strauchdieb", 3.5, 3.5);
    let (foe, tf) = spawn(&mut c, "ork", 15.5, 3.5);
    c.chars[&me].owners.insert("p1".into(), true);
    c.chars[&me].kind = "pc".into();
    let p = Actor::player("p1");
    let attack = |who: &str, target: &str| json!({ "type": "fight.attack", "who": who, "scene": "s1", "attack": 0, "target": target });
    assert!(run(&mut c, attack(&foe, &tm), &p, 0.9).unwrap_err().contains("gehört dir nicht"));
    assert!(run(&mut c, attack(&me, &tf), &p, 0.9).unwrap_err().contains("zu weit"));
    for kind in ["fight.spawn", "fight.start", "fight.hp", "fight.undo", "fight.cond", "fight.monster_save", "combat.next", "combat.start"] {
        assert!(run(&mut c, json!({ "type": kind, "who": me, "scene": "s1" }), &p, 0.5).is_err(), "{kind}");
    }
    assert!(run(&mut c, attack(&me, &tf), &Actor::player("fremd"), 0.5).is_err());
    // Verdecktes lässt sich nicht anvisieren
    c.scenes["s1"].tokens[&tf].x = 4.5;
    c.scenes["s1"].tokens[&tf].hidden = true;
    assert!(run(&mut c, attack(&me, &tf), &p, 0.9).unwrap_err().contains("gibt es nicht"));
    c.scenes["s1"].tokens[&tf].hidden = false;
    // Im Kampf nur im eigenen Zug und nur mit freien Aktionen
    run(&mut c, json!({ "type": "fight.start", "scene": "s1" }), &Actor::Gm, 0.5).unwrap();
    let mine = c.combat.list.values().find(|e| e.char == me).unwrap().id.clone();
    c.combat.turn = c.combat.list.keys().find(|k| **k != mine).unwrap().clone();
    assert!(run(&mut c, attack(&me, &tf), &p, 0.9).unwrap_err().contains("nicht am Zug"));
    c.combat.turn = mine;
    c.combat.list.values_mut().for_each(|e| e.actions = 1);
    run(&mut c, attack(&me, &tf), &p, 0.9).unwrap();
    assert!(run(&mut c, attack(&me, &tf), &p, 0.9).is_err());
    // Spieler sehen weder Gegnerwerte noch den Rückgängig-Speicher
    let view = pnp_core::view_for(&c, "p1");
    assert!(view.extra.is_empty() && !view.chars.contains_key(&foe));
    // die alten Aktionen laufen unverändert über pnp-core
    apply_json(&mut c, &json!({ "type": "combat.end" }), &Actor::Gm, &mut Env::new()).unwrap();
}

#[test]
fn eigene_gegner() {
    let mut c = table();
    let m = json!({ "name": "  Kartoffelgolem ", "level": 2, "hp": 999999, "ac": 1, "art": "<script>", "attacks": [{ "name": "Wurf", "bonus": 5, "damage": "1d6+2" }] });
    run(&mut c, json!({ "type": "fight.monster_save", "monster": m }), &Actor::Gm, 0.5).unwrap();
    let own = fight::bestiary(&c).into_iter().next().unwrap();
    assert!(own.name == "Kartoffelgolem" && own.hp == 5000 && own.ac == 5 && own.art.starts_with("gi:") && fight::is_own_monster(&c, &own.id));
    let (cid, _) = spawn(&mut c, &own.id, 2.5, 2.5);
    assert_eq!(hp(&c, &cid), 5000);
    let bad = json!({ "name": "x", "attacks": [{ "name": "y", "damage": "kaputt(" }] });
    assert!(run(&mut c, json!({ "type": "fight.monster_save", "monster": bad }), &Actor::Gm, 0.5).is_err());
    run(&mut c, json!({ "type": "fight.monster_del", "id": own.id }), &Actor::Gm, 0.5).unwrap();
    assert!(!fight::is_own_monster(&c, &own.id));
}
