import test from 'node:test';
import assert from 'node:assert/strict';
import { roll, check, pretty, hasDice, DiceError } from '../../js/core/dice.js';
import { diff, applyPatch, setIn, delIn, getIn, safePath } from '../../js/core/patch.js';
import { rollTable, expand, parseEntries } from '../../js/core/tables.js';
import { seeded } from '../../js/core/util.js';

// Zufall, der vorgegebene Werte auf einem Würfel mit `sides` Seiten liefert
const seq = (sides, ...v) => { let i = 0; return () => (v[i++ % v.length] - 1) / sides + 1e-9; };

test('Würfel: Grundformen', () => {
  assert.equal(roll('2d6+3', undefined, seq(6, 4, 5)).total, 12);
  assert.equal(roll('2W6 + 3', undefined, seq(6, 1, 1)).total, 5);
  assert.equal(roll('w20', undefined, seq(20, 20)).crit, 'hit');
  assert.equal(roll('1d20+5', undefined, seq(20, 1)).crit, 'miss');
  assert.equal(roll('10-2*3').total, 4);
  assert.equal(roll('-(2+3)').total, -5);
  assert.equal(roll('d%', undefined, seq(100, 37)).total, 37);
});
test('Würfel: behalten, explodieren, Erfolge', () => {
  assert.equal(roll('4d6kh3', undefined, seq(6, 1, 6, 5, 4)).total, 15);
  assert.equal(roll('2d20kl1', undefined, seq(20, 18, 3)).total, 3);
  assert.equal(roll('1d6!', undefined, seq(6, 6, 6, 2)).total, 14);
  const r = roll('5d10>=8', undefined, seq(10, 8, 9, 1, 2, 10));
  assert.equal(r.total, 3); assert.equal(r.success, 3);
  assert.equal(roll('1d100<=@schleichen', () => 50, seq(100, 51)).success, 0);
  const f = roll('4dF', undefined, () => 0.99); assert.equal(f.total, 4);
});
test('Würfel: Referenzen und Funktionen', () => {
  const vals = { st: 16, 'hp': 3, 'hp.max': 12, stärke: 4 };
  const res = (k) => vals[k];
  assert.equal(roll('floor((@st-10)/2)', res).total, 3);
  assert.equal(roll('if(@hp<5, 2, 0)', res).total, 2);
  assert.equal(roll('@hp.max', res).total, 12);
  assert.equal(roll('(@stärke)d6', res, seq(6, 1)).groups[0].dice.length, 4);
  assert.equal(roll('min(3;1)+max(2,5)').total, 6);
});
test('Würfel: Fehler sind verständlich', () => {
  for (const bad of ['', '2d', 'foo', '1+', '(1', '1d6)', '999d6', 'd99999']) assert.throws(() => roll(bad), DiceError, bad);
  assert.equal(check('1d20+@st'), null);
  assert.ok(check('1d20+'));
  assert.equal(pretty('2d6+1d4'), '2W6+1W4');
  assert.ok(hasDice('2w6')); assert.ok(!hasDice('Wald'));
});
test('Patch: diff und apply ergeben den Zielzustand', () => {
  const a = { x: 1, l: ['aa', 'bb'], o: { p: { q: 1 }, gone: 2 }, arr: [1] };
  const b = { x: 1, l: ['aa', 'bc'], o: { p: { q: 2, r: null } }, arr: [1, 2], neu: { z: [] } };
  const p = JSON.parse(JSON.stringify(diff(a, b)));
  assert.deepEqual(applyPatch(a, p), b);
  assert.deepEqual(applyPatch(b, diff(b, a)), a);
  assert.equal(diff(a, a).length, 0);
});
test('Patch: unveränderlich, teilt Struktur, wehrt Prototypen ab', () => {
  const a = { k: { v: 1 }, s: { t: 1 } };
  const b = setIn(a, ['k', 'v'], 2);
  assert.equal(a.k.v, 1); assert.equal(b.s, a.s);
  assert.equal(setIn(a, ['k', 'v'], 1), a);
  assert.deepEqual(delIn(a, ['k', 'v']), { k: {}, s: { t: 1 } });
  setIn({}, ['__proto__', 'boese'], 1); assert.equal({}.boese, undefined);
  assert.equal(safePath(['a', '__proto__']), false);
  assert.equal(getIn({}, ['constructor']), undefined);
});
test('Tabellen: Gewichte, Verweise, Alternativen, Schleifen', () => {
  const t = { a: { name: 'Ort', entries: '3x {Farbe} Turm\nHöhle' }, b: { name: 'Farbe', entries: 'roter\nblauer' }, c: { name: 'Loop', entries: '{Loop}' } };
  assert.deepEqual(parseEntries('3x Gold\n\nNichts'), [{ w: 3, text: 'Gold' }, { w: 1, text: 'Nichts' }]);
  const rng = seeded(7); let turm = 0;
  for (let i = 0; i < 400; i++) { const r = rollTable(t, 'ort', rng); assert.match(r, /^(roter|blauer) Turm$|^Höhle$/); if (r !== 'Höhle') turm++; }
  assert.ok(turm > 250 && turm < 350);
  assert.equal(rollTable(t, 'Loop'), '…');
  assert.match(expand(t, '[a|b] {1d1} {fehlt}'), /^[ab] 1 \{fehlt\?\}$/);
});
