use super::*;
use pnp_net::Mode;
use pnp_core::{Char, Token};
use std::sync::Arc;

/// Freie Karte mit einem Helden und zwei Figuren
fn table() -> Session {
    let mut s = Session::host(pnp_core::data::demo_campaign(), "", None, Mode::Loopback, Arc::new(|| {})).unwrap();
    let c = &mut s.state;
    let sid = c.scene.clone();
    let hero = c.chars.values().find(|x| x.kind == "pc").unwrap().id.clone();
    for (id, name) in [("jost", "Jost"), ("hedda", "Hedda")] {
        let mut ch = Char::new();
        (ch.id, ch.name, ch.kind, ch.shared) = (id.into(), name.into(), "npc".into(), true);
        ch.ai = Some(pnp_core::Ai { on: true, ..Default::default() });
        c.chars.insert(id.into(), ch);
    }
    let sc = &mut c.scenes[&sid];
    sc.tokens.clear();
    sc.rows = vec!["f".repeat(sc.w); sc.h];
    sc.fog.mode = "off".into();
    for (id, cid, x) in [("th", hero.as_str(), 2), ("tj", "jost", 9), ("te", "hedda", 3)] {
        let t = Token { id: id.into(), char: cid.into(), layer: "token".into(), x: x as f64 + 0.5, y: 2.5, ..Token::new() };
        sc.tokens.insert(id.into(), t);
    }
    s
}

/// Alles, was Figuren und Erzähler gesagt haben
fn said(s: &Session) -> Vec<(String, String)> {
    let mut list: Vec<_> = s.state.log.values().filter(|e| e.kind == "story" || !e.as_char.is_empty()).collect();
    list.sort_by_key(|e| e.n);
    list.iter().map(|e| (if e.as_char.is_empty() { e.kind.clone() } else { e.as_char.clone() }, e.text.clone())).collect()
}

const EARS: Ears = Ears { tts: false, replying: false, walking: false };

#[test]
fn gespraech_zeile_fuer_zeile_und_abbrechen() {
    let mut s = table();
    let mut p = Pult { a: "jost".into(), b: "hedda".into(), ..Pult::default() };
    assert!(p.write_talk(&s.state, false).unwrap().is_none());
    let lines = p.script.dialog.clone().unwrap().lines;
    let way = p.play(&s.state).unwrap();
    assert_eq!(way.as_ref().map(|w| w.0.as_str()), Some("jost"), "er geht erst hin");

    let mut now = Instant::now();
    p.tick(&mut s, now, Ears { walking: true, ..EARS });
    assert!(said(&s).is_empty() && p.playing() == Some((0, 4)));
    // während eine Figur jemandem antwortet, wird gewartet
    p.tick(&mut s, now, Ears { replying: true, ..EARS });
    assert!(said(&s).is_empty());
    p.tick(&mut s, now, EARS);
    assert_eq!(said(&s), [("jost".to_string(), lines[0].1.clone())]);
    assert!(p.speaking() && p.bubble().is_some_and(|b| b.0 == "jost"));
    assert_eq!(p.looks(&s.state).len(), 2);
    p.tick(&mut s, now, EARS);
    assert_eq!(said(&s).len(), 1, "erst wenn die Zeile vorbei ist");
    now += Duration::from_secs(20);
    p.tick(&mut s, now, EARS);
    assert_eq!(said(&s)[1].0, "hedda");

    p.stop(&mut s, None);
    assert!(p.playing().is_none() && p.bubble().is_none() && p.idle());
    p.tick(&mut s, now + Duration::from_secs(60), EARS);
    assert_eq!(said(&s).len(), 2);
    assert!(s.state.chars["hedda"].ai.as_ref().unwrap().memory.contains("Jost"), "was schon gesagt war, bleibt im Gedächtnis");
}

#[test]
fn ansprache_und_kampf_beenden_das_gespraech() {
    let mut s = table();
    let mut p = Pult { a: "hedda".into(), b: "jost".into(), ..Pult::default() };
    p.write_talk(&s.state, false).unwrap();
    p.play(&s.state).unwrap();
    p.interrupted(&mut s, "niemand");
    assert!(p.playing().is_some());
    p.interrupted(&mut s, "jost");
    assert!(p.playing().is_none());
    p.play(&s.state).unwrap();
    s.state.combat.on = true;
    p.tick(&mut s, Instant::now(), EARS);
    assert!(p.playing().is_none() && p.play(&s.state).is_err());
    assert!(said(&s).is_empty() && s.state.chars["jost"].ai.as_ref().unwrap().memory.is_empty());
}

#[test]
fn stimme_erst_dann_die_zeile() {
    let mut s = table();
    let audio = Audio::headless();
    let mut p = Pult { a: "hedda".into(), b: "jost".into(), ..Pult::default() };
    p.write_talk(&s.state, false).unwrap();
    p.play(&s.state).unwrap();
    let now = Instant::now();
    let Some(Job::Line { n, .. }) = p.tick(&mut s, now, Ears { tts: true, ..EARS }).job else { panic!("keine Stimme angefragt") };
    assert!(said(&s).is_empty(), "noch nichts zu hören");
    p.voiced(&mut s, &audio, n + 7, None);
    assert!(said(&s).is_empty());
    p.voiced(&mut s, &audio, n, None);
    p.voiced(&mut s, &audio, n, None);
    assert_eq!(said(&s).len(), 1);
}

#[test]
fn vorlesen_teilt_erst_dann_und_haengt_das_gesagte_an() {
    let mut s = table();
    let mut p = Pult::default();
    assert!(p.suggest(&s.state, false).is_none());
    assert_eq!(p.cards.len(), 3);
    assert!(said(&s).is_empty(), "Vorschläge bleiben bei der Spielleitung");
    p.cards[1].idea.says = "Habt ihr das gehört?".into();
    p.cards[1].idea.offer.speaker = Some("jost".into());
    let text = p.cards[1].idea.text.clone();
    assert!(p.tell(&mut s, false, 1).is_none());
    assert_eq!(said(&s), [("story".to_string(), text)]);
    let e = s.state.log.values().find(|e| e.kind == "story").unwrap();
    assert_eq!((e.name.as_str(), e.hidden), (pnp_core::NARRATOR, false));
    let mut now = Instant::now();
    p.tick(&mut s, now, EARS);
    assert_eq!(said(&s).len(), 1, "erst die Erzählung zu Ende");
    now += Duration::from_secs(12);
    p.tick(&mut s, now, EARS);
    assert_eq!(said(&s)[1], ("jost".to_string(), "Habt ihr das gehört?".to_string()));
    p.tick(&mut s, now + Duration::from_secs(12), EARS);
    assert!(p.idle());
    assert!(s.state.chars["jost"].ai.as_ref().unwrap().memory.is_empty(), "ein einzelner Satz ist kein Gespräch");
}

#[test]
fn spaete_antwort_verdraengt_nichts_benutztes() {
    let mut s = table();
    let mut p = Pult::default();
    let Some(Job::Regie { n, .. }) = p.suggest(&s.state, true) else { panic!() };
    let before: Vec<String> = p.cards.iter().map(|c| c.idea.text.clone()).collect();
    let choice = |p: &Pult, i: usize| p.offers[i][0].key.clone();
    let raw = (0..3).map(|i| RawIdea { kind: i, choice: choice(&p, i), text: format!("Ein neuer Satz Nummer {i}."), says: String::new() }).collect();
    p.tell(&mut s, false, 0);
    assert!(!p.result(&s.state, n + 1, Ok(Answer::Ideas(Vec::new()))), "überholt");
    assert!(p.result(&s.state, n, Ok(Answer::Ideas(raw))));
    assert_eq!(p.cards[1].idea.text, before[1], "nichts springt von selbst");
    p.adopt();
    assert_eq!(p.cards[0].idea.text, before[0]);
    assert_eq!(p.cards[1].idea.text, "Ein neuer Satz Nummer 1.");
    assert!(p.thinking().is_none() && p.offered.is_none());

    let Some(Job::Regie { n, .. }) = p.incident(&s.state, true) else { panic!() };
    assert!(p.result(&s.state, n, Err("nichts".into())));
    assert_eq!((p.board, p.cards.len(), p.note.as_str()), (Board::Incident, 1, "nichts"));
    assert!(p.run(&mut s, 7).unwrap().is_none());
}
