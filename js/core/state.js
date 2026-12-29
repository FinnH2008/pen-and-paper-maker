// Neue Kampagnen, Szenen, Figuren … und das Auffrischen geladener Stände.
// Importe sind nicht vertrauenswürdig: migrate() baut jeden bekannten Wert mit dem richtigen Typ neu auf.
import { uid, clamp, isObj } from './util.js';
import { TERRAIN } from '../data/terrain.js';

export const VERSION = 1;
export const MAX_MAP = 80;
export const LOG_MAX = 1500;
export const TEXT_MAX = 4000;
const LONG = 100000; // GM-Texte beim Import nicht unnötig kürzen
export const TINTS = ['day', 'dusk', 'night', 'cave', 'blood', 'toxic', 'neon'];
export const WEATHER = ['none', 'rain', 'storm', 'snow', 'fog', 'embers', 'leaves', 'stars'];
export const FIELD_TYPES = ['num', 'bar', 'text', 'long', 'check', 'pips', 'select', 'calc', 'dice'];
export const DRAW_KINDS = ['free', 'line', 'rect', 'circle', 'text'];

/** Nur eigene Eigenschaften nachschlagen – „toString“ & Co. sind keine Einträge. */
export const own = (o, k) => (typeof k === 'string' && o && Object.hasOwn(o, k) ? o[k] : undefined);
/** Taugt der Text als Schlüssel in einer Sammlung? */
export const safeKey = (k) => typeof k === 'string' && k.length > 0 && k.length <= 100 && !(k in {}) && k !== 'prototype';
/** Strengere Regel für ids, die von Spielern kommen. */
export const validId = (k) => safeKey(k) && /^[\p{L}\p{N}_-]{1,40}$/u.test(k);
export const isColor = (c) => typeof c === 'string' && /^#(?:[0-9a-f]{3,4}|[0-9a-f]{6}|[0-9a-f]{8})$/i.test(c);
const ART = /^(?:(?:gi|em|up):[\w.-]{1,120}|url:https:\/\/[^\s"'<>`\\]{1,2000}|tx:[^\n<>"'`\\]{0,8})$/;
export const isArt = (a) => typeof a === 'string' && (a === '' || ART.test(a));

/** Bringt Zeilen auf w × h; Zeichen, die `ok` nicht erfüllen, werden zu `fill`. */
export function fitRows(rows, w, h, fill, ok = () => true) {
  return Array.from({ length: h }, (_, y) => {
    const r = typeof rows?.[y] === 'string' ? rows[y] : '';
    let s = '';
    for (let x = 0; x < w; x++) s += x < r.length && ok(r[x]) ? r[x] : fill;
    return s;
  });
}

/** Hängt einen Log-Eintrag an (laufende Nummer, höchstens LOG_MAX Einträge). */
export function addLog(state, entry, now = Date.now()) {
  const list = Object.values(state.log || {});
  let n = 0;
  for (const e of list) if (e.n > n) n = e.n;
  for (const j of Object.values(state.journal || {})) if (j.until > n) n = j.until;
  const id = uid('l');
  const full = { type: 'chat', from: 'gm', name: '', color: '', as: '', text: '', to: null, hidden: false, ...entry, id, n: n + 1, at: now };
  full.text = String(full.text).slice(0, TEXT_MAX);
  const log = { ...state.log, [id]: full };
  if (list.length + 1 > LOG_MAX) for (const e of list.sort((a, b) => a.n - b.n).slice(0, list.length + 1 - LOG_MAX)) delete log[e.id];
  return { state: { ...state, log }, entry: full };
}

const minimalSystem = () => ({
  name: 'Frei', desc: 'Schlichtes Regelwerk: Lebenspunkte, Notizen und Würfel.',
  fields: [
    { id: 'hp', key: 'hp', name: 'Lebenspunkte', group: 'Werte', type: 'bar', def: 10, max: 10, color: '#e5533d' },
    { id: 'notizen', key: 'notizen', name: 'Notizen', group: 'Werte', type: 'long', def: '' },
  ],
  initiative: '1d20', quick: ['1d20', '1d6', '2d6', '1d100'], conditions: [],
});

export function newScene(over = {}) {
  const { fill, ...o } = over;
  const size = (v, d) => (Number.isFinite(v) ? clamp(Math.round(v), 1, MAX_MAP) : d);
  const w = size(o.w, 30), h = size(o.h, 20);
  return {
    id: uid('s'), name: 'Neue Szene', tint: 'day', weather: 'none', tokens: {}, draws: {},
    ...o, w, h,
    rows: fitRows(o.rows, w, h, own(TERRAIN, fill) ? fill : 'g', (c) => Object.hasOwn(TERRAIN, c)),
    bg: { art: '', x: 0, y: 0, w, h, ...o.bg },
    grid: { on: true, color: '#000000', alpha: 0.25, unit: 'm', size: 1.5, ...o.grid },
    fog: { mode: 'off', ...o.fog, rows: fitRows(o.fog?.rows, w, h, '0', (c) => c === '1') },
  };
}

export const newChar = ({ ai, ...over } = {}) => ({
  id: uid('c'), name: 'Neue Figur', kind: 'pc', art: '', color: '#5b9bd5', owners: {}, desc: '', gm: '',
  values: {}, items: {}, shared: false, folder: '', ai: isObj(ai) ? { voice: '', voiceFx: '', ...ai } : ai ?? null, ...over,
});

export const newToken = (over = {}) => ({
  id: uid('t'), layer: 'token', name: '', art: '', color: '#d9dfe0', x: 0.5, y: 0.5, size: 1, rot: 0, flip: false,
  char: '', hidden: false, locked: false, conds: {}, light: 0, vision: 0, info: '', link: null, z: 0, ...over,
});

export const newNode = (over = {}) => ({
  id: uid('n'), title: 'Neue Szene', kind: 'scene', x: 0, y: 0, text: '', gm: '', art: '', scene: '', amb: '',
  choices: [], fx: [], seen: false, ...over,
});

export function newCampaign({ name, system, ...over } = {}) {
  const now = Date.now();
  const scene = newScene({ name: 'Erste Szene' });
  return {
    v: VERSION, id: uid('k'), name: name || 'Neue Kampagne', created: now, updated: now,
    settings: { createChars: true, draw: true, doors: true, locked: false, gmRollsHidden: false, npcChat: true },
    system: system ? structuredClone(system) : minimalSystem(),
    players: {}, chars: {}, scenes: { [scene.id]: scene }, scene: scene.id,
    story: { nodes: {}, start: '', current: '', shown: false, vars: {}, trail: [], votes: {} },
    handouts: {}, notes: {}, tables: {},
    combat: { on: false, round: 0, turn: '', list: {} },
    audio: { amb: {}, music: null },
    log: {}, journal: {}, vc: {}, voiceFx: {}, board: {},
    ...over,
  };
}

/** Wirksamer Stimmfilter: von der GM gesetzt, sonst durch einen Zustand auf einer eigenen Figur der aktiven Szene. */
export function voiceEffectFor(state, id) {
  const set = own(state.voiceFx, id);
  if (set) return set;
  const conds = state.system?.conditions || [];
  for (const t of Object.values(own(state.scenes, state.scene)?.tokens || {})) {
    if (own(own(state.chars, t.char)?.owners, id) !== true) continue;
    const c = conds.find((x) => x.voice && own(t.conds, x.id));
    if (c) return c.voice;
  }
  return '';
}

// ───────────── Import ─────────────

function clean(v, depth = 0) {
  if (typeof v === 'string') return v.slice(0, LONG * 2);
  if (typeof v === 'number') return Number.isFinite(v) ? v : 0;
  if (typeof v === 'boolean') return v;
  if (depth > 20 || v === null || typeof v !== 'object') return null;
  if (Array.isArray(v)) return v.slice(0, 20000).map((x) => clean(x, depth + 1));
  const o = {};
  for (const k of Object.keys(v)) if (safeKey(k)) o[k] = clean(v[k], depth + 1);
  return o;
}

const S = (v, max = 200, d = '') => (typeof v === 'string' ? v.slice(0, max) : typeof v === 'number' ? String(v).slice(0, max) : d);
const N = (v, d = 0, lo = -1e15, hi = 1e15) => {
  const n = typeof v === 'number' ? v : typeof v === 'string' && v.trim() ? +v : NaN;
  return Number.isFinite(n) ? clamp(n, lo, hi) : d;
};
const B = (v, d = false) => (typeof v === 'boolean' ? v : d);
const C = (v, d = '') => (isColor(v) ? v : d);
const A = (v) => (isArt(v) ? v : '');
const E = (v, list, d = list[0]) => (list.includes(v) ? v : d);
const O = (v) => (isObj(v) ? v : {});
const L = (v, max, fn) => (Array.isArray(v) ? v.slice(0, max).filter(isObj).map(fn) : []);
/** Sammlung { id: Eintrag } – der Schlüssel ist die id. */
const coll = (v, fn) => Object.fromEntries(Object.entries(O(v)).filter(([, x]) => isObj(x)).map(([k, x]) => [k, { ...fn(x, k), id: k }]));
const flags = (v) => Object.fromEntries(Object.entries(O(v)).filter(([, x]) => x === true));
const isFx = (v) => typeof v === 'string' && /^[a-z]{1,24}$/.test(v); // Kennung eines Stimmfilters
const ID = (v) => (typeof v === 'string' && /^[\w-]{1,100}$/.test(v) ? v : ''); // Klang- oder Datei-id

const fixField = (f) => {
  const out = {
    ...f, id: safeKey(f.id) ? f.id : uid('f'), key: S(f.key, 60), name: S(f.name, 80), group: S(f.group, 80),
    type: E(f.type, FIELD_TYPES, 'text'),
  };
  if ('formula' in f) out.formula = S(f.formula, 300);
  if ('roll' in f) out.roll = S(f.roll, 300);
  if ('max' in f) out.max = N(f.max, 0, 0, 1e9);
  if ('color' in f) out.color = C(f.color);
  if ('options' in f) out.options = Array.isArray(f.options) ? f.options.slice(0, 200).map((x) => S(x, 200)) : [];
  return out;
};

const fixSystem = (s) => {
  if (!isObj(s)) return minimalSystem();
  return {
    ...s, name: S(s.name, 100), desc: S(s.desc, LONG), fields: L(s.fields, 500, fixField),
    initiative: S(s.initiative, 300, '1d20'),
    quick: Array.isArray(s.quick) ? s.quick.slice(0, 50).map((q) => S(q, 300)).filter(Boolean) : [],
    conditions: L(s.conditions, 200, (c) => ({
      ...c, id: safeKey(c.id) ? c.id : uid('z'), name: S(c.name, 80), icon: A(c.icon), color: C(c.color, '#e9b949'),
      ...('voice' in c ? { voice: S(c.voice, 24) } : {}),
    })),
  };
};

const fixValue = (v) => {
  if (typeof v === 'string') return v.slice(0, LONG);
  if (typeof v === 'number' || typeof v === 'boolean') return v;
  if (isObj(v)) return Object.fromEntries(['cur', 'max'].filter((k) => k in v).map((k) => [k, N(v[k])]));
  return '';
};

const fixItem = (i) => ({
  name: S(i.name, 120), qty: N(i.qty, 1, 0, 1e9), art: A(i.art), text: S(i.text, LONG), roll: S(i.roll, 300),
  cat: E(i.cat, ['item', 'skill']), n: N(i.n),
});

const fixChar = (c) => newChar({
  ...c, name: S(c.name, 80, 'Figur'), kind: E(c.kind, ['pc', 'npc', 'monster']), art: A(c.art), color: C(c.color, '#5b9bd5'),
  owners: flags(c.owners), desc: S(c.desc, LONG), gm: S(c.gm, LONG),
  values: Object.fromEntries(Object.entries(O(c.values)).map(([k, v]) => [k, fixValue(v)])),
  items: coll(c.items, fixItem), shared: B(c.shared), folder: S(c.folder, 80),
  ai: isObj(c.ai) ? {
    on: B(c.ai.on), persona: S(c.ai.persona, LONG), knows: S(c.ai.knows, LONG), goal: S(c.ai.goal, LONG), memory: S(c.ai.memory, LONG),
    voice: S(c.ai.voice, 100), voiceFx: isFx(c.ai.voiceFx) ? c.ai.voiceFx : '',
  } : null,
});

const fixToken = (t) => newToken({
  ...t, layer: E(t.layer, ['token', 'prop']), name: S(t.name, 80), art: A(t.art), color: C(t.color, '#d9dfe0'),
  x: N(t.x, 0.5, 0, MAX_MAP), y: N(t.y, 0.5, 0, MAX_MAP), size: N(t.size, 1, 0.1, 40), rot: N(t.rot), flip: B(t.flip),
  char: S(t.char, 100), hidden: B(t.hidden), locked: B(t.locked), conds: flags(t.conds),
  light: N(t.light, 0, 0, 200), vision: N(t.vision, 0, 0, 200), info: S(t.info, LONG), z: N(t.z),
  link: isObj(t.link) && ['scene', 'node', 'handout'].includes(t.link.t) ? { t: t.link.t, id: S(t.link.id, 100) } : null,
});

const fixDraw = (d) => ({
  by: S(d.by, 100, 'gm'), kind: E(d.kind, DRAW_KINDS),
  pts: Array.isArray(d.pts) ? d.pts.slice(0, 20000).map((n) => N(n, 0, -1000, 1000)) : [],
  color: C(d.color, '#e5533d'), width: N(d.width, 1, 0, 100), text: S(d.text, 500),
  fill: typeof d.fill === 'boolean' ? d.fill : C(d.fill),
});

const fixScene = (s) => newScene({
  ...s, name: S(s.name, 100, 'Szene'), w: N(s.w, 30), h: N(s.h, 20),
  rows: Array.isArray(s.rows) ? s.rows : [],
  bg: { art: A(s.bg?.art), x: N(s.bg?.x), y: N(s.bg?.y), w: N(s.bg?.w, N(s.w, 30), 0, 1000), h: N(s.bg?.h, N(s.h, 20), 0, 1000) },
  grid: { on: B(s.grid?.on, true), color: C(s.grid?.color, '#000000'), alpha: N(s.grid?.alpha, 0.25, 0, 1), unit: S(s.grid?.unit, 12, 'm'), size: N(s.grid?.size, 1.5, 0, 1e6) },
  fog: { mode: E(s.fog?.mode, ['off', 'manual', 'auto']), rows: Array.isArray(s.fog?.rows) ? s.fog.rows : [] },
  tint: E(s.tint, TINTS), weather: E(s.weather, WEATHER),
  tokens: coll(s.tokens, fixToken), draws: coll(s.draws, fixDraw),
});

const fixFx = (e) => {
  const t = E(e.t, ['var', 'scene', 'handout', 'amb', 'sfx', 'item', 'log'], 'log');
  if (t === 'var') return { t, v: S(e.v, 60), op: E(e.op, ['=', '+']), val: typeof e.val === 'number' ? e.val : S(e.val, 500) };
  if (t === 'item') return { t, name: S(e.name, 120), art: A(e.art) };
  if (t === 'log') return { t, text: S(e.text, TEXT_MAX) };
  return { t, id: S(e.id, 100) };
};

const fixNode = (n) => newNode({
  ...n, title: S(n.title, 200), kind: E(n.kind, ['scene', 'choice', 'fight', 'secret', 'end']), x: N(n.x), y: N(n.y),
  text: S(n.text, LONG), gm: S(n.gm, LONG), art: A(n.art), scene: S(n.scene, 100), amb: S(n.amb, 60), seen: B(n.seen),
  choices: L(n.choices, 50, (c) => ({
    id: safeKey(c.id) ? c.id : uid('o'), text: S(c.text, 500), to: S(c.to, 100),
    cond: L(c.cond, 20, (q) => ({ v: S(q.v, 60), op: E(q.op, ['=', '!=', '>=', '<=', '>', '<']), val: typeof q.val === 'number' ? q.val : S(q.val, 500) })),
    check: isObj(c.check) ? { formula: S(c.check.formula, 300), dc: N(c.check.dc), fail: S(c.check.fail, 100) } : null,
    fx: L(c.fx, 50, fixFx),
  })),
  fx: L(n.fx, 50, fixFx),
});

const fixRoll = (r) => {
  const out = {
    formula: S(r.formula, 300), total: N(r.total),
    groups: L(r.groups, 200, (g) => ({
      sides: g.sides === 'F' ? 'F' : N(g.sides),
      dice: L(g.dice, 200, (d) => ({ v: N(d.v), ...(d.drop ? { drop: true } : {}), ...(d.x ? { x: true } : {}), ...('ok' in d ? { ok: !!d.ok } : {}) })),
      ...(g.count ? { count: true, target: S(g.target, 40) } : {}),
    })),
  };
  if ('success' in r) out.success = N(r.success);
  if ('crit' in r) out.crit = E(r.crit, ['hit', 'miss']);
  if ('label' in r) out.label = S(r.label, 200);
  if ('dc' in r) out.dc = N(r.dc);
  if ('ok' in r) out.ok = !!r.ok;
  return out;
};

const fixEntry = (e) => ({
  n: N(e.n), at: N(e.at), type: E(e.type, ['chat', 'roll', 'sys', 'story', 'table']), from: S(e.from, 100, 'gm'),
  name: S(e.name, 200), color: C(e.color), as: S(e.as, 100), text: S(e.text, TEXT_MAX),
  to: isObj(e.to) ? flags(e.to) : null, hidden: B(e.hidden),
  ...(e.emote ? { emote: true } : {}), ...(isObj(e.roll) ? { roll: fixRoll(e.roll) } : {}), ...(e.toNpc ? { toNpc: S(e.toNpc, 100) } : {}),
});

/** Macht aus einem gespeicherten oder importierten Stand eine vollständige Kampagne. Wirft mit deutscher Meldung. */
export function migrate(input) {
  if (!isObj(input)) throw new Error('Das ist keine Kampagne – die Datei hat den falschen Aufbau.');
  if (input.v !== undefined && !(Number(input.v) >= 1 && Number(input.v) <= VERSION)) {
    throw new Error('Diese Kampagne stammt aus einer anderen Version. Aktualisiere die App und versuch es noch einmal.');
  }
  if (!isObj(input.scenes) && !isObj(input.system) && !isObj(input.chars)) {
    throw new Error('Das ist keine Kampagne – dir fehlen darin Szenen, Figuren und Regelwerk.');
  }
  const s = clean(input);
  delete s.view;
  const base = newCampaign();
  let scenes = coll(s.scenes, fixScene);
  if (!Object.keys(scenes).length) scenes = base.scenes;
  const scene = own(scenes, s.scene) ? s.scene : Object.keys(scenes)[0];
  const story = O(s.story), combat = O(s.combat), audio = O(s.audio), settings = O(s.settings);
  const nodes = coll(story.nodes, fixNode);
  let log = coll(s.log, fixEntry);
  if (Object.keys(log).length > LOG_MAX) log = Object.fromEntries(Object.entries(log).sort((a, b) => a[1].n - b[1].n).slice(-LOG_MAX));
  const music = isObj(audio.music) ? audio.music : null;
  const list = coll(combat.list, (e) => ({
    name: S(e.name, 80), init: e.init === null || e.init === undefined ? null : N(e.init), art: A(e.art), color: C(e.color),
    char: S(e.char, 100), token: S(e.token, 100), hidden: B(e.hidden),
  }));
  return {
    ...s,
    v: VERSION, id: safeKey(s.id) ? s.id : base.id, name: S(s.name, 100, base.name),
    created: N(s.created, base.created), updated: N(s.updated, base.updated),
    settings: { ...settings, ...Object.fromEntries(Object.entries(base.settings).map(([k, d]) => [k, B(settings[k], d)])) },
    system: fixSystem(s.system),
    players: coll(s.players, (p) => ({ ...p, name: S(p.name, 40), color: C(p.color, '#5b9bd5'), secret: S(p.secret, 200), online: false, seen: N(p.seen) })),
    chars: coll(s.chars, fixChar),
    scenes, scene,
    story: {
      nodes,
      start: own(nodes, story.start) ? story.start : '',
      current: own(nodes, story.current) ? story.current : '',
      shown: B(story.shown),
      vars: Object.fromEntries(Object.entries(O(story.vars)).map(([k, v]) => [k, typeof v === 'number' ? v : S(v, 500)])),
      trail: Array.isArray(story.trail) ? story.trail.filter((x) => typeof x === 'string').slice(-500) : [],
      votes: Object.fromEntries(Object.entries(O(story.votes)).filter(([, v]) => typeof v === 'string')),
    },
    handouts: coll(s.handouts, (h) => ({
      title: S(h.title, 200), text: S(h.text, LONG), art: A(h.art),
      to: h.to === 'all' ? 'all' : isObj(h.to) ? flags(h.to) : 'none', n: N(h.n),
    })),
    notes: coll(s.notes, (x) => ({ title: S(x.title, 200), text: S(x.text, LONG), n: N(x.n) })),
    tables: coll(s.tables, (t) => ({ name: S(t.name, 100), group: S(t.group, 80), entries: S(t.entries, LONG) })),
    combat: { on: B(combat.on), round: N(combat.round, 0, 0), turn: own(list, combat.turn) ? combat.turn : '', list },
    audio: {
      amb: Object.fromEntries(Object.entries(O(audio.amb)).map(([k, v]) => [k, N(v, 0, 0, 1)])),
      music: music && { asset: S(music.asset, 200), name: S(music.name, 200), vol: N(music.vol, 0.7, 0, 1), loop: B(music.loop, true), at: N(music.at), on: B(music.on) },
    },
    log,
    journal: coll(s.journal, (j) => ({ n: N(j.n), at: N(j.at), title: S(j.title, 200), text: S(j.text, LONG), until: N(j.until), shared: B(j.shared) })),
    vc: {}, // Verbindungen aus einer früheren Sitzung gibt es nicht mehr
    voiceFx: Object.fromEntries(Object.entries(O(s.voiceFx)).filter(([, v]) => isFx(v))),
    board: coll(s.board, (b) => ({ name: S(b.name, 80), icon: A(b.icon), sfx: ID(b.sfx), asset: ID(b.asset), vol: N(b.vol, 1, 0, 1), n: N(b.n) })),
  };
}
