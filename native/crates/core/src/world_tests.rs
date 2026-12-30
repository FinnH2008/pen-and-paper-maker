use super::*;
use crate::state::{new_campaign, Char, Player};
use crate::{apply_json, migrate, view_for, Actor, Env};
use serde_json::json;

fn scene(id: &str, name: &str) -> Scene {
    Scene { id: id.into(), name: name.into(), ..Scene::new(20, 12, 'g') }
}

fn hero(c: &mut Campaign, id: &str, owner: Option<&str>, x: f64, y: f64) {
    let owners = owner.map(|p| (p.to_string(), true)).into_iter().collect();
    c.chars.insert(id.into(), Char { id: id.into(), name: id.to_uppercase(), owners, ..Char::new() });
    let t = Token { id: format!("t-{id}"), name: id.to_uppercase(), char: id.into(), x, y, ..Token::new() };
    c.scenes.get_mut("a").unwrap().tokens.insert(t.id.clone(), t);
}

fn table() -> Campaign {
    let mut c = new_campaign("Welt", None);
    c.scenes.clear();
    for (id, name) in [("a", "Dorf"), ("b", "Wald"), ("c", "Geheime Gruft")] {
        c.scenes.insert(id.into(), scene(id, name));
    }
    c.scene = "a".into();
    for pid in ["p1", "p2"] {
        c.players.insert(pid.into(), Player { id: pid.into(), name: pid.into(), online: true, ..Player::default() });
    }
    hero(&mut c, "anna", Some("p1"), 18.5, 5.5);
    hero(&mut c, "bert", Some("p2"), 3.5, 5.5);
    let exit = Exit { id: "e1".into(), from: "a".into(), x: 19.5, y: 5.5, to: "b".into(), tx: 0.5, ty: 5.5, name: "Oststraße".into(), ..Exit::default() };
    c.world.exits.insert("e1".into(), exit);
    c
}

fn act(c: &mut Campaign, who: &Actor, a: serde_json::Value) -> Result<(), String> {
    apply_json(c, &a, who, &mut Env::with(1, || 0.5)).map(|_| ())
}

#[test]
fn spielleitung_reist_mit_der_gruppe_und_einzelnen() {
    let mut c = table();
    act(&mut c, &Actor::Gm, json!({ "type": "exit.use", "exit": "e1", "tokens": ["t-anna"] })).unwrap();
    assert_eq!(c.scene, "a", "solange jemand zurückbleibt, bleibt der Blick");
    assert!(c.scenes["b"].tokens.contains_key("t-anna") && !c.scenes["a"].tokens.contains_key("t-anna"));
    act(&mut c, &Actor::Gm, json!({ "type": "exit.use", "exit": "e1" })).unwrap();
    assert_eq!(c.scene, "b");
    let (a, b) = (&c.scenes["b"].tokens["t-anna"], &c.scenes["b"].tokens["t-bert"]);
    assert_eq!((a.x, a.y), (0.5, 5.5));
    assert_ne!((a.x, a.y), (b.x, b.y), "keine zwei auf einem Feld");
    assert!(c.world.visited.contains_key("a") && c.world.visited.contains_key("b") && !c.world.visited.contains_key("c"));
}

#[test]
fn spieler_nur_mit_freigabe_am_weg_und_gemeinsam() {
    let mut c = table();
    let p1 = Actor::player("p1");
    let go = json!({ "type": "exit.use", "exit": "e1", "tokens": ["t-bert"] });
    assert!(act(&mut c, &p1, go.clone()).unwrap_err().contains("Spielleitung"));
    c.world.exits["e1"].open = true;
    assert!(act(&mut c, &p1, go.clone()).unwrap_err().contains("BERT"), "Bert steht weit weg");
    assert!(act(&mut c, &Actor::player("p2"), go.clone()).is_err(), "nicht am Weg");
    assert!(act(&mut c, &Actor::player("fremd"), go.clone()).is_err());
    c.world.exits["e1"].hidden = true;
    assert!(act(&mut c, &p1, go.clone()).is_err());
    c.world.exits["e1"].hidden = false;
    c.scenes["a"].tokens["t-bert"].x = 16.5;
    c.combat.on = true;
    assert!(act(&mut c, &p1, go.clone()).is_err());
    c.combat.on = false;
    act(&mut c, &p1, go).unwrap();
    assert_eq!(c.scene, "b");
    assert_eq!(c.scenes["b"].tokens.len(), 2);
    // Wege anderer Karten sind für Spieler tabu.
    assert!(act(&mut c, &p1, json!({ "type": "exit.use", "exit": "e1" })).is_err());
}

#[test]
fn abgemeldete_halten_niemanden_auf_und_doppelte_verschwinden() {
    let mut c = table();
    c.players["p2"].online = false;
    c.world.exits["e1"].open = true;
    let t = Token { id: "alt".into(), char: "anna".into(), x: 9.5, y: 9.5, ..Token::new() };
    c.scenes["b"].tokens.insert("alt".into(), t);
    act(&mut c, &Actor::player("p1"), json!({ "type": "exit.use", "exit": "e1" })).unwrap();
    assert_eq!(c.scenes["b"].tokens.values().filter(|t| t.char == "anna").count(), 1);
}

#[test]
fn spielleitung_aendert_die_welt_und_es_wird_aufgeraeumt() {
    let mut c = new_campaign("Leer", None);
    let sid = c.scene.clone();
    act(&mut c, &Actor::Gm, json!({ "type": "set", "path": ["world", "places", sid], "value": { "x": 40, "y": -3, "note": "Start" } })).unwrap();
    assert_eq!((c.world.places[&sid].x, c.world.places[&sid].note.as_str()), (40.0, "Start"));
    act(&mut c, &Actor::Gm, json!({ "type": "set", "path": ["world", "exits", "w1"], "value": { "from": sid, "x": 999, "y": 2, "to": "gibtsnicht" } })).unwrap();
    let e = &c.world.exits["w1"];
    assert!(e.to.is_empty() && e.x < c.scenes[&sid].w as f64 && e.id == "w1");
    act(&mut c, &Actor::Gm, json!({ "type": "set", "path": ["world", "exits", "w2"], "value": { "from": "weg" } })).unwrap();
    assert!(!c.world.exits.contains_key("w2"));
    act(&mut c, &Actor::Gm, json!({ "type": "set", "path": ["world", "show"], "value": true })).unwrap();
    let copy = migrate(&serde_json::to_value(&c).unwrap()).unwrap();
    assert_eq!(copy.world, c.world);
    c.players.insert("p".into(), Player { id: "p".into(), ..Player::default() });
    let p = Actor::player("p");
    assert!(act(&mut c, &p, json!({ "type": "set", "path": ["world", "show"], "value": false })).is_err());
    // unbekannte Spieler-Eingaben
    assert!(act(&mut c, &p, json!({ "type": "exit.use", "exit": "__proto__" })).is_err());
    assert!(act(&mut c, &p, json!({ "type": "exit.use" })).is_err());
}

#[test]
fn spielersicht_zeigt_nur_besuchtes_und_erst_nach_freigabe() {
    let mut c = table();
    c.world.places.insert("a".into(), Place { x: 0.0, y: 0.0, note: "GEHEIM".into(), ..Place::default() });
    c.world.exits.insert("e2".into(), Exit { id: "e2".into(), from: "a".into(), to: "c".into(), x: 2.5, y: 2.5, hidden: true, ..Exit::default() });
    c.world.pins.insert("n".into(), Pin { id: "n".into(), text: "GEHEIM".into(), ..Pin::default() });
    c.scenes["b"].fog.mode = "manual".into();
    c.scenes["b"].rows[0].replace_range(0..1, "Q");
    let v = view_for(&c, "p1").world;
    assert!(v.places.is_empty() && v.pins.is_empty());
    assert_eq!(v.exits.keys().collect::<Vec<_>>(), ["e1"]);
    assert_eq!(v.exits["e1"].to, "", "Ziel bleibt geheim");
    c.world.show = true;
    let v = view_for(&c, "p1").world;
    assert_eq!(v.places.keys().collect::<Vec<_>>(), ["a"]);
    c.world.visited.insert("b".into(), true);
    let v = view_for(&c, "p1").world;
    assert_eq!(v.places.keys().collect::<Vec<_>>(), ["a", "b"]);
    assert!(v.places["b"].rows.iter().all(|r| r.chars().all(|ch| ch == '?')));
    assert_eq!(v.exits["e1"].to, "b");
    assert!(!serde_json::to_string(&view_for(&c, "p1")).unwrap().contains("GEHEIM"));
}

#[test]
fn anordnen_ohne_ueberlappen_und_kantenfelder() {
    let mut c = table();
    c.world.places.insert("a".into(), Place { x: 100.0, y: 50.0, ..Place::default() });
    let mut all = layout(&c);
    let list: Vec<Area> = all.values().copied().collect();
    for (i, a) in list.iter().enumerate() {
        assert!(list[i + 1..].iter().all(|b| !a.overlaps(b, 0.0)), "{list:?}");
    }
    let east = beside(&all, all["a"], Edge::East, 20.0, 12.0);
    assert!(all.values().all(|o| !east.overlaps(o, 0.0)) && east.x >= 120.0);
    all.insert("x".into(), east);
    let further = beside(&all, all["a"], Edge::East, 20.0, 12.0);
    assert!(further.x > east.x);
    let sc = &mut c.scenes["a"];
    assert_eq!(edge_spot(sc, Edge::West), (0.5, 6.5));
    for r in &mut sc.rows {
        r.replace_range(0..1, "#");
    }
    assert_eq!(edge_spot(sc, Edge::West).0, 1.5);
    assert_eq!(arrival(sc, 5.0, 5.0, 3, &HashSet::new()).len(), 3);
}
