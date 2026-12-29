// Spielerseite: verbindet sich mit dem Host, hält die eigene Sicht aktuell und verbindet sich selbst neu.
import { applyPatch, safePath } from '../core/patch.js';
import { isObj } from '../core/util.js';
import { makePeer, hostId, normCode, sendMsg, receiver, PROTOCOL, MAX_UP, MAX_DOWN, MAX_ASSET, ASSET_CHUNK, ASSET_ID } from './peer.js';

const BACKOFF = [1000, 2000, 3000, 5000, 8000, 10000];
const CONNECT_MS = 20000, PING_MS = 5000, ACTION_MS = 20000, ASSET_WINDOW = 8;
const BLOB_MS = 120000, MAX_BLOB_UP = 1.5 * 1024 * 1024; // Grenze wie beim Host

export class Client {
  constructor({ code, profile, onState, onEvent, onStatus, onAsset, onBlob }) {
    Object.assign(this, { profile, onState, onEvent, onStatus, onAsset, onBlob });
    this.code = normCode(code);
    this.pid = null;
    this.state = null;
    this.online = false;
    this.stopped = true;
    this._seq = 0;
    this._waiting = new Map();   // n → resolve
    this._assets = new Set();    // noch nicht erhaltene Dateien
    this._asked = new Set();     // davon gerade angefragt
  }

  start() {
    if (!this.stopped) return this;
    this.stopped = false;
    this._tries = 0;
    this._connect();
    return this;
  }

  stop() {
    if (this.stopped) return;
    this._end('closed', 'Verbindung getrennt.');
  }

  // Löst immer mit { result } oder { error } auf.
  send(action) {
    if (!this.online) return Promise.resolve({ error: 'Keine Verbindung zur Spielleitung.' });
    const n = ++this._seq;
    const msg = { t: 'action', n, action };
    if (JSON.stringify(msg).length > MAX_UP) return Promise.resolve({ error: 'Diese Aktion ist zu groß.' });
    return new Promise((resolve) => {
      const timer = setTimeout(() => done({ error: 'Keine Antwort von der Spielleitung.' }), ACTION_MS);
      const done = (res) => { clearTimeout(timer); this._waiting.delete(n); resolve(res); };
      this._waiting.set(n, done);
      sendMsg(this._conn, msg);
    });
  }

  // Schickt eine Sprachaufnahme an den Host (meta { kind: 'stt', char, private }). Löst immer mit { ok } oder { error } auf.
  sendBlob(meta, buffer) {
    if (!this.online) return Promise.resolve({ error: 'Keine Verbindung zur Spielleitung.' });
    const data = ArrayBuffer.isView(buffer) ? new Uint8Array(buffer.buffer, buffer.byteOffset, buffer.byteLength)
      : buffer instanceof ArrayBuffer ? new Uint8Array(buffer) : null;
    if (!data?.length) return Promise.resolve({ error: 'Die Aufnahme ist leer.' });
    if (data.length > MAX_BLOB_UP) return Promise.resolve({ error: 'Die Aufnahme ist zu groß.' });
    const n = ++this._seq;
    const start = { t: 'blob-start', n, meta, size: data.length };
    if (JSON.stringify(start).length > 1000) return Promise.resolve({ error: 'Ungültige Aufnahme.' });
    return new Promise((resolve) => {
      const timer = setTimeout(() => done({ error: 'Keine Antwort von der Spielleitung.' }), BLOB_MS);
      const done = (res) => { clearTimeout(timer); this._waiting.delete(n); resolve(res.error ? { error: res.error } : { ok: true }); };
      this._waiting.set(n, done);
      // Ohne Pause hintereinander, damit sich zwei Aufnahmen nicht vermischen.
      sendMsg(this._conn, start);
      for (let at = 0; at < data.length && this._conn?.open; at += ASSET_CHUNK) this._conn.send(data.slice(at, at + ASSET_CHUNK).buffer);
      sendMsg(this._conn, { t: 'blob-end', n });
    });
  }

  needAsset(id) {
    if (typeof id !== 'string' || !ASSET_ID.test(id) || this._assets.has(id)) return;
    this._assets.add(id);
    this._pump();
  }

  // Höchstens ein paar Anfragen gleichzeitig, sonst greift die Ratenbegrenzung des Hosts.
  _pump() {
    if (!this.online) return;
    for (const id of this._assets) {
      if (this._asked.size >= ASSET_WINDOW) return;
      if (this._asked.has(id)) continue;
      this._asked.add(id);
      sendMsg(this._conn, { t: 'asset', id });
    }
  }

  _settle(id) {
    this._assets.delete(id);
    this._asked.delete(id);
    this._pump();
  }

  // Fehler in Rückrufen der Oberfläche dürfen die Verbindung nicht stören.
  _call(name, ...args) {
    try { Promise.resolve(this[name]?.(...args)).catch((e) => console.error(e)); } catch (e) { console.error(e); }
  }

  _status(state, text) { this._call('onStatus', { state, text }); }

  _connect() {
    this._drop();
    if (this.stopped) return;
    const gen = this._gen;
    const live = () => gen === this._gen && !this.stopped;
    if (!this._tries) this._status('connecting', `Verbinde mit Raum ${this.code} …`);
    this._timer = setTimeout(() => live() && this._lost('Die Verbindung kommt nicht zustande (Firewall oder Netzwerk?).'), CONNECT_MS);
    let peer;
    try { peer = makePeer(); } catch (e) { return this._end('error', e.message); }
    this._peer = peer;
    peer.on('open', () => {
      if (!live() || this._conn) return;
      const conn = peer.connect(hostId(this.code), { serialization: 'raw', reliable: true });
      this._conn = conn;
      const recv = receiver(MAX_DOWN);
      conn.on('open', () => {
        if (!live()) return;
        const { name, color, secret, password } = this.profile || {};
        sendMsg(conn, { t: 'hello', v: PROTOCOL, profile: { name, color, secret, password } });
      });
      conn.on('data', (data) => {
        if (!live()) return;
        this._unanswered = 0;
        try {
          if (typeof data !== 'string') return this._chunk(data);
          const msg = recv(data);
          if (isObj(msg)) this._message(msg);
        } catch (e) {
          console.error(e);
          this._lost('Fehlerhafte Daten empfangen.');
        }
      });
      conn.on('close', () => live() && this._lost('Verbindung zur Spielleitung verloren.'));
      conn.on('error', () => live() && this._lost('Verbindung zur Spielleitung gestört.'));
    });
    // Ohne Vermittlungsserver läuft eine offene Datenverbindung weiter.
    peer.on('disconnected', () => live() && !this.online && this._lost('Vermittlungsserver nicht erreichbar.'));
    peer.on('error', (e) => {
      if (!live()) return;
      if (e.type === 'browser-incompatible') return this._end('error', 'Dieser Browser unterstützt kein WebRTC.');
      if (e.type === 'peer-unavailable') return this._lost(`Raum ${this.code} nicht gefunden. Läuft die Runde und stimmt der Code?`);
      if (!this.online) this._lost(e.type === 'webrtc' ? 'Direkte Verbindung nicht möglich (Firewall oder Netzwerk?).' : 'Vermittlungsserver nicht erreichbar.');
    });
  }

  _drop() {
    this._gen = (this._gen || 0) + 1;
    clearTimeout(this._timer);
    clearTimeout(this._retryTimer);
    clearInterval(this._beat);
    this.online = false;
    this._incoming = null;
    for (const done of [...this._waiting.values()]) done({ error: 'Die Verbindung wurde unterbrochen.' });
    const peer = this._peer;
    this._peer = this._conn = null;
    peer?.destroy();
  }

  _lost(reason, wait) {
    this._drop();
    const ms = wait ?? BACKOFF[Math.min(this._tries, BACKOFF.length - 1)];
    this._tries++;
    this._status('reconnecting', `${reason} Neuer Versuch …`);
    this._retryTimer = setTimeout(() => this._connect(), ms);
  }

  _end(state, text) {
    this.stopped = true;
    this._drop();
    this._status(state, text);
  }

  _message(msg) {
    if (msg.t === 'welcome') {
      clearTimeout(this._timer);
      this.pid = msg.pid;
      this.online = true;
      this._tries = 0;
      this._unanswered = 0;
      this._beat = setInterval(() => {
        // Zählt unbeantwortete Pings statt Uhrzeit: gedrosselte Hintergrund-Tabs trennen so nicht fälschlich.
        if (this._unanswered >= 4) return this._lost('Die Spielleitung antwortet nicht.');
        this._unanswered++;
        sendMsg(this._conn, { t: 'ping' });
      }, PING_MS);
      this._status('online', 'Verbunden.');
      this._asked.clear();
      this._pump();
    } else if (msg.t === 'state' && isObj(msg.state)) {
      this.state = msg.state;
      this._call('onState', this.state);
    } else if (msg.t === 'patch' && this.state && Array.isArray(msg.patch)) {
      const patch = msg.patch.filter((p) => Array.isArray(p) && safePath(p[0]));
      this.state = applyPatch(this.state, patch);
      this._call('onState', this.state, patch);
    } else if (msg.t === 'event' && isObj(msg.ev)) this._call('onEvent', msg.ev);
    else if (msg.t === 'res') this._waiting.get(msg.n)?.(msg.error ? { error: String(msg.error) } : { result: msg.result });
    else if (msg.t === 'asset-start') {
      const ok = this._assets.has(msg.id) && Number.isInteger(msg.size) && msg.size >= 0 && msg.size <= MAX_ASSET && isObj(msg.meta);
      this._incoming = ok ? { id: msg.id, meta: { ...msg.meta, size: msg.size }, buf: new Uint8Array(msg.size), at: 0 } : null;
    } else if (msg.t === 'blob-start') {
      const ok = Number.isInteger(msg.size) && msg.size > 0 && msg.size <= MAX_ASSET && isObj(msg.meta);
      this._incoming = ok ? { blob: true, meta: msg.meta, buf: new Uint8Array(msg.size), at: 0 } : null;
    } else if (msg.t === 'blob-end') {
      const b = this._incoming;
      this._incoming = null;
      if (b?.blob && b.at === b.buf.length) this._call('onBlob', b.meta, b.buf.buffer);
    } else if (msg.t === 'asset-end') {
      const a = this._incoming;
      this._incoming = null;
      this._settle(msg.id);
      if (a && a.id === msg.id && a.at === a.buf.length) this._call('onAsset', a.id, a.meta, a.buf.buffer);
    } else if (msg.t === 'asset-missing') this._settle(msg.id);
    else if (msg.t === 'denied') this._end('denied', String(msg.text || 'Beitritt abgelehnt.'));
    else if (msg.t === 'kick') this._end('kicked', 'Die Spielleitung hat dich aus der Runde entfernt.');
    else if (msg.t === 'replaced') this._end('replaced', 'Du bist in einem anderen Fenster beigetreten.');
    else if (msg.t === 'bye') this._lost('Die Spielleitung hat die Runde beendet.', 5000);
  }

  _chunk(data) {
    const a = this._incoming;
    if (!a) return;
    const bytes = new Uint8Array(data);
    if (a.at + bytes.length > a.buf.length) { this._incoming = null; return; }
    a.buf.set(bytes, a.at);
    a.at += bytes.length;
  }
}
