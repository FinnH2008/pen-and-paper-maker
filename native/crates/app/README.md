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
Eigene Dauerbewegungen müssen `kit.reduced()` abfragen und nur mit `request_repaint_after` laufen, wenn das Fenster
den Fokus hat.

**Würfel:** `dice3d` rechnet W4 bis W20, W100 (zwei W10) und Fate-Würfel als beleuchtete Körper mit gravierten Ziffern.
Das Ergebnis kommt immer aus `pnp-core`; `Die::new(seiten, wert)` dreht den Körper so, dass es vorn liegt. Andere
Seitenzahlen nehmen den nächstliegenden Körper.

**Bilder:** aus `assets/ui` (siehe dort). `picture(name)` lädt eins; Rahmen und Flächen ohne Datei rechnet `forge`.
