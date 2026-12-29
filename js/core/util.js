// Kleine Helfer ohne Abhängigkeiten – laufen im Browser und in Node (Tests).
const ABC = 'abcdefghijkmnpqrstuvwxyz23456789';

export function uid(prefix = '', len = 10) {
  const a = crypto.getRandomValues(new Uint8Array(len));
  let s = prefix;
  for (const b of a) s += ABC[b % ABC.length];
  return s;
}

export const roomCode = () => uid('', 6).toUpperCase();
export const clamp = (v, lo, hi) => Math.min(hi, Math.max(lo, v));
export const isObj = (v) => v !== null && typeof v === 'object' && !Array.isArray(v);
export const num = (v, d = 0) => (Number.isFinite(+v) && v !== '' && v !== null ? +v : d);
export const str = (v, max = 200) => (typeof v === 'string' ? v : v == null ? '' : String(v)).slice(0, max);
export const pick = (arr, rng = Math.random) => arr[Math.floor(rng() * arr.length)];
export const sortBy = (arr, f) => [...arr].sort((a, b) => { const x = f(a), y = f(b); return x < y ? -1 : x > y ? 1 : 0; });
export const values = (o) => Object.values(o || {});
export const plain = (v) => JSON.parse(JSON.stringify(v));

// Reproduzierbarer Zufall (mulberry32) für Generatoren.
export function seeded(seed) {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) | 0;
    let t = Math.imul(a ^ (a >>> 15), 1 | a);
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}

export function hashStr(s) {
  let h = 2166136261;
  for (let i = 0; i < s.length; i++) h = Math.imul(h ^ s.charCodeAt(i), 16777619);
  return h >>> 0;
}

export function throttle(fn, ms) {
  let last = 0, timer = null, args;
  const run = () => { last = Date.now(); timer = null; fn(...args); };
  const t = (...a) => {
    args = a;
    const wait = ms - (Date.now() - last);
    if (wait <= 0) { if (timer) clearTimeout(timer); run(); } else if (!timer) timer = setTimeout(run, wait);
  };
  t.flush = () => { if (timer) { clearTimeout(timer); run(); } };
  return t;
}

export function debounce(fn, ms) {
  let timer = null, args;
  const d = (...a) => { args = a; clearTimeout(timer); timer = setTimeout(() => { timer = null; fn(...args); }, ms); };
  d.flush = () => { if (timer) { clearTimeout(timer); timer = null; return fn(...args); } };
  return d;
}

export const COLORS = ['#e5533d', '#e9b949', '#6fbf73', '#4aa8a0', '#5b9bd5', '#8f7ae5', '#d56bb0', '#c98a5a', '#d9dfe0', '#7d8c8a'];
