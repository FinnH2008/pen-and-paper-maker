//! Weitergeben, Tauschen, Anwenden bei anderen, Berechtigungen und Pool – mit feindlichen Nachrichten.
use pnp_core::state::{Combatant, Item};
use pnp_core::{Actor, Campaign, Env, Player, Scene, Token};
use pnp_rules::core_map::core_system;
use pnp_rules::creation::autobuild;
use pnp_rules::{fight, pool, Bogen, Catalog, Draft};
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

/// Zwei Heldinnen nebeneinander auf der Karte.
fn table() -> Campaign {
    let mut c = pnp_core::new_campaign("t", Some(core_system(&Catalog::builtin())));
    for (id, name) in [("p1", "Anna"), ("p2", "Ben")] {
        c.players.insert(id.into(), Player { id: id.into(), name: name.into(), ..Player::default() });
    }
    let mut s = Scene { id: "s".into(), ..Scene::new(20, 12, 'g') };
    for (t, ch, x) in [("ta", A, 2.5), ("tb", B, 3.5)] {
        s.tokens.insert(t.into(), Token { id: t.into(), char: ch.into(), x, y: 2.5, ..Token::new() });
    }
    c.scenes.clear();
    c.scenes.insert("s".into(), s);
    c.scene = "s".into();
    hero(&mut c, &p1(), A, "klingenmeister", 3);
    hero(&mut c, &p2(), B, "formelweber", 4);
    c
}

fn give(c: &mut Campaign, cid: &str, iid: &str, name: &str, qty: f64) {
    ok(c, &Actor::Gm, json!({ "type": "char.set", "id": cid, "path": ["items", iid], "value": { "name": name, "qty": qty } }));
}
fn from_pool(c: &mut Campaign, cid: &str, iid: &str, name: &str) {
    let item = pool::all(c).into_iter().find(|i| i.name == name).unwrap();
    ok(c, &Actor::Gm, json!({ "type": "set", "path": ["chars", cid, "items", iid], "value": Item { id: iid.into(), ..item } }));
}
/// Wie viele Stück dieses Namens haben alle zusammen?
fn total(c: &Campaign, name: &str) -> f64 {
    c.chars.values().flat_map(|ch| ch.items.values()).filter(|i| i.name == name).map(|i| i.qty).sum()
}
fn has(c: &Campaign, cid: &str, name: &str) -> f64 {
    c.chars[cid].items.values().filter(|i| i.name == name).map(|i| i.qty).sum()
}
fn silver(c: &Campaign, cid: &str) -> u32 {
    Bogen::parse(&c.chars[cid].sheet).unwrap().play.silver
}
fn deal(c: &Campaign) -> (String, u32) {
    let d = c.deals.values().last().expect("Angebot");
    (d.id.clone(), d.rev)
}
fn accept(c: &Campaign) -> Value {
    let (id, rev) = deal(c);
    json!({ "type": "deal.accept", "id": id, "rev": rev })
}

#[test]
fn weitergeben_braucht_zustimmung_und_verdoppelt_nichts() {
    let mut c = table();
    give(&mut c, A, "ix", "Glücksstein", 3.0);
    // das gewöhnliche Weitergeben an eine fremde Figur wird zum Angebot
    ok(&mut c, &p1(), json!({ "type": "item.give", "from": A, "to": B, "item": "ix", "qty": 2 }));
    assert_eq!((has(&c, A, "Glücksstein"), has(&c, B, "Glücksstein"), c.deals.len()), (3.0, 0.0, 1));
    let yes = accept(&c);
    no(&mut c, &p1(), yes.clone()); // selbst annehmen
    let (id, rev) = deal(&c);
    no(&mut c, &p2(), json!({ "type": "deal.accept", "id": id, "rev": rev + 1 }));
    no(&mut c, &Actor::player("p3"), json!({ "type": "deal.decline", "id": id }));
    ok(&mut c, &p2(), yes.clone());
    assert_eq!((has(&c, A, "Glücksstein"), has(&c, B, "Glücksstein"), total(&c, "Glücksstein")), (1.0, 2.0, 3.0));
    no(&mut c, &p2(), yes); // zweimal annehmen
    assert!(c.deals.is_empty());

    // dasselbe Stück doppelt versprochen: nur ein Angebot geht durch
    let offer = json!({ "type": "deal.offer", "from": A, "to": B, "items": [{ "item": "ix", "qty": 1 }] });
    ok(&mut c, &p1(), offer.clone());
    let first = accept(&c);
    ok(&mut c, &p1(), offer);
    let second = accept(&c);
    ok(&mut c, &p2(), first);
    no(&mut c, &p2(), second);
    assert_eq!(total(&c, "Glücksstein"), 3.0);
}

#[test]
fn feindliche_angebote() {
    let mut c = table();
    give(&mut c, A, "ix", "Glücksstein", 2.0);
    let offer = |items: Value, silver: Value| json!({ "type": "deal.offer", "from": A, "to": B, "items": items, "silver": silver });
    for bad in [
        offer(json!([{ "item": "ix", "qty": 3 }]), json!(0)),
        offer(json!([{ "item": "ix", "qty": -1 }]), json!(0)),
        offer(json!([{ "item": "ix", "qty": 0.5 }]), json!(0)),
        offer(json!([{ "item": "ix", "qty": 1 }, { "item": "ix", "qty": 1 }]), json!(0)),
        offer(json!([{ "item": "nix", "qty": 1 }]), json!(0)),
        offer(json!([]), json!(0)),
        offer(json!([]), json!(-5)),
        offer(json!([]), json!(1e18)),
        offer(json!([]), json!(silver(&c, A) + 1)),
    ] {
        no(&mut c, &p1(), bad);
    }
    // fremde Sachen anbieten
    no(&mut c, &p2(), offer(json!([{ "item": "ix" }]), json!(0)));
    // Gegenstand nach dem Angebot austauschen: die Annahme platzt
    ok(&mut c, &p1(), offer(json!([{ "item": "ix", "qty": 1 }]), json!(0)));
    let yes = accept(&c);
    ok(&mut c, &Actor::Gm, json!({ "type": "set", "path": ["chars", A, "items", "ix", "name"], "value": "Kiesel" }));
    no(&mut c, &p2(), yes);
    let (id, _) = deal(&c);
    ok(&mut c, &p2(), json!({ "type": "deal.decline", "id": id }));
    assert!(c.deals.is_empty());
}

#[test]
fn tauschen_gegen_silber() {
    let mut c = table();
    give(&mut c, A, "ix", "Glücksstein", 2.0);
    give(&mut c, B, "iy", "Feder", 1.0);
    let (sa, sb) = (silver(&c, A), silver(&c, B));
    ok(&mut c, &p1(), json!({ "type": "deal.offer", "from": A, "to": B, "items": [{ "item": "ix", "qty": 2 }] }));
    let (id, rev) = deal(&c);
    let counter = json!({ "type": "deal.counter", "id": id, "rev": rev, "items": [{ "item": "iy" }], "silver": 3 });
    no(&mut c, &p1(), counter.clone());
    ok(&mut c, &p2(), counter);
    let stale = json!({ "type": "deal.accept", "id": id, "rev": rev });
    no(&mut c, &p1(), stale);
    let yes = accept(&c);
    no(&mut c, &p2(), yes.clone()); // jetzt ist A am Zug
    ok(&mut c, &p1(), yes);
    assert_eq!((has(&c, B, "Glücksstein"), has(&c, A, "Feder"), has(&c, A, "Glücksstein"), has(&c, B, "Feder")), (2.0, 1.0, 0.0, 0.0));
    assert_eq!((silver(&c, A), silver(&c, B)), (sa + 3, sb - 3));
}

#[test]
fn inventarlimit_gilt_beim_annehmen() {
    let mut c = table();
    give(&mut c, A, "ix", "Amboss", 40.0);
    ok(&mut c, &p1(), json!({ "type": "deal.offer", "from": A, "to": B, "items": [{ "item": "ix", "qty": 40 }] }));
    let yes = accept(&c);
    let why = no(&mut c, &p2(), yes.clone());
    assert!(why.contains("Kein Platz") || why.contains("Zu schwer"), "{why}");
    ok(&mut c, &Actor::Gm, yes);
    assert_eq!(total(&c, "Amboss"), 40.0);
}

fn combat(c: &mut Campaign, actions: u8) {
    c.combat.on = true;
    c.combat.round = 1;
    for (id, ch) in [("ea", A), ("eb", B)] {
        c.combat.list.insert(id.into(), Combatant { id: id.into(), char: ch.into(), actions, ..Combatant::default() });
    }
    c.combat.turn = "ea".into();
}
fn actions(c: &Campaign) -> u8 {
    c.combat.list["ea"].actions
}
fn knock_out(c: &mut Campaign, cid: &str) {
    let mut b = Bogen::parse(&c.chars[cid].sheet).unwrap();
    b.play.hp = 0;
    b.play.conditions.insert("bewusstlos".into(), 1);
    c.chars.get_mut(cid).unwrap().sheet = b.text();
    c.chars.get_mut(cid).unwrap().values.get_mut("lp").unwrap()["cur"] = 0.into();
}

#[test]
fn trank_einfloessen_und_kampfregeln() {
    let mut c = table();
    from_pool(&mut c, A, "it", "Heiltrank");
    ok(&mut c, &Actor::Gm, json!({ "type": "set", "path": ["chars", A, "items", "it", "qty"], "value": 3 }));
    give(&mut c, A, "ix", "Glücksstein", 1.0);
    knock_out(&mut c, B);
    let pour = json!({ "type": "item.use", "char": A, "item": "it", "on": B });
    // Bewusstlose tun selbst nichts
    from_pool(&mut c, B, "ib", "Heiltrank");
    no(&mut c, &p2(), json!({ "type": "item.use", "char": B, "item": "ib" }));
    // nicht mit Dingen, die nicht wirken, und nicht aus der Ferne
    no(&mut c, &p1(), json!({ "type": "item.use", "char": A, "item": "ix", "on": B }));
    c.scenes.get_mut("s").unwrap().tokens.get_mut("tb").unwrap().x = 12.5;
    no(&mut c, &p1(), pour.clone());
    c.scenes.get_mut("s").unwrap().tokens.get_mut("tb").unwrap().x = 3.5;

    combat(&mut c, 2);
    c.combat.turn = "eb".into();
    no(&mut c, &p1(), pour.clone()); // nicht am Zug
    c.combat.turn = "ea".into();
    ok(&mut c, &p1(), pour.clone());
    assert!(c.chars[B].values["lp"]["cur"].as_f64().unwrap() > 0.0);
    assert!(!Bogen::parse(&c.chars[B].sheet).unwrap().play.conditions.contains_key("bewusstlos"));
    assert_eq!((has(&c, A, "Heiltrank"), actions(&c)), (2.0, 1));
    // selbst trinken kostet auch
    ok(&mut c, &p1(), json!({ "type": "item.use", "char": A, "item": "it" }));
    assert_eq!((has(&c, A, "Heiltrank"), actions(&c)), (1.0, 0));
    no(&mut c, &p1(), pour);
    no(&mut c, &p1(), json!({ "type": "item.give", "from": A, "to": B, "item": "ix" }));
}

#[test]
fn angebot_im_kampf_kostet_eine_aktion_und_ablehnen_gibt_sie_zurueck() {
    let mut c = table();
    give(&mut c, A, "ix", "Glücksstein", 1.0);
    combat(&mut c, 1);
    ok(&mut c, &p1(), json!({ "type": "deal.offer", "from": A, "to": B, "items": [{ "item": "ix" }] }));
    assert_eq!(actions(&c), 0);
    let (id, _) = deal(&c);
    ok(&mut c, &p2(), json!({ "type": "deal.decline", "id": id }));
    assert_eq!(actions(&c), 1);
}

#[test]
fn nur_berechtigte_benutzen_besitzen_darf_jeder() {
    let mut c = table();
    // Frostbeil: nur Kampfklassen ab Stufe 3 – die Formelweberin darf es tragen, nicht führen
    from_pool(&mut c, B, "ib", "Frostbeil");
    from_pool(&mut c, B, "ir", "Schriftrolle: Feuerstoß");
    from_pool(&mut c, A, "is", "Schriftrolle: Feuerstoß");
    let why = no(&mut c, &p1(), json!({ "type": "item.use", "char": A, "item": "is" }));
    assert!(why.contains("nur für"), "{why}");
    let attack = |c: &Campaign, cid: &str| c.chars[cid].items.values().any(|i| i.cat == "skill" && i.name.contains("Frostbeil"));
    // weitergeben löst die Neuberechnung aus; ohne Berechtigung kein Angriff
    ok(&mut c, &p2(), json!({ "type": "deal.offer", "from": B, "to": A, "items": [{ "item": "ib" }] }));
    let yes = accept(&c);
    ok(&mut c, &p1(), yes);
    assert_eq!(has(&c, A, "Frostbeil"), 1.0);
    assert!(!attack(&c, A), "erst ab Stufe 3");

    // Ausnahmen setzt nur die Spielleitung, die Bedingung ändert niemand sonst
    let allow = json!({ "type": "char.set", "id": A, "path": ["darf"], "value": ["Frostbeil"] });
    no(&mut c, &p1(), allow);
    let iid = c.chars[A].items.values().find(|i| i.name == "Frostbeil").unwrap().id.clone();
    no(&mut c, &p1(), json!({ "type": "char.set", "id": A, "path": ["items", iid, "props"], "value": { "kind": "waffe" } }));
    ok(&mut c, &Actor::Gm, json!({ "type": "set", "path": ["chars", A, "darf"], "value": ["Frostbeil"] }));
    give(&mut c, A, "iz", "Feder", 1.0);
    ok(&mut c, &p1(), json!({ "type": "deal.offer", "from": A, "to": B, "items": [{ "item": "iz" }] }));
    let yes = accept(&c);
    ok(&mut c, &p2(), yes);
    assert!(attack(&c, A), "mit Ausnahme führt sie das Beil");

    // Regel „nur Hinweis“
    let read = json!({ "type": "item.use", "char": B, "item": "ir" });
    ok(&mut c, &p2(), read);
    ok(&mut c, &Actor::Gm, json!({ "type": "set", "path": ["settings", "itemRules"], "value": "hinweis" }));
    let iid = "is";
    ok(&mut c, &p1(), json!({ "type": "item.use", "char": A, "item": iid }));
    assert_eq!(total(&c, "Schriftrolle: Feuerstoß"), 0.0);
}

#[test]
fn pool_und_gewuerfelte_beute() {
    let cat = Catalog::builtin();
    let all = pool::entries();
    assert!((75..=100).contains(&all.len()), "{}", all.len());
    for e in all {
        assert_eq!(all.iter().filter(|o| o.name == e.name || o.id == e.id).count(), 1, "{}", e.name);
        assert!(pool::GROUPS.contains(&e.group.as_str()), "{}", e.group);
        assert!(e.roll.is_empty() || pnp_core::dice::check(&e.roll).is_none(), "{}", e.name);
        if let Some(n) = &e.need {
            assert!(n.classes.iter().all(|c| cat.classes.contains_key(c)), "{}", e.name);
            assert!(n.attr.is_empty() || ["kra", "ges", "zae", "ver", "gsp", "aus"].contains(&n.attr.as_str()));
        }
    }
    let mut c = table();
    let roll = json!({ "type": "pool.loot", "scene": "s", "x": 5.5, "y": 5.5, "count": 4, "max": "ungewoehnlich" });
    no(&mut c, &p1(), roll.clone());
    ok(&mut c, &Actor::Gm, roll);
    let bag = c.scenes["s"].tokens.values().find(|t| t.loot.is_some()).unwrap();
    let items = &bag.loot.as_ref().unwrap().items;
    assert_eq!(items.len(), 4);
    assert!(items.values().all(|i| matches!(i.props.as_ref().unwrap().rarity.as_str(), "gewoehnlich" | "ungewoehnlich")));
    let (n, id) = (c.chars[A].items.values().map(|i| i.qty).sum::<f64>(), bag.id.clone());
    ok(&mut c, &Actor::Gm, json!({ "type": "pool.loot", "char": A, "count": 2 }));
    assert_eq!(c.chars[A].items.values().map(|i| i.qty).sum::<f64>(), n + 2.0);
    ok(&mut c, &Actor::Gm, json!({ "type": "pool.loot", "scene": "s", "token": id, "count": 1 }));
    assert_eq!(c.scenes["s"].tokens[&id].loot.as_ref().unwrap().items.len(), 5);
}
