//! Brücke zum Kampf in `pnp_rules::fight`: Figuren mit Charakterbogen werden hier durchgerechnet.
use crate::sheet::Bogen;
use pnp_core::state::Char;
use pnp_core::{Actor, Applied, Campaign, Env};
use pnp_rules::character::Sheet;
use pnp_rules::fight::{self, Fighter};
use pnp_rules::{Catalog, Proposal};
use serde_json::Value;

pub(crate) fn sheet_of(state: &Campaign, ch: &Char) -> Option<(Sheet, Catalog)> {
    let bogen = Bogen::parse(&ch.sheet)?;
    let grants: Vec<Proposal> = serde_json::from_str(&ch.grants).unwrap_or_default();
    let cat = bogen.catalog();
    Some((bogen.effective_in(state, Some(ch), &grants, &cat), cat))
}

/// Ein Zustand des Kampfsystems (für Name, Farbe und Symbol).
pub fn condition(id: &str) -> Option<&'static pnp_core::state::Condition> {
    static LIST: std::sync::LazyLock<Vec<pnp_core::state::Condition>> = std::sync::LazyLock::new(|| pnp_rules::core_map::core_system(&Catalog::builtin()).conditions);
    LIST.iter().find(|c| c.id == id)
}

/// Jede Aktion läuft beim Gastgeber hier durch.
pub fn apply(state: &mut Campaign, action: &Value, actor: &Actor, env: &mut Env) -> Result<Applied, String> {
    fight::apply(state, action, actor, env, &sheet_of)
}

pub fn fighter(state: &Campaign, cid: &str) -> Option<Fighter> {
    fight::fighter(state, cid, &sheet_of)
}

#[cfg(test)]
mod tests {
    use super::*;
    use pnp_core::{Player, Scene, Token};
    use pnp_rules::{autobuild, core_map::core_system, Draft};
    use serde_json::json;

    #[test]
    fn verhexen_zauber_legt_sich_auf_die_stimme_und_laesst_sich_zuruecknehmen() {
        let cat = Catalog::builtin();
        let mut c = pnp_core::new_campaign("t", Some(core_system(&cat)));
        c.players.insert("p1".into(), Player { id: "p1".into(), name: "A".into(), ..Player::default() });
        c.settings.extra.insert("startLevel".into(), 5.into());
        let mut s = Scene::new(20, 12, 'g');
        s.id = "s1".into();
        c.scenes.clear();
        c.scenes.insert("s1".into(), s);
        c.scene = "s1".into();
        let mut build = autobuild(Draft { level: 5, class: "magier".into(), ..Draft::default() }, &cat, 7);
        let spec = pnp_rules::SpellSpec {
            element: "schatten".into(),
            form: "selbst".into(),
            effects: vec![pnp_rules::SpellEffect { kind: "verhexen".into(), strength: 1 }],
            duration: "minute".into(),
            voice: "demon".into(),
            ..Default::default()
        };
        build.spells = vec![spec];
        let bogen = Bogen { build, ..Bogen::default() };
        let art = crate::sheet::avatar::encode(&pnp_avatar::Appearance::random(1));
        let create = crate::sheet::create_action(&c, "chero", &bogen, &art, "#5b9bd5", false);
        apply(&mut c, &create, &Actor::player("p1"), &mut Env::new()).unwrap();
        c.scenes["s1"].tokens.insert("th".into(), Token { id: "th".into(), char: "chero".into(), x: 5.5, y: 5.5, ..Token::default() });
        let f = fighter(&c, "chero").unwrap();
        let i = f.powers.iter().position(|p| p.spell.spec.voice == "demon").expect("Zauber im Bogen");
        // vom Rettungswurf unabhängig: Würfel ganz unten = misslungen
        let cast = json!({ "type": "fight.cast", "who": "chero", "scene": "s1", "spell": i });
        apply(&mut c, &cast, &Actor::Gm, &mut Env::with(1_000, || 0.0)).unwrap();
        assert_eq!(c.voice_fx.get("p1").map(String::as_str), Some("demon"));
        assert_eq!(pnp_core::voice_until(&c, "p1"), Some(121_000));
        apply(&mut c, &json!({ "type": "fight.undo" }), &Actor::Gm, &mut Env::new()).unwrap();
        assert!(c.voice_fx.is_empty() && pnp_core::voice_until(&c, "p1").is_none());
    }

    /// Spielerfigur aus dem Bogen gegen einen Gegner: Angriff, Zauber, Zug, Rückgängig.
    #[test]
    fn kampf_mit_bogen() {
        let cat = Catalog::builtin();
        let mut c = pnp_core::new_campaign("t", Some(core_system(&cat)));
        c.players.insert("p1".into(), Player { id: "p1".into(), name: "A".into(), ..Player::default() });
        c.settings.extra.insert("startLevel".into(), 5.into());
        let mut s = Scene::new(20, 12, 'g');
        s.id = "s1".into();
        c.scenes.clear();
        c.scenes.insert("s1".into(), s);
        c.scene = "s1".into();
        let player = Actor::player("p1");
        let build = autobuild(Draft { level: 3, class: "magier".into(), ..Draft::default() }, &cat, 7);
        let bogen = Bogen { build, ..Bogen::default() };
        let art = crate::sheet::avatar::encode(&pnp_avatar::Appearance::random(1));
        let create = crate::sheet::create_action(&c, "chero", &bogen, &art, "#5b9bd5", false);
        apply(&mut c, &create, &player, &mut Env::new()).unwrap();
        let tok = Token { id: "th".into(), char: "chero".into(), x: 5.5, y: 5.5, ..Token::default() };
        c.scenes["s1"].tokens.insert("th".into(), tok);
        let gm = Actor::Gm;
        let spawn = json!({ "type": "fight.spawn", "scene": "s1", "monster": "wichtel", "point": [6.5, 5.5] });
        apply(&mut c, &spawn, &gm, &mut Env::new()).unwrap();
        let (foe, foe_token) = c.scenes["s1"].tokens.values().find(|t| t.char != "chero").map(|t| (t.char.clone(), t.id.clone())).unwrap();
        let f = fighter(&c, "chero").expect("Werte");
        assert!(!f.attacks.is_empty() && f.hp == f.hp_max && f.ac > 10);
        apply(&mut c, &json!({ "type": "fight.start", "scene": "s1" }), &gm, &mut Env::new()).unwrap();
        apply(&mut c, &json!({ "type": "init.roll", "char": "chero" }), &player, &mut Env::new()).unwrap();
        let mine = |c: &Campaign| c.combat.list.values().find(|e| e.char == "chero").unwrap().clone();
        // Zug zur Spielerfigur schieben
        for _ in 0..3 {
            if c.combat.turn == mine(&c).id {
                break;
            }
            apply(&mut c, &json!({ "type": "combat.next" }), &gm, &mut Env::new()).unwrap();
        }
        assert_eq!(mine(&c).actions, 3);
        let hit = json!({ "type": "fight.attack", "who": "chero", "scene": "s1", "attack": 0, "target": foe_token });
        apply(&mut c, &hit, &player, &mut Env::with(1, || 0.95)).unwrap();
        assert!(fight::health(&c, &foe).unwrap().0 < fight::health(&c, &foe).unwrap().1);
        assert_eq!(mine(&c).actions, 2);
        let spell = f.powers.iter().position(|p| p.spell.rank > 0 && p.spell.spec.actions == "2");
        if let Some(i) = spell {
            let cast = json!({ "type": "fight.cast", "who": "chero", "scene": "s1", "spell": i, "target": foe_token, "point": [6.5, 5.5] });
            apply(&mut c, &cast, &player, &mut Env::new()).unwrap();
            assert!(fighter(&c, "chero").unwrap().powers[i].left < f.powers[i].left);
            assert_eq!(mine(&c).actions, 0);
            assert!(apply(&mut c, &hit, &player, &mut Env::new()).is_err(), "keine Aktion mehr");
            apply(&mut c, &json!({ "type": "fight.undo" }), &gm, &mut Env::new()).unwrap();
            assert_eq!(fighter(&c, "chero").unwrap().powers[i].left, f.powers[i].left);
        }
        // Fremdes bleibt tabu
        for bad in [json!({ "type": "fight.undo" }), json!({ "type": "fight.attack", "who": foe, "scene": "s1", "attack": 0, "target": "th" }), json!({ "type": "fight.hp", "who": "chero", "delta": 5 })] {
            assert!(apply(&mut c, &bad, &player, &mut Env::new()).is_err(), "{bad}");
        }
    }
}
