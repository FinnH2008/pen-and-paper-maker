//! Angeforderte Proben, Schlösser und Fähigkeiten beim Gastgeber – auch mit feindlichen Nachrichten.
use pnp_core::{Actor, Campaign, Char, Env, Player, Scene, Token};
use pnp_rules::core_map::core_system;
use pnp_rules::creation::autobuild;
use pnp_rules::talent::{abilities, Wirkung};
use pnp_rules::{fight, Bogen, Catalog, Content, Draft, Proposal, Sheet, Status};
use serde_json::{json, Value};

fn table() -> Campaign {
    let mut c = pnp_core::new_campaign("t", Some(core_system(&Catalog::builtin())));
    for p in ["p1", "p2"] {
        c.players.insert(p.into(), Player { id: p.into(), name: p.into(), ..Player::default() });
    }
    let mut s = Scene::new(20, 12, 'g');
    s.id = "s1".into();
    c.scenes.clear();
    c.scenes.insert("s1".into(), s);
    c.scene = "s1".into();
    c
}

fn sheets(state: &Campaign, ch: &Char) -> Option<(Sheet, Catalog)> {
    let bogen = Bogen::parse(&ch.sheet)?;
    let grants: Vec<Proposal> = serde_json::from_str(&ch.grants).unwrap_or_default();
    let cat = bogen.catalog();
    Some((bogen.effective_in(state, Some(ch), &grants, &cat), cat))
}

fn run(c: &mut Campaign, who: &Actor, chance: f64, a: Value) -> Result<(), String> {
    fight::apply(c, &a, who, &mut Env::with(1, move || chance), &sheets).map(|_| ())
}

fn hero(c: &mut Campaign, id: &str, player: &str, class: &str, level: u8, x: f64, y: f64) {
    let cat = Catalog::builtin();
    let mut build = autobuild(Draft { level, class: class.into(), ..Draft::default() }, &cat, 7);
    pnp_rules::guard::book_only(&mut build, &cat);
    let mut ch = Char { id: id.into(), name: id.into(), kind: "pc".into(), sheet: Bogen { build, ..Bogen::default() }.text(), ..Char::default() };
    ch.owners.insert(player.into(), true);
    ch.values.insert("lp".into(), json!({ "cur": 30, "max": 30 }));
    c.chars.insert(id.into(), ch);
    let t = Token { id: format!("t{id}"), name: id.into(), char: id.into(), x, y, size: 1.0, ..Token::default() };
    c.scenes["s1"].tokens.insert(t.id.clone(), t);
}

fn view_text(c: &Campaign, player: &str) -> String {
    serde_json::to_string(&pnp_core::view_for(c, player)).unwrap()
}

#[test]
fn verlangen_wuerfeln_und_geheimnisse() {
    let mut c = table();
    hero(&mut c, "a", "p1", "schurke", 3, 3.5, 3.5);
    hero(&mut c, "b", "p2", "kaempfer", 3, 8.5, 8.5);
    let (p1, p2) = (Actor::player("p1"), Actor::player("p2"));
    let ask = |blind: bool, secret: bool| json!({ "type": "probe.ask", "chars": ["a"], "kind": "fertigkeit", "what": "heimlichkeit", "dc": 57, "secret": secret, "blind": blind, "reason": "Am Wachposten vorbei" });
    for kind in ["probe.ask", "probe.lock", "probe.rollall", "probe.clear"] {
        assert!(run(&mut c, &p1, 0.5, json!({ "type": kind, "scene": "s1", "chars": ["a"], "kind": "rettung", "what": "reflex" })).is_err(), "{kind}");
    }
    run(&mut c, &Actor::Gm, 0.5, ask(true, true)).unwrap();
    let id = pnp_core::proben::list(&c)[0].id.clone();
    // Verdeckt: nur Beteiligte erfahren davon, Zielwert bleibt geheim
    assert!(view_text(&c, "p1").contains("Am Wachposten vorbei") && !view_text(&c, "p1").contains("\"dc\":57"));
    assert!(!view_text(&c, "p2").contains("Am Wachposten vorbei"));
    let roll = json!({ "type": "probe.roll", "id": id, "char": "a" });
    assert!(run(&mut c, &p2, 0.9, roll.clone()).unwrap_err().contains("gehört dir nicht"));
    assert!(run(&mut c, &p2, 0.9, json!({ "type": "probe.roll", "id": id, "char": "b" })).unwrap_err().contains("nicht gefragt"));
    assert!(run(&mut c, &p1, 0.9, json!({ "type": "probe.roll", "id": id, "char": "a", "use": ["erfunden#0"] })).is_err());
    run(&mut c, &p1, 0.999, roll.clone()).unwrap();
    assert!(run(&mut c, &p1, 0.9, roll).unwrap_err().contains("schon gewürfelt"));
    let o = pnp_core::proben::list(&c)[0].results["a"].clone();
    assert_eq!((o.die, o.total), (20, 20 + o.bonus));
    assert_eq!(o.bonus, o.parts.iter().map(|p| p.1).sum::<i32>());
    let seen = pnp_core::view_for(&c, "p1");
    assert!(seen.log.values().all(|e| e.roll.is_none()), "verdeckter Wurf darf nicht beim Spieler landen");
    assert_eq!(pnp_core::proben::list(&seen)[0].results["a"].total, 0);
    // Offen mit geheimem Ziel: Ergebnis sichtbar, Zahl des Ziels nicht
    run(&mut c, &Actor::Gm, 0.5, ask(false, true)).unwrap();
    let id = pnp_core::proben::list(&c)[1].id.clone();
    run(&mut c, &p1, 0.0, json!({ "type": "probe.roll", "id": id, "char": "a" })).unwrap();
    let seen = view_text(&c, "p1");
    assert!(!seen.contains("\"dc\":57") && !seen.contains("SG 57"));
    assert_eq!(pnp_core::proben::list(&c)[1].results["a"].degree, Some(0));
    // Vergleichend gegen eine Figur
    run(&mut c, &Actor::Gm, 0.5, json!({ "type": "probe.ask", "chars": "all", "kind": "fertigkeit", "what": "diplomatie", "vs": "b" })).unwrap();
    let id = pnp_core::proben::list(&c)[2].id.clone();
    run(&mut c, &Actor::Gm, 0.5, json!({ "type": "probe.rollall", "id": id })).unwrap();
    let p = pnp_core::proben::list(&c)[2].clone();
    assert!(p.done() && p.vs_total.is_some() && p.results.values().all(|o| Some(o.dc) == p.vs_total));
}

#[test]
fn schloss_knacken_und_falle() {
    let mut c = table();
    hero(&mut c, "a", "p1", "schurke", 3, 3.5, 3.5);
    let p1 = Actor::player("p1");
    c.scenes["s1"].rows[3].replace_range(4..5, "Q");
    let go = json!({ "type": "probe.try", "scene": "s1", "x": 4, "y": 3, "how": "knacken", "char": "a" });
    run(&mut c, &Actor::Gm, 0.5, json!({ "type": "probe.lock", "scene": "s1", "x": 4, "y": 3, "pick": 60 })).unwrap();
    assert!(!view_text(&c, "p1").contains("schloesser"));
    run(&mut c, &p1, 0.5, go.clone()).unwrap();
    assert!(run(&mut c, &p1, 0.5, go.clone()).unwrap_err().contains("wartet schon"));
    let id = pnp_core::proben::list(&c)[0].id.clone();
    run(&mut c, &p1, 0.5, json!({ "type": "probe.roll", "id": id, "char": "a" })).unwrap();
    assert_eq!(&c.scenes["s1"].rows[3][4..5], "Q");
    assert!(run(&mut c, &p1, 0.5, go.clone()).unwrap_err().contains("schon versucht"));
    // neu festgelegt: ein neuer Versuch, und er gelingt
    run(&mut c, &Actor::Gm, 0.5, json!({ "type": "probe.lock", "scene": "s1", "x": 4, "y": 3, "pick": 2 })).unwrap();
    run(&mut c, &p1, 0.5, go).unwrap();
    let id = pnp_core::proben::list(&c).last().unwrap().id.clone();
    run(&mut c, &p1, 0.9, json!({ "type": "probe.roll", "id": id, "char": "a" })).unwrap();
    assert_eq!(&c.scenes["s1"].rows[3][4..5], "O");
    // Falle: verpatzt schnappt sie zu
    let trap = Token { id: "f".into(), name: "Stolperdraht".into(), x: 3.5, y: 4.5, size: 1.0, layer: "prop".into(), ..Token::default() };
    c.scenes["s1"].tokens.insert("f".into(), trap);
    run(&mut c, &Actor::Gm, 0.5, json!({ "type": "probe.lock", "scene": "s1", "token": "f", "trap": true, "pick": 40, "damage": "3d6" })).unwrap();
    assert!(view_text(&c, "p1").contains("\"fallen\":[\"f\"]"));
    run(&mut c, &p1, 0.5, json!({ "type": "probe.try", "scene": "s1", "token": "f", "how": "entschaerfen", "char": "a" })).unwrap();
    let id = pnp_core::proben::list(&c).last().unwrap().id.clone();
    run(&mut c, &p1, 0.0, json!({ "type": "probe.roll", "id": id, "char": "a" })).unwrap();
    assert!(fight::health(&c, "a").unwrap().0 < 30);
}

/// Jede Fähigkeit aller Talente und Klassenmerkmale lässt sich im Kampf ausführen.
#[test]
fn jede_faehigkeit_laeuft() {
    let cat = Catalog::builtin();
    let feats: Vec<_> = cat.feats.values().chain(cat.classes.values().flat_map(|k| &k.feats)).chain(cat.ancestries.values().flat_map(|a| &a.feats)).collect();
    let usable: Vec<_> = feats.iter().filter(|f| f.wirkungen.iter().any(|w| matches!(w, Wirkung::Nutzen { .. } | Wirkung::Wenn { .. }))).collect();
    let mut used = 0;
    let classes = cat.classes.len();
    for (n, class) in cat.classes.keys().enumerate() {
        let mut c = table();
        hero(&mut c, "a", "p1", class, 20, 5.5, 5.5);
        // die Talente reihum auf die Klassen verteilt, sonst dauert es ewig
        let grants: Vec<Proposal> = usable
            .iter()
            .skip(n)
            .step_by(classes)
            .enumerate()
            .map(|(i, f)| Proposal { id: format!("g{i}"), from: "gm".into(), character: "a".into(), level: 20, content: Content::Feat((**f).clone()), note: String::new(), status: Status::Genehmigt, gm_comment: String::new(), original: None })
            .collect();
        c.chars["a"].grants = serde_json::to_string(&grants).unwrap();
        run(&mut c, &Actor::Gm, 0.5, json!({ "type": "fight.spawn", "scene": "s1", "monster": "ork", "point": [6.5, 5.5] })).unwrap();
        run(&mut c, &Actor::Gm, 0.5, json!({ "type": "fight.start", "scene": "s1" })).unwrap();
        let (sheet, scat) = sheets(&c, &c.chars["a"]).unwrap();
        let list = abilities(&sheet.build, &scat, &sheet.play);
        let foe = c.scenes["s1"].tokens.values().find(|t| t.char != "a").unwrap().id.clone();
        for a in &list {
            let mut now = c.clone();
            let msg = json!({ "type": "talent.use", "who": "a", "scene": "s1", "talent": a.key, "target": foe, "point": [4.5, 5.5] });
            match run(&mut now, &Actor::Gm, 0.6, msg) {
                Ok(()) => used += 1,
                Err(e) => assert!(e.contains("waffe") || e.contains("Waffe") || e.contains("Gegner in Reichweite"), "{class} {}: {e}", a.name),
            }
        }
        // Züge und Auslöser laufen durch
        for _ in 0..4 {
            run(&mut c, &Actor::Gm, 0.95, json!({ "type": "combat.next" })).unwrap();
        }
        run(&mut c, &Actor::Gm, 0.5, json!({ "type": "combat.end" })).unwrap();
    }
    assert!(used > 60, "{used}");
}

#[test]
fn faehigkeiten_nur_die_eigenen_und_verbrauchbar() {
    let mut c = table();
    hero(&mut c, "a", "p1", "kaempfer", 20, 3.5, 3.5);
    hero(&mut c, "b", "p2", "magier", 5, 8.5, 8.5);
    let p1 = Actor::player("p1");
    let (sheet, cat) = sheets(&c, &c.chars["a"]).unwrap();
    for msg in [
        json!({ "type": "talent.use", "who": "b", "scene": "s1", "talent": "x#0" }),
        json!({ "type": "talent.use", "who": "a", "scene": "s1", "talent": "erfunden#9" }),
        json!({ "type": "talent.use", "who": "a", "scene": "s1" }),
    ] {
        assert!(run(&mut c, &p1, 0.5, msg).is_err());
    }
    let list = abilities(&sheet.build, &cat, &sheet.play);
    if let Some(a) = list.iter().find(|a| a.max == 1 && !a.target && !a.point) {
        let msg = json!({ "type": "talent.use", "who": "a", "scene": "s1", "talent": a.key });
        if run(&mut c, &p1, 0.6, msg.clone()).is_ok() {
            assert!(run(&mut c, &p1, 0.6, msg).unwrap_err().contains("verbraucht"));
        }
    }
    // Spieler können Boni und Zähler nicht selbst setzen
    let mut forged = Bogen::parse(&c.chars["a"].sheet).unwrap();
    forged.play.talente.buffs.push(pnp_rules::talent::Buff { z: "angriff".into(), w: 99, wuerfel: String::new(), bis: "kampf".into(), von: "a".into(), name: "x".into() });
    let _ = run(&mut c, &p1, 0.5, json!({ "type": "char.set", "id": "a", "path": ["sheet"], "value": forged.text() }));
    assert!(Bogen::parse(&c.chars["a"].sheet).unwrap().play.talente.buffs.iter().all(|b| b.w != 99));
}
