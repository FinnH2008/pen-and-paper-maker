import test from 'node:test';
import assert from 'node:assert/strict';
import * as P from '../../js/ai/prompts.js';
import * as ai from '../../js/ai/ai.js';
import { createQueue, createService } from '../../js/ai/service.js';
import { applyAction } from '../../js/core/actions.js';
import { newCampaign, newChar, newNode } from '../../js/core/state.js';

const act = (s, a, actor = { role: 'gm' }) => {
  const r = applyAction(s, a, actor);
  assert.equal(r.error, undefined, r.error);
  return r.state;
};
const player = (id) => ({ role: 'player', id });

function fixture() {
  const s = newCampaign({ name: 'T' });
  s.players = {
    p1: { id: 'p1', name: 'Ada', color: '#ff0000', secret: 'GEHEIM-p1', online: true },
    p2: { id: 'p2', name: 'Ben', color: '#00ff00', secret: 'GEHEIM-p2', online: true },
  };
  s.chars = {
    w: newChar({ id: 'w', name: 'Wirtin', kind: 'npc', shared: true, desc: 'Schürze', gm: 'GEHEIM-gm',
      ai: { on: true, persona: 'MARKE-persona', knows: 'MARKE-wissen', goal: 'MARKE-ziel', memory: 'MARKE-gedaechtnis' } }),
    x: newChar({ id: 'x', name: 'GEHEIM-figur', kind: 'npc', desc: 'GEHEIM-desc' }),
    h: newChar({ id: 'h', name: 'Borin', kind: 'pc', owners: { p1: true } }),
  };
  s.notes = { n: { id: 'n', title: 'GEHEIM-notiz', text: 'GEHEIM-notiztext', n: 1 } };
  const node = newNode({ id: 'k', title: 'Markt', text: 'Es ist laut.', gm: 'GEHEIM-knoten' });
  s.story = { ...s.story, nodes: { k: node }, current: 'k', shown: true };
  return s;
}

test('NPC-Prompt: nur KI-Felder und Öffentliches', () => {
  let s = fixture();
  s = act(s, { type: 'chat', text: 'GEHEIM-gefluester', to: { p2: true } }, player('p1'));
  s = act(s, { type: 'npc.say', char: 'w', text: 'GEHEIM-privat von Ben', private: true }, player('p2'));
  s = act(s, { type: 'npc.say', char: 'w', text: 'Ein Bier, bitte.' }, player('p1'));
  const all = JSON.stringify(P.npcMessages(s, 'w', { from: 'p1' }));
  for (const m of ['persona', 'wissen', 'ziel', 'gedaechtnis']) assert.ok(all.includes('MARKE-' + m), m);
  assert.ok(all.includes('Borin: Ein Bier') && all.includes('Es ist laut.'));
  assert.ok(!all.includes('GEHEIM'), all);
  const priv = JSON.stringify(P.npcMessages(s, 'w', { from: 'p2', private: true }));
  assert.ok(priv.includes('GEHEIM-privat'));
});

test('NPC-Prompt passt in kleine Fenster, endet mit der offenen Frage', () => {
  let s = fixture();
  s.chars.w.ai.knows = 'wort '.repeat(5000);
  for (let i = 0; i < 40; i++) {
    s = act(s, { type: 'npc.say', char: 'w', text: `Frage ${i} ${'x '.repeat(300)}` }, player('p1'));
    s = act(s, { type: 'npc.reply', char: 'w', text: `Antwort ${i}` });
  }
  const first = Object.values(s.log).find((e) => e.text.startsWith('Frage 0'));
  const m = P.npcMessages(s, 'w', { pending: [first.n], maxChars: 9000 });
  assert.ok(m.reduce((a, x) => a + x.content.length, 0) < 9000);
  assert.equal(m[0].role, 'system');
  assert.equal(m[1].role, 'user');
  assert.match(m.at(-1).content, /Frage 0/);
  m.slice(1).reduce((prev, x) => { assert.notEqual(x.role, prev); return x.role; }, 'system');
});

test('offene Ansprachen: privat und öffentlich getrennt', () => {
  let s = fixture();
  s = act(s, { type: 'npc.say', char: 'w', text: 'laut' }, player('p1'));
  s = act(s, { type: 'npc.say', char: 'w', text: 'leise', private: true }, player('p2'));
  assert.deepEqual(P.openTalks(s).map((t) => t.key), ['w|', 'w|p2']);
  s = act(s, { type: 'npc.reply', char: 'w', text: 'Ja?', to: { p2: true } });
  assert.deepEqual(P.openTalks(s).map((t) => t.key), ['w|']);
  s = act(s, { type: 'npc.reply', char: 'w', text: 'Ja!' });
  assert.deepEqual(P.openTalks(s), []);
});

test('Protokoll ohne Geflüster, in Stücke geteilt', () => {
  let s = fixture();
  s = act(s, { type: 'chat', text: 'offen' }, player('p1'));
  s = act(s, { type: 'chat', text: 'GEHEIM', to: { p2: true } }, player('p1'));
  const { lines, until } = P.logLines(s);
  assert.deepEqual(lines, ['Ada: offen']);
  assert.equal(until, 2);
  assert.deepEqual(P.logLines(s, until).lines, []);
  const chunks = P.chunkLines(Array(10).fill('a'.repeat(100)), 350);
  assert.equal(chunks.flat().length, 10);
  assert.ok(chunks.every((c) => c.join('\n').length <= 350));
});

test('Antworten säubern', () => {
  assert.equal(P.cleanReply('<think>hm</think>**Wirtin:** „Setz dich.“', 'Wirtin'), 'Setz dich.');
  assert.equal(P.cleanReply('Na gut.\nAda: danke', 'Wirtin', ['Ada']), 'Na gut.');
  assert.equal(P.cleanReply('Komm nur herein. Und dann', 'W'), 'Komm nur herein.');
  assert.equal(P.spokenText('*lacht* Ha! (leise) Komm 🍺 .'), 'Ha! Komm.');
});

test('JSON aus Modellantworten: Zaun, Fehler, abgeschnitten', () => {
  const raw = '```json\n{"figuren":[{"name":"Alda","Persönlichkeit":"sagt "na" oft",\n"beschreibung":"klein\nund rund","geschlecht":"w",},\n{"name":"Bert","persoenlichkeit":["still","treu"]},\n{"name":"Cora","persoenl';
  const list = P.parseEnsemble(raw);
  assert.deepEqual(list.map((f) => f.name), ['Alda', 'Bert']);
  assert.equal(list[0].persona, 'sagt "na" oft');
  assert.equal(list[0].gender, 'f');
  assert.equal(list[1].persona, 'still, treu');
  assert.deepEqual(P.parseEnsemble('Leider nein.'), []);
  const story = P.parseStory('Hier: {"szenen":[{"titel":"Tor","art":"quatsch","text":"Zu.","optionen":["klopfen",{"text":"warten"}]}]} fertig');
  assert.deepEqual(story, [{ title: 'Tor', text: 'Zu.', kind: 'scene', gm: '', choices: ['klopfen', 'warten'] }]);
});

test('Warteschlange: nacheinander, key nur einmal, low hinten', async () => {
  const q = createQueue(), order = [];
  const job = (n) => async () => { order.push(n); };
  const all = [q.add(job('a')), q.add(job('low'), { low: true }), q.add(job('b'), { key: 'k' }), q.add(job('b2'), { key: 'k' }),
    q.add(async () => { order.push('fehler'); throw new Error('x'); }).catch(() => {})];
  await Promise.all(all);
  assert.deepEqual(order, ['a', 'b', 'fehler', 'low']);
});

test('Brücke: ohne App klare Meldung; base64 hin und zurück', async () => {
  assert.equal(ai.available(), false);
  await assert.rejects(ai.models(), /nur in der Windows-App/);
  const pcm = new Int16Array(50000).map((_, i) => i - 25000);
  assert.deepEqual(new Int16Array(ai.fromBase64(ai.toBase64(pcm))), pcm);
});

test('Dienst: Ansprache → Antwort, Stimme, Spracheingabe', async (t) => {
  const calls = [];
  globalThis.window = { __TAURI__: { core: { invoke: async (cmd, args) => {
    calls.push([cmd, args]);
    if (cmd === 'ai_status') return { loaded: 'm' };
    if (cmd === 'ai_generate') return 'Wirtin: Kommt sofort.';
    if (cmd === 'speech_models') return [{ id: 't', kind: 'tts', downloaded: true }];
    if (cmd === 'tts_voices') return [{ id: 'v1', gender: 'f' }];
    if (cmd === 'tts_speak') return { sampleRate: 22050, pcm: ai.toBase64(new Int16Array([1, 2])) };
    if (cmd === 'stt_transcribe') return { text: ' Noch eins! ' };
    if (cmd === 'ai_models' || cmd === 'ai_specs') return cmd === 'ai_models' ? [] : {};
    return undefined;
  } }, event: { listen: async () => () => {} } } };
  t.after(() => { delete globalThis.window; });
  const spoken = [], errors = [];
  const app = {
    role: 'gm', state: fixture(),
    emit: (ev) => errors.push(ev.text),
    speak: (to, meta) => spoken.push([to, meta]),
    async dispatchAs(id, type, payload) {
      const r = applyAction(app.state, { ...payload, type }, id === 'gm' ? { role: 'gm' } : player(id));
      if (r.error) return { error: r.error };
      app.state = r.state;
      return { result: r.result };
    },
  };
  const svc = createService(app);
  const settle = async () => { for (let i = 0; i < 20; i++) await new Promise((r) => setImmediate(r)); };

  const said = await app.dispatchAs('p1', 'npc.say', { char: 'w', text: 'Ein Bier.', private: true });
  svc.onNpc({ char: 'w', from: 'p1', n: said.result });
  await settle();
  const reply = Object.values(app.state.log).find((e) => e.as === 'w');
  assert.equal(reply.text, 'Kommt sofort.');
  assert.deepEqual(reply.to, { p1: true });
  assert.deepEqual(spoken, [['p1', { char: 'w', fx: '', sampleRate: 22050 }]]);
  assert.deepEqual(svc.unanswered(), []);

  assert.deepEqual(await svc.onSpeechInput('p2', { char: 'w' }, new Int16Array(8)), { result: 'Noch eins!' });
  assert.ok((await svc.onSpeechInput('p2', { char: 'x' }, new Int16Array(8))).error);
  assert.deepEqual(errors, []);
});
