import { test } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { GENERATORS, generateMap, isPassable } from '../../js/core/mapgen.js';
import { TERRAIN, isWalkable } from '../../js/data/terrain.js';

const names = (set) => new Set(JSON.parse(readFileSync(new URL(`../../assets/icons/${set}-index.json`, import.meta.url))).names);
const ICONS = { gi: names('gi'), em: names('em') };
const ALL = GENERATORS.flatMap((g) => g.themes.map((t) => [g.id, t.id]));
const SIZES = [[12, 12], [20, 16], [32, 24], [48, 48], [80, 80], [64, 20], [18, 70]];
const SEEDS = 40;

// Anzahl zusammenhängender begehbarer Gebiete (4er-Nachbarschaft, Türen zählen als Durchgang).
function areas({ w, h, rows }) {
  const seen = new Uint8Array(w * h);
  let count = 0, cells = 0;
  for (let y = 0; y < h; y++) for (let x = 0; x < w; x++) {
    if (seen[y * w + x] || !isPassable(rows[y][x])) continue;
    count++;
    const stack = [[x, y]];
    seen[y * w + x] = 1;
    while (stack.length) {
      const [cx, cy] = stack.pop();
      cells++;
      for (const [nx, ny] of [[cx + 1, cy], [cx - 1, cy], [cx, cy + 1], [cx, cy - 1]]) {
        if (nx < 0 || ny < 0 || nx >= w || ny >= h || seen[ny * w + nx] || !isPassable(rows[ny][nx])) continue;
        seen[ny * w + nx] = 1;
        stack.push([nx, ny]);
      }
    }
  }
  return { count, cells };
}

function check(m, label) {
  assert.equal(m.rows.length, m.h, label);
  for (const r of m.rows) {
    assert.equal(r.length, m.w, label);
    for (const ch of r) assert.ok(Object.hasOwn(TERRAIN, ch), `${label}: unbekanntes Zeichen ${ch}`);
  }
  const a = areas(m);
  assert.equal(a.count, 1, `${label}: ${a.count} getrennte Gebiete`);
  assert.ok(a.cells >= Math.min(20, m.w * m.h * 0.08), `${label}: nur ${a.cells} begehbare Zellen`);
  const sx = Math.floor(m.spawn.x), sy = Math.floor(m.spawn.y);
  assert.ok(isWalkable(m.rows[sy]?.[sx]), `${label}: Startpunkt nicht begehbar (${m.rows[sy]?.[sx]})`);
  for (const t of m.tokens) {
    assert.equal(t.id, undefined, label);
    assert.equal(t.layer, 'prop', label);
    assert.ok(t.x >= 0 && t.x <= m.w && t.y >= 0 && t.y <= m.h, `${label}: ${t.name} außerhalb (${t.x},${t.y})`);
    assert.ok(t.size > 0 && t.size <= 4, label);
    const [set, name] = t.art.split(':');
    assert.ok(ICONS[set]?.has(name), `${label}: Symbol ${t.art} fehlt`);
  }
  for (const r of m.rooms) assert.ok(r.x >= 0 && r.y >= 0 && r.x + r.w <= m.w && r.y + r.h <= m.h, `${label}: Raum ${r.name} außerhalb ${JSON.stringify(r)}`);
  assert.ok(['day', 'dusk', 'night', 'cave', 'blood', 'toxic', 'neon'].includes(m.tint), label);
  assert.ok(['none', 'rain', 'storm', 'snow', 'fog', 'embers', 'leaves', 'stars'].includes(m.weather), label);
}

test('Generatoren sind vollständig beschrieben', () => {
  assert.ok(GENERATORS.length >= 8);
  for (const g of GENERATORS) {
    assert.ok(g.id && g.name && g.desc && g.themes.length >= 2, g.id);
    for (const t of g.themes) assert.ok(t.id && t.name, g.id);
  }
});

test('gleicher seed ergibt dieselbe Karte, anderer seed eine andere', () => {
  for (const [type, theme] of ALL) {
    const o = { type, theme, w: 30, h: 22, seed: 1234 };
    assert.deepEqual(generateMap(o), generateMap(o), `${type}/${theme}`);
    assert.notDeepEqual(generateMap(o).tokens, generateMap({ ...o, seed: 99 }).tokens, `${type}/${theme}`);
  }
  assert.deepEqual(generateMap({ type: 'cave', seed: 'Drachenhöhle' }), generateMap({ type: 'cave', seed: 'Drachenhöhle' }));
});

for (const g of GENERATORS) {
  test(`${g.name}: zusammenhängend und gültig über viele seeds und Größen`, () => {
    for (const t of g.themes) for (const [w, h] of SIZES) {
      const n = w * h > 2000 ? 6 : SEEDS;
      for (let seed = 0; seed < n; seed++) check(generateMap({ type: g.id, theme: t.id, w, h, seed }), `${g.id}/${t.id} ${w}x${h} seed ${seed}`);
    }
  });
}

test('fill=false liefert keine Gegenstände, Größen werden begrenzt', () => {
  for (const [type, theme] of ALL) assert.equal(generateMap({ type, theme, w: 30, h: 24, seed: 3, fill: false }).tokens.length, 0, `${type}/${theme}`);
  const m = generateMap({ type: 'dungeon', w: 500, h: 1, seed: 1 });
  assert.equal(m.w, 80);
  assert.equal(m.h, 12);
  check(generateMap({ type: 'gibtsnicht', theme: 'auchnicht', seed: 1 }), 'Rückfall');
});
