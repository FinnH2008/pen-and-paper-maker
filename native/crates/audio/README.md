# pnp-audio

Alles Hörbare der nativen App: Ausgabe und Mikrofon (cpal), zehn Stimmfilter, 13 Atmosphären und
32 Geräusche (berechnet, keine Dateien), eigene Tondateien, NPC-Stimmen, Sprachaufnahme und Sprach-Chat.
Ohne Oberfläche und ohne Netz; synchron, `Audio` ist `Clone + Send + Sync`.

```rust
let audio = pnp_audio::Audio::new();                  // ohne Gerät: Audio::headless() + render()/feed_mic()
if let Some(text) = audio.take_error() { /* Toast */ } // regelmäßig abfragen (Geräte werden neu geöffnet)

// Mischpult: Bus::{Master, Ambience, Effects, Music, Voice}, 0..1
audio.set_volume(Bus::Music, 0.7);
audio.apply_ambiences([("rain", 0.6), ("fire", 0.3)]); // state.audio.amb; oder set_ambience(id, v)
audio.play_sfx("thunder");                             // Listen: AMBIENCES, SFX, VOICE_FX
audio.stop_sounds();                                   // Geräusche, Dateien, NPC-Stimmen

audio.stop_effects();                                  // nur Geräusche und Dateien, Stimmen reden weiter
// set_music mit neuer id und stop_music blenden das alte Stück aus (Überblenden)

// Eigene Dateien (wav, mp3, ogg/vorbis, flac, m4a/aac; max. 20 min). decode nicht im GUI-Thread.
let clip = Arc::new(Clip::decode(bytes)?);
audio.play_clip(clip.clone(), 1.0);                    // Soundboard
audio.set_music(asset_id, clip, vol, looped, position_secs);  // music_id(), pause_music(), stop_music()

// NPC-Stimme (pnp-ai liefert f32 mono); nacheinander
audio.play_speech(&samples, sample_rate, "ghost");     // stop_speech(), speech_playing()

// Erzähler (Einführung): eine Aufnahme, Lautstärke „Stimmen“, dämpft Musik und Atmosphäre
audio.narrate(clip); audio.stop_narration(); audio.narration(); // Some((gespielt, gesamt)) in Sekunden

// Sprach-Chat
audio.set_own_id(pid);                                 // Spielleitung z. B. "gm"
audio.set_packet_sink(move |p| client.send_voice(&p)); // oder audio.poll_packets()
audio.voice_join();                                    // öffnet das Mikrofon; voice_leave()
audio.receive(&from, &data);                           // Voice-Ereignis von pnp-net (leer = "gm" einsetzen)
audio.set_muted(b); audio.set_deafened(b);
audio.set_gate(0.008);                                 // Schwelle fürs offene Mikrofon; clear_packet_sink()
audio.set_peer_volume(&pid, 1.5);                      // 0..2
audio.set_voice_effects([("p1", "hex")]);              // voiceFx aus der Sicht; Filter beim Empfänger
audio.remove_peer(&pid);                               // wenn jemand aus vc verschwindet
let talking = audio.speaking();                        // BTreeSet<String>; audio.mic_level()

// Aufnahme für die Spracherkennung (Taste halten), 16 kHz mono f32, max. 30 s
audio.start_recording();
let pcm = audio.stop_recording();                      // cancel_recording(); direkt an ai.transcribe
```

## Technik
- Intern 48 kHz; andere Geräteraten werden umgerechnet.
- Sprach-Pakete: Opus (`unsafe-libopus`, reines Rust, daher problemlos cross-kompilierbar), 20 ms, 32 kbit/s mit
  Fehlerschutz, `[Version, Folgenummer u16, Daten]`, meist unter 150 Bytes. Sprechpausen werden nicht gesendet.
  Empfang mit Jitter-Puffer (60–200 ms), Fehlerschutz und Verlustüberbrückung.
- Mikrofon: RNNoise-Rauschunterdrückung (`nnnoiseless`, abschaltbar), Pausenschwelle, Pegelausgleich.
- **Keine Echounterdrückung** (anders als im Browser): Beim Sprach-Chat Kopfhörer benutzen.
- Nachhall ist rückgekoppelt statt gefaltet; die Klänge entsprechen der Web-Version, sind aber nicht bitgleich.

## Bauen und testen
Linux braucht die ALSA-Entwicklerdateien (`apt install libasound2-dev`), Windows nichts.
`cargo test -p pnp-audio` läuft ohne Soundgerät.
