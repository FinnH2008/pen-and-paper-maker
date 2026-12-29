// viewFor: was ein Spieler sehen darf. Grundsatz: nur ausdrücklich Erlaubtes geht raus (Positivliste),
// und Unverändertes behält seine Referenz, damit der Diff billig bleibt.
import { isObj } from './util.js';
import { own, voiceEffectFor } from './state.js';
import { availableChoices, fillVars } from './story.js';

const keys = (s) => new Set(s.split(' '));
const SETTINGS = keys('createChars draw doors locked gmRollsHidden npcChat');
const SYSTEM = keys('name desc fields initiative quick conditions');
const PLAYER = keys('id name color online seen');
const CHAR = keys('id name kind art color owners desc values items shared folder');
const BG = keys('art x y w h');
const GRID = keys('on color alpha unit size');
const TOKEN = keys('id layer name art color x y size rot flip char hidden locked conds light vision info z');
const DRAW = keys('id by kind pts color width text fill');
const HANDOUT = keys('id title text art n');
const ENTRY = keys('id name init art color char token hidden');
const LOG = keys('id n at type from name color as text to hidden emote roll toNpc');
const MUSIC = keys('asset name vol loop at on');
const JOURNAL = keys('id n at title text until shared');

/** Nur erlaubte Schlüssel; gibt das Original zurück, wenn nichts zu entfernen ist. */
function keep(o, allowed) {
  if (!isObj(o)) return o;
  if (Object.keys(o).every((k) => allowed.has(k))) return o;
  return Object.fromEntries(Object.entries(o).filter(([k]) => allowed.has(k)));
}

/** Sammlung filtern und umformen; fn liefert undefined für „weg“. */
function pickAll(coll, fn) {
  const out = {};
  for (const [id, x] of Object.entries(coll || {})) {
    const v = isObj(x) ? fn(x, id) : undefined;
    if (v !== undefined) out[id] = v;
  }
  return out;
}

/** Übernimmt aus `old` alles, was inhaltlich gleich geblieben ist. */
function share(old, next) {
  if (old === next) return old;
  if (Array.isArray(next)) {
    if (!Array.isArray(old) || old.length !== next.length) return next;
    const out = next.map((v, i) => share(old[i], v));
    return out.every((v, i) => v === old[i]) ? old : out;
  }
  if (!isObj(next) || !isObj(old)) return next;
  const names = Object.keys(next);
  let same = names.length === Object.keys(old).length;
  const out = {};
  for (const k of names) {
    out[k] = share(old[k], next[k]);
    if (same && (out[k] !== old[k] || !Object.hasOwn(old, k))) same = false;
  }
  return same ? old : out;
}

function sceneView(scene, pid, mine, sees, lit) {
  const fogOn = (scene.fog?.mode || 'off') !== 'off';
  const rows = (scene.rows || []).map((r, y) => {
    let s = '';
    for (let x = 0; x < r.length; x++) s += lit(x, y) ? (r[x] === 'Q' ? 'D' : r[x]) : '?';
    return s;
  });
  // Zeichnungen, die vollständig im Verdeckten liegen, könnten Geheimnisse verraten.
  const visibleDraw = (d) => {
    if (!fogOn || d.by === pid) return true;
    const p = d.pts || [];
    const cell = (i) => lit(Math.floor(p[i]), Math.floor(p[i + 1]));
    if ((d.kind === 'rect' || d.kind === 'circle') && p.length >= 4) {
      const circle = d.kind === 'circle';
      const radius = circle ? Math.hypot(p[2] - p[0], p[3] - p[1]) : 0;
      const [x0, x1] = circle ? [p[0] - radius, p[0] + radius] : [Math.min(p[0], p[2]), Math.max(p[0], p[2])];
      const [y0, y1] = circle ? [p[1] - radius, p[1] + radius] : [Math.min(p[1], p[3]), Math.max(p[1], p[3])];
      for (let y = Math.max(0, Math.floor(y0)); y <= Math.min(scene.h - 1, Math.floor(y1)); y++) {
        for (let x = Math.max(0, Math.floor(x0)); x <= Math.min(scene.w - 1, Math.floor(x1)); x++) if (lit(x, y)) return true;
      }
      return false;
    }
    for (let i = 0; i + 1 < p.length; i += 2) if (cell(i)) return true;
    return false;
  };
  return {
    id: scene.id, name: scene.name, w: scene.w, h: scene.h, rows,
    bg: keep(scene.bg, BG), grid: keep(scene.grid, GRID),
    fog: { mode: scene.fog?.mode || 'off', rows: scene.fog?.rows || [] },
    tint: scene.tint, weather: scene.weather,
    tokens: pickAll(scene.tokens, (t) => (mine(t.char) || sees(t) ? keep(t, TOKEN) : undefined)),
    draws: pickAll(scene.draws, (d) => (visibleDraw(d) ? keep(d, DRAW) : undefined)),
  };
}

function charView(state, ch, mine) {
  const talk = ch.ai?.on && ch.shared ? { talk: true } : {};
  if (mine) {
    const out = keep(ch, CHAR);
    return talk.talk ? { ...out, talk: true } : out;
  }
  if (ch.kind !== 'pc' && !ch.shared) return undefined;
  const bars = {};
  if (ch.kind === 'pc') {
    for (const f of state.system?.fields || []) if (f.type === 'bar' && own(ch.values, f.id) !== undefined) bars[f.id] = ch.values[f.id];
  }
  return {
    id: ch.id, name: ch.name, kind: ch.kind, art: ch.art, color: ch.color, desc: ch.desc, owners: ch.owners,
    shared: !!ch.shared, values: bars, items: {}, partial: true, ...talk,
  };
}

function storyView(state) {
  const story = state.story || {};
  const node = story.shown ? own(story.nodes, story.current) : undefined;
  if (!node) return { shown: !!story.shown, card: null, votes: {} };
  const choices = availableChoices(state, node).map((c) => ({ id: c.id, text: fillVars(c.text, story.vars) }));
  const ids = new Set(choices.map((c) => c.id));
  return {
    shown: true,
    card: { id: node.id, title: fillVars(node.title, story.vars), text: fillVars(node.text, story.vars), art: node.art, kind: node.kind, choices },
    votes: Object.fromEntries(Object.entries(story.votes || {}).filter(([, v]) => ids.has(v))),
  };
}

function combatView(state, mine, sees, tokens) {
  const cb = state.combat || {};
  const list = !cb.on ? {} : pickAll(cb.list, (e) => {
    if (e.hidden) return undefined; // vor Kampfbeginn und Verdeckte bleiben geheim
    const linked = tokens.filter((t) => (e.token ? t.id === e.token : e.char && t.char === e.char));
    if (linked.length && !mine(e.char) && !linked.some(sees)) {
      // Helden kennt man auch im Nebel, ausdrücklich versteckte Figuren nie.
      if (own(state.chars, e.char)?.kind !== 'pc' || linked.every((t) => t.hidden)) return undefined;
    }
    return keep(e, ENTRY);
  });
  return { on: !!cb.on, round: cb.round || 0, turn: own(list, cb.turn) ? cb.turn : '', list };
}

function build(state, pid) {
  const scene = own(state.scenes, state.scene);
  const mine = (cid) => own(own(state.chars, cid)?.owners, pid) === true;
  const fogOn = !!scene && (scene.fog?.mode || 'off') !== 'off';
  const lit = (x, y) => !fogOn || scene.fog?.rows?.[y]?.[x] === '1';
  const sees = (t) => !t.hidden && lit(Math.min(scene.w - 1, Math.floor(t.x)), Math.min(scene.h - 1, Math.floor(t.y)));
  const music = state.audio?.music;
  const voiceFx = {};
  for (const id of ['gm', ...Object.keys(state.players || {})]) {
    const fx = voiceEffectFor(state, id);
    if (fx) voiceFx[id] = fx;
  }
  return {
    v: state.v, id: state.id, name: state.name, created: state.created, updated: state.created, view: true,
    settings: keep(state.settings, SETTINGS),
    system: keep(state.system, SYSTEM),
    players: pickAll(state.players, (p) => keep(p, PLAYER)),
    chars: pickAll(state.chars, (ch, cid) => charView(state, ch, mine(cid))),
    scenes: scene ? { [state.scene]: sceneView(scene, pid, mine, sees, lit) } : {},
    scene: scene ? state.scene : '',
    story: storyView(state),
    handouts: pickAll(state.handouts, (h) => (h.to === 'all' || own(h.to, pid) === true ? keep(h, HANDOUT) : undefined)),
    notes: {},
    tables: {},
    board: {}, // Soundboard gehört der Spielleitung
    combat: combatView(state, mine, sees, Object.values(scene?.tokens || {})),
    audio: { amb: state.audio?.amb || {}, music: music ? keep(music, MUSIC) : null },
    // Verdeckte Einträge sieht nur, wer sie selbst gewürfelt hat; Geflüster nur Absender und Empfänger.
    log: pickAll(state.log, (e) => {
      if (e.from !== pid && (e.hidden || (e.to && own(e.to, pid) !== true))) return undefined;
      return keep(e, LOG);
    }),
    journal: pickAll(state.journal, (j) => (j.shared === true ? keep(j, JOURNAL) : undefined)),
    vc: pickAll(state.vc, (v) => ({ peer: v.peer, muted: !!v.muted })),
    voiceFx,
  };
}

const memo = new Map(); // pid → letzte Sicht

export function viewFor(state, pid) {
  const view = share(memo.get(pid), build(state, pid));
  memo.set(pid, view);
  return view;
}
