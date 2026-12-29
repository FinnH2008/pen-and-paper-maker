// PeerJS-Objekt und gemeinsames Protokoll für Host und Client.
// Die Verbindung nutzt die Serialisierung 'raw': Texte sind JSON in Teilstücken ('+' = es folgt mehr, '.' = Ende),
// Binärdaten sind Stücke der gerade angekündigten Datei. So entpackt PeerJS nichts Fremdes selbst.

export const PROTOCOL = 1;
export const MAX_ASSET = 32 * 1024 * 1024;   // Bytes je Datei
export const MAX_UP = 256 * 1024;            // Zeichen je Nachricht Spieler → Host
export const MAX_DOWN = 32 * 1024 * 1024;    // Zeichen je Nachricht Host → Spieler
export const ASSET_CHUNK = 48 * 1024;
export const ASSET_ID = /^[A-Za-z0-9_-]{3,100}$/;
const PART = 16000;                          // Zeichen je Teilstück (UTF-8 höchstens 48 KB)
const BAD = new Set(['__proto__', 'prototype', 'constructor']);

export const normCode = (c) => String(c ?? '').toUpperCase().replace(/[^A-Z0-9]/g, '').slice(0, 12);
export const hostId = (code) => 'pnpm-room-' + normCode(code);

// Nur lokale Adressen: ein fremder Signalserver per Link könnte sich sonst als Spielleitung ausgeben.
const LOCAL = /^(localhost|127(\.\d{1,3}){3}|10(\.\d{1,3}){3}|192\.168(\.\d{1,3}){2}|172\.(1[6-9]|2\d|3[01])(\.\d{1,3}){2}|[a-z0-9-]+\.local)$/i;

export function signalServer(search = globalThis.location?.search || '') {
  const m = /^([^:/]+):(\d{1,5})$/.exec(new URLSearchParams(search).get('signal') || '');
  return m && LOCAL.test(m[1]) && +m[2] < 65536 ? { host: m[1], port: +m[2] } : null;
}

export function makePeer(id) {
  const Peer = globalThis.Peer;
  if (!Peer) throw new Error('PeerJS ist nicht geladen.');
  const local = signalServer();
  const options = local ? { ...local, path: '/', secure: false, debug: 0, config: { iceServers: [] } } : { debug: 0 };
  return new Peer(id || undefined, options);
}

export function sendMsg(conn, msg) {
  if (!conn?.open) return false;
  const s = JSON.stringify(msg);
  for (let i = 0; i < s.length;) {
    let end = Math.min(s.length, i + PART);
    const c = s.charCodeAt(end - 1);
    if (end < s.length && c >= 0xd800 && c <= 0xdbff) end--;   // Ersatzpaar nicht zerschneiden
    conn.send((end < s.length ? '+' : '.') + s.slice(i, end));
    i = end;
  }
  return true;
}

// Setzt Teilstücke zusammen. Gibt undefined zurück, solange die Nachricht unvollständig ist; wirft bei Unsinn.
export function receiver(max) {
  let parts = [], len = 0;
  return (data) => {
    const more = data[0] === '+';
    len += data.length - 1;
    if ((!more && data[0] !== '.') || (more && data.length < 1000) || len > max) {
      parts = []; len = 0;
      throw new Error('Ungültige Nachricht');
    }
    parts.push(data.slice(1));
    if (more) return undefined;
    const s = parts.join('');
    parts = []; len = 0;
    return JSON.parse(s, (k, v) => (BAD.has(k) ? undefined : v));
  };
}
