# Grafiken der nativen App

Alle Dateien hier werden beim Bauen in `PenAndPaper.exe` eingebettet. Fehlt eine, zeichnet das Programm den Teil selbst.
Zum Ausprobieren ohne Neubau: Ordner `assets/ui/` mit geänderten Dateien **neben die exe** legen, er hat Vorrang.
Es zählt der Name ohne Endung; `.png` und `.jpg` gehen beide (Durchsichtiges nur als PNG).

## Rahmen und Zierrat (PNG mit Durchsichtigkeit)

| Datei | Größe | Verwendung | Aufteilung |
|---|---|---|---|
| `rahmen_fenster` | 512×512 | Fenster, Tafeln, Listen, Kartenrand | 9 Teile, Ecken 136 px, Mitte frei |
| `rahmen_knopf` | 444×96 | Knöpfe, Würfelteller | 9 Teile, Ecken 30 px, Mitte frei |
| `rahmen_leiste` | 401×1024 | Seitenleiste rechts | Giebel x 98–303 und Querbalken y 118–147 fest, Schienen (34 px) gekachelt, Fußbalken y 903–933 |
| `rahmen_portraet` | 384×384 | Porträts | quadratisch, Schiene 59 px |
| `trenner` | 1024×79 | Trennlinien | im Seitenverhältnis |
| `reiter` | 342×96 | Reiter Chat/Figuren/Tisch | im Seitenverhältnis |
| `banner` | 1024×250 | Fensterüberschriften | Enden je 130 px fest, Tuch dazwischen dehnbar |
| `siegel` | 256×256 | Volltreffer, Meldungen | |
| `logo` | 512×512 | Startbildschirm, Tor, Fenstersymbol | Symbol der exe: `native/crates/app/assets/app.ico` (daraus erzeugt) |

Rahmen werden nie verzerrt: Ecken bleiben ganz, nur gerade Stücke werden gestreckt. Neue Fassungen sollten dieselben
Maße und Aufteilungen haben; sonst die Zahlen in `design/mod.rs` und `design/widgets.rs` (`rail`) anpassen.

## Flächen und Bilder (JPG)

| Datei | Verwendung |
|---|---|
| `titelbild` | Startbildschirm (Laterne bei 57 % / 79 % flackert) |
| `titelbild_beitreten` | „Mitspielen“ und Warten auf den Tisch |
| `glockenturm` | Karte des Beispielabenteuers |
| `hintergrund` | Leder in Fenstern und Seitenleiste, nahtlos |
| `holztisch` | Tisch um die Karte, Kopfleiste, Würfelteller, nahtlos |
| `pergament` | Erzähltexte, Wurfergebnis, Meldungen |
| `wuerfel` | Maserung der Würfel, wird in der Spielerfarbe eingefärbt |

## Figurenbilder: `portraits/`

Quadratische JPG, Kennung in Figuren `ui:portraits/<name>`. Wählbar sind die acht in `ui/figures.rs` (`PAINTED`).

## Kartenobjekte: `props/`

Freigestellte PNG, 256×256, von oben gesehen, ohne eigenen Schlagschatten. `map.json` ordnet Symbol-Kennungen
(`gi:barrel`, `em:fire`, …) einer Datei zu: Auf der Karte wird dann das Bild gezeichnet, die Spielstände bleiben gleich.
Alle Objekte stehen der Spielleitung per Rechtsklick auf die Karte unter „Gegenstand hinstellen“ zur Verfügung
(Kennung `ui:props/<name>`, Liste `PROPS` in `art.rs`, dort auch die Größen).
