// Laufzeit-Store: hält den Zustand, verbindet Netz, Speicher, Ton, Sprach-Chat und Oberfläche.
import { applyAction } from './core/actions.js';
import { viewFor } from './core/view.js';
import { migrate, addLog, voiceEffectFor } from './core/state.js';
import { diff, getIn, setIn, delIn } from './core/patch.js';
import { uid, roomCode } from './core/util.js';
import { Host } from './net/host.js';
import { Client } from './net/client.js';
import { makePeer, normCode } from './net/peer.js';
import { saveCampaign, loadCampaign, getAsset, getPref, setPref } from './store/db.js';
import { assetUrl, setFetcher, receiveAsset, onAssets } from './store/assets.js';
import { audio } from './audio/audio.js';
import { VoiceChat } from './audio/voice.js';
import { init as initAi } from './ai/service.js';
import { playSpeech, stopSpeech } from './audio/speech.js';
import { html, render, useState, useLayoutEffect, useCallback, toast, UiRoot } from './ui/common.js';

const SESSION = 'pnpm.session';
const subscribers = new Set(), handlers = new Map(), uiWatch = new Map(), history = [], future = [];
let host = null, client = null, queued = false;

const safe = (fn, arg) => { try { fn(arg); } catch (e) { console.error(e); } };
function notify() {
  if (queued) return;
  queued = true;
  queueMicrotask(() => { queued = false; for (const fn of [...subscribers]) safe(fn, app); });
}
const session = {
  get() { try { return JSON.parse(sessionStorage.getItem(SESSION)); } catch { return null; } },
  set(v) { try { v ? sessionStorage.setItem(SESSION, JSON.stringify(v)) : sessionStorage.removeItem(SESSION); } catch { /* ohne Speicher */ } },
};

export const app = {
  state: null,
  role: null,                 // null (Startseite) | 'gm' | 'player'
  me: null,                   // 'gm' | pid
  code: '',
  status: { state: 'idle', text: '' },
  notice: null,               // Meldung für die Startseite
  saving: 'saved',            // 'saved' | 'saving' | 'error'
  speaking: new Set(),
  map: null,                  // MapEngine, solange die Karte sichtbar ist
  onSpeechInput: null,        // nur Host: (pid, meta, int16Buffer) → {result|error}; setzt der KI-Dienst
  ui: {},
  contextItems: new Set(),    // fn({x,y,token,ids}) → Menüeinträge für die Karte

  subscribe(fn) { subscribers.add(fn); return () => subscribers.delete(fn); },
  on(type, fn) {
    if (!handlers.has(type)) handlers.set(type, new Set());
    handlers.get(type).add(fn);
    return () => handlers.get(type)?.delete(fn);
  },
  emit(ev) {
    if (ev.t === 'sfx') audio.sfx(ev.id);
    else if (ev.t === 'sound') playSound(ev);
    else if (ev.t === 'soundstop') stopSounds();
    for (const type of [ev.t, '*']) for (const fn of [...(handlers.get(type) || [])]) safe(fn, ev);
  },

  // UI-Zustand, den mehrere Bausteine teilen (Werkzeug, Auswahl, offener Reiter …).
  get(key, initial) { if (!(key in app.ui)) app.ui[key] = initial; return app.ui[key]; },
  set(key, value) {
    const next = typeof value === 'function' ? value(app.ui[key]) : value;
    if (Object.is(app.ui[key], next)) return;
    app.ui[key] = next;
    for (const fn of [...(uiWatch.get(key) || [])]) safe(fn);
    if (key === 'viewScene') notify();
  },
  watch(key, fn) {
    if (!uiWatch.has(key)) uiWatch.set(key, new Set());
    uiWatch.get(key).add(fn);
    return () => uiWatch.get(key).delete(fn);
  },

  /** Szene, die hier gezeigt wird – die GM darf eine andere vorbereiten als die aktive. */
  get sceneId() {
    const s = app.state, v = app.ui.viewScene;
    if (!s) return '';
    return app.role === 'gm' && v && s.scenes[v] ? v : s.scene;
  },
  get scene() { return app.state?.scenes?.[app.sceneId] || null; },

  /** Aktion ausführen (GM sofort, Spieler über den Host). Löst immer mit { result } oder { error } auf. */
  dispatch(type, payload = {}, { quiet = false } = {}) {
    const action = { ...payload, type };
    let res;
    if (app.role === 'gm') res = Promise.resolve(apply(action, { role: 'gm' }));
    else if (client) res = client.send(action);
    else res = Promise.resolve({ error: 'Gerade läuft keine Runde.' });
    return res.then((r) => { if (r.error && !quiet) toast(r.error, { kind: 'error' }); return r; });
  },

  /** Nur Host: Aktion im Namen einer Person (pid oder 'gm') ausführen, z. B. erkannte Sprache als npc.say. */
  dispatchAs(pid, type, payload = {}) {
    return Promise.resolve(apply({ ...payload, type }, pid === 'gm' ? { role: 'gm' } : { role: 'player', id: pid }));
  },

  /** Aufgenommene Sprache (Int16Array 16 kHz mono) an eine Figur richten. */
  sendSpeech(char, buffer, priv = false) {
    const meta = { kind: 'stt', char, private: !!priv }, data = toBuffer(buffer);
    let res;
    if (app.role === 'gm') res = speechInput('gm', meta, data);
    else if (client) res = client.sendBlob(meta, data);
    else res = Promise.resolve({ error: 'Gerade läuft keine Runde.' });
    return res.then((r) => { if (r.error) toast(r.error, { kind: 'error' }); return r; });
  },

  /** Nur Host: gesprochene Figur an 'all' oder eine pid schicken (PCM s16le) – die Spielleitung hört immer mit. */
  speak(to, meta, buffer) {
    if (app.role !== 'gm') return;
    const data = toBuffer(buffer), full = { ...meta, kind: 'speech' };
    if (to !== 'gm') host?.sendBlob(to, full, data);
    playBlob(full, data);
  },

  get canUndo() { return history.length > 0; },
  get canRedo() { return future.length > 0; },
  undo() { return step(history, future); },
  redo() { return step(future, history); },

  /* ───── Runde öffnen, beitreten, verlassen ───── */

  host(campaign, { password } = {}) {
    app.leave();
    audio.unlock();
    const state = migrate(campaign);
    let code = getPref('code.' + state.id);
    if (!code) setPref('code.' + state.id, (code = roomCode()));
    if (password !== undefined) setPref('pw.' + state.id, password || undefined);
    Object.assign(app, { role: 'gm', me: 'gm', state, code, notice: null, saving: 'saved' });
    session.set({ role: 'gm', id: state.id });
    openHost();
    sideEffects(null, state);
    save();
    notify();
  },

  join({ code, name, color, password = '' }) {
    app.leave();
    audio.unlock();
    let secret = getPref('secret');
    if (!secret) setPref('secret', (secret = uid('p', 32)));
    setPref('name', name);
    setPref('color', color);
    Object.assign(app, { role: 'player', me: null, state: null, code: normCode(code), notice: null });
    session.set({ role: 'player', code: app.code, password });
    const c = client = new Client({
      code: app.code,
      profile: { name, color, secret, password },
      onState: (next) => {
        if (client !== c) return;
        const prev = app.state;
        app.me = c.pid;
        app.state = next;
        sideEffects(prev, next);
        notify();
      },
      onEvent: (ev) => client === c && app.emit(ev),
      onStatus: (status) => {
        if (client !== c) return;
        app.status = status;
        if (['denied', 'kicked', 'replaced', 'error'].includes(status.state)) {
          const lastCode = app.code;
          app.leave();
          app.notice = { kind: status.state, text: status.text, code: lastCode };
        } else if (status.state === 'online') {
          app.me = c.pid;
          if (voice.joined) voice.announce();
        }
        notify();
      },
      onAsset: receiveAsset,
      onBlob: (meta, buffer) => { if (client === c) playBlob(meta, buffer); },
    });
    setFetcher((id) => c.needAsset(id));
    c.start();
    notify();
  },

  /** Profil des Spielers ändern (bleibt auch nach Neuverbinden erhalten). */
  setProfile(patch) {
    if (patch.name) setPref('name', patch.name);
    if (patch.color) setPref('color', patch.color);
    if (client) Object.assign(client.profile, patch);
    return app.dispatch('player.set', patch);
  },

  leave() {
    voice.leave();
    if (app.role === 'gm') { save(); const h = host; host = null; h?.stop(); }
    if (client) { const c = client; client = null; c.stop(); }
    setFetcher(null);
    audio.apply({ amb: {}, music: null });
    stopSounds();
    history.length = future.length = 0;
    session.set(null);
    Object.assign(app, { role: null, me: null, state: null, code: '', status: { state: 'idle', text: '' }, ui: {}, speaking: new Set() });
    notify();
  },

  dismissNotice() { app.notice = null; notify(); },
  refresh() { notify(); },

  /* ───── Einstellungen der Spielleitung ───── */

  get password() { return app.state ? getPref('pw.' + app.state.id, '') : ''; },
  setPassword(pw) {
    setPref('pw.' + app.state.id, pw || undefined);
    if (host) host.password = String(pw || '').slice(0, 100);
    notify();
  },
  newCode() {
    app.code = roomCode();
    setPref('code.' + app.state.id, app.code);
    openHost();
    notify();
  },
  inviteLink() {
    // Die Adresse der App oder des eigenen Rechners kann niemand sonst öffnen: dann nur den Code weitergeben.
    if (window.__TAURI__ || /^(localhost|127\.|\[::1\])/.test(location.hostname)) return '';
    const url = new URL(location.href), signal = url.searchParams.get('signal');
    url.search = url.hash = '';
    url.searchParams.set('raum', app.code);
    if (signal) url.searchParams.set('signal', signal);
    return url.href;
  },

  volume(kind, v) {
    if (v !== undefined) { setPref('vol.' + kind, v); audio.setVolume(kind, v); notify(); }
    return getPref('vol.' + kind, { master: 0.8, amb: 0.8, sfx: 0.9, music: 0.7 }[kind]);
  },
};

export function useApp() {
  const [, force] = useState(0);
  useLayoutEffect(() => app.subscribe(() => force((n) => n + 1)), []);
  return app;
}

export function useUI(key, initial) {
  const [, force] = useState(0);
  const value = app.get(key, initial);
  useLayoutEffect(() => {
    const off = app.watch(key, () => force((n) => n + 1));
    if (app.ui[key] !== value) force((n) => n + 1);
    return off;
  }, [key]);
  return [value, useCallback((v) => app.set(key, v), [key])];
}

/* ───── Zustand ändern ───── */

// npc.* fehlt mit Absicht: Was Figuren sagen und sich merken, nimmt „Rückgängig“ nicht zurück.
const UNDOABLE = /^(set|del|merge|batch|tokens\.|terrain\.|fog\.|draw\.|token\.|char\.|combat\.|scene\.|story\.|handout\.|log\.clear)/;
const LIVE = new Set(['log', 'players', 'vc', 'voiceFx', 'updated', 'audio']);   // wird nie zurückgedreht
const undoPatch = (before, after, type) => diff(after, before).filter(([p]) => (type === 'log.clear' ? p[0] === 'log' : !LIVE.has(p[0])));

function record(before, after, type) {
  if (!UNDOABLE.test(type)) return;
  const patch = undoPatch(before, after, type);
  if (!patch.length) return;
  const now = Date.now(), last = history.at(-1);
  // Ein Pinselstrich oder Ziehen ist ein Schritt.
  if (last && last.type === type && now - last.at < 600) { last.patch = [...patch, ...last.patch]; last.at = now; }
  else history.push({ type, patch, at: now });
  if (history.length > 150) history.shift();
  future.length = 0;
}

function step(from, to) {
  const entry = from.pop();
  if (!entry || app.role !== 'gm') return false;
  const before = app.state;
  let s = before;
  for (const p of entry.patch) {
    // Was inzwischen gelöscht wurde, wird nicht halb wiederbelebt.
    if (p[0].length > 1 && getIn(s, p[0].slice(0, -1)) === undefined) continue;
    s = p.length > 1 ? setIn(s, p[0], p[1]) : delIn(s, p[0]);
  }
  to.push({ type: entry.type, patch: undoPatch(before, s, entry.type), at: 0 });
  setState(setIn(s, ['updated'], Date.now()));
  return true;
}

function setState(next) {
  const prev = app.state;
  app.state = next;
  host?.sync();
  saveSoon();
  sideEffects(prev, next);
  notify();
}

function apply(action, actor) {
  const before = app.state;
  if (!before || app.role !== 'gm') return { error: 'Gerade läuft keine Runde.' };
  const r = applyAction(before, action, actor);
  if (r.error) return { error: r.error };
  if (r.state !== before) {
    if (actor.role === 'gm') record(before, r.state, action.type);
    setState(r.state);
  }
  if (action.type === 'player.kick') host?.kick(action.id);
  for (const ev of r.events) {
    if (ev.to !== 'gm') host?.event(ev);
    if ((ev.to ?? 'all') === 'all' || ev.to === 'gm') app.emit(ev);
  }
  return { result: r.result };
}

/* ───── Host ───── */

function openHost() {
  host?.stop();
  const h = host = new Host({
    code: app.code,
    password: app.password,
    getState: () => app.state,
    viewFor,
    dispatch: (action, actor) => apply(action, actor),
    onJoin,
    onLeave,
    onStatus: (status) => { if (host !== h) return; app.status = status; notify(); },
    onBlob: (pid, meta, buffer) => (host !== h ? undefined : speechInput(pid, meta, buffer).then((r) => {
      if (r.error) toast(`Spracheingabe von ${app.state?.players[pid]?.name || 'jemandem'}: ${r.error}`, { kind: 'error' });
      return r;
    })),
    async readAsset(id) {
      const a = await getAsset(id);
      return a?.blob ? { meta: { kind: a.kind, name: a.name, type: a.type }, buffer: await a.blob.arrayBuffer() } : null;
    },
  });
  h.start();
}

function onJoin({ name, color, secret }) {
  if (!app.state) return null;
  const now = Date.now();
  const old = Object.values(app.state.players).find((p) => p.secret === secret);
  const pid = old && old.id !== 'gm' ? old.id : uid('p');
  let s = setIn(app.state, ['players', pid], { ...old, id: pid, name, color, secret, online: true, seen: now });
  if (!old || (!old.online && now - (old.seen || 0) > 60000)) {
    s = addLog(s, { type: 'sys', text: old ? `${name} ist wieder da.` : `${name} setzt sich an den Tisch.` }, now).state;
  }
  setState(s);
  app.emit({ t: 'join', pid });
  return { pid };
}

function onLeave(pid) {
  if (!app.state?.players[pid]) return;
  let s = setIn(app.state, ['players', pid, 'online'], false);
  s = setIn(s, ['players', pid, 'seen'], Date.now());
  setState(delIn(s, ['vc', pid]));
}

/* ───── Speichern ───── */

let saveTimer = 0, dirtySince = 0;
function saveSoon() {
  if (app.role !== 'gm') return;
  if (app.saving === 'saved') app.saving = 'saving';
  dirtySince ||= Date.now();
  clearTimeout(saveTimer);
  saveTimer = setTimeout(save, Date.now() - dirtySince > 5000 ? 0 : 700);
}

async function save() {
  clearTimeout(saveTimer);
  dirtySince = 0;
  if (app.role !== 'gm' || !app.state) return;
  const s = app.state;
  let result = 'saved';
  try { await saveCampaign(s); } catch (e) { result = 'error'; toast(e.message, { kind: 'error' }); }
  if (app.state === s && app.saving !== result) { app.saving = result; notify(); }
}

/* ───── Soundboard und sprechende Figuren ───── */

let soundRun = 0;   // zählt bei „Alles stoppen“, damit Nachzügler schweigen
const toBuffer = (b) => (ArrayBuffer.isView(b) ? b.buffer.slice(b.byteOffset, b.byteOffset + b.byteLength) : b);

function playSound({ asset, vol }) {
  const run = soundRun, play = (url) => { if (url && run === soundRun) audio.playFile(url, vol); };
  const url = urlOf(asset);       // fehlt die Datei, holt assetUrl sie beim Host (needAsset)
  if (url) return play(url);
  const done = (u) => { off(); clearTimeout(timer); play(u); };
  const off = onAssets(() => { const u = urlOf(asset); if (u) done(u); });
  const timer = setTimeout(done, 12000);   // viel zu spät wäre schlimmer als gar nicht
}

function stopSounds() {
  soundRun++;
  audio.stopAll();
  stopSpeech();
}

function playBlob(meta, buffer) {
  if (meta?.kind !== 'speech' || !buffer || !app.role) return;
  app.emit({ t: 'speech', char: meta.char });
  playSpeech(buffer, meta.sampleRate, meta.fx || '').catch((e) => console.warn(e.message));
}

function speechInput(pid, meta, buffer) {
  if (meta?.kind !== 'stt') return Promise.resolve({ error: 'Unbekannte Daten.' });
  if (!app.onSpeechInput) return Promise.resolve({ error: 'Die Spracherkennung läuft gerade nicht.' });
  return Promise.resolve().then(() => app.onSpeechInput(pid, meta, buffer)).then((r) => r || {}, (e) => {
    console.error(e);
    return { error: 'Die Aufnahme konnte nicht verarbeitet werden.' };
  });
}

/* ───── Ton und Sprach-Chat ───── */

const urlOf = (id) => assetUrl(String(id).replace(/^up:/, ''));

function sideEffects(prev, next) {
  if (prev?.audio !== next?.audio) audio.apply(next?.audio, urlOf);
  voice.update();
}

export const voice = {
  chat: null, joined: false, muted: false, deafened: false, busy: false,
  async join() {
    voice.chat ??= new VoiceChat({
      makePeer: () => makePeer(),
      onLocalPeer: (peer) => app.dispatch('voice.set', { peer, muted: voice.muted }, { quiet: true }),
      onSpeaking: (ids) => { app.speaking = ids; app.emit({ t: 'speaking', ids }); notify(); },
      onError: (text) => toast(text, { kind: 'error' }),
    });
    voice.busy = true;
    notify();
    const ok = await voice.chat.join();
    voice.busy = false;
    voice.joined = !!ok && !!app.role;
    if (ok && !app.role) voice.chat.leave();
    voice.update();
    notify();
    return voice.joined;
  },
  announce() {
    const peer = voice.chat?.peer?.id;
    if (peer) app.dispatch('voice.set', { peer, muted: voice.muted }, { quiet: true });
  },
  leave() {
    if (!voice.chat) return;
    const was = voice.joined;
    voice.joined = false;
    voice.chat.leave();
    if (was && app.role) app.dispatch('voice.leave', {}, { quiet: true });
    app.speaking = new Set();
    notify();
  },
  setMuted(b) { voice.muted = !!b; voice.chat?.setMuted(b); if (voice.joined) voice.announce(); notify(); },
  setDeafened(b) { voice.deafened = !!b; voice.chat?.setDeafened(b); notify(); },
  setVolume(pid, v) { voice.chat?.setVolume(pid, v); notify(); },
  getVolume(pid) { return voice.chat?.getVolume(pid) ?? 1; },
  level(pid) { return voice.chat?.level(pid) ?? 0; },
  update() {
    const s = app.state;
    if (!voice.joined || !s) return;
    let fx = s.voiceFx;
    if (app.role === 'gm') {
      fx = {};
      for (const id of ['gm', ...Object.keys(s.players)]) fx[id] = voiceEffectFor(s, id);
    }
    voice.chat.update({ vc: s.vc, voiceFx: fx, me: app.me });
  },
};
app.voice = voice;

/* ───── Start ───── */

async function boot() {
  // Nebenfenster spiegeln nur das Hauptfenster: keine eigene Verbindung, keine KI, kein Speichern.
  const fenster = new URLSearchParams(location.search).get('fenster');
  if (fenster) return (await import('./windows.js')).startChild(fenster);
  initAi(app);   // KI und sprechende Figuren; wirkt nur beim Host
  for (const kind of ['master', 'amb', 'sfx', 'music']) audio.setVolume(kind, app.volume(kind));
  onAssets(() => { if (app.state?.audio?.music) audio.apply(app.state.audio, urlOf); });
  addEventListener('pagehide', () => { save(); });
  addEventListener('visibilitychange', () => { if (document.visibilityState === 'hidden') save(); });
  addEventListener('beforeunload', (e) => {
    if (app.role === 'gm' && Object.values(app.state?.players || {}).some((p) => p.online)) e.preventDefault();
  });

  const [{ default: Lobby }, { default: Game }] = await Promise.all([import('./ui/lobby.js'), import('./ui/layout.js')]);
  const Root = () => {
    useApp();
    return html`${app.role ? html`<${Game} key=${app.role}/>` : html`<${Lobby}/>`}<${UiRoot}/>`;
  };
  const root = document.getElementById('app');
  root.textContent = '';
  render(html`<${Root}/>`, root);

  // Nach dem Neuladen wieder an den Tisch.
  const last = session.get(), wanted = new URLSearchParams(location.search).get('raum');
  try {
    if (last?.role === 'gm' && !wanted) {
      const campaign = await loadCampaign(last.id);
      if (campaign) app.host(campaign);
    } else if (last?.role === 'player' && (!wanted || normCode(wanted) === last.code)) {
      app.join({ code: last.code, password: last.password, name: getPref('name', 'Spieler'), color: getPref('color', '#5b9bd5') });
    }
  } catch (e) {
    session.set(null);
    toast(e.message, { kind: 'error' });
  }
}

window.pnpm = app;
boot().catch((e) => {
  console.error(e);
  document.getElementById('app').textContent = 'Die App konnte nicht starten. Bitte lade die Seite neu.';
});
