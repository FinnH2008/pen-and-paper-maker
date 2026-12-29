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
| `core/story.js` | Bedingungen, Effekte, Variablen im Text, Abenteuer-Generator |
| `core/vision.js` | Sichtlinien und Aufdecken |
| `core/mapgen.js` | Karten-Generatoren |
| `data/terrain.js`, `data/systems.js`, `data/tables.js`, `data/iconwords.js`, `data/demo.js` | Gelände, Regelwerke, Tabellen, Suchwörter, Beispielabenteuer |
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
`tokens.move {scene, moves:{[tid]:[x,y]}}` · `tokens.del {scene, ids}` · `handout.show {id,to}` · `log.clear`.

GM und Spieler (Spieler mit Prüfung): `chat {text, to?, as?, emote?}` · `roll {formula, label?, char?, dc?, hidden?}` · `token.move {scene, id, x, y}` (Besitzer der Figur, nicht `locked`; Spieler
können nicht durch blockierendes Gelände) · `char.create {char}` (wenn `settings.createChars`) · `char.set {id, path, value}` (Besitzer; path beginnt mit name|art|color|desc|values|items) ·
`char.del {id, path}` (nur unter items) · `char.claim {id}` (pc ohne Besitzer) · `char.release {id}` · `token.place {char}` (eigene Figur auf aktive Szene) · `ping {x,y}` · `door {scene,x,y}` ·
`draw.add {scene, draw}` · `draw.del {scene, id}` (Spieler nur eigene) · `vote {choice}` · `init.roll {char}` · `turn.end` · `player.set {name?, color?}`.

Zusätzlich exportiert: `resolver(state, char) → (name) => Zahl` (Feldwerte inkl. calc mit Zyklenschutz), `fieldValue(state, char, field)`,
`canControl(state, actor, cid)`. Log hält höchstens 300 Einträge, Texte höchstens 4000 Zeichen.

## core/view.js

`viewFor(state, pid)` → gleiche Form wie der Zustand, aber ohne Geheimnisse, plus `view: true`. Unveränderte Teilobjekte behalten ihre Referenz (Diff bleibt billig).
- `players` ohne `secret`; nur aktive Szene in `scenes`, dort: verdeckte Zellen in `rows` als `?`, `Q` (verschlossene Tür) als `D`, Tokens nur wenn nicht `hidden` und Mittelpunkt aufgedeckt (eigene immer), ohne `link`.
- `chars`: eigene vollständig (ohne `gm`); fremde PCs und `shared`-NPCs mit id, name, kind, art, color, desc, owners und bar-Werten (nur PCs) in `values`; sonst weg. Feld `partial: true` bei gekürzten.
- `story`: nur `{ shown, card: { id, title, text /*Variablen eingesetzt*/, art, kind, choices: [{id,text}] } | null, votes }`. `handouts` nur die für den Spieler (ohne `to`). `notes`, `tables` leer.
- `log`: ohne `hidden`, Flüstern nur für Absender/Empfänger. `combat.list` ohne `hidden`.

## core/story.js

`testCond(vars, conds)`, `applyFx(state, fx, ctx)`, `fillVars(text, vars)` (`{name}`), `availableChoices(state, node)`, `generateAdventure({ genre, rng, tables }) → { name, nodes, start, scenes, chars, handouts }`.

## core/vision.js

`visibleCells(scene, x, y, radius) → Set<index>` (index = y*w+x; Gelände mit `blocks` stoppt, ist selbst sichtbar), `reveal(scene, state) → fog.rows` für alle Tokens mit PC-Figur,
`canWalk(scene, from, to)`.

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
