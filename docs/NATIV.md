# Native Windows-App (Rust, ohne Browser-Technik)

Eine `.exe` ohne Installer: Oberfläche (egui/eframe), Server, KI und Sprache in einem Programm.
Die Web-Version (js/, src-tauri/) bleibt als Vorlage und Spezifikation: Verhalten, Texte und Tests von dort übernehmen
(docs/ARCHITEKTUR.md beschreibt Zustand, Aktionen, Rechte, Sicht, KI-Ablauf).

## Crates (native/crates)
| Crate | Paket | Inhalt |
|---|---|---|
| `core` | `pnp-core` | Würfel, Tabellen, Zustand (serde, JSON-kompatibel zur Web-Version), Aktionen mit Rechteprüfung, Spielersicht, Sichtlinien, Story, Kartengenerator, Gelände, Regelwerke, Beispielabenteuer. Ohne GUI/IO. |
| `ai` | `pnp-ai` | llama.cpp, Modellkatalog, Download, Hardware-Empfehlung, Sprache (STT/TTS), Prompts. Ohne Tauri. |
| `net` | `pnp-net` | Server beim Host und Client. Direkt über das Internet ohne Portfreigabe (iroh, Einladung als Ticket). |
| `audio` | `pnp-audio` | Mikrofon/Ausgabe (cpal), Stimmfilter, Atmosphären, Geräusche, Sprach-Chat-Codec. |
| `app` | `pnp-app` | eframe-Oberfläche; mehrere Fenster über egui-Viewports. |

## Etappen
1. `core` + `ai` herauslösen.
2. Spielbar: hosten, beitreten, Karte, Figuren, Nebel, Chat, Würfel. Erste exe.
3. Figurenbögen, Kampf, Szenen, Story, Tabellen.
4. KI mit NPC-Gesprächen, Sprach-Chat, Verhexen, Soundboard, zweiter Bildschirm.
