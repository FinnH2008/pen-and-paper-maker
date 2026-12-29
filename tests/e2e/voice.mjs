// Sprach-Chat und Ton in echtem Chromium: node tests/e2e/voice.mjs
// Startet selbst einen Dateiserver und einen lokalen PeerServer; das Mikrofon ist ein erzeugtes Sprachsignal.
import assert from 'node:assert/strict';
import http from 'node:http';
import net from 'node:net';
import os from 'node:os';
import path from 'node:path';
import { execSync } from 'node:child_process';
import { createRequire } from 'node:module';
import { mkdtemp, readFile, rm, writeFile } from 'node:fs/promises';
import { PeerServer } from 'peer';

const ROOT = path.resolve(import.meta.dirname, '../..');
const RATE = 48000;

async function loadPlaywright() {
  try { return await import('playwright'); } catch {
    return createRequire(import.meta.url)(path.join(execSync('npm root -g').toString().trim(), 'playwright'));
  }
}

const freePort = () => new Promise((resolve) => {
  const s = net.createServer().listen(0, '127.0.0.1', () => { const { port } = s.address(); s.close(() => resolve(port)); });
});

// Sprachähnliches Signal: Sägezahn mit Vibrato durch drei Formanten, Silben mit rund 4 Hz.
function speech(seconds) {
  const out = new Float32Array(RATE * seconds);
  const bands = [[650, 90, 1], [1150, 110, 0.6], [2600, 200, 0.3]].map(([f, bw, a]) => {
    const r = Math.exp((-Math.PI * bw) / RATE);
    return { c1: 2 * r * Math.cos((2 * Math.PI * f) / RATE), c2: -r * r, g: (1 - r) * a, y1: 0, y2: 0 };
  });
  let phase = 0;
  for (let i = 0; i < out.length; i++) {
    const t = i / RATE;
    phase = (phase + (130 + 25 * Math.sin(2 * Math.PI * 1.3 * t)) / RATE) % 1;
    const src = 2 * phase - 1;
    let v = 0;
    for (const b of bands) {
      const y = b.g * src + b.c1 * b.y1 + b.c2 * b.y2;
      b.y2 = b.y1; b.y1 = y; v += y;
    }
    out[i] = v * (0.25 + 0.75 * Math.sin(Math.PI * ((t * 4) % 1)) ** 2);
  }
  const peak = out.reduce((m, v) => Math.max(m, Math.abs(v)), 0);
  return out.map((v) => (v / peak) * 0.6);
}

function wav(samples) {
  const b = Buffer.alloc(44 + samples.length * 2);
  b.write('RIFF', 0); b.writeUInt32LE(36 + samples.length * 2, 4); b.write('WAVEfmt ', 8);
  b.writeUInt32LE(16, 16); b.writeUInt16LE(1, 20); b.writeUInt16LE(1, 22);
  b.writeUInt32LE(RATE, 24); b.writeUInt32LE(RATE * 2, 28); b.writeUInt16LE(2, 32); b.writeUInt16LE(16, 34);
  b.write('data', 36); b.writeUInt32LE(samples.length * 2, 40);
  samples.forEach((v, i) => b.writeInt16LE(Math.round(v * 32767), 44 + i * 2));
  return b;
}

const results = [];
async function test(name, fn) {
  try {
    await fn();
    results.push(true);
    console.log(`✔ ${name}`);
  } catch (e) {
    results.push(false);
    console.log(`✘ ${name}\n  ${e.stack || e}`);
  }
}

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const tmp = await mkdtemp(path.join(os.tmpdir(), 'pnp-voice-'));
const micFile = path.join(tmp, 'mic.wav');
await writeFile(micFile, wav(speech(8)));

const MIME = { '.js': 'text/javascript', '.json': 'application/json', '.html': 'text/html', '.css': 'text/css' };
const web = http.createServer(async (req, res) => {
  const url = decodeURIComponent(new URL(req.url, 'http://x').pathname);
  if (url === '/__voice.html') {
    res.writeHead(200, { 'content-type': 'text/html' });
    return res.end('<!doctype html><meta charset="utf-8"><link rel="icon" href="data:,"><script src="/js/lib/peerjs.min.js"></script>');
  }
  if (url === '/__music.wav') { res.writeHead(200, { 'content-type': 'audio/wav' }); return res.end(await readFile(micFile)); }
  try {
    const file = path.join(ROOT, path.normalize(url));
    const body = await readFile(file);
    res.writeHead(200, { 'content-type': MIME[path.extname(file)] || 'application/octet-stream' });
    res.end(body);
  } catch { res.writeHead(404); res.end(); }
});
await new Promise((r) => web.listen(0, '127.0.0.1', r));
const base = `http://127.0.0.1:${web.address().port}`;

const signalPort = await freePort();
const signal = await new Promise((r) => { PeerServer({ port: signalPort, host: '127.0.0.1', path: '/' }, r); });

const { chromium } = await loadPlaywright();
const browser = await chromium.launch({
  args: [
    '--use-fake-ui-for-media-stream', '--use-fake-device-for-media-stream', `--use-file-for-fake-audio-capture=${micFile}`,
    '--autoplay-policy=no-user-gesture-required', '--disable-features=WebRtcHideLocalIpsWithMdns', '--allow-loopback-in-peer-connection',
  ],
});
const pageErrors = [];

async function open() {
  const context = await browser.newContext({ permissions: ['microphone'] });
  const page = await context.newPage();
  page.on('pageerror', (e) => pageErrors.push(e.message));
  page.on('console', (m) => { if (m.type() === 'error') pageErrors.push(m.text()); });
  await page.goto(`${base}/__voice.html`);
  return page;
}

async function client(port = signalPort) {
  const page = await open();
  await page.evaluate(async (port) => {
    const { VoiceChat } = await import('/js/audio/voice.js');
    const log = { peers: [], speaking: new Set(), errors: [], calls: 0 };
    const vc = new VoiceChat({
      makePeer: () => {
        const peer = new window.Peer({ host: '127.0.0.1', port, path: '/', secure: false, config: { iceServers: [] } });
        const call = peer.call.bind(peer);
        peer.call = (...a) => { log.calls++; return call(...a); };
        return peer;
      },
      onLocalPeer: (id) => log.peers.push(id),
      onSpeaking: (set) => set.forEach((id) => log.speaking.add(id)),
      onError: (text) => log.errors.push(text),
    });
    window.t = { vc, log };
  }, port);
  return page;
}

const join = (page) => page.evaluate(() => window.t.vc.join());
const peerId = (page) => page.evaluate(() => window.t.log.peers.at(-1));
const update = (page, state) => page.evaluate((s) => window.t.vc.update(s), state);
const call = (page, method, ...args) => page.evaluate(([m, a]) => window.t.vc[m](...a), [method, args]);
// Höchster Pegel innerhalb eines Zeitfensters; pid null = alles, was man hört
const peak = (page, pid, ms = 1200) => page.evaluate(async ([pid, ms]) => {
  let max = 0;
  for (const end = performance.now() + ms; performance.now() < end; await new Promise((r) => setTimeout(r, 25)))
    max = Math.max(max, window.t.vc.level(pid ?? undefined));
  return max;
}, [pid, ms]);
const heard = async (page, pid, ms = 12000) => {
  for (const end = Date.now() + ms; Date.now() < end;) if ((await peak(page, pid, 300)) > 0.01) return true;
  return false;
};

let a, b, ids;
const states = (extra = {}) => {
  const vc = Object.fromEntries(Object.entries(ids).map(([pid, peer]) => [pid, { peer, muted: false }]));
  return (me, voiceFx = {}) => ({ vc: { ...vc, ...extra }, voiceFx, me });
};

try {
  a = await client();
  b = await client();

  await test('zwei Clients verbinden sich, Ton kommt an (auch wenn der Spielstand verspätet ist)', async () => {
    assert.equal(await join(a), true);
    assert.equal(await join(b), true);
    ids = { gm: await peerId(a), p1: await peerId(b) };
    const pages = { gm: a, p1: b };
    // Zuerst erfährt nur die anrufende Seite von der anderen
    const [first, second] = ids.gm < ids.p1 ? ['gm', 'p1'] : ['p1', 'gm'];
    await update(pages[first], states()(first));
    await sleep(800);
    assert.equal(await peak(pages[second], null, 200), 0, 'ohne Eintrag in vc wird nicht geantwortet');
    await update(pages[second], states()(second));
    assert.ok(await heard(a, 'p1'), 'A hört B nicht');
    assert.ok(await heard(b, 'gm'), 'B hört A nicht');
    assert.ok((await peak(a, null, 600)) > 0.01, 'nichts am Ausgang');
  });

  const { VOICE_FX } = await import(path.join(ROOT, 'js/audio/voicefx.js'));

  await test('alle Effekte live über die Verbindung, ohne Neuaufbau', async () => {
    const before = await a.evaluate(() => {
      window.t.pc = [...window.t.vc.links.values()][0].call.peerConnection;
      return window.t.log.calls;
    });
    const levels = {};
    for (const fx of [...VOICE_FX.map((f) => f.id), '']) {
      await update(a, states()('gm', { p1: fx }));
      await sleep(fx === 'silence' ? 1000 : 500);
      levels[fx || 'ohne'] = await peak(a, 'p1', 1300);
    }
    console.log('  Pegel:', Object.entries(levels).map(([k, v]) => `${k} ${v.toFixed(3)}`).join(', '));
    for (const [fx, level] of Object.entries(levels))
      if (fx === 'silence') assert.ok(level < 0.001, `silence ist hörbar: ${level}`);
      else assert.ok(level > 0.01, `${fx} ist nicht hörbar: ${level}`);
    const same = await a.evaluate(() => [...window.t.vc.links.values()][0].call.peerConnection === window.t.pc);
    assert.ok(same, 'Verbindung wurde neu aufgebaut');
    assert.equal(await a.evaluate(() => window.t.log.calls), before);
  });

  await test('Stumm, Taub, Lautstärke pro Person, Sprech-Erkennung', async () => {
    assert.deepEqual(await a.evaluate(() => [...window.t.log.speaking].sort()), ['gm', 'p1']);
    await call(b, 'setMuted', true);
    await sleep(800);
    assert.ok((await peak(a, 'p1', 800)) < 0.002, 'stumm ist hörbar');
    await call(b, 'setMuted', false);
    assert.ok(await heard(a, 'p1'));
    await call(a, 'setDeafened', true);
    await sleep(300);
    assert.equal(await peak(a, null, 500), 0);
    await call(a, 'setDeafened', false);
    await call(a, 'setVolume', 'p1', 0);
    await sleep(300);
    assert.equal(await peak(a, 'p1', 500), 0);
    await call(a, 'setVolume', 'p1', 1);
    assert.ok(await heard(a, 'p1'));
  });

  await test('Verlassen räumt auf, erneutes Beitreten verbindet wieder; Dritter im Mesh', async () => {
    await b.evaluate(() => { window.t.track = window.t.vc.mic.getTracks()[0]; window.t.ctx = window.t.vc.ctx; window.t.vc.leave(); });
    assert.deepEqual(await b.evaluate(() => [window.t.track.readyState, window.t.ctx.state, window.t.vc.links.size]), ['ended', 'closed', 0]);
    await update(a, { vc: { gm: { peer: ids.gm } }, voiceFx: {}, me: 'gm' });
    assert.equal(await a.evaluate(() => window.t.vc.links.size), 0);

    const c = await client();
    assert.equal(await join(b), true);
    assert.equal(await join(c), true);
    ids = { gm: ids.gm, p1: await peerId(b), p2: await peerId(c) };
    const pages = { gm: a, p1: b, p2: c };
    for (const [me, page] of Object.entries(pages)) await update(page, states()(me));
    for (const [me, page] of Object.entries(pages))
      for (const other of Object.keys(pages)) if (other !== me) assert.ok(await heard(page, other), `${me} hört ${other} nicht`);
    await c.context().close();
  });

  await test('Mikrofon-Wechsel, Vermittlung kurz weg, neue Peer-ID nach Abriss', async () => {
    await call(b, 'replaceMic');
    assert.ok(await heard(a, 'p1'), 'nach Mikrofon-Wechsel still');
    await b.evaluate(() => window.t.vc.peer.disconnect());
    await sleep(2500);
    assert.deepEqual(await b.evaluate(() => [window.t.vc.peer.open, window.t.vc.peer.id === window.t.log.peers.at(-1)]), [true, true]);
    assert.ok(await heard(a, 'p1'));
    const old = await peerId(b);
    await b.evaluate(() => window.t.vc.peer.destroy());
    await b.waitForFunction((id) => window.t.log.peers.at(-1) !== id, old, { timeout: 10000 });
    ids.p1 = await peerId(b);
    await update(a, states()('gm'));
    await update(b, states()('p1'));
    assert.ok(await heard(a, 'p1'), 'nach neuer Peer-ID still');
    assert.ok(await heard(b, 'gm'));
  });

  await test('Effektkette auch ohne prepareVoiceFx (Worklet lädt nach)', async () => {
    const page = await open();
    const level = await page.evaluate(async () => {
      const { createVoiceChain } = await import('/js/audio/voicefx.js');
      const ctx = new AudioContext();
      await ctx.resume();
      const osc = ctx.createOscillator(), meter = ctx.createAnalyser();
      createVoiceChain(ctx, osc, 'demon').output.connect(meter);
      osc.start();
      await new Promise((r) => setTimeout(r, 1000));
      const d = new Float32Array(meter.fftSize);
      meter.getFloatTimeDomainData(d);
      return Math.max(...d);
    });
    assert.ok(level > 0.05, `still: ${level}`);
    await page.context().close();
  });

  await test('veralteter Eintrag stört nicht, leave() während join() bricht sauber ab', async () => {
    await update(a, { ...states()('gm'), vc: { gm: { peer: ids.gm }, p1: { peer: ids.p1 }, weg: { peer: 'zzzzzzzz-gibt-es-nicht' } } });
    await sleep(2500);
    assert.ok(await heard(a, 'p1'));
    assert.deepEqual(await a.evaluate(() => window.t.log.errors), []);
    const d = await client();
    const res = await d.evaluate(async () => {
      const p = window.t.vc.join();
      window.t.vc.leave();
      return [await p, window.t.vc.joined, window.t.vc.mic ?? null, window.t.log.errors.length, window.t.log.peers.length];
    });
    assert.deepEqual(res, [false, false, null, 0, 0]);
    await d.context().close();
  });

  await test('deutsche Fehlermeldungen: Mikrofon verweigert, Server nicht erreichbar', async () => {
    const d = await client();
    await d.evaluate(() => { navigator.mediaDevices.getUserMedia = () => Promise.reject(new DOMException('x', 'NotAllowedError')); });
    assert.equal(await join(d), false);
    assert.match((await d.evaluate(() => window.t.log.errors)).join(), /Mikrofon-Zugriff verweigert/);
    const e = await client(await freePort());
    assert.equal(await join(e), false);
    assert.match((await e.evaluate(() => window.t.log.errors)).join(), /Vermittlungsserver ist nicht erreichbar/);
    await d.context().close();
    await e.context().close();
    pageErrors.length = 0; // die Meldungen von PeerJS zum fehlenden Server sind gewollt
  });

  await test('Effekte einzeln gerechnet: hörbar, nicht übersteuert, deutlich verschieden, Tonhöhe stimmt', async () => {
    const page = await open();
    const data = await page.evaluate(async ([ids, voice]) => {
      const { createVoiceChain, prepareVoiceFx } = await import('/js/audio/voicefx.js');
      const sr = 48000;
      async function render(fx, fill) {
        const ctx = new OfflineAudioContext(1, sr * 3, sr);
        await prepareVoiceFx(ctx);
        const buf = ctx.createBuffer(1, sr * 3, sr);
        fill(buf.getChannelData(0));
        const src = ctx.createBufferSource();
        src.buffer = buf;
        createVoiceChain(ctx, src, fx).output.connect(ctx.destination);
        src.start();
        return (await ctx.startRendering()).getChannelData(0);
      }
      // Stärke einer Frequenz (Goertzel)
      const power = (d, f, from, n) => {
        const c = 2 * Math.cos((2 * Math.PI * f) / sr);
        let s1 = 0, s2 = 0;
        for (let i = 0; i < n; i++) {
          const s = d[from + i] * (0.5 - 0.5 * Math.cos((2 * Math.PI * i) / n)) + c * s1 - s2;
          s2 = s1; s1 = s;
        }
        return Math.sqrt(Math.max(0, s1 * s1 + s2 * s2 - c * s1 * s2)) / n;
      };
      // Klangbild: Energie in 48 Bändern über die Zeit gemittelt, auf Länge 1 gebracht
      const freqs = Array.from({ length: 48 }, (_, i) => 60 * (8000 / 60) ** (i / 47));
      const shape = (d) => {
        const v = freqs.map(() => 0);
        for (let from = sr / 2; from + 4096 <= d.length; from += 4096) freqs.forEach((f, i) => { v[i] += power(d, f, from, 4096); });
        const len = Math.hypot(...v) || 1;
        return v.map((x) => x / len);
      };
      const out = {};
      for (const fx of ['', ...ids]) {
        const d = await render(fx, (b) => b.set(voice.slice(0, b.length)));
        let sum = 0, max = 0, finite = true;
        for (let i = sr / 2; i < d.length; i++) { sum += d[i] * d[i]; max = Math.max(max, Math.abs(d[i])); finite &&= Number.isFinite(d[i]); }
        out[fx || 'ohne'] = { rms: Math.sqrt(sum / (d.length - sr / 2)), max, finite, shape: shape(d) };
      }
      // 220-Hz-Ton rein, stärkste Frequenz raus
      for (const fx of ['demon', 'fairy', 'giant']) {
        const d = await render(fx, (b) => b.forEach((_, i) => { b[i] = 0.3 * Math.sin((2 * Math.PI * 220 * i) / sr); }));
        let best = 0, at = 0;
        for (let f = 90; f <= 500; f += 1) { const p = power(d, f, sr, 16384); if (p > best) { best = p; at = f; } }
        out[fx].pitch = at / 220;
      }
      return out;
    }, [VOICE_FX.map((f) => f.id), Array.from(speech(3))]);

    console.log('  RMS:', Object.entries(data).map(([k, v]) => `${k} ${v.rms.toFixed(3)}/${v.max.toFixed(2)}`).join(', '));
    const audible = Object.keys(data).filter((k) => k !== 'silence');
    for (const k of audible) {
      assert.ok(data[k].finite, `${k}: ungültige Werte`);
      assert.ok(data[k].rms > data.ohne.rms * 0.45 && data[k].rms < data.ohne.rms * 2.2, `${k}: Lautstärke passt nicht (${(data[k].rms / data.ohne.rms).toFixed(2)}×)`);
      assert.ok(data[k].max <= 1, `${k} übersteuert: ${data[k].max}`);
    }
    assert.equal(data.silence.rms, 0);
    const dist = (x, y) => Math.hypot(...x.shape.map((v, i) => v - y.shape[i]));
    let closest = [9];
    audible.forEach((x, i) => audible.slice(i + 1).forEach((y) => { const d = dist(data[x], data[y]); if (d < closest[0]) closest = [d, x, y]; }));
    console.log(`  ähnlichstes Paar: ${closest[1]}/${closest[2]} (${closest[0].toFixed(2)})`);
    assert.ok(closest[0] > 0.1, 'zwei Effekte klingen fast gleich');
    const pitch = Object.fromEntries(['demon', 'fairy', 'giant'].map((k) => [k, data[k].pitch]));
    console.log('  Tonhöhe:', Object.entries(pitch).map(([k, v]) => `${k} ×${v.toFixed(2)}`).join(', '));
    assert.ok(pitch.fairy > 1.45 && pitch.fairy < 1.75, 'Fee ist nicht höher');
    assert.ok(pitch.giant > 0.66 && pitch.giant < 0.8, 'Riese ist nicht tiefer');
    assert.ok(pitch.demon < 0.75, 'Dämon ist nicht tiefer');
    await page.context().close();
  });

  await test('Atmosphären, Geräusche und Musikdatei sind hörbar und übersteuern nicht', async () => {
    const page = await open();
    const res = await page.evaluate(async () => {
      const { audio, AMBIENCES, SFX } = await import('/js/audio/audio.js');
      const wait = (ms) => new Promise((r) => setTimeout(r, ms));
      const measure = async (ms) => {
        let max = 0;
        for (const end = performance.now() + ms; performance.now() < end; await wait(20)) max = Math.max(max, audio.level());
        return max;
      };
      audio.unlock();
      for (const k of ['master', 'amb', 'sfx', 'music']) audio.setVolume(k, 1);
      const amb = {}, sfx = {};
      // Jede Atmosphäre für sich, alle gleichzeitig gestartet wäre nicht messbar
      for (const { id } of AMBIENCES) {
        audio.apply({ amb: { [id]: 1 }, music: null });
        await wait(1500);
        amb[id] = await measure(1500);
        audio.apply({ amb: {}, music: null });
        await wait(1500);
      }
      for (const { id } of SFX) {
        audio.sfx(id);
        sfx[id] = await measure(900);
        await wait(1800);
      }
      await wait(2000);
      const silent = await measure(300);
      const music = { asset: 'sha-x', name: 'x', vol: 1, loop: true, at: Date.now() - 3000, on: true };
      let ready = false;
      audio.apply({ amb: {}, music }, () => (ready ? '/__music.wav' : null));
      await wait(300);
      ready = true; // Datei kommt erst später an
      await wait(1200);
      const playing = await measure(600);
      audio.apply({ amb: {}, music: { ...music, on: false } });
      await wait(800);
      const paused = await measure(300);
      audio.apply({ amb: { rain: 0.5, unbekannt: 1 }, music: null });
      audio.sfx('gibt-es-nicht');
      audio.dice();
      return { amb, sfx, silent, playing, paused };
    });
    console.log('  Atmosphären:', Object.entries(res.amb).map(([k, v]) => `${k} ${v.toFixed(3)}`).join(', '));
    console.log('  Geräusche:', Object.entries(res.sfx).map(([k, v]) => `${k} ${v.toFixed(3)}`).join(', '));
    assert.ok(Object.keys(res.amb).length >= 12 && Object.keys(res.sfx).length >= 20);
    for (const [k, v] of [...Object.entries(res.amb), ...Object.entries(res.sfx)]) assert.ok(v > 0.005 && v < 0.7, `${k}: ${v}`);
    assert.ok(res.silent < 0.003, `nach dem Abschalten nicht still: ${res.silent}`);
    assert.ok(res.playing > 0.02, 'Musik nicht hörbar');
    assert.ok(res.paused < 0.003, 'Musik läuft trotz Pause');
    await page.context().close();
  });

  await test('NPC-Sprache: Aufnahme bei laufendem Sprach-Chat (16 kHz, 30-s-Grenze, Fehlermeldung)', async () => {
    const res = await a.evaluate(async () => {
      const { startRecording } = await import('/js/audio/speech.js');
      const wait = (ms) => new Promise((r) => setTimeout(r, ms));
      window.t.vc.setMuted(true); // stumm im Chat darf die Aufnahme nicht stören
      const rec = await startRecording();
      await wait(1500);
      const pcm = await rec.stop();
      window.t.vc.setMuted(false);
      const cancelled = await startRecording();
      cancelled.cancel();
      const nothing = await cancelled.stop();

      // 30-s-Grenze: die Zeitschaltuhr verkürzen
      const timeout = window.setTimeout;
      window.setTimeout = (fn, ms, ...rest) => timeout(fn, ms === 30000 ? 600 : ms, ...rest);
      const long = await startRecording();
      window.setTimeout = timeout;
      await wait(1500);
      const capped = await long.stop();

      const get = navigator.mediaDevices.getUserMedia;
      navigator.mediaDevices.getUserMedia = () => Promise.reject(new DOMException('x', 'NotAllowedError'));
      const error = await startRecording().then(() => '', (e) => e.message);
      navigator.mediaDevices.getUserMedia = get;
      return {
        type: pcm.constructor.name, length: pcm.length, loud: Math.max(...pcm), nothing: nothing.length,
        capped: capped.length, error, chat: window.t.vc.mic.getTracks()[0].readyState,
      };
    });
    assert.equal(res.type, 'Int16Array');
    assert.ok(res.length > 16000 && res.length < 32000, `Länge ${res.length}`);
    assert.ok(res.loud > 1000, `Aufnahme still: ${res.loud}`);
    assert.equal(res.nothing, 0);
    assert.ok(res.capped > 4000 && res.capped < 16000, `30-s-Grenze greift nicht: ${res.capped}`);
    assert.match(res.error, /Mikrofon-Zugriff verweigert/);
    assert.equal(res.chat, 'live');
    assert.ok(await heard(b, 'gm'), 'Sprach-Chat nach der Aufnahme still');
  });

  await test('NPC-Sprache und Soundboard: nacheinander, mit Filter, abbrechbar', async () => {
    const page = await open();
    const res = await page.evaluate(async (samples) => {
      const { audio } = await import('/js/audio/audio.js');
      const { playSpeech, stopSpeech } = await import('/js/audio/speech.js');
      const wait = (ms) => new Promise((r) => setTimeout(r, ms));
      const measure = async (ms) => {
        let max = 0;
        for (const end = performance.now() + ms; performance.now() < end; await wait(20)) max = Math.max(max, audio.level());
        return max;
      };
      const pcm = Int16Array.from(samples, (v) => Math.round(v * 32767));
      audio.unlock();
      audio.setVolume('master', 1);
      const out = {};

      const start = performance.now(), ends = [];
      const first = playSpeech(pcm, 24000).then(() => ends.push(performance.now() - start));
      const second = playSpeech(pcm.buffer, 24000, 'demon').then(() => ends.push(performance.now() - start));
      out.plain = await measure(700);
      await first;
      out.demon = await measure(700);
      await second;
      out.ends = ends;

      const long = playSpeech(pcm, 8000, 'cave'), queued = playSpeech(pcm, 8000);
      await wait(600);
      const stopAt = performance.now();
      stopSpeech();
      await Promise.all([long, queued]);
      out.stopMs = performance.now() - stopAt;
      await wait(400);
      out.stopped = await measure(400);

      audio.setVolume('master', 0);
      await wait(300);
      const quiet = playSpeech(pcm, 24000);
      out.muted = await measure(600);
      await quiet;
      audio.setVolume('master', 1);
      await wait(4500);

      let over = false;
      const file = audio.playFile('/__music.wav', 1).then(() => { over = true; });
      await wait(400);
      out.file = await measure(500);
      audio.stopAll();
      await file;
      out.over = over;
      await wait(300);
      out.fileStopped = await measure(300);
      audio.sfx('explosion');
      await wait(200);
      audio.stopAll();
      await wait(300);
      out.sfxStopped = await measure(400);
      await audio.playFile('/gibt-es-nicht.wav');
      await audio.playFile(null);
      return out;
    }, Array.from(speech(2).subarray(0, 24000)));

    for (const k of ['plain', 'demon', 'file']) assert.ok(res[k] > 0.02, `${k} nicht hörbar: ${res[k]}`);
    assert.ok(res.ends[0] > 900 && res.ends[1] > res.ends[0] + 900, `nicht nacheinander: ${res.ends}`);
    assert.ok(res.stopMs < 100, `stopSpeech wartet: ${res.stopMs}`);
    assert.equal(res.over, true);
    for (const k of ['stopped', 'muted', 'fileStopped', 'sfxStopped']) assert.ok(res[k] < 0.003, `${k}: ${res[k]}`);
    await page.context().close();
    pageErrors.splice(0, pageErrors.length, ...pageErrors.filter((m) => !m.includes('404'))); // die fehlende Datei ist gewollt
  });

  await test('keine Fehler in der Konsole', async () => assert.deepEqual(pageErrors, []));
} finally {
  await browser.close();
  signal.close?.();
  web.close();
  await rm(tmp, { recursive: true, force: true });
}

const failed = results.filter((ok) => !ok).length;
console.log(`\n${results.length - failed}/${results.length} Tests bestanden`);
process.exit(failed ? 1 : 0);
