// Der Host (Browser der Spielleitung): nimmt Spieler an, prüft ihre Nachrichten und schickt jedem nur seine Sicht.
import { diff } from '../core/patch.js';
import { isObj, str } from '../core/util.js';
import { safeKey } from '../core/state.js';
import {
  makePeer, hostId, normCode, sendMsg, receiver,
  PROTOCOL, MAX_UP, MAX_ASSET, ASSET_CHUNK, ASSET_ID,
} from './peer.js';

const HELLO_MS = 20000, SILENT_MS = 60000, MAX_PENDING = 16, SYNC_MS = 30;
// Uploads von Spielern: nur Sprachaufnahmen, klein, und höchstens zwei gleichzeitig in Arbeit.
const MAX_BLOB_UP = 1.5 * 1024 * 1024, MAX_BLOB_BUSY = 2;

// Vorratsbehälter zur Ratenbegrenzung.
function bucket(size, perSec) {
  let left = size, at = Date.now();
  return (n = 1) => {
    const now = Date.now();
    left = Math.min(size, left + ((now - at) / 1000) * perSec);
    at = now;
    if (left < n) return false;
    left -= n;
    return true;
  };
}

// Begrenzt Tiefe und Menge und verbietet gefährliche Schlüssel.
function sane(v, depth = 0, count = { n: 0 }) {
  if (++count.n > 40000 || depth > 12) return false;
  if (typeof v === 'string') return v.length <= 100000;
  if (v === null || typeof v !== 'object') return true;
  return Object.keys(v).every((k) => k !== '__proto__' && k !== 'prototype' && k !== 'constructor' && sane(v[k], depth + 1, count));
}

function cleanProfile(p) {
  if (!isObj(p) || typeof p.secret !== 'string' || p.secret.length < 6 || p.secret.length > 128) return null;
  const name = str(p.name, 200).replace(/[\u0000-\u001f\u007f\u202a-\u202e\u2066-\u2069]/g, '').trim().slice(0, 40);
  const color = /^#[0-9a-f]{6}$/i.test(p.color) ? p.color : '#5b9bd5';
  return { name: name || 'Spieler', color, secret: p.secret };
}

// Von der Angabe eines Spielers bleibt nur, was bekannt und gültig ist.
const uploadMeta = (m) => (isObj(m) && m.kind === 'stt' && safeKey(m.char) ? { kind: 'stt', char: m.char, private: m.private === true } : null);

// Wartet, bis der Sendepuffer wieder Platz hat.
async function drain(conn) {
  const dc = conn.dataChannel;
  while (dc && dc.readyState === 'open' && dc.bufferedAmount > 1 << 20) {
    dc.bufferedAmountLowThreshold = 1 << 19;
    await new Promise((res) => {
      const done = () => { clearTimeout(timer); dc.removeEventListener('bufferedamountlow', done); res(); };
      const timer = setTimeout(done, 1000);
      dc.addEventListener('bufferedamountlow', done);
    });
  }
}

export class Host {
  constructor({ code, password = '', getState, viewFor, dispatch, onJoin, onLeave, onStatus, readAsset, onBlob, maxPlayers = 16 }) {
    Object.assign(this, { getState, viewFor, dispatch, onJoin, onLeave, onStatus, readAsset, onBlob, maxPlayers });
    this.code = normCode(code);
    this.password = str(password, 100);
    this.peer = null;
    this.conns = new Set();
    this.stopped = true;
    this._fails = [];
    this._uploads = new Map();   // pid → Ratenbegrenzung; gilt auch nach neuem Verbinden
  }

  // Löst mit true auf, sobald der Raum offen ist, mit false bei endgültigem Fehler.
  start() {
    if (!this.stopped) return this._ready;
    this.stopped = false;
    this._tries = 0;
    this._idTries = 0;
    this._ready = new Promise((res) => { this._resolve = res; });
    this._sweep = setInterval(() => {
      for (const c of this.conns) if (Date.now() - c.seen > SILENT_MS) this._close(c);
    }, 10000);
    this._openPeer();
    return this._ready;
  }

  stop() {
    if (this.stopped) return;
    this.stopped = true;
    clearTimeout(this._timer); clearTimeout(this._retryTimer); clearInterval(this._sweep);
    this._timer = this._retryTimer = null;
    for (const c of [...this.conns]) { sendMsg(c.conn, { t: 'bye' }); this._close(c, 300); }
    const peer = this.peer;
    this.peer = null;
    setTimeout(() => peer?.destroy(), 350);
    this._resolve(false);
    this._status('stopped', 'Runde beendet.');
  }

  // Nach jeder Änderung aufrufen; mehrere Aufrufe werden gebündelt.
  sync() {
    if (!this.stopped) this._timer ??= setTimeout(() => this.flush(), SYNC_MS);
  }

  flush() {
    clearTimeout(this._timer);
    this._timer = null;
    if (this.stopped) return;
    const state = this.getState();
    if (state) for (const c of this.conns) if (c.view) this._sendView(c, state);
  }

  event(ev) {
    if (!isObj(ev) || this.stopped) return;
    this.flush();   // erst der Zustand, dann das Ereignis dazu
    const to = ev.to ?? 'all';
    for (const c of this.conns) if (c.view && (to === 'all' || to === c.pid)) sendMsg(c.conn, { t: 'event', ev });
  }

  // Schickt Daten (z. B. eine erzeugte Stimme) an alle oder an eine Person. Löst auf, wenn alles verschickt ist.
  sendBlob(to, meta, buffer) {
    const data = ArrayBuffer.isView(buffer) ? new Uint8Array(buffer.buffer, buffer.byteOffset, buffer.byteLength).slice().buffer
      : buffer instanceof ArrayBuffer ? buffer.slice(0) : null;   // Kopie: der Aufrufer darf seine weiterverwenden
    if (this.stopped || !isObj(meta) || !data?.byteLength || data.byteLength > MAX_ASSET) return Promise.resolve(false);
    this.flush();
    const start = { t: 'blob-start', meta, size: data.byteLength };
    const jobs = [...this.conns].filter((c) => c.view && (to === 'all' || to === c.pid))
      .map((c) => this._transfer(c, start, data, { t: 'blob-end' }));
    return Promise.all(jobs).then(() => true);
  }

  kick(pid) {
    for (const c of [...this.conns]) {
      if (c.pid !== pid) continue;
      sendMsg(c.conn, { t: 'kick' });
      this._close(c, 300);
    }
  }

  // ---- Vermittlungsserver ----

  _status(state, text) { this.onStatus?.({ state, text }); }

  _openPeer() {
    if (this.stopped) return;
    this._status('connecting', 'Verbinde mit dem Vermittlungsserver …');
    let peer;
    try { peer = makePeer(hostId(this.code)); } catch (e) { return this._fatal(e.message); }
    this.peer = peer;
    const current = () => this.peer === peer && !this.stopped;
    peer.on('open', () => {
      if (!current()) return;
      this._tries = this._idTries = 0;
      this._status('online', `Raum ${this.code} ist offen.`);
      this._resolve(true);
    });
    peer.on('connection', (conn) => (current() ? this._accept(conn) : conn.close()));
    peer.on('disconnected', () => {
      if (!current()) return;
      this._status('offline', 'Vermittlungsserver nicht erreichbar, neuer Versuch …');
      this._retry();
    });
    peer.on('close', () => { if (current()) this._retry(); });
    peer.on('error', (e) => {
      if (!current() || e.type === 'peer-unavailable' || e.type === 'webrtc') return;
      if (e.type === 'browser-incompatible') return this._fatal('Dieser Browser unterstützt kein WebRTC.');
      if (e.type === 'unavailable-id') {
        // Nach einem Neuladen kennt der Server die alte Anmeldung oft noch kurz.
        if (++this._idTries > 8) return this._fatal(`Der Raumcode ${this.code} ist schon belegt.`);
        this.peer = null;
        peer.destroy();
        this._status('connecting', 'Raumcode ist noch belegt, neuer Versuch …');
        return this._retry(3000);
      }
      this._status('offline', 'Vermittlungsserver nicht erreichbar, neuer Versuch …');
      this._retry();
    });
  }

  _retry(ms) {
    if (this.stopped || this._retryTimer) return;
    this._retryTimer = setTimeout(() => {
      this._retryTimer = null;
      if (this.stopped) return;
      const p = this.peer;
      if (!p || p.destroyed) this._openPeer();
      else if (p.disconnected) p.reconnect();
    }, ms ?? Math.min(15000, 1000 * 2 ** this._tries++));
  }

  _fatal(text) {
    this.stopped = true;
    clearInterval(this._sweep); clearTimeout(this._retryTimer);
    this._retryTimer = null;
    for (const c of [...this.conns]) this._close(c);
    this._status('error', text);
    this._resolve(false);
    const peer = this.peer;
    this.peer = null;
    peer?.destroy();
  }

  // ---- Spielerverbindungen ----

  _accept(conn) {
    let pending = 0;
    for (const c of this.conns) if (!c.view) pending++;
    if (conn.serialization !== 'raw' || pending >= MAX_PENDING) return conn.close();
    const c = {
      conn, pid: null, view: null, closed: false, seen: Date.now(), strikes: 0,
      recv: receiver(MAX_UP), msgs: bucket(80, 30), files: bucket(300, 100), bytes: bucket(2e6, 200000),
      chain: Promise.resolve(), assets: [], served: new Map(), sending: false, joining: false,
      out: Promise.resolve(), upload: null, busy: 0,
    };
    this.conns.add(c);
    c.hello = setTimeout(() => this._close(c), HELLO_MS);
    conn.on('data', (data) => this._data(c, data));
    conn.on('close', () => this._close(c));
    conn.on('error', () => this._close(c));
  }

  _close(c, delay = 0) {
    if (c.closed) return;
    c.closed = true;
    clearTimeout(c.hello);
    this.conns.delete(c);
    if (delay) setTimeout(() => c.conn.close(), delay); else c.conn.close();
    if (c.pid && ![...this.conns].some((o) => o.pid === c.pid)) this._safe(() => this.onLeave?.(c.pid));
  }

  _safe(fn) { try { return fn(); } catch (e) { console.error(e); return undefined; } }

  _strike(c, n = 1) {
    c.strikes += n;
    if (c.strikes > 500) this._close(c);
  }

  _data(c, data) {
    if (c.closed) return;
    c.seen = Date.now();
    if (typeof data !== 'string') return this._blobChunk(c, data);
    let msg;
    try {
      if (!c.bytes(data.length)) throw new Error('Grenze');
      msg = c.recv(data);
    } catch { return this._close(c); }
    if (msg === undefined) return;
    if (!isObj(msg)) return this._strike(c, 50);
    if (msg.t === 'asset' && c.view) {   // eigenes Kontingent, damit viele Bilder keine Aktionen verdrängen
      if (c.files()) return this._wantAsset(c, msg.id);
      sendMsg(c.conn, { t: 'asset-missing', id: msg.id });
      return this._strike(c);
    }
    // Ebenfalls eigenes Kontingent: die Binärstücke folgen sofort und brauchen ihren angekündigten Upload.
    if (msg.t === 'blob-start' && c.view) return this._blobStart(c, msg);
    if (msg.t === 'blob-end' && c.view) return this._blobEnd(c).catch((e) => console.error(e));
    if (!c.msgs()) {
      if (msg.t === 'action') sendMsg(c.conn, { t: 'res', n: msg.n, error: 'Zu viele Aktionen, bitte kurz warten.' });
      return this._strike(c);
    }
    if (msg.t === 'ping') sendMsg(c.conn, { t: 'pong' });
    else if (!c.view) { if (msg.t === 'hello' && !c.joining) this._hello(c, msg); else this._strike(c, 50); }
    else if (msg.t === 'action') c.chain = c.chain.then(() => this._action(c, msg)).catch((e) => console.error(e));
    else this._strike(c, 10);
  }

  _deny(c, reason, text) {
    sendMsg(c.conn, { t: 'denied', reason, text });
    this._close(c, 400);
  }

  async _hello(c, msg) {
    c.joining = true;
    if (msg.v !== PROTOCOL) return this._deny(c, 'version', 'Die Versionen passen nicht zusammen. Bitte lade die Seite neu.');
    const profile = cleanProfile(msg.profile);
    if (!profile) return this._deny(c, 'profile', 'Ungültiges Spielerprofil.');
    if (this.password) {
      const now = Date.now();
      this._fails = this._fails.filter((t) => now - t < 60000);
      if (this._fails.length >= 20) return this._deny(c, 'password', 'Zu viele Fehlversuche. Bitte eine Minute warten.');
      if (str(msg.profile.password, 100) !== this.password) {
        this._fails.push(now);
        return this._deny(c, 'password', 'Falsches Passwort.');
      }
    }
    let joined;
    try { joined = await this.onJoin?.(profile); } catch (e) { console.error(e); }
    if (c.closed) {   // inzwischen getrennt: nicht als anwesend stehen lassen
      if (joined?.pid && ![...this.conns].some((o) => o.pid === joined.pid)) this._safe(() => this.onLeave?.(joined.pid));
      return;
    }
    if (!joined?.pid) return this._deny(c, 'join', str(joined?.error, 200) || 'Beitritt nicht möglich.');
    const others = [...this.conns].filter((o) => o !== c && o.pid);
    const same = others.filter((o) => o.pid === joined.pid);
    if (!same.length && others.length >= this.maxPlayers) return this._deny(c, 'full', 'Die Runde ist voll.');
    c.pid = joined.pid;   // zuerst setzen, damit die alte Verbindung kein onLeave auslöst
    for (const o of same) { sendMsg(o.conn, { t: 'replaced' }); this._close(o, 300); }
    clearTimeout(c.hello);
    sendMsg(c.conn, { t: 'welcome', pid: c.pid });
    this.flush();
    this._sendView(c, this.getState());
  }

  _sendView(c, state) {
    const next = this._safe(() => this.viewFor(state, c.pid));
    if (!next) return;
    if (!c.view) sendMsg(c.conn, { t: 'state', state: next });
    else {
      const patch = diff(c.view, next);
      if (patch.length) sendMsg(c.conn, { t: 'patch', patch });
    }
    c.view = next;
  }

  async _action(c, msg) {
    if (c.closed) return;
    const { n, action } = msg;
    let res;
    if (!isObj(action) || typeof action.type !== 'string' || !/^[a-z][\w.]{0,39}$/i.test(action.type) || !sane(action)) {
      res = { error: 'Ungültige Aktion.' };
      this._strike(c, 10);
    } else {
      // Wer handelt, bestimmt allein die Verbindung.
      try { res = await this.dispatch(action, { role: 'player', id: c.pid }); } catch (e) {
        console.error(e);
        res = { error: 'Die Aktion konnte nicht ausgeführt werden.' };
      }
    }
    this.flush();   // Änderung vor der Antwort
    if (!c.closed) sendMsg(c.conn, { t: 'res', n: Number.isSafeInteger(n) ? n : 0, error: res?.error, result: res?.result });
  }

  // ---- Uploads ----

  _allowUpload(pid, size) {
    let limit = this._uploads.get(pid);
    if (!limit) this._uploads.set(pid, limit = { count: bucket(6, 0.3), bytes: bucket(5e6, 100000) });
    return limit.count() && limit.bytes(size);
  }

  _blobStart(c, msg) {
    const { size } = msg;
    // Zu groß oder doppelt angekündigt schickt kein echter Client.
    if (c.upload || !Number.isInteger(size) || size < 1 || size > MAX_BLOB_UP) return this._close(c);
    const meta = uploadMeta(msg.meta);
    let error = meta ? '' : 'Ungültige Aufnahme.';
    if (!error && (c.busy >= MAX_BLOB_BUSY || !this._allowUpload(c.pid, size))) error = 'Zu viele Aufnahmen, bitte kurz warten.';
    // Abgelehnte Uploads werden mitgezählt, aber nicht gespeichert.
    c.upload = { n: Number.isSafeInteger(msg.n) ? msg.n : 0, meta, error, size, at: 0, buf: error ? null : new Uint8Array(size) };
  }

  _blobChunk(c, data) {
    const u = c.upload;
    // Binärdaten nur innerhalb eines Uploads und genau in der vereinbarten Stückelung.
    if (!u || u.at >= u.size || !(data instanceof ArrayBuffer) || data.byteLength !== Math.min(ASSET_CHUNK, u.size - u.at)) return this._close(c);
    u.buf?.set(new Uint8Array(data), u.at);
    u.at += data.byteLength;
  }

  async _blobEnd(c) {
    const u = c.upload;
    c.upload = null;
    if (!u || u.at !== u.size) return this._strike(c, 50);
    let { error } = u;
    if (error) this._strike(c, 10);
    else {
      c.busy++;
      try {
        if (!this.onBlob) error = 'Die Spielleitung nimmt gerade keine Aufnahmen an.';
        else error = (await this.onBlob(c.pid, u.meta, u.buf.buffer))?.error;   // wer handelt, bestimmt die Verbindung
      } catch (e) {
        console.error(e);
        error = 'Die Aufnahme konnte nicht verarbeitet werden.';
      }
      c.busy--;
      this.flush();
    }
    if (!c.closed) sendMsg(c.conn, { t: 'res', n: u.n, error: error || undefined });
  }

  // ---- Dateien ----

  // Binärdaten tragen keine Kennung: je Verbindung läuft immer nur eine Übertragung.
  _transfer(c, start, data, end) {
    const job = c.out.then(async () => {
      if (c.closed) return;
      sendMsg(c.conn, start);
      for (let at = 0; at < data.byteLength && !c.closed; at += ASSET_CHUNK) {
        await drain(c.conn);
        if (!c.closed && c.conn.open) c.conn.send(data.slice(at, at + ASSET_CHUNK));
      }
      if (!c.closed) sendMsg(c.conn, end);
    });
    c.out = job.catch((e) => console.error(e));
    return c.out;
  }

  _wantAsset(c, id) {
    if (typeof id !== 'string' || !ASSET_ID.test(id) || c.assets.length >= 500 || c.assets.includes(id)) return;
    c.assets.push(id);
    if (!c.sending) this._sendAssets(c).catch((e) => { console.error(e); c.sending = false; });
  }

  async _sendAssets(c) {
    c.sending = true;
    while (c.assets.length && !c.closed) {
      const id = c.assets[0];
      const times = c.served.get(id) || 0;
      let data = null, meta = null;
      // Dieselbe Datei höchstens dreimal je Verbindung.
      if (times < 3) {
        try {
          const a = await this.readAsset?.(id);
          if (a?.buffer) {
            data = a.buffer instanceof ArrayBuffer ? a.buffer : new Uint8Array(a.buffer).slice().buffer;
            const { kind, name, type } = a.meta || {};
            meta = { kind, name, type };
          }
        } catch (e) { console.error(e); }
      }
      if (c.closed) break;
      if (!data || data.byteLength > MAX_ASSET) sendMsg(c.conn, { t: 'asset-missing', id });
      else {
        c.served.set(id, times + 1);
        await this._transfer(c, { t: 'asset-start', id, meta, size: data.byteLength }, data, { t: 'asset-end', id });
      }
      c.assets.shift();
    }
    c.sending = false;
  }
}
