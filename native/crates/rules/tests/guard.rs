//! Was Mitspieler an ihren Figuren ändern dürfen – mit feindlichen Nachrichten.
use pnp_core::{apply_json, Actor, Campaign, Env, Player};
use pnp_rules::core_map::core_system;
use pnp_rules::creation::autobuild;
use pnp_rules::{fight, Attr, Bogen, Catalog, Draft, LevelChoice, Sheet};
use serde_json::{json, Value};

const ID: &str = "cheld";

fn table() -> Campaign {
    let mut c = pnp_core::new_campaign("t", Some(core_system(&Catalog::builtin())));
    c.players.insert("p1".into(), Player { id: "p1".into(), name: "A".into(), ..Player::default() });
    c
}

fn send(c: &mut Campaign, who: &Actor, a: Value) -> Result<(), String> {
    fight::apply(c, &a, who, &mut Env::new(), &|_, _| None).map(|_| ())
}

fn player(c: &mut Campaign, a: Value) -> Result<(), String> {
    send(c, &Actor::player("p1"), a)
}

fn hero(class: &str, level: u8) -> Bogen {
    let cat = Catalog::builtin();
    rolled(&cat, class, level, 7)
}

/// Wie „Alles würfeln“ in der Erstellung eines Spielers.
fn rolled(cat: &Catalog, class: &str, level: u8, seed: u64) -> Bogen {
    let mut build = autobuild(Draft { level, class: class.into(), ..Draft::default() }, cat, seed);
    pnp_rules::guard::book_only(&mut build, cat);
    Bogen { build, ..Bogen::default() }
}

fn create(b: &Bogen) -> Value {
    json!({ "type": "char.create", "char": { "id": ID, "name": "Held", "sheet": b.text() } })
}

fn sheet(c: &Campaign) -> Bogen {
    Bogen::parse(&c.chars[ID].sheet).unwrap()
}

fn set(path: Value, value: Value) -> Value {
    json!({ "type": "char.set", "id": ID, "path": path, "value": value })
}

fn set_sheet(b: &Bogen) -> Value {
    set(json!(["sheet"]), b.text().into())
}

fn lp(c: &Campaign) -> f64 {
    c.chars[ID].values["lp"]["cur"].as_f64().unwrap()
}

/// Die Spielleitung erlaubt eine weitere Figur.
fn more(c: &mut Campaign) {
    send(c, &Actor::Gm, json!({ "type": "set", "path": ["players", "p1", "weitereFigur"], "value": true })).unwrap();
}

fn joined() -> Campaign {
    let mut c = table();
    player(&mut c, create(&hero("klingenmeister", 1))).unwrap();
    c
}

#[test]
fn neue_figur_wird_vom_gastgeber_ausgerechnet() {
    let mut c = table();
    let mut b = hero("klingenmeister", 1);
    b.play.silver = 99_999;
    b.play.hp = 999;
    b.play.hero_points = 9;
    let mut a = create(&b);
    a["char"]["values"] = json!({ "kra": 12, "lp": { "cur": 500, "max": 500 } });
    a["char"]["items"] = json!({ "i1": { "name": "Vollrüstung", "qty": 2 } });
    player(&mut c, a).unwrap();
    let s = sheet(&c);
    let cat = s.catalog();
    let want = s.effective(None, &[], &cat);
    assert_eq!(s.play.silver, pnp_rules::character::START_SILVER);
    assert_eq!((s.play.hero_points, s.play.hp), (1, want.stats.hp_max));
    assert_eq!(c.chars[ID].values["kra"].as_f64(), Some(f64::from(want.stats.attrs[0])));
    assert_eq!(lp(&c), f64::from(want.stats.hp_max));
    assert!(c.chars[ID].items.values().all(|i| i.name != "Vollrüstung"));
    assert!(!c.chars[ID].extra.contains_key("pruefen"));
}

#[test]
fn neue_figur_gegen_die_regeln() {
    let mut c = table();
    // zu hohe Stufe
    assert!(player(&mut c, create(&hero("klingenmeister", 5))).is_err());
    // zusätzliches Talent ohne Platz
    let mut b = hero("klingenmeister", 1);
    let extra = b.build.choices[&1].class_feat.clone();
    b.build.choices.get_mut(&1).unwrap().general_feat = extra;
    assert!(player(&mut c, create(&b)).is_err());
    // Wahl für eine spätere Stufe
    let mut b = hero("klingenmeister", 1);
    b.build.choices.insert(3, LevelChoice { general_feat: Some("x".into()), ..LevelChoice::default() });
    assert!(player(&mut c, create(&b)).is_err());
    // zu teure Ausrüstung
    let mut b = hero("klingenmeister", 1);
    b.build.equipment.extend(["vollruestung".to_string(), "grossaxt".into(), "vollruestung".into()]);
    assert!(player(&mut c, create(&b)).is_err());
    // nackte Figur darf keine Werte mitbringen
    let bare = json!({ "type": "char.create", "char": { "name": "X", "values": { "kra": 9 } } });
    assert!(player(&mut c, bare).is_err());
    assert!(c.chars.is_empty());
    assert!(player(&mut c, json!({ "type": "char.create", "char": { "name": "X" } })).is_ok());
    more(&mut c);
    // die Spielleitung darf höhere Stufen erlauben
    send(&mut c, &Actor::Gm, json!({ "type": "set", "path": ["settings", "startLevel"], "value": 5 })).unwrap();
    player(&mut c, create(&hero("klingenmeister", 5))).unwrap();
}

#[test]
fn eigene_inhalte_warten_auf_genehmigung() {
    let mut c = table();
    let fixed = Draft { level: 1, class: "klingenmeister".into(), attr_fix: vec![5; 6], ..Draft::default() };
    let b = Bogen { build: autobuild(fixed, &Catalog::builtin(), 7), ..Bogen::default() };
    player(&mut c, create(&b)).unwrap();
    assert_eq!(c.chars[ID].extra.get("pruefen"), Some(&Value::Bool(true)));
    let place = json!({ "type": "token.place", "char": ID });
    assert!(player(&mut c, place.clone()).is_err());
    // selbst freigeben geht nicht
    assert!(player(&mut c, set(json!(["pruefen"]), false.into())).is_err());
    send(&mut c, &Actor::Gm, json!({ "type": "set", "path": ["chars", ID, "pruefen"], "value": false })).unwrap();
    assert_eq!(c.chars[ID].extra.get("pruefen"), Some(&Value::Bool(false)));
    // übertriebene eigene Klasse wird gar nicht angenommen
    let mut c = table();
    let mut b = hero("klingenmeister", 1);
    let mut k = pnp_rules::catalog::class_template("Gott");
    k.hp = 500;
    b.own.classes.push(k);
    assert!(player(&mut c, create(&b)).is_err());
}

#[test]
fn aufsteigen_nur_mit_freigabe() {
    let mut c = joined();
    let cat = Catalog::builtin();
    let up = |c: &Campaign| {
        let b = sheet(c);
        let mut d = b.build.clone();
        d.level += 1;
        let next = autobuild(d, &cat, 3);
        let mut s = Sheet { build: b.build.clone(), play: b.play.clone(), ..Sheet::default() };
        s.stats = pnp_rules::character::derive(&s.build, &cat, &s.play);
        let before = s.stats.hp_max;
        s.level_up(next.choices[&next.level].clone(), &cat).unwrap();
        let mut out = b.clone();
        out.build = s.build;
        out.play.hp += s.stats.hp_max - before;
        out
    };
    let two = up(&c);
    assert!(player(&mut c, set_sheet(&two)).unwrap_err().contains("freigibt"));
    send(&mut c, &Actor::Gm, json!({ "type": "set", "path": ["chars", ID, "frei"], "value": 2 })).unwrap();
    // Freigabe und Spielregeln sehen auch die Mitspieler
    let seen = pnp_core::view_for(&c, "p1");
    assert_eq!(pnp_rules::guard::released_level(&seen.chars[ID]), 2);
    let hp = lp(&c);
    player(&mut c, set_sheet(&two)).unwrap();
    assert_eq!(sheet(&c).build.level, 2);
    assert_eq!(c.chars[ID].values["stufe"].as_f64(), Some(2.0));
    assert!(lp(&c) > hp);
    // die Freigabe gilt nur einmal
    let three = up(&c);
    assert!(player(&mut c, set_sheet(&three)).is_err());
    assert_eq!(sheet(&c).build.level, 2);
}

#[test]
fn bogen_laesst_sich_nicht_schoenschreiben() {
    let mut c = joined();
    let base = sheet(&c);
    let rejected = |c: &mut Campaign, f: &dyn Fn(&mut Bogen)| {
        let mut b = sheet(c);
        f(&mut b);
        assert!(player(c, set_sheet(&b)).is_err());
    };
    rejected(&mut c, &|b| b.build.attr_fix = vec![10; 6]);
    rejected(&mut c, &|b| b.build.choices.get_mut(&1).unwrap().class_feat = None);
    rejected(&mut c, &|b| b.build.choices.get_mut(&1).unwrap().boosts = Attr::ALL[..4].to_vec());
    rejected(&mut c, &|b| b.build.class = "zorntraeger".into());
    rejected(&mut c, &|b| b.build.spells.push(pnp_rules::random_spec(&Catalog::builtin(), 1, 1, Some("arkan"))));
    assert_eq!(sheet(&c), base);
    // Zählwerte werden auf den alten Stand gedeckelt, eigene Inhalte und Extratalente ignoriert
    let mut b = sheet(&c);
    b.play.silver = 10_000;
    b.play.hp += 100;
    b.play.temp_hp = 50;
    b.play.hero_points = 3;
    b.play.granted_feats.push(pnp_rules::Feat { name: "Allmacht".into(), ..Default::default() });
    b.own.classes.push(pnp_rules::catalog::class_template("Gott"));
    b.play.notes = "Spur zum Müller".into();
    player(&mut c, set_sheet(&b)).unwrap();
    let after = sheet(&c);
    assert_eq!((after.play.silver, after.play.hp, after.play.temp_hp, after.play.hero_points), (base.play.silver, base.play.hp, 0, 1));
    assert!(after.play.granted_feats.is_empty() && after.own.classes.is_empty());
    assert_eq!(after.play.notes, "Spur zum Müller");
    // ausgeben ist erlaubt
    let mut b = after.clone();
    b.play.silver -= 10;
    b.play.hp -= 3;
    b.play.slots_used[1] = 1;
    player(&mut c, set_sheet(&b)).unwrap();
    assert_eq!(sheet(&c).play.silver, base.play.silver - 10);
    assert_eq!(lp(&c), f64::from(base.play.hp - 3));
    let mut b = sheet(&c);
    b.play.slots_used[1] = 0;
    b.play.hp += 3;
    player(&mut c, set_sheet(&b)).unwrap();
    assert_eq!((sheet(&c).play.slots_used[1], lp(&c)), (1, f64::from(base.play.hp - 3)));
    // Anträge kann man nicht selbst entscheiden
    let mut b = sheet(&c);
    let mut p = pnp_rules::Proposal::new("v1", "p1", ID, 1, pnp_rules::Content::Feat(Default::default()), "");
    p.status = pnp_rules::Status::Genehmigt;
    b.requests.push(p);
    assert!(player(&mut c, set_sheet(&b)).is_err());
    assert!(player(&mut c, set(json!(["grants"]), "[]".into())).is_err());
    assert!(player(&mut c, set(json!(["frei"]), 20.into())).is_err());
}

#[test]
fn gegenstaende_und_werte_nur_verbrauchen() {
    let mut c = joined();
    let (iid, qty) = c.chars[ID].items.values().find(|i| i.cat == "item").map(|i| (i.id.clone(), i.qty)).unwrap();
    let new = set(json!(["items", "neu"]), json!({ "name": "Silberbarren", "qty": 99, "cat": "item" }));
    assert!(player(&mut c, new).is_err());
    assert!(player(&mut c, set(json!(["items", iid, "qty"]), (qty + 1.0).into())).is_err());
    assert!(player(&mut c, set(json!(["items", iid, "name"]), "Vollrüstung".into())).is_err());
    assert!(player(&mut c, set(json!(["items", iid, "roll"]), "99d20".into())).is_err());
    assert!(player(&mut c, set(json!(["items"]), json!({ "x": { "name": "Gold", "qty": 1 } }))).is_err());
    assert!(player(&mut c, set(json!(["values", "kra"]), 9.into())).is_err());
    assert!(player(&mut c, set(json!(["values"]), json!({ "kra": 9 }))).is_err());
    assert!(player(&mut c, set(json!(["values", "lp", "max"]), 500.into())).is_err());
    let hp = lp(&c);
    player(&mut c, set(json!(["values", "lp", "cur"]), (hp - 4.0).into())).unwrap();
    assert!(player(&mut c, set(json!(["values", "lp", "cur"]), hp.into())).is_err());
    // ablegen und wegwerfen bleibt erlaubt, der Schaden auch
    player(&mut c, set(json!(["items", iid, "qty"]), (qty - 1.0).into())).unwrap();
    player(&mut c, json!({ "type": "char.del", "id": ID, "path": ["items", iid] })).unwrap();
    assert!(!c.chars[ID].items.contains_key(&iid));
    assert_eq!(lp(&c), hp - 4.0);
    // die Spielregel hebt die Sperre auf
    send(&mut c, &Actor::Gm, json!({ "type": "set", "path": ["settings", "freeSheets"], "value": true })).unwrap();
    player(&mut c, set(json!(["values", "kra"]), 9.into())).unwrap();
    // der reine Kern ohne Regeln bleibt unverändert
    apply_json(&mut c, &set(json!(["items", "neu"]), json!({ "name": "Seil", "qty": 1 })), &Actor::player("p1"), &mut Env::new()).unwrap();
}

#[test]
fn zauber_aus_dem_buch_in_grenzen() {
    let cat = Catalog::builtin();
    let mut c = table();
    let mut b = hero("formelweber", 1);
    b.build.spells.clear();
    player(&mut c, create(&b)).unwrap();
    let book: Vec<_> = cat.spells.values().filter(|s| s.tradition == "arkan" && pnp_rules::forge(s, &cat).rank <= 1).cloned().collect();
    let mut b = sheet(&c);
    b.build.spells.push(book[0].clone());
    player(&mut c, set_sheet(&b)).unwrap();
    let mut b = sheet(&c);
    b.build.spells.extend(std::iter::repeat_n(book[0].clone(), 9));
    assert!(player(&mut c, set_sheet(&b)).is_err());
}

#[test]
fn gewuerfelte_helden_brauchen_keine_genehmigung() {
    let cat = Catalog::builtin();
    let mut waiting = Vec::new();
    for class in cat.classes.keys() {
        for seed in 0..20 {
            let b = rolled(&cat, class, 1, seed);
            let mut c = table();
            player(&mut c, create(&b)).unwrap_or_else(|e| panic!("{class}/{seed}: {e}"));
            if c.chars[ID].extra.contains_key("pruefen") {
                waiting.push(class.clone());
            }
        }
    }
    assert!(waiting.is_empty(), "{waiting:?}");
}

#[test]
fn startausruestung_passt_ins_gepaeck() {
    let cat = Catalog::builtin();
    for mode in ["slots", "weight"] {
        for class in cat.classes.keys() {
            for seed in 0..10 {
                let mut c = table();
                send(&mut c, &Actor::Gm, json!({ "type": "set", "path": ["settings", "inventory"], "value": mode })).unwrap();
                player(&mut c, create(&rolled(&cat, class, 1, seed))).unwrap_or_else(|e| panic!("{mode} {class}/{seed}: {e}"));
            }
        }
    }
}

#[test]
fn ueberladen_bremst() {
    let mut c = joined();
    send(&mut c, &Actor::Gm, json!({ "type": "set", "path": ["chars", ID, "items", "klotz"], "value": { "name": "Klotz", "qty": 40 } })).unwrap();
    assert!(pnp_core::carry::overloaded(&c, ID));
}

#[test]
fn nur_eine_heldenfigur() {
    let mut c = joined();
    let second = json!({ "type": "char.create", "char": { "id": "czwei", "name": "Zweit" } });
    assert!(player(&mut c, second.clone()).unwrap_err().contains("schon eine Heldenfigur"));
    // abgeben und neu anlegen hilft nicht, zurückholen geht
    let release = json!({ "type": "char.release", "id": ID });
    player(&mut c, release.clone()).unwrap();
    assert!(player(&mut c, second.clone()).is_err());
    send(&mut c, &Actor::Gm, json!({ "type": "char.create", "char": { "id": "cfrei", "name": "Frei", "kind": "pc" } })).unwrap();
    let claim = json!({ "type": "char.claim", "id": "cfrei" });
    assert!(player(&mut c, claim.clone()).is_err());
    player(&mut c, json!({ "type": "char.claim", "id": ID })).unwrap();
    // die Freigabe gilt genau einmal und ist für die Person sichtbar
    more(&mut c);
    assert!(pnp_rules::guard::may_add_hero(&pnp_core::view_for(&c, "p1"), "p1"));
    player(&mut c, claim).unwrap();
    assert!(player(&mut c, second).is_err());
}

fn carry_item(c: &mut Campaign, id: &str, name: &str, qty: u32) {
    send(c, &Actor::Gm, json!({ "type": "char.set", "id": ID, "path": ["items", id], "value": { "name": name, "qty": qty } })).unwrap();
}

fn use_item(c: &mut Campaign, id: &str) -> Result<(), String> {
    player(c, json!({ "type": "item.use", "char": ID, "item": id }))
}

#[test]
fn traenke_wirken_von_selbst() {
    let mut c = joined();
    carry_item(&mut c, "heil", "Großer Heiltrank", 2);
    carry_item(&mut c, "gift", "Gegengift", 1);
    let full = lp(&c);
    player(&mut c, set(json!(["values", "lp", "cur"]), 1.into())).unwrap();
    use_item(&mut c, "heil").unwrap();
    assert!(lp(&c) >= full.min(14.0) && lp(&c) <= full, "{}", lp(&c));
    assert_eq!(c.chars[ID].items["heil"].qty, 1.0);
    assert!(c.chars[ID].items["heil"].roll.is_empty());
    let mut b = sheet(&c);
    b.play.conditions.insert("vergiftet".into(), 2);
    b.play.conditions.insert("liegend".into(), 1);
    player(&mut c, set_sheet(&b)).unwrap();
    use_item(&mut c, "gift").unwrap();
    assert!(!sheet(&c).play.conditions.contains_key("vergiftet") && sheet(&c).play.conditions.contains_key("liegend"));
    // verbraucht ist verbraucht
    assert!(!c.chars[ID].items.contains_key("gift"));
    assert!(use_item(&mut c, "gift").is_err());
}

#[test]
fn rast_nur_durch_die_spielleitung() {
    let mut c = joined();
    let full = lp(&c);
    let mut b = sheet(&c);
    b.play.hp -= 5;
    b.play.slots_used[1] = 1;
    b.play.conditions.insert("vergiftet".into(), 1);
    player(&mut c, set_sheet(&b)).unwrap();
    assert!(player(&mut c, json!({ "type": "party.rest" })).is_err());
    send(&mut c, &Actor::Gm, json!({ "type": "party.rest" })).unwrap();
    let after = sheet(&c);
    assert_eq!((lp(&c), after.play.slots_used[1], after.play.hp), (full, 0, full as i32));
    assert!(after.play.conditions.is_empty());
}
