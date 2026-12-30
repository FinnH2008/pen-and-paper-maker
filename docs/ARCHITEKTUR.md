# Architektur

Statische Web-App ohne Build-Schritt: ES-Module, Preact + htm aus `js/lib/preact.js`, Canvas 2D, PeerJS (WebRTC).
Der Browser der Spielleitung (GM) ist der Host und die einzige Wahrheit. Spieler schicken Aktionen, der Host prüft sie,
ändert den Zustand und schickt jedem Spieler nur die Änderungen an *dessen* Sicht. Oberfläche und Kommentare auf Deutsch,
Bezeichner im Code auf Englisch. Kein innerHTML mit Nutzerdaten, keine externen Requests außer PeerJS und GM-Bild-URLs.

`js/core/*` und `js/data/*` laufen auch in Node (kein DOM), damit sie testbar sind.

## Dateien

| Datei | Inhalt |
|---|---|
| `core/util.js`, `core/patch.js`, `core/dice.js`, `core/tables.js` | Helfer, unveränderliche Patches, Formeln, Zufallstabellen |
| `core/state.js` | `newCampaign()`, `newScene()`, `newChar()`, `newToken()`, `migrate()` |
| `core/actions.js` | `applyAction()` – jede Änderung samt Rechteprüfung |
| `core/view.js` | `viewFor(state, playerId)` – was ein Spieler sehen darf |
| `core/story.js` | Bedingungen, Effekte, Variablen im Text |
| `core/vision.js` | Sichtlinien und Aufdecken |
| `core/mapgen.js` | Karten-Generatoren |
| `data/terrain.js`, `data/systems.js`, `data/tables.js`, `data/iconwords.js`, `data/demo.js` | Gelände, Regelwerke, Tabellen, Suchwörter, Beispielabenteuer |
| `audio/voice.js`, `audio/voicefx.js` | Sprach-Chat (WebRTC) und Stimmfilter |
| `ai/ai.js`, `ai/prompts.js`, `ai/service.js` | Brücke zur lokalen KI, Prompts, Warteschlange beim Host |
| `src-tauri/` | Windows-App (Tauri 2, Rust) mit eingebautem llama.cpp |
| `net/host.js`, `net/client.js`, `net/peer.js` | Verbindung |
| `store/db.js`, `store/assets.js` | IndexedDB, Bilder/Töne |
| `map/engine.js`, `map/textures.js`, `map/effects.js` | Canvas-Karte |
| `audio/audio.js` | Synthetische Atmosphären und Effekte, Musikdateien |
| `app.js` | Laufzeit-Store, verbindet alles |
| `ui/*.js` | Oberfläche |

## Zustand (Kampagne)

Alles ist JSON. Sammlungen sind Objekte mit id als Schlüssel (gut für kleine Patches), nie Arrays, wenn Einträge ids haben.

```js
{
  v: 1, id, name, created, updated,          // ms
  settings: { createChars: true, draw: true, doors: true, locked: false, gmRollsHidden: false },
  system: {
    name, desc,
    fields: [ { id, key, name, group, type, def, formula?, roll?, max?, color?, options?: [] } ],
    // type: 'num' | 'bar' | 'text' | 'long' | 'check' | 'pips' | 'select' | 'calc' | 'dice'
    //   bar: Wert {cur,max}; pips: Zahl 0..max; calc: formula wird berechnet; dice: nur Wurf-Knopf mit roll
    //   key: kleingeschrieben, [\p{L}_][\p{L}\p{N}_]*, wird in Formeln als @key benutzt (@key.max bei bar)
    initiative: '1d20+@ge', quick: ['1d20', ...],      // Schnellwürfe
    conditions: [ { id, name, icon: 'gi:…', color } ],
  },
  players: { [pid]: { id, name, color, secret, online, seen } },
  chars: { [cid]: {
    id, name, kind: 'pc'|'npc'|'monster', art, color, owners: { [pid]: true }, desc, gm /*geheim*/,
    values: { [fieldId]: any }, items: { [iid]: { id, name, qty, art, text, roll, cat: 'item'|'skill', n } },
    shared: false /* NPC-Porträt+Name+desc für alle sichtbar */, folder: '' } },
  scenes: { [sid]: {
    id, name, w, h /*Zellen, max 80*/, rows: [string] /*ein Zeichen pro Zelle, siehe data/terrain.js*/,
    bg: { art /*'up:'|'url:'|''*/, x, y, w, h /*Zellen*/ },
    grid: { on, color, alpha, unit: 'm', size: 1.5 /*Einheit pro Zelle*/ },
    fog: { mode: 'off'|'manual'|'auto', rows: [string '0' verdeckt '1' aufgedeckt] },
    tint: 'day'|'dusk'|'night'|'cave'|'blood'|'toxic'|'neon', weather: 'none'|'rain'|'storm'|'snow'|'fog'|'embers'|'leaves'|'stars',
    tokens: { [tid]: {
      id, layer: 'token'|'prop', name, art, color, x, y /*Zellmitte, float*/, size /*Zellen*/, rot /*Grad*/, flip,
      char /*cid oder ''*/, hidden, locked, conds: { [condId]: true }, light /*Radius in Zellen, 0*/, vision /*Radius, 0*/,
      info /*Text für alle beim Anklicken*/, link: null | { t: 'scene'|'node'|'handout', id } /*nur GM*/, z } },
    draws: { [did]: { id, by, kind: 'free'|'line'|'rect'|'circle'|'text', pts: [x,y,x,y,…], color, width, text, fill } } } },
  scene: sid,                                 // für Spieler aktive Szene
  story: {
    nodes: { [nid]: { id, title, kind: 'scene'|'choice'|'fight'|'secret'|'end', x, y, text /*für Spieler*/, gm /*Notizen*/, art,
      scene: ''|sid, amb: ''|ambienceId, choices: [ { id, text, to: ''|nid, cond: [ { v, op: '='|'!='|'>='|'<='|'>'|'<', val } ],
        check: null | { formula, dc, fail: ''|nid }, fx: [Effekt] } ], fx: [Effekt beim Betreten], seen } },
    start: nid|'', current: nid|'', shown: false /*Karte für Spieler offen*/, vars: { [name]: string|number }, trail: [nid],
    votes: { [pid]: choiceId } },
    // Effekt: {t:'var',v,op:'='|'+',val} | {t:'scene',id} | {t:'handout',id} | {t:'amb',id} | {t:'sfx',id} | {t:'item',name,art} | {t:'log',text}
  handouts: { [hid]: { id, title, text, art, to: 'none'|'all'|{[pid]:true}, n } },
  notes: { [id]: { id, title, text, n } },    // nur GM
  tables: { [id]: { id, name, group, entries /*Text, siehe core/tables.js*/ } },
  combat: { on, round, turn: entryId|'', list: { [id]: { id, name, init, art, color, char, token, hidden } } },
  audio: { amb: { [ambienceId]: 0..1 }, music: null | { asset, name, vol, loop, at /*ms Startzeit*/, on } },
  log: { [id]: { id, n /*laufende Nummer*/, at, type: 'chat'|'roll'|'sys'|'story'|'table', from: pid|'gm', name, color,
    as /*cid*/, text, to: null | { [pid]: true } /*Flüstern; GM sieht alles*/, hidden /*nur GM*/, emote, roll /*Ergebnis aus dice.roll + label, dc?, ok?*/ } },
}
```

`art` ist immer ein String: `gi:name` (einfarbiges Symbol, nimmt `color` an), `em:name` (farbiges Bild), `up:<sha-id>` (Upload), `url:https://…`, `tx:AB` (Initialen) oder `''`.

## core/actions.js

`applyAction(state, { type, ...payload }, actor, env = { now: Date.now(), rng: Math.random }) → { state, events: [], error?: string, result?: any }`
`actor`: `{ role: 'gm' }` oder `{ role: 'player', id }`. Unerlaubtes/Ungültiges: `state` unverändert, `error` deutsch. Nie werfen bei Spieler-Eingaben.
`events`: flüchtige Ereignisse `{ to: 'all'|'gm'|pid, t: 'ping'|'sfx'|'roll'|'handout'|'focus', … }`.

Nur GM: `set {path,value}` · `del {path}` · `merge {path,value}` (flach) · `batch {actions}` · `scene.activate {id}` · `story.goto {id}` ·
`story.choose {choice, outcome?: 'ok'|'fail'}` · `story.show {on}` · `combat.start|next|prev|end` · `combat.add {tokens?:[tid], chars?:[cid], name?}` · `combat.del {id}` ·
`combat.set {id, init}` · `sfx {id}` · `focus {x,y}` · `player.kick {id}` · `table.roll {id, hidden}` · `terrain.paint {scene, ch, cells:[x,y,…]}` · `fog.paint {scene, on, cells}` · `fog.all {scene,on}` ·
`tokens.move {scene, moves:{[tid]:[x,y]}}` · `tokens.del {scene, ids}` · `handout.show {id,to}` · `log.clear` · `narrate {text}` (Erzählung für alle: Protokolleintrag `kind: "story"`, Name „Erzählt“).

GM und Spieler (Spieler mit Prüfung): `chat {text, to?, as?, emote?}` · `roll {formula, label?, char?, dc?, hidden?}` · `token.move {scene, id, x, y}` (Besitzer der Figur, nicht `locked`; Spieler
können nicht durch blockierendes Gelände) · `char.create {char}` (wenn `settings.createChars`) · `char.set {id, path, value}` (Besitzer; path beginnt mit name|art|color|desc|values|items) ·
`char.del {id, path}` (nur unter items) · `char.claim {id}` (pc ohne Besitzer) · `char.release {id}` · `token.place {char}` (eigene Figur auf aktive Szene) · `ping {x,y}` · `door {scene,x,y}` ·
`draw.add {scene, draw}` · `draw.del {scene, id}` (Spieler nur eigene) · `vote {choice}` · `init.roll {char}` · `turn.end` · `player.set {name?, color?}`.
Nur native App (Kisten, `token.loot`): `loot.open {scene, id}` · `loot.close {scene, id}` · `loot.take {scene, id, item, char, qty?}` (eigene Figur daneben; nur offene Kisten geben etwas her).

Zusätzlich exportiert: `resolver(state, char) → (name) => Zahl` (Feldwerte inkl. calc mit Zyklenschutz), `fieldValue(state, char, field)`,
`canControl(state, actor, cid)`. Log hält höchstens 1500 Einträge, Texte höchstens 4000 Zeichen.

## core/view.js

`viewFor(state, pid)` → gleiche Form wie der Zustand, aber ohne Geheimnisse, plus `view: true`. Unveränderte Teilobjekte behalten ihre Referenz (Diff bleibt billig).
- `players` ohne `secret`; nur aktive Szene in `scenes`, dort: verdeckte Zellen in `rows` als `?`, `Q` (verschlossene Tür) als `D`, Tokens nur wenn nicht `hidden` und Mittelpunkt aufgedeckt (eigene immer), ohne `link`.
- `chars`: eigene vollständig (ohne `gm`); fremde PCs und `shared`-NPCs mit id, name, kind, art, color, desc, owners und bar-Werten (nur PCs) in `values`; sonst weg. Feld `partial: true` bei gekürzten.
- `story`: nur `{ shown, card: { id, title, text /*Variablen eingesetzt*/, art, kind, choices: [{id,text}] } | null, votes }`. `handouts` nur die für den Spieler (ohne `to`). `notes`, `tables` leer.
- `log`: ohne `hidden`, Flüstern nur für Absender/Empfänger. `combat.list` ohne `hidden`.

## core/story.js

`testCond(vars, conds)`, `applyFx(state, fx, ctx) → { state, events }`, `fillVars(text, vars)` (`{name}`), `availableChoices(state, node)`.

## core/vision.js

`visibleCells(scene, x, y, radius) → Set<index>` (index = y*w+x; Gelände mit `blocks` stoppt, ist selbst sichtbar), `reveal(scene, state) → fog.rows` für alle Tokens mit PC-Figur,
`canWalk(scene, from, to)`. `settings.locked` sperrt alle Bewegungen der Spieler.

## core/mapgen.js

`GENERATORS: [{ id, name, desc, themes: [{id,name}] }]`, `generateMap({ type, theme, w, h, seed, fill }) → { w, h, rows, tokens: [Token ohne id], spawn: {x,y}, tint, weather, rooms }`.

## map/engine.js

```js
const e = new MapEngine(canvas, { getArt(art, color) → CanvasImageSource|null, onAction(action), onSelect(ids), onContext({x,y,token,clientX,clientY}), onTool(info) });
e.setScene(scene, { gm: bool, me: pid, chars, players, system, combat, preview: bool });   // bei jeder Zustandsänderung
e.setTool({ id: 'select'|'pan'|'paint'|'stamp'|'fog'|'draw'|'measure'|'ping', …Optionen });
e.ping(x, y, color, name); e.focus(x, y); e.fit(); e.zoom(factor); e.invalidate(); e.select(ids); e.screenToCell(clientX, clientY); e.snapshot(maxPx) → canvas; e.destroy();
```

## store / net / audio / app

- `store/db.js`: `listCampaigns()`, `loadCampaign(id)`, `saveCampaign(state)`, `deleteCampaign(id)`, `putAsset(rec)`, `getAsset(id)`, `listAssets()`, `deleteAsset(id)`, `getPref/setPref(key, val)` (localStorage).
  Asset: `{ id: 'sha…', kind: 'image'|'audio', name, type, size, blob, created, own: bool }`.
- `store/assets.js`: `importFile(file) → asset` (Bilder auf max 2048 px, WebP), `assetUrl(id) → string|null` (stößt Laden an, meldet per `onAssets(fn)`), `setFetcher(fn)` (Spieler: vom Host holen), `receiveAsset(id, meta, buffer)`,
  `artImage(art, color) → CanvasImageSource|null`, `artUrl(art, color) → string|null`, `searchIcons(query, { set, cat, tone, limit, offset }) → { total, items: [art] }`, `onAssets(fn)`, `exportCampaign(state) → Blob`, `importCampaign(file) → state`.
- `net/peer.js`: `makePeer(id?)` (Signalserver aus `?signal=host:port` für Tests). Host-ID: `pnpm-room-<CODE>`.
- `net/host.js`: `new Host({ code, getState, dispatch(action, actor), onStatus, readAsset(id) })` → `.start()`, `.sync()` (nach jeder Änderung, gebündelt), `.event(ev)`, `.kick(pid)`, `.stop()`.
- `net/client.js`: `new Client({ code, profile: { name, color, secret, password }, onState, onEvent, onStatus, onAsset })` → `.start()`, `.send(action)`, `.needAsset(id)`, `.stop()`. Verbindet sich nach Abbruch selbst neu.
- `audio/audio.js`: `AMBIENCES: [{id,name,icon}]`, `SFX: [{id,name,icon}]`, `audio.unlock()`, `audio.setVolume(kind /*'master'|'amb'|'sfx'|'music'*/, v)`, `audio.apply(state.audio, urlOf)`, `audio.sfx(id)`, `audio.dice()`.
- `app.js`: `app.state|role|me|status|code`, `app.dispatch(type, payload)`, `app.subscribe(fn)`, `app.on(eventType, fn)`, `app.undo()`, `useApp()`, `useUI(key, initial)`.

## Oberfläche

`ui/common.js`: `html`, Hooks und `Art`, `Icon`, `Modal`, `Field`, `Tabs`, `Menu`, `toast`, `confirmBox`, `promptBox`, `ArtPicker`, `Text` (sicheres Mini-Markdown), `Draft` (Eingabefeld, das erst beim Verlassen/nach 500 ms speichert).

## Windows-App und lokale KI

Eine App, zwei Rollen: Wer hostet, braucht die Windows-App, um die KI zu nutzen. Mitspieler nutzen dieselbe App (oder den Browser) und geben den Raumcode ein.
Die KI läuft ausschließlich beim Host, ohne Ollama oder andere Fremdprogramme: llama.cpp ist in die App einkompiliert (Crate `llama-cpp-2`), GPU über Vulkan, sonst CPU.
Modelle (GGUF) werden in der App heruntergeladen. Fünf Stufen; die App liest CPU/RAM/GPU/VRAM/Plattenplatz und empfiehlt eine.
Frontend-Dateien für Tauri erzeugt `tools/build-web.mjs` nach `dist/`. `app.withGlobalTauri: true`, die JS-Seite nutzt `window.__TAURI__.core.invoke` und `.event.listen`.

### Tauri-Befehle (JS ↔ Rust), alle Felder camelCase
- `ai_specs()` → `{ os, cpu, cores, ramGb, gpus: [{ name, vramGb, kind }], diskFreeGb, backend: 'vulkan'|'cpu' }`
- `ai_models()` → `[{ id, name, tier /*1..5*/, sizeGb, minRamGb, minVramGb, ctx, license, desc, downloaded, partialBytes, recommended, fits: 'gpu'|'cpu'|'no' }]`
- `ai_download({ id })` (kehrt sofort zurück; fortsetzbar), `ai_cancel_download({ id })`, `ai_delete({ id })`
  Ereignis `ai://download`: `{ id, done, total, speed /*B/s*/, state: 'running'|'done'|'error'|'cancelled', error? }`
- `ai_load({ id })` → `{ gpuLayers, ctx }`, `ai_unload()`, `ai_status()` → `{ loaded: id|null, busy, backend }`
- `ai_generate({ req: { id, messages: [{ role: 'system'|'user'|'assistant', content }], maxTokens, temperature } })` → ganzer Text.
  Ereignis `ai://token`: `{ id, text }`. `ai_stop({ id })` bricht ab. Eine Anfrage zur Zeit.

### Was die KI tut
Schreibhilfe für die Spielleitung (Szenen, Entscheidungen, Beschreibungen), Zusammenfassung „Was bisher geschah“, Figuren-Ensembles mit
eigenen Persönlichkeiten erzeugen und NPCs sprechen lassen. Ein NPC-Prompt enthält nur `ai.persona`, `ai.knows`, `ai.goal`, `ai.memory`
der Figur und öffentlich Sichtbares – nie GM-Notizen oder Geheimnisse, weil Spieler den NPC sonst ausfragen könnten.

### Zusätze im Zustand
```js
settings.npcChat: true                         // Spieler dürfen mit KI-Figuren reden
chars[cid].ai: null | { on, persona, knows, goal, memory }   // nur GM; Spieler sehen stattdessen talk: true
journal: { [id]: { id, n, at, title, text, until /*log.n*/, shared } }   // Zusammenfassungen; Spieler sehen nur shared
vc: { [pid|'gm']: { peer, muted } }            // wer im Sprach-Chat ist
voiceFx: { [pid|'gm']: effectId }              // von der GM gesetzt
system.conditions[].voice?: effectId           // Zustand verzaubert die Stimme automatisch (z. B. „Verhext“)
```
Aktionen: `npc.say { char, text, private? }` (Spieler nur bei `settings.npcChat`, Figur `shared` und `ai.on`) → Chat-Eintrag mit `toNpc: cid` und Ereignis
`{ to: 'gm', t: 'npc', char, from, n }`; `npc.reply { char, text, to? }` (nur GM) → Chat-Eintrag mit `as: cid` und dem Namen der Figur; `npc.memory { char, memory }` (nur GM, schreibt `ai.memory`, nicht rückgängig zu machen).
`voice.set { peer, muted }` / `voice.leave` (jeder für sich; bei der GM Schlüssel `'gm'`), `voice.fx { id, effect, secs? }` (nur GM, `''` entfernt, `secs` befristet).
`core/state.js` exportiert `voiceEffectFor(state, id)`: `voiceFx[id]`, sonst `voice` des ersten passenden Zustands auf einer Figur dieses Spielers in der aktiven Szene, sonst `''`.
In `viewFor` ist `voiceFx` bereits dieser wirksame Wert für alle. Das Log hält höchstens 1500 Einträge (statt 300).

### Sprach-Chat
`audio/voicefx.js`: `VOICE_FX: [{ id, name, icon, desc }]` mit `hex` (verhext), `demon`, `fairy`, `ghost`, `robot`, `giant`, `water`, `radio`, `cave`, `silence`;
`createVoiceChain(ctx, sourceNode, effectId) → { output: AudioNode, stop() }` (effectId `''` = unverändert).
`audio/voice.js`: `new VoiceChat({ makePeer, onLocalPeer(peerId), onSpeaking(Set<id>), onError(text) })` mit `join()`, `leave()`, `setMuted(b)`, `setDeafened(b)`,
`update({ vc, voiceFx, me /*pid|'gm'*/ })`. WebRTC-Mesh: Jeder ruft jeden an (eine Seite ruft, die mit der kleineren Peer-ID). Filter wirken beim **Empfänger**,
damit niemand seine Verzauberung abschalten kann.

## Sprechende NPCs und Soundboard

NPCs sprechen hörbar, Spieler reden per Mikrofon (Taste halten) mit ihnen. Spracherkennung und Sprachausgabe laufen wie das Sprachmodell lokal beim Host, in die App eingebaut.

### Tauri-Befehle
- `speech_models()` → `[{ id, kind: 'stt'|'tts', name, sizeGb, license, desc, downloaded, partialBytes, recommended }]`; Laden/Löschen über `ai_download`/`ai_delete` mit derselben id (Ereignis `ai://download`).
- `stt_transcribe({ req: { pcm /*base64, s16le mono 16 kHz*/, lang: 'de' } })` → `{ text }`
- `tts_voices()` → `[{ id, name, gender: 'f'|'m'|'' }]`
- `tts_speak({ req: { text, voice, speed } })` → `{ sampleRate, pcm /*base64, s16le mono*/ }`

### Ablauf
1. Spieler nimmt auf (`audio/speech.js`), schickt `client.sendBlob({ kind: 'stt', char, private }, buffer)`.
2. Host (`onBlob(pid, meta, buffer)`) lässt transkribieren und führt `npc.say` als dieser Spieler aus.
3. Die KI antwortet (`npc.reply`); der Host erzeugt die Stimme der Figur und verschickt `host.sendBlob(to /*'all'|pid*/, { kind: 'speech', char, fx, sampleRate }, buffer)`.
4. Jeder spielt sie mit `playSpeech(int16, sampleRate, fx)` durch den Stimmfilter ab (auch der Host selbst). Die GM kann auch selbst Getipptes von einer Figur sprechen lassen.

`audio/speech.js`: `startRecording() → Promise<{ stop(): Promise<Int16Array /*16 kHz mono*/>, cancel() }>` (max. 30 s), `playSpeech(int16, sampleRate, fx='') → Promise` (nacheinander, Ausgabe über die Gesamtlautstärke), `stopSpeech()`.
Zustand: `chars[cid].ai.voice: ''|voiceId`, `ai.voiceFx: ''|effectId`.

### Soundboard (nur GM)
`state.board: { [id]: { id, name, icon, sfx: ''|sfxId, asset: ''|assetId /*eigene Tondatei*/, vol: 0..1, n } }`, Bearbeiten über `set`/`del`.
Aktionen `board.play { id }` → Ereignis an alle `{ t: 'sfx', id }` bzw. `{ t: 'sound', asset, vol }`; `board.stop` → `{ t: 'soundstop' }`. Spieler sehen `board` nicht.
`ui/soundboard.js`: große Tasten, Zifferntasten 1–9, eigene Sounds hochladen, Alles stoppen.
