//! Lädt echte Sprachmodelle herunter, lässt Figuren sprechen und erkennt das Gesprochene wieder:
//! `PNPM_TEST_MODELS=/ordner cargo test --release --test speech -- --ignored --nocapture`

use pnpm_app::catalog::{Entry, SpeechKind, CANARY, PARAKEET, SPEECH};
use pnpm_app::download::{run, Job};
use pnpm_app::speech::{decode_pcm, encode_pcm, voices, Speech};
use std::path::PathBuf;
use std::time::Instant;

/// Einfaches Umrechnen auf 16 kHz, wie es sonst der Browser macht
fn to_16k(samples: &[f32], rate: u32) -> Vec<f32> {
    let step = rate as f32 / 16_000.0;
    let n = (samples.len() as f32 / step) as usize;
    (0..n)
        .map(|i| {
            let (from, to) = ((i as f32 * step) as usize, ((i + 1) as f32 * step) as usize);
            let part = &samples[from..to.min(samples.len()).max(from + 1)];
            part.iter().sum::<f32>() / part.len() as f32
        })
        .collect()
}

fn letters(s: &str) -> String {
    s.to_lowercase().chars().filter(|c| c.is_alphanumeric() || *c == ' ').collect()
}

#[tokio::test]
#[ignore = "braucht PNPM_TEST_MODELS und Internet"]
async fn speaks_and_understands() {
    let dir = PathBuf::from(std::env::var("PNPM_TEST_MODELS").expect("PNPM_TEST_MODELS fehlt"));
    for m in &SPEECH {
        let entry = Entry::Speech(m);
        if !entry.is_installed(&dir) {
            let start = Instant::now();
            let (_tx, rx) = tokio::sync::watch::channel(false);
            run(Job::new(entry, &dir), rx, |_, _| {}).await.unwrap();
            println!("{} geladen und entpackt in {:?}", m.id, start.elapsed());
        }
        assert!(entry.is_installed(&dir));
    }

    let speech = Speech::default();
    let text = "Seid gegrüßt, Reisende! Der alte Drache schläft tief unter dem Berg.";
    let mut takes = Vec::new();
    for voice in voices() {
        let start = Instant::now();
        let audio = speech.speak(&dir, &format!("*räuspert sich* {text}"), &voice.id, 1.0).unwrap();
        let seconds = audio.samples.len() as f32 / audio.sample_rate as f32;
        println!("{:8} {:5} Hz {seconds:.1} s, gerechnet {:?}", voice.id, audio.sample_rate, start.elapsed());
        assert!((2.0..9.0).contains(&seconds));
        takes.push((voice.id, to_16k(&audio.samples, audio.sample_rate)));
    }

    // Erst mit Parakeet, dann (wenn nur das kleine Modell da ist) mit Canary
    let small = dir.join("nur-canary");
    std::fs::create_dir_all(&small).unwrap();
    #[cfg(unix)]
    let _ = std::os::unix::fs::symlink(dir.join(CANARY), small.join(CANARY));
    for (name, dir) in [(PARAKEET, &dir), (CANARY, &small)] {
        let mut good = 0;
        for (voice, samples) in &takes {
            let start = Instant::now();
            let heard = speech.transcribe(dir, &decode_pcm(&encode_pcm(samples)).unwrap(), "de").unwrap();
            let words: Vec<String> = letters(text).split(' ').map(String::from).collect();
            let hits = words.iter().filter(|w| letters(&heard).contains(w.as_str())).count();
            println!("{name} {voice:8} {hits}/{} {:?} {heard}", words.len(), start.elapsed());
            good += usize::from(hits + 3 >= words.len());
        }
        assert!(good * 10 >= takes.len() * 8, "{name}: nur {good} von {} verstanden", takes.len());
        assert_eq!(speech.transcribe(dir, &[0.0; 1000], "de").unwrap(), "");
    }
    speech.unload(SpeechKind::Stt);
    speech.unload(SpeechKind::Tts);
}
