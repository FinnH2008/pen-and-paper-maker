# Pen & Paper – native Windows-App

Eine einzelne `PenAndPaper.exe`: Spieltisch, Regeln, lokale KI, Sprach-Chat.

## exe bekommen
GitHub → Actions → „Windows-App“ → letzter grüner Lauf → unten „PenAndPaper-Windows“ herunterladen und entpacken.

## Enthalten
Charakter-Schriftrolle mit Avatar, Kampf und Zauber, Karten, Weltübersicht, Items/Kisten mit Inventarlimit,
Zeichnen, Handouts, Logbuch, Zufallstabellen, Soundboard, Sprach-Chat mit Verhexen, KI für Story, Szenen und NPCs,
ablösbare Fenster. Die KI-Modelle lädt die App beim Gastgeber selbst herunter (Reiter „KI“).

## Noch nicht auf echter Hardware geprüft
Verbindung über das Internet, Mikrofon und Lautsprecher, KI auf der Grafikkarte, mehrere Bildschirme.

## Aufbau
`crates/core` Spielzustand, `rules` Regelwerk, `avatar` Figurenbilder, `net` Verbindung, `audio` Ton,
`ai` lokale KI, `app` Oberfläche. Jedes Crate hat eine eigene README.

## Selbst bauen
Im Ordner `native`: `cargo build --release -p pnp-app` (braucht Vulkan-SDK und Ninja, siehe
`.github/workflows/windows.yml`); ohne KI: `--no-default-features`.
