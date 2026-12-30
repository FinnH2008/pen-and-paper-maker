//! Wirkungen von Gegenständen: Essen, Einflößen, Anlegen, Runden und Rettungswürfe.
use pnp_core::state::{Item, Place};
use pnp_core::{Actor, Campaign, Env, Player, Scene, Token};
use pnp_rules::core_map::core_system;
use pnp_rules::creation::autobuild;
use pnp_rules::{fight, pool, power, Bogen, Catalog, Draft};
use serde_json::{json, Value};

const A: &str = "ca";
const B: &str = "cb";

fn p1() -> Actor {
    Actor::player("p1")
}

/// Würfelt immer `die` (0.0 … 1.0).
fn send(c: &mut Campaign, who: &Actor, a: Value, die: f64) -> Result<(), String> {
    fight::apply(c, &a, who, &mut Env::with(1, move || die), &pnp_rules_sheets).map(|_| ())
}
fn pnp_rules_sheets(_: &Campaign, ch: &pnp_core::state::Char) -> Option<(pnp_rules::character::Sheet, Catalog)> {
    let bogen = Bogen::parse(&ch.sheet)?;
    let cat = bogen.catalog();
    Some((bogen.effective_in(&Campaign::default(), Some(ch), &[], &cat), cat))
}
fn ok(c: &mut Campaign, who: &Actor, a: Value, die: f64) {
    send(c, who, a.clone(), die).unwrap_or_else(|e| panic!("{e}: {a}"));
}

fn table() -> Campaign {
    let mut c = pnp_core::new_campaign("t", Some(core_system(&Catalog::builtin())));
    for p in ["p1", "p2"] {
        c.players.insert(p.into(), Player { id: p.into(), name: p.into(), ..Player::default() });
    }
    let mut s = Scene { id: "s".into(), ..Scene::new(20, 12, 'g') };
    for (t, ch, x) in [("ta", A, 2.5), ("tb", B, 3.5)] {
        s.tokens.insert(t.into(), Token { id: t.into(), char: ch.into(), x, y: 2.5, ..Token::new() });
    }
    c.scenes.clear();
    c.scenes.insert("s".into(), s);
    c.scene = "s".into();
    let cat = Catalog::builtin();
    for (id, seed) in [(A, 3), (B, 4)] {
        let mut build = autobuild(Draft { level: 1, class: "klingenmeister".into(), ..Draft::default() }, &cat, seed);
        pnp_rules::guard::book_only(&mut build, &cat);
        let sheet = Bogen { build, ..Bogen::default() }.text();
        let who = if id == A { p1() } else { Actor::player("p2") };
        ok(&mut c, &who, json!({ "type": "char.create", "char": { "id": id, "name": id, "kind": "pc", "sheet": sheet } }), 0.5);
    }
    c
}

fn pool_item(name: &str) -> Value {
    serde_json::to_value(pool::entries().iter().find(|e| e.name == name).unwrap_or_else(|| panic!("{name}")).item()).unwrap()
}
fn iid(c: &Campaign, cid: &str, name: &str) -> Option<String> {
    c.chars[cid].items.values().find(|i: &&Item| i.name == name).map(|i| i.id.clone())
}
fn conds(c: &Campaign, cid: &str) -> Vec<String> {
    fight::conditions(&c.chars[cid]).keys().cloned().collect()
}

#[test]
fn giftpilz_wirkt_beim_essen_und_auch_beim_einfloessen() {
    let mut c = table();
    ok(&mut c, &Actor::Gm, json!({ "type": "item.grant", "item": pool_item("Waldpilz"), "to": A }), 0.5);
    ok(&mut c, &Actor::Gm, json!({ "type": "item.grant", "item": pool_item("Waldpilz"), "to": A }), 0.5);
    let lp = fight::health(&c, B).unwrap().0;
    let id = iid(&c, A, "Waldpilz").unwrap();
    ok(&mut c, &p1(), json!({ "type": "item.use", "char": A, "item": id, "on": B }), 0.1);
    assert_eq!(conds(&c, B), ["vergiftet"]);
    assert!(fight::health(&c, B).unwrap().0 < lp);
    assert!(c.log.values().any(|e| e.text.contains("misslungen") && e.text.contains("Vergiftet") && e.show == Some(Place { char: B.into(), scene: "s".into(), token: "tb".into(), x: 3.5, y: 2.5 })));
    // ein Stück ist weg, und wer es benutzt hat, kennt die Wirkung
    let rest = &c.chars[A].items[&id];
    assert!(rest.qty == 1.0 && rest.powers().iter().all(|p| !p.secret));
    // mit gelungenem Rettungswurf passiert nichts
    ok(&mut c, &p1(), json!({ "type": "item.use", "char": A, "item": id }), 0.99);
    assert!(conds(&c, A).is_empty() && iid(&c, A, "Waldpilz").is_none());
    // nach fünf Runden klingt das Gift ab
    assert_eq!(power::lasting(&c.chars[B])[0].left, 5);
    ok(&mut c, &Actor::Gm, json!({ "type": "fight.start", "scene": "s" }), 0.5);
    for _ in 0..14 {
        // Rettungswürfe gegen das anhaltende Gift misslingen, es bleibt also bis zum Ende der Runden
        ok(&mut c, &Actor::Gm, json!({ "type": "combat.next" }), 0.1);
    }
    assert!(!conds(&c, B).contains(&"vergiftet".to_string()) && power::lasting(&c.chars[B]).is_empty(), "{:?}", conds(&c, B));
}

#[test]
fn angelegtes_wirkt_solange_es_angelegt_ist() {
    let mut c = table();
    let ring = "Matter Eisenring";
    let tempo = |c: &Campaign| fight::fighter(c, A, &pnp_rules_sheets).unwrap().buffs.iter().map(|b| b.w).sum::<i32>();
    ok(&mut c, &Actor::Gm, json!({ "type": "item.grant", "item": pool_item(ring), "to": A }), 0.5);
    assert_eq!(tempo(&c), -1);
    // ablegen im Bogen
    let mut bogen = Bogen::parse(&c.chars[A].sheet).unwrap();
    bogen.off.push(ring.into());
    ok(&mut c, &p1(), json!({ "type": "char.set", "id": A, "path": ["sheet"], "value": bogen.text() }), 0.5);
    assert_eq!(tempo(&c), 0);
    bogen.off.clear();
    ok(&mut c, &p1(), json!({ "type": "char.set", "id": A, "path": ["sheet"], "value": bogen.text() }), 0.5);
    assert_eq!(tempo(&c), -1);
    // weggegeben ist es vorbei
    let id = iid(&c, A, ring).unwrap();
    ok(&mut c, &Actor::Gm, json!({ "type": "item.give", "from": A, "to": B, "item": id }), 0.5);
    assert_eq!(tempo(&c), 0);
    assert!(!power::lasting(&c.chars[B]).is_empty());
}
