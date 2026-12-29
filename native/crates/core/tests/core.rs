//! Würfel, Patches, Tabellen (tests/unit/core.test.mjs)
use pnp_core::dice::{check, has_dice, pretty, roll, RollResult};
use pnp_core::patch::{apply, del_in, diff, get_in, safe_path, set_in};
use pnp_core::tables::{expand, parse_entries, roll_table, Entry};
use pnp_core::util::seeded;
use pnp_core::Table;
use serde_json::{json, Value};

/// Zufall, der vorgegebene Werte auf einem Würfel mit `sides` Seiten liefert.
fn seq(sides: u32, v: &'static [u32]) -> impl FnMut() -> f64 {
    let mut i = 0;
    move || {
        i += 1;
        f64::from(v[(i - 1) % v.len()] - 1) / f64::from(sides) + 1e-9
    }
}
fn r(f: &str, sides: u32, v: &'static [u32]) -> RollResult {
    roll(f, &mut |_| 0.0, &mut seq(sides, v)).unwrap()
}
fn half() -> f64 {
    0.5
}

#[test]
fn wuerfel_grundformen() {
    assert_eq!(r("2d6+3", 6, &[4, 5]).total, 12.0);
    assert_eq!(r("2W6 + 3", 6, &[1, 1]).total, 5.0);
    assert_eq!(r("w20", 20, &[20]).crit.as_deref(), Some("hit"));
    assert_eq!(r("1d20+5", 20, &[1]).crit.as_deref(), Some("miss"));
    assert_eq!(r("10-2*3", 6, &[1]).total, 4.0);
    assert_eq!(r("-(2+3)", 6, &[1]).total, -5.0);
    assert_eq!(r("d%", 100, &[37]).total, 37.0);
}

#[test]
fn wuerfel_behalten_explodieren_erfolge() {
    assert_eq!(r("4d6kh3", 6, &[1, 6, 5, 4]).total, 15.0);
    assert_eq!(r("2d20kl1", 20, &[18, 3]).total, 3.0);
    assert_eq!(r("1d6!", 6, &[6, 6, 2]).total, 14.0);
    let x = r("5d10>=8", 10, &[8, 9, 1, 2, 10]);
    assert_eq!((x.total, x.success), (3.0, Some(3.0)));
    assert_eq!(x.groups[0].target.as_deref(), Some(">=8"));
    let y = roll("1d100<=@schleichen", &mut |_| 50.0, &mut seq(100, &[51])).unwrap();
    assert_eq!(y.success, Some(0.0));
    let f = roll("4dF", &mut |_| 0.0, &mut || 0.99).unwrap();
    assert_eq!(f.total, 4.0);
    assert_eq!(serde_json::to_value(&f).unwrap()["groups"][0]["sides"], "F");
}

#[test]
fn wuerfel_referenzen_und_funktionen() {
    let vals = |k: &str| match k {
        "st" => 16.0,
        "hp" => 3.0,
        "hp.max" => 12.0,
        "stärke" => 4.0,
        _ => 0.0,
    };
    let run = |f: &str| roll(f, &mut |k| vals(k), &mut half).unwrap();
    assert_eq!(run("floor((@st-10)/2)").total, 3.0);
    assert_eq!(run("if(@hp<5, 2, 0)").total, 2.0);
    assert_eq!(run("@hp.max").total, 12.0);
    assert_eq!(run("(@stärke)d6").groups[0].dice.len(), 4);
    assert_eq!(run("min(3;1)+max(2,5)").total, 6.0);
}

#[test]
fn wuerfel_fehler() {
    let deep = "(".repeat(200);
    let long = "1+".repeat(149) + "1";
    for bad in ["", "2d", "foo", "1+", "(1", "1d6)", "999d6", "d99999", "@", "§", &deep] {
        assert!(roll(bad, &mut |_| 0.0, &mut half).is_err(), "{bad}");
    }
    assert!(roll(&long, &mut |_| 0.0, &mut half).is_ok());
    assert_eq!(check("1d20+@st"), None);
    assert!(check("1d20+").is_some());
    assert_eq!(pretty("2d6+1d4"), "2W6+1W4");
    assert!(has_dice("2w6") && !has_dice("Wald"));
}

#[test]
fn patch_diff_und_apply() {
    let a = json!({ "x": 1, "l": ["aa", "bb"], "o": { "p": { "q": 1 }, "gone": 2 }, "arr": [1] });
    let b = json!({ "x": 1, "l": ["aa", "bc"], "o": { "p": { "q": 2, "r": null } }, "arr": [1, 2], "neu": { "z": [] } });
    let mut t = a.clone();
    apply(&mut t, &diff(&a, &b));
    assert_eq!(t, b);
    apply(&mut t, &diff(&b, &a));
    assert_eq!(t, a);
    assert!(diff(&a, &a).is_empty());
}

#[test]
fn patch_abwehr() {
    let mut a = json!({ "k": { "v": 1 } });
    del_in(&mut a, &[json!("k"), json!("v")]);
    assert_eq!(a, json!({ "k": {} }));
    let mut b = json!({});
    set_in(&mut b, &[json!("__proto__"), json!("boese")], json!(1));
    apply(&mut b, &[json!([["__proto__", "x"], 1]), json!("quatsch"), json!([])]);
    assert_eq!(b, json!({}));
    assert!(!safe_path(&[json!("a"), json!("__proto__")]) && !safe_path(&[json!(1.5)]) && !safe_path(&[]));
    assert_eq!(get_in(&json!({}), &[json!("constructor")]), None::<&Value>);
}

#[test]
fn tabellen() {
    let t = [("a", "Ort", "3x {Farbe} Turm\nHöhle"), ("b", "Farbe", "roter\nblauer"), ("c", "Loop", "{Loop}"), ("d", "Viel", "{Viel}{Viel}{Viel}{Viel}{Viel}")]
        .into_iter()
        .map(|(id, name, entries)| (id.to_string(), Table { id: id.into(), name: name.into(), entries: entries.into(), ..Table::default() }))
        .collect();
    assert_eq!(parse_entries("3x Gold\n\nNichts"), vec![Entry { w: 3, text: "Gold".into() }, Entry { w: 1, text: "Nichts".into() }]);
    let mut rng = seeded(7);
    let mut turm = 0;
    for _ in 0..400 {
        let x = roll_table(&t, "ort", &mut rng);
        assert!(["roter Turm", "blauer Turm", "Höhle"].contains(&x.as_str()), "{x}");
        turm += u32::from(x != "Höhle");
    }
    assert!(turm > 250 && turm < 350, "{turm}");
    assert_eq!(roll_table(&t, "Loop", &mut rng), "…");
    assert!(roll_table(&t, "Viel", &mut rng).len() < 100_000);
    let e = expand(&t, "[a|b] {1d1} {fehlt}", &mut rng);
    assert!(e == "a 1 {fehlt?}" || e == "b 1 {fehlt?}", "{e}");
    assert!(pnp_core::data::tables().len() > 10);
}
