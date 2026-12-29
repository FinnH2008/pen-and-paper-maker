import test from 'node:test';
import assert from 'node:assert/strict';
import { visibleCells, reveal, canWalk } from '../../js/core/vision.js';
import { newScene, newChar, newToken, newCampaign } from '../../js/core/state.js';

const map = [
  'ggggggggg',
  'gggg#gggg',
  'gggg#gggg',
  'ggggDgggg',
  'gggg#gggg',
  '#########',
  'ggggggggg',
];
const scene = () => newScene({ w: 9, h: 7, rows: map });
const at = (x, y) => y * 9 + x;

test('Sicht: Mauern stoppen den Blick, sind selbst sichtbar', () => {
  const v = visibleCells(scene(), 1.5, 3.5, 20);
  assert.ok(v.has(at(1, 3)) && v.has(at(3, 3)));
  assert.ok(v.has(at(4, 3)), 'die Tür selbst ist sichtbar');
  assert.ok(v.has(at(4, 2)), 'die Mauer ist sichtbar');
  for (const x of [5, 6, 7, 8]) assert.ok(!v.has(at(x, 3)), `hinter der Tür: ${x}`);
  for (let x = 0; x < 9; x++) assert.ok(!v.has(at(x, 6)), 'hinter der durchgehenden Mauer');
  for (let x = 0; x < 4; x++) assert.ok(v.has(at(x, 5)), 'die Wand unten hat keine Lücken');
});

test('Sicht: Radius, offene Tür und Unsinn', () => {
  const s = scene();
  const near = visibleCells(s, 0.5, 0.5, 2);
  assert.ok(near.has(at(2, 0)) && !near.has(at(5, 0)));
  s.rows[3] = 'ggggOgggg';
  assert.ok(visibleCells(s, 1.5, 3.5, 20).has(at(7, 3)));
  assert.equal(visibleCells(s, NaN, 1, 5).size, 0);
  assert.equal(visibleCells(s, -3, 1, 5).size, 0);
});

test('Sicht: kein Blick durch die Ecke zwischen zwei Mauern', () => {
  const s = newScene({ w: 3, h: 3, rows: ['g#g', '#gg', 'ggg'] });
  assert.ok(!visibleCells(s, 0.5, 0.5, 9).has(4));
  assert.equal(canWalk(s, [0.5, 0.5], [1.5, 1.5]), false);
});

test('Laufen: Mauern, Türen, Kartenrand, Umweg', () => {
  const s = scene();
  assert.equal(canWalk(s, { x: 1.5, y: 3.5 }, { x: 3.5, y: 3.5 }), true);
  assert.equal(canWalk(s, { x: 1.5, y: 3.5 }, { x: 6.5, y: 3.5 }), false);
  assert.equal(canWalk(s, [1.5, 0.5], [8.5, 0.5]), true);
  assert.equal(canWalk(s, [1.5, 3.5], [1.5, 6.5]), false, 'kein Sprung über die Mauer');
  assert.equal(canWalk(s, [1.5, 3.5], [-1, 3.5]), false);
  assert.equal(canWalk(s, [1.5, 3.5], [99, 3.5]), false);
  assert.equal(canWalk(s, [1.5, 3.5], [NaN, 3.5]), false);
});

test('Laufen: aus versperrtem Start darf man heraus, aber nicht hindurch', () => {
  const s = scene();
  assert.equal(canWalk(s, [4.5, 3.5], [3.5, 3.5]), true);
  assert.equal(canWalk(s, [4.5, 2.5], [4.5, 1.5]), false, 'nicht tiefer in die Mauer');
  const water = newScene({ w: 3, h: 1, rows: ['gWg'] });
  assert.equal(canWalk(water, [0.5, 0.5], [2.5, 0.5]), false, 'solid versperrt den Weg');
  assert.ok(visibleCells(water, 0.5, 0.5, 5).has(2), 'aber nicht die Sicht');
});

test('Aufdecken: nur Spielerfiguren, Entdecktes bleibt, ohne Änderung gleiche Referenz', () => {
  const state = newCampaign();
  state.chars = { pc: newChar({ id: 'pc' }), ork: newChar({ id: 'ork', kind: 'monster' }) };
  const s = newScene({ w: 9, h: 7, rows: map, fog: { mode: 'auto' } });
  s.tokens = { a: newToken({ id: 'a', char: 'pc', x: 1.5, y: 3.5 }), b: newToken({ id: 'b', char: 'ork', x: 7.5, y: 6.5 }) };
  const rows = reveal(s, state);
  assert.equal(rows[3][3], '1');
  assert.equal(rows[3][7], '0');
  assert.equal(rows[6][7], '0', 'Monster decken nichts auf');
  s.fog.rows = rows;
  assert.equal(reveal(s, state), rows);
  s.tokens.a.x = 6.5;
  const more = reveal(s, state);
  assert.equal(more[3][7], '1');
  assert.equal(more[3][1], '1');
});

test('leeres Gelände ist nur auf Bild-Karten begehbar', async () => {
  const { canWalk } = await import('../../js/core/vision.js');
  const scene = { w: 3, h: 1, rows: ['...'], bg: { art: '' } };
  assert.equal(canWalk(scene, [0.5, 0.5], [2.5, 0.5]), false);
  assert.equal(canWalk({ ...scene, bg: { art: 'up:abc' } }, [0.5, 0.5], [2.5, 0.5]), true);
});
