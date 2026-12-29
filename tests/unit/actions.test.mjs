import test from 'node:test';
import assert from 'node:assert/strict';
import { applyAction, resolver, fieldValue, canControl } from '../../js/core/actions.js';
import { newCampaign, newScene, newChar, newToken, newNode, migrate, voiceEffectFor, LOG_MAX } from '../../js/core/state.js';
import { testCond, fillVars, applyFx } from '../../js/core/story.js';

const system = {
  name: 'Test', desc: '', initiative: '1d20+@mst', quick: [],
  fields: [
    { id: 'st', key: 'st', name: 'Stärke', group: 'A', type: 'num', def: 10 },
    { id: 'mst', key: 'mst', name: 'Bonus', group: 'A', type: 'calc', formula: 'floor((@st-10)/2)' },
    { id: 'lp', key: 'lp', name: 'LP', group: 'A', type: 'bar', def: 10, max: 20 },
    { id: 'z1', key: 'z1', name: 'Z1', group: 'A', type: 'calc', formula: '@z2+1' },
    { id: 'z2', key: 'z2', name: 'Z2', group: 'A', type: 'calc', formula: '@z1+1' },
    { id: 'kl', key: 'kl', name: 'Klasse', group: 'A', type: 'select', def: '', options: ['Magie', 'Stahl'] },
    { id: 'ep', key: 'ep', name: 'EP', group: 'A', type: 'pips', def: 0, max: 5 },
    { id: 'hieb', key: 'hieb', name: 'Hieb', group: 'A', type: 'dice', roll: '1d20' },
  ],
  conditions: [{ id: 'verhext', name: 'Verhext', icon: '', color: '#000000', voice: 'hex' }],
};
const gm = { role: 'gm' }, p1 = { role: 'player', id: 'p1' }, p2 = { role: 'player', id: 'p2' };
const env = (...v) => { let i = 0; return { now: 1000, rng: () => (v.length ? v[i++ % v.length] : 0.5) }; };

function fixture() {
  const s = newCampaign({ name: 'T', system });
  const scene = newScene({
    id: 's1', w: 10, h: 6,
    rows: ['gggggggggg', 'gggg#ggggg', 'gggg#ggggg', 'ggggDggQgg', 'gggg#ggggg', 'gggg#ggggg'],
  });
  scene.tokens = {
    t1: newToken({ id: 't1', char: 'h1', x: 2.5, y: 3.5 }),
    t2: newToken({ id: 't2', char: 'h2', x: 2.5, y: 1.5 }),
    tm: newToken({ id: 'tm', char: 'ork', x: 8.5, y: 3.5 }),
  };
  s.scenes = { s1: scene, s2: newScene({ id: 's2', w: 5, h: 5 }) };
  s.scene = 's1';
  s.players = { p1: { id: 'p1', name: 'Ada', color: '#ff0000', secret: 'x', online: true, seen: 0 }, p2: { id: 'p2', name: 'Ben', color: '#00ff00', secret: 'y', online: true, seen: 0 } };
  s.chars = {
    h1: newChar({ id: 'h1', name: 'Heldin', owners: { p1: true }, values: { st: 14 } }),
    h2: newChar({ id: 'h2', name: 'Barde', owners: { p2: true } }),
    frei: newChar({ id: 'frei', name: 'Frei' }),
    ork: newChar({ id: 'ork', name: 'Ork', kind: 'monster', gm: 'schwach gegen Feuer' }),
    wirt: newChar({ id: 'wirt', name: 'Wirt', kind: 'npc', shared: true, ai: { on: true, persona: 'mürrisch', knows: '', goal: '', memory: '' } }),
  };
  return s;
}
const ok = (s, action, actor, e) => {
  const r = applyAction(s, action, actor, e || env());
  assert.equal(r.error, undefined, `${action.type}: ${r.error}`);
  return r;
};
const no = (s, action, actor, e) => {
  const r = applyAction(s, action, actor, e || env());
  assert.ok(r.error, `${action?.type} hätte scheitern müssen: ${JSON.stringify(action)}`);
  assert.equal(r.state, s);
  assert.deepEqual(r.events, []);
  return r;
};
const last = (s) => Object.values(s.log).sort((a, b) => b.n - a.n)[0];

test('Zustand: neue Kampagne und migrate', () => {
  const c = newCampaign({ name: 'Neu' });
  assert.equal(c.v, 1);
  assert.ok(c.scenes[c.scene]);
  assert.ok(c.system.fields.length);
  const s = fixture();
  s.story.nodes = { n1: newNode({ id: 'n1', choices: [{ id: 'c', text: 't', to: '', cond: [{ v: 'x', op: '>=', val: 2 }], check: { formula: '1d20', dc: 10, fail: '' }, fx: [{ t: 'var', v: 'x', op: '+', val: 1 }] }] }) };
  s.players.p1.online = s.players.p2.online = false;
  const played = ok(ok(s, { type: 'roll', formula: '2d6', dc: 5 }, p1).state, { type: 'chat', text: 'hallo', to: { p2: true } }, p1).state;
  const back = migrate(JSON.parse(JSON.stringify(played)));
  assert.deepEqual(back, played);
  for (const bad of [null, 5, 'x', [], {}, { v: 99, scenes: {} }, { hallo: 1 }]) assert.throws(() => migrate(bad), /Kampagne/, JSON.stringify(bad));
});

test('Zustand: migrate räumt fremde Importe auf', () => {
  const evil = JSON.parse(`{"v":1,"scenes":{"s":{"w":999,"h":2,"rows":["zz",5],"tokens":{"t":{"x":"abc","art":"url:javascript:alert(1)","color":"red;}","link":{"t":"böse"}}}},
    "__proto__":{"polluted":1}},"scene":"weg","chars":{"c":{"name":{"toString":1},"owners":{"a":"ja"},"art":"url:http://x"}},"log":{"l":{"text":{"a":1},"roll":{"groups":"x"}}}}`);
  const s = migrate(evil);
  const sc = s.scenes[s.scene];
  assert.equal(sc.w, 80);
  assert.equal(sc.rows.length, 2);
  assert.match(sc.rows[0], /^g{80}$/);
  assert.equal(sc.tokens.t.x, 0.5);
  assert.equal(sc.tokens.t.art, '');
  assert.equal(sc.tokens.t.link, null);
  assert.match(sc.tokens.t.color, /^#/);
  assert.equal(s.chars.c.art, '');
  assert.equal(typeof s.chars.c.name, 'string');
  assert.deepEqual(s.chars.c.owners, {});
  assert.deepEqual(s.log.l.roll.groups, []);
  assert.equal(Object.keys(s.scenes).length, 1);
  assert.equal({}.polluted, undefined);
});

test('Werte: resolver, fieldValue, canControl', () => {
  const s = fixture();
  const r = resolver(s, s.chars.h1);
  assert.equal(r('st'), 14);
  assert.equal(r('mst'), 2);
  assert.equal(r('lp'), 10);
  assert.equal(r('lp.max'), 20);
  assert.equal(r('ep.max'), 5);
  assert.equal(r('gibtsnicht'), 0);
  assert.ok(Number.isFinite(r('z1')), 'Zirkelbezug endet');
  assert.deepEqual(fieldValue(s, 'h1', 'lp'), { cur: 10, max: 20 });
  assert.equal(fieldValue(s, 'h1', 'mst'), 2);
  assert.equal(canControl(s, p1, 'h1'), true);
  assert.equal(canControl(s, p1, 'h2'), false);
  assert.equal(canControl(s, p1, 'constructor'), false);
  assert.equal(canControl(s, gm, 'h2'), true);
});

test('Chat: Flüstern, Grenzen, fremde Figur', () => {
  const s = fixture();
  let r = ok(s, { type: 'chat', text: '  Hallo  ', to: { gm: true }, hidden: true }, p1);
  assert.deepEqual([last(r.state).text, last(r.state).to, last(r.state).from, last(r.state).hidden], ['Hallo', { gm: true }, 'p1', false]);
  r = ok(s, { type: 'chat', text: 'x'.repeat(9000), as: 'h1', from: 'gm', name: 'Spielleitung' }, p1);
  assert.equal(last(r.state).text.length, 4000);
  assert.equal(last(r.state).name, 'Heldin');
  assert.equal(last(r.state).from, 'p1');
  for (const bad of [{ text: '' }, { text: 5 }, { text: { toString: 1 } }, { text: 'a', as: 'h2' }, { text: 'a', as: { x: 1 } },
    { text: 'a', to: {} }, { text: 'a', to: ['p2'] }, { text: 'a', to: { niemand: true } }]) no(s, { type: 'chat', ...bad }, p1);
});

test('Log: höchstens LOG_MAX Einträge', () => {
  let s = fixture();
  for (let i = 0; i < LOG_MAX; i++) s.log[`a${i}`] = { id: `a${i}`, n: i + 1, type: 'chat', from: 'gm', text: '' };
  s = ok(s, { type: 'chat', text: 'neu' }, gm).state;
  assert.equal(Object.keys(s.log).length, LOG_MAX);
  assert.equal(s.log.a0, undefined);
  assert.equal(last(s).n, LOG_MAX + 1);
});

test('Würfeln: Werte, Schwierigkeit, verdeckt', () => {
  const s = fixture();
  let r = ok(s, { type: 'roll', formula: '1d20+@mst', char: 'h1', dc: 13, label: 'Kraftakt' }, p1, env(0.5));
  assert.equal(r.result.total, 13);
  assert.equal(r.result.ok, true);
  assert.equal(last(r.state).roll.label, 'Kraftakt');
  assert.deepEqual(r.events.map((e) => e.to), ['all']);
  r = ok(s, { type: 'roll', formula: '3d6>=6', dc: 99 }, p1, env(0.99, 0, 0));
  assert.equal(r.result.ok, true, 'bei Erfolgszählung zählt success>0');
  r = ok(s, { type: 'roll', formula: '1d6', hidden: true }, p1);
  assert.equal(last(r.state).hidden, true);
  assert.deepEqual(r.events.map((e) => e.to).sort(), ['gm', 'p1']);
  s.settings.gmRollsHidden = true;
  assert.equal(last(ok(s, { type: 'roll', formula: '1d6' }, gm).state).hidden, true);
  for (const bad of [{ formula: '999d6' }, { formula: 'quatsch' }, { formula: 'min()' }, { formula: '1'.repeat(400) }, { formula: 7 },
    { formula: '1d6', char: 'h2' }, { formula: '1d6', dc: 'viel' }, { formula: '1d6', label: {} }]) no(s, { type: 'roll', ...bad }, p1);
});

test('Figuren bewegen: Rechte, Mauern, Sperren', () => {
  const s = fixture();
  const move = (id, x, y, scene = 's1') => ({ type: 'token.move', scene, id, x, y });
  assert.equal(ok(s, move('t1', 1.5, 3.5), p1).state.scenes.s1.tokens.t1.x, 1.5);
  no(s, move('t2', 1.5, 1.5), p1);
  no(s, move('tm', 7.5, 3.5), p1);
  assert.match(no(s, move('t1', 6.5, 3.5), p1).error, /nicht durch/);
  no(s, move('t1', -4, 3.5), p1);
  no(s, move('t1', '3', 3.5), p1);
  no(s, move('t1', NaN, 3.5), p1);
  no(s, move('__proto__', 1, 1), p1);
  no(s, move('t1', 1.5, 1.5, 's2'), p1);
  assert.equal(ok(s, move('t1', 6.5, 3.5), gm).state.scenes.s1.tokens.t1.x, 6.5);
  s.scenes.s1.tokens.t1.locked = true;
  no(s, move('t1', 1.5, 3.5), p1);
});

test('Figuren anlegen: Spieler bestimmen weder Besitzer noch GM-Felder', () => {
  const s = fixture();
  const r = ok(s, { type: 'char.create', char: { name: 'Neu', kind: 'monster', owners: { p2: true }, gm: 'x', ai: { on: true }, shared: true, values: { st: 12, mst: 99, nix: 1 } } }, p1);
  const c = r.state.chars[r.result];
  assert.deepEqual([c.kind, c.owners, c.gm, c.ai, c.shared, c.values], ['pc', { p1: true }, '', null, false, { st: 12 }]);
  for (const id of ['h2', 'ork', '__proto__', 'toString', 'a b', 5]) no(s, { type: 'char.create', char: { id } }, p1);
  no(s, { type: 'char.create', char: { art: 'url:http://boese' } }, p1);
  no(s, { type: 'char.create', char: 'x' }, p1);
  s.settings.createChars = false;
  no(s, { type: 'char.create', char: {} }, p1);
  ok(s, { type: 'char.create', char: {} }, gm);
});

test('Figuren ändern: nur eigene, nur erlaubte Pfade und Werte', () => {
  let s = fixture();
  const set = (path, value, id = 'h1') => ({ type: 'char.set', id, path, value });
  s = ok(s, set(['name'], 'Ada die Kühne'), p1).state;
  s = ok(s, set(['values', 'st'], '16'), p1).state;
  s = ok(s, set(['values', 'lp', 'cur'], 7), p1).state;
  s = ok(s, set(['values', 'kl'], 'Magie'), p1).state;
  s = ok(s, set(['values', 'ep'], 99), p1).state;
  s = ok(s, set(['art'], 'url:https://example.org/a.png'), p1).state;
  s = ok(s, set(['items', 'i1'], { name: 'Seil', qty: 2, id: 'anders', geheim: 1 }), p1).state;
  s = ok(s, set(['items', 'i1', 'qty'], 3), p1).state;
  assert.deepEqual(s.chars.h1.values, { st: 16, lp: { cur: 7, max: 20 }, kl: 'Magie', ep: 5 });
  assert.equal(s.chars.h1.items.i1.qty, 3);
  assert.equal(s.chars.h1.items.i1.id, 'i1');
  assert.equal(s.chars.h1.items.i1.geheim, undefined);
  assert.equal(ok(s, set(['values', 'st'], null), p1).state.chars.h1.values.st, undefined);

  for (const [path, value] of [
    [['owners'], { p2: true }], [['owners', 'p2'], true], [['gm'], 'x'], [['ai'], { on: true }], [['kind'], 'npc'], [['shared'], true], [['id'], 'h2'],
    [['__proto__', 'x'], 1], [['values', '__proto__'], 1], [['values', 'constructor'], 1], [['values', 'mst'], 9], [['values', 'hieb'], '1d6'],
    [['values', 'nix'], 1], [['values', 'st'], 'viel'], [['values', 'kl'], 'Bogen'], [['values', 'lp'], 5], [['values', 'st', 'x'], 1],
    [['name'], ''], [['name'], 5], [['name', 'x'], 'a'], [['color'], 'url(x)'], [['art'], 'url:javascript:alert(1)'], [['art'], 'url:data:x'],
    [['items', '__proto__'], {}], [['items', 'i1', 'id'], 'x'], [['items', 'fehlt', 'qty'], 1], [['items', 'i1', 'cat'], 'x'], [['items', 'i1'], 'x'],
    'name', [['name']], [1, 2], [],
  ].map((x) => (Array.isArray(x) && x.length === 2 ? x : [x, 1]))) no(s, set(path, value), p1);
  no(s, set(['name'], 'Gekapert', 'h2'), p1);
  no(s, set(['name'], 'Gekapert', 'constructor'), p1);
  assert.equal({}.x, undefined);

  no(s, { type: 'char.del', id: 'h1', path: ['values', 'st'] }, p1);
  no(s, { type: 'char.del', id: 'h1', path: ['items'] }, p1);
  no(s, { type: 'char.del', id: 'h2', path: ['items', 'i1'] }, p1);
  assert.deepEqual(ok(s, { type: 'char.del', id: 'h1', path: ['items', 'i1'] }, p1).state.chars.h1.items, {});
});

test('Figuren übernehmen, abgeben, aufstellen', () => {
  let s = fixture();
  no(s, { type: 'char.claim', id: 'h2' }, p1);
  no(s, { type: 'char.claim', id: 'ork' }, p1);
  s = ok(s, { type: 'char.claim', id: 'frei' }, p1).state;
  assert.deepEqual(s.chars.frei.owners, { p1: true });
  no(s, { type: 'token.place', char: 'h1' }, p1);
  no(s, { type: 'token.place', char: 'h2' }, p1);
  const r = ok(s, { type: 'token.place', char: 'frei', x: 9, y: 0 }, p1);
  const t = r.state.scenes.s1.tokens[r.result];
  assert.ok(t.x < 8, 'Spieler wählen den Ort nicht selbst, er liegt bei den Helden');
  assert.ok(!Object.values(s.scenes.s1.tokens).some((o) => Math.floor(o.x) === Math.floor(t.x) && Math.floor(o.y) === Math.floor(t.y)));
  no(s, { type: 'char.release', id: 'h2' }, p1);
  assert.deepEqual(ok(s, { type: 'char.release', id: 'frei' }, p1).state.chars.frei.owners, {});
});

test('Türen: Abstand, verschlossen, abgeschaltet', () => {
  let s = fixture();
  const door = (x, y) => ({ type: 'door', scene: 's1', x, y });
  no(s, door(4, 3), p1); // 2 Zellen entfernt
  s = ok(s, { type: 'token.move', scene: 's1', id: 't1', x: 3.5, y: 3.5 }, p1).state;
  const open = ok(s, door(4, 3), p1).state;
  assert.equal(open.scenes.s1.rows[3][4], 'O');
  assert.equal(ok(open, door(4, 3), p1).state.scenes.s1.rows[3][4], 'D');
  no(s, door(4, 2), p1);
  no(s, door(4, 3), p2);
  no(s, { type: 'door', scene: 's2', x: 1, y: 1 }, p1);
  s.scenes.s1.tokens.t1.x = 6.5;
  assert.match(no(s, door(7, 3), p1).error, /verschlossen/);
  assert.equal(ok(s, door(7, 3), gm).state.scenes.s1.rows[3][7], 'O');
  s.settings.doors = false;
  no(s, door(7, 3), p1);
});

test('Zeichnen: eigene löschen, fremde nicht, keine Überschreibung', () => {
  let s = fixture();
  const add = (draw, scene = 's1') => ({ type: 'draw.add', scene, draw: { kind: 'free', pts: [1, 1, 2, 2], color: '#ffffff', width: 2, ...draw } });
  s = ok(s, add({ id: 'gmd' }), gm).state;
  const r = ok(s, add({ by: 'gm' }), p1);
  assert.equal(r.state.scenes.s1.draws[r.result].by, 'p1');
  for (const bad of [{ id: 'gmd' }, { id: '__proto__' }, { kind: 'x' }, { pts: [1] }, { pts: [1, 'a'] }, { pts: Array(5000).fill(1) },
    { color: 'red' }, { kind: 'text', text: '' }, { fill: 'url(x)' }]) no(s, add(bad), p1);
  no(s, add({}, 's2'), p1);
  no(r.state, { type: 'draw.del', scene: 's1', id: 'gmd' }, p1);
  no(r.state, { type: 'draw.del', scene: 's1', id: r.result }, p2);
  ok(r.state, { type: 'draw.del', scene: 's1', id: r.result }, p1);
  s.settings.draw = false;
  no(s, add({}), p1);
});

test('Spieler dürfen keine GM-Aktionen', () => {
  const s = fixture();
  for (const type of ['set', 'del', 'merge', 'batch', 'scene.activate', 'story.goto', 'story.choose', 'story.show', 'combat.start', 'combat.next',
    'combat.prev', 'combat.end', 'combat.add', 'combat.del', 'combat.set', 'sfx', 'focus', 'player.kick', 'table.roll', 'terrain.paint', 'fog.paint',
    'fog.all', 'tokens.move', 'tokens.del', 'handout.show', 'log.clear', 'npc.reply', 'npc.memory', 'voice.fx']) {
    assert.match(no(s, { type, path: ['chars'], value: {}, id: 's1', scene: 's1', actions: [] }, p1).error, /Spielleitung/, type);
  }
  no(s, { type: 'toString' }, p1);
  no(s, null, p1);
  no(s, { type: 'chat', text: 'x' }, { role: 'player', id: 'fremd' });
  no(s, { type: 'chat', text: 'x' }, { role: 'player', id: '__proto__' });
  no(s, { type: 'set', path: ['name'], value: 'x' }, { role: 'admin' });
});

test('Unsinn wirft nie und ändert nichts', () => {
  const s = fixture();
  const junk = [undefined, null, 0, -1, 1e308, '', 'h1', '__proto__', 'constructor', [], [1], {}, { a: 1 }, { toString: 1, valueOf: 1 }, true];
  const types = ['chat', 'roll', 'token.move', 'char.create', 'char.set', 'char.del', 'char.claim', 'char.release', 'token.place', 'ping', 'door',
    'draw.add', 'draw.del', 'vote', 'init.roll', 'turn.end', 'player.set', 'npc.say', 'voice.set', 'voice.leave'];
  const keys = ['text', 'to', 'as', 'formula', 'label', 'char', 'dc', 'scene', 'id', 'x', 'y', 'path', 'value', 'draw', 'choice', 'name', 'color', 'peer'];
  let i = 0;
  for (const type of types) {
    for (let k = 0; k < 120; k++) {
      const a = { type };
      for (const key of keys) a[key] = junk[(i += 7 + (k % 5)) % junk.length];
      const r = applyAction(s, a, p1, env());
      if (r.error) assert.equal(r.state, s);
      assert.notEqual(r.error, 'Diese Aktion hat nicht geklappt.', JSON.stringify(a));
      assert.deepEqual(r.state.chars.h2, s.chars.h2);
      assert.deepEqual(r.state.chars.ork, s.chars.ork);
    }
  }
});

test('GM: set, merge, batch ganz oder gar nicht', () => {
  const s = fixture();
  assert.equal(ok(s, { type: 'set', path: ['chars', 'ork', 'name'], value: 'Grok' }, gm).state.chars.ork.name, 'Grok');
  assert.equal(ok(s, { type: 'merge', path: ['settings'], value: { draw: false } }, gm).state.settings.draw, false);
  assert.equal(ok(s, { type: 'del', path: ['chars', 'ork'] }, gm).state.chars.ork, undefined);
  no(s, { type: 'set', path: ['__proto__', 'x'], value: 1 }, gm);
  no(s, { type: 'set', path: ['name', 'x'], value: 1 }, gm);
  no(s, { type: 'batch', actions: [{ type: 'del', path: ['chars', 'ork'] }, { type: 'combat.next' }] }, gm);
  const r = ok(s, { type: 'batch', actions: [{ type: 'sfx', id: 'door' }, { type: 'focus', x: 1, y: 2 }] }, gm);
  assert.deepEqual(r.events.map((e) => e.t), ['sfx', 'focus']);
  assert.equal(ok(s, { type: 'del', path: ['scenes', 's1'] }, gm).state.scene, 's2');
});

test('Story: Bedingungen, Effekte, Abstimmung, Probe', () => {
  assert.equal(testCond({ gold: 5 }, [{ v: 'gold', op: '>=', val: '5' }, { v: 'x', op: '=', val: '' }]), true);
  assert.equal(testCond({}, [{ v: 'gold', op: '>', val: 0 }]), false);
  assert.equal(testCond({ name: 'b' }, [{ v: 'name', op: '!=', val: 'a' }]), true);
  assert.equal(fillVars('{gold} Gold, {nix} {constructor}', { gold: 3 }), '3 Gold, {nix} {constructor}');

  let s = fixture();
  s.handouts = { h: { id: 'h', title: 'Brief', text: '', art: '', to: 'none', n: 1 } };
  s.story.nodes = {
    a: newNode({ id: 'a', title: 'Tor', text: 'Du hast {gold} Gold.', scene: 's2', amb: 'cave', fx: [{ t: 'var', v: 'gold', op: '=', val: 5 }, { t: 'handout', id: 'h' }, { t: 'sfx', id: 'door' }],
      choices: [
        { id: 'w', text: 'Weiter', to: 'b', cond: [{ v: 'gold', op: '>=', val: 5 }], check: null, fx: [{ t: 'var', v: 'gold', op: '+', val: -2 }] },
        { id: 'reich', text: 'Kaufen', to: 'b', cond: [{ v: 'gold', op: '>', val: 99 }], check: null, fx: [] },
        { id: 'p', text: 'Klettern', to: 'b', cond: [], check: { formula: '1d20', dc: 11, fail: 'c' }, fx: [{ t: 'item', name: 'Seil', art: '' }] },
      ] }),
    b: newNode({ id: 'b', title: 'Hof' }),
    c: newNode({ id: 'c', title: 'Sturz' }),
  };
  no(s, { type: 'vote', choice: 'w' }, p1);
  s = ok(s, { type: 'story.show', on: true }, gm).state;
  const r = ok(s, { type: 'story.goto', id: 'a' }, gm);
  s = r.state;
  assert.equal(s.scene, 's2');
  assert.deepEqual(s.audio.amb, { cave: 0.6 });
  assert.equal(s.story.nodes.a.seen, true);
  assert.deepEqual(s.story.trail, ['a']);
  assert.equal(s.handouts.h.to, 'all');
  assert.deepEqual(r.events.map((e) => e.t), ['handout', 'sfx']);
  assert.equal(last(s).type, 'story');
  assert.equal(last(s).text, 'Du hast 5 Gold.');
  s = ok(s, { type: 'vote', choice: 'w' }, p1).state;
  no(s, { type: 'vote', choice: 'reich' }, p1);
  no(s, { type: 'vote', choice: 'nix' }, p1);
  assert.deepEqual(s.story.votes, { p1: 'w' });

  const gone = ok(s, { type: 'story.choose', choice: 'w' }, gm).state;
  assert.deepEqual([gone.story.current, gone.story.vars.gold, gone.story.votes], ['b', 3, {}]);
  const fail = ok(s, { type: 'story.choose', choice: 'p' }, gm, env(0.1));
  assert.deepEqual([fail.result, fail.state.story.current], ['fail', 'c']);
  assert.deepEqual(fail.state.chars.h1.items, {});
  assert.ok(Object.values(fail.state.log).some((e) => e.roll?.ok === false));
  const win = ok(s, { type: 'story.choose', choice: 'p', outcome: 'ok' }, gm);
  assert.equal(win.state.story.current, 'b');
  assert.equal(Object.values(win.state.chars.h1.items)[0].name, 'Seil');
  assert.equal(Object.values(win.state.chars.h2.items)[0].name, 'Seil');

  const quiet = ok(fixture(), { type: 'batch', actions: [{ type: 'set', path: ['story', 'nodes'], value: { z: newNode({ id: 'z' }) } }, { type: 'story.goto', id: 'z' }] }, gm);
  assert.deepEqual(quiet.state.log, {}, 'verdeckte Story-Karte schreibt nichts ins Log');
  assert.equal(applyFx(s, [null, { t: 'var', v: '__proto__', op: '=', val: 1 }, { t: 'unbekannt' }], {}).state, s);
});

test('Kampf: Reihenfolge, Initiative, Zugende', () => {
  let s = fixture();
  s = ok(s, { type: 'combat.add', tokens: ['t1', 't2', 'tm', 'tm'] }, gm, env(0.5)).state;
  const entry = (cid) => Object.values(s.combat.list).find((e) => e.char === cid);
  assert.equal(Object.keys(s.combat.list).length, 3);
  assert.equal(entry('h1').init, null);
  assert.equal(entry('ork').init, 11);
  no(s, { type: 'init.roll', char: 'h1' }, p1);
  s = ok(s, { type: 'combat.start' }, gm).state;
  assert.equal(s.combat.turn, entry('ork').id);
  s = ok(s, { type: 'init.roll', char: 'h1' }, p1, env(0.9)).state;
  assert.equal(entry('h1').init, 21);
  no(s, { type: 'init.roll', char: 'h1' }, p1, env(0.99));
  no(s, { type: 'init.roll', char: 'h2' }, p1);
  s = ok(s, { type: 'init.roll', char: 'h2' }, p2, env(0.1)).state;
  no(s, { type: 'turn.end' }, p1);
  s = ok(s, { type: 'combat.next' }, gm).state;   // ork(11) → h2(3)
  assert.equal(s.combat.turn, entry('h2').id);
  s = ok(s, { type: 'turn.end' }, p2).state;      // neue Runde
  assert.deepEqual([s.combat.turn, s.combat.round], [entry('h1').id, 2]);
  assert.equal(ok(s, { type: 'combat.prev' }, gm).state.combat.round, 1);
  const del = ok(s, { type: 'combat.del', id: entry('h1').id }, gm).state;
  assert.equal(del.combat.turn, entry('ork').id);
  assert.equal(ok(s, { type: 'combat.set', id: entry('h2').id, init: 50 }, gm).state.combat.list[entry('h2').id].init, 50);
  assert.deepEqual(ok(s, { type: 'combat.end' }, gm).state.combat, { on: false, round: 0, turn: '', list: {} });
});

test('KI-Figuren und Sprach-Chat', () => {
  let s = fixture();
  const r = ok(s, { type: 'npc.say', char: 'wirt', text: 'Ein Bier!', private: true }, p1);
  assert.deepEqual([last(r.state).toNpc, last(r.state).to], ['wirt', { p1: true }]);
  assert.deepEqual(r.events, [{ to: 'gm', t: 'npc', char: 'wirt', from: 'p1', n: last(r.state).n }]);
  no(s, { type: 'npc.say', char: 'ork', text: 'hi' }, p1);
  no(s, { type: 'npc.say', char: 'h2', text: 'hi' }, p1);
  s.settings.npcChat = false;
  no(s, { type: 'npc.say', char: 'wirt', text: 'hi' }, p1);
  const reply = ok(s, { type: 'npc.reply', char: 'wirt', text: 'Kommt sofort.', to: { p1: true } }, gm).state;
  assert.deepEqual([last(reply).as, last(reply).name, last(reply).from], ['wirt', 'Wirt', 'gm']);
  const merkt = ok(s, { type: 'npc.memory', char: 'wirt', memory: 'Die Fremden zahlen bar.' }, gm).state;
  assert.deepEqual([merkt.chars.wirt.ai.memory, merkt.chars.wirt.ai.persona], ['Die Fremden zahlen bar.', 'mürrisch']);
  no(s, { type: 'npc.memory', char: 'wirt', memory: 7 }, gm);
  no(s, { type: 'npc.memory', char: 'ork', memory: 'x' }, gm);

  s = ok(s, { type: 'voice.set', peer: 'abc-1', muted: false, id: 'p2' }, p1).state;
  s = ok(s, { type: 'voice.set', peer: 'gm-peer', muted: true }, gm).state;
  assert.deepEqual(Object.keys(s.vc).sort(), ['gm', 'p1']);
  assert.deepEqual(Object.keys(ok(s, { type: 'voice.leave' }, p1).state.vc), ['gm']);
  no(s, { type: 'voice.set', peer: '<x>' }, p1);
  assert.equal(voiceEffectFor(s, 'p1'), '');
  s.scenes.s1.tokens.t1.conds = { verhext: true };
  assert.equal(voiceEffectFor(s, 'p1'), 'hex');
  s = ok(s, { type: 'voice.fx', id: 'p1', effect: 'robot' }, gm).state;
  assert.equal(voiceEffectFor(s, 'p1'), 'robot');
  assert.equal(voiceEffectFor(ok(s, { type: 'voice.fx', id: 'p1', effect: '' }, gm).state, 'p1'), 'hex');
});

test('Spielerprofil, Kick, Tabellen, Handouts, Log leeren', () => {
  let s = fixture();
  assert.equal(ok(s, { type: 'player.set', name: '  Neu\n Name ', color: '#123456', id: 'p2' }, p1).state.players.p1.name, 'Neu Name');
  no(s, { type: 'player.set', color: 'blau' }, p1);
  const kicked = ok(s, { type: 'player.kick', id: 'p1' }, gm).state;
  assert.equal(kicked.players.p1, undefined);
  assert.deepEqual(kicked.chars.h1.owners, {});
  s.tables = { tb: { id: 'tb', name: 'Beute', group: '', entries: 'Gold' } };
  assert.equal(ok(s, { type: 'table.roll', id: 'tb', hidden: true }, gm).result, 'Gold');
  s.handouts = { h: { id: 'h', title: 'B', text: '', art: '', to: 'none', n: 1 } };
  const h = ok(s, { type: 'handout.show', id: 'h', to: { p2: true } }, gm);
  assert.deepEqual(h.events, [{ to: 'p2', t: 'handout', id: 'h' }]);
  const cleared = ok(ok(s, { type: 'chat', text: 'a' }, gm).state, { type: 'log.clear' }, gm).state;
  assert.deepEqual(cleared.log, {});
  assert.equal(ok(s, { type: 'ping', x: 1, y: 2 }, p1).events[0].name, 'Ada');
});

test('Nebel (auto): Bewegung, Tür, Szenenwechsel, Gelände decken auf', () => {
  let s = fixture();
  s.scenes.s1.fog.mode = 'auto';
  s.scenes.s1.rows[0] = 'gggg#ggggg'; // Mauer ganz durch
  const lit = (st, x, y, sid = 's1') => st.scenes[sid].fog.rows[y][x] === '1';
  s = ok(s, { type: 'token.move', scene: 's1', id: 't1', x: 3.5, y: 3.5 }, p1).state;
  assert.ok(lit(s, 3, 3) && !lit(s, 6, 3));
  const open = ok(s, { type: 'door', scene: 's1', x: 4, y: 3 }, p1).state;
  assert.ok(lit(open, 6, 3), 'offene Tür');
  const broken = ok(s, { type: 'terrain.paint', scene: 's1', ch: 'g', cells: [4, 3, 99, 99, -1, 0] }, gm).state;
  assert.ok(lit(broken, 6, 3), 'Loch in der Mauer');
  const covered = ok(broken, { type: 'fog.all', scene: 's1', on: false }, gm).state;
  assert.ok(!lit(covered, 3, 3), 'Verdecken der GM bleibt');
  const painted = ok(covered, { type: 'fog.paint', scene: 's1', on: true, cells: [9, 5] }, gm).state;
  assert.ok(lit(painted, 9, 5));
  s.scenes.s2.fog.mode = 'auto';
  s.scenes.s2.tokens = { u: newToken({ id: 'u', char: 'h1', x: 0.5, y: 0.5 }) };
  assert.ok(!lit(s, 0, 0, 's2'));
  assert.ok(lit(ok(s, { type: 'scene.activate', id: 's2' }, gm).state, 0, 0, 's2'));
  assert.equal(ok(s, { type: 'tokens.move', scene: 's1', moves: { t1: [1.5, 1.5], weg: [1, 1] } }, gm).state.scenes.s1.tokens.t1.x, 1.5);
  assert.equal(ok(s, { type: 'tokens.del', scene: 's1', ids: ['tm'] }, gm).state.scenes.s1.tokens.tm, undefined);
});

test('Bewegungssperre gilt für Spieler, nicht für die Spielleitung', async () => {
  const { newCampaign, newToken, newChar } = await import('../../js/core/state.js');
  const base = newCampaign({ name: 'Sperre' });
  const ch = newChar({ kind: 'pc', owners: { p1: true } });
  const tk = newToken({ char: ch.id, x: 1.5, y: 1.5 });
  const s = { ...base, players: { p1: { id: 'p1', name: 'A' } }, chars: { [ch.id]: ch }, settings: { ...base.settings, locked: true },
    scenes: { ...base.scenes, [base.scene]: { ...base.scenes[base.scene], tokens: { [tk.id]: tk } } } };
  const move = { type: 'token.move', scene: base.scene, id: tk.id, x: 2.5, y: 1.5 };
  assert.match(applyAction(s, move, { role: 'player', id: 'p1' }).error, /gesperrt/);
  assert.equal(applyAction(s, move, { role: 'gm' }).error, undefined);
});

test('Soundboard: nur die GM, Ereignisse, set/del', () => {
  let s = fixture();
  assert.deepEqual(s.board, {});
  const key = { id: 'b1', name: 'Donner', icon: 'tx:⚡', sfx: 'donner', asset: '', vol: 0.5, n: 1 };
  s = ok(s, { type: 'set', path: ['board', 'b1'], value: key }, gm).state;
  s = ok(s, { type: 'set', path: ['board', 'b2'], value: { ...key, id: 'b2', sfx: '', asset: 'shaabc' } }, gm).state;
  s = ok(s, { type: 'set', path: ['board', 'leer'], value: { ...key, id: 'leer', sfx: '' } }, gm).state;
  assert.deepEqual(ok(s, { type: 'board.play', id: 'b1' }, gm).events, [{ to: 'all', t: 'sfx', id: 'donner' }]);
  assert.deepEqual(ok(s, { type: 'board.play', id: 'b2' }, gm).events, [{ to: 'all', t: 'sound', asset: 'shaabc', vol: 0.5 }]);
  assert.deepEqual(ok(s, { type: 'board.stop' }, gm).events, [{ to: 'all', t: 'soundstop' }]);
  for (const id of ['leer', 'weg', 'toString']) no(s, { type: 'board.play', id }, gm);
  no(s, { type: 'board.play', id: 'b1' }, p1);
  no(s, { type: 'board.stop' }, p1);
  no(s, { type: 'del', path: ['board', 'b1'] }, p1);
  assert.equal(ok(s, { type: 'del', path: ['board', 'b1'] }, gm).state.board.b1, undefined);
});

test('Zustand: migrate prüft Soundboard und Stimmen der Figuren', () => {
  assert.deepEqual([newChar({ ai: { on: true } }).ai.voice, newChar({ ai: { on: true } }).ai.voiceFx, newChar().ai], ['', '', null]);
  const s = fixture();
  s.chars.wirt.ai = { ...s.chars.wirt.ai, voice: 'thorsten', voiceFx: 'hex' };
  s.chars.ork.ai = { on: true, voice: { x: 1 }, voiceFx: '<b>' };
  s.board = { a: { name: 'N', icon: 'url:javascript:alert(1)', sfx: 'a b', asset: '../x', vol: 9, n: 'x', extra: 1 }, b: 'kaputt' };
  const back = migrate(JSON.parse(JSON.stringify(s)));
  assert.deepEqual(back.board, { a: { id: 'a', name: 'N', icon: '', sfx: '', asset: '', vol: 1, n: 0 } });
  assert.deepEqual([back.chars.wirt.ai.voice, back.chars.wirt.ai.voiceFx], ['thorsten', 'hex']);
  assert.deepEqual([back.chars.ork.ai.voice, back.chars.ork.ai.voiceFx], ['', '']);
});
