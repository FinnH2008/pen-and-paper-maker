# pnp-avatar

Gemalte 2D-Charakteravatare (Ganzfigur, Papierpuppe) – vollständig per Code gezeichnet, ohne Bilddateien.

```rust
use pnp_avatar::*;

let mut a = Appearance::for_class("Waldläufer"); // oder default(), random(seed), for_race(Race::Elf)
a.set_race(Race::Zwerg);                         // Volk samt typischer Merkmale
a.dress("Paladin");                              // nur Kleidung und Ausrüstung wechseln
a.hair = Hair::Irokese;
a.hair_color = Rgb(0xb8, 0x30, 0x1c);

let bild = render(&a, 512, 768);  // Image { width, height, rgba }, ideal 2:3
let kopf = portrait(&a, 256);     // rundes Kopfbild für die Karte
let buch = bust(&a, 400);         // eckiges Brustbild für den Charakterbogen
```

`rgba` ist 8 Bit je Kanal, Alpha **nicht** vormultipliziert (`egui::ColorImage::from_rgba_unmultiplied` passt direkt).
Mit `Background::Keine` ist der Grund durchsichtig.

## Oberfläche aufbauen

`fields()` liefert alle Einstellungen, geordnet nach Reitern (`GROUPS`), mit deutschen Namen:

| `FieldKind` | Bedeutung | lesen / schreiben |
|---|---|---|
| `Choice(namen)` | Auswahlliste | `a.choice(key)` / `a.set_choice(key, index)` |
| `Color(palette)` | Farbvorschläge, jede andere Farbe geht auch | `a.color(key)` / `a.set_color(key, rgb)` |
| `Slider` | Regler 0..1 | `a.slider(key)` / `a.set_slider(key, wert)` |

Jede Auswahl gibt es auch getypt: `Hair::ALL`, `Hair::NAMES`, `hair.label()`, `Hair::from_index(i)`, `Hair::parse("Irokese")`.
Klassen mit Voreinstellung stehen in `CLASSES`; `dress` erkennt auch verwandte Namen (Kleriker, Jäger, Söldner …)
und gibt bei unbekannten Klassen `false` zurück (Reisekleidung).

## Speichern

`Appearance` ist serde-fähig, Farben stehen als `"#rrggbb"`. Fehlende Felder werden ergänzt, unbekannte
Auswahlwerte fallen auf den ersten Eintrag zurück. Alte Spielstände bleiben also lesbar.

## Aufbau

`canvas.rs` beleuchtet jede flach gefüllte Form aus ihrer eigenen Deckung (Wölbung, Pinselstruktur, Kontaktschatten).
`rig.rs` enthält Proportionen und Haltung, `wear.rs` Körper und Kleidung, `head.rs`/`hair.rs` Kopf und Haare,
`back.rs` Flügel, Schwanz und Umhang, `item.rs` Gegenstände, `scene.rs` Hintergrund, Aura und Zusammenbau.

Neue Auswahl ergänzen: Eintrag in `appearance.rs`, danach zeigt der Compiler jede Stelle, die ihn zeichnen muss.

## Kontaktbögen

```
cargo run --release -p pnp-avatar --example kontaktbogen -- klassen bogen.png
```

Arten: `klassen`, `voelker`, `zufall`, `koepfe`, `kkoepfe`, `vkoepfe`, `tempo`, `gross` oder ein Feldschlüssel wie `outfit`.

## Tempo

Große Teile werden auf mehrere Kerne verteilt, die letzten vier Hintergründe zwischengespeichert.
`… -- tempo` misst alle Klassen bei 512 × 768.
