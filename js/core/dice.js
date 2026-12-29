// Würfel- und Formelsprache.
//   2d6+3 · 2W6+3 · 4d6kh3 (beste 3) · 2d20kl1 (schlechtester) · d6! (explodiert) · 5d10>=8 (Erfolge zählen)
//   1d100<=@wert (Prozentwurf) · 4dF (Fate) · (@kraft)d6 (Pool) · floor((@st-10)/2) · if(@hp<5, 2, 0)
export class DiceError extends Error {}

const FUNCS = {
  floor: Math.floor, ceil: Math.ceil, round: Math.round, abs: Math.abs,
  min: Math.min, max: Math.max,
  if: (c, a, b = 0) => (c ? a : b),
};
const MAX_DICE = 200;

function tokenize(src) {
  const out = [];
  const re = /\s*(?:(\d+(?:\.\d+)?)|(@[\p{L}_][\p{L}\p{N}_]*(?:\.max)?)|(>=|<=|==|!=|&&|\|\||[-+*/(),;<>=!%])|([\p{L}]+))/uy;
  while (re.lastIndex < src.length) {
    if (!src.slice(re.lastIndex).trim()) break;
    const at = re.lastIndex;
    const m = re.exec(src);
    if (!m) throw new DiceError(`Unerwartetes Zeichen „${src[at].trim() || src[at + 1]}“`);
    if (m[1]) out.push({ t: 'num', v: parseFloat(m[1]) });
    else if (m[2]) out.push({ t: 'ref', v: m[2].slice(1) });
    else if (m[3]) out.push({ t: 'op', v: m[3] });
    else {
      // Buchstabenfolge: Würfel (d/w), Modifikator (kh, kl, k, F) oder Funktionsname
      const w = m[4];
      const lw = w.toLowerCase();
      if (FUNCS[lw]) out.push({ t: 'fn', v: lw });
      else if (lw === 'd' || lw === 'w') out.push({ t: 'd' });
      else if (lw === 'df' || lw === 'wf') out.push({ t: 'd' }, { t: 'F' });
      else if (['kh', 'kl', 'k'].includes(lw)) out.push({ t: 'keep', v: lw === 'kl' ? 'l' : 'h' });
      else throw new DiceError(`„${w}“ kenne ich nicht`);
    }
  }
  return out;
}

function parse(src) {
  const toks = tokenize(src);
  let i = 0, depth = 0;
  const peek = () => toks[i];
  const isOp = (...ops) => peek()?.t === 'op' && ops.includes(peek().v);
  const eat = (v) => { if (!isOp(v)) throw new DiceError(`„${v}“ fehlt`); i++; };
  const bin = (next, ...ops) => () => {
    let l = next();
    while (isOp(...ops)) { const op = toks[i++].v; l = { t: 'bin', op, l, r: next() }; }
    return l;
  };
  const primary = () => {
    if (++depth > 60) throw new DiceError('Formel ist zu verschachtelt');
    const k = toks[i++];
    let n;
    if (!k) throw new DiceError('Formel ist unvollständig');
    if (k.t === 'num') n = { t: 'num', v: k.v };
    else if (k.t === 'ref') n = { t: 'ref', v: k.v };
    else if (k.t === 'd') { i--; n = { t: 'num', v: 1 }; }
    else if (k.t === 'fn') {
      eat('(');
      const args = [];
      if (!isOp(')')) { args.push(expr()); while (isOp(',', ';')) { i++; args.push(expr()); } }
      eat(')');
      n = { t: 'fn', v: k.v, args };
    } else if (k.t === 'op' && k.v === '(') { n = expr(); eat(')'); }
    else throw new DiceError(`Mit „${k.v || k.t}“ kann ich hier nichts anfangen`);
    if (peek()?.t === 'd') n = dice(n);
    depth--;
    return n;
  };
  const dice = (count) => {
    i++;
    const n = { t: 'dice', count, sides: null };
    const s = toks[i++];
    if (s?.t === 'num') n.sides = { t: 'num', v: s.v };
    else if (s?.t === 'F') n.sides = 'F';
    else if (s?.t === 'op' && s.v === '%') n.sides = { t: 'num', v: 100 };
    else if (s?.t === 'op' && s.v === '(') { n.sides = expr(); eat(')'); }
    else throw new DiceError('Nach dem W fehlt die Seitenzahl, z. B. 1W20');
    for (;;) {
      if (peek()?.t === 'keep') { n.keep = toks[i++].v; n.keepN = peek()?.t === 'num' ? toks[i++].v : 1; }
      else if (isOp('!')) { i++; n.explode = true; }
      else if (isOp('>=', '<=') && !n.cmp) { n.cmp = toks[i++].v; n.cmpTo = unary(); }
      else break;
    }
    return n;
  };
  const unary = () => {
    if (isOp('-')) { i++; return { t: 'neg', e: unary() }; }
    if (isOp('+')) { i++; return unary(); }
    if (isOp('!')) { i++; return { t: 'not', e: unary() }; }
    return primary();
  };
  const mul = bin(unary, '*', '/');
  const add = bin(mul, '+', '-');
  const cmp = bin(add, '>=', '<=', '>', '<', '=', '==', '!=');
  const and = bin(cmp, '&&');
  const expr = bin(and, '||');
  if (!toks.length) throw new DiceError('Leere Formel');
  const tree = expr();
  if (i < toks.length) throw new DiceError(`„${peek().v || 'W'}“ steht an der falschen Stelle`);
  return tree;
}

const OPS = {
  '+': (a, b) => a + b, '-': (a, b) => a - b, '*': (a, b) => a * b, '/': (a, b) => (b ? a / b : 0),
  '>=': (a, b) => +(a >= b), '<=': (a, b) => +(a <= b), '>': (a, b) => +(a > b), '<': (a, b) => +(a < b),
  '=': (a, b) => +(a === b), '==': (a, b) => +(a === b), '!=': (a, b) => +(a !== b),
  '&&': (a, b) => +(!!a && !!b), '||': (a, b) => +(!!a || !!b),
};

/** Wertet eine Formel aus. resolve(name) liefert Werte für @name. */
export function roll(src, resolve = () => 0, rng = Math.random) {
  if (String(src).length > 300) throw new DiceError('Formel ist zu lang');
  const tree = parse(String(src));
  const groups = [];
  let rolled = 0;
  const one = (sides) => {
    if (++rolled > MAX_DICE) throw new DiceError(`Höchstens ${MAX_DICE} Würfel pro Wurf`);
    return sides === 'F' ? Math.floor(rng() * 3) - 1 : 1 + Math.floor(rng() * sides);
  };
  const ev = (n) => {
    switch (n.t) {
      case 'num': return n.v;
      case 'neg': return -ev(n.e);
      case 'not': return ev(n.e) ? 0 : 1;
      case 'ref': { const v = Number(resolve(n.v)); return Number.isFinite(v) ? v : 0; }
      case 'fn': return FUNCS[n.v](...n.args.map(ev));
      case 'bin': return OPS[n.op](ev(n.l), ev(n.r));
      case 'dice': {
        const count = Math.floor(ev(n.count));
        const sides = n.sides === 'F' ? 'F' : Math.floor(ev(n.sides));
        if (count > MAX_DICE) throw new DiceError(`Höchstens ${MAX_DICE} Würfel pro Wurf`);
        if (sides !== 'F' && (sides < 1 || sides > 10000)) throw new DiceError('Ein Würfel braucht 1 bis 10000 Seiten');
        const dice = [];
        for (let k = 0; k < count; k++) {
          let v = one(sides);
          dice.push({ v });
          if (n.explode && sides !== 'F' && sides > 1) while (v === sides) { v = one(sides); dice.push({ v, x: true }); }
        }
        if (n.keep) {
          const order = [...dice].sort((a, b) => (n.keep === 'h' ? b.v - a.v : a.v - b.v));
          order.slice(Math.max(0, n.keepN)).forEach((d) => { d.drop = true; });
        }
        const g = { sides, dice };
        groups.push(g);
        const live = dice.filter((d) => !d.drop);
        if (n.cmp) {
          const to = ev(n.cmpTo);
          live.forEach((d) => { d.ok = n.cmp === '>=' ? d.v >= to : d.v <= to; });
          g.count = true; g.target = n.cmp + to;
          return live.filter((d) => d.ok).length;
        }
        return live.reduce((s, d) => s + d.v, 0);
      }
    }
  };
  let total = ev(tree);
  total = Math.round(total * 100) / 100;
  const g = groups[0];
  const res = { formula: String(src).trim(), total, groups };
  if (groups.length === 1 && g.count) res.success = total;
  const natural = groups.length ? g.dice.filter((d) => !d.drop) : [];
  if (g?.sides === 20 && natural.length === 1) { if (natural[0].v === 20) res.crit = 'hit'; if (natural[0].v === 1) res.crit = 'miss'; }
  return res;
}

/** Nur prüfen; gibt eine Fehlermeldung oder null zurück. */
export function check(src) {
  try { parse(String(src)); return null; } catch (e) { if (e instanceof DiceError) return e.message; throw e; }
}

export const hasDice = (src) => /(^|[^\p{L}@])[dw](\d|f|%|\()/iu.test(String(src));
/** Anzeige auf Deutsch: 1d20 → 1W20 */
export const pretty = (src) => String(src).replace(/(^|[^\p{L}@_])(\d*)[dw](?=\d|F|%|\()/giu, '$1$2W');
