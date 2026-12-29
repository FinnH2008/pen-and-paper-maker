// Mehrere Fenster für den zweiten Bildschirm: abgekoppelte Reiter, Karte und der Spielerbildschirm (TV/Beamer).
//
// Ein Nebenfenster hat keine eigene Verbindung und speichert keine Kampagne: Das Hauptfenster schickt ihm den Zustand
// (erst ganz, dann als Patches) per BroadcastChannel, das Nebenfenster schickt Aktionen dorthin zurück.
// Ton kommt nur aus dem Hauptfenster. Der Spielerbildschirm bekommt ausschließlich die Spielersicht (viewFor).
//
// Kanäle: `pnpm.win.<host>`            Nebenfenster → Hauptfenster
//         `pnpm.win.<host>.<fenster>`  Hauptfenster → genau dieses Nebenfenster
import { app, useApp, voice } from './app.js';
import { viewFor } from './core/view.js';
import { diff, applyPatch } from './core/patch.js';
import { isObj, uid } from './core/util.js';
import { audio } from './audio/audio.js';
import { getPref, setPref } from './store/db.js';
import { artImage, assetUrl, onAssets, setFetcher } from './store/assets.js';
import { PANELS, loadPanel } from './ui/panels.js';
import { html, render, useState, useEffect, useRef, Btn, Art, Text, Empty, Toggle, openMenu, toast, cx, UiRoot } from './ui/common.js';

const SCREEN = 'spieler', SCREEN_ID = '_screen', MAP = 'karte';
// Gemeinsamer Bedienzustand (wirkt in beide Richtungen) und Sprünge, die nur vom Nebenfenster zum Hauptfenster gehen.
const SHARED = ['viewScene', 'selection', 'tool', 'toolOpts', 'sheet', 'storyNode', 'handout', 'chatAs', 'whisper', 'adv', 'hiddenRoll'];
const JUMPS = ['tab', 'sideOpen'];
const SOUNDS = new Set(['sfx', 'sound', 'soundstop']);
const VOLUMES = ['master', 'amb', 'sfx', 'music'];

const params = new URLSearchParams(location.search);
const CHILD = params.get('fenster');

// Die KI läuft nur im Hauptfenster (Nebenfenster haben keine KI-Befehle).
const detachable = () => PANELS.filter((p) => p.roles.includes(app.role) && p.id !== 'ai');
const titleOf = (key) => (key === SCREEN ? 'Spielerbildschirm' : key === MAP ? 'Karte'
  : key === 'chat' ? 'Protokoll und Chat' : PANELS.find((p) => p.id === key)?.name || 'Fenster');

if (!document.querySelector('link[data-windows-css]')) {
  const link = Object.assign(document.createElement('link'), { rel: 'stylesheet', href: new URL('../css/windows.css', import.meta.url).href });
  link.dataset.windowsCss = '';
  document.head.append(link);
}

/* ═════ Hauptfenster ═════ */

function hostId() {
  let id = null;
  try { id = sessionStorage.getItem('pnpm.win'); } catch { /* ohne Speicher */ }
  id ||= uid('w');
  try { sessionStorage.setItem('pnpm.win', id); } catch { /* dann reißt die Verbindung beim Neuladen ab */ }
  return id;
}

const HOST = CHILD ? params.get('host') : hostId();
const BASE = 'pnpm.win.' + HOST;
const peers = new Map();   // Fenster → { out, sent, state, meta, ui }

function peer(key) {
  if (!peers.has(key)) peers.set(key, { out: new BroadcastChannel(`${BASE}.${key}`), sent: false, state: null, meta: '', ui: {} });
  return peers.get(key);
}

function post(p, msg) {
  try { p.out.postMessage(msg); } catch (e) { console.warn('Fenster:', e.message); }
}

function snapshot(key) {
  const s = app.state;
  if (key === SCREEN) {
    let state = null;
    if (app.role === 'gm' && s) {
      // Nur was der Bildschirm zeigt, und davon nur, was jede Person am Tisch sehen darf.
      const { log, journal, story, vc, voiceFx, audio: _sound, ...view } = viewFor(s, SCREEN_ID);
      state = view;
    }
    return { state, meta: { role: 'player', me: SCREEN_ID, code: app.code, status: { state: 'online', text: '' } } };
  }
  return {
    state: s,
    meta: {
      role: app.role, me: app.me, code: app.code, status: app.status, saving: app.saving,
      canUndo: app.canUndo, canRedo: app.canRedo, link: app.role ? app.inviteLink() : '',
      speaking: [...app.speaking], volumes: VOLUMES.map((k) => app.volume(k)),
      voice: {
        joined: voice.joined, muted: voice.muted, deafened: voice.deafened, busy: voice.busy,
        levels: Object.fromEntries(Object.keys(s?.vc || {}).map((id) => [id, voice.getVolume(id)])),
      },
    },
  };
}

function push(key) {
  const p = peer(key), { state, meta } = snapshot(key), json = JSON.stringify(meta);
  if (p.state?.id !== state?.id) p.ui = {};
  if (p.sent && isObj(p.state) && isObj(state)) {
    const patch = diff(p.state, state);
    if (patch.length || json !== p.meta) post(p, { t: 'patch', patch, meta });
  } else if (!p.sent || p.state !== state || json !== p.meta) post(p, { t: 'full', state, meta });
  Object.assign(p, { sent: true, state, meta: json });
}

function sendUi(key, name) {
  const value = app.ui[name], p = peer(key);
  if (value === undefined || key === SCREEN) return;
  const json = JSON.stringify(value);
  if (p.ui[name] === json) return;
  p.ui[name] = json;
  post(p, { t: 'ui', name, value });
}

const needAsset = (id) => new Promise((resolve) => {
  if (assetUrl(id)) return resolve({ result: true });
  const done = (ok) => { off(); clearTimeout(timer); resolve({ result: ok }); };
  const off = onAssets(() => { if (assetUrl(id)) done(true); });
  const timer = setTimeout(done, 20000, false);
});

// Alles, was ein Nebenfenster im Hauptfenster auslösen darf.
const CALLS = {
  dispatch: (action) => app.dispatch(action.type, action, { quiet: true }),
  sendSpeech: (cid, buffer, priv) => app.sendSpeech(cid, buffer, priv),
  undo: () => app.undo(),
  redo: () => app.redo(),
  setPassword: (pw) => app.setPassword(pw),
  newCode: () => app.newCode(),
  setProfile: (patch) => app.setProfile(patch),
  volume: (kind, v) => { app.volume(kind, v); },
  voiceJoin: () => voice.join(),
  voiceLeave: () => voice.leave(),
  voiceMuted: (b) => voice.setMuted(b),
  voiceDeafened: (b) => voice.setDeafened(b),
  voiceVolume: (pid, v) => voice.setVolume(pid, v),
  sfx: (id) => audio.sfx(id),
  playFile: (url, vol) => audio.playFile(url, vol),
  stopAll: () => audio.stopAll(),
  needAsset,
};

async function answer(key, { n, fn, args }) {
  if (!Object.hasOwn(CALLS, fn) || (key === SCREEN && fn !== 'needAsset')) return post(peer(key), { t: 'reply', n, res: { error: 'Von hier aus geht das nicht.' } });
  let res;
  try {
    const out = await CALLS[fn](...args);
    res = fn === 'dispatch' || fn === 'sendSpeech' || fn === 'setProfile' || fn === 'needAsset' ? out : { result: out };
  } catch (e) {
    console.error(e);
    res = { error: 'Das hat im Hauptfenster nicht geklappt.' };
  }
  push(key);   // erst der neue Zustand, dann die Antwort
  post(peer(key), { t: 'reply', n, res });
}

function hello(key) {
  Object.assign(peer(key), { sent: false, ui: {} });
  push(key);
  for (const name of SHARED) sendUi(key, name);
}

function startHub() {
  new BroadcastChannel(BASE).onmessage = ({ data }) => {
    const key = data?.key;
    if (typeof key !== 'string') return;
    if (data.t === 'bye') { peers.get(key)?.out.close(); peers.delete(key); return; }
    if (data.t === 'hello' || !peers.has(key)) hello(key);   // unbekannt: hier wurde neu geladen
    if (data.t === 'ping') post(peer(key), { t: 'pong' });
    else if (data.t === 'call') answer(key, data);
    else if (data.t === 'ui' && key !== SCREEN && (SHARED.includes(data.name) || JUMPS.includes(data.name))) {
      peer(key).ui[data.name] = JSON.stringify(data.value);
      app.set(data.name, data.value);
    }
  };
  app.subscribe(() => { for (const key of peers.keys()) push(key); });
  for (const name of SHARED) app.watch(name, () => { for (const key of peers.keys()) sendUi(key, name); });
  app.on('*', (ev) => {
    for (const [key, p] of peers) {
      // Der Spielerbildschirm erfährt nur, was an alle geht.
      if (key === SCREEN && !(app.role === 'gm' && ['ping', 'focus', 'handout'].includes(ev.t) && (ev.to ?? 'all') === 'all')) continue;
      push(key);
      post(p, { t: 'event', ev });
    }
  });
  addEventListener('pagehide', () => { for (const p of peers.values()) post(p, { t: 'bye' }); });
}

// Liegt ein zweiter Monitor an, landet der Spielerbildschirm in der App gleich dort im Vollbild.
async function secondScreen(tauri) {
  try {
    const x = window.screenX + window.outerWidth / 2, y = window.screenY + window.outerHeight / 2;
    const list = (await tauri.window.availableMonitors()).map((m) => {
      const f = m.scaleFactor || 1;
      return { x: m.position.x / f, y: m.position.y / f, w: m.size.width / f, h: m.size.height / f };
    });
    const other = list.length > 1 && list.find((r) => !(x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h));
    return other ? { x: other.x, y: other.y, fullscreen: true } : {};
  } catch { return {}; }
}

const handles = new Map();

export async function openWindow(key) {
  const url = new URL(location.href), title = titleOf(key);
  url.search = `?fenster=${encodeURIComponent(key)}&host=${HOST}`;
  url.hash = '';
  const [width, height] = key === MAP || key === SCREEN ? [1100, 760] : [460, 760];
  const tauri = window.__TAURI__;
  const failed = (e) => { console.error(e); toast('Das Fenster ließ sich nicht öffnen.', { kind: 'error' }); };
  if (tauri?.webviewWindow) {
    try {
      const { WebviewWindow } = tauri.webviewWindow, label = 'panel-' + key;
      const old = await WebviewWindow.getByLabel(label);
      if (old) return void await old.setFocus();
      const win = new WebviewWindow(label, { url: 'index.html' + url.search, title, width, height, ...(key === SCREEN ? await secondScreen(tauri) : {}) });
      win.once('tauri://error', failed);
    } catch (e) { failed(e); }
    return;
  }
  const old = handles.get(key);
  if (old && !old.closed) return old.focus();
  const win = window.open(url.href, `${HOST}-${key}`, `popup=yes,width=${width},height=${height}`);
  if (win) handles.set(key, win);
  else toast('Der Browser hat das Fenster blockiert. Erlaube Pop-ups für diese Seite.', { kind: 'error' });
}

function windowsMenu(e) {
  const r = e.currentTarget.getBoundingClientRect();
  openMenu(r.left, r.bottom + 4, [
    ...(app.role === 'gm' ? [
      { title: 'Für die Gruppe' },
      { label: 'Spielerbildschirm (TV/Beamer)', icon: 'tv', onClick: () => openWindow(SCREEN) },
      ...(peers.has(SCREEN) ? [{ label: 'Handout dort ausblenden', icon: 'sight-disabled', onClick: () => post(peer(SCREEN), { t: 'event', ev: { t: 'screen.hide' } }) }] : []),
    ] : []),
    { title: 'In eigenem Fenster' },
    { label: titleOf(MAP), icon: 'treasure-map', onClick: () => openWindow(MAP) },
    ...detachable().map((p) => ({ label: titleOf(p.id), icon: p.icon, onClick: () => openWindow(p.id) })),
  ]);
}

/** Knopf in der Kopfzeile. */
export const WindowsButton = () => html`<${Btn} kind="ghost" icon="tv" title="Fenster für den zweiten Bildschirm" aria-haspopup="menu" data-windows onClick=${windowsMenu}/>`;

/** Knopf neben den Reitern: den offenen Bereich abkoppeln. */
export const DetachButton = ({ id }) => detachable().some((p) => p.id === id) && html`<${Btn} kind="ghost" class="side-toggle win-detach"
  title=${`„${titleOf(id)}“ in eigenem Fenster öffnen`} data-detach=${id} onClick=${() => openWindow(id)}>⧉<//>`;

/* ═════ Nebenfenster ═════ */

let conn = 'wait';   // 'wait' | 'ok' | 'lost'

async function closeSelf() {
  const tauri = window.__TAURI__;
  if (tauri?.window) await tauri.window.getCurrentWindow().close();
  else window.close();
}

/** Aus dem App-Speicher dieses Fensters wird ein Spiegel des Hauptfensters. */
function mirror(key) {
  const up = new BroadcastChannel(BASE), down = new BroadcastChannel(`${BASE}.${key}`);
  const pending = new Map(), asked = new Set(), sent = {}, emit = app.emit;
  let n = 0, missed = 0, meta = {}, applying = false, touched = false, campaign;

  const send = (msg) => up.postMessage({ ...msg, key });
  const call = (fn, ...args) => new Promise((resolve) => {
    if (conn !== 'ok') return resolve({ error: 'Das Hauptfenster ist nicht erreichbar.' });
    pending.set(++n, resolve);
    send({ t: 'call', n, fn, args });
  });
  const say = (promise, quiet) => promise.then((r) => { if (r?.error && !quiet) toast(r.error, { kind: 'error' }); return r || {}; });

  Object.assign(app, {
    dispatch: (type, payload = {}, { quiet = false } = {}) => say(call('dispatch', { ...payload, type }), quiet),
    dispatchAs: async () => ({ error: 'Das geht nur im Hauptfenster.' }),
    sendSpeech: (cid, buffer, priv = false) => say(call('sendSpeech', cid, buffer, priv)),
    speak() {},
    host() {},
    join() {},
    leave: closeSelf,
    undo: () => { call('undo'); return true; },
    redo: () => { call('redo'); return true; },
    setPassword: (pw) => { call('setPassword', pw); },
    newCode: () => { call('newCode'); },
    setProfile: (patch) => say(call('setProfile', patch)),
    inviteLink: () => meta.link || '',
    volume: (kind, v) => {
      if (v !== undefined) return void call('volume', kind, v);
      return getPref('vol.' + kind, { master: 0.8, amb: 0.8, sfx: 0.9, music: 0.7 }[kind]);
    },
    emit: (ev) => { if (!SOUNDS.has(ev.t)) emit(ev); },
  });
  Object.defineProperties(app, { canUndo: { get: () => !!meta.canUndo }, canRedo: { get: () => !!meta.canRedo } });

  Object.assign(voice, {
    join: () => call('voiceJoin'),
    leave: () => { call('voiceLeave'); },
    announce() {},
    update() {},
    setMuted: (b) => { call('voiceMuted', b); },
    setDeafened: (b) => { call('voiceDeafened', b); },
    setVolume: (pid, v) => { call('voiceVolume', pid, v); },
    getVolume: (pid) => meta.voice?.levels?.[pid] ?? 1,
    level: () => 0,
  });

  // Kein Ton aus Nebenfenstern.
  Object.assign(audio, {
    unlock() {}, apply() {}, dice() {}, setVolume() {}, output: () => null,
    sfx: (id) => { call('sfx', id); },
    playFile: (url, vol) => { call('playFile', url, vol); },
    stopAll: () => { call('stopAll'); },
  });
  const play = HTMLMediaElement.prototype.play;
  HTMLMediaElement.prototype.play = function () { this.muted = true; return play.call(this); };

  const fetchAsset = async (id) => {
    if (asked.has(id)) return;
    asked.add(id);
    if ((await call('needAsset', id)).result) { setFetcher(fetchAsset); assetUrl(id); }
    else asked.delete(id);
  };
  setFetcher(fetchAsset);

  const take = (state, next) => {
    meta = next;
    if (state?.id !== campaign) { campaign = state?.id; app.ui = {}; }
    const { role, me, code, status, saving = 'saved', speaking = [] } = next;
    Object.assign(app, { state, role, me, code, status, saving, speaking: new Set(speaking) });
    if (next.voice) Object.assign(voice, { joined: next.voice.joined, muted: next.voice.muted, deafened: next.voice.deafened, busy: next.voice.busy });
  };
  const lost = () => {
    conn = 'lost';
    for (const resolve of pending.values()) resolve({ error: 'Das Hauptfenster ist nicht erreichbar.' });
    pending.clear();
    app.refresh();
  };

  down.onmessage = ({ data }) => {
    if (data.t === 'bye') return lost();
    missed = 0;
    const back = conn !== 'ok';
    if (data.t === 'full') { conn = 'ok'; take(data.state, data.meta); app.refresh(); return; }
    if (conn === 'wait') return;
    if (back) send({ t: 'hello' });   // nach einer Lücke alles neu holen
    conn = 'ok';
    if (data.t === 'patch' && !back) { take(applyPatch(app.state, data.patch), data.meta); app.refresh(); }
    else if (data.t === 'reply') { pending.get(data.n)?.(data.res); pending.delete(data.n); }
    else if (data.t === 'event') app.emit(data.ev);
    else if (data.t === 'ui') {
      sent[data.name] = JSON.stringify(data.value);
      applying = true;
      app.set(data.name, data.value);
      applying = false;
    }
  };

  // Erst weitergeben, wenn hier wirklich jemand etwas tut – nicht schon die Startwerte.
  for (const type of ['pointerdown', 'keydown', 'drop']) addEventListener(type, () => { touched = true; }, true);
  for (const name of [...SHARED, ...JUMPS]) {
    app.watch(name, () => {
      const value = app.ui[name], json = JSON.stringify(value);
      if (applying || !touched || value === undefined || (sent[name] === json && !JUMPS.includes(name))) return;
      sent[name] = json;
      send({ t: 'ui', name, value });
    });
  }

  addEventListener('pagehide', () => send({ t: 'bye' }));
  addEventListener('pageshow', (e) => { if (e.persisted) send({ t: 'hello' }); });
  send({ t: 'hello' });
  // Nachrichten werden auch in verdeckten Fenstern nicht gedrosselt, deshalb zählen verpasste Antworten statt Sekunden.
  setInterval(() => {
    if (missed++ >= 3 && conn !== 'lost') lost();
    send({ t: conn === 'wait' ? 'hello' : 'ping' });
  }, 1500);
}

/* ───── Bereiche und Karte ───── */

function Workspace({ name, ui }) {
  useApp();
  const [mods, setMods] = useState({});
  const cleanups = useRef(null);
  const wanted = () => PANELS.filter((p) => p.roles.includes(app.role) && p.id !== 'ai' && (name === MAP || p.id === name));
  const loaded = !!app.state && Object.keys(mods).length > 0;

  useEffect(() => {
    let dead = false;
    Promise.all(wanted().map(async (p) => [p.id, await loadPanel(p)])).then((list) => { if (!dead) setMods(Object.fromEntries(list)); });
    const offs = [];
    if (name === MAP) {
      addEventListener('keydown', ui.keys);
      offs.push(() => removeEventListener('keydown', ui.keys), app.on('handout', (ev) => { if (app.role !== 'gm') ui.showHandout(ev.id); }));
    }
    return () => { dead = true; offs.forEach((off) => off()); cleanups.current?.forEach((stop) => stop()); };
  }, []);
  useEffect(() => {
    if (!loaded || cleanups.current) return;
    cleanups.current = [];
    for (const m of Object.values(mods)) {
      try { const stop = m.init?.(app); if (typeof stop === 'function') cleanups.current.push(stop); } catch (e) { console.error(e); }
    }
  }, [loaded]);

  if (!app.state) return null;
  const { Safe, MapView, Banners, CombatBar, Players } = ui;
  if (name === MAP) {
    return html`<div class=${cx('game win-map', app.role)}><main class="stage">
      <${MapView}/><${Banners}/><${CombatBar}/><${Players}/>
      ${Object.entries(mods).map(([id, m]) => m.Overlay && html`<${Safe} key=${id}><${m.Overlay} app=${app}/><//>`)}
    </main></div>`;
  }
  if (!wanted().length) return html`<${Empty} icon="padlock" title="Hier nicht verfügbar">Diesen Bereich gibt es für dich nicht.<//>`;
  const Panel = mods[name]?.default;
  return html`<div class="win-panel"><div class="panel" role="tabpanel" data-panel=${name}>
    ${Panel ? html`<${Safe}><${Panel} app=${app}/><//>` : html`<p class="hint">Lade …</p>`}</div></div>`;
}

/* ───── Spielerbildschirm ───── */

async function fullscreen(on) {
  const tauri = window.__TAURI__;
  try {
    if (tauri?.window) {
      const win = tauri.window.getCurrentWindow();
      await win.setFullscreen(on ?? !(await win.isFullscreen()));
    } else if (document.fullscreenElement) await document.exitFullscreen();
    else if (on !== false) await document.documentElement.requestFullscreen();
  } catch (e) {
    console.warn(e);
    toast('Vollbild geht hier nicht.', { kind: 'error' });
  }
}

/** Aufgedeckter Teil einer Szene mit Nebel (etwas Rand, nie winzig) – sonst null: alles zeigen. */
export function revealedBox(scene) {
  if (!scene?.fog || scene.fog.mode === 'off') return null;
  let x0 = Infinity, y0 = Infinity, x1 = -1, y1 = -1;
  scene.fog.rows.forEach((row, y) => {
    const a = row.indexOf('1');
    if (a < 0) return;
    x0 = Math.min(x0, a); x1 = Math.max(x1, row.lastIndexOf('1') + 1); y0 = Math.min(y0, y); y1 = y + 1;
  });
  if (x1 < 0) return null;
  const w = Math.min(scene.w, Math.max(16, x1 - x0 + 4)), h = Math.min(scene.h, Math.max(10, y1 - y0 + 4));
  const at = (mid, size, max) => Math.max(0, Math.min(max - size, Math.round(mid - size / 2)));
  return { x: at((x0 + x1) / 2, w, scene.w), y: at((y0 + y1) / 2, h, scene.h), w, h };
}

function Screen() {
  useApp();
  const canvas = useRef(null), map = useRef(null), moved = useRef(false), rest = useRef(0);
  const [ready, setReady] = useState(false);
  const [idle, setIdle] = useState(false);
  const [handouts, setHandouts] = useState(() => getPref('screen.handouts', true));
  const [shown, setShown] = useState('');

  const wake = () => {
    setIdle(false);
    clearTimeout(rest.current);
    rest.current = setTimeout(() => setIdle(true), 3000);
  };
  const frame = () => map.current?.fit(revealedBox(app.scene));
  const fit = () => { moved.current = false; frame(); };

  useEffect(() => {
    let dead = false, resize = 0;
    import('./map/engine.js').then(({ MapEngine }) => {
      if (dead) return;
      map.current = new MapEngine(canvas.current, { getArt: artImage });
      map.current.setTool({ id: 'pan' });
      setReady(true);
    });
    const refit = () => { clearTimeout(resize); resize = setTimeout(() => { if (!moved.current) frame(); }, 150); };
    const keys = (e) => {
      if (e.key === 'f') fullscreen();
      else if (e.key === '0') fit();
      else if (e.key === 'Escape') { setShown(''); fullscreen(false); }
    };
    addEventListener('resize', refit);
    addEventListener('keydown', keys);
    const offs = [
      onAssets(() => map.current?.invalidate()),
      app.on('ping', (ev) => map.current?.ping(ev.x, ev.y, ev.color, ev.name)),
      app.on('focus', (ev) => { moved.current = true; map.current?.focus(ev.x, ev.y); }),
      app.on('handout', (ev) => setShown(ev.id)),
      app.on('screen.hide', () => setShown('')),
    ];
    wake();
    return () => {
      dead = true;
      clearTimeout(resize); clearTimeout(rest.current);
      removeEventListener('resize', refit);
      removeEventListener('keydown', keys);
      offs.forEach((off) => off());
      map.current?.destroy();
    };
  }, []);

  useEffect(() => {
    if (!ready) return;
    const s = app.state;
    map.current.setScene(app.scene, { gm: false, me: SCREEN_ID, chars: s?.chars || {}, players: s?.players || {}, system: s?.system || {}, combat: s?.combat, preview: false });
  });
  useEffect(() => { moved.current = false; }, [app.sceneId]);
  // Deckt sich mehr auf, wandert der Ausschnitt mit – solange niemand selbst geschoben hat.
  const box = JSON.stringify(revealedBox(app.scene));
  useEffect(() => { if (ready && !moved.current) frame(); }, [ready, app.sceneId, box]);

  const h = handouts && app.state?.handouts?.[shown];
  const touch = () => { moved.current = true; };
  return html`<div class=${cx('screen', idle && 'idle')} onPointerMove=${wake} onPointerDown=${wake}>
    <canvas ref=${canvas} aria-label=${`Karte ${app.scene?.name || ''}`} onPointerDown=${touch} onWheel=${touch} onDblClick=${() => fullscreen()}></canvas>
    ${!app.scene && html`<div class="screen-empty"><${Empty} icon="treasure-map" title="Gleich geht es los">Die Spielleitung bereitet den Tisch.<//></div>`}
    ${h && html`<div class="screen-handout" onClick=${() => setShown('')}><article class="handout parchment">
      <h2>${h.title || 'Handout'}</h2>${h.art && html`<${Art} art=${h.art} name=${h.title} class="handout-art" size="100%"/>`}<${Text} text=${h.text}/></article></div>`}
    <div class="screen-bar frame">
      <${Btn} small kind="primary" icon="expand" onClick=${() => fullscreen()}>Vollbild (F)<//>
      <${Btn} small onClick=${fit}>Ganze Karte<//>
      <${Toggle} label="Handouts zeigen" checked=${handouts} onChange=${(v) => { setPref('screen.handouts', v); setHandouts(v); }}/>
    </div>
  </div>`;
}

/** Start eines Nebenfensters (aus app.js, statt Lobby und Spieltisch). */
export async function startChild(key) {
  document.title = `${titleOf(key)} – Pen & Paper`;
  mirror(key);
  const ui = key === SCREEN ? null : await import('./ui/layout.js');
  const Root = () => {
    useApp();
    const note = conn === 'lost' ? ['Das Hauptfenster ist geschlossen', 'Dieses Fenster zeigt nichts mehr an. Sobald das Hauptfenster wieder da ist, geht es hier weiter.']
      : conn === 'wait' ? ['Verbinde mit dem Hauptfenster …', '']
      : !app.role || (!app.state && key !== SCREEN) ? ['Gerade läuft keine Runde', 'Öffne im Hauptfenster einen Tisch.'] : null;
    return html`
      ${conn !== 'wait' && app.role && (key === SCREEN ? html`<${Screen}/>` : html`<${Workspace} key=${app.role} name=${key} ui=${ui}/>`)}
      ${note && html`<div class="win-note" role="alert"><h2>${note[0]}</h2>${note[1] && html`<p>${note[1]}</p>`}
        ${conn !== 'wait' && html`<${Btn} onClick=${closeSelf}>Fenster schließen<//>`}</div>`}
      <${UiRoot}/>`;
  };
  const root = document.getElementById('app');
  root.textContent = '';
  render(html`<${Root}/>`, root);
}

if (!CHILD) startHub();
