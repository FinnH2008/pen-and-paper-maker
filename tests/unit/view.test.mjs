import test from 'node:test';
import assert from 'node:assert/strict';
import { viewFor } from '../../js/core/view.js';
import { applyAction } from '../../js/core/actions.js';
import { diff, applyPatch } from '../../js/core/patch.js';
import { newCampaign, newScene, newChar, newToken, newNode } from '../../js/core/state.js';

const gm = { role: 'gm' }, p1 = { role: 'player', id: 'p1' };
const act = (s, a, actor = gm) => {
  const r = applyAction(s, a, actor, { now: 5, rng: () => 0.5 });
  assert.equal(r.error, undefined, r.error);
  return r.state;
};

// Jedes Geheimnis trägt die Markierung GEHEIM – sie darf in keiner Sicht auftauchen.
function fixture() {
  const s = newCampaign({
    name: 'T',
    system: { name: 'S', desc: '', initiative: '1d20', quick: [], conditions: [{ id: 'verhext', name: 'Verhext', voice: 'hex' }],
      fields: [{ id: 'lp', key: 'lp', name: 'LP', type: 'bar', def: 10, max: 10 }, { id: 'n', key: 'n', name: 'N', type: 'long', def: '' }] },
  });
  s.settings.aiKey = 'GEHEIM-settings';
  s.gmStuff = 'GEHEIM-top';
  s.players = {
    p1: { id: 'p1', name: 'Ada', color: '#ff0000', secret: 'GEHEIM-p1', online: true, seen: 1 },
    p2: { id: 'p2', name: 'Ben', color: '#00ff00', secret: 'GEHEIM-p2', online: true, seen: 1 },
  };
  const scene = newScene({ id: 's1', w: 8, h: 3, rows: ['gggg#ggg', 'gQgg#ggg', 'gggg#ggg'], fog: { mode: 'manual', rows: Array(3).fill('11110000') } });
  scene.gmNote = 'GEHEIM-scene';
  scene.tokens = {
    mine: newToken({ id: 'mine', char: 'h1', name: 'Heldin', x: 0.5, y: 0.5, link: { t: 'node', id: 'GEHEIM-link' } }),
    mineFog: newToken({ id: 'mineFog', char: 'h1', name: 'Vertraute', x: 6.5, y: 0.5 }),
    other: newToken({ id: 'other', char: 'h2', name: 'Barde', x: 1.5, y: 0.5 }),
    ork: newToken({ id: 'ork', char: 'ork', name: 'Ork', x: 2.5, y: 2.5 }),
    hidden: newToken({ id: 'hidden', name: 'GEHEIM-hidden', info: 'GEHEIM-info', hidden: true, x: 3.5, y: 0.5 }),
    fogged: newToken({ id: 'fogged', char: 'boss', name: 'GEHEIM-fogged', x: 6.5, y: 2.5 }),
  };
  scene.draws = {
    a: { id: 'a', by: 'gm', kind: 'text', pts: [6, 1], color: '#ffffff', width: 1, text: 'GEHEIM-draw', fill: '' },
    b: { id: 'b', by: 'gm', kind: 'line', pts: [1, 1, 6, 1], color: '#ffffff', width: 1, text: '', fill: '' },
    c: { id: 'c', by: 'gm', kind: 'rect', pts: [5, 0, 8, 3], color: '#ffffff', width: 1, text: 'GEHEIM-rect', fill: '' },
  };
  s.scenes = { s1: scene, s2: newScene({ id: 's2', name: 'GEHEIM-szene2' }) };
  s.scene = 's1';
  s.chars = {
    h1: newChar({ id: 'h1', name: 'Heldin', owners: { p1: true }, gm: 'GEHEIM-gm', values: { n: 'eigene Notiz' } }),
    h2: newChar({ id: 'h2', name: 'Barde', owners: { p2: true }, gm: 'GEHEIM-gm2', values: { n: 'GEHEIM-notiz', lp: { cur: 3, max: 10 } },
      items: { i: { id: 'i', name: 'GEHEIM-item' } } }),
    ork: newChar({ id: 'ork', kind: 'monster', name: 'GEHEIM-orkchar', desc: 'GEHEIM-desc', ai: { on: true, persona: 'GEHEIM-persona' } }),
    boss: newChar({ id: 'boss', kind: 'monster', name: 'GEHEIM-boss' }),
    wirt: newChar({ id: 'wirt', kind: 'npc', shared: true, name: 'Wirt', folder: 'GEHEIM-ordner', gm: 'GEHEIM-wirt', values: { lp: { cur: 1, max: 1 } },
      ai: { on: true, persona: 'GEHEIM-persona', knows: 'GEHEIM-knows', goal: 'GEHEIM-goal', memory: 'GEHEIM-memory' } }),
  };
  s.story = {
    nodes: {
      a: newNode({ id: 'a', title: 'Tor', text: 'Du hast {gold} Gold.', gm: 'GEHEIM-nodegm', fx: [{ t: 'log', text: 'GEHEIM-fx' }], choices: [
        { id: 'x', text: 'Weiter', to: 'GEHEIM-ziel', cond: [], check: { formula: 'GEHEIM-formel', dc: 1, fail: 'GEHEIM-fail' }, fx: [{ t: 'log', text: 'GEHEIM-fx' }] },
        { id: 'y', text: 'GEHEIM-wahl', to: '', cond: [{ v: 'gold', op: '>', val: 100 }], check: null, fx: [] },
      ] }),
      b: newNode({ id: 'b', title: 'GEHEIM-knoten', text: 'GEHEIM-text' }),
    },
    start: 'a', current: 'a', shown: true, vars: { gold: 3, verrat: 'GEHEIM-var' }, trail: ['GEHEIM-trail'], votes: { p2: 'x' },
  };
  s.handouts = {
    h1: { id: 'h1', title: 'Alle', text: 'offen', art: '', to: 'all', n: 1 },
    h2: { id: 'h2', title: 'GEHEIM-h', text: '', art: '', to: 'none', n: 2 },
    h3: { id: 'h3', title: 'GEHEIM-nurp2', text: '', art: '', to: { p2: true }, n: 3 },
    h4: { id: 'h4', title: 'Für dich', text: '', art: '', to: { p1: true, p2: true }, n: 4 },
  };
  s.notes = { n: { id: 'n', title: 'GEHEIM-note', text: '', n: 1 } };
  s.tables = { t: { id: 't', name: 'GEHEIM-tabelle', entries: '' } };
  s.journal = { j1: { id: 'j1', n: 1, title: 'GEHEIM-journal', text: '', shared: false }, j2: { id: 'j2', n: 2, title: 'Bisher', text: '', shared: true } };
  const e = (id, over) => ({ id, n: +id.slice(1), at: 1, type: 'chat', from: 'gm', name: '', color: '', as: '', text: id, to: null, hidden: false, ...over });
  s.log = {
    l1: e('l1'), l2: e('l2', { hidden: true, text: 'GEHEIM-wurf' }), l3: e('l3', { to: { p2: true }, text: 'GEHEIM-flüstern' }),
    l4: e('l4', { from: 'p2', to: { gm: true }, text: 'GEHEIM-p2gm' }), l5: e('l5', { from: 'p1', hidden: true }), l6: e('l6', { from: 'p1', to: { gm: true } }),
    l7: e('l7', { from: 'p2', hidden: true, text: 'GEHEIM-p2wurf' }), l8: e('l8', { to: { p1: true } }),
  };
  const c = (id, over) => ({ id, name: id, init: 5, art: '', color: '', char: '', token: '', hidden: false, ...over });
  s.combat = { on: true, round: 1, turn: 'geheim', list: {
    held: c('held', { char: 'h1', token: 'mine' }), ork: c('ork', { char: 'ork', token: 'ork' }),
    geheim: c('geheim', { name: 'GEHEIM-kampf', hidden: true }), nebel: c('nebel', { name: 'GEHEIM-nebel', char: 'boss', token: 'fogged' }),
    nebel2: c('nebel2', { name: 'GEHEIM-nebel2', char: 'boss' }), versteckt: c('versteckt', { name: 'GEHEIM-versteckt', token: 'hidden' }),
  } };
  return s;
}

test('Sicht: kein Geheimnis rutscht durch', () => {
  const s = fixture();
  const v = viewFor(s, 'p1');
  const leaks = JSON.stringify(v).match(/GEHEIM[^"]*/g);
  assert.equal(leaks, null, String(leaks));
  assert.equal(v.view, true);
  assert.deepEqual(v.notes, {});
  assert.deepEqual(v.tables, {});
  assert.deepEqual(Object.keys(v.scenes), ['s1']);
  assert.deepEqual(Object.keys(v.scenes.s1.tokens).sort(), ['mine', 'mineFog', 'ork', 'other']);
  assert.equal(v.scenes.s1.tokens.mine.link, undefined);
  assert.deepEqual(v.scenes.s1.rows, ['gggg????', 'gDgg????', 'gggg????']);
  assert.deepEqual(Object.keys(v.scenes.s1.draws), ['b']);
  assert.deepEqual(Object.keys(v.chars).sort(), ['h1', 'h2', 'wirt']);
  assert.equal(v.chars.h1.values.n, 'eigene Notiz');
  assert.equal(v.chars.h1.gm, undefined);
  assert.deepEqual(v.chars.h2.values, { lp: { cur: 3, max: 10 } });
  assert.equal(v.chars.h2.partial, true);
  assert.deepEqual([v.chars.wirt.talk, v.chars.wirt.ai, v.chars.wirt.values], [true, undefined, {}]);
  assert.deepEqual(v.story, { shown: true, card: { id: 'a', title: 'Tor', text: 'Du hast 3 Gold.', art: '', kind: 'scene', choices: [{ id: 'x', text: 'Weiter' }] }, votes: { p2: 'x' } });
  assert.deepEqual(Object.keys(v.handouts), ['h1', 'h4']);
  assert.equal(v.handouts.h4.to, undefined);
  assert.deepEqual(Object.keys(v.journal), ['j2']);
  assert.deepEqual(Object.keys(v.log), ['l1', 'l5', 'l6', 'l8']);
  assert.deepEqual(Object.keys(v.combat.list).sort(), ['held', 'ork']);
  assert.equal(v.combat.turn, '');
});

test('Sicht: verdeckte Story, Kampf vor Beginn, Nebel aus', () => {
  const s = fixture();
  s.story.shown = false;
  s.combat.on = false;
  s.scenes.s1.fog.mode = 'off';
  const v = viewFor(s, 'p1');
  assert.deepEqual(v.story, { shown: false, card: null, votes: {} });
  assert.deepEqual(v.combat.list, {});
  assert.ok(v.scenes.s1.tokens.fogged && !v.scenes.s1.tokens.hidden);
  assert.equal(v.scenes.s1.rows[1], 'gDgg#ggg');
});

test('Sicht: wirksamer Stimmfilter für alle', () => {
  const s = fixture();
  s.scenes.s1.tokens.other.conds = { verhext: true };
  s.voiceFx = { gm: 'demon' };
  assert.deepEqual(viewFor(s, 'p1').voiceFx, { gm: 'demon', p2: 'hex' });
});

test('Sicht: Unverändertes behält die Referenz, ein Zug ergibt einen kleinen Patch', () => {
  let s = fixture();
  const a = viewFor(s, 'p1');
  assert.equal(viewFor(s, 'p1'), a);
  s = act(s, { type: 'token.move', scene: 's1', id: 'mine', x: 0.75, y: 2.5 }, p1);
  const b = viewFor(s, 'p1');
  for (const k of ['chars', 'log', 'story', 'system', 'players', 'handouts', 'combat', 'settings']) assert.equal(b[k], a[k], k);
  assert.equal(b.scenes.s1.rows, a.scenes.s1.rows);
  assert.equal(b.scenes.s1.tokens.ork, a.scenes.s1.tokens.ork);
  const patch = diff(a, b);
  assert.deepEqual(patch, [[['scenes', 's1', 'tokens', 'mine', 'x'], 0.75], [['scenes', 's1', 'tokens', 'mine', 'y'], 2.5]]);
  assert.deepEqual(applyPatch(JSON.parse(JSON.stringify(a)), patch), b);
});

test('Sicht: Geheime Änderungen erzeugen keinen Patch, Aufdecken schon', () => {
  let s = fixture();
  const a = viewFor(s, 'p2');
  s = act(s, { type: 'set', path: ['chars', 'ork', 'gm'], value: 'neu' });
  s = act(s, { type: 'set', path: ['notes', 'n', 'text'], value: 'neu' });
  s = act(s, { type: 'tokens.move', scene: 's1', moves: { hidden: [2.5, 1.5], fogged: [7.5, 1.5] } });
  assert.equal(viewFor(s, 'p2'), a);
  s = act(s, { type: 'fog.all', scene: 's1', on: true });
  const b = viewFor(s, 'p2');
  assert.ok(b.scenes.s1.tokens.fogged && !b.scenes.s1.tokens.hidden);
  assert.equal(b.scenes.s1.rows[0], 'gggg#ggg');
  assert.deepEqual(applyPatch(a, diff(a, b)), b);
});

test('Sicht: Soundboard und Stimmen bleiben bei der Spielleitung', () => {
  let s = fixture();
  const a = viewFor(s, 'p1');
  s = act(s, { type: 'set', path: ['board', 'b'], value: { id: 'b', name: 'GEHEIM-taste', icon: '', sfx: 'donner', asset: '', vol: 1, n: 1 } });
  s = act(s, { type: 'set', path: ['chars', 'wirt', 'ai', 'voice'], value: 'GEHEIM-stimme' });
  const b = viewFor(s, 'p1');
  assert.equal(b, a);
  assert.deepEqual(b.board, {});
  assert.ok(!JSON.stringify(b).includes('GEHEIM'));
});
