//! Gegenstände geben/ablegen/benutzen, Vorschläge und eigene Zeichnungen. Alles von Spielern gilt als feindlich.
use pnp_core::*;
use serde_json::{json, Value};

fn base() -> Campaign {
    migrate(&json!({
        "id": "k", "name": "Sachen", "scene": "s",
        "players": { "p1": { "id": "p1", "name": "Anna" }, "p2": { "id": "p2", "name": "Ben" } },
        "chars": {
            "kai": { "id": "kai", "name": "Kai", "owners": { "p1": true }, "items": {
                "i0": { "id": "i0", "name": "Pfeil", "qty": 3 },
                "i1": { "id": "i1", "name": "Heiltrank", "qty": 2, "roll": "2d4+2", "props": { "kind": "trank", "rarity": "selten" } },
            } },
            "lea": { "id": "lea", "name": "Lea", "owners": { "p2": true } },
        },
        "scenes": { "s": { "id": "s", "w": 20, "h": 20, "tokens": {
            "a": { "id": "a", "char": "kai", "x": 4.5, "y": 4.5 },
            "b": { "id": "b", "char": "lea", "x": 5.5, "y": 4.5 },
        } } },
    }))
    .unwrap()
}

fn apply(s: &mut Campaign, a: Value, who: &Actor) -> Result<Applied, String> {
    apply_json(s, &a, who, &mut Env::with(1, || 0.5))
}
fn ok(s: &mut Campaign, a: Value, who: &Actor) -> Applied {
    apply(s, a.clone(), who).unwrap_or_else(|e| panic!("{a}: {e}"))
}
fn no(s: &mut Campaign, a: Value, who: &Actor) -> String {
    let before = s.clone();
    let err = apply(s, a.clone(), who).expect_err(&a.to_string());
    assert_eq!(*s, before, "{a}");
    err
}
fn p1() -> Actor {
    Actor::player("p1")
}
fn p2() -> Actor {
    Actor::player("p2")
}
fn item<'a>(s: &'a Campaign, c: &str, name: &str) -> Option<&'a Item> {
    s.chars[c].items.values().find(|i| i.name == name)
}

#[test]
fn geben_nur_eigenes_und_nur_in_reichweite() {
    let mut s = base();
    let give = json!({ "type": "item.give", "from": "kai", "to": "lea", "item": "i0", "qty": 2 });
    no(&mut s, give.clone(), &p2());
    no(&mut s, json!({ "type": "item.give", "from": "kai", "to": "lea", "item": "i0", "qty": -5 }), &p1());
    no(&mut s, json!({ "type": "item.give", "from": "kai", "to": "kai", "item": "i0" }), &p1());
    ok(&mut s, give.clone(), &p1());
    assert_eq!((item(&s, "kai", "Pfeil").unwrap().qty, item(&s, "lea", "Pfeil").unwrap().qty), (1.0, 2.0));
    s.scenes.get_mut("s").unwrap().tokens.get_mut("b").unwrap().x = 15.5;
    assert_eq!(no(&mut s, give.clone(), &p1()), "Ihr steht zu weit auseinander.");
    ok(&mut s, give, &Actor::Gm);
    assert!(item(&s, "kai", "Pfeil").is_none());
    assert_eq!(item(&s, "lea", "Pfeil").unwrap().qty, 3.0);
}

#[test]
fn ablegen_aufheben_und_leerer_beutel_verschwindet() {
    let mut s = base();
    no(&mut s, json!({ "type": "item.drop", "scene": "s", "char": "kai", "item": "i0" }), &p2());
    ok(&mut s, json!({ "type": "item.drop", "scene": "s", "char": "kai", "item": "i0", "qty": 1 }), &p1());
    ok(&mut s, json!({ "type": "item.drop", "scene": "s", "char": "kai", "item": "i0" }), &p1());
    let bags: Vec<&Token> = s.scenes["s"].tokens.values().filter(|t| t.loot.is_some()).collect();
    assert_eq!((bags.len(), bags[0].loot.as_ref().unwrap().items.values().next().unwrap().qty), (1, 3.0));
    let (bag, it) = (bags[0].id.clone(), bags[0].loot.as_ref().unwrap().items.keys().next().unwrap().clone());
    // Mitspielerin nebenan hebt es auf; der Beutel ist dann weg
    ok(&mut s, json!({ "type": "loot.take", "scene": "s", "id": bag, "item": it, "char": "lea" }), &p2());
    assert!(!s.scenes["s"].tokens.contains_key(&bag));
    assert_eq!(item(&s, "lea", "Pfeil").unwrap().qty, 3.0);
}

#[test]
fn trank_wird_verbraucht_und_gewuerfelt() {
    let mut s = base();
    no(&mut s, json!({ "type": "item.use", "char": "kai", "item": "i1" }), &p2());
    let r = ok(&mut s, json!({ "type": "item.use", "char": "kai", "item": "i1" }), &p1());
    assert!(r.result.is_some());
    assert!(s.log.values().any(|e| e.roll.is_some() && e.text.contains("Heiltrank")));
    assert_eq!(item(&s, "kai", "Heiltrank").unwrap().qty, 1.0);
    ok(&mut s, json!({ "type": "item.use", "char": "kai", "item": "i1" }), &p1());
    assert!(item(&s, "kai", "Heiltrank").is_none());
}

#[test]
fn bestaetigte_gegenstaende_bleiben_wie_sie_sind() {
    let mut s = base();
    for (path, value) in [(json!(["items", "i1", "roll"]), json!("99d99")), (json!(["items", "i1", "name"]), json!("Gott"))] {
        no(&mut s, json!({ "type": "char.set", "id": "kai", "path": path, "value": value }), &p1());
    }
    ok(&mut s, json!({ "type": "char.set", "id": "kai", "path": ["items", "i1"], "value": { "roll": "99d99", "qty": 5, "props": { "kind": "waffe" } } }), &p1());
    let t = item(&s, "kai", "Heiltrank").unwrap();
    assert_eq!((t.roll.as_str(), t.qty, t.props.as_ref().unwrap().kind.as_str()), ("2d4+2", 5.0, "trank"));
    // eigene neue Einträge bekommen keine Eigenschaften
    ok(&mut s, json!({ "type": "char.set", "id": "kai", "path": ["items", "i9"], "value": { "name": "Stein", "props": { "kind": "waffe" } } }), &p1());
    assert!(item(&s, "kai", "Stein").unwrap().props.is_none());
}

#[test]
fn vorschlag_genehmigen_aendern_ablehnen() {
    let mut s = base();
    // hier geht es um die Prüfung der Angaben, nicht um die Tragkraft (siehe carry.rs)
    s.settings.extra.insert("inventory".into(), "none".into());
    let submit = json!({ "type": "prop.submit", "char": "kai", "note": "bitte", "item": {
        "name": "  Sturmklinge ", "roll": "3d6", "qty": 1e9, "id": "i0",
        "props": { "kind": "waffe", "rarity": "quatsch", "level": 99, "effects": [{ "z": "angriff", "w": 9000 }, { "z": "", "w": 1 }] } } });
    no(&mut s, submit.clone(), &Actor::Gm);
    no(&mut s, submit.clone(), &p2());
    no(&mut s, json!({ "type": "prop.submit", "char": "kai", "item": { "name": " " } }), &p1());
    no(&mut s, json!({ "type": "prop.submit", "char": "kai", "item": { "name": "x", "art": "url:https://example.org/x.png" } }), &p1());
    let id = ok(&mut s, submit.clone(), &p1()).result.unwrap().as_str().unwrap().to_string();
    let p = &s.proposals[&id];
    let props = p.item.props.as_ref().unwrap();
    assert_eq!((p.item.name.as_str(), p.item.qty, props.rarity.as_str(), props.level, props.effects.len(), props.effects[0].w), ("Sturmklinge", 99.0, "gewoehnlich", 20, 1, 20));
    assert_ne!(p.item.id, "i0");
    // sichtbar nur für die eigene Person
    assert_eq!(view_for(&s, "p1").proposals.len(), 1);
    assert!(view_for(&s, "p2").proposals.is_empty() && view_for(&s, "p2").library.is_empty());
    no(&mut s, json!({ "type": "prop.decide", "id": id, "verdict": "ok" }), &p1());
    no(&mut s, json!({ "type": "prop.withdraw", "id": id }), &p2());
    ok(&mut s, json!({ "type": "prop.decide", "id": id, "verdict": "changed", "comment": "etwas schwächer", "item": { "name": "Sturmklinge", "roll": "1d8", "props": { "kind": "waffe" } } }), &Actor::Gm);
    no(&mut s, json!({ "type": "prop.decide", "id": id, "verdict": "no" }), &Actor::Gm);
    let p = &s.proposals[&id];
    assert_eq!((p.status.as_str(), p.original.as_ref().unwrap().roll.as_str()), ("changed", "3d6"));
    assert_eq!(item(&s, "kai", "Sturmklinge").unwrap().roll, "1d8");
    // Rückmeldung nur an die Person, die vorgeschlagen hat
    assert!(view_for(&s, "p1").log.values().any(|e| e.text.contains("etwas schwächer")));
    assert!(!view_for(&s, "p2").log.values().any(|e| e.text.contains("etwas schwächer")));

    let id = ok(&mut s, submit.clone(), &p1()).result.unwrap().as_str().unwrap().to_string();
    ok(&mut s, json!({ "type": "prop.decide", "id": id, "verdict": "no", "comment": "nein" }), &Actor::Gm);
    assert_eq!(s.proposals[&id].status, "no");
    ok(&mut s, json!({ "type": "prop.withdraw", "id": id }), &p1());
    for _ in 0..20 {
        ok(&mut s, submit.clone(), &p1());
    }
    assert_eq!(no(&mut s, submit, &p1()), "Es warten schon viele Vorschläge von dir.");
}

#[test]
fn vorrat_bleibt_bei_der_spielleitung() {
    let mut s = base();
    let set = json!({ "type": "set", "path": ["library", "x"], "value": { "name": "Ring", "art": "up:abc", "props": { "kind": "wunder", "price": 12, "effects": [{ "z": "rk", "w": 1 }] } } });
    no(&mut s, set.clone(), &p1());
    ok(&mut s, set, &Actor::Gm);
    assert_eq!(s.library["x"].props.as_ref().unwrap().price, 12);
    assert!(view_for(&s, "p1").library.is_empty());
    let back = migrate(&serde_json::to_value(&s).unwrap()).unwrap();
    assert_eq!(back.library, s.library);
}

#[test]
fn zeichnungen_auf_die_karte() {
    let mut s = base();
    let place = |art: &str, size: f64| json!({ "type": "sketch.place", "scene": "s", "art": art, "x": 3.0, "y": 3.0, "size": size, "name": "Haus" });
    no(&mut s, place("gi:crown", 2.0), &p1());
    no(&mut s, place("up:a b", 2.0), &p1());
    let id = ok(&mut s, place("up:abc", 1e9), &p1()).result.unwrap().as_str().unwrap().to_string();
    assert_eq!((s.scenes["s"].tokens[&id].size, s.scenes["s"].tokens[&id].name.as_str()), (6.0, "Haus"));
    assert_eq!(view_for(&s, "p1").scenes["s"].tokens[&id].extra["by"], "p1");
    no(&mut s, json!({ "type": "sketch.del", "scene": "s", "id": id }), &p2());
    no(&mut s, json!({ "type": "sketch.del", "scene": "s", "id": "a" }), &p1());
    ok(&mut s, json!({ "type": "sketch.del", "scene": "s", "id": id }), &p1());
    s.settings.draw = false;
    no(&mut s, place("up:abc", 1.0), &p1());
    ok(&mut s, place("up:abc", 12.0), &Actor::Gm);
}

fn log_of(s: &Campaign) -> (String, Place, bool) {
    let e = s.log.values().max_by_key(|e| e.n).unwrap();
    (e.text.clone(), e.show.clone().unwrap(), e.to.is_some())
}

#[test]
fn hinlegen_an_eine_stelle_nur_in_reichweite_und_mit_ortsangabe() {
    let mut s = base();
    let drop = |x: f64, y: f64| json!({ "type": "item.drop", "scene": "s", "char": "kai", "item": "i0", "qty": 1, "x": x, "y": y });
    assert_eq!(no(&mut s, drop(12.5, 4.5), &p1()), "So weit reicht deine Figur nicht.");
    no(&mut s, drop(-1.0, 4.5), &p1());
    no(&mut s, drop(1e300, 4.5), &p1());
    no(&mut s, json!({ "type": "item.drop", "scene": "s", "char": "kai", "item": "i0", "x": 4.5, "y": 5.5 }), &p2());
    ok(&mut s, drop(4.5, 5.5), &p1());
    let (text, show, secret) = log_of(&s);
    assert_eq!((text.as_str(), show.x, show.y, secret), ("Kai legt Pfeil hin (Feld 5/6, bei Kai).", 4.5, 5.5, false));
    let t = &s.scenes["s"].tokens[&show.token];
    assert_eq!((t.name.as_str(), t.extra.contains_key("bag")), ("Pfeil", true));
    // Spieler sehen ihn als hingelegten Gegenstand
    assert!(view_for(&s, "p2").scenes["s"].tokens[&show.token].extra.contains_key("bag"));
    // die Spielleitung überall, im Nebel erfährt es nur sie
    s.scenes.get_mut("s").unwrap().fog.mode = "manual".into();
    ok(&mut s, drop(12.5, 12.5), &Actor::Gm);
    assert!(log_of(&s).2);
    assert!(!view_for(&s, "p1").log.values().any(|e| e.text.contains("Feld 13")));
}

#[test]
fn verschieben_nur_was_hingelegt_ist_und_nur_daneben() {
    let mut s = base();
    ok(&mut s, json!({ "type": "item.drop", "scene": "s", "char": "kai", "item": "i0", "x": 4.5, "y": 5.5 }), &p1());
    let id = log_of(&s).1.token;
    let mv = |x: f64, y: f64, who: &str| json!({ "type": "item.move", "scene": "s", "id": id, "x": x, "y": y, "char": who });
    no(&mut s, mv(5.5, 5.5, "lea"), &p1());
    no(&mut s, mv(15.5, 5.5, "kai"), &p1());
    no(&mut s, json!({ "type": "item.move", "scene": "s", "id": "a", "x": 5.5, "y": 5.5, "char": "kai" }), &p1());
    ok(&mut s, mv(3.5, 4.5, "kai"), &p1());
    ok(&mut s, mv(15.5, 15.5, ""), &Actor::Gm);
    assert_eq!(s.scenes["s"].tokens[&id].x, 15.5);
    assert_eq!(no(&mut s, mv(4.5, 5.5, "kai"), &p1()), "So weit reicht deine Figur nicht.");
}

#[test]
fn in_kisten_legen_und_von_der_leitung_vergeben() {
    let mut s = base();
    let chest: Token = serde_json::from_value(json!({ "id": "k", "name": "Truhe", "layer": "prop", "x": 4.5, "y": 5.5, "loot": { "state": "closed", "items": {} } })).unwrap();
    s.scenes.get_mut("s").unwrap().tokens.insert("k".into(), chest);
    let stash = json!({ "type": "item.stash", "from": "kai", "item": "i0", "scene": "s", "token": "k", "qty": 2 });
    assert_eq!(no(&mut s, stash.clone(), &p1()), "Erst öffnen.");
    no(&mut s, stash.clone(), &p2());
    ok(&mut s, json!({ "type": "loot.open", "scene": "s", "id": "k" }), &p1());
    ok(&mut s, stash, &p1());
    assert_eq!(item(&s, "kai", "Pfeil").unwrap().qty, 1.0);
    assert_eq!(log_of(&s).0, "Kai legt 2× Pfeil in: Truhe.");

    let dagger = json!({ "name": "Dolch", "art": "gi:plain-dagger" });
    let grant = json!({ "type": "item.grant", "item": dagger, "to": "lea" });
    no(&mut s, grant.clone(), &p1());
    ok(&mut s, grant, &Actor::Gm);
    let (text, show, _) = log_of(&s);
    assert_eq!((text.as_str(), show.char.as_str(), show.token.as_str()), ("Lea bekommt Dolch.", "lea", "b"));
    ok(&mut s, json!({ "type": "item.grant", "item": dagger, "scene": "s", "token": "k" }), &Actor::Gm);
    assert_eq!(log_of(&s).0, "Dolch liegt jetzt in: Truhe.");
    ok(&mut s, json!({ "type": "item.grant", "item": dagger, "scene": "s", "x": 8.5, "y": 8.5 }), &Actor::Gm);
    let (text, show, _) = log_of(&s);
    assert_eq!(text, "Dolch liegt jetzt auf der Karte (Feld 9/9).");
    no(&mut s, json!({ "type": "item.grant", "item": dagger, "scene": "s", "x": 99, "y": 1 }), &Actor::Gm);
    no(&mut s, json!({ "type": "item.grant", "item": dagger, "to": "niemand" }), &Actor::Gm);
    // die Spielleitung hebt immer auf
    let iid = s.scenes["s"].tokens[&show.token].loot.as_ref().unwrap().items.keys().next().unwrap().clone();
    ok(&mut s, json!({ "type": "loot.take", "scene": "s", "id": show.token, "item": iid, "char": "kai" }), &Actor::Gm);
    assert_eq!(log_of(&s).0, "Kai hebt Dolch auf.");
    assert!(!s.scenes["s"].tokens.contains_key(&show.token));
}

#[test]
fn geheime_wirkungen_sehen_spieler_nicht() {
    let mut s = base();
    let pilz = json!({ "name": "Pilz", "props": { "useAs": "essen", "once": true, "powers": [
        { "when": "nutzen", "art": "zustand", "target": "vergiftet", "secret": true },
        { "when": "nutzen", "art": "heilen", "formula": "1d4" },
    ] } });
    ok(&mut s, json!({ "type": "item.grant", "item": pilz, "to": "kai" }), &Actor::Gm);
    ok(&mut s, json!({ "type": "item.grant", "item": pilz, "scene": "s", "x": 5.5, "y": 5.5 }), &Actor::Gm);
    ok(&mut s, json!({ "type": "prop.submit", "char": "lea", "item": pilz }), &p2());
    assert_eq!(item(&s, "kai", "Pilz").unwrap().powers().len(), 2);
    let v = view_for(&s, "p1");
    assert_eq!(item(&v, "kai", "Pilz").unwrap().powers().len(), 1);
    for v in [v, view_for(&s, "p2")] {
        let text = serde_json::to_string(&v.scenes).unwrap() + &serde_json::to_string(&v.proposals).unwrap() + &serde_json::to_string(&v.chars).unwrap();
        assert!(!text.contains("vergiftet"), "{text}");
    }
}
