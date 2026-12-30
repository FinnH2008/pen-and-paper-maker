//! Die Helden des Beispielabenteuers mit richtigen Charakterbögen.
use super::model::Bogen;
use pnp_core::state::Item;
use pnp_core::Campaign;
use pnp_rules::bogen::{core_parts, describe};
use pnp_rules::character::START_SILVER;
use pnp_rules::core_map::core_system;
use pnp_rules::{autobuild, Catalog, Draft};

/// (id, Volk, Klasse, Herkunft, Ausrüstung)
const HEROES: [(&str, &str, &str, &str, &[&str]); 4] = [
    ("rika", "mensch", "faehrtensucher", "jaegersleute", &["kurzbogen", "kurzschwert", "lederwams", "seil"]),
    ("tomas", "mensch", "lichtrufer", "tempelschule", &["streitkolben", "holzschild", "kettenhemd", "heiligensymbol"]),
    ("jost", "zwerg", "klingenmeister", "schmiedelehre", &["kriegshammer", "holzschild", "kettenhemd", "reiserucksack"]),
    ("mira", "huegling", "schattenlaeufer", "gauklertruppe", &["kurzschwert", "dolch", "dolch", "lederwams", "diebeswerkzeug"]),
];

/// Stellt das Beispielabenteuer auf das Regelwerk der Charakterbögen um und gibt den Helden ihre Bögen.
pub fn heroes(c: &mut Campaign) {
    let cat = Catalog::builtin();
    c.system = core_system(&cat);
    for (seed, (id, ancestry, class, background, equipment)) in HEROES.into_iter().enumerate() {
        let Some(ch) = c.chars.get(id) else { continue };
        let draft = Draft {
            level: 1,
            name: ch.name.clone(),
            concept: ch.desc.clone(),
            ancestry: ancestry.into(),
            class: class.into(),
            background: background.into(),
            equipment: equipment.iter().map(|e| e.to_string()).collect(),
            ..Draft::default()
        };
        // fester Wurf: die Helden sind an jedem Tisch dieselben
        let mut build = autobuild(draft, &cat, 11 + seed as u64);
        pnp_rules::guard::book_only(&mut build, &cat);
        let mut bogen = Bogen { build, ..Bogen::default() };
        let mut sheet = bogen.effective(None, &[], &cat);
        sheet.play.hp = sheet.stats.hp_max;
        (bogen.play.hp, bogen.play.hero_points, bogen.play.silver) = (sheet.stats.hp_max, 1, START_SILVER);
        let (values, items) = core_parts(c, id, &sheet, &cat, sheet.stats.hp_max);
        let desc = describe(&bogen.build, &cat);
        let Some(ch) = c.chars.get_mut(id) else { continue };
        // Persönliches bleibt (Zunderdose, Gebetbuch …), die alten Waffen ersetzt die Ausrüstung
        let keep: Vec<Item> = ch.items.values().filter(|i| !i.roll.contains('@')).cloned().collect();
        ch.items = items.into_iter().map(|i| (i.id.clone(), i)).collect();
        for (n, item) in keep.into_iter().enumerate() {
            if !ch.items.values().any(|i| i.name == item.name) {
                let key = format!("{id}-eigen{n}");
                ch.items.insert(key.clone(), Item { id: key, ..item });
            }
        }
        ch.values = values.into_iter().collect();
        ch.sheet = bogen.text();
        ch.desc = desc;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn beispielhelden_haben_gueltige_boegen() {
        let mut c = pnp_core::data::demo_campaign();
        heroes(&mut c);
        for (id, ..) in HEROES {
            let ch = &c.chars[id];
            let bogen = Bogen::parse(&ch.sheet).unwrap_or_else(|| panic!("{id}: kein Bogen"));
            let cat = bogen.catalog();
            let open: Vec<_> = pnp_rules::validate(&bogen.build, &cat).into_iter().filter(|p| p.blocking).collect();
            assert!(open.is_empty(), "{id}: {open:?}");
            let sheet = bogen.effective(Some(ch), &[], &cat);
            assert_eq!(super::super::model::health(&c, id, &sheet), sheet.stats.hp_max, "{id}");
            assert!(sheet.stats.strikes.len() > 1, "{id}: ohne Waffe");
            assert!(ch.items.values().any(|i| i.cat == "skill"));
            assert!(!pnp_core::carry::overloaded(&c, id), "{id}: {:?}", pnp_core::carry::usage(&c, id));
        }
        assert!(c.chars["rika"].items.values().any(|i| i.name == "Zunderdose"));
        assert!(c.chars["tomas"].items.values().any(|i| i.name == "Laterne"));
    }
}
