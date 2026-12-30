//! Klang am Tisch: Dateiablage, Wiedergabe und was auf dem Soundboard liegt. Die Spielleitung schickt nur
//! Befehle (Aktionen und Ereignisse); gerechnet bzw. abgespielt wird bei jedem selbst über `shell.audio`.
mod cues;
mod player;
mod store;

pub use player::{Imported, Player};
pub use store::{is_sound, Files, MAX_FILE};

use pnp_core::state::BoardKey;
use pnp_core::Campaign;
use serde_json::{json, Value};

/// Tasten auf dem Soundboard (samt eigener Dateien) höchstens.
pub const MAX_KEYS: usize = 120;

/// Atmosphäre als Taste: `sfx` = "amb-rain".
pub const AMB: &str = "amb-";

/// Freie Zifferntaste 1–9.
pub fn free_slot(state: &Campaign) -> Option<u8> {
    (1..=9).find(|n| key_on(state, *n).is_none())
}

pub fn key_on(state: &Campaign, slot: u8) -> Option<&BoardKey> {
    state.board.values().find(|k| k.n == f64::from(slot))
}

pub fn set_key(k: &BoardKey) -> Value {
    json!({ "type": "set", "path": ["board", k.id], "value": k })
}

/// Atmosphäre für alle an- oder ausschalten.
pub fn toggle_amb(state: &Campaign, id: &str) -> Value {
    if state.audio.amb.get(id).is_some_and(|v| *v > 0.0) {
        json!({ "type": "del", "path": ["audio", "amb", id] })
    } else {
        json!({ "type": "set", "path": ["audio", "amb", id], "value": 0.6 })
    }
}

/// Was die Taste auslöst.
pub fn press(state: &Campaign, k: &BoardKey) -> Value {
    match k.sfx.strip_prefix(AMB) {
        Some(id) if k.asset.is_empty() => toggle_amb(state, id),
        _ => json!({ "type": "board.play", "id": k.id }),
    }
}

/// Zifferntaste der Spielleitung.
pub fn hotkey(state: &Campaign, slot: u8) -> Option<Value> {
    key_on(state, slot).map(|k| press(state, k))
}

/// Alles verstummen lassen: Geräusche, Musik und Atmosphären.
pub fn silence() -> [Value; 3] {
    [json!({ "type": "board.stop" }), json!({ "type": "set", "path": ["audio", "amb"], "value": {} }), json!({ "type": "del", "path": ["audio", "music"] })]
}

#[cfg(test)]
mod tests {
    use super::*;
    use pnp_core::{apply_json, Actor, Env, EventKind};

    #[test]
    fn tasten_loesen_fuer_alle_aus_und_bleiben_der_leitung() {
        let mut c = pnp_core::data::demo_campaign();
        let gm = |c: &mut Campaign, a: &Value| apply_json(c, a, &Actor::Gm, &mut Env::new()).unwrap();
        let key = |id: &str, sfx: &str, n: u8| BoardKey { id: id.into(), sfx: sfx.into(), n: n.into(), vol: 1.0, ..BoardKey::default() };
        // das Beispiel bringt schon neun Tasten mit
        assert_eq!(free_slot(&c), None);
        c.board.clear();
        assert_eq!(free_slot(&c), Some(1));
        gm(&mut c, &set_key(&key("a", "door", 1)));
        gm(&mut c, &set_key(&key("b", "amb-rain", 2)));
        assert_eq!(free_slot(&c), Some(3));
        let a = hotkey(&c, 1).unwrap();
        let done = gm(&mut c, &a);
        assert!(done.events.iter().any(|e| e.to == "all" && e.kind == EventKind::Sfx { id: "door".into() }));
        let a = hotkey(&c, 2).unwrap();
        gm(&mut c, &a);
        assert!(c.audio.amb.contains_key("rain"));
        let a = hotkey(&c, 2).unwrap();
        gm(&mut c, &a);
        assert!(c.audio.amb.is_empty() && hotkey(&c, 9).is_none());
        let file = BoardKey { asset: format!("snd-{}", "a".repeat(32)), ..key("c", "", 0) };
        gm(&mut c, &set_key(&file));
        let a = press(&c, &c.board["c"]);
        let done = gm(&mut c, &a);
        assert!(matches!(&done.events[0].kind, EventKind::Sound { asset, .. } if is_sound(asset)));
        for a in silence() {
            gm(&mut c, &a);
        }
        assert!(c.audio.music.is_none());
        // Spieler sehen die Tasten nicht und dürfen nichts auslösen
        c.players.insert("p1".into(), pnp_core::Player { id: "p1".into(), ..Default::default() });
        assert!(pnp_core::view_for(&c, "p1").board.is_empty());
        assert!(apply_json(&mut c, &json!({ "type": "board.play", "id": "a" }), &Actor::player("p1"), &mut Env::new()).is_err());
    }
}
