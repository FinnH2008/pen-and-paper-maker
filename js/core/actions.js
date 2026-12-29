// Jede Änderung am Zustand läuft hier durch – samt Rechteprüfung.
// Spieler-Eingaben gelten als feindlich: nur geprüfte Werte landen im Zustand. Die GM darf alles.
import { uid, clamp, isObj } from './util.js';
import { setIn, delIn, getIn, safePath } from './patch.js';
import { roll, DiceError } from './dice.js';
import { rollTable } from './tables.js';
import { TERRAIN } from '../data/terrain.js';
import {
  newChar, newToken, addLog, fitRows, own, safeKey, validId, isColor, isArt, TEXT_MAX, DRAW_KINDS, MAX_MAP,
} from './state.js';
import { applyFx, availableChoices, fillVars, toNum } from './story.js';
import { canWalk, reveal } from './vision.js';

const MAX_OWN_CHARS = 20, MAX_CHARS = 500, MAX_ITEMS = 200, MAX_DRAWS = 500, MAX_POINTS = 4000, DOOR_REACH = 1.6, BIG = 1e9;

class Refused extends Error {}
const fail = (msg) => { throw new Refused(msg); };

// ───────────── Werte ─────────────

export const canControl = (state, actor, cid) =>
  actor?.role === 'gm' || (actor?.role === 'player' && own(own(state.chars, cid)?.owners, actor.id) === true);

const fieldsOf = (state) => state.system?.fields || [];
const charOf = (state, char) => (typeof char === 'string' ? own(state.chars, char) : char);

function barValue(ch, f) {
  const v = own(ch?.values, f.id);
  const base = isObj(f.def) ? f.def : { cur: f.def ?? f.max, max: f.max ?? f.def };
  return { cur: toNum(isObj(v) ? v.cur ?? base.cur : v ?? base.cur) ?? 0, max: toNum(isObj(v) ? v.max ?? base.max : base.max) ?? 0 };
}

/** (name) => Zahl für Formeln: @key, @key.max; berechnete Felder mit Schutz vor Zirkelbezügen. */
export function resolver(state, char) {
  const ch = charOf(state, char);
  const memo = new Map(), busy = new Set();
  const resolve = (name) => {
    if (!ch) return 0;
    const low = String(name).toLowerCase();
    if (memo.has(low)) return memo.get(low);
    if (busy.has(low)) return 0;
    const isMax = low.endsWith('.max');
    const key = isMax ? low.slice(0, -4) : low;
    const f = fieldsOf(state).find((x) => String(x.key).toLowerCase() === key);
    if (!f) return 0;
    busy.add(low);
    let v;
    if (f.type === 'calc') v = calc(f, resolve);
    else if (f.type === 'bar') v = barValue(ch, f)[isMax ? 'max' : 'cur'];
    else if (f.type === 'pips' && isMax) v = toNum(f.max) ?? 0;
    else {
      const raw = own(ch.values, f.id) ?? f.def;
      v = f.type === 'check' ? +!!raw : toNum(raw) ?? 0;
    }
    busy.delete(low);
    memo.set(low, v);
    return v;
  };
  return resolve;
}

function calc(f, resolve) {
  try { return toNum(roll(f.formula || '0', resolve, () => 0).total) ?? 0; } catch (e) { if (e instanceof DiceError) return 0; throw e; }
}

/** Wert eines Feldes (Feldobjekt, id oder key): bar → {cur,max}, check → bool, Zahlenfelder → Zahl, sonst Text. */
export function fieldValue(state, char, field) {
  const ch = charOf(state, char);
  const f = typeof field === 'string' ? fieldsOf(state).find((x) => x.id === field) || fieldsOf(state).find((x) => x.key === field) : field;
  if (!f) return undefined;
  if (f.type === 'calc') return calc(f, resolver(state, ch));
  if (f.type === 'bar') return barValue(ch, f);
  const raw = own(ch?.values, f.id) ?? f.def;
  if (f.type === 'num' || f.type === 'pips') return toNum(raw) ?? 0;
  if (f.type === 'check') return !!raw;
  return String(raw ?? '');
}

export const turnOrder = (combat) => Object.values(combat?.list || {}).sort((a, b) =>
  (b.init ?? -Infinity) - (a.init ?? -Infinity) || String(a.name).localeCompare(String(b.name), 'de') || (a.id < b.id ? -1 : 1));

// ───────────── Prüfungen ─────────────

const text = (v, max) => (typeof v === 'string' ? v.slice(0, max) : fail('Hier wird Text erwartet.'));
// Namen und Beschriftungen: keine Steuer- oder Richtungszeichen, keine Umbrüche.
const oneLine = (v, max) => text(v, max * 2).replace(/[\s\u0000-\u001f\u007f\u202a-\u202e\u2066-\u2069]+/g, ' ').trim().slice(0, max);
const number = (v, lo = -BIG, hi = BIG) => (typeof v === 'number' && Number.isFinite(v) ? clamp(v, lo, hi) : fail('Hier wird eine Zahl erwartet.'));
const object = (v) => (isObj(v) ? v : fail('Die Angaben sind unvollständig.'));
const list = (v, max) => (Array.isArray(v) && v.length <= max ? v : fail('Die Liste fehlt oder ist zu lang.'));
const image = (v) => (isArt(v) ? v : fail('Dieses Bild ist nicht erlaubt (nur Symbole, Uploads oder https-Adressen).'));
const color = (v) => (isColor(v) ? v : fail('Das ist keine gültige Farbe.'));
const found = (coll, id, msg) => own(coll, id) || fail(msg);

const sceneById = (s, id) => found(s.scenes, id, 'Diese Szene gibt es nicht.');
/** Spieler dürfen nur in der aktiven Szene handeln. */
function sceneFor(s, id, c) {
  if (!c.gm && id !== s.scene) fail('Diese Szene ist gerade nicht aktiv.');
  return sceneById(s, id);
}
const myChar = (s, c, cid) => {
  const ch = found(s.chars, cid, 'Diese Figur gibt es nicht.');
  if (!canControl(s, c.actor, cid)) fail('Diese Figur gehört dir nicht.');
  return ch;
};

// ───────────── Log, Würfel ─────────────

function addEntry(s, c, entry) {
  const r = addLog(s, entry, c.now);
  c.entry = r.entry;
  return r.state;
}

function speaker(s, c, cid) {
  if (cid !== undefined && cid !== null && cid !== '') {
    const ch = myChar(s, c, cid);
    return { from: c.from, name: ch.name, color: ch.color, as: cid };
  }
  const p = c.gm ? null : s.players[c.pid];
  return { from: c.from, name: p ? p.name : 'Spielleitung', color: p ? p.color : '', as: '' };
}

/** Empfänger eines Flüsterns: null = alle. */
function recipients(s, to) {
  if (to === undefined || to === null) return null;
  const ids = Object.keys(object(to)).filter((k) => to[k] === true && (k === 'gm' || own(s.players, k))).slice(0, 50);
  if (!ids.length) fail('Diesen Empfänger gibt es nicht.');
  return Object.fromEntries(ids.map((k) => [k, true]));
}

function rollEvents(c, hidden) {
  const ev = { t: 'roll', id: c.entry.id, from: c.from };
  if (!hidden) c.events.push({ to: 'all', ...ev });
  else {
    c.events.push({ to: 'gm', ...ev });
    if (!c.gm) c.events.push({ to: c.pid, ...ev });
  }
}

function logRoll(s, c, who, label, res, hidden) {
  s = addEntry(s, c, { type: 'roll', ...who, text: label, hidden, roll: res });
  rollEvents(c, hidden);
  return s;
}

const judge = (res, dc) => (res.success !== undefined ? res.success > 0 : res.total >= dc);

// ───────────── Figuren-Eingaben ─────────────

function fieldInput(f, v) {
  switch (f.type) {
    case 'num': return number(toNum(v));
    case 'pips': return Math.round(number(toNum(v), 0, toNum(f.max) || 100));
    case 'bar': return { cur: number(toNum(object(v).cur)), max: number(toNum(v.max)) };
    case 'check': return typeof v === 'boolean' ? v : v === 0 || v === 1 ? !!v : fail('Hier wird Ja oder Nein erwartet.');
    case 'text': return text(v, 500);
    case 'long': return text(v, TEXT_MAX);
    case 'select': {
      const s = text(v, 200);
      if (f.options?.length && s !== '' && !f.options.some((o) => String(o) === s)) fail('Diese Auswahl gibt es nicht.');
      return s;
    }
    default: return fail('Dieses Feld kann man nicht ändern.');
  }
}

const ITEM = {
  name: (v) => oneLine(v, 120),
  qty: (v) => number(toNum(v), 0),
  art: image,
  text: (v) => text(v, TEXT_MAX),
  roll: (v) => text(v, 300),
  cat: (v) => (v === 'item' || v === 'skill' ? v : fail('Unbekannte Art von Eintrag.')),
  n: (v) => number(v),
};

function itemInput(iid, v, prev) {
  if (!prev && !validId(iid)) fail('Ungültige Kennung für einen Gegenstand.');
  const it = { name: '', qty: 1, art: '', text: '', roll: '', cat: 'item', n: 0, ...prev, id: iid };
  for (const k of Object.keys(ITEM)) if (Object.hasOwn(object(v), k)) it[k] = ITEM[k](v[k]);
  return it;
}

/** Prüft eine Änderung eines Spielers an seiner Figur. Ergebnis: [pfad, wert] (wert undefined = zurücksetzen). */
function playerEdit(s, ch, path, v) {
  const [top, key, prop] = path;
  const depth = path.length;
  if (depth === 1 && top === 'name') return [path, oneLine(v, 80) || fail('Deine Figur braucht einen Namen.')];
  if (depth === 1 && top === 'art') return [path, image(v)];
  if (depth === 1 && top === 'color') return [path, color(v)];
  if (depth === 1 && top === 'desc') return [path, text(v, TEXT_MAX)];
  if (top === 'values') {
    const fieldById = (id) => fieldsOf(s).find((f) => f.id === id);
    if (depth === 1) {
      const out = {};
      for (const [fid, val] of Object.entries(object(v))) {
        const f = fieldById(fid);
        if (f && f.type !== 'calc' && f.type !== 'dice' && safeKey(fid)) out[fid] = fieldInput(f, val);
      }
      return [path, out];
    }
    const f = (safeKey(key) && fieldById(key)) || fail('Dieses Feld gibt es nicht.');
    if (depth === 2) return [path, v === null ? undefined : fieldInput(f, v)];
    if (depth === 3 && f.type === 'bar' && (prop === 'cur' || prop === 'max')) {
      return [['values', key], { ...barValue(ch, f), [prop]: number(toNum(v)) }];
    }
  }
  if (top === 'items') {
    if (depth === 1) {
      const entries = Object.entries(object(v));
      if (entries.length > MAX_ITEMS) fail('Das sind zu viele Gegenstände.');
      return [path, Object.fromEntries(entries.map(([iid, it]) => [iid, itemInput(iid, it, own(ch.items, iid))]))];
    }
    const prev = own(ch.items, key);
    if (depth === 2) {
      if (!prev && Object.keys(ch.items || {}).length >= MAX_ITEMS) fail('Dein Inventar ist voll.');
      return [path, itemInput(key, v, prev)];
    }
    if (depth === 3 && prev && Object.hasOwn(ITEM, prop)) return [path, ITEM[prop](v)];
  }
  return fail('Diesen Wert kannst du nicht ändern.');
}

// ───────────── Karte ─────────────

/** Nächstes freies, begehbares Feld bei den Helden (sonst im aufgedeckten Bereich bzw. in der Mitte). */
function freeSpot(s, scene) {
  const taken = new Set(Object.values(scene.tokens).map((t) => `${Math.floor(t.x)},${Math.floor(t.y)}`));
  const fog = scene.fog?.mode !== 'off';
  const lit = (x, y) => !fog || scene.fog.rows[y]?.[x] === '1';
  let pts = Object.values(scene.tokens).filter((t) => own(s.chars, t.char)?.kind === 'pc').map((t) => [t.x, t.y]);
  if (!pts.length && fog) scene.fog.rows.forEach((r, y) => { for (let x = 0; x < r.length; x++) if (r[x] === '1') pts.push([x + 0.5, y + 0.5]); });
  if (!pts.length) pts = [[scene.w / 2, scene.h / 2]];
  const ax = pts.reduce((a, p) => a + p[0], 0) / pts.length, ay = pts.reduce((a, p) => a + p[1], 0) / pts.length;
  let best = null, score = Infinity;
  for (let y = 0; y < scene.h; y++) {
    for (let x = 0; x < scene.w; x++) {
      const ch = scene.rows[y]?.[x];
      const solid = TERRAIN[ch]?.solid && !(ch === '.' && scene.bg?.art);
      if (!own(TERRAIN, ch) || TERRAIN[ch].blocks || solid || taken.has(`${x},${y}`)) continue;
      const d = Math.hypot(x + 0.5 - ax, y + 0.5 - ay) + (lit(x, y) ? 0 : 1000);
      if (d < score) { score = d; best = [x + 0.5, y + 0.5]; }
    }
  }
  return best || [Math.floor(scene.w / 2) + 0.5, Math.floor(scene.h / 2) + 0.5];
}

const moveToken = (s, sid, tid, x, y) => {
  const scene = s.scenes[sid];
  return setIn(setIn(s, ['scenes', sid, 'tokens', tid, 'x'], clamp(x, 0, scene.w)), ['scenes', sid, 'tokens', tid, 'y'], clamp(y, 0, scene.h));
};

/** Setzt für eine Liste [x,y,x,y,…] das Zeichen ch. */
function paintRows(rows, cells, ch) {
  const out = rows.map((r) => r.split(''));
  for (let i = 0; i + 1 < cells.length; i += 2) {
    const x = cells[i], y = cells[i + 1];
    if (Number.isInteger(x) && Number.isInteger(y) && out[y] && x >= 0 && x < out[y].length) out[y][x] = ch;
  }
  return out.map((r) => r.join(''));
}

const cellList = (v) => list(v, MAX_MAP * MAX_MAP * 2);
const fogRows = (scene) => fitRows(scene.fog?.rows, scene.w, scene.h, '0', (ch) => ch === '1');

// ───────────── Story und Kampf ─────────────

function goto(s, c, id) {
  const node = found(s.story.nodes, id, 'Diesen Story-Knoten gibt es nicht.');
  s = setIn(s, ['story', 'current'], id);
  s = setIn(s, ['story', 'nodes', id, 'seen'], true);
  s = setIn(s, ['story', 'trail'], [...(s.story.trail || []), id].slice(-500));
  s = setIn(s, ['story', 'votes'], {});
  if (own(s.scenes, node.scene)) s = setIn(s, ['scene'], node.scene);
  if (safeKey(node.amb)) s = setIn(s, ['audio', 'amb'], { [node.amb]: own(s.audio.amb, node.amb) || 0.6 });
  const fx = applyFx(s, node.fx, { now: c.now });
  c.events.push(...fx.events);
  s = fx.state;
  if (s.story.shown) s = addEntry(s, c, { type: 'story', from: 'gm', name: node.title, text: fillVars(node.text, s.story.vars) });
  return s;
}

function rollInit(s, c, cid) {
  try { return roll(s.system.initiative || '1d20', resolver(s, cid), c.rng).total; } catch (e) {
    if (e instanceof DiceError) return 0;
    throw e;
  }
}

function addCombatant(s, c, { token, tid = '', cid = '', name = '' }) {
  const ch = own(s.chars, cid);
  const id = uid('k');
  return setIn(s, ['combat', 'list', id], {
    id, name: token?.name || ch?.name || name || 'Unbekannt', art: token?.art || ch?.art || '', color: token?.color || ch?.color || '',
    char: ch ? cid : '', token: tid, hidden: !!token?.hidden,
    init: ch?.kind === 'pc' ? null : rollInit(s, c, cid), // Spielerfiguren würfeln selbst
  });
}

/** Nächster (dir 1) oder voriger (dir -1) Zug. */
function advance(s, dir) {
  const order = turnOrder(s.combat);
  let { round, turn } = s.combat;
  const i = order.findIndex((e) => e.id === turn);
  if (!order.length) turn = '';
  else if (i < 0) turn = order[0].id;
  else if (dir > 0) {
    if (i === order.length - 1) round++;
    turn = order[(i + 1) % order.length].id;
  } else if (i > 0) turn = order[i - 1].id;
  else if (round > 1) { round--; turn = order[order.length - 1].id; }
  return setIn(setIn(s, ['combat', 'round'], round), ['combat', 'turn'], turn);
}

const needFight = (s) => { if (!s.combat.on) fail('Gerade läuft kein Kampf.'); };

// ───────────── Aktionen nur für die Spielleitung ─────────────

const container = (s, path) => {
  for (let i = 1; i <= path.length; i++) {
    const v = getIn(s, path.slice(0, i));
    if (v === undefined) return;
    if (i < path.length && (v === null || typeof v !== 'object')) fail('Dieser Pfad führt ins Leere.');
  }
};
const gmPath = (p) => (safePath(p) ? p : fail('Ungültiger Pfad.'));

const GM = {
  set(s, a) {
    gmPath(a.path);
    if (a.value === undefined) fail('Der Wert fehlt.');
    container(s, a.path);
    return setIn(s, a.path, a.value);
  },
  del: (s, a) => delIn(s, gmPath(a.path)),
  merge(s, a) {
    const path = gmPath(a.path);
    container(s, path);
    const value = object(a.value), target = getIn(s, path);
    if (target !== undefined && !isObj(target)) fail('Hier lässt sich nichts zusammenführen.');
    if (target === undefined) s = setIn(s, path, {});
    for (const k of Object.keys(value)) if (safePath([k]) && value[k] !== undefined) s = setIn(s, [...path, k], value[k]);
    return s;
  },
  batch(s, a, c) {
    if (++c.depth > 3) fail('Zu tief verschachtelt.');
    for (const sub of list(a.actions, 2000)) s = run(s, sub, c);
    c.depth--;
    return s;
  },
  'scene.activate'(s, a) {
    sceneById(s, a.id);
    return setIn(s, ['scene'], a.id);
  },
  'story.goto': (s, a, c) => goto(s, c, a.id),
  'story.choose'(s, a, c) {
    const node = found(s.story.nodes, s.story.current, 'Gerade ist keine Story-Szene aktiv.');
    const choice = (node.choices || []).find((x) => x.id === a.choice) || fail('Diese Entscheidung gibt es nicht.');
    const check = choice.check;
    let ok = true;
    if (check) {
      if (a.outcome === 'ok' || a.outcome === 'fail') ok = a.outcome === 'ok';
      else {
        const vars = (name) => toNum(own(s.story.vars, name)) ?? 0;
        const res = roll(check.formula || '1d20', vars, c.rng);
        res.dc = toNum(check.dc) ?? 0;
        res.ok = ok = judge(res, res.dc);
        res.label = 'Probe';
        s = logRoll(s, c, { from: 'gm', name: 'Probe', color: '', as: '' }, choice.text, res, !!s.settings.gmRollsHidden);
      }
    }
    c.result = ok ? 'ok' : 'fail';
    if (ok) {
      const fx = applyFx(s, choice.fx, { now: c.now });
      c.events.push(...fx.events);
      s = fx.state;
    }
    s = setIn(s, ['story', 'votes'], {});
    const target = ok ? choice.to : check.fail;
    return own(s.story.nodes, target) ? goto(s, c, target) : s;
  },
  'story.show': (s, a) => setIn(s, ['story', 'shown'], !!a.on),

  'combat.start'(s) {
    s = setIn(setIn(s, ['combat', 'on'], true), ['combat', 'round'], 1);
    return setIn(s, ['combat', 'turn'], turnOrder(s.combat)[0]?.id || '');
  },
  'combat.next'(s) { needFight(s); return advance(s, 1); },
  'combat.prev'(s) { needFight(s); return advance(s, -1); },
  'combat.end': (s) => setIn(s, ['combat'], { on: false, round: 0, turn: '', list: {} }),
  'combat.add'(s, a, c) {
    const tokens = a.tokens === undefined ? [] : list(a.tokens, 200);
    const chars = a.chars === undefined ? [] : list(a.chars, 200);
    const scenes = [own(s.scenes, s.scene), ...Object.values(s.scenes)].filter(Boolean);
    const has = (key, id) => Object.values(s.combat.list).some((e) => e[key] === id);
    for (const tid of tokens) {
      const token = scenes.map((sc) => own(sc.tokens, tid)).find(Boolean);
      if (token && !has('token', tid)) s = addCombatant(s, c, { token, tid, cid: token.char });
    }
    for (const cid of chars) {
      if (!own(s.chars, cid) || has('char', cid)) continue;
      const token = Object.values(scenes[0]?.tokens || {}).find((t) => t.char === cid);
      s = addCombatant(s, c, { token, tid: token?.id || '', cid });
    }
    if (!tokens.length && !chars.length) {
      const name = a.name === undefined ? '' : oneLine(a.name, 80);
      if (!name) fail('Wen soll ich zum Kampf hinzufügen?');
      s = addCombatant(s, c, { name });
    }
    if (s.combat.on && !own(s.combat.list, s.combat.turn)) s = setIn(s, ['combat', 'turn'], turnOrder(s.combat)[0]?.id || '');
    return s;
  },
  'combat.del'(s, a) {
    found(s.combat.list, a.id, 'Diesen Kampfteilnehmer gibt es nicht.');
    if (s.combat.turn === a.id) {
      s = advance(s, 1);
      if (s.combat.turn === a.id) s = setIn(s, ['combat', 'turn'], '');
    }
    return delIn(s, ['combat', 'list', a.id]);
  },
  'combat.set'(s, a) {
    found(s.combat.list, a.id, 'Diesen Kampfteilnehmer gibt es nicht.');
    return setIn(s, ['combat', 'list', a.id, 'init'], a.init === null ? null : number(a.init));
  },

  sfx(s, a, c) {
    if (!safeKey(a.id)) fail('Diesen Klang gibt es nicht.');
    c.events.push({ to: 'all', t: 'sfx', id: a.id });
    return s;
  },
  'board.play'(s, a, c) { // eigene Tondatei geht vor eingebautem Effekt
    const b = found(s.board, a.id, 'Diese Taste gibt es auf dem Soundboard nicht.');
    if (b.asset) c.events.push({ to: 'all', t: 'sound', asset: b.asset, vol: clamp(toNum(b.vol) ?? 1, 0, 1) });
    else if (b.sfx) c.events.push({ to: 'all', t: 'sfx', id: b.sfx });
    else fail('Auf dieser Taste liegt noch kein Klang.');
    return s;
  },
  'board.stop'(s, a, c) {
    c.events.push({ to: 'all', t: 'soundstop' });
    return s;
  },
  focus(s, a, c) {
    c.events.push({ to: 'all', t: 'focus', x: number(a.x), y: number(a.y) });
    return s;
  },
  'player.kick'(s, a) {
    found(s.players, a.id, 'Diese Person sitzt nicht am Tisch.');
    for (const path of [['players', a.id], ['story', 'votes', a.id], ['vc', a.id], ['voiceFx', a.id]]) s = delIn(s, path);
    for (const cid of Object.keys(s.chars)) s = delIn(s, ['chars', cid, 'owners', a.id]);
    return s;
  },
  'table.roll'(s, a, c) {
    const t = found(s.tables, a.id, 'Diese Tabelle gibt es nicht.');
    const result = rollTable(s.tables, a.id, c.rng).slice(0, TEXT_MAX);
    c.result = result;
    return addEntry(s, c, { type: 'table', from: 'gm', name: t.name, text: result, hidden: a.hidden === true });
  },
  'terrain.paint'(s, a) {
    const scene = sceneById(s, a.scene);
    if (!own(TERRAIN, a.ch)) fail('Dieses Gelände gibt es nicht.');
    const rows = fitRows(scene.rows, scene.w, scene.h, 'g', (ch) => Object.hasOwn(TERRAIN, ch));
    return setIn(s, ['scenes', a.scene, 'rows'], paintRows(rows, cellList(a.cells), a.ch));
  },
  'fog.paint'(s, a) { // on: true deckt auf, false verdeckt
    const scene = sceneById(s, a.scene);
    return setIn(s, ['scenes', a.scene, 'fog', 'rows'], paintRows(fogRows(scene), cellList(a.cells), a.on ? '1' : '0'));
  },
  'fog.all'(s, a) {
    const scene = sceneById(s, a.scene);
    return setIn(s, ['scenes', a.scene, 'fog', 'rows'], fitRows([], scene.w, scene.h, a.on ? '1' : '0'));
  },
  'tokens.move'(s, a) {
    const scene = sceneById(s, a.scene);
    for (const [tid, pos] of Object.entries(object(a.moves))) {
      if (own(scene.tokens, tid)) s = moveToken(s, a.scene, tid, number(pos?.[0]), number(pos?.[1]));
    }
    return s;
  },
  'tokens.del'(s, a) {
    const scene = sceneById(s, a.scene);
    for (const tid of list(a.ids, 5000)) {
      if (!own(scene.tokens, tid)) continue;
      s = delIn(s, ['scenes', a.scene, 'tokens', tid]);
      for (const e of Object.values(s.combat.list)) if (e.token === tid) s = setIn(s, ['combat', 'list', e.id, 'token'], '');
    }
    return s;
  },
  'handout.show'(s, a, c) {
    found(s.handouts, a.id, 'Dieses Handout gibt es nicht.');
    const to = a.to === 'all' || a.to === 'none' ? a.to : recipients(s, a.to) || fail('An wen soll das Handout gehen?');
    if (to !== 'none') for (const t of to === 'all' ? ['all'] : Object.keys(to)) c.events.push({ to: t, t: 'handout', id: a.id });
    return setIn(s, ['handouts', a.id, 'to'], to);
  },
  'log.clear': (s) => setIn(s, ['log'], {}),

  'npc.reply'(s, a, c) {
    const ch = found(s.chars, a.char, 'Diese Figur gibt es nicht.');
    const body = text(a.text, TEXT_MAX).trim() || fail('Die Antwort ist leer.');
    return addEntry(s, c, { type: 'chat', from: 'gm', name: ch.name, color: ch.color, as: a.char, text: body, to: recipients(s, a.to) });
  },
  // Eigene Aktion, damit das fortgeschriebene Gedächtnis nicht im Rückgängig-Verlauf landet.
  'npc.memory'(s, a) {
    const ch = found(s.chars, a.char, 'Diese Figur gibt es nicht.');
    if (!ch.ai) fail('Diese Figur hat kein Gedächtnis.');
    return setIn(s, ['chars', a.char, 'ai', 'memory'], text(a.memory, TEXT_MAX));
  },
  'voice.fx'(s, a) {
    if (a.id !== 'gm' && !own(s.players, a.id)) fail('Diese Person sitzt nicht am Tisch.');
    if (a.effect === '') return delIn(s, ['voiceFx', a.id]);
    if (typeof a.effect !== 'string' || !/^[a-z]{1,24}$/.test(a.effect)) fail('Diesen Stimmfilter gibt es nicht.');
    return setIn(s, ['voiceFx', a.id], a.effect);
  },
};

// ───────────── Aktionen für alle (Spieler mit Prüfung) ─────────────

const ALL = {
  chat(s, a, c) {
    const body = text(a.text, TEXT_MAX).trim() || fail('Schreib erst etwas.');
    const who = speaker(s, c, a.as);
    return addEntry(s, c, { type: 'chat', ...who, text: body, to: recipients(s, a.to), ...(a.emote === true ? { emote: true } : {}) });
  },
  roll(s, a, c) {
    const formula = text(a.formula, 301);
    if (!formula.trim() || formula.length > 300) fail('Die Formel ist leer oder zu lang.');
    const who = speaker(s, c, a.char);
    const label = a.label === undefined || a.label === null ? '' : oneLine(a.label, 200);
    const res = roll(formula, who.as ? resolver(s, who.as) : undefined, c.rng);
    if (!Number.isFinite(res.total)) fail('Bei dieser Formel kommt keine Zahl heraus.');
    if (label) res.label = label;
    if (a.dc !== undefined && a.dc !== null && a.dc !== '') {
      res.dc = number(toNum(a.dc));
      res.ok = judge(res, res.dc);
    }
    const hidden = c.gm ? (typeof a.hidden === 'boolean' ? a.hidden : !!s.settings.gmRollsHidden) : a.hidden === true;
    c.result = res;
    return logRoll(s, c, who, label, res, hidden);
  },
  'token.move'(s, a, c) {
    const scene = sceneFor(s, a.scene, c);
    const t = found(scene.tokens, a.id, 'Diese Figur steht nicht auf der Karte.');
    const x = number(a.x), y = number(a.y);
    if (!c.gm) {
      if (!t.char || !canControl(s, c.actor, t.char)) fail('Das ist nicht deine Figur.');
      if (t.locked) fail('Diese Figur ist gerade festgesetzt.');
      if (s.settings.locked) fail('Die Spielleitung hat die Bewegung gerade gesperrt.');
      if (!canWalk(scene, t, { x, y })) fail('Da kommst du nicht durch.');
    }
    return moveToken(s, a.scene, a.id, x, y);
  },
  'char.create'(s, a, c) {
    const raw = object(a.char ?? {});
    let id = raw.id;
    if (!c.gm) {
      if (!s.settings.createChars) fail('Neue Figuren legt hier nur die Spielleitung an.');
      const all = Object.keys(s.chars);
      if (all.filter((cid) => canControl(s, c.actor, cid)).length >= MAX_OWN_CHARS) fail('Du hast schon sehr viele Figuren.');
      if (all.length >= MAX_CHARS) fail('In dieser Kampagne gibt es schon zu viele Figuren.');
    }
    if (id === undefined || id === '') id = uid('c');
    else if (!validId(id)) fail('Ungültige Kennung für die Figur.');
    else if (own(s.chars, id)) fail('Diese Figur gibt es schon.');
    let ch;
    if (c.gm) ch = newChar({ ...raw, id });
    else {
      // Besitzer, Art, GM-Notizen und KI legt nie der Spieler fest.
      ch = newChar({ id, kind: 'pc', owners: { [c.pid]: true } });
      for (const k of ['name', 'art', 'color', 'desc', 'values', 'items']) {
        if (Object.hasOwn(raw, k)) ch[k] = playerEdit(s, ch, [k], raw[k])[1];
      }
    }
    c.result = id;
    return setIn(s, ['chars', id], ch);
  },
  'char.set'(s, a, c) {
    const ch = myChar(s, c, a.id);
    if (!safePath(a.path) || !a.path.every((k) => typeof k === 'string')) fail('Ungültiger Pfad.');
    if (c.gm) {
      if (a.path[0] === 'id' || a.value === undefined) fail('Diesen Wert kann ich nicht setzen.');
      container(s, ['chars', a.id, ...a.path]);
      return setIn(s, ['chars', a.id, ...a.path], a.value);
    }
    const [path, value] = playerEdit(s, ch, a.path, a.value);
    const full = ['chars', a.id, ...path];
    return value === undefined ? delIn(s, full) : setIn(s, full, value);
  },
  'char.del'(s, a, c) {
    const ch = myChar(s, c, a.id);
    if (!safePath(a.path) || a.path.length !== 2 || a.path[0] !== 'items' || !own(ch.items, a.path[1])) {
      fail('Entfernen kannst du nur Gegenstände und Fähigkeiten.');
    }
    return delIn(s, ['chars', a.id, ...a.path]);
  },
  'char.claim'(s, a, c) {
    if (c.gm) fail('Das ist nur für Mitspieler gedacht.');
    const ch = found(s.chars, a.id, 'Diese Figur gibt es nicht.');
    if (ch.kind !== 'pc' || Object.values(ch.owners || {}).includes(true)) fail('Diese Figur ist nicht frei.');
    return setIn(s, ['chars', a.id, 'owners'], { [c.pid]: true });
  },
  'char.release'(s, a, c) {
    myChar(s, c, a.id);
    return c.gm ? setIn(s, ['chars', a.id, 'owners'], {}) : delIn(s, ['chars', a.id, 'owners', c.pid]);
  },
  'token.place'(s, a, c) {
    const ch = myChar(s, c, a.char);
    const scene = sceneById(s, s.scene);
    if (!c.gm && Object.values(scene.tokens).some((t) => t.char === a.char)) fail('Deine Figur steht schon auf der Karte.');
    const [x, y] = c.gm && a.x !== undefined ? [number(a.x, 0, scene.w), number(a.y, 0, scene.h)] : freeSpot(s, scene);
    const t = newToken({ name: ch.name, art: ch.art, color: ch.color, char: a.char, x, y });
    c.result = t.id;
    return setIn(s, ['scenes', s.scene, 'tokens', t.id], t);
  },
  ping(s, a, c) {
    const p = c.gm ? null : s.players[c.pid];
    c.events.push({
      to: 'all', t: 'ping', x: number(a.x, -1000, 1000), y: number(a.y, -1000, 1000), from: c.from,
      name: p ? p.name : 'Spielleitung', color: p ? p.color : '#e9b949',
    });
    return s;
  },
  door(s, a, c) {
    const scene = sceneFor(s, a.scene, c);
    const x = Math.floor(number(a.x)), y = Math.floor(number(a.y));
    if (!c.gm) {
      if (!s.settings.doors) fail('Türen öffnet hier nur die Spielleitung.');
      const near = Object.values(scene.tokens).some((t) =>
        t.char && canControl(s, c.actor, t.char) && Math.hypot(t.x - (x + 0.5), t.y - (y + 0.5)) <= DOOR_REACH + 1e-9);
      if (!near) fail('Du stehst zu weit weg.');
    }
    const door = own(TERRAIN, scene.rows[y]?.[x])?.door;
    if (!door) fail('Dort ist keine Tür.');
    if (door === 'locked' && !c.gm) fail('Die Tür ist verschlossen.');
    return setIn(s, ['scenes', a.scene, 'rows'], paintRows(scene.rows, [x, y], door === 'open' ? 'D' : 'O'));
  },
  'draw.add'(s, a, c) {
    const scene = sceneFor(s, a.scene, c);
    if (!c.gm && !s.settings.draw) fail('Zeichnen ist gerade ausgeschaltet.');
    const d = object(a.draw);
    if (!DRAW_KINDS.includes(d.kind)) fail('Diese Zeichenart gibt es nicht.');
    const pts = list(d.pts, MAX_POINTS).map((n) => Math.round(number(n, -5, MAX_MAP + 5) * 1000) / 1000);
    const min = d.kind === 'text' || d.kind === 'free' ? 2 : 4;
    if (pts.length < min || pts.length % 2) fail('Die Zeichnung ist unvollständig.');
    const body = d.text === undefined || d.text === null ? '' : text(d.text, 500);
    if (d.kind === 'text' && !body.trim()) fail('Der Text ist leer.');
    const fill = d.fill === undefined || d.fill === null || d.fill === '' ? '' : typeof d.fill === 'boolean' ? d.fill : color(d.fill);
    let id = d.id;
    if (id === undefined || id === '') id = uid('d');
    else if (!validId(id) || own(scene.draws, id)) fail('Diese Kennung ist schon vergeben oder ungültig.');
    if (!c.gm && Object.values(scene.draws).filter((x) => x.by === c.pid).length >= MAX_DRAWS) fail('Du hast schon sehr viel gezeichnet.');
    c.result = id;
    return setIn(s, ['scenes', a.scene, 'draws', id], {
      id, by: c.from, kind: d.kind, pts, color: color(d.color), width: number(d.width ?? 1, 0, 100), text: body, fill,
    });
  },
  'draw.del'(s, a, c) {
    const scene = sceneFor(s, a.scene, c);
    const d = found(scene.draws, a.id, 'Diese Zeichnung gibt es nicht.');
    if (!c.gm && d.by !== c.pid) fail('Du kannst nur deine eigenen Zeichnungen löschen.');
    return delIn(s, ['scenes', a.scene, 'draws', a.id]);
  },
  vote(s, a, c) {
    if (c.gm) fail('Abstimmen können nur Mitspieler.');
    const node = (s.story.shown && own(s.story.nodes, s.story.current)) || fail('Gerade gibt es nichts zu entscheiden.');
    if (a.choice === '' || a.choice === null) return delIn(s, ['story', 'votes', c.pid]);
    if (!availableChoices(s, node).some((x) => x.id === a.choice)) fail('Diese Wahl gibt es gerade nicht.');
    return setIn(s, ['story', 'votes', c.pid], a.choice);
  },
  'init.roll'(s, a, c) {
    const ch = myChar(s, c, a.char);
    if (!c.gm) needFight(s);
    let entries = Object.values(s.combat.list).filter((e) => e.char === a.char);
    if (!entries.length) {
      const token = Object.values(own(s.scenes, s.scene)?.tokens || {}).find((t) => t.char === a.char);
      const id = uid('k');
      const e = {
        id, name: token?.name || ch.name, art: token?.art || ch.art, color: token?.color || ch.color,
        char: a.char, token: token?.id || '', hidden: !!token?.hidden, init: null,
      };
      s = setIn(s, ['combat', 'list', id], e);
      entries = [e];
    }
    if (!c.gm) {
      entries = entries.filter((e) => e.init === null || e.init === undefined);
      if (!entries.length) fail('Du hast deine Initiative schon gewürfelt.');
    }
    for (const e of entries) {
      const res = roll(s.system.initiative || '1d20', resolver(s, a.char), c.rng);
      res.label = 'Initiative';
      // Würfe der GM für Gegner und NSC landen nicht im offenen Log – sonst verriete der Name sie.
      const hidden = c.gm && (ch.kind !== 'pc' || e.hidden || !!s.settings.gmRollsHidden);
      s = setIn(s, ['combat', 'list', e.id, 'init'], res.total);
      s = logRoll(s, c, { from: c.from, name: e.name, color: ch.color, as: a.char }, 'Initiative', res, hidden);
      c.result = res;
    }
    if (s.combat.on && !own(s.combat.list, s.combat.turn)) s = setIn(s, ['combat', 'turn'], turnOrder(s.combat)[0]?.id || '');
    return s;
  },
  'turn.end'(s, a, c) {
    needFight(s);
    const e = own(s.combat.list, s.combat.turn);
    if (!c.gm && !(e?.char && canControl(s, c.actor, e.char))) fail('Du bist gerade nicht am Zug.');
    return advance(s, 1);
  },
  'player.set'(s, a, c) {
    if (c.gm) fail('Das ist nur für Mitspieler gedacht.');
    if (a.name !== undefined) s = setIn(s, ['players', c.pid, 'name'], oneLine(a.name, 40) || fail('Du brauchst einen Namen.'));
    if (a.color !== undefined) s = setIn(s, ['players', c.pid, 'color'], color(a.color));
    return s;
  },
  'npc.say'(s, a, c) {
    if (!c.gm && !s.settings.npcChat) fail('Gespräche mit KI-Figuren sind gerade ausgeschaltet.');
    const ch = own(s.chars, a.char);
    if (!ch?.shared || !ch.ai?.on) fail('Mit dieser Figur kannst du gerade nicht reden.');
    const body = text(a.text, TEXT_MAX).trim() || fail('Schreib erst etwas.');
    const to = a.private === true ? { [c.from]: true } : null;
    s = addEntry(s, c, { type: 'chat', ...speaker(s, c, ''), text: body, to, toNpc: a.char });
    c.events.push({ to: 'gm', t: 'npc', char: a.char, from: c.from, n: c.entry.n });
    c.result = c.entry.n;
    return s;
  },
  'voice.set'(s, a, c) {
    if (typeof a.peer !== 'string' || !/^[\w.-]{1,128}$/.test(a.peer)) fail('Ungültige Sprachverbindung.');
    return setIn(s, ['vc', c.from], { peer: a.peer, muted: a.muted === true });
  },
  'voice.leave': (s, a, c) => delIn(s, ['vc', c.from]),
};

function run(s, a, c) {
  if (!isObj(a) || typeof a.type !== 'string') fail('Unbekannte Aktion.');
  if (Object.hasOwn(ALL, a.type)) return ALL[a.type](s, a, c);
  if (!Object.hasOwn(GM, a.type)) fail('Unbekannte Aktion.');
  if (!c.gm) fail('Das darf nur die Spielleitung.');
  return GM[a.type](s, a, c);
}

// Wovon das automatische Aufdecken abhängt.
const sight = (s, scene) => Object.values(scene?.tokens || {})
  .filter((t) => own(s.chars, t.char)?.kind === 'pc')
  .map((t) => `${t.id},${t.x},${t.y},${t.vision},${t.light}`).join(';');

/** Nacharbeiten: aktive Szene gültig halten, Nebel aufdecken, Zeitstempel. */
function finish(prev, s, now) {
  if (!own(s.scenes, s.scene)) s = setIn(s, ['scene'], Object.keys(s.scenes || {})[0] || '');
  for (const [sid, scene] of Object.entries(s.scenes || {})) {
    if (scene?.fog?.mode !== 'auto') continue;
    const before = own(prev.scenes, sid);
    const activated = sid === s.scene && prev.scene !== sid;
    if (!activated && before === scene) continue;
    if (!activated && before && before.rows === scene.rows && before.fog?.mode === 'auto' && sight(prev, before) === sight(s, scene)) continue;
    const rows = reveal(scene, s);
    if (rows !== scene.fog.rows) s = setIn(s, ['scenes', sid, 'fog', 'rows'], rows);
  }
  return setIn(s, ['updated'], now);
}

/**
 * Wendet eine Aktion an. Wirft nie: Bei Unerlaubtem oder Ungültigem bleibt `state` unverändert und `error` erklärt warum.
 * actor: { role: 'gm' } | { role: 'player', id }
 */
export function applyAction(state, action, actor, env = {}) {
  try {
    const gm = actor?.role === 'gm';
    const pid = !gm && actor?.role === 'player' ? actor.id : undefined;
    if (!gm && (pid === 'gm' || !own(state.players, pid))) fail('Du gehörst nicht zu diesem Tisch.');
    const c = { gm, pid, actor, from: gm ? 'gm' : pid, now: env.now ?? Date.now(), rng: env.rng ?? Math.random, events: [], depth: 0 };
    let next = run(state, action, c);
    if (next !== state) next = finish(state, next, c.now);
    return { state: next, events: c.events, ...(c.result !== undefined ? { result: c.result } : {}) };
  } catch (e) {
    const expected = e instanceof Refused || e instanceof DiceError;
    if (!expected) console.error(e);
    return { state, events: [], error: expected ? e.message : 'Diese Aktion hat nicht geklappt.' };
  }
}
