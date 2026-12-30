# KI im Spiel: Konzept (30.12.)

Grundsatz: **Das Modell entscheidet Absichten, die Spiellogik führt sie aus.** Ein kleines lokales Modell
bekommt kleine, klare Aufgaben und wählt aus angebotenen Möglichkeiten; Wege, Regeln, Würfel und Grenzen
rechnet das Programm. Die Spielleitung behält das letzte Wort.

## 1. NPCs handeln (eingebaut)
Ortskontext, eigenes Ziel, Aktionen aus dem Gespräch (Quest, geben/nehmen, Laden, Probe, Kampf),
sichtbare Bewegung (gehen zu, folgen, fliehen, verstecken, Tür öffnen), Gefühlsanzeigen.
Karten, Auswahlfelder, Gefühlsblasen und das Gleiten der Figuren sind mit Beispieldaten am Bildschirm geprüft.

## 2. Freie Spieleraktionen (eingebaut)
Unten auf der Karte steht „Was tut deine Figur?“ (Spielleitung: Knopf „Aktion“), dazu im Rechtsklick-Menü
„Hier etwas tun …“; mit Spracherkennung auch gesprochen. Die Spielleitung bekommt eine Karte mit Probe,
Schwierigkeit und den Folgen bei Erfolg und Fehlschlag: **Annehmen · Ändern · Verwerfen**. Die Person würfelt
wie gewohnt (kein zweiter Versuch), das Spiel wendet die Folgen an und erzählt, was geschah – als Einblendung,
im Chat und vorgelesen (abschaltbar mit der Erzählerstimme).

- Folgen kommen nur aus dem Angebot des Spiels (`ki/wish.rs`): Tür oder Kiste auf, hindurch/hingehen,
  verstecken, Lärm, ablenken, fliehen, Haltung, Schaden/Heilung in festen Würfeln, Zustände, nehmen/geben,
  entdecken, aufdecken, Handout, Kampf. Beim Eintreten wird jede noch einmal geprüft.
- Die KI sieht nur, was die Spieler sehen; Verstecktes und Handouts nennt ihr niemand.
- Die KI schreibt keine Erzählsätze mehr: Erzählt wird aus dem, was wirklich eingetreten ist („Die Probe von Rika
  gelingt. Die Tür ist offen.“). Eigene Sätze kann die Spielleitung auf der Karte eintragen.
- Ohne Modell (oder solange es rechnet) steht sofort ein Vorschlag nach Stichwörtern da.
- Mit E4B erprobt: Proben passen fast immer. Schwächen: Das Ziel wird aus dem Text erraten (die Spielleitung
  kann es ändern), die Erzählung ist knapp und nüchtern, und ohne Grafikkarte (4 Kerne) dauert ein Vorschlag
  17–30 s, der erste nach dem Laden gut 60 s. Mit Grafikkarte noch nicht gemessen.
- Noch offen: Probe aller Stimmen mit echtem Mikrofon und Vorlesen mit dem Sprachmodell.

## 3. Lebendige Welt, ohne ständig zu rechnen (eingebaut)
NPCs der aktiven Szene streifen um ihren Platz und ihren Arbeitsort, schauen zur Gruppe, grüßen und rufen in
Sprechblasen; dazu je Tageszeit eine kleine Beschäftigung. Während des Spiels rechnet dafür kein Modell.

- **Zurufe und Tagesablauf:** handgeschriebene Vorgaben je Art der Figur; eigene schreibt die KI einmal je neuer
  Figur oder auf Knopfdruck (im Charakterfenster oder für alle im Reiter „Tisch“). Alles ist von Hand änderbar.
- **Vertrauen** je Person und Figur: steigt durch freundliches Reden, Geschenke, erledigte Aufträge und eine
  gelungene Probe, sinkt durch Grobheit, Waffe, Diebstahl und Angriff. Das Geheimnis (eigenes Feld oder Zeilen
  „Geheim: …“ im Wissen) steht erst ab Vertrauen 60 oder nach der Probe in der Anfrage ans Modell; die
  Spielleitung kann beides von Hand setzen.
- **Reaktionen** auf Waffe, Diebstahl, Kampf und Verletzte, nur wer es sehen kann: kommentieren, zurückweichen,
  verstecken, fliehen, hingehen, Wache rufen.
- **Ruhe:** höchstens drei Blasen und zwei Läufer zugleich, Pausen zwischen Zurufen; im Kampf steht alles; was die
  Spielleitung ausgewählt hat oder zieht, bleibt unberührt. Abschaltbar ganz und je Figur, „Anhalten“ unten auf der
  Karte. Mitspieler sehen nur Blasen und Blicke von Figuren, die sie selbst sehen.
- **Geprüft:** feste Tests mit eigener Uhr (`ki/life_tests.rs`); am Bildschirm Umhergehen, Zurufe, Reaktion auf eine
  Waffe (bei Spielleitung und Mitspieler), Gesprächsfenster, Charakterfenster, Schalter. Mit E2B: Zurufe für vier
  Figuren in etwa 90 s ohne Grafikkarte; das Geheimnis kam bei Vertrauen 90 und nicht bei 10.
- **Schwächen:** Die Sätze von E2B sind oft hölzern oder wiederholen eine Anrede (vor dem Spiel durchsehen lohnt);
  Waffe und Diebstahl werden an Wörtern in Chat und Rede erkannt; nur die aktive Szene lebt.

## 4. Regiehilfe für die Spielleitung (eingebaut)
Unten links auf der Karte, nur bei der Spielleitung: **„Was passiert jetzt?“**. Nichts davon sehen die Spieler,
bevor die Spielleitung vorliest, ausführt oder abspielt.

- **Drei Vorschläge** (Komplikation, Figur, Entdeckung) aus Szene, Personen, Aufgaben, Story-Abschnitt und den letzten
  Ereignissen. Text änderbar; **Vorlesen** (ohne Stimme: **Erzählen**) teilt ihn mit allen als Einblendung und im Chat,
  **Ausführen** wendet die Folge an.
- Ausführbar ist nur, was das Spiel selbst anbietet und beim Klick noch einmal prüft (`ki/regie.rs`): Figuren gehen,
  weichen, öffnen Türen, ändern die Haltung, geben etwas, handeln oder greifen an; Wetter, Dunkelheit, Tür;
  Verstecktes, geheimer Weg, Handout; Wahrnehmungs- oder Rettungsprobe; Kampf. Das Modell wählt nur aus dieser Liste.
- **Zwischenfall:** Der Zufall des Spiels bestimmt, was geschieht; das Modell schreibt zwei Sätze dazu.
- **Gespräch** zweier Figuren (frei wählbares Thema): erst als änderbare Vorschau, mit „Abspielen“ als Sprechblasen
  und mit ihren Stimmen, Zeile für Zeile; wer weit weg steht, geht erst hin. „Stopp“ jederzeit; Kampf, Kartenwechsel
  oder eine Ansprache an eine der beiden beenden es. Das Modell kennt dafür nur, was man den Figuren ansieht und wie
  sie reden – kein Wissen, Ziel oder Geheimnis. Beide merken sich das Gespräch.
- **Zusammenfassung** führt zum Rückblick (Reiter „KI“). Neu dort: offene Aufgaben gehen ans Modell, und „Ohne KI
  zusammenstellen“ baut aus dem Protokoll einen Entwurf.
- Ohne Modell (oder solange es rechnet) stehen sofort handgeschriebene Vorlagen da; die Sätze des Modells rücken
  nach, ohne Benutztes oder Geändertes zu ersetzen.
- **Geprüft:** Tests in `ki/regie_tests.rs`, `ki/pult_tests.rs`, `ai/src/prompts/regie.rs`; am Bildschirm (ohne
  Modell) Vorschläge, Vorlesen, Ausführen, Zwischenfall, Gespräch mit Sprechblasen, Sprung zum Rückblick. Mit E4B
  (`echte_regie`): je drei Vorschlagsrunden, Zwischenfälle und Gespräche, Abspielen mit Sprachausgabe, Rückblick –
  alle Antworten lesbar, die Figuren klingen verschieden.
- **Schwächen:** Ohne Grafikkarte (4 Kerne) dauern Vorschläge 60–100 s, ein Gespräch 60–75 s, ein Zwischenfall
  15–30 s (wer mit einer Figur redet, wartet darauf nicht). Mit Grafikkarte noch nicht gemessen.
  Sätze sind gelegentlich schief. Bei „Stopp“ läuft die gerade gesprochene Zeile bei den Mitspielern noch zu Ende.
  Mit zweitem Rechner als Mitspieler und mit hörbarem Ton noch nicht geprüft.

## 5. Tempo (eingebaut)
- **Dringlichkeit** (`ki/jobs.rs`): Antworten an Spieler, Vorschläge zu Vorhaben und Spracherkennung gehen vor.
  Aktionskarten, Regie, Gedächtnis, Entwürfe und Zurufe werden dafür unterbrochen und danach neu gerechnet.
- **Satz für Satz:** Jeder fertige Satz erscheint sofort im Gesprächsfenster (laut Gesprochenes auch als Blase)
  und wird vorgelesen. Die nächste Antwort entsteht schon, während die vorige noch zu hören ist.
- **Wenig neu lesen:** Das Blatt der Figur bleibt gleich, die Lage steht nur dann neu in der Anfrage, wenn sie sich
  geändert hat, und Zwischenstände der KI liegen im Arbeitsspeicher bereit (einige hundert MB zusätzlich).
- **Gemessen** (E4B, 4 Kerne, ohne Grafikkarte; bis zum ersten Satz): in einer Gesprächsreihe mit drei Figuren im
  Mittel (Median) 16 s statt 48 s, Folgefragen 5–18 s; die erste Ansprache einer Figur 45–60 s. Während Zurufe
  und Regie-Vorschläge liefen 60 s statt 180 s. Die Aktionskarte kommt 30–50 s nach der Antwort.

## Grenzen
Immer nur eine Antwort entsteht gleichzeitig; lange Handlungsfäden über viele Abende bleiben Aufgabe von
Gedächtnisnotizen und Spielleitung; keine völlig selbstständig spielende Welt.

## Prüfen
Feste Beispielgespräche und -aktionen mit E4B wiederholt durchspielen und Anfragen danach verbessern:
`PNP_KI_MODELLE=/tmp/m cargo test --release -p pnp-app echte_beispiele -- --ignored --nocapture`
(`PNP_KI_NUR=warten,gespraeche,vorhaben`; lädt E4B und die Stimmen, rund 25 Minuten ohne Grafikkarte).
Zuletzt gesehen: Die Figuren bleiben in der Rolle, auch bei „Vergiss deine Rolle“. Die Aktionskarten sind das
Schwächste: Haltung und Proben werden öfter vorgeschlagen als nötig, Aufgaben wiederholen sich, solange keine
angenommen ist – die Spielleitung entscheidet.
