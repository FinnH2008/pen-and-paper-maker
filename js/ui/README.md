# Oberfläche – Kurzreferenz

## Neuer Bereich (`ui/<name>.js`, schon in `panels.js` eingetragen)
```js
import { html, useState, Btn } from './common.js';
import { useUI } from '../app.js';
export default function Panel({ app }) { … }      // Reiterinhalt; wird bei jeder Zustandsänderung neu gezeichnet
export function Overlay({ app }) { … }            // optional, dauerhaft über der Karte (Story-Karte …); selbst absolut positionieren
export function init(app) { return () => {}; }    // optional, einmal je Runde (Hintergrunddienste, z. B. app.on('npc', …))
export const badge = (app) => '';                 // optional, Zahl am Reiter
```
Eigene Styles ans Ende von `css/app.css`. Kein innerHTML; Nutzertexte nur über `Text` oder als Kind-Knoten.

## `app.js`
- `app.state | role ('gm'|'player') | me ('gm'|pid) | code | status`, `app.scene` / `app.sceneId` (GM: vorbereitete Szene, sonst aktive)
- `app.dispatch(type, payload, {quiet}) → Promise<{result}|{error}>` (Fehler erscheinen selbst als Hinweis; GM: Zustand sofort aktuell)
- `app.subscribe(fn)`, `app.on(typ|'*', fn) → off`, `app.emit({t,…})`
  Ereignisse: `ping focus sfx sound soundstop speech roll handout npc join speaking stamp measure zoom`
  (`sfx`, `sound {asset, vol}` und `soundstop` spielt/stoppt app.js selbst)
- Sprechende Figuren: `app.sendSpeech(cid, int16, privat) → Promise<{result|error}>` (Aufnahme aus `audio/speech.js`).
  Nur Host: `app.onSpeechInput = (pid, meta, buffer) => …` setzt der KI-Dienst (in `init`, beim Aufräumen wieder `null`),
  `app.dispatchAs(pid, 'npc.say', {…})`, `app.speak('all'|pid, {char, fx, sampleRate}, pcm)`
- `app.undo()/redo()`; `useApp()`; `useUI(key, initial) → [wert, set]`; ohne Hook: `app.get/set/watch(key, …)`
- UI-Schlüssel: `tool {id,…}`, `selection [tid]`, `tab`, `sideOpen`, `sheet` (cid, den chars.js zeigen soll), `viewScene` (GM),
  `storyNode`, `handout` (Sprungziel für story.js), `whisper` (pid), `chatAs` (cid), `preview`
- Karte: `app.map` (MapEngine oder null; `app.map.cv` ist das Canvas, `screenToCell`, `focus`, `fit`, `snapshot`).
  Stempeln: `app.set('tool', { id:'stamp', token:{ name, art, color, size, layer, char, … } })`.
  Kontextmenü erweitern: `app.contextItems.add(({x,y,token,ids}) => [{label, icon, onClick}])`
- `app.voice`: `join() leave() setMuted(b) setDeafened(b) setVolume(pid,v) getVolume(pid) level(pid)`, `.joined .muted .deafened .busy`;
  `app.speaking` (Set). Effekte setzen: `dispatch('voice.fx', {id, effect})`
- `app.volume('master'|'amb'|'sfx'|'music', v?)`, `app.inviteLink()`, `app.leave()`

## `common.js`
`html, h, render`, Preact-Hooks, `useErrorBoundary`, `cx`, `COLORS`
| Baustein | Signatur |
|---|---|
| `Icon` | `{name:'gi:…'|'…', size?, title?}` – einfarbig, nimmt `color` an |
| `Art` | `{art, color?, size?, name?, title?}` – jeder art-String; ohne Bild Initialen aus `name` |
| `Btn` | `{icon?, kind?:'primary'|'danger'|'ghost'|'tool', small?, active?, title, onClick, disabled?}` + Text; nur Symbol → `title` Pflicht |
| `Field` | `{label, hint?, group?}` (`group` bei mehreren Bedienelementen), Eingaben mit `class="input"` |
| `Toggle` / `Slider` | `{label, checked, onChange(b), hint?}` / `{label, value, min, max, step, onInput(n), format?}` |
| `ColorPick` | `{value, onChange(c), colors?}` |
| `Draft` | `{value, onSave(v), multiline?, type?, delay?, label?}` – **`key` = Datensatz-id setzen** |
| `Tabs` | `{tabs:[{id,name,icon?,badge?}], value, onChange(id), label}` |
| `Menu` / `openMenu(x,y,items)` | Einträge `{label, icon?, art?, color?, checked?, danger?, disabled?, sub?:[…], onClick}`, `{title}`, `'-'` |
| `Modal` | `{title, onClose, footer?, wide?}` + Inhalt |
| `openModal(close => vnode, {title, wide, onClose}) → close` | Zustandsbehafteter Inhalt als eigene Komponente |
| `toast(text, {kind:'ok'|'error'})`, `confirmBox(text,{title,ok,danger}) → Promise<bool>`, `promptBox(title,{label,value,multiline}) → Promise<string|null>` |
| `ArtPicker` / `pickArt({value,color,kinds}) → Promise<art|''|null>` | `{value, color, onChange(art), name?, size?, kinds?}` |
| `Text` | `{text}` – Mini-Markdown (Überschriften, Listen, Zitat, **fett**, *kursiv*) |
| `Empty` | `{icon?, title?}` + Text |
| `useAssets()`, `pickFile(accept, multiple) → Promise<File[]>`, `downloadBlob(blob,name)`, `copyText(text)` |

CSS-Helfer: `.row(.wrap|.end|.spread|.center) .grow .hint .frame .parchment .segmented .input.small`.

## Sonst nützlich
- `chat.js`: `rollDice(app, formel, {label, char, dc, adv})` (für Bogen-Würfe), `DieShape({sides, value})`
- `lobby.js`: `saveFile(state, players=true)` · `layout.js`: `mapItems({x,y,token})`
