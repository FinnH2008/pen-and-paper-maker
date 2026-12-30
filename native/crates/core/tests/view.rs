//! tests/unit/view.test.mjs – jedes Geheimnis trägt die Markierung GEHEIM.
use pnp_core::patch::{apply, diff};
use pnp_core::*;
use serde_json::{json, to_value, Value};

fn act(s: &mut Campaign, a: Value, actor: &Actor) {
    apply_json(s, &a, actor, &mut Env::with(5, || 0.5)).unwrap();
}

fn fixture() -> Campaign {
    let log = |id: &str, over: Value| {
        let mut e = json!({ "id": id, "n": id[1..].parse::<i64>().unwrap(), "at": 1, "type": "chat", "from": "gm", "text": id });
        for (k, v) in over.as_object().unwrap() {
            e[k.as_str()] = v.clone();
        }
        e
    };
    let cb = |id: &str, over: Value| {
        let mut e = json!({ "id": id, "name": id, "init": 5 });
        for (k, v) in over.as_object().unwrap() {
            e[k.as_str()] = v.clone();
        }
        e
    };
    let draw = |id: &str, kind: &str, pts: Value, text: &str| json!({ "id": id, "by": "gm", "kind": kind, "pts": pts, "color": "#ffffff", "width": 1, "text": text, "fill": "" });
    let v = json!({
        "v": 1, "id": "k", "name": "T", "created": 1, "updated": 1,
        "settings": { "aiKey": "GEHEIM-settings" }, "gmStuff": "GEHEIM-top",
        "system": { "name": "S", "initiative": "1d20", "conditions": [{ "id": "verhext", "name": "Verhext", "color": "#e9b949", "voice": "hex" }],
            "fields": [{ "id": "lp", "key": "lp", "name": "LP", "type": "bar", "def": 10, "max": 10 }, { "id": "n", "key": "n", "name": "N", "type": "long", "def": "" }] },
        "players": {
            "p1": { "id": "p1", "name": "Ada", "color": "#ff0000", "secret": "GEHEIM-p1", "online": true, "seen": 1 },
            "p2": { "id": "p2", "name": "Ben", "color": "#00ff00", "secret": "GEHEIM-p2", "online": true, "seen": 1 } },
        "scenes": {
            "s1": { "id": "s1", "w": 8, "h": 3, "rows": ["gggg#ggg", "gQgg#ggg", "gggg#ggg"], "gmNote": "GEHEIM-scene",
                "fog": { "mode": "manual", "rows": ["11110000", "11110000", "11110000"] },
                "tokens": {
                    "mine": { "id": "mine", "char": "h1", "name": "Heldin", "x": 0.5, "y": 0.5, "link": { "t": "node", "id": "GEHEIM-link" } },
                    "mineFog": { "id": "mineFog", "char": "h1", "name": "Vertraute", "x": 6.5, "y": 0.5 },
                    "other": { "id": "other", "char": "h2", "name": "Barde", "x": 1.5, "y": 0.5 },
                    "ork": { "id": "ork", "char": "ork", "name": "Ork", "x": 2.5, "y": 2.5 },
                    "hidden": { "id": "hidden", "name": "GEHEIM-hidden", "info": "GEHEIM-info", "hidden": true, "x": 3.5, "y": 0.5 },
                    "fogged": { "id": "fogged", "char": "boss", "name": "GEHEIM-fogged", "x": 6.5, "y": 2.5 } },
                "draws": {
                    "a": draw("a", "text", json!([6, 1]), "GEHEIM-draw"),
                    "b": draw("b", "line", json!([1, 1, 6, 1]), ""),
                    "c": draw("c", "rect", json!([5, 0, 8, 3]), "GEHEIM-rect") } },
            "s2": { "id": "s2", "name": "GEHEIM-szene2" } },
        "scene": "s1",
        "chars": {
            "h1": { "id": "h1", "name": "Heldin", "owners": { "p1": true }, "gm": "GEHEIM-gm", "values": { "n": "eigene Notiz" } },
            "h2": { "id": "h2", "name": "Barde", "owners": { "p2": true }, "gm": "GEHEIM-gm2", "values": { "n": "GEHEIM-notiz", "lp": { "cur": 3, "max": 10 } },
                "items": { "i": { "id": "i", "name": "GEHEIM-item" } } },
            "ork": { "id": "ork", "kind": "monster", "name": "GEHEIM-orkchar", "desc": "GEHEIM-desc", "ai": { "on": true, "persona": "GEHEIM-persona" } },
            "boss": { "id": "boss", "kind": "monster", "name": "GEHEIM-boss" },
            "wirt": { "id": "wirt", "kind": "npc", "shared": true, "name": "Wirt", "folder": "GEHEIM-ordner", "gm": "GEHEIM-wirt", "values": { "lp": { "cur": 1, "max": 1 } },
                "ai": { "on": true, "persona": "GEHEIM-persona", "knows": "GEHEIM-knows", "goal": "GEHEIM-goal", "memory": "GEHEIM-memory" } } },
        "story": {
            "nodes": {
                "a": { "id": "a", "title": "Tor", "text": "Du hast {gold} Gold.", "gm": "GEHEIM-nodegm", "fx": [{ "t": "log", "text": "GEHEIM-fx" }], "choices": [
                    { "id": "x", "text": "Weiter", "to": "GEHEIM-ziel", "check": { "formula": "GEHEIM-formel", "dc": 1, "fail": "GEHEIM-fail" }, "fx": [{ "t": "log", "text": "GEHEIM-fx" }] },
                    { "id": "y", "text": "GEHEIM-wahl", "cond": [{ "v": "gold", "op": ">", "val": 100 }] } ] },
                "b": { "id": "b", "title": "GEHEIM-knoten", "text": "GEHEIM-text" } },
            "start": "a", "current": "a", "shown": true, "vars": { "gold": 3, "verrat": "GEHEIM-var" }, "trail": ["GEHEIM-trail"], "votes": { "p2": "x" } },
        "handouts": {
            "h1": { "id": "h1", "title": "Alle", "text": "offen", "to": "all", "n": 1 },
            "h2": { "id": "h2", "title": "GEHEIM-h", "to": "none", "n": 2 },
            "h3": { "id": "h3", "title": "GEHEIM-nurp2", "to": { "p2": true }, "n": 3 },
            "h4": { "id": "h4", "title": "Für dich", "to": { "p1": true, "p2": true }, "n": 4 } },
        "notes": { "n": { "id": "n", "title": "GEHEIM-note", "n": 1 } },
        "tables": { "t": { "id": "t", "name": "GEHEIM-tabelle", "entries": "" } },
        "journal": { "j1": { "id": "j1", "n": 1, "title": "GEHEIM-journal", "shared": false }, "j2": { "id": "j2", "n": 2, "title": "Bisher", "shared": true } },
        "board": { "x": { "id": "x", "name": "GEHEIM-board" } },
        "log": {
            "l1": log("l1", json!({})), "l2": log("l2", json!({ "hidden": true, "text": "GEHEIM-wurf" })), "l3": log("l3", json!({ "to": { "p2": true }, "text": "GEHEIM-flüstern" })),
            "l4": log("l4", json!({ "from": "p2", "to": { "gm": true }, "text": "GEHEIM-p2gm" })), "l5": log("l5", json!({ "from": "p1", "hidden": true })),
            "l6": log("l6", json!({ "from": "p1", "to": { "gm": true } })), "l7": log("l7", json!({ "from": "p2", "hidden": true, "text": "GEHEIM-p2wurf" })),
            "l8": log("l8", json!({ "to": { "p1": true } })) },
        "combat": { "on": true, "round": 1, "turn": "geheim", "list": {
            "held": cb("held", json!({ "char": "h1", "token": "mine" })), "ork": cb("ork", json!({ "char": "ork", "token": "ork" })),
            "geheim": cb("geheim", json!({ "name": "GEHEIM-kampf", "hidden": true })), "nebel": cb("nebel", json!({ "name": "GEHEIM-nebel", "char": "boss", "token": "fogged" })),
            "nebel2": cb("nebel2", json!({ "name": "GEHEIM-nebel2", "char": "boss" })), "versteckt": cb("versteckt", json!({ "name": "GEHEIM-versteckt", "token": "hidden" })) } }
    });
    serde_json::from_value(v).unwrap()
}

fn keys(v: &Value) -> Vec<String> {
    let mut k: Vec<String> = v.as_object().unwrap().keys().cloned().collect();
    k.sort();
    k
}

#[test]
fn kein_geheimnis_rutscht_durch() {
    let s = fixture();
    let v = to_value(view_for(&s, "p1")).unwrap();
    let text = v.to_string();
    if let Some(i) = text.find("GEHEIM") {
        panic!("Leck: {}", &text[i..(i + 30).min(text.len())]);
    }
    assert_eq!(v["view"], true);
    for k in ["notes", "tables", "board"] {
        assert_eq!(v[k], json!({}));
    }
    assert_eq!(keys(&v["scenes"]), ["s1"]);
    let sc = &v["scenes"]["s1"];
    assert_eq!(keys(&sc["tokens"]), ["mine", "mineFog", "ork", "other"]);
    assert!(sc["tokens"]["mine"].get("link").is_none());
    assert_eq!(sc["rows"], json!(["gggg????", "gDgg????", "gggg????"]));
    assert_eq!(keys(&sc["draws"]), ["b"]);
    assert_eq!(keys(&v["chars"]), ["h1", "h2", "wirt"]);
    assert_eq!(v["chars"]["h1"]["values"]["n"], "eigene Notiz");
    assert!(v["chars"]["h1"].get("gm").is_none());
    assert_eq!(v["chars"]["h2"]["values"], json!({ "lp": { "cur": 3, "max": 10 } }));
    assert_eq!(v["chars"]["h2"]["partial"], true);
    let w = &v["chars"]["wirt"];
    assert_eq!((w["talk"].clone(), w.get("ai"), w["values"].clone()), (json!(true), None, json!({})));
    assert_eq!(
        v["story"]["card"],
        json!({ "id": "a", "title": "Tor", "text": "Du hast 3 Gold.", "art": "", "kind": "scene", "choices": [{ "id": "x", "text": "Weiter" }] })
    );
    assert_eq!(v["story"]["votes"], json!({ "p2": "x" }));
    assert_eq!(keys(&v["handouts"]), ["h1", "h4"]);
    assert!(v["handouts"]["h4"].get("to").is_none());
    assert_eq!(keys(&v["journal"]), ["j2"]);
    assert_eq!(keys(&v["log"]), ["l1", "l5", "l6", "l8"]);
    assert_eq!(keys(&v["combat"]["list"]), ["held", "ork"]);
    assert_eq!(v["combat"]["turn"], "");
    // Die Sicht lässt sich beim Spieler wieder einlesen.
    let back: Campaign = serde_json::from_value(v.clone()).unwrap();
    assert_eq!(to_value(back).unwrap(), v);
}

#[test]
fn verdeckte_story_kampf_vor_beginn_nebel_aus() {
    let mut s = fixture();
    s.story.shown = false;
    s.combat.on = false;
    s.scenes["s1"].fog.mode = "off".into();
    let v = view_for(&s, "p1");
    assert!(!v.story.shown && v.story.card.is_none() && v.story.votes.is_empty() && v.story.vars.is_empty());
    assert!(v.combat.list.is_empty());
    let t = &v.scenes["s1"].tokens;
    assert!(t.contains_key("fogged") && !t.contains_key("hidden"));
    assert_eq!(v.scenes["s1"].rows[1], "gDgg#ggg");
}

#[test]
fn wirksamer_stimmfilter_fuer_alle() {
    let mut s = fixture();
    s.scenes["s1"].tokens["other"].conds.insert("verhext".into(), true);
    s.voice_fx.insert("gm".into(), "demon".into());
    assert_eq!(to_value(view_for(&s, "p1").voice_fx).unwrap(), json!({ "gm": "demon", "p2": "hex" }));
}

#[test]
fn zug_ergibt_kleinen_patch() {
    let mut s = fixture();
    // im Kampf dürfte p1 nur im eigenen Zug ziehen; hier geht es um die Größe des Patches
    act(&mut s, json!({ "type": "combat.end" }), &Actor::Gm);
    let a = to_value(view_for(&s, "p1")).unwrap();
    act(&mut s, json!({ "type": "token.move", "scene": "s1", "id": "mine", "x": 0.75, "y": 2.5 }), &Actor::player("p1"));
    let b = to_value(view_for(&s, "p1")).unwrap();
    let patch = diff(&a, &b);
    assert_eq!(
        Value::Array(patch.clone()),
        json!([[["scenes", "s1", "tokens", "mine", "x"], 0.75], [["scenes", "s1", "tokens", "mine", "y"], 2.5]])
    );
    let mut t = a;
    apply(&mut t, &patch);
    assert_eq!(t, b);
}

#[test]
fn geheimes_aendert_nichts_aufdecken_schon() {
    let mut s = fixture();
    let gm = Actor::Gm;
    let a = view_for(&s, "p2");
    act(&mut s, json!({ "type": "set", "path": ["chars", "ork", "gm"], "value": "neu" }), &gm);
    act(&mut s, json!({ "type": "set", "path": ["notes", "n", "text"], "value": "neu" }), &gm);
    act(&mut s, json!({ "type": "tokens.move", "scene": "s1", "moves": { "hidden": [2.5, 1.5], "fogged": [7.5, 1.5] } }), &gm);
    act(&mut s, json!({ "type": "set", "path": ["board", "b"], "value": { "id": "b", "name": "GEHEIM-taste", "sfx": "donner", "vol": 1 } }), &gm);
    act(&mut s, json!({ "type": "set", "path": ["chars", "wirt", "ai", "voice"], "value": "GEHEIM-stimme" }), &gm);
    assert_eq!(view_for(&s, "p2"), a);
    act(&mut s, json!({ "type": "fog.all", "scene": "s1", "on": true }), &gm);
    let b = view_for(&s, "p2");
    let t = &b.scenes["s1"].tokens;
    assert!(t.contains_key("fogged") && !t.contains_key("hidden"));
    assert_eq!(b.scenes["s1"].rows[0], "gggg#ggg");
}

#[test]
fn logbuch_und_aufgaben() {
    let mut c = new_campaign("T", None);
    let mut env = Env::new();
    for (pid, name) in [("p1", "Ann"), ("p2", "Ben")] {
        c.players.insert(pid.into(), Player { id: pid.into(), name: name.into(), ..Player::default() });
    }
    let act = |c: &mut Campaign, env: &mut Env, v: serde_json::Value, who: &Actor| apply_json(c, &v, who, env);
    let p1 = Actor::player("p1");
    let p2 = Actor::player("p2");
    let long = "x".repeat(100_000);
    let id = act(&mut c, &mut env, json!({ "type": "journal.write", "title": long, "text": long }), &p1).unwrap().result.unwrap();
    let id = id.as_str().unwrap().to_string();
    assert!(c.journal[&id].by == "p1" && c.journal[&id].shared && c.journal[&id].title.chars().count() <= 120 && c.journal[&id].text.chars().count() < 100_000);
    assert!(view_for(&c, "p2").journal.contains_key(&id));
    // fremde Einträge bleiben unberührt
    assert!(act(&mut c, &mut env, json!({ "type": "journal.write", "id": id, "title": "a", "text": "b" }), &p2).is_err());
    assert!(act(&mut c, &mut env, json!({ "type": "journal.remove", "id": id }), &p2).is_err());
    act(&mut c, &mut env, json!({ "type": "journal.write", "id": id, "title": "Neu", "text": "b" }), &p1).unwrap();
    act(&mut c, &mut env, json!({ "type": "journal.remove", "id": id }), &Actor::Gm).unwrap();
    assert!(c.journal.is_empty());
    for _ in 0..100 {
        act(&mut c, &mut env, json!({ "type": "journal.write", "title": "", "text": "a" }), &p1).unwrap();
    }
    assert!(act(&mut c, &mut env, json!({ "type": "journal.write", "title": "", "text": "a" }), &p1).is_err());

    let quest = json!({ "id": "q1", "title": "Glocke", "text": "Findet sie", "gm": "GEHEIM-notiz", "shared": false,
        "steps": [{ "text": "Zum Turm", "done": true }, { "text": "GEHEIM-schritt", "hidden": true }] });
    act(&mut c, &mut env, json!({ "type": "set", "path": ["quests", "q1"], "value": quest }), &Actor::Gm).unwrap();
    assert!(view_for(&c, "p1").quests.is_empty());
    assert!(act(&mut c, &mut env, json!({ "type": "set", "path": ["quests", "q1", "shared"], "value": true }), &p1).is_err());
    act(&mut c, &mut env, json!({ "type": "set", "path": ["quests", "q1", "shared"], "value": true }), &Actor::Gm).unwrap();
    let v = view_for(&c, "p1");
    assert_eq!((v.quests["q1"].steps.len(), v.quests["q1"].state.as_str()), (1, "open"));
    assert!(!serde_json::to_string(&v).unwrap().contains("GEHEIM"));
    // gespeichert und geladen bleibt alles erhalten
    let back = migrate(&serde_json::to_value(&c).unwrap()).unwrap();
    assert_eq!((back.quests, back.journal), (c.quests.clone(), c.journal.clone()));
}

#[test]
fn vorlagen_wuerfeln_ohne_kopie() {
    let mut c = new_campaign("T", None);
    let mut env = Env::new();
    assert!(pnp_core::data::tables().len() > 70);
    for t in pnp_core::data::tables() {
        for _ in 0..30 {
            let r = apply_json(&mut c, &json!({ "type": "table.roll", "id": t.id, "hidden": true }), &Actor::Gm, &mut env).unwrap();
            let text = r.result.unwrap();
            let text = text.as_str().unwrap();
            assert!(!text.is_empty() && !text.contains(['{', '}', '[', '|']), "{}: {text}", t.name);
        }
    }
    assert!(c.tables.is_empty());
}
