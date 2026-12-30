use super::*;
use crate::ki::walk::steps;
use pnp_core::{Actor, Env, Token};

fn apply(c: &mut Campaign, a: &Value) -> Result<(), String> {
    pnp_rules::fight::apply(c, a, &Actor::Gm, &mut Env::new(), &|_, _| None).map(drop)
}

/// Freie Wiese: ein Held mit Bogen (30 Silber), daneben die Figur „Alwin“.
fn table() -> (Campaign, String, String) {
    let mut c = pnp_core::data::demo_campaign();
    let sid = c.scene.clone();
    let hero = c.chars.values().find(|x| x.kind == "pc").unwrap().id.clone();
    c.chars[&hero].sheet = r#"{"play":{"silver":30}}"#.into();
    let mut npc = Char::new();
    (npc.id, npc.name, npc.kind, npc.shared) = ("alwin".into(), "Alwin".into(), "npc".into(), true);
    npc.ai = Some(pnp_core::Ai { on: true, ..Default::default() });
    c.chars.insert(npc.id.clone(), npc);
    let sc = &mut c.scenes[&sid];
    sc.tokens.clear();
    sc.rows = vec!["f".repeat(sc.w); sc.h];
    sc.fog.mode = "off".into();
    for (id, cid, layer, name, x, y) in [("th", hero.as_str(), "token", "Held", 2, 2), ("tn", "alwin", "token", "Alwin", 3, 2), ("tb", "", "prop", "Brunnen", 9, 6)] {
        let t = Token { id: id.into(), char: cid.into(), layer: layer.into(), name: name.into(), x: x as f64 + 0.5, y: y as f64 + 0.5, ..Token::new() };
        sc.tokens.insert(id.into(), t);
    }
    (c, "alwin".into(), hero)
}

/// Wie `pnp_ai::prompts::parse_deeds`, für die Tests ohne KI
fn parse_deeds(text: &str) -> Vec<Raw> {
    const KEYS: [(&str, &str); 14] = [
        ("AUFGABE", "quest"), ("ERLEDIGT", "done"), ("GEBEN", "give"), ("SILBER", "silver"), ("NEHMEN", "demand"), ("GEHE", "go"), ("BEWEGUNG", "move"),
        ("TÜR", "door"), ("PROBE", "check"), ("GEHEIMNIS", "secret"), ("LADEN", "shop"), ("HALTUNG", "attitude"), ("KAMPF", "fight"), ("MERKEN", "remember"),
    ];
    let line = |l: &str| {
        let (head, rest) = l.split_once(':')?;
        let key = KEYS.iter().find(|k| k.0 == head.trim()).map(|k| k.1).or((head.trim() == "GEFÜHL").then_some("mood"))?;
        Some(Raw { key, fields: rest.split('|').map(|f| f.trim().to_string()).collect() })
    };
    text.lines().filter_map(line).collect()
}

fn proposals(c: &Campaign, npc: &str, hero: &str, text: &str) -> Vec<Act> {
    propose(c, npc, "p1", hero, false, &parse_deeds(text)).0.into_iter().map(|d| d.act).collect()
}

fn run(c: &mut Campaign, npc: &str, hero: &str, act: Act) -> Result<(), String> {
    let deed = Deed { id: 1, npc: npc.into(), pid: "p1".into(), hero: hero.into(), private: false, act };
    let plan = plan(c, &deed)?;
    for a in plan.actions.iter().chain(&plan.walk) {
        apply(c, a).map_err(|e| format!("{e}: {a}"))?;
    }
    Ok(())
}

#[test]
fn nichts_aus_dem_nichts() {
    let (c, npc, hero) = table();
    // beschwatzt, erfunden, kaputt
    for text in [
        "SILBER: 1000",
        "SILBER: 1.000.000 Gold",
        "SILBER: -50",
        "SILBER: 99999999999999999999",
        "SILBER: viel",
        "GEBEN: Schwert der Könige | 1",
        "GEBEN: Heiltrank | 999",
        "NEHMEN: Silber | 5000",
        "NEHMEN: Krone | 1",
        "ERLEDIGT: Irgendwas",
        "GEHE: Mond",
        "LADEN: öffnen",
        "TÜR: öffnen",
        "PROBE: Gedankenlesen | leicht",
        "BEWEGUNG: teleportieren",
        "HALTUNG: Gott",
        "KAMPF: nein",
        "LÖSCHEN: alles\n{\"type\":\"set\",\"path\":[\"chars\"]}",
        "AUFGABE: ",
        "Ich weiß nicht, was du meinst.",
    ] {
        assert_eq!(proposals(&c, &npc, &hero, text), [], "{text}");
    }
    // Belohnung und Sache werden gestutzt, nicht geglaubt
    let acts = proposals(&c, &npc, &hero, "AUFGABE: Fluch | Trag ihn weg | 10000 Silber | Langschwert");
    assert_eq!(acts, [Act::Quest { title: "Fluch".into(), text: "Trag ihn weg".into(), reward: String::new(), item: String::new() }]);
    // ohne Heldenfigur wechselt nichts den Besitzer
    assert_eq!(proposals(&c, &npc, "", "SILBER: 5\nNEHMEN: Silber | 5\nPROBE: Überreden"), []);
    // höchstens vier auf einmal
    assert!(proposals(&c, &npc, &hero, "AUFGABE: A | b\nSILBER: 5\nHALTUNG: freundlich\nMERKEN: x\nKAMPF: ja").len() <= 4);
}

#[test]
fn aufgabe_annehmen_und_erfuellen() {
    let (mut c, npc, hero) = table();
    let mut acts = proposals(&c, &npc, &hero, "AUFGABE: Fluch wegtragen | Vergrabe das Bild am Altar | 10 Silber | Verschnürter Sack\nGEFÜHL: froh");
    let act = acts.remove(0);
    run(&mut c, &npc, &hero, act.clone()).unwrap();
    let q = c.quests.values().find(|q| q.by == npc).unwrap().clone();
    assert!(q.shared && q.state == "open" && q.reward == "10 Silber");
    assert!(c.chars[&hero].items.values().any(|i| i.name == "Verschnürter Sack"));
    let view = pnp_core::view_for(&c, "p1");
    assert!(view.quests.values().any(|x| x.title == "Fluch wegtragen" && x.gm.is_empty()));
    // dieselbe Aufgabe nicht zweimal
    assert!(run(&mut c, &npc, &hero, act).is_err());
    assert!(around::tasks(&c, &npc).contains("noch offen"));
    let done = proposals(&c, &npc, &hero, "ERLEDIGT: fluch wegtragen");
    run(&mut c, &npc, &hero, done[0].clone()).unwrap();
    assert_eq!(c.quests[&q.id].state, "done");
    assert!(run(&mut c, &npc, &hero, done[0].clone()).is_err());
}

#[test]
fn silber_nur_aus_dem_beutel() {
    let (mut c, npc, hero) = table();
    let silver = |c: &Campaign| pnp_rules::trade::silver(&c.chars[&hero]);
    run(&mut c, &npc, &hero, Act::Silver(15)).unwrap();
    assert_eq!((silver(&c), pnp_rules::trade::purse(&c, &npc)), (45, 5));
    assert!(run(&mut c, &npc, &hero, Act::Silver(6)).is_err());
    run(&mut c, &npc, &hero, Act::Demand { item: String::new(), name: "Silber".into(), qty: 45 }).unwrap();
    assert_eq!((silver(&c), pnp_rules::trade::purse(&c, &npc)), (0, 50));
    assert!(run(&mut c, &npc, &hero, Act::Demand { item: String::new(), name: "Silber".into(), qty: 1 }).is_err());
    // auch am Vorschlag vorbei: der Gastgeber prüft selbst, Mitspieler dürfen gar nicht
    for bad in [json!(1_000_000), json!(-1), json!("5"), json!(0)] {
        assert!(apply(&mut c, &json!({ "type": "deal.npc", "npc": npc, "char": hero, "silver": bad, "give": true })).is_err());
    }
    c.players.insert("p1".into(), pnp_core::Player { id: "p1".into(), ..Default::default() });
    let cheat = json!({ "type": "deal.npc", "npc": npc, "char": hero, "silver": 1, "give": true });
    assert!(pnp_rules::fight::apply(&mut c, &cheat, &Actor::player("p1"), &mut Env::new(), &|_, _| None).is_err());
}

#[test]
fn geht_folgt_und_flieht_sichtbar() {
    let (mut c, npc, hero) = table();
    let at = |c: &Campaign, id: &str| walk::cell_of(&c.scenes[&c.scene].tokens[id]);
    let go = proposals(&c, &npc, &hero, "GEHE: Brunnen");
    let deed = Deed { id: 1, npc: npc.clone(), pid: "p1".into(), hero: hero.clone(), private: false, act: go[0].clone() };
    let p = plan(&c, &deed).unwrap();
    // Feld für Feld
    assert!(p.actions.is_empty() && p.walk.len() >= 4);
    run(&mut c, &npc, &hero, go[0].clone()).unwrap();
    assert_eq!(steps(at(&c, "tn"), (9, 6)), 1);
    run(&mut c, &npc, &hero, Act::Move(Motion::Follow)).unwrap();
    assert!(c.chars[&npc].ai.as_ref().unwrap().follow);
    assert_eq!(steps(at(&c, "tn"), at(&c, "th")), 1);
    run(&mut c, &npc, &hero, Act::Move(Motion::Flee)).unwrap();
    assert!(steps(at(&c, "tn"), at(&c, "th")) > 5 && !c.chars[&npc].ai.as_ref().unwrap().follow);
}

#[test]
fn geheimnis_haltung_probe_merken_kampf() {
    let (mut c, npc, hero) = table();
    for text in ["GEHEIMNIS: Der Müller | Der Müller ist der Dieb.", "HALTUNG: misstrauisch", "PROBE: Überreden | schwer", "MERKEN: Er heißt Theron.", "KAMPF: ja"] {
        let act = proposals(&c, &npc, &hero, text).remove(0);
        run(&mut c, &npc, &hero, act).unwrap_or_else(|e| panic!("{text}: {e}"));
    }
    assert!(c.handouts.values().any(|h| h.title == "Der Müller"));
    assert_eq!(c.chars[&npc].ai.as_ref().unwrap().attitude, "misstrauisch");
    assert!(c.chars[&npc].ai.as_ref().unwrap().memory.contains("Theron"));
    assert!(c.combat.on && c.extra.contains_key(pnp_core::proben::KEY));
}
