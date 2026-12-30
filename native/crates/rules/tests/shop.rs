//! Händler: aufstellen, kaufen, verkaufen, feilschen – auch mit feindlichen Nachrichten.
use pnp_core::shop::{self, CLOSED, OPEN};
use pnp_core::{view_for, Actor, Campaign, Env, Player, Scene, Token};
use pnp_rules::core_map::core_system;
use pnp_rules::creation::autobuild;
use pnp_rules::shop::{base_price, buy_price, merchants_for, sell_price};
use pnp_rules::{fight, Bogen, Catalog, Draft};
use serde_json::{json, Value};

const A: &str = "ca";
const B: &str = "cb";

fn p1() -> Actor {
    Actor::player("p1")
}
fn p2() -> Actor {
    Actor::player("p2")
}
fn send(c: &mut Campaign, who: &Actor, a: Value) -> Result<(), String> {
    fight::apply(c, &a, who, &mut Env::new(), &|_, _| None).map(|_| ())
}
fn ok(c: &mut Campaign, who: &Actor, a: Value) {
    send(c, who, a.clone()).unwrap_or_else(|e| panic!("{e}: {a}"));
}
fn no(c: &mut Campaign, who: &Actor, a: Value) -> String {
    let before = c.clone();
    let e = send(c, who, a.clone()).expect_err(&format!("sollte scheitern: {a}"));
    assert_eq!(*c, before, "abgelehnt, aber geändert: {a}");
    e
}
fn hero(c: &mut Campaign, who: &Actor, id: &str, class: &str, seed: u64) {
    let cat = Catalog::builtin();
    let mut build = autobuild(Draft { level: 1, class: class.into(), ..Draft::default() }, &cat, seed);
    pnp_rules::guard::book_only(&mut build, &cat);
    let sheet = Bogen { build, ..Bogen::default() }.text();
    ok(c, who, json!({ "type": "char.create", "char": { "id": id, "name": id, "sheet": sheet } }));
}
/// Heldin A steht neben der freien Stelle (5,2), Held B weit weg.
fn table(art: &str) -> (Campaign, String) {
    let mut c = pnp_core::new_campaign("t", Some(core_system(&Catalog::builtin())));
    for (id, name) in [("p1", "Anna"), ("p2", "Ben")] {
        c.players.insert(id.into(), Player { id: id.into(), name: name.into(), ..Player::default() });
    }
    let mut s = Scene { id: "s".into(), ..Scene::new(20, 12, 'g') };
    for (t, ch, x) in [("ta", A, 4.5), ("tb", B, 15.5)] {
        s.tokens.insert(t.into(), Token { id: t.into(), char: ch.into(), x, y: 2.5, ..Token::new() });
    }
    c.scenes.clear();
    c.scenes.insert("s".into(), s);
    c.scene = "s".into();
    hero(&mut c, &p1(), A, "klingenmeister", 3);
    hero(&mut c, &p2(), B, "formelweber", 4);
    ok(&mut c, &Actor::Gm, json!({ "type": "shop.add", "scene": "s", "x": 5.5, "y": 2.5, "art": art }));
    let id = shop::list(&c).keys().next().unwrap().clone();
    (c, id)
}
fn silver(c: &Campaign, cid: &str) -> u32 {
    Bogen::parse(&c.chars[cid].sheet).unwrap().play.silver
}
fn stock_of(c: &Campaign, id: &str, name: &str) -> f64 {
    shop::get(c, id).unwrap().stock.values().filter(|i| i.name == name).map(|i| i.qty).sum()
}
fn has(c: &Campaign, cid: &str, name: &str) -> f64 {
    c.chars[cid].items.values().filter(|i| i.name == name).map(|i| i.qty).sum()
}
/// ein bezahlbarer Eintrag: (Kennung, Name, Preis)
fn cheap(c: &Campaign, id: &str) -> (String, String, u32) {
    let s = shop::get(c, id).unwrap();
    s.stock.iter().map(|(k, i)| (k.clone(), i.name.clone(), buy_price(&s, k, i, 0))).min_by_key(|x| x.2).unwrap()
}

#[test]
fn haendler_wird_aufgestellt() {
    for k in pnp_rules::shop::KINDS.iter().map(|k| k.id) {
        let (c, id) = table(k);
        let s = shop::get(&c, &id).unwrap();
        assert!(s.stock.len() >= 3 && s.cash > 0, "{k}: {}", s.stock.len());
        let m = &c.chars[&id];
        assert!(m.kind == "npc" && m.shared && m.ai.as_ref().is_some_and(|a| a.on && !a.persona.is_empty() && !a.voice.is_empty()));
        assert!(c.scenes["s"].tokens.values().any(|t| t.char == id));
        assert!(pnp_rules::shop::knows(&c, &id, "x").contains("Silber"));
    }
}

#[test]
fn kaufen_und_verkaufen_ohne_verdoppeln() {
    let (mut c, id) = table("kraemer");
    let (iid, name, price) = cheap(&c, &id);
    let (before, cash, have, had) = (silver(&c, A), shop::get(&c, &id).unwrap().cash, stock_of(&c, &id, &name), has(&c, A, &name));
    ok(&mut c, &p1(), json!({ "type": "shop.buy", "shop": id, "char": A, "item": iid, "qty": 1, "price": price }));
    assert_eq!(silver(&c, A), before - price);
    assert_eq!(shop::get(&c, &id).unwrap().cash, cash + price);
    assert_eq!((stock_of(&c, &id, &name), has(&c, A, &name)), (have - 1.0, had + 1.0));
    // zurück verkaufen bringt höchstens den Kaufpreis
    let mine = c.chars[A].items.values().find(|i| i.name == name).unwrap().clone();
    let pay = sell_price(&shop::get(&c, &id).unwrap(), &mine, 0);
    assert!(pay <= price && pay >= 1);
    ok(&mut c, &p1(), json!({ "type": "shop.sell", "shop": id, "char": A, "item": mine.id, "qty": 1, "price": pay }));
    assert_eq!(silver(&c, A), before - price + pay);
    assert_eq!(shop::get(&c, &id).unwrap().cash, cash + price - pay);
    assert_eq!((stock_of(&c, &id, &name), has(&c, A, &name)), (have, had));
}

#[test]
fn feindliche_nachrichten() {
    let (mut c, id) = table("kraemer");
    let (iid, _, price) = cheap(&c, &id);
    let buy = |who: &str, qty: Value| json!({ "type": "shop.buy", "shop": id, "char": who, "item": iid, "qty": qty });
    no(&mut c, &p2(), buy(A, json!(1))); // fremde Figur
    no(&mut c, &p2(), buy(B, json!(1))); // zu weit weg
    for q in [json!(0), json!(-1), json!(1.5), json!(1000), json!("2"), json!(500)] {
        no(&mut c, &p1(), buy(A, q));
    }
    no(&mut c, &p1(), json!({ "type": "shop.buy", "shop": id, "char": A, "item": iid, "price": price + 1 }));
    no(&mut c, &p1(), json!({ "type": "shop.buy", "shop": "nix", "char": A, "item": iid }));
    no(&mut c, &Actor::player("fremd"), buy(A, json!(1)));
    for a in ["shop.add", "shop.set", "shop.stock", "shop.restock", "shop.reset", "shop.del"] {
        no(&mut c, &p1(), json!({ "type": a, "shop": id, "art": "schmied", "scene": "s", "cash": 1, "item": iid, "qty": 99, "pool": "heiltrank" }));
    }
    // Angriffe verkauft niemand
    let skill = c.chars[A].items.values().find(|i| i.cat == "skill").unwrap().id.clone();
    no(&mut c, &p1(), json!({ "type": "shop.sell", "shop": id, "char": A, "item": skill }));
    // Silber reicht nicht
    ok(&mut c, &Actor::Gm, json!({ "type": "shop.stock", "shop": id, "item": iid, "price": 100000 }));
    assert!(no(&mut c, &p1(), buy(A, json!(1))).contains("Silber"));
    // Kasse reicht nicht
    ok(&mut c, &Actor::Gm, json!({ "type": "shop.set", "shop": id, "cash": 0 }));
    let thing = c.chars[A].items.values().find(|i| i.cat != "skill").unwrap().id.clone();
    assert!(no(&mut c, &p1(), json!({ "type": "shop.sell", "shop": id, "char": A, "item": thing })).contains("Kasse"));
    ok(&mut c, &Actor::Gm, json!({ "type": "shop.set", "shop": id, "mode": CLOSED }));
    no(&mut c, &p1(), buy(A, json!(1)));
}

#[test]
fn inventarlimit_zaehlt() {
    let (mut c, id) = table("schmied");
    ok(&mut c, &Actor::Gm, json!({ "type": "shop.stock", "shop": id, "pool": "pool-schuppenpanzer" }));
    let iid = shop::get(&c, &id).unwrap().stock.iter().find(|(_, i)| i.name.contains("Schuppen")).unwrap().0.clone();
    ok(&mut c, &Actor::Gm, json!({ "type": "shop.stock", "shop": id, "item": iid, "qty": 99, "price": 1 }));
    ok(&mut c, &Actor::Gm, json!({ "type": "shop.set", "shop": id, "cash": 1 }));
    let e = (0..99).find_map(|_| send(&mut c, &p1(), json!({ "type": "shop.buy", "shop": id, "char": A, "item": iid })).err()).expect("Grenze");
    assert!(e.contains("Platz") || e.contains("schwer") || e.contains("Silber") || e.contains("Inventar"), "{e}");
}

#[test]
fn sicht_und_oeffnen() {
    let (mut c, id) = table("alchemie");
    let near = view_for(&c, "p1");
    let s = shop::get(&near, &id).unwrap();
    assert!(!s.stock.is_empty() && s.buyers == [A]);
    let far = view_for(&c, "p2");
    let s = shop::get(&far, &id).unwrap();
    assert!(s.stock.is_empty() && s.buyers.is_empty() && s.cash == 0);
    ok(&mut c, &Actor::Gm, json!({ "type": "shop.set", "shop": id, "mode": OPEN }));
    assert_eq!(shop::get(&view_for(&c, "p2"), &id).unwrap().buyers, [B]);
    let (iid, _, _) = cheap(&c, &id);
    ok(&mut c, &p2(), json!({ "type": "shop.buy", "shop": id, "char": B, "item": iid }));
}

#[test]
fn feilschen_als_probe() {
    let mut seen = std::collections::HashSet::new();
    for _ in 0..60 {
        let (mut c, id) = table("kraemer");
        ok(&mut c, &p1(), json!({ "type": "shop.haggle", "shop": id, "char": A }));
        let s = shop::get(&c, &id).unwrap();
        let p = shop::discount(&c, &s, A);
        assert!([-10, 0, 10, 20].contains(&p));
        seen.insert(p);
        assert!(pnp_core::proben::list(&c).iter().any(|x| x.tag == "handel" && x.results.contains_key(A)));
        no(&mut c, &p1(), json!({ "type": "shop.haggle", "shop": id, "char": A }));
        assert_eq!(shop::discount(&view_for(&c, "p1"), &shop::get(&view_for(&c, "p1"), &id).unwrap(), A), p);
        // kein Kreislauf aus Kaufen und Verkaufen bringt Gewinn
        for (k, i) in &s.stock {
            assert!(sell_price(&s, i, p) <= buy_price(&s, k, i, p), "{}", i.name);
            assert!(base_price(i) >= 1);
        }
        ok(&mut c, &Actor::Gm, json!({ "type": "shop.reset", "shop": id }));
        ok(&mut c, &p1(), json!({ "type": "shop.haggle", "shop": id, "char": A }));
    }
    assert!(seen.len() > 1, "{seen:?}");
}

#[test]
fn acht_von_zehn_doerfern() {
    let with = (0..2000).filter(|&s| !merchants_for("village", s).is_empty()).count();
    assert!((1500..=1700).contains(&with), "{with}");
    assert!(merchants_for("city", 1).len() <= 3 && merchants_for("dungeon", 1).is_empty());
    assert!((0..100).any(|s| merchants_for("city", s).len() >= 2));
}

#[test]
fn haendler_halten_sich_aus_dem_kampf_heraus() {
    let (mut c, id) = table("kraemer");
    assert_eq!(c.chars[&id].values["lp"]["cur"], 16);
    ok(&mut c, &Actor::Gm, json!({ "type": "fight.start", "scene": "s" }));
    assert!(c.combat.on && !c.combat.list.values().any(|e| e.char == id));
}
