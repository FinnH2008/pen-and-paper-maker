use super::*;
use pnp_core::state::Player;

fn apply(c: &mut Campaign, actor: &Actor, a: &Value) -> Result<(), String> {
    pnp_rules::fight::apply(c, a, actor, &mut Env::new(), &|_, _| None).map(drop)
}

fn add_char(c: &mut Campaign, id: &str, name: &str, kind: &str, ai: bool) {
    let mut ch = Char::new();
    (ch.id, ch.name, ch.kind, ch.shared) = (id.into(), name.into(), kind.into(), true);
    ch.ai = ai.then(|| pnp_core::Ai { on: true, ..Default::default() });
    c.chars.insert(id.into(), ch);
}

/// Wiese mit Mauer: bei (5,2) eine abgeschlossene Tür, davor der Held, dahinter Jost (Wache).
fn table() -> (Campaign, String) {
    let mut c = pnp_core::data::demo_campaign();
    let sid = c.scene.clone();
    let hero = c.chars.values().find(|x| x.kind == "pc").unwrap().id.clone();
    let mut p = Player { id: "p1".into(), name: "Ada".into(), ..Player::default() };
    p.online = true;
    c.players.insert("p1".into(), p);
    c.chars[&hero].owners.insert("p1".into(), true);
    add_char(&mut c, "jost", "Jost", "npc", true);
    add_char(&mut c, "wolf", "Grauwolf", "monster", false);
    let sc = &mut c.scenes[&sid];
    sc.tokens.clear();
    let mut rows = vec!["f".repeat(sc.w); sc.h];
    for (y, row) in rows.iter_mut().enumerate().take(6) {
        row.replace_range(5..6, if y == 2 { "Q" } else { "W" });
    }
    sc.rows = rows;
    sc.fog.mode = "off".into();
    let tokens = [("th", hero.as_str(), "token", "Held", 4, 2), ("tj", "jost", "token", "Jost", 7, 2), ("tw", "wolf", "token", "Grauwolf", 2, 8), ("tk", "", "prop", "Eichentruhe", 3, 3)];
    for (id, cid, layer, name, x, y) in tokens {
        let t = Token { id: id.into(), char: cid.into(), layer: layer.into(), name: name.into(), x: x as f64 + 0.5, y: y as f64 + 0.5, ..Token::new() };
        sc.tokens.insert(id.into(), t);
    }
    sc.tokens["tk"].loot = Some(pnp_core::state::Loot { state: "locked".into(), ..Default::default() });
    let mut gold = Token { id: "tg".into(), layer: "prop".into(), name: "Geheimfach".into(), x: 6.5, y: 1.5, ..Token::new() };
    gold.hidden = true;
    sc.tokens.insert("tg".into(), gold);
    (c, hero)
}

fn wish(c: &Campaign, hero: &str, text: &str) -> Wish {
    Wish { id: "w1".into(), by: "p1".into(), char: hero.into(), text: text.into(), scene: c.scene.clone(), status: "offen".into(), ..Wish::default() }
}

#[test]
fn das_ziel_ergibt_sich_aus_dem_gesagten() {
    let (c, hero) = table();
    let aim = |t: &str| aim_of(&c, &wish(&c, &hero, t));
    assert_eq!(aim("Ich trete die Tür ein"), Aim::Cell(5, 2));
    assert_eq!(aim("Ich lenke die Wache ab"), Aim::Token("tj".into()));
    assert_eq!(aim("Ich rede mit Jost"), Aim::Token("tj".into()));
    assert_eq!(aim("Ich knacke die Truhe"), Aim::Token("tk".into()));
    assert_eq!(aim("Ich pfeife ein Lied"), Aim::Nothing);
    // Verstecktes wird nicht zum Ziel
    assert_eq!(aim("Ich öffne das Geheimfach"), Aim::Nothing);
}

#[test]
fn vorschlag_ohne_modell() {
    let (c, hero) = table();
    let plan = guess(&c, &wish(&c, &hero, "Ich trete die Tür ein"));
    let check = plan.check.unwrap();
    assert_eq!((check.what.as_str(), check.tag.as_str(), check.dc), ("athletik", "aufbrechen", 20));
    assert!(plan.success.contains(&Effect::OpenDoor { x: 5, y: 2 }) && plan.success.contains(&Effect::Alarm), "{:?}", plan.success);
    assert!(plan.failure.iter().any(|e| matches!(e, Effect::Damage { level: Level::Small, .. })));
    let plan = guess(&c, &wish(&c, &hero, "Ich versuche die Wache abzulenken"));
    assert_eq!(plan.check.unwrap().what, "taeuschung");
    assert_eq!(plan.success, [Effect::Distract { npc: "jost".into() }]);
    let plan = guess(&c, &wish(&c, &hero, "Ich lenke den Wächter ab"));
    assert_eq!(plan.check.unwrap().what, "taeuschung");
    let plan = guess(&c, &wish(&c, &hero, "Ich greife den Grauwolf an"));
    assert!(plan.check.is_none());
    assert_eq!(plan.success, [Effect::Fight]);
}

#[test]
fn die_ki_waehlt_nur_aus_dem_angebot() {
    let (c, hero) = table();
    let w = wish(&c, &hero, "Ich trete die Tür ein");
    let base = guess(&c, &w);
    let words = |list: &[&str]| list.iter().map(|s| s.to_string()).collect();
    let raw = Raw {
        check: "Athletik".into(),
        difficulty: "sehr schwer".into(),
        success: words(&["tür_auf", "schaden_groß", "alles Gold", "nimm_krone", "ziel_schaden_groß"]),
        failure: words(&["tür_auf", "liegend", "ziel_fliegt_weg"]),
    };
    // ein von der Spielleitung geschriebener Satz bleibt stehen
    let base = Plan { ok_text: "Die Tür kracht aus den Angeln.".into(), ..base };
    let plan = from_model(&c, &w, &base, &raw);
    assert_eq!(plan.success, [Effect::OpenDoor { x: 5, y: 2 }]);
    // Misslingen öffnet keine Tür
    assert_eq!(plan.failure, [Effect::Cond { who: hero.clone(), cond: "liegend".into() }]);
    assert_eq!((plan.check.unwrap().dc, plan.ok_text.as_str(), plan.fail_text.as_str()), (25, "Die Tür kracht aus den Angeln.", ""));
    // wer hindurch will, öffnet zuerst
    let through = from_model(&c, &w, &base, &Raw { success: words(&["hindurch"]), ..Raw::default() });
    assert_eq!(through.success, [Effect::OpenDoor { x: 5, y: 2 }, Effect::Through { x: 5, y: 2 }]);
    // Unsinn lässt den Vorschlag nach Stichwörtern stehen
    let plan = from_model(&c, &w, &base, &Raw { check: "Gedankenlesen".into(), ..Raw::default() });
    assert_eq!((plan.check, plan.success), (base.check, base.success));
    let plan = from_model(&c, &w, &guess(&c, &w), &Raw { check: "keine".into(), success: words(&["-"]), failure: words(&["schaden_klein"]), ..Raw::default() });
    assert!(plan.check.is_none() && plan.success.is_empty() && plan.failure.is_empty());
}

#[test]
fn geheimes_bleibt_bei_der_spielleitung() {
    let (c, hero) = table();
    let w = wish(&c, &hero, "Ich suche alles ab");
    assert!(!brief(&c, &w, &Aim::Nothing).contains("Geheimfach"));
    let offers = offer(&c, &w, &Aim::Nothing);
    assert!(offers.iter().any(|x| x.effect == Effect::Reveal && x.label.contains("Geheimfach")));
    // der Name des Versteckten steht auch in keiner Kennung für das Modell
    assert!(offers.iter().filter(|x| x.model).all(|x| !x.key.contains("geheim")));
    assert!(offers.iter().filter(|x| matches!(x.effect, Effect::Handout { .. })).all(|x| !x.model));
}

#[test]
fn tuer_auf_und_alle_folgen_greifen() {
    let (mut c, hero) = table();
    let sid = c.scene.clone();
    let mut w = wish(&c, &hero, "Ich trete die Tür ein");
    w.cell = Some((5, 2));
    let aim = aim_of(&c, &w);
    let plan = Plan { aim, success: vec![Effect::OpenDoor { x: 5, y: 2 }, Effect::Through { x: 5, y: 2 }, Effect::Alarm], failure: vec![Effect::Cond { who: hero.clone(), cond: "liegend".into() }, Effect::Damage { who: hero.clone(), level: Level::Small }], ..Plan::default() };
    let out = resolve(&c, &w, &plan, true);
    assert_eq!(out.skipped, 0);
    // der Weg führt durch die eben geöffnete Tür
    let (who, steps) = &out.walks[0];
    assert_eq!(who, &hero);
    assert!(steps.len() >= 2, "{steps:?}");
    // Jost hört es und kommt
    assert!(out.moods.iter().any(|m| m.0 == "jost"));
    for a in out.actions.iter().chain(out.walks.iter().flat_map(|w| &w.1)) {
        apply(&mut c, &Actor::Gm, a).unwrap_or_else(|e| panic!("{e}: {a}"));
    }
    assert_eq!(door_state(&c.scenes[&sid], (5, 2)), Some("open"));
    assert!(cell_of(&c.scenes[&sid].tokens["th"]).0 >= 6);
    assert!(story(&c, &w, &plan, true, &out).contains("Die Tür ist offen."));

    let (mut c, _) = table();
    let out = resolve(&c, &w, &plan, false);
    for a in &out.actions {
        apply(&mut c, &Actor::Gm, a).unwrap_or_else(|e| panic!("{e}: {a}"));
    }
    assert_eq!(door_state(&c.scenes[&sid], (5, 2)), Some("locked"));
    assert!(story(&c, &w, &plan, false, &out).contains("Schaden"));

    // erzählt wird nur, was eintritt: Was es nicht gibt, wird weder genommen noch erwähnt
    let (c, _) = table();
    let take = Plan { aim: Aim::Token("tj".into()), success: vec![Effect::TakeItem { from: "jost".into(), item: "schluessel".into() }], ..Plan::default() };
    let out = resolve(&c, &w, &take, true);
    assert!(out.actions.is_empty() && out.skipped == 1);
    assert_eq!(story(&c, &w, &take, true, &out), "Dabei ändert sich nichts.");
}

#[test]
fn was_nicht_angeboten_ist_entfaellt() {
    let (mut c, hero) = table();
    let w = wish(&c, &hero, "Ich nehme alles");
    let plan = Plan {
        aim: Aim::Token("tj".into()),
        success: vec![
            Effect::OpenDoor { x: 1, y: 1 },
            Effect::TakeSilver { from: "jost".into(), n: 100_000 },
            Effect::TakeItem { from: "jost".into(), item: "krone".into() },
            Effect::Damage { who: "gibtsnicht".into(), level: Level::Big },
            Effect::Cond { who: "jost".into(), cond: "versteinert".into() },
            Effect::Handout { id: "nix".into() },
        ],
        ..Plan::default()
    };
    let out = resolve(&c, &w, &plan, true);
    assert_eq!((out.actions.len(), out.skipped), (0, 6));
    // im Kampf läuft niemand außer der Reihe
    c.combat.on = true;
    let out = resolve(&c, &w, &Plan { success: vec![Effect::Hide, Effect::Fight], ..Plan::default() }, true);
    assert!(out.walks.is_empty() && out.actions.is_empty());
}

#[test]
fn ablenken_und_kampf() {
    let (mut c, hero) = table();
    let w = wish(&c, &hero, "Ich lenke die Wache ab");
    let plan = Plan { aim: Aim::Token("tj".into()), success: vec![Effect::Distract { npc: "jost".into() }], failure: vec![Effect::Attitude { npc: "jost".into(), to: "feindlich".into() }], ..Plan::default() };
    let out = resolve(&c, &w, &plan, true);
    assert!(!out.walks.is_empty(), "Jost geht beiseite");
    let out = resolve(&c, &w, &plan, false);
    for a in &out.actions {
        apply(&mut c, &Actor::Gm, a).unwrap_or_else(|e| panic!("{e}: {a}"));
    }
    assert_eq!(c.chars["jost"].ai.as_ref().unwrap().attitude, "feindlich");

    let (mut c, hero) = table();
    let w = wish(&c, &hero, "Ich greife den Grauwolf an");
    let out = resolve(&c, &w, &Plan { aim: Aim::Token("tw".into()), success: vec![Effect::Fight], ..Plan::default() }, true);
    for a in &out.actions {
        apply(&mut c, &Actor::Gm, a).unwrap_or_else(|e| panic!("{e}: {a}"));
    }
    assert!(c.combat.on);
}

#[test]
fn verstecktes_entdecken() {
    let (mut c, hero) = table();
    let w = wish(&c, &hero, "Ich suche alles ab");
    let out = resolve(&c, &w, &Plan { success: vec![Effect::Reveal], ..Plan::default() }, true);
    for a in &out.actions {
        apply(&mut c, &Actor::Gm, a).unwrap();
    }
    let sid = c.scene.clone();
    assert!(!c.scenes[&sid].tokens["tg"].hidden);
    assert_eq!(out.facts, ["Entdeckt: Geheimfach."]);
}

/// Der ganze Weg ohne Modell: Karte, annehmen, würfeln, Folgen und Erzählung.
#[test]
fn karte_wuerfeln_folgen() {
    use crate::ki::desk::Desk;
    use crate::ki::{Info, Motor};
    use crate::session::Session;
    let (c, hero) = table();
    let sid = c.scene.clone();
    let mut s = Session::host(c, "", None, pnp_net::Mode::Loopback, std::sync::Arc::new(|| {})).unwrap();
    let mut motor = Motor::new(std::env::temp_dir().join("pnp-ohne-modell"), std::sync::Arc::new(|| {}));
    let (mut desk, info) = (Desk::default(), Info::default());
    s.dispatch(json!({ "type": "wish.ask", "char": hero, "text": "Ich trete die Tür ein", "x": 5, "y": 2 }));
    desk.tick(&mut s, &mut motor, &info, false);
    let card = &desk.cards[0];
    assert!(!card.thinking && card.plan.success.contains(&Effect::OpenDoor { x: 5, y: 2 }));
    let id = card.wish.id.clone();
    // der Zielwert 5 bei Erfolg würde sonst vom Würfel abhängen: ohne Probe gelingt es
    desk.cards[0].plan.check = None;
    desk.accept(&mut s, &id);
    desk.tick(&mut s, &mut motor, &info, false);
    assert_eq!(door_state(&s.state.scenes[&sid], (5, 2)), Some("open"));
    let done = pnp_core::wish::list(&s.state).remove(0);
    assert_eq!((done.status.as_str(), done.success), ("fertig", Some(true)));
    assert!(done.result.contains("Die Tür ist offen."), "{}", done.result);

    // mit Probe: erst nach dem Wurf, und auch dann erst nach kurzer Spannung
    s.dispatch(json!({ "type": "wish.ask", "char": hero, "text": "Ich suche alles ab" }));
    desk.tick(&mut s, &mut motor, &info, false);
    let id = desk.cards[0].wish.id.clone();
    desk.accept(&mut s, &id);
    desk.tick(&mut s, &mut motor, &info, false);
    let probe = pnp_core::proben::list(&s.state).remove(0);
    assert!(desk.wait().is_none() && desk.cards.is_empty());
    s.dispatch(json!({ "type": "probe.roll", "id": probe.id, "char": hero }));
    desk.tick(&mut s, &mut motor, &info, false);
    assert!(desk.wait().is_some());
    // die Spielleitung räumt die Probe weg: der Wurf gilt trotzdem
    s.dispatch(json!({ "type": "probe.cancel", "id": probe.id }));
    assert!(pnp_core::proben::list(&s.state).is_empty());
    std::thread::sleep(std::time::Duration::from_millis(2300));
    desk.tick(&mut s, &mut motor, &info, false);
    assert!(pnp_core::wish::list(&s.state).iter().any(|w| w.id == id && w.status == "fertig"));
}
