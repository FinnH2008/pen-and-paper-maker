// Zufallstabellen. Eine Zeile = ein Eintrag.
//   3x Text        dreifache Wahrscheinlichkeit
//   {Name}         würfelt auf einer anderen Tabelle
//   {2d6}          würfelt direkt
//   [a|b|c]        eine der Möglichkeiten
import { pick } from './util.js';
import { roll, hasDice, DiceError } from './dice.js';

export function parseEntries(text) {
  return String(text || '').split('\n').map((l) => l.trim()).filter(Boolean).map((l) => {
    const m = /^(\d{1,3})\s*[x×]\s+(.*)$/i.exec(l);
    return m ? { w: Math.max(1, +m[1]), text: m[2] } : { w: 1, text: l };
  });
}

const key = (s) => String(s).trim().toLowerCase();
export function findTable(tables, name) {
  return tables[name] || Object.values(tables).find((t) => key(t.name) === key(name));
}

export function rollTable(tables, name, rng = Math.random, depth = 0) {
  const t = findTable(tables, name);
  if (!t) return `{${name}?}`;
  const entries = parseEntries(t.entries);
  if (!entries.length) return '';
  let r = rng() * entries.reduce((s, e) => s + e.w, 0);
  const e = entries.find((x) => (r -= x.w) < 0) || entries[entries.length - 1];
  return expand(tables, e.text, rng, depth + 1);
}

export function expand(tables, text, rng = Math.random, depth = 0) {
  if (depth > 12) return '…';
  let s = String(text);
  for (let i = 0; i < 20 && /\[[^[\]]*\|[^[\]]*\]/.test(s); i++) s = s.replace(/\[([^[\]]*\|[^[\]]*)\]/g, (_, o) => pick(o.split('|'), rng));
  return s.replace(/\{([^{}]+)\}/g, (_, ref) => {
    if (findTable(tables, ref)) return rollTable(tables, ref, rng, depth);
    if (hasDice(ref)) { try { return String(roll(ref, () => 0, rng).total); } catch (e) { if (!(e instanceof DiceError)) throw e; } }
    return `{${ref}?}`;
  });
}
