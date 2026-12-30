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
| `figuren.rs` | Figuren | Übernehmen, Anlegen, Aufstellen; sprechende Figuren (`npc.rs`) |
| `story.rs`, `ki.rs` | Story, KI | fertig (nur Spielleitung) |
| `kampf.rs`, `stimmen.rs` | Kampf (Zielwahl und Effekte: `map/effects.rs`), Stimmen | fertig |
| `tabletop.rs` | Tisch | Einladung, Regeln, Szene, Darstellung |

Signatur: `ui(&mut self, ui, shell, session, view, out)`. `session.state` lesen (beim Mitspieler ist es schon die
gefilterte Sicht), `view` ist die angeschaute Szene, Aktionen als `json!({"type": …})` in `out` legen. Ereignisse
(Würfel, Ping, Handzettel …) kommen in `Table::event` an. Kisten: `Token.loot`, Aktionen `loot.*` (README von core).

## Händler

`ui/laden.rs` (Ladenansicht), Daten und Spielersicht `pnp_core::shop`, gerechnet in `pnp_rules::shop` (`shop.*`):
Zugang daneben stehend oder von der Spielleitung für alle geöffnet; Kaufen, Verkaufen (halber Grundpreis), Feilschen
als Probe. Rechtsklick „Händler hinstellen“ / „Laden einrichten“; Kartengenerator und KI-Szenenbau setzen in etwa
8 von 10 Dörfern und Stadtvierteln welche.

## Handouts, Logbuch, Zufall, Regeln

`ui/handouts.rs` (Blätter mit Bild, je Person aufdecken, Entroll-Animation), `ui/logbuch.rs` (Aufgaben und
gemeinsames Logbuch), `ui/tafeln.rs` (Zufallstabellen, nur Spielleitung), `ui/regeln.rs` (Nachschlagewerk zu
`pnp-rules`; Gegner nur für die Spielleitung).

## Einführung, Hinweise, Schnellstart

`ui/fuehrung.rs` erzählt beim ersten Start, was Pen & Paper ist, und führt am Tisch durch die Oberfläche (eigene Tour
für Spielleitung und Spieler); wiederholbar über das Buch auf der Startseite und Einstellungen → Hilfe. Bereiche melden
sich beim Zeichnen mit `fuehrung::mark(ctx, name, rect)`; `ui/table_fuehrung.rs` schlägt den passenden Reiter auf und
sammelt die Anlässe für `ui/tipps.rs` (jeder Hinweis einmal). `sheet/quick.rs` ist der Schnellstart der Schriftrolle.

Texte: `assets/stimme/sprechertexte.txt`, je Abschnitt eine Aufnahme `assets/stimme/<id>.ogg`. **KI-Stimme**: Supertonic 3
(Supertone, OpenRAIL-M), Stimme `m2`, 24 Rechenschritte, je Satz erzeugt, Tonhöhe 0,89 und Tempo 0,89, dann Wärme,
sanfte Verdichtung, leichter Hall, −18 LUFS, Vorbis 32 kHz mono. Aussprache per Rückerkennung (Parakeet) geprüft.
Ändert sich ein Text, muss die Aufnahme neu erzeugt werden. Neben der exe ersetzen `stimme/<id>.{wav,mp3,ogg,flac,m4a}`
die eingebauten Aufnahmen (und `stimme/sprechertexte.txt` die Untertitel).

## Fallen

„Als Falle einrichten“ (Rechtsklick, `probe.lock`): Eine verborgene Falle löst aus, wenn eine Heldenfigur per
`token.move` ihr Feld betritt (`pnp_rules::trap`). Die Bewegung endet dort; dann wirken Schaden und Zustand, auf
Wunsch erst nach einem Rettungswurf als Probe. Sichtbare (entdeckte) Fallen lösen nicht aus, nur die Warnung im
Chat; je Falle lässt sich das Auslösen abschalten.

## Sprach-Chat (`src/voice.rs`, `ui/stimmen.rs`)

`Session::link_voice` verbindet Mikrofon → Netz und Netz → Lautsprecher an der Oberfläche vorbei; `Voice::tick` stellt
einmal je Bild Beitritt, Sprechtaste, Schwelle, Lautstärken und Stimmfilter nach. Der Host verteilt, den Absender
setzt er aus der Verbindung ein. Stimmzauber (`voice.fx` mit `secs`, Zauberwirkung „Verhexen“) wirken beim Empfänger
und laufen beim Host ab. Beim Reden mit einer Figur hören die anderen mit (außer bei „Leise“).

## Ansichten und Fenster

Drei Ansichten (`ui/fenster.rs`, `Stage`): Spielen, Vorbereiten, Welt. Jeder Bereich ist ein `Panel` und läuft in der
Seitenleiste oder als eigenes Fenster (immediate viewport); Lage in `einstellungen.json` (`layout`). Ein neuer Bereich:
`Panel` ergänzen, in `Stage::tabs` eintragen, in `Table::panel` zeichnen. Spielersicht (`ui/spielersicht.rs`) zeigt nur
`view_for`. Private Notizen: `notizen/` im Datenordner. Einstellungsmenü: `ui/einstellungen.rs`, Werte in `settings.rs`.

## Welt (Atlas)

`ui/welt.rs` (Kacheln, Wege, Suche; nur Sichtbares wird gezeichnet, Miniaturen zwischengespeichert), `ui/wege.rs`
(Weg- und Nachbarkarten-Fenster, Hinweis auf der Karte), `map/exits.rs` (Ausgänge auf der Karte). Spieler sehen den
Atlas erst mit `world.show` und nur `state.world.places`.

## Klang (`src/sound/`, `ui/klang.rs`)

Alle hören dasselbe, weil der Host nur Befehle schickt (`sfx`, `board.play`, `audio.amb`, `audio.music`) und jeder selbst
abspielt: `sound::Player` folgt Spielstand und Ereignissen, `cues.rs` ordnet Kampf- und Zaubereffekten Geräusche zu.
Ein Audio-Ausgang für alles: `shell.audio` (auch NPC-Stimmen und Sprach-Chat). Eigene Dateien (`snd-<sha256>`, höchstens
12 MB, `<daten>/klaenge`) holt sich ein Mitspieler beim ersten Abspielen; vorher gibt der Host sie nicht heraus.
Das Soundboard (Knopf in der Kopfzeile, ablösbar) legt Klänge auf die Tasten 1–9 (`board`, `n` = Ziffer) und merkt
je Szene Atmosphäre und Musik.

## Items, Bilder, Zeichnen

- `map/menu.rs`: Rechtsklick-Menü. Nur Einträge zeigen, die jetzt wirken; was ein Fenster braucht, geht als
  `map::Request` an `ui/dialoge.rs`.
- `ui/schatz.rs` (Vorrat, Vorschläge, Inventar), `ui/kiste.rs`, `ui/zeichnen.rs`, `map/sketch.rs` (Stift auf der Karte).
- Eigene Bilder heißen `up:<sha256>` (`assets.rs`, zuschneiden in `ui/bild.rs`). Ablegen mit `art.assets.add(png)`;
  `session.rs` lädt sie vor der Aktion hoch und liefert nur, was in der Sicht des Fragenden vorkommt.

## KI und Gespräche (`src/ki/`)

Cargo-Feature `ki` (Standard an) bindet `pnp-ai` ein, unter Windows mit Vulkan (MSVC, `build.rs` lädt
`vulkan-1.dll` verzögert). `--no-default-features` baut ohne (auch mit dem GNU-Ziel). Alles rechnet beim Host auf
den Fäden in `motor.rs`; die Oberfläche redet nur mit `ki::Ki` (`shell.ki`). Modelle: `%LOCALAPPDATA%\PenAndPaper\modelle`
bzw. `<daten>/modelle`. `hall.rs` + `floor.rs`: Rederecht je Figur, eine Antwort zur Zeit; Mitspieler schicken
Aufnahmen als Blob (`session.rs`), die Stimme der Figur geht als Blob zurück, der Stand als `{"t":"ki"}`.
`draft.rs` macht aus KI-Entwürfen Aktionen. `ui/gespraech.rs` Gesprächsfenster, `ui/erzaehlt.rs` Story-Karte und
Handzettel der Mitspieler. Ganzer Weg mit echten Modellen: `ki/echt.rs` (`--ignored`).

## Freie Spieleraktionen

„Was tut deine Figur?“ (`ui/vorhaben.rs`) legt ein Vorhaben an (`wish.*`, `pnp-core::wish`, `rules/src/wish.rs`).
`ki/desk.rs` hält beim Host je Vorhaben eine Karte: erst `wish::guess` (Stichwörter), dann der Vorschlag des Modells
(`prompts/wish.rs`). Folgen wählt man nur aus `ki::wish::offer`; `resolve` prüft sie beim Eintreten erneut und baut
daraus gewöhnliche Aktionen. Nach dem Wurf (Probe mit `once`, kein zweiter Versuch) folgt `wish.done` mit der
Erzählung. Die KI-Probe mit echtem Modell: `ki/echt.rs`, `echte_vorhaben`.

## Lebendige Welt

`ki/life.rs` läuft beim Host mit (alle 400 ms aus `hall.rs`, ohne Modell, mit Uhr und Zufall von außen, daher prüfbar:
`life_tests.rs`): NPCs streifen um ihren Platz, schauen zur Gruppe, rufen ihr etwas zu und reagieren auf Waffe,
Diebstahl, Kampf und Verletzte. Grenzen stehen als Konstanten oben in der Datei. `ki/life_data.rs` legt Zurufe und
Tagesablauf, Vertrauen und Schalter in `extra` ab (alte Spielstände laden, Spieler-Sichten enthalten nichts davon) und
hat die handgeschriebenen Vorgaben. Eigene Zurufe schreibt das Modell einmal je Figur (`ki/scribe.rs`,
`prompts/life.rs`); echt geprüft mit `ki/echt.rs`, `echte_zurufe`. Sprechblasen und Blicke gehen als `{"t":"ki"}`
an jeden Mitspieler einzeln, gefiltert auf die Figuren in seiner Sicht.

## Szenen zu Story-Abschnitten

`ui/story_szenen.rs` (Knöpfe, Vorschau, „Alle Szenen erstellen“, `tick` in jedem Bild) und `ki/story_scenes.rs` (ohne
Modell prüfbar). `fit` richtet jeden Entwurf – vom Modell oder aus Stichworten (`from_keywords`) – an der Eingabe aus:
genannter Ort, Gegner und Boss kommen vor (Boss am fernsten Ende), Kisten nur mit Pool-Items, Gegner mit Werten aus
dem Bestiarium und auf die Gruppe zugeschnitten. `accept` verknüpft Abschnitt und Szene, ordnet sie im Atlas in
Story-Reihenfolge und legt Wege an, ohne die Szene zu aktivieren. Neue Figuren tragen `ort` (Szene): `view_for` zeigt
sie erst, wenn die Gruppe dort war. Im KI-Reiter zählt die eigene Eingabe; Story nur mit „Bezug zur Story“.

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
