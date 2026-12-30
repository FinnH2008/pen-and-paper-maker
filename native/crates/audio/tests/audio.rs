//! Läuft ohne Soundgerät über `Audio::headless`.

use std::sync::Arc;

use pnp_audio::codec::{Encoder, FRAME, MAX_PACKET};
use pnp_audio::{Audio, Bus, Clip, VoiceChain, AMBIENCES, RATE, RECORD_RATE, SFX, VOICE_FX};

fn rms(v: &[f32]) -> f32 {
    (v.iter().map(|x| x * x).sum::<f32>() / v.len().max(1) as f32).sqrt()
}

fn tone(freq: f32, amp: f32, seconds: f32) -> Vec<f32> {
    let n = (seconds * RATE as f32) as usize;
    (0..n).map(|i| (std::f32::consts::TAU * freq * i as f32 / RATE as f32).sin() * amp).collect()
}

fn render(a: &Audio, seconds: f32) -> Vec<f32> {
    let mut out = vec![0.0; (seconds * RATE as f32) as usize * 2];
    a.render(&mut out);
    assert!(out.iter().all(|v| v.is_finite() && v.abs() <= 1.0));
    out
}

// Nulldurchgänge je Sekunde als grobes Maß der Tonhöhe
fn crossings(v: &[f32]) -> f32 {
    v.windows(2).filter(|w| w[0] <= 0.0 && w[1] > 0.0).count() as f32 / (v.len() as f32 / RATE as f32)
}

#[test]
fn lists() {
    assert_eq!((VOICE_FX.len(), AMBIENCES.len(), SFX.len()), (10, 13, 32));
}

#[test]
fn every_voice_effect_is_stable_and_audible() {
    let voice = tone(180.0, 0.3, 1.0);
    for fx in VOICE_FX {
        let mut data = voice.clone();
        VoiceChain::new(fx.id).process(&mut data);
        assert!(data.iter().all(|v| v.is_finite() && v.abs() < 2.0), "{}", fx.id);
        let level = rms(&data[RATE as usize / 4..]);
        if fx.id == "silence" {
            assert_eq!(level, 0.0);
        } else {
            assert!(level > 0.02 && level < 1.0, "{}: {level}", fx.id);
        }
    }
    let mut same = voice.clone();
    VoiceChain::new("").process(&mut same);
    assert_eq!(same, voice);
}

#[test]
fn giant_lowers_the_pitch() {
    let mut data = tone(400.0, 0.3, 1.5);
    VoiceChain::new("giant").process(&mut data);
    let pitch = crossings(&data[RATE as usize / 2..]);
    assert!((250.0..340.0).contains(&pitch), "{pitch}");
}

#[test]
fn every_sound_is_audible_and_ends() {
    for s in SFX {
        let a = Audio::headless();
        a.play_sfx(s.id);
        let out = render(&a, 2.0);
        let level = rms(&out);
        assert!(level > 0.003, "{}: {level}", s.id);
        render(&a, 8.0);
        assert!(rms(&render(&a, 0.2)) < 1e-4, "{} klingt nicht aus", s.id);
    }
}

#[test]
fn every_ambience_plays_and_fades_out() {
    for amb in AMBIENCES {
        let a = Audio::headless();
        a.set_ambience(amb.id, 1.0);
        let level = rms(&render(&a, 8.0));
        assert!(level > 0.002 && level < 0.6, "{}: {level}", amb.id);
        a.apply_ambiences([]);
        render(&a, 3.0);
        assert_eq!(rms(&render(&a, 0.2)), 0.0, "{}", amb.id);
    }
}

#[test]
fn stop_and_volume() {
    let a = Audio::headless();
    a.play_sfx("alarm");
    assert!(rms(&render(&a, 0.3)) > 0.01);
    a.stop_sounds();
    render(&a, 0.3);
    assert_eq!(rms(&render(&a, 0.3)), 0.0);
    a.set_volume(Bus::Master, 0.0);
    a.play_sfx("alarm");
    render(&a, 0.5);
    assert!(rms(&render(&a, 0.5)) < 1e-3);
}

fn wav(samples: &[f32], rate: u32) -> Vec<u8> {
    let data: Vec<u8> = samples.iter().flat_map(|v| ((v * 32767.0) as i16).to_le_bytes()).collect();
    let mut out = b"RIFF".to_vec();
    out.extend((36 + data.len() as u32).to_le_bytes());
    out.extend(b"WAVEfmt ");
    out.extend(16u32.to_le_bytes());
    out.extend([1, 0, 1, 0]);
    out.extend(rate.to_le_bytes());
    out.extend((rate * 2).to_le_bytes());
    out.extend([2, 0, 16, 0]);
    out.extend(b"data");
    out.extend((data.len() as u32).to_le_bytes());
    out.extend(data);
    out
}

#[test]
fn files_and_music() {
    let clip = Arc::new(Clip::decode(wav(&vec![0.5; 8000], 8000)).unwrap());
    assert!((clip.seconds() - 1.0).abs() < 0.01);
    assert!(Clip::decode(vec![1, 2, 3, 4]).is_err());

    let a = Audio::headless();
    a.play_clip(clip.clone(), 1.0);
    assert!(rms(&render(&a, 0.5)) > 0.2);
    render(&a, 1.0);
    assert_eq!(rms(&render(&a, 0.2)), 0.0);

    a.set_music("m", clip.clone(), 1.0, true, 0.0);
    render(&a, 2.5);
    assert!(rms(&render(&a, 0.5)) > 0.1, "Schleife");
    a.pause_music();
    assert_eq!(rms(&render(&a, 0.2)), 0.0);
    assert_eq!(a.music_id().as_deref(), Some("m"));
    a.set_music("m", clip, 1.0, false, 5.0);
    assert_eq!(rms(&render(&a, 0.2)), 0.0, "schon vorbei");
}

#[test]
fn speech_plays_one_after_the_other() {
    let a = Audio::headless();
    let voice: Vec<f32> = tone(200.0, 0.4, 0.5);
    a.play_speech(&voice, RATE, "");
    a.play_speech(&voice, RATE, "cave");
    assert!(rms(&render(&a, 0.4)) > 0.1);
    assert!(a.speech_playing());
    render(&a, 1.0);
    assert!(!a.speech_playing());
    a.play_speech(&voice, RATE, "");
    a.stop_speech();
    assert_eq!(rms(&render(&a, 0.2)), 0.0);
}

/// Sender mit Mikrofon-Verarbeitung (ohne Rauschunterdrückung, die einen Sinus wegfiltern würde).
fn talk(seconds: f32) -> Vec<Vec<u8>> {
    let a = Audio::headless();
    a.set_noise_suppression(false);
    a.set_own_id("ich");
    a.voice_join();
    let mut packets = Vec::new();
    for chunk in tone(300.0, 0.2, seconds).chunks(441) {
        a.feed_mic(chunk);
        packets.extend(a.poll_packets());
    }
    assert!(a.speaking().contains("ich"));
    assert!(a.mic_level() > 0.05);
    a.set_muted(true);
    a.feed_mic(&tone(300.0, 0.2, 0.2));
    assert!(a.poll_packets().is_empty() && a.speaking().is_empty());
    packets
}

fn hear(a: &Audio, packets: &[Vec<u8>]) -> Vec<f32> {
    a.voice_join();
    let mut heard = Vec::new();
    for p in packets {
        a.receive("p1", p);
        heard.extend(render(a, 0.02));
    }
    heard
}

#[test]
fn voice_chat_end_to_end() {
    let packets = talk(1.0);
    assert!(packets.len() >= 49, "{}", packets.len());
    assert!(packets.iter().all(|p| p.len() <= MAX_PACKET));

    let a = Audio::headless();
    let heard = hear(&a, &packets);
    assert!(rms(&heard[heard.len() / 2..]) > 0.05);
    assert!(a.speaking().contains("p1"));
    render(&a, 1.0);
    assert!(a.speaking().is_empty());
    assert!(rms(&render(&a, 0.1)) < 1e-3);

    a.set_deafened(true);
    assert_eq!(rms(&hear(&a, &packets)), 0.0);
    a.set_deafened(false);
    a.set_peer_volume("p1", 0.0);
    assert_eq!(rms(&hear(&a, &talk(0.5))), 0.0);
}

#[test]
fn silence_effect_mutes_the_speaker() {
    let a = Audio::headless();
    a.set_voice_effects([("p1", "silence")]);
    assert_eq!(rms(&hear(&a, &talk(0.5))), 0.0);
    assert!(a.speaking().is_empty());
    a.set_voice_effects([]);
    render(&a, 1.0);
    assert!(rms(&hear(&a, &talk(0.5))) > 0.05);
}

#[test]
fn lost_shuffled_and_broken_packets() {
    let mut packets = talk(1.0);
    packets.retain({
        let mut i = 0;
        move |_| {
            i += 1;
            i % 7 != 0
        }
    });
    for pair in packets.chunks_mut(3) {
        pair.reverse();
    }
    let a = Audio::headless();
    a.voice_join();
    a.receive("p1", &[]);
    a.receive("p1", &[9, 9, 9, 9]);
    a.receive("p1", &[1, 0, 0, 255, 255, 255]);
    let heard = hear(&a, &packets);
    assert!(rms(&heard[heard.len() / 2..]) > 0.05);
}

#[test]
fn silence_is_not_sent() {
    let a = Audio::headless();
    a.voice_join();
    a.feed_mic(&vec![0.0; RATE as usize]);
    assert!(a.poll_packets().is_empty());
}

#[test]
fn sequence_numbers_count_skipped_frames() {
    let mut e = Encoder::new();
    let frame = vec![0.1; FRAME];
    let first = e.encode(&frame).unwrap();
    e.skip();
    let third = e.encode(&frame).unwrap();
    assert_eq!((first[1], third[1]), (0, 2));
}

#[test]
fn recording_is_16k_and_limited() {
    let a = Audio::headless();
    a.set_noise_suppression(false);
    a.start_recording();
    a.feed_mic(&tone(300.0, 0.2, 1.0));
    assert!(a.is_recording());
    let pcm = a.stop_recording();
    assert!((pcm.len() as i64 - RECORD_RATE as i64).abs() < 200, "{}", pcm.len());
    assert!(rms(&pcm) > 0.1);
    assert!(a.poll_packets().is_empty());

    a.start_recording();
    for _ in 0..32 {
        a.feed_mic(&vec![0.01; RATE as usize]);
    }
    assert_eq!(a.stop_recording().len(), 30 * RECORD_RATE as usize);
    a.start_recording();
    a.cancel_recording();
    assert!(!a.is_recording());
}

#[test]
fn works_without_any_sound_device() {
    let a = Audio::new();
    a.play_sfx("dice");
    a.voice_join();
    a.start_recording();
    a.stop_recording();
    a.voice_leave();
    while a.take_error().is_some() {}
}

#[test]
fn erzaehler_folgt_der_stimmlautstaerke_und_endet_von_selbst() {
    let audio = Audio::headless();
    // 0,5 s lauter Ton als WAV
    let mut wav = b"RIFF\0\0\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x80\xbb\0\0\0\x77\x01\0\x02\0\x10\0data".to_vec();
    wav.extend(48_000u32.to_le_bytes());
    wav.extend((0..24_000).flat_map(|i| (if (i / 100) % 2 == 0 { 9000i16 } else { -9000 }).to_le_bytes()));
    let len = (wav.len() as u32 - 8).to_le_bytes();
    wav[4..8].copy_from_slice(&len);
    let clip = std::sync::Arc::new(pnp_audio::Clip::decode(wav).unwrap());
    let loudest = |audio: &Audio| {
        let mut out = vec![0.0f32; 4_800];
        audio.render(&mut out);
        out.iter().fold(0.0f32, |m, v| m.max(v.abs()))
    };
    audio.narrate(clip.clone());
    assert!(loudest(&audio) > 0.05);
    assert!(audio.narration().is_some_and(|(at, total)| at > 0.0 && total > 0.4));
    (0..20).for_each(|_| {
        loudest(&audio);
    });
    assert_eq!(audio.narration(), None);
    audio.set_volume(pnp_audio::Bus::Voice, 0.0);
    (0..10).for_each(|_| {
        loudest(&audio);
    });
    audio.narrate(clip);
    assert!(loudest(&audio) < 0.001);
    audio.stop_narration();
    assert_eq!(audio.narration(), None);
}
