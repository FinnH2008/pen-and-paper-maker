//! Der ganze Weg mit echten Modellen (lädt ~3,5 GB, rechnet Minuten):
//! `PNP_KI_MODELLE=/tmp/m cargo test --release -p pnp-app echte_modelle -- --ignored --nocapture`
use super::*;
use pnp_net::Mode;
use serde_json::json;
use std::sync::Arc;
use std::time::{Duration, Instant};

struct Table {
    ki: Ki,
    s: Session,
    audio: Audio,
    toasts: Toasts,
}

impl Table {
    fn until(&mut self, what: &str, mut done: impl FnMut(&mut Table) -> bool) {
        let start = Instant::now();
        while !done(self) {
            assert!(start.elapsed() < Duration::from_secs(900), "Zeit abgelaufen: {what} {:?}", self.toasts.texts());
            self.s.poll();
            self.ki.tick(&mut self.s, &self.audio, &mut self.toasts);
            for t in self.toasts.texts() {
                assert!(!t.contains("nicht") && !t.contains("fehlt"), "{what}: {t}");
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        println!("{what}: {:.0} s", start.elapsed().as_secs_f32());
    }

    fn replies(&self, cid: &str) -> Vec<String> {
        self.s.state.log.values().filter(|e| e.as_char == cid).map(|e| e.text.clone()).collect()
    }
}

#[test]
#[ignore]
fn echte_modelle() {
    let dir = PathBuf::from(std::env::var("PNP_KI_MODELLE").expect("PNP_KI_MODELLE"));
    let s = Session::host(pnp_core::data::demo_campaign(), "", None, Mode::Loopback, Arc::new(|| {})).unwrap();
    let mut t = Table { ki: Ki::new(dir, Arc::new(|| {})), s, audio: Audio::headless(), toasts: Toasts::default() };
    t.ki.look();
    t.until("Info", |t| !t.ki.info.models.is_empty());
    println!("{:?}", t.ki.info.hardware);
    for id in ["gemma4-e2b", "tts-supertonic", "stt-parakeet"] {
        let have = t.ki.info.models.iter().chain(&t.ki.info.speech).any(|m| m.id == id && m.downloaded);
        if !have {
            t.ki.download(id);
            t.until(id, |t| t.ki.info.models.iter().chain(&t.ki.info.speech).any(|m| m.id == id && m.downloaded));
        }
    }
    t.ki.load("gemma4-e2b", 8192);
    t.until("Laden", |t| t.ki.info.loaded.is_some() && t.ki.loading.is_none());

    let taken = draft::taken_voices(&t.s.state);
    t.ki.start(Kind::Npc, Job::Npc { wish: "eine alte Fährfrau am Moor".into(), context: draft::context(&t.s.state), others: Vec::new(), taken });
    t.until("Figur", |t| t.ki.work.busy.is_none());
    let seed = t.ki.work.npc.take().unwrap_or_else(|| panic!("{:?}", t.ki.work.error));
    println!("{seed:#?}");
    let cid = "faehrfrau";
    t.s.dispatch(draft::npc_action(&seed, cid, true));

    t.s.dispatch(json!({ "type": "npc.say", "char": cid, "text": "Guten Abend. Ich heiße Mira. Wie heißt du?" }));
    t.until("Antwort", |t| !t.replies(cid).is_empty());
    println!("{:?}", t.replies(cid));
    assert!(t.s.state.chars[cid].ai.as_ref().unwrap().memory.contains("Mira"));
    t.until("ausgesprochen", |t| t.s.lage.npcs.get(cid).is_none_or(|s| s.phase.is_empty()));

    // gesprochen: erst vorlesen lassen, dann wieder erkennen
    let tts = pnp_ai::Ai::new(PathBuf::from(std::env::var("PNP_KI_MODELLE").unwrap())).unwrap();
    let a = tts.speak("Weißt du noch, wie ich heiße?", "f2", 1.0).unwrap();
    let n = (a.samples.len() as u64 * 16_000 / u64::from(a.sample_rate)) as usize;
    let samples: Vec<f32> = (0..n).map(|i| a.samples[i * a.sample_rate as usize / 16_000]).collect();
    t.s.say_aloud(cid, false, &samples);
    t.until("Sprechtaste", |t| t.replies(cid).len() > 1);
    let heard = t.s.state.log.values().rfind(|e| e.to_npc == cid).unwrap().text.clone();
    println!("erkannt: {heard}\nAntwort: {:?}", t.replies(cid).last());

    t.ki.start(Kind::Scene, Job::Scene { wish: "ein Keller mit Fässern, einer verschlossenen Truhe und Ratten".into(), context: draft::context(&t.s.state), must: None, taken: Vec::new() });
    t.until("Szene", |t| t.ki.work.busy.is_none());
    let scene = t.ki.work.scene.take().unwrap_or_else(|| panic!("{:?}", t.ki.work.error));
    println!("{scene:#?}");
    for a in draft::scene_actions(&scene, &t.s.state, 3).1 {
        t.s.dispatch(a);
    }

    let job = Job::Adventure { topic: "die versunkene Glocke".into(), nodes: 3, context: draft::context(&t.s.state), skills: draft::skills(&t.s.state) };
    t.ki.start(Kind::Adventure, job);
    t.until("Abenteuer", |t| t.ki.work.busy.is_none());
    let adventure = t.ki.work.adventure.take().unwrap_or_else(|| panic!("{:?}", t.ki.work.error));
    println!("{adventure:#?}");
    for a in draft::adventure_actions(&adventure, &t.s.state, true) {
        t.s.dispatch(a);
    }
    assert_eq!(t.s.state.story.nodes.len(), adventure.nodes.len());

    let (lines, _) = draft::unrecorded(&t.s.state);
    t.ki.start(Kind::Chronicle, Job::Chronicle { lines, previous: String::new() });
    t.until("Rückblick", |t| t.ki.work.busy.is_none());
    println!("{:?}", t.ki.work.chronicle);
}

/// Je Abschnitt eine Szene vom Modell, übernommen und verbunden.
#[test]
#[ignore]
fn echte_szenen() {
    let dir = PathBuf::from(std::env::var("PNP_KI_MODELLE").expect("PNP_KI_MODELLE"));
    let mut s = Session::host(pnp_core::data::demo_campaign(), "", None, Mode::Loopback, Arc::new(|| {})).unwrap();
    let story = [("Ankunft", "ein Dorf am Rand des Moors"), ("Der Weg zum Sumpf", "ein Pfad durch den Sumpf")];
    for (i, (title, place)) in story.iter().enumerate() {
        let id = format!("n{i}");
        let next = if i == 0 { json!([{ "id": "o1", "text": "weiter", "to": "n1" }]) } else { json!([]) };
        let text = if i == 0 { "Die Glocke läutet nachts. Die Leute flüstern vom Fluch des Moors." } else { "Zwischen Schilf und Nebel führt ein schmaler Steg ins Moor. Etwas beobachtet euch." };
        s.dispatch(json!({ "type": "set", "path": ["story", "nodes", id], "value": { "id": id, "title": title, "text": text, "place": place, "choices": next } }));
    }
    s.dispatch(json!({ "type": "set", "path": ["story", "start"], "value": "n0" }));
    let mut t = Table { ki: Ki::new(dir, Arc::new(|| {})), s, audio: Audio::headless(), toasts: Toasts::default() };
    t.ki.look();
    t.until("Info", |t| !t.ki.info.models.is_empty());
    t.ki.load("gemma4-e2b", 8192);
    t.until("Laden", |t| t.ki.info.loaded.is_some() && t.ki.loading.is_none());

    for (i, id) in ["n0", "n1"].iter().enumerate() {
        let node = t.s.state.story.nodes[*id].clone();
        let must = story_scenes::Brief::node(&node).texts.iter().find_map(|x| story_scenes::place_of(x)).map(|(k, v)| (k.to_string(), v.to_string()));
        let job = Job::Scene { wish: story_scenes::section_wish(&t.s.state, &node), context: story_scenes::plain_context(&t.s.state), must, taken: draft::taken_voices(&t.s.state) };
        t.ki.start(Kind::StoryScene, job);
        t.until("Abschnitt", |t| t.ki.work.busy.is_none());
        let d = t.ki.work.story_scene.take().unwrap_or_else(|| panic!("{:?}", t.ki.work.error));
        let d = story_scenes::section_draft(&t.s.state, &node, Some(d), 100 + i as u32);
        show(&d);
        let (_, actions) = story_scenes::accept(&t.s.state, id, &d).unwrap();
        for a in actions {
            t.s.dispatch(a);
        }
    }
    let st = &t.s.state;
    let built: Vec<&str> = ["n0", "n1"].iter().map(|id| st.scenes[&st.story.nodes[*id].scene].name.as_str()).collect();
    println!("Szenen: {built:?}, Wege: {}", st.world.exits.len());
}

/// Die Eingabe des Nutzers: ohne Vorgabe mit Story im Hintergrund und so, wie die App fragt.
#[test]
#[ignore]
fn echte_drachenhoehle() {
    let dir = PathBuf::from(std::env::var("PNP_KI_MODELLE").expect("PNP_KI_MODELLE"));
    let s = Session::host(pnp_core::data::demo_campaign(), "", None, Mode::Loopback, Arc::new(|| {})).unwrap();
    let mut t = Table { ki: Ki::new(dir, Arc::new(|| {})), s, audio: Audio::headless(), toasts: Toasts::default() };
    t.ki.look();
    t.until("Info", |t| !t.ki.info.models.is_empty());
    t.ki.load("gemma4-e2b", 8192);
    t.until("Laden", |t| t.ki.info.loaded.is_some() && t.ki.loading.is_none());

    let wish = "eine alte Höhle mit Drachen am Ende als Boss";
    let context = format!("{}\nAktuelle Story-Szene: Der Weg zum Sumpf. Zwischen Schilf und Nebel führt ein Steg ins Moor.", story_scenes::plain_context(&t.s.state));
    for (label, must, context) in [("ohne Vorgabe, mit Story", None, context), ("wie in der App", Some(("cave".to_string(), "natural".to_string())), story_scenes::plain_context(&t.s.state))] {
        t.ki.start(Kind::Scene, Job::Scene { wish: wish.into(), context, must, taken: Vec::new() });
        t.until(label, |t| t.ki.work.busy.is_none());
        let mut d = t.ki.work.scene.take().unwrap_or_else(|| panic!("{:?}", t.ki.work.error));
        println!("Modell roh: {} ({}/{}) – {}; Monster {:?}", d.name, d.kind, d.theme, d.description, d.monsters.iter().map(|m| (&m.name, m.count)).collect::<Vec<_>>());
        story_scenes::fit(&mut d, &story_scenes::Brief::wish(wish), &t.s.state, 7);
        show(&d);
        assert!(d.kind == "cave" && d.beasts.iter().any(|b| b.boss && b.id == "jungdrache"));
    }
}

fn show(d: &SceneDraft) {
    println!("→ {} ({}/{}, {}) {}", d.name, d.kind, d.theme, d.amb, d.description);
    println!("  Gegner: {:?}\n  Kisten: {:?}", d.beasts.iter().map(draft::beast_text).collect::<Vec<_>>(), d.chests.iter().map(|c| &c.items).collect::<Vec<_>>());
    println!("  Figuren: {:?}, Händler: {}, Fallen: {}, Objekte: {}", d.npcs.iter().map(|n| (&n.name, &n.voice)).collect::<Vec<_>>(), d.market, d.traps.len(), d.objects.len());
}
