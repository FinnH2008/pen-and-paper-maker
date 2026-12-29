// Ende-zu-Ende: Host und Spieler in zwei Browser-Kontexten über einen lokalen PeerJS-Server.
// Aufruf: node tests/e2e/net.mjs
import assert from 'node:assert/strict';
import { createServer } from 'node:http';
import { readFile } from 'node:fs/promises';
import { createRequire } from 'node:module';
import { execSync } from 'node:child_process';
import { dirname, join, normalize, extname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { PeerServer } from 'peer';

const root = join(dirname(fileURLToPath(import.meta.url)), '../..');

async function playwright() {
  try { return await import('playwright'); } catch {
    return createRequire(join(execSync('npm root -g').toString().trim(), 'x.js'))('playwright');
  }
}

const PAGE = `<!doctype html><meta charset="utf-8"><title>Netztest</title>
<script src="/js/lib/peerjs.min.js"></script>
<script type="module">
  import { Host } from '/js/net/host.js';
  import { Client } from '/js/net/client.js';
  import { makePeer } from '/js/net/peer.js';
  import * as db from '/js/store/db.js';
  import * as assets from '/js/store/assets.js';
  window.lib = { Host, Client, makePeer, db, assets };
</script>`;

const TYPES = { '.js': 'text/javascript', '.json': 'application/json', '.html': 'text/html' };
const web = createServer(async (req, res) => {
  const path = decodeURIComponent(new URL(req.url, 'http://x').pathname);
  const send = (type, body) => { res.writeHead(200, { 'content-type': type }); res.end(body); };
  if (path === '/net.html') return send('text/html; charset=utf-8', PAGE);
  const file = normalize(join(root, path));
  try {
    if (!file.startsWith(root)) throw new Error('außerhalb');
    send(TYPES[extname(file)] || 'application/octet-stream', await readFile(file));
  } catch { res.writeHead(404); res.end(); }
});

const freePort = () => new Promise((res) => {
  const s = createServer().listen(0, '127.0.0.1', () => { const { port } = s.address(); s.close(() => res(port)); });
});

const { chromium } = await playwright();
const signalPort = await freePort();
let signal;
await new Promise((res) => PeerServer({ port: signalPort, host: '127.0.0.1', path: '/' }, (s) => { signal = s; res(); }));
await new Promise((res) => web.listen(0, '127.0.0.1', res));
const url = `http://127.0.0.1:${web.address().port}/net.html?signal=127.0.0.1:${signalPort}`;
const browser = await chromium.launch({ args: ['--disable-features=WebRtcHideLocalIpsWithMdns'] });
const errors = [];

async function open() {
  const page = await (await browser.newContext()).newPage();
  page.on('pageerror', (e) => errors.push(e.message));
  await page.goto(url);
  await page.waitForFunction(() => window.lib && window.Peer);
  return page;
}

const step = (name) => console.log('✓ ' + name);
const wait = (page, fn, arg) => page.waitForFunction(fn, arg, { timeout: 20000 });

const joinAs = (page, name, password = 'sesam') => page.evaluate(({ name, password }) => {
  const { Client, assets } = window.lib;
  window.got = { states: [], events: [], status: [], assets: [], order: [], blobs: [] };
  window.client = new Client({
    code: 'TEST42',
    profile: { name, color: '#e5533d', secret: 'geheim-' + name, password },
    onState: (s, patch) => { got.state = s; got.states.push(patch ? 'patch' : 'full'); got.order.push('state'); },
    onEvent: (ev) => { got.events.push(ev); got.order.push('event'); },
    onStatus: (s) => got.status.push(s),
    onBlob: (meta, buf) => got.blobs.push({ meta, bytes: Array.from(new Uint8Array(buf)) }),
    onAsset: async (id, meta, buf) => { got.assets.push({ id, size: buf.byteLength }); await assets.receiveAsset(id, meta, buf); },
  });
  assets.setFetcher((id) => client.needAsset(id));
  client.start();
}, { name, password });

try {
  const host = await open();
  const made = await host.evaluate(async () => {
    const { Host, assets, db } = window.lib;
    const canvas = document.createElement('canvas');
    canvas.width = 3000; canvas.height = 1500;
    const g = canvas.getContext('2d');
    g.fillStyle = '#4aa8a0'; g.fillRect(0, 0, 3000, 1500);
    const png = await new Promise((r) => canvas.toBlob(r, 'image/png'));
    const img = await assets.importFile(new File([png], 'karte.png', { type: 'image/png' }));
    const noise = new Uint8Array(3 * 1024 * 1024 + 7);
    for (let i = 0; i < noise.length; i += 65536) crypto.getRandomValues(noise.subarray(i, i + 65536));
    const snd = await assets.importFile(new File([noise], 'lied.mp3', { type: 'audio/mpeg' }));
    const dim = await createImageBitmap(img.blob);

    window.S = { name: 'Testrunde', secret: 'GM-GEHEIM', log: {}, players: {}, bg: 'up:' + img.id };
    window.seen = { actors: [], left: [], status: [], blobs: [] };
    window.makeHost = () => new Host({
      code: 'TEST42', password: 'sesam',
      getState: () => S,
      viewFor: (s) => { const { secret, ...view } = s; return view; },
      onJoin: (p) => {
        const pid = 'p-' + p.name;
        S = { ...S, players: { ...S.players, [pid]: { name: p.name, online: true } } };
        return { pid };
      },
      onLeave: (pid) => seen.left.push(pid),
      onBlob: (pid, meta, buf) => {
        const b = new Uint8Array(buf);
        seen.blobs.push({ pid, meta, size: b.length, ok: b.every((v, i) => v === i % 251) });
        return meta.char === 'stumm' ? { error: 'Die Figur hört nicht.' } : undefined;
      },
      dispatch: (action, actor) => {
        seen.actors.push({ type: action.type, ...actor });
        if (action.type !== 'chat') return { error: 'Nicht erlaubt.' };
        const n = Object.keys(S.log).length;
        S = { ...S, log: { ...S.log, ['l' + n]: { text: action.text, from: actor.id } } };
        return { result: n };
      },
      onStatus: (s) => seen.status.push(s.state),
      readAsset: async (id) => {
        const a = await db.getAsset(id);
        return a && { meta: { kind: a.kind, name: a.name, type: a.type }, buffer: await a.blob.arrayBuffer() };
      },
    });
    window.host = makeHost();
    const ok = await host.start();
    return { ok, img: img.id, snd: snd.id, w: dim.width, h: dim.height, type: img.type, sndSize: snd.size };
  });
  assert.equal(made.ok, true);
  assert.deepEqual([made.w, made.h, made.type], [2048, 1024, 'image/webp']);
  step('Raum offen, Bild auf 2048 px WebP verkleinert');

  const player = await open();
  await joinAs(player, 'Ada');
  await wait(player, () => got.state && client.online);
  const first = await player.evaluate(() => ({ pid: client.pid, secret: 'secret' in got.state, name: got.state.name, kind: got.states[0] }));
  assert.deepEqual(first, { pid: 'p-Ada', secret: false, name: 'Testrunde', kind: 'full' });
  step('Beitritt mit Passwort, gefilterte Sicht vollständig erhalten');

  // Große Änderung mit Ersatzpaaren: wird in Teilstücke zerlegt.
  const long = 'Drache 🐉 '.repeat(30000);
  await host.evaluate((long) => { S = { ...S, story: { text: long } }; host.sync(); }, long);
  await wait(player, () => got.state.story);
  assert.equal(await player.evaluate(() => got.state.story.text), long);
  assert.equal(await player.evaluate(() => got.states.at(-1)), 'patch');
  step('Patch kommt an (auch groß)');

  await host.evaluate(() => { S = { ...S, flag: 1 }; host.event({ to: 'p-Ada', t: 'ping', x: 1 }); host.event({ to: 'gm', t: 'npc' }); });
  await wait(player, () => got.events.length);
  assert.deepEqual(await player.evaluate(() => [got.events.length, got.state.flag, got.order.slice(-2)]), [1, 1, ['state', 'event']]);
  step('Ereignis nach dem Zustand, GM-Ereignisse bleiben beim Host');

  const res = await player.evaluate(async () => [
    await client.send({ type: 'chat', text: 'Hallo', actor: { role: 'gm' }, role: 'gm' }),
    await client.send({ type: 'set', path: ['name'], value: 'x' }),
    await client.send({ type: 'chat', text: { toString: 1 }, deep: JSON.parse('['.repeat(40) + ']'.repeat(40)) }),
    got.state.log.l0,
  ]);
  assert.deepEqual(res, [{ result: 0 }, { error: 'Nicht erlaubt.' }, { error: 'Ungültige Aktion.' }, { text: 'Hallo', from: 'p-Ada' }]);
  assert.ok((await host.evaluate(() => seen.actors)).every((a) => a.role === 'player' && a.id === 'p-Ada'));
  step('Aktionen: Ergebnis, Fehler, Akteur kommt aus der Verbindung');

  const before = await player.evaluate((id) => window.lib.assets.artUrl('up:' + id), made.img);
  assert.equal(before, null);
  await player.evaluate((id) => window.lib.assets.assetUrl(id), made.snd);
  await wait(player, ([a, b]) => lib.assets.assetUrl(a) && lib.assets.assetUrl(b), [made.img, made.snd]);
  const same = await player.evaluate(async (id) => (await (await fetch(lib.assets.assetUrl(id))).blob()).size, made.snd);
  assert.equal(same, made.sndSize);
  await player.evaluate(() => client.needAsset('sha' + '0'.repeat(32)));
  await wait(player, () => client._assets.size === 0);
  step('Dateien werden geholt (3 MB in Stücken), fehlende gemeldet');

  const up = await player.evaluate(async () => {
    const pcm = Uint8Array.from({ length: 200001 }, (_, i) => i % 251);
    const meta = { kind: 'stt', char: 'wirt', private: true, extra: 'x' };
    return [
      await client.sendBlob(meta, pcm),
      await client.sendBlob({ ...meta, char: 'stumm' }, pcm.buffer),
      await client.sendBlob({ ...meta, kind: 'bild' }, pcm),
      await client.sendBlob(meta, new Uint8Array(1.5 * 1024 * 1024 + 1)),
    ];
  });
  assert.deepEqual(up, [{ ok: true }, { error: 'Die Figur hört nicht.' }, { error: 'Ungültige Aufnahme.' }, { error: 'Die Aufnahme ist zu groß.' }]);
  assert.deepEqual((await host.evaluate(() => seen.blobs))[0], { pid: 'p-Ada', meta: { kind: 'stt', char: 'wirt', private: true }, size: 200001, ok: true });
  assert.equal(await host.evaluate(() => seen.blobs.length), 2);
  step('Aufnahme geht an den Host (in Stücken), fremde Angaben werden abgewiesen');

  // Während eine Datei läuft, dürfen sich die Binärstücke nicht vermischen.
  await player.evaluate((id) => { got.assets.length = 0; client._assets.add(id); client._pump(); }, made.snd);
  await host.evaluate(async () => {
    await new Promise((r) => setTimeout(r, 20));
    const samples = Int16Array.from({ length: 60000 }, (_, i) => i % 1000);
    await host.sendBlob('all', { kind: 'speech', char: 'wirt', fx: '', sampleRate: 22050 }, samples);
    await host.sendBlob('p-Ada', { kind: 'speech', char: 'nur-ada' }, new Uint8Array([1, 2, 3]).buffer);
    await host.sendBlob('p-Niemand', { kind: 'speech' }, new Uint8Array([9]).buffer);
  });
  await wait(player, () => got.blobs.length >= 2 && got.assets.length === 1);
  const down = await player.evaluate(() => {
    const [a, b] = got.blobs, s = new Int16Array(Uint8Array.from(a.bytes).buffer);
    return [got.blobs.length, a.meta.sampleRate, s.length, s.every((v, i) => v === i % 1000), b.meta.char, b.bytes, got.assets[0].size];
  });
  assert.deepEqual(down, [2, 22050, 60000, true, 'nur-ada', [1, 2, 3], made.sndSize]);
  step('Stimme geht an alle oder eine Person, auch neben einer laufenden Datei');

  const spam = await player.evaluate(async () => {
    const out = [];
    for (let i = 0; i < 12; i++) out.push(await client.sendBlob({ kind: 'stt', char: 'wirt' }, new Uint8Array(1)));
    return [out.filter((r) => r.error?.startsWith('Zu viele')).length, client.online];
  });
  assert.ok(spam[0] >= 5 && spam[1] === true, String(spam));
  step(`Uploads sind ratenbegrenzt (${spam[0]} von 12 abgewiesen)`);

  const wrong = await open();
  await joinAs(wrong, 'Eve', 'falsch');
  await wait(wrong, () => got.status.some((s) => s.state === 'denied'));
  assert.deepEqual(await wrong.evaluate(() => [got.status.at(-1).text, got.state, client.stopped]), ['Falsches Passwort.', undefined, true]);
  step('Falsches Passwort wird abgelehnt');

  // Bösartige Verbindungen: andere Serialisierung und Datenmüll.
  const bad = await wrong.evaluate(async () => {
    const peer = lib.makePeer();
    await new Promise((r) => peer.on('open', r));
    const attempt = (serialization, payload) => new Promise((resolve) => {
      const conn = peer.connect('pnpm-room-TEST42', { serialization, reliable: true });
      let got = false;
      conn.on('data', () => { got = true; });
      conn.on('open', () => { if (payload !== undefined) conn.send(payload); });
      conn.on('close', () => resolve(got ? 'daten' : 'zu'));
      setTimeout(() => resolve(got ? 'daten' : 'still'), 8000);
    });
    const out = [await attempt('binary', { t: 'hello' }), await attempt('raw', 'kein json'), await attempt('raw', new ArrayBuffer(10))];
    peer.destroy();
    return out;
  });
  assert.ok(bad.every((r) => r !== 'daten'), String(bad));
  assert.equal(await host.evaluate(() => host.conns.size), 1);
  step(`Fremde Formate werden abgewiesen (${bad.join(', ')})`);

  const flood = await player.evaluate(async () => {
    const all = await Promise.all(Array.from({ length: 200 }, () => client.send({ type: 'nope' })));
    return all.filter((r) => r.error?.startsWith('Zu viele')).length;
  });
  assert.ok(flood > 50, String(flood));
  step(`Ratenbegrenzung greift (${flood} von 200 abgewiesen)`);

  await host.evaluate(() => { for (const c of host.conns) host._close(c); });
  await wait(player, () => got.status.some((s) => s.state === 'reconnecting'));
  await wait(player, () => client.online);
  step('Wiederverbindung nach Abbruch');

  await host.evaluate(() => host.stop());
  await wait(player, () => !client.online);
  await host.evaluate(async () => { S = { ...S, name: 'Zweiter Abend' }; window.host = makeHost(); await host.start(); });
  await wait(player, () => client.online && got.state.name === 'Zweiter Abend');
  step('Wiederverbindung nach Neustart des Hosts');

  const second = await open();
  await joinAs(second, 'Ada');
  await wait(player, () => got.status.at(-1).state === 'replaced');
  await wait(second, () => client.online);
  step('Zweites Fenster ersetzt das erste');

  await host.evaluate(() => host.kick('p-Ada'));
  await wait(second, () => got.status.at(-1).state === 'kicked');
  await second.waitForTimeout(1500);
  assert.equal(await second.evaluate(() => client.stopped && !client.online), true);
  assert.equal(await host.evaluate(() => host.conns.size), 0);
  step('Rauswurf ohne Neuverbindung');

  // Speicher, Symbole, Export/Import.
  const store = await host.evaluate(async (img) => {
    const { assets, db } = lib;
    const campaign = { v: 1, id: 'c1', name: 'Sicherung', created: 1, updated: 2, players: { p: { id: 'p', secret: 's', online: true } },
      chars: { a: { art: 'up:' + img, color: '#fff' }, b: { art: 'javascript:alert(1)', color: 'red;x:y' } },
      scenes: { s1: { w: 500, h: 3, rows: [] } }, scene: 's1' };
    await db.saveCampaign(campaign);
    const list = await db.listCampaigns();
    const blob = await assets.exportCampaign(campaign);
    await db.deleteAsset(img);
    const back = await assets.importCampaign(new File([blob], 'x.json'));
    const hits = await assets.searchIcons('schwert', { limit: 5 });
    const dragons = await assets.searchIcons('drache', { set: 'em' });
    const wave = await assets.searchIcons('waving hand', { set: 'em', tone: 'dark' });
    const icon = await new Promise((res) => {
      const tick = () => assets.artImage('gi:crossed-swords', '#e5533d');
      assets.onAssets(() => tick() && res(tick().naturalWidth));
      if (tick()) res(tick().naturalWidth);
    });
    let rejected = '';
    try { await assets.importCampaign(new File(['{"a":1}'], 'x.json')); } catch (e) { rejected = e.message; }
    return {
      list: list[0].name, newId: back.id !== 'c1', w: back.scenes.s1.w, art: back.chars.b.art, color: back.chars.b.color,
      restored: !!(await db.getAsset(img)), hits, dragons: dragons.items, wave: wave.items, icon, rejected: !!rejected,
      tx: assets.artUrl('tx:AB', '#123456').slice(0, 14),
    };
  }, made.img);
  assert.deepEqual([store.list, store.newId, store.w, store.art, store.color, store.restored, store.rejected, store.icon, store.tx],
    ['Sicherung', true, 80, '', '#5b9bd5', true, true, 256, 'data:image/png']);
  assert.ok(store.hits.total > 20 && store.hits.items.every((a) => /^(gi|em):/.test(a)), JSON.stringify(store.hits));
  assert.ok(store.dragons.includes('em:dragon'), String(store.dragons));
  assert.deepEqual(store.wave, ['em:waving-hand-dark']);
  step(`Speichern, Export/Import, Symbolsuche (schwert: ${store.hits.items.join(', ')})`);

  assert.deepEqual(errors, []);
  console.log('Netztest bestanden.');
} finally {
  await browser.close();
  web.close();
  signal.close?.();
}
process.exit(0);
