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
- Ohne Modell (oder solange es rechnet) steht sofort ein Vorschlag nach Stichwörtern da.
- Mit E4B an elf Beispielsätzen erprobt: Proben passen fast immer. Schwächen: Das Ziel wird aus dem Text
  erraten (die Spielleitung kann es ändern), Erzählsätze passen nicht immer genau zu den Folgen, und ohne
  Grafikkarte (4 Kerne) dauert ein Vorschlag 25–90 s. Mit Grafikkarte noch nicht gemessen.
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

## 4. Regiehilfe für die Spielleitung
„Was passiert jetzt?“ mit drei Vorschlägen, Gespräch zwischen NPCs, Zwischenfall, Zusammenfassung.

## Grenzen
Immer nur eine Antwort gleichzeitig; lange Handlungsfäden über viele Abende bleiben Aufgabe von
Gedächtnisnotizen und Spielleitung; keine völlig selbstständig spielende Welt.

## Prüfen
Feste Beispielgespräche und -aktionen mit E4B wiederholt durchspielen und Anfragen danach verbessern.
