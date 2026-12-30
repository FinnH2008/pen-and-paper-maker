# pnp-net

Host (Spielleitung) und Client (Spieler), direkt über iroh/QUIC ohne Portfreigabe. Synchrone API (eigene
tokio-Runtime), Ereignisse über Kanäle; `wake` weckt die GUI (`ctx.request_repaint`).
`stop`/`connect`/`start` nicht aus einer fremden tokio-Runtime aufrufen.

## Host
```rust
let host = Host::start(HostConfig { password, secret_key, wake, ..Default::default() })?;
while let Some(ev) = host.try_event() {
    match ev {
        HostEvent::Ready { ticket, relay } => {}       // Einladung zum Kopieren
        HostEvent::Join { profile, reply } => { reply.send(Ok(pid)); }   // oder Err(Grund)
        HostEvent::Joined { pid } => { host.send(To::Player(&pid), &stand); }  // erst jetzt erreichbar
        HostEvent::Leave { pid } => {}
        HostEvent::Action { pid, action, reply } => { reply.send(Ok(ergebnis)); } // vorher host.send(..)
        HostEvent::Asset { pid, id, reply } => { reply.send(Some(Asset { meta, data })); }
        HostEvent::Blob { pid, meta, data, reply } => { reply.send(Ok(())); }     // meta ungeprüft
        HostEvent::Voice { pid, data } => {}
    }
}
```
`send(To, &Value)`, `send_blob(To, &meta, bytes)`, `send_voice(To, &[u8])`, `kick(pid)`, `players()`,
`ticket()`, `secret_key()` (speichern: gleiche Einladung nach Neustart), `stop()`.

## Client
```rust
let client = Client::connect(ClientConfig { ticket, profile, password, mode: Mode::Internet, wake })?;
let pending = client.send(json!({"type": "roll"}));   // pending.try_take()
```
`try_event()`: `Status` (Connecting/Online/Reconnecting/Denied/Kicked/Replaced/Closed), `Message`, `Asset`,
`AssetMissing`, `Blob`, `Voice` (`from` leer = Spielleitung). Außerdem `status()`, `request_asset(id)`,
`send_blob(meta, bytes)`, `send_voice(&[u8])`, `stop()`.

Sprache ohne Umweg über die Oberfläche: `voice_sender()` (senden, von jedem Faden) und `set_voice_sink(..)`
(empfangen auf dem Netz-Faden statt als `Voice`-Ereignis), bei Host und Client.

## Regeln
- Die `pid` bestimmt der Host aus der Verbindung; das Profil-Geheimnis dient nur dem Wiedererkennen.
- Grenzen: 16 Spieler, Nachricht 256 KiB hoch / 32 MiB runter, Datei 32 MiB, Upload 1,5 MiB (2 gleichzeitig,
  ratenbegrenzt), Sprach-Paket 1000 Bytes, Aktionen 30/s, 20 Passwort-Fehlversuche je Minute.
- `Mode::Lan`/`Loopback` nutzen keine fremden Server; Host und Client brauchen denselben Modus.
- Sprach-Pakete sind unzuverlässig und unsortiert (Sequenznummer selbst in die Daten schreiben).
