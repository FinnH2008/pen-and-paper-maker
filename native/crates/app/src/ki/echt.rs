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
    let heard = t.s.state.log.values().filter(|e| e.to_npc == cid).next_back().unwrap().text.clone();
    println!("erkannt: {heard}\nAntwort: {:?}", t.replies(cid).last());

    t.ki.start(Kind::Scene, Job::Scene { wish: "ein Keller mit Fässern, einer verschlossenen Truhe und Ratten".into(), context: draft::context(&t.s.state), taken: Vec::new() });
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
