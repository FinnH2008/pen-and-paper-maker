//! Begrenztes Inventar: Kisten, Übergaben und Anträge.
use pnp_core::{apply_json, carry, view_for, Actor, Campaign, Env, Player};
use serde_json::{json, Value};

fn send(c: &mut Campaign, who: &Actor, a: Value) -> Result<(), String> {
    apply_json(c, &a, who, &mut Env::new()).map(|_| ())
}

/// Zwei Helden nebeneinander, dazwischen eine offene Kiste.
fn table() -> Campaign {
    let mut c = pnp_core::data::demo_campaign();
    c.players.insert("p1".into(), Player { id: "p1".into(), name: "A".into(), ..Player::default() });
    for id in ["rika", "tomas"] {
        send(&mut c, &Actor::Gm, json!({ "type": "set", "path": ["chars", id, "owners"], "value": { "p1": true } })).unwrap();
        send(&mut c, &Actor::Gm, json!({ "type": "set", "path": ["chars", id, "items"], "value": {} })).unwrap();
    }
    let scene = c.scene.clone();
    let token = |id: &str, ch: &str, x: f64| json!({ "id": id, "char": ch, "x": x, "y": 5.5 });
    for (id, ch, x) in [("t1", "rika", 5.5), ("t2", "tomas", 6.5)] {
        send(&mut c, &Actor::Gm, json!({ "type": "set", "path": ["scenes", scene, "tokens", id], "value": token(id, ch, x) })).unwrap();
    }
    let loot = json!({ "id": "kiste", "layer": "prop", "name": "Kiste", "x": 5.5, "y": 4.5, "loot": { "state": "open", "items": {
        "a": { "name": "Vollrüstung", "qty": 4 }, "b": { "name": "Rucksack", "qty": 1 }, "p": { "name": "Heiltrank", "qty": 10 } } } });
    send(&mut c, &Actor::Gm, json!({ "type": "set", "path": ["scenes", scene, "tokens", "kiste"], "value": loot })).unwrap();
    c
}

fn take(c: &mut Campaign, item: &str, qty: f64) -> Result<(), String> {
    let scene = c.scene.clone();
    send(c, &Actor::player("p1"), json!({ "type": "loot.take", "scene": scene, "id": "kiste", "item": item, "char": "rika", "qty": qty }))
}

#[test]
fn plaetze_stapel_und_taschen() {
    let mut c = table();
    let max = carry::usage(&c, "rika").unwrap().1;
    assert_eq!(max, 14.0, "12 Plätze und Kraft 2");
    // zehn Tränke sind zwei Stapel
    take(&mut c, "p", 10.0).unwrap();
    assert_eq!(carry::usage(&c, "rika").unwrap().0, 2.0);
    take(&mut c, "a", 2.0).unwrap();
    let e = take(&mut c, "a", 1.0).unwrap_err();
    assert!(e.starts_with("Kein Platz"), "{e}");
    // der Rucksack macht Platz und braucht selbst keinen
    take(&mut c, "b", 1.0).unwrap();
    assert_eq!(carry::usage(&c, "rika").unwrap(), (12.0, max + 6.0));
    take(&mut c, "a", 1.0).unwrap();
}

#[test]
fn gewicht_und_ohne_grenze() {
    let mut c = table();
    send(&mut c, &Actor::Gm, json!({ "type": "set", "path": ["settings", "inventory"], "value": "weight" })).unwrap();
    take(&mut c, "a", 1.0).unwrap();
    assert!(take(&mut c, "a", 3.0).unwrap_err().starts_with("Zu schwer"));
    send(&mut c, &Actor::Gm, json!({ "type": "set", "path": ["settings", "inventory"], "value": "none" })).unwrap();
    take(&mut c, "a", 3.0).unwrap();
    assert_eq!(carry::usage(&c, "rika"), None);
    // die Mitspieler kennen die Regel
    assert_eq!(carry::mode(&view_for(&c, "p1")), carry::Mode::Free);
}

#[test]
fn uebergaben_antraege_und_spielleitung() {
    let mut c = table();
    let p = Actor::player("p1");
    let heavy = json!({ "name": "Amboss", "qty": 1, "props": { "kind": "gegenstand", "slots": 30, "weight": 500 } });
    // beantragen, was nicht passt, geht nicht
    let e = send(&mut c, &p, json!({ "type": "prop.submit", "char": "tomas", "item": heavy })).unwrap_err();
    assert!(e.starts_with("Kein Platz"), "{e}");
    // die Spielleitung darf, dann ist die Figur überladen
    send(&mut c, &Actor::Gm, json!({ "type": "char.set", "id": "tomas", "path": ["items", "amboss"], "value": heavy })).unwrap();
    send(&mut c, &Actor::Gm, json!({ "type": "set", "path": ["chars", "tomas", "items", "amboss", "props"], "value": heavy["props"] })).unwrap();
    assert!(carry::overloaded(&c, "tomas"));
    // wer überladen ist, darf noch abgeben, aber nichts bekommen
    take(&mut c, "p", 1.0).unwrap();
    let potion = c.chars["rika"].items.keys().next().unwrap().clone();
    assert!(send(&mut c, &p, json!({ "type": "item.give", "from": "rika", "to": "tomas", "item": potion })).is_err());
    send(&mut c, &p, json!({ "type": "item.give", "from": "tomas", "to": "rika", "item": "amboss" })).unwrap_err();
    send(&mut c, &p, json!({ "type": "char.del", "id": "tomas", "path": ["items", "amboss"] })).unwrap();
    assert!(!carry::overloaded(&c, "tomas"));
    send(&mut c, &p, json!({ "type": "item.give", "from": "rika", "to": "tomas", "item": potion })).unwrap();
}
