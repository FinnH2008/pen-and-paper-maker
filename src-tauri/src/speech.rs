//! Spracherkennung und Sprachausgabe mit sherpa-onnx. Die Modelle werden beim ersten Gebrauch geladen
//! und bleiben dann im Speicher.

use crate::catalog::{Entry, SpeechKind, CANARY, PARAKEET, SPEECH, SUPERTONIC};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use serde::Serialize;
use sherpa_onnx::{
    GenerationConfig, OfflineCanaryModelConfig, OfflineRecognizer, OfflineRecognizerConfig,
    OfflineTransducerModelConfig, OfflineTts, OfflineTtsConfig, OfflineTtsModelConfig, OfflineTtsSupertonicModelConfig,
};
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

const MIC_RATE: i32 = 16_000;
/// Die Oberfläche nimmt höchstens 30 s auf; etwas Luft dazu
const MAX_SAMPLES: usize = 16_000 * 40;
const MAX_CHARS: usize = 1500;

// ---------- Stimmen ----------

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Voice {
    pub id: String,
    pub name: String,
    pub gender: &'static str,
}

/// Stimmen im Modell: erst F1–F5, dann M1–M5 (alphabetisch, wie sherpa-onnx sie zusammenpackt)
const PER_GENDER: i32 = 5;
/// Abwandlungen: Zusatz der id, Zusatz des Namens, Tonhöhe
const VARIANTS: [(&str, &str, f32); 3] = [("", "", 1.0), ("-tief", ", tief", 0.86), ("-hoch", ", hoch", 1.16)];

pub fn voices() -> Vec<Voice> {
    let mut out = Vec::new();
    for (letter, name, gender) in [("f", "Frauenstimme", "f"), ("m", "Männerstimme", "m")] {
        for n in 1..=PER_GENDER {
            for (suffix, label, _) in VARIANTS {
                out.push(Voice { id: format!("{letter}{n}{suffix}"), name: format!("{name} {n}{label}"), gender });
            }
        }
    }
    out
}

/// (Sprechernummer, Tonhöhe). Unbekannte Stimmen sprechen mit der ersten Männerstimme.
fn resolve_voice(id: &str) -> (i32, f32) {
    let position = voices().iter().position(|v| v.id == id).unwrap_or(PER_GENDER as usize * VARIANTS.len());
    ((position / VARIANTS.len()) as i32, VARIANTS[position % VARIANTS.len()].2)
}

/// Macht aus Chat-Text etwas Vorlesbares: `*seufzt*` und Markdown-Zeichen fallen weg.
fn speakable(text: &str) -> String {
    let plain = text.replace("**", "").replace('\0', "");
    // Zwischen einzelnen Sternchen stehen Handlungen. Eine offene Klammerung am Ende gilt nicht als Handlung.
    let parts: Vec<&str> = plain.split('*').collect();
    let closed = parts.len() % 2 == 1;
    let spoken: String =
        if closed { parts.iter().step_by(2).copied().collect::<Vec<_>>().join(" ") } else { plain.replace('*', " ") };
    let source = if spoken.chars().any(char::is_alphanumeric) { spoken } else { plain.replace('*', " ") };
    let clean: String =
        source.chars().map(|c| if matches!(c, '_' | '#' | '`' | '>' | '|') { ' ' } else { c }).collect();
    let clean = clean.split_whitespace().collect::<Vec<_>>().join(" ");
    clean.chars().take(MAX_CHARS).collect()
}

/// Canary setzt Leerzeichen vor Satzzeichen und beginnt klein.
fn tidy(text: &str) -> String {
    let mut out = text.trim().to_string();
    for mark in [".", ",", "!", "?", ":", ";"] {
        out = out.replace(&format!(" {mark}"), mark);
    }
    let mut chars = out.chars();
    chars.next().map(|first| first.to_uppercase().chain(chars).collect()).unwrap_or_default()
}

// ---------- PCM ----------

pub fn decode_pcm(base64: &str) -> Result<Vec<f32>, String> {
    if base64.len() > MAX_SAMPLES * 2 / 3 * 4 + 8 {
        return Err("Die Aufnahme ist zu lang.".into());
    }
    let bytes = STANDARD.decode(base64).map_err(|_| "Die Aufnahme ist beschädigt.")?;
    Ok(bytes.as_chunks().0.iter().map(|b| f32::from(i16::from_le_bytes(*b)) / 32768.0).collect())
}

pub fn encode_pcm(samples: &[f32]) -> String {
    let bytes: Vec<u8> = samples.iter().flat_map(|s| ((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes()).collect();
    STANDARD.encode(bytes)
}

// ---------- Modelle ----------

pub struct Audio {
    pub sample_rate: u32,
    pub samples: Vec<f32>,
}

struct Recognizer {
    /// Modell und (falls fest eingestellt) Sprache
    key: (&'static str, String),
    model: OfflineRecognizer,
}

#[derive(Clone, Default)]
pub struct Speech {
    stt: Arc<Mutex<Option<Recognizer>>>,
    tts: Arc<Mutex<Option<OfflineTts>>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(PoisonError::into_inner)
}

fn threads() -> i32 {
    (crate::hardware::physical_cores() / 2).clamp(1, 4) as i32
}

fn file(dir: &Path, name: &str) -> Option<String> {
    Some(dir.join(name).to_string_lossy().into_owned())
}

fn installed(kind: SpeechKind, dir: &Path) -> Option<&'static str> {
    SPEECH.iter().find(|m| m.kind == kind && Entry::Speech(m).is_installed(dir)).map(|m| m.id)
}

fn load_recognizer(id: &str, dir: &Path, lang: &str) -> Option<OfflineRecognizer> {
    let dir = &dir.join(id);
    let mut config = OfflineRecognizerConfig::default();
    let model = &mut config.model_config;
    model.tokens = file(dir, "tokens.txt");
    model.num_threads = threads();
    if id == PARAKEET {
        model.transducer = OfflineTransducerModelConfig {
            encoder: file(dir, "encoder.int8.onnx"),
            decoder: file(dir, "decoder.int8.onnx"),
            joiner: file(dir, "joiner.int8.onnx"),
        };
    } else {
        model.canary = OfflineCanaryModelConfig {
            encoder: file(dir, "encoder.int8.onnx"),
            decoder: file(dir, "decoder.int8.onnx"),
            src_lang: Some(lang.into()),
            tgt_lang: Some(lang.into()),
            use_pnc: true,
        };
    }
    OfflineRecognizer::create(&config)
}

fn load_tts(dir: &Path) -> Option<OfflineTts> {
    let dir = &dir.join(SUPERTONIC);
    OfflineTts::create(&OfflineTtsConfig {
        model: OfflineTtsModelConfig {
            supertonic: OfflineTtsSupertonicModelConfig {
                duration_predictor: file(dir, "duration_predictor.int8.onnx"),
                text_encoder: file(dir, "text_encoder.int8.onnx"),
                vector_estimator: file(dir, "vector_estimator.int8.onnx"),
                vocoder: file(dir, "vocoder.int8.onnx"),
                tts_json: file(dir, "tts.json"),
                unicode_indexer: file(dir, "unicode_indexer.bin"),
                voice_style: file(dir, "voice.bin"),
            },
            num_threads: threads(),
            ..Default::default()
        },
        ..Default::default()
    })
}

impl Speech {
    pub fn unload(&self, kind: SpeechKind) {
        match kind {
            SpeechKind::Stt => *lock(&self.stt) = None,
            SpeechKind::Tts => *lock(&self.tts) = None,
        }
    }

    /// `samples`: 16 kHz mono
    pub fn transcribe(&self, dir: &Path, samples: &[f32], lang: &str) -> Result<String, String> {
        let id = installed(SpeechKind::Stt, dir).ok_or("Es ist keine Spracherkennung heruntergeladen.")?;
        // Unter 0,2 s kann niemand etwas gesagt haben
        if samples.len() < MIC_RATE as usize / 5 {
            return Ok(String::new());
        }
        // Parakeet erkennt die Sprache selbst, Canary braucht eine seiner vier
        let lang = match lang {
            _ if id != CANARY => "",
            "en" | "es" | "fr" => lang,
            _ => "de",
        };
        let key = (id, lang.to_string());
        let mut slot = lock(&self.stt);
        if slot.as_ref().is_none_or(|r| r.key != key) {
            *slot = None;
            let model = load_recognizer(id, dir, lang).ok_or("Die Spracherkennung lässt sich nicht laden.")?;
            *slot = Some(Recognizer { key, model });
        }
        let recognizer = &slot.as_ref().ok_or("Die Spracherkennung ist nicht geladen.")?.model;
        let stream = recognizer.create_stream();
        stream.accept_waveform(MIC_RATE, samples);
        recognizer.decode(&stream);
        let result = stream.get_result().ok_or("Die Aufnahme ließ sich nicht erkennen.")?;
        Ok(tidy(&result.text))
    }

    pub fn speak(&self, dir: &Path, text: &str, voice: &str, speed: f32) -> Result<Audio, String> {
        installed(SpeechKind::Tts, dir).ok_or("Es ist keine Sprachausgabe heruntergeladen.")?;
        let text = speakable(text);
        if !text.chars().any(char::is_alphanumeric) {
            return Err("Es gibt nichts zu sprechen.".into());
        }
        let speed = if speed.is_finite() { speed.clamp(0.6, 1.6) } else { 1.0 };
        let (sid, pitch) = resolve_voice(voice);
        let mut slot = lock(&self.tts);
        if slot.is_none() {
            *slot = Some(load_tts(dir).ok_or("Die Sprachausgabe lässt sich nicht laden.")?);
        }
        let tts = slot.as_ref().ok_or("Die Sprachausgabe ist nicht geladen.")?;
        // Tonhöhe: Mit anderer Abtastrate abgespielt klingt die Stimme höher oder tiefer, aber auch schneller
        // oder langsamer – das gleicht das Sprechtempo hier aus.
        let config = GenerationConfig {
            sid,
            speed: speed / pitch,
            num_steps: 8,
            extra: Some([("lang".to_string(), "de".into())].into()),
            ..Default::default()
        };
        let audio = tts
            .generate_with_config(&text, &config, None::<fn(&[f32], f32) -> bool>)
            .ok_or("Der Text ließ sich nicht sprechen.")?;
        let sample_rate = (audio.sample_rate() as f32 * pitch).round() as u32;
        Ok(Audio { sample_rate, samples: audio.samples().to_vec() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn voices_are_unique_and_resolvable() {
        let all = voices();
        assert_eq!(all.len(), 30);
        assert_eq!(resolve_voice("f1"), (0, 1.0));
        assert_eq!(resolve_voice("m5-hoch"), (9, 1.16));
        assert_eq!(resolve_voice("quatsch"), (5, 1.0));
        assert!(all.iter().all(|v| v.id.starts_with(v.gender)));
    }

    #[test]
    fn makes_text_speakable() {
        assert_eq!(
            speakable("*seufzt* Na **gut**.\n\n# Komm *winkt* mit!"),
            "Na gut . Komm mit!".replace("gut .", "gut.")
        );
        assert_eq!(speakable("*nickt*"), "nickt");
        assert_eq!(speakable("2 * 3 ist 6\0"), "2 3 ist 6");
        assert_eq!(speakable("…*_"), "…");
        assert_eq!(speakable(&"ä".repeat(9000)).chars().count(), MAX_CHARS);
    }

    #[test]
    fn tidies_recognized_text() {
        assert_eq!(tidy(" über den Berg , ja ? "), "Über den Berg, ja?");
        assert_eq!(tidy(""), "");
    }

    #[test]
    fn pcm_round_trip() {
        let samples = decode_pcm(&encode_pcm(&[0.0, 0.5, -1.0, 2.0])).unwrap();
        for (a, b) in samples.iter().zip([0.0, 0.5, -1.0, 1.0]) {
            assert!((a - b).abs() < 0.001);
        }
        assert!(decode_pcm("???").is_err());
    }
}
