# PenAndPaper – native App

Rust-Programm mit [egui](https://docs.rs/egui) (OpenGL), ohne Browser. Spielregeln, Speicherformat und Netz liegen in
`../core` und `../net`, hier ist die Oberfläche.

```
cargo run --release -p pnp-app                 # starten
cargo run --release -p pnp-app -- --lokal --demo --daten /tmp/x   # Beispielabenteuer ohne Internet
cargo test -p pnp-app && cargo clippy -p pnp-app
cargo build --release -p pnp-app --target x86_64-pc-windows-gnu   # PenAndPaper.exe
SCHMIEDE=/tmp/bilder cargo test -p pnp-app bilder   # alle gerechneten Rahmen und Würfel als PNG ansehen
PNP_OHNE_GRAFIKEN=1 cargo run -p pnp-app            # Fassung ohne assets/ui prüfen
```

## Reiter (`src/ui/`)

Jeder Reiter der Seitenleiste hat seine eigene Datei und ist in `ui/table.rs` (`Tab`, `TABS`) schon eingehängt;
wer einen baut, ändert nur diese Datei.

| Datei | Reiter | Stand |
|---|---|---|
| `chat.rs` | Chat und Würfel | fertig |
| `figuren.rs` | Figuren | Übernehmen, Anlegen, Aufstellen |
| `kampf.rs`, `story.rs`, `ki.rs`, `stimmen.rs` | Kampf, Story, KI, Stimmen | leer |
| `tabletop.rs` | Tisch | Einladung, Regeln, Szene, Darstellung |

Signatur: `ui(&mut self, ui, shell, session, view, out)`. `session.state` lesen (beim Mitspieler ist es schon die
gefilterte Sicht), `view` ist die angeschaute Szene, Aktionen als `json!({"type": …})` in `out` legen. Ereignisse
(Würfel, Ping, Handzettel …) kommen in `Table::event` an. Kisten: `Token.loot`, Aktionen `loot.*` (README von core).

## Ansichten und Fenster

Drei Ansichten (`ui/fenster.rs`, `Stage`): Spielen, Vorbereiten, Welt. Jeder Bereich ist ein `Panel` und läuft in der
Seitenleiste oder als eigenes Fenster (immediate viewport); Lage in `einstellungen.json` (`layout`). Ein neuer Bereich:
`Panel` ergänzen, in `Stage::tabs` eintragen, in `Table::panel` zeichnen. Spielersicht (`ui/spielersicht.rs`) zeigt nur
`view_for`. Private Notizen: `notizen/` im Datenordner. Einstellungsmenü: `ui/einstellungen.rs`, Werte in `settings.rs`.

## Items, Bilder, Zeichnen

- `map/menu.rs`: Rechtsklick-Menü. Nur Einträge zeigen, die jetzt wirken; was ein Fenster braucht, geht als
  `map::Request` an `ui/dialoge.rs`.
- `ui/schatz.rs` (Vorrat, Vorschläge, Inventar), `ui/kiste.rs`, `ui/zeichnen.rs`, `map/sketch.rs` (Stift auf der Karte).
- Eigene Bilder heißen `up:<sha256>` (`assets.rs`, zuschneiden in `ui/bild.rs`). Ablegen mit `art.assets.add(png)`;
  `session.rs` lädt sie vor der Aktion hoch und liefert nur, was in der Sicht des Fragenden vorkommt.

## Flüssig bleiben

- Dauerbewegung ruft `design::keep_moving(ctx)` auf (Bildschirmtakt), nie `request_repaint_after(33)`: das ruckelt.
- Nichts Teures je Bild: keine Körper rechnen, Bilder dekodieren oder Texturen neu anlegen; zwischenspeichern oder
  auf einem Nebenfaden vorab rechnen (`design/spin.rs`).
- Messen: `--zeiten DATEI` schreibt je Bild „Abstand · Oberfläche · samt Zeichnen“ in Millisekunden.

## Schriftrolle (`src/sheet/`)

Charaktererstellung und Bogen auf Pergament. Gespeichert in `Char.sheet` (Bauplan, Spielstand, eigene Inhalte, Anträge);
Entscheidungen der Spielleitung stehen in `Char.grants`, die Spieler nicht beschreiben können. Porträts sind
Kennungen `av:<Aussehen>`, jeder Rechner malt sie selbst. Regeln kommen aus `pnp-rules`, Bilder aus `pnp-avatar`.

## Design-System (`src/design/`)

Neue Fenster nehmen nur diese Bausteine, keine nackten egui-Widgets. Farben und Schriften stehen in `src/theme.rs`
(`head()` Überschrift, `bold()` Knöpfe, `body()` Text), Symbole zeichnet `shell.art` (`Art`).

```rust
use crate::design::{self, btn};

// Fenster mit Rahmen, Banner und Abdunkelung; false = Esc oder Klick daneben
let offen = design::window(ctx, "kampf", 480.0, "Kampf", |ui| {
    design::tabs(ui, &mut shell.art, &mut self.reiter, &[(Reiter::Liste, "Reihenfolge", "crossed-swords", 0)]);
    design::slide_in(ui, self.reiter, vec2(30.0, 0.0), |ui| {       // Inhalt gleitet beim Wechsel herein
        design::section(ui, "Beteiligte");
        design::card(ui, &figur.id, farbe, dran, |ui| { /* Zeile */ });
        design::field(ui, design::input(&mut self.name, "Name"));
        if btn("Runde beginnen").icon("crossed-swords").primary().show(ui, &mut shell.art).clicked() { /* … */ }
    });
});
```

| Baustein | Wofür |
|---|---|
| `btn(text)` | Knopf. `.icon(name)` `.primary()` `.danger()` `.ghost()` `.small()` `.big()` `.wide()` `.on(bool)` `.enabled(bool)` `.tip(text)`, dann `.show(ui, art)` |
| `window`, `frame`, `rail` | Dialog, schwebende Tafel auf der Karte, Seitenleiste |
| `tabs`, `segmented` | Reiter mit Zähler, kleine Umschalter |
| `field` + `input`, `combo`, `toggle`, `slider`, `swatches` | Eingaben |
| `section`, `label`, `hint`, `divider` | Überschrift, Feldname, Hinweis, Zierlinie |
| `card`, `bar`, `portrait`, `gem`, `badge` | Listenkarte, Balken mit Nachlauf, gerahmtes Bild, Edelstein, Zähler |
| `parchment`, `panel`, `gradient`, `inner_shadow` | Flächen als `Shape` zum Selberzeichnen |
| `tip`, `toasts` | Tooltip, Meldungen (über `shell.toasts.info/error`) |
| `die_button`, `Kit::die_icon`, `roll::RollShow` | Würfelknopf, Würfelbild, rollender Wurf |

**Bewegung:** `soft(ctx, id, an, sek)` (weiches An/Aus), `glide` (Zahl folgt), `appear` (0→1 beim Erscheinen),
`Gate` (Tor zwischen Bildschirmen), `kit(ctx).sparks/dust/flash/fog/embers/rays/shine` (Licht und Teilchen).
Alle Helfer fordern neue Bilder nur an, solange sich etwas bewegt, und stehen bei „Weniger Animationen“ sofort am Ziel.
Eigene Dauerbewegungen müssen `kit.reduced()` abfragen und `keep_moving` benutzen (ruht im Hintergrundfenster).

**Würfel:** `dice3d` rechnet W4 bis W20, W100 (zwei W10) und Fate-Würfel als beleuchtete Körper mit gravierten Ziffern.
Das Ergebnis kommt immer aus `pnp-core`; `Die::new(seiten, wert)` dreht den Körper so, dass es vorn liegt. Andere
Seitenzahlen nehmen den nächstliegenden Körper.

**Bilder:** aus `assets/ui` (siehe dort). `picture(name)` lädt eins; Rahmen und Flächen ohne Datei rechnet `forge`.
