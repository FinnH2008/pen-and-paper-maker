// Der KI-Dienst beim Host: Warteschlangen für Sprachmodell und Sprache, Antworten der Figuren,
// Spracheingabe, Stimmen, Gedächtnis, Zusammenfassungen. Ohne DOM – die Oberfläche ist ui/ai.js.
import * as ai from './ai.js';
import * as P from './prompts.js';
import { uid, hashStr, COLORS } from '../core/util.js';
import { own, newChar, newNode } from '../core/state.js';
import { getPref, setPref } from '../store/db.js';

export const NO_MODEL = 'Es ist noch kein Sprachmodell gestartet (KI → Modelle → Starten).';
const MEMORY_EVERY = 6;   // öffentliche Wortwechsel, bis das Gedächtnis neu geschrieben wird

/** Eine Aufgabe zur Zeit. Gleiche key warten nur einmal, low stellt sich hinten an. */
export function createQueue(onChange = () => {}) {
  const waiting = [];
  let active = null;
  const next = async () => {
    if (active || !waiting.length) return;
    active = waiting.shift();
    onChange();
    try { active.resolve(await active.run()); } catch (e) { active.reject(e); }
    active = null;
    onChange();
    next();
  };
  return {
    add(run, { key = '', label = '', low = false } = {}) {
      const twin = key && waiting.find((j) => j.key === key);
      if (twin) return twin.promise;
      const job = { run, key, label, low };
      job.promise = new Promise((resolve, reject) => Object.assign(job, { resolve, reject }));
      const at = low ? -1 : waiting.findIndex((j) => j.low);
      if (at < 0) waiting.push(job); else waiting.splice(at, 0, job);
      queueMicrotask(next);
      onChange();
      return job.promise;
    },
    has: (key) => active?.key === key || waiting.some((j) => j.key === key),
    get label() { return active?.label || ''; },
    get size() { return waiting.length + (active ? 1 : 0); },
  };
}

export function createService(app) {
  const listeners = new Set();
  const changed = () => { for (const fn of [...listeners]) fn(); };
  const llm = createQueue(changed), speech = createQueue(changed);
  const covers = new Map();     // Antwort.n → letzte damit beantwortete Nachricht
  const ignored = new Set();    // log.n, die die Spielleitung übergehen will
  const memory = new Map();     // cid → { since, count }
  let genId = '', noVoice = false;

  const info = { loaded: null, loading: '', ctx: 8192, specs: null, models: [], speech: [], voices: [], downloads: {}, error: '' };
  const report = (text) => app.emit({ t: 'ai-error', text });
  const hosting = () => app.role === 'gm' && !!app.state;
  /** Bleibt wahr, solange dieselbe Runde läuft. */
  const stay = () => { const id = app.state?.id; return () => hosting() && app.state.id === id; };
  const auto = () => getPref('ai.auto', true) !== false;

  async function gm(type, payload) {
    const r = await app.dispatchAs('gm', type, payload);
    if (r.error) throw new Error(r.error);
    return r;
  }

  /* ───── Modelle ───── */

  async function refresh() {
    if (!ai.available()) return;
    const jobs = [['models', ai.models], ['speech', ai.speechModels], ['voices', ai.voices], ['status', ai.status], ['specs', ai.specs]];
    const res = await Promise.allSettled(jobs.map(([, fn]) => fn()));
    info.error = '';
    res.forEach((r, i) => {
      const key = jobs[i][0];
      if (r.status === 'rejected') { if (key === 'models') info.error = r.reason.message; return; }
      if (key === 'status') {
        info.loaded = r.value?.loaded || null;
      } else info[key] = r.value ?? info[key];
    });
    info.ctx = info.models.find((m) => m.id === info.loaded)?.ctx || info.ctx;
    changed();
  }

  async function download(id) {
    info.downloads[id] = { id, done: 0, total: 0, speed: 0, state: 'running' };
    changed();
    try { await ai.download(id); } catch (e) { delete info.downloads[id]; changed(); throw e; }
  }

  async function start(id) {
    info.loading = id;
    changed();
    try {
      const r = await ai.load(id);
      info.loaded = id;
      info.ctx = r?.ctx || info.models.find((m) => m.id === id)?.ctx || 8192;
      setPref('ai.model', id);
    } finally {
      info.loading = '';
      changed();
    }
    answerOpen();
  }

  async function unload() { await ai.unload(); info.loaded = null; changed(); }
  async function remove(id) {
    await ai.remove(id);
    delete info.downloads[id];
    await refresh();
  }

  /** Geladenes Modell verwenden, sonst das zuletzt gestartete wieder laden. */
  async function ensureModel() {
    const st = await ai.status();
    if (st.loaded) { info.loaded = st.loaded; return; }
    const pref = getPref('ai.model');
    const found = pref && (await ai.models()).find((m) => m.id === pref && m.downloaded);
    if (!found) throw new Error(NO_MODEL);
    await start(found.id);
  }

  async function complete(messages, { maxTokens = 256, temperature = 0.8, onToken } = {}) {
    await ensureModel();
    genId = uid('g');
    try { return await ai.generate({ id: genId, messages, maxTokens, temperature, onToken }); }
    finally { genId = ''; }
  }

  const ask = (messages, { label = 'KI denkt nach', ...opts } = {}) => llm.add(() => complete(messages, opts), { label });
  const stop = () => (genId ? ai.stop(genId).catch(() => {}) : Promise.resolve());

  /* ───── Stimmen ───── */

  const voiceModel = () => info.speech.some((m) => m.kind === 'tts' && m.downloaded);

  /** Stimme der Figur, sonst eine feste aus der Liste. */
  function voiceFor(cid) {
    const set = own(app.state?.chars, cid)?.ai?.voice;
    if (set && (!info.voices.length || info.voices.some((v) => v.id === set))) return set;
    return info.voices.length ? info.voices[hashStr(cid) % info.voices.length].id : '';
  }

  /** Eingestellter Filter, sonst der eines Zustands auf der Figur in der aktiven Szene. */
  function fxFor(cid) {
    const s = app.state, set = own(s.chars, cid)?.ai?.voiceFx;
    if (set) return set;
    const token = Object.values(own(s.scenes, s.scene)?.tokens || {}).find((t) => t.char === cid);
    return (s.system.conditions || []).find((c) => c.voice && own(token?.conds, c.id))?.voice || '';
  }

  async function synth(text, voice) {
    if (!info.voices.length || !voiceModel()) await refresh();
    return ai.synthesize({ text, voice: voice || info.voices[0]?.id || '', speed: 1 });
  }

  /** Figur laut sprechen lassen (to: 'all' oder pid). Ohne Stimmen-Modell bleibt es beim Text. */
  function speak(cid, text, to = 'all') {
    if (!ai.available() || !hosting()) return Promise.resolve();
    const alive = stay(), spoken = P.spokenText(text);
    if (!spoken) return Promise.resolve();
    return speech.add(async () => {
      if (!voiceModel()) await refresh();
      if (!voiceModel()) {
        if (!noVoice) report('Für hörbare Figuren fehlt das Stimmen-Modell (KI → Modelle).');
        noVoice = true;
        return;
      }
      const { sampleRate, pcm } = await ai.synthesize({ text: spoken, voice: voiceFor(cid), speed: 1 });
      if (alive()) app.speak(to, { char: cid, fx: fxFor(cid), sampleRate }, pcm);
    }, { label: 'Stimme wird erzeugt' }).catch((e) => report(e.message));
  }

  /** Die Spielleitung spricht selbst als Figur. */
  async function say(cid, text, { to = '', loud = true } = {}) {
    const r = await app.dispatch('npc.reply', { char: cid, text, ...(to ? { to: { [to]: true } } : {}) });
    if (!r.error && loud) speak(cid, text, to || 'all');
    return r;
  }

  /* ───── Antworten der Figuren ───── */

  const talkKey = (t) => `npc:${t.key}`;
  const open = () => (hosting() ? P.openTalks(app.state, covers).filter((t) => !ignored.has(t.ns.at(-1))) : []);
  /** Ansprachen, um die sich gerade niemand kümmert. */
  const unanswered = () => open().filter((t) => !llm.has(talkKey(t)));
  const ignore = (t) => { t.ns.forEach((n) => ignored.add(n)); changed(); };
  const talker = (cid) => { const c = own(app.state?.chars, cid); return c?.shared && c.ai?.on ? c : null; };

  function respond(key) {
    if (!ai.available() || !hosting()) return Promise.resolve();
    const first = open().find((t) => t.key === key);
    if (!first || !talker(first.char)) return Promise.resolve();
    const alive = stay();
    return llm.add(async () => {
      const talk = alive() && open().find((t) => t.key === key);
      const ch = talk && talker(talk.char);
      if (!ch) return;
      await ensureModel();
      const { char: cid, from } = talk, priv = talk.private, upto = talk.ns.at(-1);
      const messages = P.npcMessages(app.state, cid, {
        from, private: priv, pending: talk.ns, maxChars: Math.min(9000, P.inputBudget(info.ctx, 220)),
      });
      const names = Object.values(app.state.players).map((p) => p.name).concat(Object.values(app.state.chars).filter((c) => c.kind === 'pc').map((c) => c.name));
      const text = P.cleanReply(await complete(messages, { maxTokens: 220, temperature: 0.8 }), ch.name, names);
      if (!alive() || !open().some((t) => t.key === key)) return;   // die Spielleitung war schneller
      if (!text) throw new Error(`${ch.name} ist nichts eingefallen.`);
      const before = new Set(Object.keys(app.state.log));
      await gm('npc.reply', { char: cid, text, ...(priv ? { to: { [from]: true } } : {}) });
      const posted = Object.values(app.state.log).find((e) => !before.has(e.id) && e.as === cid);
      if (posted) covers.set(posted.n, upto);
      speak(cid, text, priv ? from : 'all');
      if (!priv) remember(cid, talk.ns[0]);
    }, { key: talkKey(first), label: `${talker(first.char).name} antwortet` })
      .catch((e) => report(e.message));
  }

  function answerOpen() { if (auto()) for (const t of unanswered()) respond(t.key); }

  function onNpc(ev) {
    if (!hosting() || !ai.available()) return;
    changed();
    if (!auto()) return;
    const talk = open().find((t) => t.char === ev.char && t.ns.includes(ev.n));
    if (talk) respond(talk.key);
  }

  /* ───── Spracheingabe ───── */

  async function onSpeechInput(pid, meta, buffer) {
    if (!ai.available()) return { error: ai.NO_APP };
    if (!hosting()) return { error: 'Gerade läuft keine Runde.' };
    if (!talker(meta.char) || (pid !== 'gm' && !app.state.settings.npcChat)) return { error: 'Mit dieser Figur kannst du gerade nicht reden.' };
    const alive = stay();
    try {
      return await speech.add(async () => {
        const heard = (await ai.transcribe(buffer)).replace(/\[[^\]]*\]|\([^)]*\)/g, ' ').replace(/\s+/g, ' ').trim();
        if (!heard) return { error: 'Ich habe nichts verstanden.' };
        if (!alive()) return { error: 'Die Runde ist schon vorbei.' };
        const r = await app.dispatchAs(pid, 'npc.say', { char: meta.char, text: P.clip(heard, 1000), private: meta.private === true });
        return r.error ? { error: r.error } : { result: heard };
      }, { label: 'Sprache wird verstanden' });
    } catch (e) {
      return { error: e.message };
    }
  }

  /* ───── Gedächtnis ───── */

  function remember(cid, firstN) {
    const m = memory.get(cid) || { since: firstN - 1, count: 0 };
    memory.set(cid, m);
    if (++m.count >= MEMORY_EVERY) updateMemory(cid);
  }

  /** Nur Öffentliches: Was privat gesagt wurde, darf die Figur niemandem weitererzählen. */
  function updateMemory(cid) {
    const m = memory.get(cid);
    if (!m?.count || !hosting()) return Promise.resolve();
    const alive = stay(), name = own(app.state.chars, cid)?.name;
    const talk = P.conversation(app.state, cid).filter((e) => e.n > m.since);
    memory.delete(cid);
    if (!name || !talk.length) return Promise.resolve();
    const lines = talk.map((e) => `${e.as === cid && e.from === 'gm' ? name : P.speakerName(app.state, e)}: ${e.text}`);
    return llm.add(async () => {
      const ch = alive() && own(app.state.chars, cid);
      if (!ch?.ai) return;
      const next = P.cleanMemory(await complete(P.memoryMessages({ name, memory: ch.ai.memory, lines }), { maxTokens: 260, temperature: 0.3 }));
      if (next && alive() && own(app.state.chars, cid)?.ai) await gm('merge', { path: ['chars', cid, 'ai'], value: { memory: next } });
    }, { label: `${name} merkt sich etwas`, low: true }).catch((e) => report(e.message));
  }

  const flushMemories = () => Promise.all([...memory.keys()].map(updateMemory));

  /* ───── Abend beenden ───── */

  /** Fasst alles seit der letzten Zusammenfassung zusammen → id des Journal-Eintrags. */
  async function summarize(onProgress = () => {}) {
    const alive = stay(), journal = Object.values(app.state.journal || {}).sort((a, b) => a.n - b.n);
    const last = journal.at(-1);
    const { lines, until } = P.logLines(app.state, Math.max(0, ...journal.map((j) => j.until)));
    if (!lines.length) throw new Error('Seit der letzten Zusammenfassung ist nichts passiert.');
    await ensureModel();
    const limit = Math.min(12000, P.inputBudget(info.ctx, 700) - 1800), previous = last?.text || '';
    const run = (messages, maxTokens) => ask(messages, { label: 'Zusammenfassung', maxTokens, temperature: 0.4 }).then(P.cleanText);
    let text;
    const chunks = P.chunkLines(lines, limit);
    if (chunks.length === 1) {
      onProgress('Zusammenfassung wird geschrieben …');
      text = await run(P.summaryMessages(chunks[0], { previous }), 700);
    } else {
      let parts = [];
      for (const [i, chunk] of chunks.entries()) {
        onProgress(`Teil ${i + 1} von ${chunks.length} …`);
        parts.push(await run(P.summaryMessages(chunk, { part: true }), 350));
      }
      // Viele Teile erst bündeln, damit auch der letzte Schritt ins Fenster passt.
      while (parts.length > 4) {
        const groups = [];
        for (let i = 0; i < parts.length; i += 4) groups.push(parts.slice(i, i + 4));
        parts = [];
        for (const g of groups) parts.push(await run(P.summaryMessages(g.map((p) => P.clip(p, 1500)), { part: true }), 350));
      }
      onProgress('Alles wird zusammengefügt …');
      text = await run(P.combineMessages(parts, { previous }), 700);
    }
    if (!text) throw new Error('Die Zusammenfassung ist leer geblieben. Versuch es noch einmal.');
    if (!alive()) throw new Error('Die Runde ist schon vorbei.');
    const id = uid('j'), now = Date.now();
    await gm('set', { path: ['journal', id], value: {
      id, n: (last?.n || 0) + 1, at: now, title: `Abend vom ${new Date(now).toLocaleDateString('de-DE')}`, text, until, shared: false,
    } });
    flushMemories();
    return id;
  }

  /* ───── Erfinden ───── */

  async function ensemble(theme, count) {
    const messages = P.ensembleMessages({ theme, count, context: P.gmContext(app.state) });
    const list = P.parseEnsemble(await ask(messages, { label: 'Figuren werden erfunden', maxTokens: Math.min(3000, 350 * count + 200), temperature: 0.9 }), count);
    if (!list.length) throw new Error('Daraus ließen sich keine Figuren lesen. Versuch es noch einmal.');
    return list;
  }

  async function adopt(list, { shared = false } = {}) {
    if (!info.voices.length && ai.available()) await refresh();
    const taken = {}, start = Object.keys(app.state.chars).length;
    const actions = list.map((f, i) => {
      const fits = info.voices.filter((v) => !f.gender || v.gender === f.gender), pool = fits.length ? fits : info.voices;
      const k = taken[f.gender] = (taken[f.gender] ?? -1) + 1;
      return { type: 'char.create', char: newChar({
        name: f.name, kind: 'npc', desc: f.desc, shared, color: COLORS[(start + i) % COLORS.length], folder: 'Ensemble',
        ai: { on: true, persona: f.persona, knows: f.knows, goal: f.goal, memory: '', voice: pool.length ? pool[k % pool.length].id : '', voiceFx: '' },
      }) };
    });
    await gm('batch', { actions });
    return actions.map((a) => a.char.id);
  }

  async function ideas(topic, count) {
    const messages = P.storyMessages({ topic, count, context: P.gmContext(app.state) });
    const list = P.parseStory(await ask(messages, { label: 'Story-Ideen', maxTokens: Math.min(3000, 400 * count + 200), temperature: 0.9 }), count);
    if (!list.length) throw new Error('Daraus ließen sich keine Szenen lesen. Versuch es noch einmal.');
    return list;
  }

  async function insertIdeas(list) {
    const nodes = Object.values(app.state.story.nodes);
    const x = nodes.length ? Math.max(...nodes.map((n) => n.x)) + 260 : 40;
    const actions = list.map((s, i) => {
      const node = newNode({
        title: s.title, kind: s.kind, text: s.text, gm: s.gm, x, y: 40 + i * 160,
        choices: s.choices.map((text) => ({ id: uid('o'), text, to: '', cond: [], check: null, fx: [] })),
      });
      return { type: 'set', path: ['story', 'nodes', node.id], value: node };
    });
    await gm('batch', { actions });
  }

  const write = (kind, wish, onToken) => ask(
    P.writingMessages({ kind, wish, context: P.gmContext(app.state) }),
    { label: 'Schreibhilfe', maxTokens: 600, temperature: 0.9, onToken },
  );

  if (ai.available()) {
    ai.listen('ai://download', (p) => {
      info.downloads[p.id] = p;
      if (p.state !== 'running') refresh();
      changed();
    });
  }

  return {
    app, info, refresh, download, cancelDownload: (id) => ai.cancelDownload(id), start, unload, remove, ask, stop,
    synth, speak, say, respond, answerOpen, onNpc, onSpeechInput, open, unanswered, ignore, updateMemory, flushMemories,
    summarize, ensemble, adopt, ideas, insertIdeas, write,
    watch(fn) { listeners.add(fn); return () => listeners.delete(fn); },
    setAuto(on) { setPref('ai.auto', !!on); changed(); answerOpen(); },
    get auto() { return auto(); },
    get job() { return llm.label || speech.label; },
    get waiting() { return llm.size + speech.size; },
    get generating() { return !!genId; },
  };
}

let service = null;

/** Einmal beim Start: nimmt Aufnahmen an und lässt Figuren antworten (wirkt nur beim Host). */
export function init(app) {
  if (service?.app === app) return service;
  service = createService(app);
  app.onSpeechInput = service.onSpeechInput;
  app.on('npc', service.onNpc);
  return service;
}
