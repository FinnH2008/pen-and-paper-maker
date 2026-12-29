# Pen & Paper Maker

Ein Spieltisch für euren Pen-&-Paper-Abend mit Freunden – jede Person an ihrem eigenen Rechner, Tablet oder Handy.
Eine Person leitet die Runde (**Spielleitung**, auch „Host“), alle anderen spielen mit. Alles ist auf Deutsch.

## Was kann es?

- **Karten**: selbst malen, automatisch erzeugen lassen oder ein eigenes Bild hochladen. Mit Figuren, Türen, Licht, Wetter und **Nebel**, der sich aufdeckt, wenn die Gruppe läuft.
- **Figuren**: Heldenbögen mit Werten, Inventar und Zuständen; Nebenfiguren und Monster mit Vorlagen.
- **Würfeln und Chat**: Würfel fliegen über den Tisch, auch verdeckt. Flüstern geht auch.
- **Story**: Szenen und Entscheidungen als Baum, Abstimmungen, Proben, **Handouts** (Briefe, Zeichnungen …) und ein Journal „Was bisher geschah“.
- **Kampf**: Initiative, Runden, Lebenspunkte.
- **Klang**: Atmosphären, eigene Musik und ein **Soundboard** (Tasten 1–9).
- **Sprach-Chat** mit **Verhexen**: Die Spielleitung verzaubert Stimmen (Dämon, Fee, Roboter …).
- **Sprechende Nebenfiguren** (nur mit der Windows-App beim Host): Man schreibt mit ihnen oder redet per Mikrofon, und sie antworten mit eigener Stimme.
- **Zweiter Bildschirm**: Über den Fernseher-Knopf oben gibt es einen **Spielerbildschirm** für TV oder Beamer (zeigt nur, was alle sehen dürfen). Auch einzelne Bereiche lassen sich in eigene Fenster ziehen.
- Ein fertiges **Beispielabenteuer** („Die Glocke im Krähenmoor“, 2–4 Helden, etwa ein Abend).

## Starten

### Windows-App (empfohlen für die Spielleitung)

Den Installer baut GitHub automatisch:

1. Auf der GitHub-Seite dieses Projekts oben auf **Actions** klicken (dafür bei GitHub angemeldet sein).
2. Links **Windows-App** wählen und den neuesten Lauf mit grünem Haken öffnen.
3. Unten bei **Artifacts** die Datei **Pen-and-Paper-Maker-Windows** herunterladen und entpacken.
4. Die `.exe` darin starten. Der Installer ist nicht signiert: Warnt Windows, auf „Weitere Informationen“ → „Trotzdem ausführen“ klicken.

GitHub löscht solche Dateien nach einiger Zeit. Gibt es keine mehr, kann man auf derselben Seite mit **Run workflow** eine neue bauen lassen.

### Im Browser

1. [Node.js](https://nodejs.org) installieren (die „LTS“-Version).
2. Dieses Projekt herunterladen (grüner Knopf **Code** → **Download ZIP**) und entpacken.
3. Im entpackten Ordner ein Terminal öffnen und eingeben: `npm start`
4. Die angezeigte Adresse (meist <http://127.0.0.1:8080/>) im Browser öffnen. Das Terminal offen lassen, solange ihr spielt.

Im Browser funktioniert alles außer der KI.

## Hosten und Beitreten

**Als Spielleitung:** Unter „Ich leite die Runde“ auf **Beispielabenteuer** klicken oder eine neue Kampagne anlegen.
Oben erscheint der **Raumcode**. Schick ihn deinen Freunden. Wer mag, schützt den Raum mit einem Passwort.

**Als Mitspieler:** Dieselbe App (oder im Browser) öffnen, unter „Ich spiele mit“ Raumcode, Name und Farbe eingeben und **Am Tisch Platz nehmen**.
Dann im Reiter **Figuren** einen Helden übernehmen.

Gut zu wissen:

- Die Runde läuft nur, solange die Spielleitung die App offen hat.
- Die Kampagne wird automatisch gespeichert – aber nur auf dem Rechner der Spielleitung. Ab und zu über Einstellungen → **Als Datei sichern** eine Kopie anlegen.
- Nach einem Neuladen sitzt jeder wieder am Tisch. Den Sprach-Chat muss man neu betreten.
- Alle brauchen Internet. Das Mikrofon erlaubt der Browser nur auf `127.0.0.1`/`localhost` oder auf Seiten mit `https`, nicht über die Netzwerkadresse eines anderen Rechners.

## KI und Modelle (nur beim Host)

Die KI läuft **vollständig auf dem Rechner der Spielleitung** – ohne Konto, ohne Zusatzprogramme, und eure Gespräche verlassen den Tisch nicht.
Mitspieler müssen nichts herunterladen.

1. In der Windows-App eine Runde öffnen, Reiter **KI** → **Modelle**.
2. Die App schaut sich deinen Rechner an und markiert ein **empfohlenes** Sprachmodell (fünf Stufen, etwa 2,5 bis 17 GB). **Herunterladen**, dann **Starten**.
3. Für gesprochene Figuren zusätzlich die beiden Modelle unter **Sprache** laden (Zuhören und Sprechen).

Damit hilft die KI beim Schreiben von Szenen, erfindet Figuren, fasst den Abend zusammen und lässt Nebenfiguren antworten.
Unter **KI → Figuren** legst du fest, was eine Figur weiß und will. Mitspieler reden mit sichtbaren Figuren im Reiter **Reden**.
**Alles, was bei „Wissen“ steht, kann die Gruppe herausfragen** – Geheimnisse gehören in die Notizen der Spielleitung.

## Grenzen

- Die Zusammenfassung des Abends kennt **nur Geschriebenes** im Protokoll. Was ihr im Sprach-Chat sagt, weiß sie nicht. Geflüstertes und Verdecktes lässt sie weg.
- Die Geräte verbinden sich direkt miteinander; vermittelt wird über die kostenlosen öffentlichen Server von PeerJS. Ein eigener Weiterleitungs-Server (TURN) ist nicht dabei: In strengen Netzen (Firma, Schule, Hotel, manche Mobilfunknetze) kommt manchmal keine Verbindung zustande. Dann hilft ein anderes Netz.
- Ob eine KI flüssig antwortet, hängt stark vom Rechner ab. Kleine Modelle machen mehr Fehler.
- Die Windows-App gibt es nur für Windows.

## Lizenzen und Quellen

- Symbole: [game-icons.net](https://game-icons.net) von Lorc, Delapouite und weiteren – [CC BY 3.0](https://creativecommons.org/licenses/by/3.0/).
- Farbige Bilder: [Fluent Emoji](https://github.com/microsoft/fluentui-emoji) von Microsoft – MIT; deutsche Suchwörter aus [emojibase](https://emojibase.dev) – MIT.
- Schriften: Grenze und Barlow Semi Condensed – [SIL Open Font License 1.1](https://openfontlicense.org).
- [PeerJS](https://peerjs.com) (MIT), [Preact](https://preactjs.com) (MIT), [htm](https://github.com/developit/htm) (Apache 2.0).
- In der Windows-App: [Tauri](https://tauri.app), [llama.cpp](https://github.com/ggml-org/llama.cpp) und [sherpa-onnx](https://github.com/k2-fsa/sherpa-onnx).
- Modelle werden erst auf Wunsch heruntergeladen und haben eigene Lizenzen (in der App angezeigt): Gemma 4 (Apache 2.0), Parakeet und Canary (CC BY 4.0, NVIDIA), Supertonic 3 (OpenRAIL-M, Supertone).

## Für Entwickler

`npm test` (Logik) und `npm run test:e2e` (ganzer Spielabend im Browser; braucht `npm install` und Playwright mit Chromium).
Aufbau: [docs/ARCHITEKTUR.md](docs/ARCHITEKTUR.md).
