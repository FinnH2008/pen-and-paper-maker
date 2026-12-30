# pnp-ai

Lokale KI ohne Oberfläche (aus `src-tauri` und `js/ai/prompts.js` übernommen). Keine async-Laufzeit nötig;
was rechnet, blockiert – also von einem eigenen Thread rufen.

```rust
let ai = pnp_ai::Ai::new(models_dir)?;                  // Clone teilt Modelle und Downloads
ai.specs();  ai.models();  ai.speech_models();          // Hardware, Katalog mit Empfehlung und Stand
ai.download(id, |e| /* DownloadEvent */ {})?;           // kehrt sofort zurück; e.state: Running/Done/Cancelled/Failed
ai.cancel_download(id);  ai.delete(id)?;
ai.load("gemma4-e4b")?;  ai.load_with("gemma4-e4b", Some(65_536))?;  ai.unload()?;  ai.status();
let request = Request { messages, max_tokens: 220, temperature: 0.8, followup: false };
let text = ai.generate("a1", request, |piece| {})?;     // generate_with(…, cancel, …): Abbruch-Schalter des Aufrufers
ai.stop("a1");                                          // generate gibt den bisherigen Text zurück
ai.transcribe(&samples_16khz_mono, "de")?;
let audio = ai.speak("Hallo!", "f1", 1.0)?;             // Audio { sample_rate, samples: f32 }; Stimmen: pnp_ai::voices()
```

`pnp_ai::prompts`: `npc_messages`, `open_talks`, `conversation`, `speaker_name`, `clean_reply`, `spoken_text`,
`memory_messages`, `log_lines`, `chunk_lines`, `summary_messages`, `combine_messages`, `gm_context`,
`writing_messages`, `story_messages`/`parse_story`, `ensemble_messages`/`parse_ensemble`, `input_budget`,
`ReplyStream` (fertige Sätze, während die Antwort entsteht), `breaks_character`.
Eingaben sind eigene Strukturen (`Npc`, `PublicContext`, `Hero`, `LogEntry`, `GmContext`).
In `PublicContext` darf nur stehen, was ein Fremder am Tisch sieht.

## Storys und Szenen

Reine Funktionen plus zwei Treiber, die das Modell über eine Closure rufen (also ohne Modell testbar):

```rust
let ask = |messages, max_tokens| ai.generate("story", Request { messages, max_tokens, temperature: 0.8, followup: false }, |_| {});
let progress = |step, of, what: &str| true; // false bricht ab; dazu ai.stop("story")
let req = AdventureRequest { topic, nodes: 6, context, skills }; // skills: (Name, Würfelformel) aus dem Regelwerk
let story: Adventure = pnp_ai::prompts::write_adventure(&req, ask, progress)?; // 1 + n Aufrufe
let spec: SceneSpec = pnp_ai::prompts::write_scene(wish, &context, ask, progress)?; // 2 Aufrufe
```

Umsetzen mit pnp-core (macht die App):
- `NodeDraft.key`/`ChoiceDraft.to`/`CheckDraft.fail` sind Nummern ab 1 → Knoten-ids; `check` → `Check { formula, dc, fail }`.
- `handouts` → Handout plus `Fx::Handout`, `items` → `Fx::Item`, `npcs` → Figur mit `Ai`-Feldern, `place` → Wunsch für `write_scene`.
- `SceneSpec.kind/theme/w/h` → `mapgen::generate_map`; `tint`/`weather` → Szene; `objects`/`chests`/`monsters`/`npcs` → Token
  auf begehbare Felder (vorzugsweise in `GeneratedMap.rooms`). `art` ist leer, wenn es kein Bild gibt.

## Zwischenstände

Auf dem Prozessor ist das Lesen der Anfrage das Teure (E4B auf 4 Kernen: rund 20 Tokens je Sekunde). Die Engine
behält deshalb den gemeinsamen Anfang im Cache und legt zusätzlich Stände an zwei Stellen beiseite: nach der
System-Nachricht und vor der neuesten Nachricht. Kommt dazwischen etwas anderes dran, wird der passende Stand
zurückgeholt. Deshalb gehört Unveränderliches nach vorn und alles, was sich ständig ändert, in die letzte
Nachricht. `followup` markiert Nachfragen zum selben Gespräch, die keinen eigenen Stand brauchen.

## Kontext, Figuren, Warteschlange

`ai.load(id)` wählt den Kontext passend zum Rechner (E4B auf 12 GB: 32k mit vollem Cache), `ai.load_with(id, Some(ctx))`
eine der `ModelInfo::ctx_options` (E2B/E4B bis 128k; die Speicherschätzungen dahinter sind nicht nachgemessen).
Empfohlen wird höchstens E4B.

- Gedächtnis: `NpcMemory` je Figur (`from_text`/`to_text`; per `set` in `Ai.memory` speichern, `npc.memory` kürzt
  auf 4000 Zeichen). Antwort: `remembering_messages(profile, public, &memory, said, ctx, max_tokens)` → `generate` →
  `memory.remember(name, said)` (`said.place = situation(profile, public)`, damit die Lage nur bei Änderungen neu
  in der Anfrage steht). Danach im Leerlauf: `if let Some(key) = memory.due(ctx)` →
  `condense_messages` → `generate` → `apply_condensed`. Geflüster bleibt beim Gedächtnis dieser Person.
- Figur erfinden: `create_npc_messages(wish, context, others)` → `parse_npc_creation(text, &vergebene_stimmen)`;
  für Figuren aus Story/Szene `pick_voice`. `VoiceChoice`: `voice` und `speed` für `ai.speak`, `fx` für pnp-audio.
- `queue::ReplyQueue`: nur eine NPC-Antwort zur Zeit; `finish` erst nach dem Vorlesen aufrufen.

## Bauen

Aus `native/` (dort liegt `.cargo/config.toml`). Feature `vulkan` für die GPU. Die exe (`pnp-app`) braucht dann
unter Windows eine eigene `build.rs`, weil Linker-Schalter nicht aus Bibliotheken vererbt werden:

```rust
println!("cargo:rustc-link-arg=/DELAYLOAD:vulkan-1.dll");
println!("cargo:rustc-link-arg=delayimp.lib");
```

Sonst startet sie ohne Grafiktreiber nicht. Echte Modelle: `tests/inference.rs`, `tests/speech.rs` (`--ignored`).

## Windows-Build auf GitHub (MSVC)

`.github/workflows/windows.yml` erledigt das inzwischen (Vorlage war `web-app.yml`):

1. In der App: `[target.'cfg(windows)'.dependencies] pnp-ai = { path = "../ai", features = ["vulkan"] }`
   (so braucht kein `cargo`-Aufruf `--features`, und llama.cpp wird nicht doppelt gebaut), und in `build.rs`
   unter Windows die zwei Linker-Schalter von oben.
2. Im Job: `timeout-minutes: 120`; `env` mit `VULKAN_VERSION: 1.4.357.0`, `SHERPA_VERSION: 2.0.4`
   (wie in `native/Cargo.lock`) und `SHERPA_SHA256` wie in `web-app.yml`. `CARGO_TARGET_DIR: C:\t` bleibt.
3. Vor „App bauen“ die Schritte „Vulkan-SDK installieren“ (setzt `VULKAN_SDK` und `PATH`) und
   „Bibliotheken für Sprache laden und prüfen“ (setzt `SHERPA_ONNX_ARCHIVE_DIR`) unverändert übernehmen.
4. `native/Cargo.lock` mit der neuen Abhängigkeit einchecken, sonst scheitert `--locked`.

`native/.cargo/config.toml` (statische CRT, AVX2) passt bereits zu den `MT`-Bibliotheken von sherpa-onnx.
CMake und MSVC bringt `windows-latest` mit. `pnp-ai` nicht in den Testschritt aufnehmen: Dessen Testprogramme haben
kein Delay-Load und starten ohne `vulkan-1.dll` nicht; die Tests laufen unter Linux.
