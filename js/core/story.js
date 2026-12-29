// Story-Karte: Bedingungen, Effekte und Variablen im Text.
import { uid, isObj } from './util.js';
import { setIn } from './patch.js';
import { own, safeKey, addLog } from './state.js';

export function toNum(v) {
  if (typeof v === 'boolean') return +v;
  if (typeof v === 'number') return Number.isFinite(v) ? v : null;
  if (typeof v !== 'string' || !v.trim()) return null;
  return Number.isFinite(+v) ? +v : null;
}

const CMP = {
  '=': (a, b) => a === b, '!=': (a, b) => a !== b,
  '>=': (a, b) => a >= b, '<=': (a, b) => a <= b, '>': (a, b) => a > b, '<': (a, b) => a < b,
};

function holds(vars, c) {
  if (!c?.v) return true;
  if (!Object.hasOwn(CMP, c.op)) return false;
  const b = toNum(c.val);
  const raw = own(vars, c.v) ?? (b === null ? '' : 0); // unbekannte Variable: 0 bzw. leer
  const a = toNum(raw);
  if (a !== null && b !== null) return CMP[c.op](a, b);
  return (c.op === '=' || c.op === '!=') && CMP[c.op](String(raw), String(c.val ?? ''));
}

/** Alle Bedingungen müssen erfüllt sein. */
export const testCond = (vars, conds) => !Array.isArray(conds) || conds.every((c) => holds(vars, c));

export const fillVars = (text, vars) => String(text ?? '').replace(/\{([^{}\n]{1,60})\}/g, (all, name) => {
  const v = own(vars, name.trim());
  return v === undefined ? all : String(v);
});

export const availableChoices = (state, node) =>
  (Array.isArray(node?.choices) ? node.choices : []).filter((c) => testCond(state.story.vars, c.cond));

function giveItem(state, e, ctx) {
  const pcs = Object.values(state.chars).filter((c) => c.kind === 'pc');
  const owned = pcs.filter((c) => Object.values(c.owners || {}).includes(true));
  const targets = own(state.chars, ctx.char) ? [state.chars[ctx.char]] : owned.length ? owned : pcs;
  const name = String(e.name ?? '').slice(0, 120);
  if (!name) return state;
  for (const ch of targets) {
    const items = Object.entries(ch.items || {});
    const [iid, it] = items.find(([, x]) => x.name === name) || [];
    if (it) state = setIn(state, ['chars', ch.id, 'items', iid, 'qty'], (toNum(it.qty) ?? 0) + 1);
    else {
      const id = uid('i');
      const n = items.reduce((m, [, x]) => Math.max(m, x.n || 0), 0) + 1;
      state = setIn(state, ['chars', ch.id, 'items', id], { id, name, qty: 1, art: e.art || '', text: '', roll: '', cat: 'item', n });
    }
  }
  return state;
}

/** Führt Effekte aus. ctx: { now, char? } – `item` geht an ctx.char, sonst an alle gespielten PCs. */
export function applyFx(state, fx, ctx = {}) {
  const events = [];
  let s = state;
  for (const e of Array.isArray(fx) ? fx : []) {
    if (!isObj(e)) continue;
    switch (e.t) {
      case 'var': {
        if (!safeKey(e.v)) break;
        const val = e.op === '+' ? (toNum(own(s.story.vars, e.v)) ?? 0) + (toNum(e.val) ?? 0) : toNum(e.val) ?? String(e.val ?? '');
        s = setIn(s, ['story', 'vars', e.v], val);
        break;
      }
      case 'scene':
        if (own(s.scenes, e.id)) s = setIn(s, ['scene'], e.id);
        break;
      case 'handout':
        if (own(s.handouts, e.id)) { s = setIn(s, ['handouts', e.id, 'to'], 'all'); events.push({ to: 'all', t: 'handout', id: e.id }); }
        break;
      case 'amb':
        s = setIn(s, ['audio', 'amb'], safeKey(e.id) ? { [e.id]: own(s.audio.amb, e.id) || 0.6 } : {});
        break;
      case 'sfx':
        if (e.id) events.push({ to: 'all', t: 'sfx', id: e.id });
        break;
      case 'item':
        s = giveItem(s, e, ctx);
        break;
      case 'log':
        s = addLog(s, { type: 'story', from: 'gm', text: fillVars(e.text, s.story.vars) }, ctx.now).state;
        break;
    }
  }
  return { state: s, events };
}
