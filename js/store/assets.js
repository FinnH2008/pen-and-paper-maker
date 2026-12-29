// Bilder, Töne und Symbole: Import, Zwischenspeicher, Symbolsuche, Export und Import ganzer Kampagnen.
import { isObj, str, uid, num, hashStr, COLORS } from '../core/util.js';
import { migrate } from '../core/state.js';
import { getAsset, putAsset } from './db.js';
import { DE_EN } from '../data/iconwords.js';

const MB = 1024 * 1024;
export const LIMITS = { imageFile: 40 * MB, image: 12 * MB, audio: 25 * MB, side: 2048, campaignFile: 300 * MB };
const IMAGE_TYPES = new Set(['image/png', 'image/jpeg', 'image/webp', 'image/gif', 'image/bmp', 'image/avif']);
const AUDIO_TYPES = new Set(['audio/mpeg', 'audio/mp3', 'audio/ogg', 'audio/wav', 'audio/x-wav', 'audio/wave',
  'audio/webm', 'audio/mp4', 'audio/x-m4a', 'audio/aac', 'audio/flac', 'audio/x-flac', 'audio/opus']);
const EXT = {
  png: 'image/png', jpg: 'image/jpeg', jpeg: 'image/jpeg', webp: 'image/webp', gif: 'image/gif', bmp: 'image/bmp', avif: 'image/avif',
  mp3: 'audio/mpeg', ogg: 'audio/ogg', opus: 'audio/opus', wav: 'audio/wav', m4a: 'audio/mp4', aac: 'audio/aac', flac: 'audio/flac', webm: 'audio/webm',
};
const ID = /^sha[0-9a-f]{32}$/;
const kindOf = (type) => (IMAGE_TYPES.has(type) ? 'image' : AUDIO_TYPES.has(type) ? 'audio' : null);

// ---- Änderungsmeldungen ----

const listeners = new Set();
let pending = false;
export function onAssets(fn) { listeners.add(fn); return () => listeners.delete(fn); }
function changed() {
  if (pending) return;
  pending = true;
  setTimeout(() => {
    pending = false;
    for (const fn of listeners) { try { fn(); } catch (e) { console.error(e); } }
  }, 30);
}

// ---- Prüfsumme ----

const K = (() => {
  const k = [];
  for (let n = 2; k.length < 64; n++) {
    let prime = true;
    for (let d = 2; d * d <= n; d++) if (n % d === 0) { prime = false; break; }
    if (prime) k.push((Math.cbrt(n) % 1) * 2 ** 32 >>> 0);
  }
  return k;
})();

// Ersatz für Seiten ohne sicheren Kontext (http im Heimnetz), dort fehlt crypto.subtle.
function sha256js(data) {
  const len = data.length, total = ((len + 72) >> 6) << 6;
  const m = new Uint8Array(total);
  m.set(data);
  m[len] = 0x80;
  const view = new DataView(m.buffer);
  view.setUint32(total - 8, Math.floor(len / 2 ** 29));
  view.setUint32(total - 4, (len << 3) >>> 0);
  const h = [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19];
  const w = new Int32Array(64);
  const rot = (x, n) => (x >>> n) | (x << (32 - n));
  for (let at = 0; at < total; at += 64) {
    for (let i = 0; i < 16; i++) w[i] = view.getInt32(at + i * 4);
    for (let i = 16; i < 64; i++) {
      const a = w[i - 15], b = w[i - 2];
      w[i] = (w[i - 16] + (rot(a, 7) ^ rot(a, 18) ^ (a >>> 3)) + w[i - 7] + (rot(b, 17) ^ rot(b, 19) ^ (b >>> 10))) | 0;
    }
    let [a, b, c, d, e, f, g, x] = h;
    for (let i = 0; i < 64; i++) {
      const t1 = (x + (rot(e, 6) ^ rot(e, 11) ^ rot(e, 25)) + ((e & f) ^ (~e & g)) + K[i] + w[i]) | 0;
      const t2 = ((rot(a, 2) ^ rot(a, 13) ^ rot(a, 22)) + ((a & b) ^ (a & c) ^ (b & c))) | 0;
      x = g; g = f; f = e; e = (d + t1) | 0; d = c; c = b; b = a; a = (t1 + t2) | 0;
    }
    [a, b, c, d, e, f, g, x].forEach((v, i) => { h[i] = (h[i] + v) | 0; });
  }
  return h.map((v) => (v >>> 0).toString(16).padStart(8, '0')).join('');
}

async function assetId(buffer) {
  const hex = globalThis.crypto?.subtle
    ? [...new Uint8Array(await crypto.subtle.digest('SHA-256', buffer))].map((b) => b.toString(16).padStart(2, '0')).join('')
    : sha256js(new Uint8Array(buffer));
  return 'sha' + hex.slice(0, 32);
}

// ---- Dateien ----

async function shrink(file) {
  let bmp;
  try { bmp = await createImageBitmap(file); } catch { throw new Error('Das Bild kann nicht gelesen werden.'); }
  const f = Math.min(1, LIMITS.side / Math.max(bmp.width, bmp.height));
  const c = document.createElement('canvas');
  c.width = Math.max(1, Math.round(bmp.width * f));
  c.height = Math.max(1, Math.round(bmp.height * f));
  c.getContext('2d').drawImage(bmp, 0, 0, c.width, c.height);
  bmp.close();
  const blob = await new Promise((res) => c.toBlob(res, 'image/webp', 0.86));
  if (!blob) throw new Error('Das Bild kann nicht umgewandelt werden.');
  return blob;
}

export async function importFile(file) {
  const type = file.type || EXT[String(file.name || '').split('.').pop().toLowerCase()] || '';
  const kind = kindOf(type);
  if (!kind) throw new Error('Nur Bilder (PNG, JPG, WebP, GIF) und Töne (MP3, OGG, WAV, M4A, FLAC) sind möglich.');
  const max = kind === 'image' ? LIMITS.imageFile : LIMITS.audio;
  if (file.size > max) throw new Error(`Die Datei ist zu groß (höchstens ${max / MB} MB).`);
  const blob = kind === 'image' ? await shrink(file) : file.slice(0, file.size, type);
  if (kind === 'image' && blob.size > LIMITS.image) throw new Error('Das Bild ist auch verkleinert noch zu groß.');
  const id = await assetId(await blob.arrayBuffer());
  const old = await getAsset(id);
  const rec = old
    ? { ...old, own: true }
    : { id, kind, name: str(file.name, 120) || kind, type: blob.type, size: blob.size, blob, created: Date.now(), own: true };
  if (!old?.own) await putAsset(rec);
  changed();
  return rec;
}

const urls = new Map();      // id → Objekt-URL
const loading = new Set();
const asked = new Map();     // id → Zeitpunkt der letzten erfolglosen Suche
let fetcher = null;

export function setFetcher(fn) { fetcher = fn; asked.clear(); }

async function load(id) {
  if (loading.has(id) || Date.now() - (asked.get(id) || 0) < 15000) return;
  loading.add(id);
  try {
    const rec = await getAsset(id).catch(() => null);
    if (urls.has(id)) return;
    if (rec?.blob) { urls.set(id, URL.createObjectURL(rec.blob)); changed(); return; }
    asked.set(id, Date.now());
    fetcher?.(id);
  } finally { loading.delete(id); }
}

export function assetUrl(id) {
  if (urls.has(id)) return urls.get(id);
  if (typeof id === 'string' && ID.test(id)) load(id);
  return null;
}

// Eine vom Host geschickte Datei annehmen; die Prüfsumme muss zur id passen.
export async function receiveAsset(id, meta, buffer) {
  const type = meta?.type, kind = kindOf(type);
  if (!ID.test(id) || !kind || !(buffer instanceof ArrayBuffer) || buffer.byteLength > LIMITS[kind]) return null;
  if ((await assetId(buffer)) !== id) return null;
  const blob = new Blob([buffer], { type });
  const rec = { id, kind, name: str(meta.name, 120) || kind, type, size: blob.size, blob, created: Date.now(), own: false };
  try { if (!(await getAsset(id))) await putAsset(rec); } catch (e) { console.warn(e.message); }
  if (!urls.has(id)) urls.set(id, URL.createObjectURL(blob));
  asked.delete(id);
  changed();
  return rec;
}

// ---- Symbole ----

const BASE = new URL('../../assets/icons/', import.meta.url);
const files = new Map();   // Dateiname → Promise
const indexes = {};        // 'gi' | 'em' → Index
const chunks = {};         // 'gi-0' → { name: body }

function json(name) {
  if (!files.has(name)) {
    files.set(name, fetch(new URL(name + '.json', BASE)).then((r) => {
      if (!r.ok) throw new Error('Symbole nicht gefunden: ' + name);
      return r.json();
    }).catch((e) => {
      setTimeout(() => files.delete(name), 5000);
      throw e;
    }));
  }
  return files.get(name);
}

const fold = (s) => s.toLowerCase().replace(/ä/g, 'ae').replace(/ö/g, 'oe').replace(/ü/g, 'ue').replace(/ß/g, 'ss');

async function index(set) {
  if (indexes[set]) return indexes[set];
  const ix = await json(set + '-index');
  return (indexes[set] ??= {
    ...ix,
    pos: new Map(ix.names.map((n, i) => [n, i])),
    words: (ix.labels || []).map((l) => (l ? fold(l).split(/[^a-z0-9]+/).filter(Boolean) : [])),
  });
}

function iconSvg(set, name, color) {
  const ix = indexes[set];
  if (!ix) { index(set).then(changed, () => {}); return null; }
  const i = ix.pos.get(name);
  if (i === undefined) return null;
  const key = `${set}-${Math.floor(i / ix.chunk)}`;
  if (!chunks[key]) { json(key).then((c) => { if (!chunks[key]) { chunks[key] = c; changed(); } }, () => {}); return null; }
  // Der Inhalt stammt ausschließlich aus den mitgelieferten Symboldateien; die Farbe ist geprüft.
  return `<svg xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" width="256" height="256" viewBox="0 0 ${ix.size} ${ix.size}">${chunks[key][name].replaceAll('currentColor', color)}</svg>`;
}

const COLOR = /^(#([0-9a-f]{3,4}|[0-9a-f]{6}|[0-9a-f]{8})|[a-z]{3,20}|(rgb|hsl)a?\([\d\s.,%/+-]{1,60}\))$/i;
const safeColor = (c, d = '#e6ebea') => (typeof c === 'string' && COLOR.test(c) && c !== 'currentColor' ? c : d);
const httpsUrl = (s) => { try { const u = new URL(s); return u.protocol === 'https:' ? u.href : null; } catch { return null; } };
const svgUrl = (svg) => 'data:image/svg+xml;charset=utf-8,' + encodeURIComponent(svg);

const images = new Map();    // Schlüssel → { img, ready }
function image(key, src, cors) {
  let e = images.get(key);
  if (!e) {
    e = { img: null, ready: false };
    images.set(key, e);
    const start = (anonymous) => {
      const img = new Image();
      if (anonymous) img.crossOrigin = 'anonymous';
      img.referrerPolicy = 'no-referrer';
      img.onload = () => { e.ready = true; changed(); };
      // Server ohne CORS: trotzdem anzeigen (die Zeichenfläche ist dann nicht mehr auslesbar).
      img.onerror = () => { if (anonymous) start(false); };
      img.src = src;
      e.img = img;
    };
    start(cors);
  }
  return e.ready ? e.img : null;
}

const badges = new Map();
function badge(text, color) {
  const label = [...text].slice(0, 2).join('');
  const fill = safeColor(color, COLORS[hashStr(label) % COLORS.length]);
  const key = label + '|' + fill;
  let b = badges.get(key);
  if (!b) {
    const c = document.createElement('canvas');
    c.width = c.height = 128;
    const g = c.getContext('2d');
    g.fillStyle = fill;
    g.beginPath(); g.arc(64, 64, 63, 0, Math.PI * 2); g.fill();
    g.fillStyle = '#10181a';
    g.font = '700 58px "Barlow Semi Condensed", sans-serif';
    g.textAlign = 'center'; g.textBaseline = 'middle';
    g.fillText(label, 64, 68);
    badges.set(key, (b = { canvas: c, url: null }));
  }
  return b;
}

// Zeichenbare Quelle für die Karte; null, solange noch geladen wird (dann meldet onAssets).
export function artImage(art, color) {
  if (typeof art !== 'string' || art.length < 4) return null;
  const kind = art.slice(0, art.indexOf(':')), rest = art.slice(kind.length + 1);
  if (kind === 'gi' || kind === 'em') {
    const c = kind === 'gi' ? safeColor(color) : '';
    const key = art + '|' + c;
    if (images.has(key)) return image(key);
    const svg = iconSvg(kind, rest, c);
    return svg ? image(key, svgUrl(svg)) : null;
  }
  if (kind === 'up') { const u = assetUrl(rest); return u ? image(art, u) : null; }
  if (kind === 'url') { const u = httpsUrl(rest); return u ? image(art, u, true) : null; }
  if (kind === 'tx') return badge(rest, color).canvas;
  return null;
}

// Adresse für <img src> oder CSS; null, solange noch geladen wird.
export function artUrl(art, color) {
  if (typeof art !== 'string' || art.length < 4) return null;
  const kind = art.slice(0, art.indexOf(':')), rest = art.slice(kind.length + 1);
  if (kind === 'gi' || kind === 'em') {
    const svg = iconSvg(kind, rest, safeColor(color));
    return svg ? svgUrl(svg) : null;
  }
  if (kind === 'up') return assetUrl(rest);
  if (kind === 'url') return httpsUrl(rest);
  if (kind === 'tx') { const b = badge(rest, color); return (b.url ??= b.canvas.toDataURL()); }
  return null;
}

// ---- Suche ----

const WORDS = Object.entries(DE_EN).map(([de, en]) => [fold(de), en]);
const TONE = /-(medium-light|medium-dark|light|medium|dark)$/;

function translations(term) {
  const out = [];
  for (const [de, en] of WORDS) {
    const hit = de === term || (term.length >= 3 && de.startsWith(term)) || (de.length >= 4 && term.startsWith(de) && term.length - de.length <= 2);
    if (hit) en.forEach((e, i) => out.push([e, (de === term ? 85 : 55) - Math.min(i, 9)]));
  }
  return out;
}

function score(name, parts, words, term, trans) {
  const has = (w) => parts.includes(w) || parts.includes(w + 's');
  let s = has(term) ? 100 : parts.some((p) => p.startsWith(term)) ? 65 : name.includes(term) ? 30 : 0;
  const w = words?.indexOf(term) ?? -1;
  if (w >= 0) s = Math.max(s, w === 0 ? 98 : 90);
  else if (words?.some((x) => x.startsWith(term))) s = Math.max(s, 60);
  else if (term.length >= 4 && words?.some((x) => x.includes(term))) s = Math.max(s, 25);
  for (const [en, weight] of trans) {
    if (weight <= s) continue;
    if (en.includes('-') ? name.includes(en) : has(en)) s = weight;
    else if (en.length >= 4 && parts.some((p) => p.startsWith(en))) s = Math.max(s, weight - 30);
  }
  return s;
}

// Kategorien der farbigen Bilder (für Filter in der Auswahl).
export async function iconCats() {
  return [...new Set((await index('em')).cats)].filter(Boolean);
}

export async function searchIcons(query = '', { set, cat, tone = '', limit = 60, offset = 0 } = {}) {
  const sets = cat ? ['em'] : set === 'gi' || set === 'em' ? [set] : ['em', 'gi'];
  if (cat && set === 'gi') return { total: 0, items: [] };
  const terms = fold(String(query).slice(0, 80)).split(/[^a-z0-9]+/).filter(Boolean).map((t) => [t, translations(t)]);
  const hits = [];
  for (const s of sets) {
    const ix = await index(s);
    ix.names.forEach((name, i) => {
      if (cat && ix.cats[i] !== cat) return;
      if (s === 'em') {   // Hauttöne: ohne Wahl nur die Grundfassung, sonst die gewählte Fassung
        const m = TONE.exec(name);
        if (m && ix.pos.has(name.slice(0, m.index))) { if (m[1] !== tone) return; }
        else if (tone && ix.pos.has(`${name}-${tone}`)) return;
      }
      let total = 0;
      if (terms.length) {
        const parts = name.split('-');
        for (const [term, trans] of terms) {
          const v = score(name, parts, ix.words[i], term, trans);
          if (!v) return;
          total += v;
        }
        total -= Math.min(parts.length, 9) / 10;
      }
      hits.push([total, `${s}:${name}`]);
    });
  }
  if (terms.length) hits.sort((a, b) => b[0] - a[0]);
  return { total: hits.length, items: hits.slice(offset, offset + limit).map((h) => h[1]) };
}

// ---- Kampagnen sichern und laden ----

function refs(v, out) {
  if (typeof v === 'string') { if (v.startsWith('up:')) out.add(v.slice(3)); }
  else if (v && typeof v === 'object') {
    if (typeof v.asset === 'string') out.add(v.asset);
    for (const x of Object.values(v)) refs(x, out);
  }
  return out;
}

const base64 = (blob) => new Promise((resolve, reject) => {
  const r = new FileReader();
  r.onload = () => resolve(r.result.slice(r.result.indexOf(',') + 1));
  r.onerror = () => reject(r.error);
  r.readAsDataURL(blob);
});

// players: false lässt Mitspieler (und damit ihre geheimen Kennungen) weg, z. B. zum Weitergeben.
export async function exportCampaign(state, { players = true } = {}) {
  const campaign = { ...state, vc: {}, players: {} };
  if (players) for (const [id, p] of Object.entries(state.players || {})) campaign.players[id] = { ...p, online: false };
  const parts = [`{"format":"pnpm-campaign","version":1,"campaign":${JSON.stringify(campaign)},"assets":[`];
  let first = true;
  for (const id of refs(campaign, new Set())) {
    const a = ID.test(id) ? await getAsset(id) : null;
    if (!a?.blob) continue;
    const { kind, name, type, size, created } = a;
    parts.push((first ? '' : ',') + JSON.stringify({ id, kind, name, type, size, created }).slice(0, -1) + ',"data":"', await base64(a.blob), '"}');
    first = false;
  }
  parts.push(']}');
  return new Blob(parts, { type: 'application/json' });
}

function bytes(b64) {
  const bin = atob(b64);
  const out = new Uint8Array(bin.length);
  for (let i = 0; i < bin.length; i++) out[i] = bin.charCodeAt(i);
  return out.buffer;
}

// Importierte Dateien sind fremd: migrate() baut den Stand neu auf, Dateien werden geprüft.
// Die Kampagne bekommt eine neue id und überschreibt so nie etwas.
export async function importCampaign(file) {
  if (file.size > LIMITS.campaignFile) throw new Error('Die Datei ist zu groß.');
  let data;
  try { data = JSON.parse(await file.text()); } catch { throw new Error('Die Datei ist keine gültige Kampagnendatei.'); }
  if (data?.format !== 'pnpm-campaign' || data.version !== 1 || !isObj(data.campaign)) {
    throw new Error('Das ist keine Kampagnendatei dieser App (oder eine neuere Version).');
  }
  let state;
  try { state = { ...migrate(data.campaign), id: uid('k') }; } catch { throw new Error('Die Kampagne in der Datei ist beschädigt.'); }
  for (const a of Array.isArray(data.assets) ? data.assets.slice(0, 2000) : []) {
    const type = a?.type, kind = kindOf(type);
    if (!kind || !ID.test(a.id) || typeof a.data !== 'string' || a.data.length > LIMITS[kind] * 1.4) continue;
    let buf;
    try { buf = bytes(a.data); } catch { continue; }
    if (buf.byteLength > LIMITS[kind] || (await assetId(buf)) !== a.id || (await getAsset(a.id))) continue;
    await putAsset({ id: a.id, kind, name: str(a.name, 120) || kind, type, size: buf.byteLength,
      blob: new Blob([buf], { type }), created: num(a.created, Date.now()), own: true });
  }
  changed();
  return state;
}
