// Exportiert die Daten der Web-Version nach data/*.json und die Referenzwerte für den Kartengenerator.
// Aufruf: node native/crates/core/tools/export-data.mjs
import { readFileSync, writeFileSync } from 'node:fs';
import { TERRAIN } from '../../../../js/data/terrain.js';
import { SYSTEMS } from '../../../../js/data/systems.js';
import { TABLES } from '../../../../js/data/tables.js';
import { demoCampaign } from '../../../../js/data/demo.js';
import { GENERATORS, generateMap } from '../../../../js/core/mapgen.js';
import { applyAction } from '../../../../js/core/actions.js';
import { viewFor } from '../../../../js/core/view.js';

const out = (name, v) => writeFileSync(new URL(`../${name}`, import.meta.url), JSON.stringify(v) + '\n');
const src = readFileSync(new URL('../../../../js/core/mapgen.js', import.meta.url), 'utf8');
const block = (name) => new Function(`return ${src.match(new RegExp(`const ${name} = (\\{[\\s\\S]*?\\n\\});`))[1]}`)();

out('data/terrain.json', TERRAIN);
out('data/systems.json', SYSTEMS);
out('data/tables.json', TABLES.map((t) => ({ ...t, entries: t.entries.trim() })));
out('data/demo.json', demoCampaign());
out('data/mapgen.json', { generators: GENERATORS, props: block('PROP'), ships: block('SHIP_ROOMS') });

// Prüfsumme je Karte; die Rust-Portierung muss Zeichen für Zeichen dasselbe liefern.
const f = (n) => (Math.round(n * 1e6) / 1e6).toString();
const canon = (m) => [
  m.rows.join('\n'),
  m.tokens.map((t) => [t.art, t.name, t.color, f(t.x), f(t.y), f(t.size), f(t.rot), +t.flip, f(t.light)].join('|')).join('\n'),
  m.rooms.map((r) => [r.x, r.y, r.w, r.h, r.name].join('|')).join('\n'),
  [f(m.spawn.x), f(m.spawn.y), m.tint, m.weather].join('|'),
].join('\n#\n');
const fnv = (s) => { let h = 2166136261; for (let i = 0; i < s.length; i++) h = Math.imul(h ^ s.charCodeAt(i), 16777619); return h >>> 0; };
const golden = [];
for (const g of GENERATORS) for (const t of g.themes) for (const [w, h] of [[12, 12], [20, 16], [32, 24], [48, 48], [80, 80], [64, 20], [18, 70]]) {
  for (let seed = 0; seed < (w * h > 2000 ? 3 : 12); seed++) golden.push([g.id, t.id, w, h, seed, fnv(canon(generateMap({ type: g.id, theme: t.id, w, h, seed })))]);
}
golden.push(['cave', 'natural', 32, 24, 'Drachenhöhle', fnv(canon(generateMap({ type: 'cave', seed: 'Drachenhöhle' })))]);
out('tests/data/mapgen_golden.json', golden);

// Ein angespielter Stand der Web-Version samt Spielersichten: Rust muss ihn laden und dieselben Sichten liefern.
const gm = { role: 'gm' };
let state = demoCampaign();
let seed = 1;
const env = { now: 1000, rng: () => ((seed = (seed * 16807) % 2147483647) / 2147483647) };
const play = (action, actor = gm) => {
  const r = applyAction(state, action, actor, env);
  if (!r.error) state = r.state;
};
play({ type: 'set', path: ['players', 'p1'], value: { id: 'p1', name: 'Ada', color: '#ff0000', secret: 'geheim-1', online: false, seen: 0 } });
play({ type: 'set', path: ['players', 'p2'], value: { id: 'p2', name: 'Ben', color: '#00ff00', secret: 'geheim-2', online: false, seen: 0 } });
const heroes = Object.values(state.chars).filter((c) => c.kind === 'pc').map((c) => c.id);
heroes.slice(0, 2).forEach((id, i) => play({ type: 'char.claim', id }, { role: 'player', id: `p${i + 1}` }));
const p1 = { role: 'player', id: 'p1' };
for (const t of Object.values(state.scenes[state.scene].tokens)) {
  if (t.char && t.char === heroes[0]) for (const dx of [1, -1]) play({ type: 'token.move', scene: state.scene, id: t.id, x: t.x + dx, y: t.y }, p1);
}
play({ type: 'story.show', on: true });
play({ type: 'story.goto', id: state.story.start });
play({ type: 'combat.add', tokens: Object.keys(state.scenes[state.scene].tokens) });
play({ type: 'combat.start' });
play({ type: 'chat', text: 'Hallo zusammen' }, p1);
play({ type: 'chat', text: 'Nur für die Spielleitung', to: { gm: true } }, p1);
play({ type: 'roll', formula: '2d6+1', hidden: true }, { role: 'player', id: 'p2' });
play({ type: 'roll', formula: '1d20', dc: 10, label: 'Probe' }, p1);
out('tests/data/web_state.json', { state, views: { p1: viewFor(state, 'p1'), p2: viewFor(state, 'p2') } });
