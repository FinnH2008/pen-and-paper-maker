# pnp-ai

Lokale KI ohne Oberfläche (aus `src-tauri` und `js/ai/prompts.js` übernommen). Keine async-Laufzeit nötig;
was rechnet, blockiert – also von einem eigenen Thread rufen.

```rust
let ai = pnp_ai::Ai::new(models_dir)?;                  // Clone teilt Modelle und Downloads
ai.specs();  ai.models();  ai.speech_models();          // Hardware, Katalog mit Empfehlung und Stand
ai.download(id, |e| /* DownloadEvent */ {})?;           // kehrt sofort zurück; e.state: Running/Done/Cancelled/Failed
ai.cancel_download(id);  ai.delete(id)?;
ai.load("gemma4-e4b")?;  ai.unload()?;  ai.status();
let text = ai.generate("a1", Request { messages, max_tokens: 220, temperature: 0.8 }, |piece| {})?;
ai.stop("a1");                                          // generate gibt den bisherigen Text zurück
ai.transcribe(&samples_16khz_mono, "de")?;
let audio = ai.speak("Hallo!", "f1", 1.0)?;             // Audio { sample_rate, samples: f32 }; Stimmen: pnp_ai::voices()
```

`pnp_ai::prompts`: `npc_messages`, `open_talks`, `conversation`, `speaker_name`, `clean_reply`, `spoken_text`,
`memory_messages`, `log_lines`, `chunk_lines`, `summary_messages`, `combine_messages`, `gm_context`,
`writing_messages`, `story_messages`/`parse_story`, `ensemble_messages`/`parse_ensemble`, `input_budget`.
Eingaben sind eigene Strukturen (`Npc`, `PublicContext`, `Hero`, `LogEntry`, `GmContext`).
In `PublicContext` darf nur stehen, was ein Fremder am Tisch sieht.

## Bauen

Aus `native/` (dort liegt `.cargo/config.toml`). Feature `vulkan` für die GPU. Die exe (`pnp-app`) braucht dann
unter Windows eine eigene `build.rs`, weil Linker-Schalter nicht aus Bibliotheken vererbt werden:

```rust
println!("cargo:rustc-link-arg=/DELAYLOAD:vulkan-1.dll");
println!("cargo:rustc-link-arg=delayimp.lib");
```

Sonst startet sie ohne Grafiktreiber nicht. Echte Modelle: `tests/inference.rs`, `tests/speech.rs` (`--ignored`).
