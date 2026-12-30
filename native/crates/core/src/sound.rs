//! Klang je Szene: gemerkte Atmosphäre und Musik (`scenes.<id>.sound`, Form wie `Campaign.audio`), die beim
//! Wechsel der Szene von selbst gelten. Szenen ohne Eintrag lassen weiterlaufen, was gerade spielt.
use crate::state::{Audio, Campaign, Scene};

/// Gemerkter Klang einer Szene, bereinigt.
pub fn scene_sound(scene: &Scene) -> Option<Audio> {
    scene.extra.get("sound").filter(|v| v.is_object()).map(crate::migrate::fix_audio)
}

/// Den Klang der gerade betretenen Szene übernehmen.
pub(crate) fn enter_scene(s: &mut Campaign, now: i64) {
    let Some(mut next) = s.scenes.get(&s.scene).and_then(scene_sound) else { return };
    if let Some(m) = &mut next.music {
        m.on = true;
        // läuft dasselbe Stück schon, spielt es einfach weiter
        m.at = s.audio.music.as_ref().filter(|o| o.on && o.asset == m.asset).map_or(now as f64, |o| o.at);
    }
    s.audio = next;
}

#[cfg(test)]
mod tests {
    use crate::{apply_json, Actor, Env, EventKind, Scene};
    use serde_json::json;

    #[test]
    fn szenenwechsel_bringt_seinen_klang_mit() {
        let mut c = crate::data::demo_campaign();
        let mut s = Scene::new(10, 10, 'g');
        s.id = "keller".into();
        c.scenes.insert("keller".into(), s);
        let start = c.scene.clone();
        let gm = |c: &mut crate::Campaign, a: serde_json::Value| apply_json(c, &a, &Actor::Gm, &mut Env::new()).unwrap();
        let sound = json!({ "amb": { "cave": 7.0 }, "music": { "asset": "snd-ab", "name": "Tief", "vol": 0.5, "loop": true } });
        gm(&mut c, json!({ "type": "set", "path": ["scenes", "keller", "sound"], "value": sound }));
        gm(&mut c, json!({ "type": "set", "path": ["audio", "amb"], "value": { "rain": 0.4 } }));
        gm(&mut c, json!({ "type": "scene.activate", "id": "keller" }));
        assert_eq!(c.audio.amb.iter().collect::<Vec<_>>(), [(&"cave".to_string(), &1.0)]);
        assert!(c.audio.music.as_ref().is_some_and(|m| m.on && m.at > 0.0 && m.asset == "snd-ab"));
        // ohne eigenen Klang läuft weiter, was spielt
        gm(&mut c, json!({ "type": "scene.activate", "id": start }));
        assert!(c.audio.amb.contains_key("cave"));
        // Kisten und Türen machen Geräusche
        let at = (0..c.scenes[&start].h).find_map(|y| c.scenes[&start].rows[y].chars().position(|ch| ch == 'D').map(|x| (x, y)));
        if let Some((x, y)) = at {
            let done = gm(&mut c, json!({ "type": "door", "scene": start, "x": x, "y": y }));
            assert!(done.events.iter().any(|e| e.to == "all" && e.kind == EventKind::Sfx { id: "door".into() }));
        }
    }
}
