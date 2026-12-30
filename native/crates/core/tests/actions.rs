//! tests/unit/actions.test.mjs. Aktionen laufen als JSON hinein, wie sie über das Netz kommen.
use pnp_core::story::{apply_fx, fill_vars, test_cond};
use pnp_core::util::seeded;
use pnp_core::*;
use serde::de::DeserializeOwned;
use serde_json::{json, to_value, Value};

fn de<T: DeserializeOwned>(v: Value) -> T {
    serde_json::from_value(v).unwrap()
}
fn gm() -> Actor {
    Actor::Gm
}
fn p1() -> Actor {
    Actor::player("p1")
}
fn p2() -> Actor {
    Actor::player("p2")
}
fn env(v: &'static [f64]) -> Env<'static> {
    let mut i = 0;
    Env::with(1000, move || {
        i += 1;
        if v.is_empty() { 0.5 } else { v[(i - 1) % v.len()] }
    })
}
fn ok_e(s: &Campaign, a: Value, who: &Actor, mut e: Env) -> (Campaign, Applied) {
    let mut next = s.clone();
    match apply_json(&mut next, &a, who, &mut e) {
        Ok(r) => (next, r),
        Err(err) => panic!("{a}: {err}"),
    }
}
fn ok(s: &Campaign, a: Value, who: &Actor) -> (Campaign, Applied) {
    ok_e(s, a, who, env(&[]))
}
fn run(s: &Campaign, a: Value, who: &Actor) -> Campaign {
    ok(s, a, who).0
}
fn no(s: &Campaign, a: Value, who: &Actor) -> String {
    let mut next = s.clone();
    let r = apply_json(&mut next, &a, who, &mut env(&[]));
    let Err(err) = r else { panic!("hätte scheitern müssen: {a}") };
    assert_eq!(&next, s, "{a}");
    err
}
fn last(s: &Campaign) -> &LogEntry {
    s.log.values().max_by_key(|e| e.n).unwrap()
}
fn events(r: &Applied) -> Value {
    to_value(&r.events).unwrap()
}
fn event_types(r: &Applied) -> Vec<String> {
    events(r).as_array().unwrap().iter().map(|e| e["t"].as_str().unwrap().to_string()).collect()
}
fn val(s: &Campaign) -> Value {
    to_value(s).unwrap()
}

fn fixture() -> Campaign {
    let f = |id: &str, name: &str, over: Value| {
        let mut e = json!({ "id": id, "key": id, "name": name, "group": "A" });
        for (k, v) in over.as_object().unwrap() {
            e[k.as_str()] = v.clone();
        }
        e
    };
    let system: System = de(json!({
        "name": "Test", "desc": "", "initiative": "1d20+@mst", "quick": [],
        "fields": [
            f("st", "Stärke", json!({ "type": "num", "def": 10 })),
            f("mst", "Bonus", json!({ "type": "calc", "formula": "floor((@st-10)/2)" })),
            f("lp", "LP", json!({ "type": "bar", "def": 10, "max": 20 })),
            f("z1", "Z1", json!({ "type": "calc", "formula": "@z2+1" })),
            f("z2", "Z2", json!({ "type": "calc", "formula": "@z1+1" })),
            f("kl", "Klasse", json!({ "type": "select", "def": "", "options": ["Magie", "Stahl"] })),
            f("ep", "EP", json!({ "type": "pips", "def": 0, "max": 5 })),
            f("hieb", "Hieb", json!({ "type": "dice", "roll": "1d20" })),
        ],
        "conditions": [{ "id": "verhext", "name": "Verhext", "icon": "", "color": "#000000", "voice": "hex" }]
    }));
    let mut s = new_campaign("T", Some(system));
    let mut scene = Scene::new(10, 6, 'g');
    scene.id = "s1".into();
    scene.rows = ["gggggggggg", "gggg#ggggg", "gggg#ggggg", "ggggDggQgg", "gggg#ggggg", "gggg#ggggg"].map(String::from).to_vec();
    for (id, ch, x, y) in [("t1", "h1", 2.5, 3.5), ("t2", "h2", 2.5, 1.5), ("tm", "ork", 8.5, 3.5)] {
        scene.tokens.insert(id.into(), Token { id: id.into(), char: ch.into(), x, y, ..Token::new() });
    }
    let mut s2 = Scene::new(5, 5, 'g');
    s2.id = "s2".into();
    s.scenes = [("s1".to_string(), scene), ("s2".to_string(), s2)].into_iter().collect();
    s.scene = "s1".into();
    for (id, name, color, secret) in [("p1", "Ada", "#ff0000", "x"), ("p2", "Ben", "#00ff00", "y")] {
        s.players.insert(id.into(), Player { id: id.into(), name: name.into(), color: color.into(), secret: secret.into(), online: true, ..Player::default() });
    }
    s.chars.clear();
    for (id, over) in [
        ("h1", json!({ "name": "Heldin", "owners": { "p1": true }, "values": { "st": 14 } })),
        ("h2", json!({ "name": "Barde", "owners": { "p2": true } })),
        ("frei", json!({ "name": "Frei" })),
        ("ork", json!({ "name": "Ork", "kind": "monster", "gm": "schwach gegen Feuer" })),
        ("wirt", json!({ "name": "Wirt", "kind": "npc", "shared": true, "ai": { "on": true, "persona": "mürrisch", "knows": "", "goal": "", "memory": "" } })),
    ] {
        let mut c = to_value(Char::new()).unwrap();
        c["id"] = json!(id);
        for (k, v) in over.as_object().unwrap() {
            c[k.as_str()] = v.clone();
        }
        s.chars.insert(id.into(), de(c));
    }
    s
}

#[test]
fn neue_kampagne_und_migrate() {
    let c = new_campaign("Neu", None);
    assert_eq!(c.v, 1);
    assert!(c.scenes.contains_key(&c.scene) && !c.system.fields.is_empty());

    let mut s = fixture();
    s.story.nodes.insert("n1".into(), de(json!({ "id": "n1", "choices": [{ "id": "c", "text": "t", "to": "",
        "cond": [{ "v": "x", "op": ">=", "val": 2 }], "check": { "formula": "1d20", "dc": 10, "fail": "" }, "fx": [{ "t": "var", "v": "x", "op": "+", "val": 1 }] }] })));
    for p in s.players.values_mut() {
        p.online = false;
    }
    // einmal durch migrate, damit Vorgabewerte überall stehen
    let s = migrate(&val(&s)).unwrap();
    let played = run(&run(&s, json!({ "type": "roll", "formula": "2d6", "dc": 5 }), &p1()), json!({ "type": "chat", "text": "hallo", "to": { "p2": true } }), &p1());
    assert_eq!(migrate(&val(&played)).unwrap(), played);
    for bad in [json!(null), json!(5), json!("x"), json!([]), json!({}), json!({ "v": 99, "scenes": {} }), json!({ "hallo": 1 })] {
        let e = migrate(&bad).expect_err(&bad.to_string());
        assert!(e.contains("Kampagne"), "{e}");
    }
}

#[test]
fn migrate_raeumt_fremde_importe_auf() {
    let evil: Value = serde_json::from_str(
        r#"{"v":1,"scenes":{"s":{"w":999,"h":2,"rows":["zz",5],"tokens":{"t":{"x":"abc","art":"url:javascript:alert(1)","color":"red;}","link":{"t":"böse"}}}},
        "__proto__":{"polluted":1}},"scene":"weg","chars":{"c":{"name":{"toString":1},"owners":{"a":"ja"},"art":"url:http://x"}},"log":{"l":{"text":{"a":1},"roll":{"groups":"x"}}}}"#,
    )
    .unwrap();
    let s = migrate(&evil).unwrap();
    let sc = &s.scenes[&s.scene];
    assert_eq!((sc.w, sc.rows.len()), (80, 2));
    assert_eq!(sc.rows[0], "g".repeat(80));
    let t = &sc.tokens["t"];
    assert_eq!((t.x, t.art.as_str(), t.link.is_none()), (0.5, "", true));
    assert!(t.color.starts_with('#'));
    assert_eq!(s.chars["c"].art, "");
    assert!(s.chars["c"].owners.is_empty());
    assert!(s.log["l"].roll.as_ref().unwrap().groups.is_empty());
    assert_eq!(s.scenes.len(), 1);
}

#[test]
fn werte_und_rechte() {
    let s = fixture();
    let mut r = resolver(&s, "h1");
    for (name, v) in [("st", 14.0), ("mst", 2.0), ("lp", 10.0), ("lp.max", 20.0), ("ep.max", 5.0), ("gibtsnicht", 0.0)] {
        assert_eq!(r.get(name), v, "{name}");
    }
    assert!(r.get("z1").is_finite(), "Zirkelbezug endet");
    assert_eq!(field_value(&s, "h1", "lp"), Some(FieldValue::Bar { cur: 10.0, max: 20.0 }));
    assert_eq!(field_value(&s, "h1", "mst"), Some(FieldValue::Num(2.0)));
    assert!(can_control(&s, &p1(), "h1") && can_control(&s, &gm(), "h2"));
    assert!(!can_control(&s, &p1(), "h2") && !can_control(&s, &p1(), "constructor"));
}

#[test]
fn chat() {
    let s = fixture();
    let r = run(&s, json!({ "type": "chat", "text": "  Hallo  ", "to": { "gm": true }, "hidden": true }), &p1());
    let e = last(&r);
    assert_eq!((e.text.as_str(), to_value(&e.to).unwrap(), e.from.as_str(), e.hidden), ("Hallo", json!({ "gm": true }), "p1", false));
    let r = run(&s, json!({ "type": "chat", "text": "x".repeat(9000), "as": "h1", "from": "gm", "name": "Spielleitung" }), &p1());
    assert_eq!((last(&r).text.len(), last(&r).name.as_str(), last(&r).from.as_str()), (4000, "Heldin", "p1"));
    for bad in [
        json!({ "text": "" }), json!({ "text": 5 }), json!({ "text": { "toString": 1 } }), json!({ "text": "a", "as": "h2" }), json!({ "text": "a", "as": { "x": 1 } }),
        json!({ "text": "a", "to": {} }), json!({ "text": "a", "to": ["p2"] }), json!({ "text": "a", "to": { "niemand": true } }),
    ] {
        let mut a = bad;
        a["type"] = json!("chat");
        no(&s, a, &p1());
    }
}

#[test]
fn log_hat_eine_obergrenze() {
    let mut s = fixture();
    for i in 0..LOG_MAX {
        s.log.insert(format!("a{i}"), LogEntry { id: format!("a{i}"), n: i as i64 + 1, kind: "chat".into(), from: "gm".into(), ..LogEntry::default() });
    }
    let s = run(&s, json!({ "type": "chat", "text": "neu" }), &gm());
    assert_eq!(s.log.len(), LOG_MAX);
    assert!(!s.log.contains_key("a0"));
    assert_eq!(last(&s).n, LOG_MAX as i64 + 1);
}

#[test]
fn wuerfeln() {
    let mut s = fixture();
    let (st, r) = ok_e(&s, json!({ "type": "roll", "formula": "1d20+@mst", "char": "h1", "dc": 13, "label": "Kraftakt" }), &p1(), env(&[0.5]));
    let res = r.result.clone().unwrap();
    assert_eq!((res["total"].as_f64(), res["ok"].clone()), (Some(13.0), json!(true)));
    assert_eq!(last(&st).roll.as_ref().unwrap().label.as_deref(), Some("Kraftakt"));
    assert_eq!(r.events.iter().map(|e| e.to.as_str()).collect::<Vec<_>>(), ["all"]);
    let (_, r) = ok_e(&s, json!({ "type": "roll", "formula": "3d6>=6", "dc": 99 }), &p1(), env(&[0.99, 0.0, 0.0]));
    assert_eq!(r.result.unwrap()["ok"], true, "bei Erfolgszählung zählt success>0");
    let (st, r) = ok(&s, json!({ "type": "roll", "formula": "1d6", "hidden": true }), &p1());
    assert!(last(&st).hidden);
    let mut to: Vec<&str> = r.events.iter().map(|e| e.to.as_str()).collect();
    to.sort();
    assert_eq!(to, ["gm", "p1"]);
    s.settings.gm_rolls_hidden = true;
    assert!(last(&run(&s, json!({ "type": "roll", "formula": "1d6" }), &gm())).hidden);
    for bad in [
        json!({ "formula": "999d6" }), json!({ "formula": "quatsch" }), json!({ "formula": "min()" }), json!({ "formula": "1".repeat(400) }), json!({ "formula": 7 }),
        json!({ "formula": "1d6", "char": "h2" }), json!({ "formula": "1d6", "dc": "viel" }), json!({ "formula": "1d6", "label": {} }),
    ] {
        let mut a = bad;
        a["type"] = json!("roll");
        no(&s, a, &p1());
    }
}

fn mv(id: &str, x: Value, y: Value, scene: &str) -> Value {
    json!({ "type": "token.move", "scene": scene, "id": id, "x": x, "y": y })
}

#[test]
fn figuren_bewegen() {
    let mut s = fixture();
    let m = |id: &str, x: f64, y: f64| mv(id, json!(x), json!(y), "s1");
    assert_eq!(run(&s, m("t1", 1.5, 3.5), &p1()).scenes["s1"].tokens["t1"].x, 1.5);
    no(&s, m("t2", 1.5, 1.5), &p1());
    no(&s, m("tm", 7.5, 3.5), &p1());
    assert!(no(&s, m("t1", 6.5, 3.5), &p1()).contains("nicht durch"));
    no(&s, m("t1", -4.0, 3.5), &p1());
    no(&s, mv("t1", json!("3"), json!(3.5), "s1"), &p1());
    no(&s, mv("t1", json!(null), json!(3.5), "s1"), &p1());
    no(&s, m("__proto__", 1.0, 1.0), &p1());
    no(&s, mv("t1", json!(1.5), json!(1.5), "s2"), &p1());
    assert_eq!(run(&s, m("t1", 6.5, 3.5), &gm()).scenes["s1"].tokens["t1"].x, 6.5);
    s.scenes["s1"].tokens["t1"].locked = true;
    no(&s, m("t1", 1.5, 3.5), &p1());
}

#[test]
fn bewegungsweite_im_kampf() {
    let mut s = fixture();
    let m = |x: f64, y: f64| mv("t1", json!(x), json!(y), "s1");
    let entry = |id: &str, token: &str, ch: &str| Combatant { id: id.into(), token: token.into(), char: ch.into(), ..Combatant::default() };
    s.combat.on = true;
    for e in [Combatant { speed: 1, actions: 2, ..entry("a", "t1", "h1") }, entry("b", "tm", "ork")] {
        s.combat.list.insert(e.id.clone(), e);
    }
    s.combat.turn = "b".into();
    assert!(no(&s, m(1.5, 3.5), &p1()).contains("am Zug"));
    assert_eq!(run(&s, m(1.5, 3.5), &gm()).scenes["s1"].tokens["t1"].x, 1.5);
    s.combat.turn = "a".into();
    // drei Felder gehen nicht: zwei Aktionen zu je einem Feld
    assert!(no(&s, m(2.5, 0.5), &p1()).contains("noch 2 Felder"));
    let s = run(&s, m(1.5, 3.5), &p1());
    assert_eq!((s.combat.list["a"].actions, s.combat.list["a"].steps), (1, 0.0));
    let s = run(&s, m(0.5, 3.5), &p1());
    assert_eq!(s.combat.list["a"].actions, 0);
    no(&s, m(1.5, 3.5), &p1());
    // ohne Kampf wieder frei
    let mut s = s;
    s.combat = Combat::default();
    run(&s, m(2.5, 3.5), &p1());
}

#[test]
fn figuren_anlegen() {
    let mut s = fixture();
    let (st, r) = ok(
        &s,
        json!({ "type": "char.create", "char": { "name": "Neu", "kind": "monster", "owners": { "p2": true }, "gm": "x", "ai": { "on": true }, "shared": true, "values": { "st": 12, "mst": 99, "nix": 1 } } }),
        &p1(),
    );
    let c = &st.chars[r.result.unwrap().as_str().unwrap()];
    assert_eq!(
        (c.kind.as_str(), to_value(&c.owners).unwrap(), c.gm.as_str(), c.ai.is_none(), c.shared, to_value(&c.values).unwrap()),
        ("pc", json!({ "p1": true }), "", true, false, json!({ "st": 12 }))
    );
    for id in [json!("h2"), json!("ork"), json!("__proto__"), json!("toString"), json!("a b"), json!(5)] {
        no(&s, json!({ "type": "char.create", "char": { "id": id } }), &p1());
    }
    no(&s, json!({ "type": "char.create", "char": { "art": "url:http://boese" } }), &p1());
    no(&s, json!({ "type": "char.create", "char": "x" }), &p1());
    s.settings.create_chars = false;
    no(&s, json!({ "type": "char.create", "char": {} }), &p1());
    run(&s, json!({ "type": "char.create", "char": {} }), &gm());
}

fn cset(id: &str, path: Value, value: Value) -> Value {
    json!({ "type": "char.set", "id": id, "path": path, "value": value })
}

#[test]
fn figuren_aendern() {
    let mut s = fixture();
    for (path, value) in [
        (json!(["name"]), json!("Ada die Kühne")),
        (json!(["values", "st"]), json!("16")),
        (json!(["values", "lp", "cur"]), json!(7)),
        (json!(["values", "kl"]), json!("Magie")),
        (json!(["values", "ep"]), json!(99)),
        (json!(["art"]), json!("url:https://example.org/a.png")),
        (json!(["items", "i1"]), json!({ "name": "Seil", "qty": 2, "id": "anders", "geheim": 1 })),
        (json!(["items", "i1", "qty"]), json!(3)),
    ] {
        s = run(&s, cset("h1", path, value), &p1());
    }
    let h = val(&s)["chars"]["h1"].clone();
    for (k, v) in [("st", json!(16)), ("kl", json!("Magie")), ("ep", json!(5))] {
        assert_eq!(h["values"][k].as_f64(), v.as_f64(), "{k}");
        if v.is_string() {
            assert_eq!(h["values"][k], v);
        }
    }
    assert_eq!((h["values"]["lp"]["cur"].as_f64(), h["values"]["lp"]["max"].as_f64()), (Some(7.0), Some(20.0)));
    let i = &s.chars["h1"].items["i1"];
    assert_eq!((i.qty, i.id.as_str()), (3.0, "i1"));
    assert!(h["items"]["i1"].get("geheim").is_none());
    assert!(!run(&s, cset("h1", json!(["values", "st"]), json!(null)), &p1()).chars["h1"].values.contains_key("st"));

    let pairs = [
        (json!(["owners"]), json!({ "p2": true })), (json!(["owners", "p2"]), json!(true)), (json!(["gm"]), json!("x")), (json!(["ai"]), json!({ "on": true })),
        (json!(["kind"]), json!("npc")), (json!(["shared"]), json!(true)), (json!(["id"]), json!("h2")), (json!(["__proto__", "x"]), json!(1)),
        (json!(["values", "__proto__"]), json!(1)), (json!(["values", "constructor"]), json!(1)), (json!(["values", "mst"]), json!(9)),
        (json!(["values", "hieb"]), json!("1d6")), (json!(["values", "nix"]), json!(1)), (json!(["values", "st"]), json!("viel")),
        (json!(["values", "kl"]), json!("Bogen")), (json!(["values", "lp"]), json!(5)), (json!(["values", "st", "x"]), json!(1)), (json!(["name"]), json!("")),
        (json!(["name"]), json!(5)), (json!(["name", "x"]), json!("a")), (json!(["color"]), json!("url(x)")), (json!(["art"]), json!("url:javascript:alert(1)")),
        (json!(["art"]), json!("url:data:x")), (json!(["items", "__proto__"]), json!({})), (json!(["items", "i1", "id"]), json!("x")),
        (json!(["items", "fehlt", "qty"]), json!(1)), (json!(["items", "i1", "cat"]), json!("x")), (json!(["items", "i1"]), json!("x")),
        (json!("name"), json!(1)), (json!(["name"]), json!(1)), (json!([1, 2]), json!(1)), (json!([]), json!(1)),
    ];
    for (path, value) in pairs {
        no(&s, cset("h1", path, value), &p1());
    }
    no(&s, cset("h2", json!(["name"]), json!("Gekapert")), &p1());
    no(&s, cset("constructor", json!(["name"]), json!("Gekapert")), &p1());

    no(&s, json!({ "type": "char.del", "id": "h1", "path": ["values", "st"] }), &p1());
    no(&s, json!({ "type": "char.del", "id": "h1", "path": ["items"] }), &p1());
    no(&s, json!({ "type": "char.del", "id": "h2", "path": ["items", "i1"] }), &p1());
    assert!(run(&s, json!({ "type": "char.del", "id": "h1", "path": ["items", "i1"] }), &p1()).chars["h1"].items.is_empty());
}

#[test]
fn figuren_uebernehmen_abgeben_aufstellen() {
    let s = fixture();
    no(&s, json!({ "type": "char.claim", "id": "h2" }), &p1());
    no(&s, json!({ "type": "char.claim", "id": "ork" }), &p1());
    let s = run(&s, json!({ "type": "char.claim", "id": "frei" }), &p1());
    assert_eq!(to_value(&s.chars["frei"].owners).unwrap(), json!({ "p1": true }));
    no(&s, json!({ "type": "token.place", "char": "h1" }), &p1());
    no(&s, json!({ "type": "token.place", "char": "h2" }), &p1());
    let (st, r) = ok(&s, json!({ "type": "token.place", "char": "frei", "x": 9, "y": 0 }), &p1());
    let t = &st.scenes["s1"].tokens[r.result.unwrap().as_str().unwrap()];
    assert!(t.x < 8.0, "Spieler wählen den Ort nicht selbst, er liegt bei den Helden");
    assert!(!s.scenes["s1"].tokens.values().any(|o| o.x.floor() == t.x.floor() && o.y.floor() == t.y.floor()));
    no(&s, json!({ "type": "char.release", "id": "h2" }), &p1());
    assert!(run(&s, json!({ "type": "char.release", "id": "frei" }), &p1()).chars["frei"].owners.is_empty());
}

fn cell(s: &Campaign, x: usize, y: usize) -> char {
    s.scenes["s1"].rows[y].chars().nth(x).unwrap()
}

#[test]
fn tueren() {
    let s = fixture();
    let door = |x: i32, y: i32| json!({ "type": "door", "scene": "s1", "x": x, "y": y });
    no(&s, door(4, 3), &p1()); // 2 Zellen entfernt
    let mut s = run(&s, mv("t1", json!(3.5), json!(3.5), "s1"), &p1());
    let open = run(&s, door(4, 3), &p1());
    assert_eq!(cell(&open, 4, 3), 'O');
    assert_eq!(cell(&run(&open, door(4, 3), &p1()), 4, 3), 'D');
    no(&s, door(4, 2), &p1());
    no(&s, door(4, 3), &p2());
    no(&s, json!({ "type": "door", "scene": "s2", "x": 1, "y": 1 }), &p1());
    s.scenes["s1"].tokens["t1"].x = 6.5;
    assert!(no(&s, door(7, 3), &p1()).contains("verschlossen"));
    assert_eq!(cell(&run(&s, door(7, 3), &gm()), 7, 3), 'O');
    s.settings.doors = false;
    no(&s, door(7, 3), &p1());
}

#[test]
fn zeichnen() {
    let s = fixture();
    let add = |over: Value, scene: &str| {
        let mut d = json!({ "kind": "free", "pts": [1, 1, 2, 2], "color": "#ffffff", "width": 2 });
        for (k, v) in over.as_object().unwrap() {
            d[k.as_str()] = v.clone();
        }
        json!({ "type": "draw.add", "scene": scene, "draw": d })
    };
    let mut s = run(&s, add(json!({ "id": "gmd" }), "s1"), &gm());
    let (st, r) = ok(&s, add(json!({ "by": "gm" }), "s1"), &p1());
    let id = r.result.unwrap().as_str().unwrap().to_string();
    assert_eq!(st.scenes["s1"].draws[&id].by, "p1");
    for bad in [
        json!({ "id": "gmd" }), json!({ "id": "__proto__" }), json!({ "kind": "x" }), json!({ "pts": [1] }), json!({ "pts": [1, "a"] }),
        json!({ "pts": vec![1; 5000] }), json!({ "color": "red" }), json!({ "kind": "text", "text": "" }), json!({ "fill": "url(x)" }),
    ] {
        no(&s, add(bad, "s1"), &p1());
    }
    no(&s, add(json!({}), "s2"), &p1());
    no(&st, json!({ "type": "draw.del", "scene": "s1", "id": "gmd" }), &p1());
    no(&st, json!({ "type": "draw.del", "scene": "s1", "id": id }), &p2());
    run(&st, json!({ "type": "draw.del", "scene": "s1", "id": id }), &p1());
    s.settings.draw = false;
    no(&s, add(json!({}), "s1"), &p1());
}

#[test]
fn spieler_duerfen_keine_gm_aktionen() {
    let s = fixture();
    let types = "set del merge batch scene.activate story.goto story.choose story.show combat.start combat.next combat.prev combat.end combat.add \
        combat.del combat.set sfx focus player.kick table.roll terrain.paint fog.paint fog.all tokens.move tokens.del handout.show log.clear npc.reply npc.memory narrate voice.fx";
    for t in types.split_whitespace() {
        let e = no(&s, json!({ "type": t, "path": ["chars"], "value": {}, "id": "s1", "scene": "s1", "actions": [] }), &p1());
        assert!(e.contains("Spielleitung"), "{t}: {e}");
    }
    no(&s, json!({ "type": "toString" }), &p1());
    no(&s, json!(null), &p1());
    no(&s, json!({ "type": "chat", "text": "x" }), &Actor::player("fremd"));
    no(&s, json!({ "type": "chat", "text": "x" }), &Actor::player("__proto__"));
}

#[test]
fn unsinn_wirft_nie_und_aendert_nichts() {
    let s = fixture();
    let junk = [
        json!(null), json!(null), json!(0), json!(-1), json!(1e308), json!(""), json!("h1"), json!("__proto__"), json!("constructor"),
        json!([]), json!([1]), json!({}), json!({ "a": 1 }), json!({ "toString": 1, "valueOf": 1 }), json!(true), json!("s1"), json!("t1"),
    ];
    let types = "chat roll token.move char.create char.set char.del char.claim char.release token.place ping door draw.add draw.del vote init.roll turn.end player.set npc.say voice.set voice.leave";
    let keys = ["text", "to", "as", "formula", "label", "char", "dc", "scene", "id", "x", "y", "path", "value", "draw", "choice", "name", "color", "peer"];
    let mut rng = seeded(42);
    for t in types.split_whitespace() {
        for _ in 0..400 {
            let mut a = json!({ "type": t });
            for k in keys {
                if rng() < 0.8 {
                    a[k] = junk[(rng() * junk.len() as f64) as usize].clone();
                }
            }
            let mut next = s.clone();
            if apply_json(&mut next, &a, &p1(), &mut env(&[])).is_err() {
                assert_eq!(next, s, "{a}");
            }
            assert_eq!(next.chars["h2"], s.chars["h2"], "{a}");
            assert_eq!(next.chars["ork"], s.chars["ork"], "{a}");
        }
    }
}

#[test]
fn gm_set_merge_batch() {
    let s = fixture();
    assert_eq!(run(&s, json!({ "type": "set", "path": ["chars", "ork", "name"], "value": "Grok" }), &gm()).chars["ork"].name, "Grok");
    assert!(!run(&s, json!({ "type": "merge", "path": ["settings"], "value": { "draw": false } }), &gm()).settings.draw);
    assert!(!run(&s, json!({ "type": "del", "path": ["chars", "ork"] }), &gm()).chars.contains_key("ork"));
    no(&s, json!({ "type": "set", "path": ["__proto__", "x"], "value": 1 }), &gm());
    no(&s, json!({ "type": "set", "path": ["name", "x"], "value": 1 }), &gm());
    no(&s, json!({ "type": "batch", "actions": [{ "type": "del", "path": ["chars", "ork"] }, { "type": "combat.next" }] }), &gm());
    let (_, r) = ok(&s, json!({ "type": "batch", "actions": [{ "type": "sfx", "id": "door" }, { "type": "focus", "x": 1, "y": 2 }] }), &gm());
    assert_eq!(event_types(&r), ["sfx", "focus"]);
    assert_eq!(run(&s, json!({ "type": "del", "path": ["scenes", "s1"] }), &gm()).scene, "s2");
}

#[test]
fn story() {
    let vars = |v: Value| -> pnp_core::Story { de(json!({ "nodes": {}, "start": "", "current": "", "shown": false, "vars": v, "trail": [], "votes": {} })) };
    let conds = |v: Value| -> Vec<Cond> { de(v) };
    assert!(test_cond(&vars(json!({ "gold": 5 })).vars, &conds(json!([{ "v": "gold", "op": ">=", "val": "5" }, { "v": "x", "op": "=", "val": "" }]))));
    assert!(!test_cond(&vars(json!({})).vars, &conds(json!([{ "v": "gold", "op": ">", "val": 0 }]))));
    assert!(test_cond(&vars(json!({ "name": "b" })).vars, &conds(json!([{ "v": "name", "op": "!=", "val": "a" }]))));
    assert_eq!(fill_vars("{gold} Gold, {nix} {constructor}", &vars(json!({ "gold": 3 })).vars), "3 Gold, {nix} {constructor}");

    let mut s = fixture();
    s.handouts.insert("h".into(), de(json!({ "id": "h", "title": "Brief", "text": "", "art": "", "to": "none", "n": 1 })));
    let node = |v: Value| -> (String, Node) { (v["id"].as_str().unwrap().into(), de(v)) };
    s.story.nodes = [
        node(json!({ "id": "a", "title": "Tor", "text": "Du hast {gold} Gold.", "scene": "s2", "amb": "cave",
            "fx": [{ "t": "var", "v": "gold", "op": "=", "val": 5 }, { "t": "handout", "id": "h" }, { "t": "sfx", "id": "door" }],
            "choices": [
                { "id": "w", "text": "Weiter", "to": "b", "cond": [{ "v": "gold", "op": ">=", "val": 5 }], "check": null, "fx": [{ "t": "var", "v": "gold", "op": "+", "val": -2 }] },
                { "id": "reich", "text": "Kaufen", "to": "b", "cond": [{ "v": "gold", "op": ">", "val": 99 }], "check": null, "fx": [] },
                { "id": "p", "text": "Klettern", "to": "b", "cond": [], "check": { "formula": "1d20", "dc": 11, "fail": "c" }, "fx": [{ "t": "item", "name": "Seil", "art": "" }] } ] })),
        node(json!({ "id": "b", "title": "Hof" })),
        node(json!({ "id": "c", "title": "Sturz" })),
    ]
    .into_iter()
    .collect();
    no(&s, json!({ "type": "vote", "choice": "w" }), &p1());
    let s = run(&s, json!({ "type": "story.show", "on": true }), &gm());
    let (s, r) = ok(&s, json!({ "type": "story.goto", "id": "a" }), &gm());
    assert_eq!(s.scene, "s2");
    assert_eq!(val(&s)["audio"]["amb"], json!({ "cave": 0.6 }));
    assert_eq!(val(&s)["story"]["nodes"]["a"]["seen"], true);
    assert_eq!(s.story.trail, ["a"]);
    assert_eq!(val(&s)["handouts"]["h"]["to"], "all");
    assert_eq!(event_types(&r), ["handout", "sfx"]);
    assert_eq!((last(&s).kind.as_str(), last(&s).text.as_str()), ("story", "Du hast 5 Gold."));
    let s = run(&s, json!({ "type": "vote", "choice": "w" }), &p1());
    no(&s, json!({ "type": "vote", "choice": "reich" }), &p1());
    no(&s, json!({ "type": "vote", "choice": "nix" }), &p1());
    assert_eq!(val(&s)["story"]["votes"], json!({ "p1": "w" }));

    let gone = run(&s, json!({ "type": "story.choose", "choice": "w" }), &gm());
    assert_eq!((gone.story.current.as_str(), val(&gone)["story"]["vars"]["gold"].as_f64(), gone.story.votes.len()), ("b", Some(3.0), 0));
    let (fail, r) = ok_e(&s, json!({ "type": "story.choose", "choice": "p" }), &gm(), env(&[0.1]));
    assert_eq!((r.result, fail.story.current.as_str()), (Some(json!("fail")), "c"));
    assert!(fail.chars["h1"].items.is_empty());
    assert!(fail.log.values().any(|e| e.roll.as_ref().is_some_and(|x| x.ok == Some(false))));
    let win = run(&s, json!({ "type": "story.choose", "choice": "p", "outcome": "ok" }), &gm());
    assert_eq!(win.story.current, "b");
    assert_eq!(win.chars["h1"].items[0].name, "Seil");
    assert_eq!(win.chars["h2"].items[0].name, "Seil");

    let quiet = run(
        &fixture(),
        json!({ "type": "batch", "actions": [{ "type": "set", "path": ["story", "nodes"], "value": { "z": { "id": "z" } } }, { "type": "story.goto", "id": "z" }] }),
        &gm(),
    );
    assert!(quiet.log.is_empty(), "verdeckte Story-Karte schreibt nichts ins Log");
    let mut same = s.clone();
    let fx: Vec<Fx> = de(json!([{ "t": "var", "v": "__proto__", "op": "=", "val": 1 }]));
    assert!(apply_fx(&mut same, &fx, 1, None).is_empty());
    assert_eq!(same, s);
}

#[test]
fn kampf() {
    let s = fixture();
    let s = ok_e(&s, json!({ "type": "combat.add", "tokens": ["t1", "t2", "tm", "tm"] }), &gm(), env(&[0.5])).0;
    let entry = |s: &Campaign, cid: &str| s.combat.list.values().find(|e| e.char == cid).unwrap().clone();
    assert_eq!(s.combat.list.len(), 3);
    assert_eq!((entry(&s, "h1").init, entry(&s, "ork").init), (None, Some(11.0)));
    no(&s, json!({ "type": "init.roll", "char": "h1" }), &p1());
    let s = run(&s, json!({ "type": "combat.start" }), &gm());
    assert_eq!(s.combat.turn, entry(&s, "ork").id);
    let s = ok_e(&s, json!({ "type": "init.roll", "char": "h1" }), &p1(), env(&[0.9])).0;
    assert_eq!(entry(&s, "h1").init, Some(21.0));
    no(&s, json!({ "type": "init.roll", "char": "h1" }), &p1());
    no(&s, json!({ "type": "init.roll", "char": "h2" }), &p1());
    let s = ok_e(&s, json!({ "type": "init.roll", "char": "h2" }), &p2(), env(&[0.1])).0;
    no(&s, json!({ "type": "turn.end" }), &p1());
    let s = run(&s, json!({ "type": "combat.next" }), &gm()); // ork(11) → h2(3)
    assert_eq!(s.combat.turn, entry(&s, "h2").id);
    let s = run(&s, json!({ "type": "turn.end" }), &p2()); // neue Runde
    assert_eq!((s.combat.turn.clone(), s.combat.round), (entry(&s, "h1").id, 2));
    assert_eq!(run(&s, json!({ "type": "combat.prev" }), &gm()).combat.round, 1);
    let del = run(&s, json!({ "type": "combat.del", "id": entry(&s, "h1").id }), &gm());
    assert_eq!(del.combat.turn, entry(&s, "ork").id);
    let h2 = entry(&s, "h2").id;
    assert_eq!(run(&s, json!({ "type": "combat.set", "id": h2, "init": 50 }), &gm()).combat.list[&h2].init, Some(50.0));
    let end = run(&s, json!({ "type": "combat.end" }), &gm()).combat;
    assert_eq!((end.on, end.round, end.turn.as_str(), end.list.len()), (false, 0, "", 0));
}

#[test]
fn ki_figuren_und_sprachchat() {
    let mut s = fixture();
    let (st, r) = ok(&s, json!({ "type": "npc.say", "char": "wirt", "text": "Ein Bier!", "private": true }), &p1());
    assert_eq!((last(&st).to_npc.as_str(), to_value(&last(&st).to).unwrap()), ("wirt", json!({ "p1": true })));
    assert_eq!(events(&r), json!([{ "to": "gm", "t": "npc", "char": "wirt", "from": "p1", "n": last(&st).n }]));
    no(&s, json!({ "type": "npc.say", "char": "ork", "text": "hi" }), &p1());
    no(&s, json!({ "type": "npc.say", "char": "h2", "text": "hi" }), &p1());
    s.settings.npc_chat = false;
    no(&s, json!({ "type": "npc.say", "char": "wirt", "text": "hi" }), &p1());
    let reply = run(&s, json!({ "type": "npc.reply", "char": "wirt", "text": "Kommt sofort.", "to": { "p1": true } }), &gm());
    assert_eq!((last(&reply).as_char.as_str(), last(&reply).name.as_str(), last(&reply).from.as_str()), ("wirt", "Wirt", "gm"));
    let merkt = run(&s, json!({ "type": "npc.memory", "char": "wirt", "memory": "Die Fremden zahlen bar." }), &gm());
    let ai = merkt.chars["wirt"].ai.as_ref().unwrap();
    assert_eq!((ai.memory.as_str(), ai.persona.as_str()), ("Die Fremden zahlen bar.", "mürrisch"));
    no(&s, json!({ "type": "npc.memory", "char": "wirt", "memory": 7 }), &gm());
    no(&s, json!({ "type": "npc.memory", "char": "ork", "memory": "x" }), &gm());

    let s = run(&s, json!({ "type": "voice.set", "peer": "abc-1", "muted": false, "id": "p2" }), &p1());
    let mut s = run(&s, json!({ "type": "voice.set", "peer": "gm-peer", "muted": true }), &gm());
    let mut keys: Vec<String> = s.vc.keys().cloned().collect();
    keys.sort();
    assert_eq!(keys, ["gm", "p1"]);
    assert_eq!(run(&s, json!({ "type": "voice.leave" }), &p1()).vc.len(), 1);
    no(&s, json!({ "type": "voice.set", "peer": "<x>" }), &p1());
    assert_eq!(voice_effect_for(&s, "p1"), "");
    s.scenes["s1"].tokens["t1"].conds.insert("verhext".into(), true);
    assert_eq!(voice_effect_for(&s, "p1"), "hex");
    let s = run(&s, json!({ "type": "voice.fx", "id": "p1", "effect": "robot" }), &gm());
    assert_eq!(voice_effect_for(&s, "p1"), "robot");
    assert_eq!(voice_effect_for(&run(&s, json!({ "type": "voice.fx", "id": "p1", "effect": "" }), &gm()), "p1"), "hex");
}

#[test]
fn profil_kick_tabellen_handouts_log() {
    let mut s = fixture();
    assert_eq!(run(&s, json!({ "type": "player.set", "name": "  Neu\n Name ", "color": "#123456", "id": "p2" }), &p1()).players["p1"].name, "Neu Name");
    no(&s, json!({ "type": "player.set", "color": "blau" }), &p1());
    let kicked = run(&s, json!({ "type": "player.kick", "id": "p1" }), &gm());
    assert!(!kicked.players.contains_key("p1") && kicked.chars["h1"].owners.is_empty());
    s.tables.insert("tb".into(), de(json!({ "id": "tb", "name": "Beute", "group": "", "entries": "Gold" })));
    assert_eq!(ok(&s, json!({ "type": "table.roll", "id": "tb", "hidden": true }), &gm()).1.result, Some(json!("Gold")));
    s.handouts.insert("h".into(), de(json!({ "id": "h", "title": "B", "text": "", "art": "", "to": "none", "n": 1 })));
    let (_, r) = ok(&s, json!({ "type": "handout.show", "id": "h", "to": { "p2": true } }), &gm());
    assert_eq!(events(&r), json!([{ "to": "p2", "t": "handout", "id": "h" }]));
    assert!(run(&run(&s, json!({ "type": "chat", "text": "a" }), &gm()), json!({ "type": "log.clear" }), &gm()).log.is_empty());
    assert_eq!(events(&ok(&s, json!({ "type": "ping", "x": 1, "y": 2 }), &p1()).1)[0]["name"], "Ada");
}

#[test]
fn nebel_auto() {
    let mut s = fixture();
    s.scenes["s1"].fog.mode = "auto".into();
    s.scenes["s1"].rows[0] = "gggg#ggggg".into(); // Mauer ganz durch
    let lit = |s: &Campaign, x: usize, y: usize, sid: &str| s.scenes[sid].fog.rows[y].as_bytes()[x] == b'1';
    let mut s = run(&s, mv("t1", json!(3.5), json!(3.5), "s1"), &p1());
    assert!(lit(&s, 3, 3, "s1") && !lit(&s, 6, 3, "s1"));
    let open = run(&s, json!({ "type": "door", "scene": "s1", "x": 4, "y": 3 }), &p1());
    assert!(lit(&open, 6, 3, "s1"), "offene Tür");
    let broken = run(&s, json!({ "type": "terrain.paint", "scene": "s1", "ch": "g", "cells": [4, 3, 99, 99, -1, 0] }), &gm());
    assert!(lit(&broken, 6, 3, "s1"), "Loch in der Mauer");
    let covered = run(&broken, json!({ "type": "fog.all", "scene": "s1", "on": false }), &gm());
    assert!(!lit(&covered, 3, 3, "s1"), "Verdecken der GM bleibt");
    let painted = run(&covered, json!({ "type": "fog.paint", "scene": "s1", "on": true, "cells": [9, 5] }), &gm());
    assert!(lit(&painted, 9, 5, "s1"));
    s.scenes["s2"].fog.mode = "auto".into();
    s.scenes["s2"].tokens.insert("u".into(), Token { id: "u".into(), char: "h1".into(), x: 0.5, y: 0.5, ..Token::new() });
    assert!(!lit(&s, 0, 0, "s2"));
    assert!(lit(&run(&s, json!({ "type": "scene.activate", "id": "s2" }), &gm()), 0, 0, "s2"));
    assert_eq!(run(&s, json!({ "type": "tokens.move", "scene": "s1", "moves": { "t1": [1.5, 1.5], "weg": [1, 1] } }), &gm()).scenes["s1"].tokens["t1"].x, 1.5);
    assert!(!run(&s, json!({ "type": "tokens.del", "scene": "s1", "ids": ["tm"] }), &gm()).scenes["s1"].tokens.contains_key("tm"));
}

#[test]
fn bewegungssperre_nur_fuer_spieler() {
    let mut s = fixture();
    s.settings.locked = true;
    let a = mv("t1", json!(1.5), json!(3.5), "s1");
    assert!(no(&s, a.clone(), &p1()).contains("gesperrt"));
    run(&s, a, &gm());
}

#[test]
fn soundboard() {
    let s = fixture();
    assert!(s.board.is_empty());
    let key = |id: &str, sfx: &str, asset: &str| {
        json!({ "type": "set", "path": ["board", id], "value": { "id": id, "name": "Donner", "icon": "tx:⚡", "sfx": sfx, "asset": asset, "vol": 0.5, "n": 1 } })
    };
    let s = run(&run(&run(&s, key("b1", "donner", ""), &gm()), key("b2", "", "shaabc"), &gm()), key("leer", "", ""), &gm());
    assert_eq!(events(&ok(&s, json!({ "type": "board.play", "id": "b1" }), &gm()).1), json!([{ "to": "all", "t": "sfx", "id": "donner" }]));
    assert_eq!(events(&ok(&s, json!({ "type": "board.play", "id": "b2" }), &gm()).1), json!([{ "to": "all", "t": "sound", "asset": "shaabc", "vol": 0.5 }]));
    assert_eq!(events(&ok(&s, json!({ "type": "board.stop" }), &gm()).1), json!([{ "to": "all", "t": "soundstop" }]));
    for id in ["leer", "weg", "toString"] {
        no(&s, json!({ "type": "board.play", "id": id }), &gm());
    }
    no(&s, json!({ "type": "board.play", "id": "b1" }), &p1());
    no(&s, json!({ "type": "board.stop" }), &p1());
    no(&s, json!({ "type": "del", "path": ["board", "b1"] }), &p1());
    assert!(!run(&s, json!({ "type": "del", "path": ["board", "b1"] }), &gm()).board.contains_key("b1"));
}

#[test]
fn migrate_prueft_soundboard_und_stimmen() {
    let ai = migrate(&{
        let mut v = val(&fixture());
        v["chars"]["wirt"]["ai"] = json!({ "on": true, "voice": "thorsten", "voiceFx": "hex" });
        v["chars"]["ork"]["ai"] = json!({ "on": true, "voice": { "x": 1 }, "voiceFx": "<b>" });
        v["board"] = json!({ "a": { "name": "N", "icon": "url:javascript:alert(1)", "sfx": "a b", "asset": "../x", "vol": 9, "n": "x", "extra": 1 }, "b": "kaputt" });
        v
    })
    .unwrap();
    let back = val(&ai);
    assert_eq!(back["board"].as_object().unwrap().len(), 1);
    let a = &back["board"]["a"];
    assert_eq!(
        (a["id"].clone(), a["name"].clone(), a["icon"].clone(), a["sfx"].clone(), a["asset"].clone(), a["vol"].as_f64(), a["n"].as_f64(), a.get("extra")),
        (json!("a"), json!("N"), json!(""), json!(""), json!(""), Some(1.0), Some(0.0), None)
    );
    assert_eq!((back["chars"]["wirt"]["ai"]["voice"].clone(), back["chars"]["wirt"]["ai"]["voiceFx"].clone()), (json!("thorsten"), json!("hex")));
    assert_eq!((back["chars"]["ork"]["ai"]["voice"].clone(), back["chars"]["ork"]["ai"]["voiceFx"].clone()), (json!(""), json!("")));
}

#[test]
fn demo_und_aktionen_als_typ() {
    let demo = pnp_core::data::demo_campaign();
    let back = migrate(&val(&demo)).unwrap();
    assert_eq!(val(&back), val(&demo));
    let a: Action = de(json!({ "type": "chat", "text": "x", "as": "h1" }));
    assert_eq!(to_value(&a).unwrap()["as"], "h1");
    assert!(!a.is_gm_only());
}

/// Kiste "k1" auf Feld (4,5), Figur "kai" von p1 in Szene "s" bei `at`.
fn chest_fixture(state: &str, at: (f64, f64)) -> Campaign {
    let c = json!({
        "id": "k", "name": "Kisten", "scene": "s",
        "players": { "p1": { "id": "p1", "name": "Anna" }, "p2": { "id": "p2", "name": "Ben" } },
        "chars": {
            "kai": { "id": "kai", "name": "Kai", "owners": { "p1": true }, "items": { "i0": { "id": "i0", "name": "Pfeil", "qty": 3 } } },
            "lea": { "id": "lea", "name": "Lea", "owners": { "p2": true } },
        },
        "scenes": { "s": { "id": "s", "w": 20, "h": 20, "tokens": {
            "a": { "id": "a", "char": "kai", "x": at.0, "y": at.1 },
            "b": { "id": "b", "char": "lea", "x": 15.5, "y": 15.5 },
            "k1": { "id": "k1", "layer": "prop", "name": "Truhe", "x": 4.5, "y": 5.5, "loot": { "state": state, "items": {
                "i0": { "name": "Trank", "qty": 2, "art": "gi:potion-ball", "text": "Heilt 1W6" },
                "i1": { "name": "Pfeil", "qty": 10 },
            } } },
        } } },
    });
    migrate(&c).unwrap()
}

fn take(item: &str, ch: &str) -> Value {
    json!({ "type": "loot.take", "scene": "s", "id": "k1", "item": item, "char": ch })
}

fn chest(s: &Campaign) -> &Loot {
    s.scenes["s"].tokens["k1"].loot.as_ref().unwrap()
}

#[test]
fn kiste_oeffnen_und_nehmen() {
    let s = chest_fixture("closed", (3.5, 4.5));
    let open = json!({ "type": "loot.open", "scene": "s", "id": "k1" });
    assert_eq!(no(&s, take("i0", "kai"), &p1()), "Erst öffnen.");
    assert_eq!(no(&s, open.clone(), &p2()), "Du stehst zu weit weg.");
    let s = run(&s, open, &p1());
    assert_eq!(chest(&s).state, "open");
    // fremde Figur, weit entfernte Figur
    no(&s, take("i0", "kai"), &p2());
    assert_eq!(no(&s, take("i0", "lea"), &p2()), "Du stehst zu weit weg.");

    let s = run(&s, take("i0", "kai"), &p1());
    // neuer Eintrag, weil "i0" im Bogen schon etwas anderes ist
    let trank = s.chars["kai"].items.values().find(|i| i.name == "Trank").unwrap();
    assert_eq!((trank.qty, trank.art.as_str(), trank.text.as_str()), (2.0, "gi:potion-ball", "Heilt 1W6"));
    assert_eq!(s.chars["kai"].items["i0"].name, "Pfeil");
    assert!(!chest(&s).items.contains_key("i0"));
    assert!(last(&s).text.contains("Kai nimmt 2× Trank"));
    no(&s, take("i0", "kai"), &p1());

    // Teilmenge stapelt sich auf die vorhandenen Pfeile
    let mut some = take("i1", "kai");
    some["qty"] = json!(4);
    let s = run(&s, some.clone(), &p1());
    assert_eq!((s.chars["kai"].items["i0"].qty, chest(&s).items["i1"].qty), (7.0, 6.0));
    some["qty"] = json!(-1);
    no(&s, some, &p1());

    let s = run(&s, json!({ "type": "loot.close", "scene": "s", "id": "k1" }), &p1());
    assert_eq!(chest(&s).state, "closed");
}

#[test]
fn verschlossen_versteckt_und_spielleitung() {
    let s = chest_fixture("locked", (3.5, 5.5));
    let open = json!({ "type": "loot.open", "scene": "s", "id": "k1" });
    assert_eq!(no(&s, open.clone(), &p1()), "Das ist verschlossen.");
    // die Spielleitung öffnet auch ohne Figur in der Nähe und befüllt live
    let s = run(&s, open, &gm());
    let s = run(&s, json!({ "type": "set", "path": ["scenes", "s", "tokens", "k1", "loot", "items", "i2"], "value": { "name": "Schlüssel" } }), &gm());
    assert_eq!((chest(&s).state.as_str(), chest(&s).items["i2"].qty), ("open", 1.0));
    let s = run(&s, json!({ "type": "merge", "path": ["scenes", "s", "tokens", "k1", "loot"], "value": { "state": "quatsch" } }), &gm());
    assert_eq!(chest(&s).state, "closed");

    let s = run(&s, json!({ "type": "set", "path": ["scenes", "s", "tokens", "k1", "hidden"], "value": true }), &gm());
    assert_eq!(no(&s, json!({ "type": "loot.open", "scene": "s", "id": "k1" }), &p1()), "Hier gibt es nichts zu öffnen.");
}

#[test]
fn inhalt_sieht_man_erst_wenn_offen() {
    for (state, seen) in [("closed", 0), ("locked", 0), ("open", 2)] {
        let v = view_for(&chest_fixture(state, (3.5, 5.5)), "p1");
        assert_eq!((chest(&v).state.as_str(), chest(&v).items.len()), (state, seen));
        assert_eq!(val(&v).to_string().contains("Heilt 1W6"), state == "open");
    }
    // alte Dateien ohne Kisten bleiben unverändert
    let s = chest_fixture("closed", (3.5, 5.5));
    assert!(val(&s)["scenes"]["s"]["tokens"]["a"].get("loot").is_none());
}
