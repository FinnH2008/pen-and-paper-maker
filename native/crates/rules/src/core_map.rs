//! Abbildung des Bogens auf pnp-core: Regelwerk (`Field`s mit Formeln) und Figur (`Char`).
//!
//! | Bogen | pnp-core |
//! |---|---|
//! | Stufe, Attribute | `stufe`, `kra` `ges` `zae` `ver` `gsp` `aus` (num) |
//! | Übungsgrad x, Bonus x | `ue_x`, `bo_x` (num) |
//! | Wahrnehmung, Rettungen, Fertigkeiten | `x` (calc) `= @attr+if(@ue_x>0,@stufe+2*@ue_x,0)+@bo_x`, Wurf `wurf_x = 1d20+@x` |
//! | Rüstungsklasse | `rk = 10+min(@ges,@ges_max)+if(@ue_rk>0,@stufe+2*@ue_rk,0)+@bo_rk` |
//! | Klassen-SG, Zauber | `klassen_sg` (mit `schluessel`), `zauber` (mit `zm`), `zauber_sg = 10+@zauber` |
//! | Lebenspunkte | `lp` (bar, cur/max) |
//! | Angriffe, Zauber, Inventar | `Char.items` mit `roll` |
//! | Zustände | `System.conditions` (Figurensymbole auf der Karte) |
use crate::catalog::Catalog;
use crate::character::{Sheet, Stat};
use crate::forge::forge;
use crate::model::Attr;
use pnp_core::state::{Char, Condition, Field, Item, System};
use serde_json::{json, Value};

/// Fertigkeits-id als Formelschlüssel (Bindestriche sind in `@name` nicht erlaubt).
pub fn key(id: &str) -> String {
    id.replace(|c: char| !c.is_alphanumeric(), "_")
}

/// (Schlüssel, Name, Attributschlüssel)
fn checks(cat: &Catalog) -> Vec<(String, String, &'static str, &'static str)> {
    let mut v = vec![
        ("wahrnehmung".to_string(), "Wahrnehmung".to_string(), "gsp", "Sinne"),
        ("zaeh".to_string(), "Zähigkeit".to_string(), "zae", "Verteidigung"),
        ("reflex".to_string(), "Reflex".to_string(), "ges", "Verteidigung"),
        ("wille".to_string(), "Wille".to_string(), "gsp", "Verteidigung"),
    ];
    v.extend(cat.skills.values().map(|s| (key(&s.id), s.name.clone(), s.attr.key(), "Fertigkeiten")));
    v
}

fn field(k: &str, name: &str, group: &str, kind: &str) -> Field {
    Field { id: k.into(), key: k.into(), name: name.into(), group: group.into(), kind: kind.into(), ..Field::default() }
}

fn num(k: &str, name: &str, group: &str) -> Field {
    Field { def: json!(0), ..field(k, name, group, "num") }
}

fn calc(k: &str, name: &str, group: &str, formula: String) -> Field {
    Field { formula: Some(formula), ..field(k, name, group, "calc") }
}

fn dice(k: &str, name: &str, roll: String) -> Field {
    Field { roll: Some(roll), ..field(k, name, "Würfe", "dice") }
}

fn prof(k: &str) -> String {
    format!("if(@ue_{k}>0,@stufe+2*@ue_{k},0)+@bo_{k}")
}

/// Das Regelwerk für pnp-core (inklusive eigener Fertigkeiten und Zustände des Katalogs).
pub fn core_system(cat: &Catalog) -> System {
    let mut f = vec![
        num("stufe", "Stufe", "Figur"),
        field("volk", "Volk", "Figur", "text"),
        field("klasse", "Klasse", "Figur", "text"),
        field("herkunft", "Herkunft", "Figur", "text"),
    ];
    f.extend(Attr::ALL.iter().map(|a| num(a.key(), a.name(), "Attribute")));
    let mut lp = field("lp", "Lebenspunkte", "Zustand", "bar");
    lp.def = json!(10);
    lp.max = Some(10.0);
    lp.color = Some("#c0392b".into());
    f.extend([
        lp,
        num("vorl", "Vorläufige LP", "Zustand"),
        num("tempo", "Tempo (Felder)", "Zustand"),
        num("ges_max", "Geschick-Grenze", "Verteidigung"),
    ]);
    let mut all = checks(cat);
    for k in ["rk", "angriff", "klassen_sg", "zauber", "initiative"] {
        all.push((k.into(), k.into(), "", ""));
    }
    for (k, name, _, _) in &all {
        f.push(num(&format!("ue_{k}"), &format!("Übung {name}"), "Übung"));
        f.push(num(&format!("bo_{k}"), &format!("Bonus {name}"), "Übung"));
    }
    f.extend([num("schluessel", "Schlüsselattribut", "Figur"), num("zm", "Zauberattribut", "Magie")]);
    for (k, name, attr, group) in checks(cat) {
        f.push(calc(&k, &name, group, format!("@{attr}+{}", prof(&k))));
        f.push(dice(&format!("wurf_{k}"), &format!("{name} würfeln"), format!("1d20+@{k}")));
    }
    f.extend([
        calc("initiative", "Initiative", "Sinne", "@wahrnehmung+@bo_initiative".into()),
        calc("rk", "Rüstungsklasse", "Verteidigung", format!("10+min(@ges,@ges_max)+{}", prof("rk"))),
        calc("angriff", "Waffenübung", "Kampf", prof("angriff")),
        calc("klassen_sg", "Klassen-SG", "Kampf", format!("10+@schluessel+{}", prof("klassen_sg"))),
        calc("zauber", "Zauberangriff", "Magie", format!("if(@ue_zauber>0,@zm+{},0)", prof("zauber"))),
        calc("zauber_sg", "Zauber-SG", "Magie", "if(@ue_zauber>0,10+@zauber,0)".into()),
        dice("wurf_zauber", "Zauberangriff würfeln", "1d20+@zauber".into()),
        field("sinne", "Sinne", "Sinne", "text"),
        field("notizen", "Notizen", "Sonstiges", "long"),
    ]);
    System {
        id: "abenteuer3".into(),
        name: "Drei Aktionen".into(),
        desc: "Stufen 1–20, Übungsgrade, drei Aktionen und Reaktion, kritisch bei ±10.".into(),
        fields: f,
        initiative: "1d20+@initiative".into(),
        quick: ["1d20", "1d20+@wahrnehmung", "1d20+@zaeh", "1d20+@reflex", "1d20+@wille"].map(String::from).to_vec(),
        conditions: cat
            .conditions
            .values()
            .map(|c| Condition {
                id: c.id.clone(),
                name: c.name.clone(),
                icon: c.icon.clone(),
                color: c.color.clone(),
                ..Condition::default()
            })
            .collect(),
        ..System::default()
    }
}

/// Die Figur mit allen Werten für pnp-core.
pub fn to_core_char(sheet: &Sheet, cat: &Catalog, id: &str) -> Char {
    let (d, s) = (&sheet.build, &sheet.stats);
    let mut c = Char {
        id: id.into(),
        name: d.name.clone(),
        desc: [d.concept.as_str(), d.appearance.as_str()].join("\n").trim().to_string(),
        ..Char::default()
    };
    let mut set = |k: &str, v: Value| {
        c.values.insert(k.into(), v);
    };
    set("stufe", json!(d.level));
    set("volk", json!(cat.ancestries.get(&d.ancestry).map_or("", |a| &a.name)));
    set("klasse", json!(cat.classes.get(&d.class).map_or("", |a| &a.name)));
    set("herkunft", json!(cat.backgrounds.get(&d.background).map_or("", |a| &a.name)));
    for a in Attr::ALL {
        set(a.key(), json!(s.attrs[a as usize]));
    }
    set("lp", json!({ "cur": sheet.play.hp, "max": s.hp_max }));
    set("vorl", json!(sheet.play.temp_hp));
    set("tempo", json!(s.speed));
    set("ges_max", json!(s.dex_cap));
    set("sinne", json!(s.senses));
    set("notizen", json!(sheet.play.notes));
    set("schluessel", json!(s.attrs[d.key_attr.unwrap_or_default() as usize]));
    set(
        "zm",
        json!(cat.classes.get(&d.class).and_then(|k| k.casting.as_ref()).map_or(0, |k| s.attrs[k.attr as usize])),
    );
    let mut rank = |k: &str, st: &Stat, extra: i32| {
        set(&format!("ue_{k}"), json!(st.rank));
        set(&format!("bo_{k}"), json!(st.bonus + extra));
    };
    rank("wahrnehmung", &s.perception, 0);
    rank("zaeh", &s.fortitude, 0);
    rank("reflex", &s.reflex, 0);
    rank("wille", &s.will, 0);
    // Rüstungsbonus zählt auch ohne Übung
    rank("rk", &s.armor_rank, s.armor_ac);
    rank("angriff", &s.attack, 0);
    rank("klassen_sg", &s.class_dc, 0);
    rank("zauber", &s.spell, 0);
    rank("initiative", &Stat::default(), s.initiative - s.perception.total);
    for (id, st) in &s.skills {
        rank(&key(id), st, 0);
    }

    let mut n = 0.0;
    let mut add = |name: String, qty: u32, text: String, roll: String, cat: &str| {
        n += 1.0;
        let iid = format!("{id}-{n}");
        c.items.insert(
            iid.clone(),
            Item { id: iid, name, qty: f64::from(qty), text, roll, cat: cat.into(), n, ..Item::default() },
        );
    };
    for st in &s.strikes {
        add(format!("Angriff: {}", st.name), 1, st.traits.join(", "), format!("1d20{:+}", st.attack), "skill");
        add(format!("Schaden: {}", st.name), 1, st.damage_type.clone(), st.damage.clone(), "skill");
    }
    for spec in &d.spells {
        let sp = forge(spec, cat);
        add(format!("Zauber: {}", sp.name), 1, sp.description, sp.formula, "skill");
    }
    for i in &sheet.play.inventory {
        let (text, roll) = i.custom.as_ref().map_or_else(Default::default, |x| (x.text.clone(), x.damage.clone()));
        add(i.name.clone(), i.qty, text, roll, "item");
    }
    c
}
