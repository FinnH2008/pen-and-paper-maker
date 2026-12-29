// Ein ganzer Abend im echten Browser: Spielleitung und zwei Mitspieler spielen das Beispielabenteuer.
// Aufruf: node tests/e2e/spiel.mjs        Bildschirmfotos: SHOTS=<Ordner> (sonst im Temp-Ordner)
// Die lokale KI der Windows-App wird durch ein nachgebautes window.__TAURI__ ersetzt.
import assert from 'node:assert/strict';
import { createServer } from 'node:net';
import { createRequire } from 'node:module';
import { execSync } from 'node:child_process';
import { mkdir } from 'node:fs/promises';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { PeerServer } from 'peer';
import { serve } from '../../tools/serve.mjs';

async function playwright() {
  try { return await import('playwright'); } catch {
    return createRequire(join(execSync('npm root -g').toString().trim(), 'x.js'))('playwright');
  }
}

const freePort = () => new Promise((res) => {
  const s = createServer().listen(0, '127.0.0.1', () => { const { port } = s.address(); s.close(() => res(port)); });
});

/** Läuft im Browser der Spielleitung: tut so, als wäre es die Windows-App. */
function fakeTauri() {
  const calls = [];
  const tone = () => {
    const pcm = new Uint8Array(new Int16Array(4410).map((_, i) => Math.sin(i / 8) * 6000).buffer);
    return btoa(String.fromCharCode(...pcm));
  };
  let loaded = null;
  const speech = (id, kind, name) => ({ id, kind, name, sizeGb: 0.3, license: 'MIT', desc: 'Zum Testen.', downloaded: true, partialBytes: 0, recommended: true });
  const answers = {
    ai_specs: () => ({ os: 'windows', cpu: 'Testprozessor', cores: 8, ramGb: 16, gpus: [], diskFreeGb: 100, backend: 'cpu' }),
    ai_models: () => [{ id: 'probe', name: 'Probemodell', tier: 2, sizeGb: 2.5, minRamGb: 8, minVramGb: 0, ctx: 8192, license: 'Apache 2.0', desc: 'Zum Testen.', downloaded: true, partialBytes: 0, recommended: true, fits: 'cpu' }],
    speech_models: () => [speech('stt', 'stt', 'Zuhören (Test)'), speech('tts', 'tts', 'Sprechen (Test)')],
    tts_voices: () => [{ id: 'anna', name: 'Anna', gender: 'f' }, { id: 'otto', name: 'Otto', gender: 'm' }],
    ai_status: () => ({ loaded, busy: false, backend: 'cpu' }),
    ai_load: ({ id }) => { loaded = id; return { gpuLayers: 0, ctx: 8192 }; },
    ai_unload: () => { loaded = null; },
    ai_stop: () => {},
    ai_generate: ({ req }) => (req.messages[0].content.startsWith('Du führst das Gedächtnis') || req.maxTokens === 260
      ? 'Die Fremden haben versprochen, Lene zu suchen.'
      : 'Bitte, findet meine Lene! Sie ist barfuß hinaus ins Moor.'),
    tts_speak: () => ({ sampleRate: 22050, pcm: tone() }),
    stt_transcribe: () => ({ text: 'Wann hast du Lene zuletzt gesehen?' }),
  };
  window.__aiCalls = calls;
  window.__TAURI__ = {
    core: { invoke: async (cmd, args) => { calls.push({ cmd, args }); if (!answers[cmd]) throw new Error('Unbekannter Befehl ' + cmd); return answers[cmd](args || {}); } },
    event: { listen: async () => () => {} },
  };
}

const shots = process.env.SHOTS || join(tmpdir(), 'pnp-shots');
await mkdir(shots, { recursive: true });

const { chromium } = await playwright();
const web = await serve({ port: 0 });
const signalPort = await freePort();
let signal;
await new Promise((res) => PeerServer({ port: signalPort, host: '127.0.0.1', path: '/' }, (s) => { signal = s; res(); }));
const base = `http://127.0.0.1:${web.address().port}/?signal=127.0.0.1:${signalPort}`;
const browser = await chromium.launch({
  args: ['--disable-features=WebRtcHideLocalIpsWithMdns', '--use-fake-device-for-media-stream', '--use-fake-ui-for-media-stream', '--autoplay-policy=no-user-gesture-required'],
});

const errors = [];
function watch(page, who) {
  page.on('pageerror', (e) => errors.push(`${who}: ${e.stack || e.message}`));
  page.on('console', (m) => { if (m.type() === 'error') errors.push(`${who}: ${m.text()} ${m.location().url || ''}`); });
}

async function open(who, { tauri = false, width = 1280, height = 800 } = {}) {
  const context = await browser.newContext({ viewport: { width, height }, permissions: ['microphone'], locale: 'de-DE' });
  if (tauri) await context.addInitScript(fakeTauri);
  context.on('page', (p) => watch(p, who + ' (Fenster)'));
  const page = await context.newPage();
  page.setDefaultTimeout(15000);
  return page;
}

let current = 'Start';
const step = (name) => { current = name; console.log('✓ ' + name); };
const wait = (page, fn, arg) => page.waitForFunction(fn, arg, { timeout: 20000 });
const shot = (page, name) => page.screenshot({ path: join(shots, name + '.png') });
const tab = async (page, id) => {
  const t = page.locator(`.side-head [data-tab="${id}"]`);
  if ((await t.getAttribute('aria-selected')) !== 'true' || await page.locator('.side.closed').count()) await t.click();
};
const button = (scope, name) => scope.getByRole('button', { name, exact: true });

/** Bildschirmkoordinaten einer Kartenposition. */
const onMap = (page, x, y) => page.evaluate(([x, y]) => {
  const p = window.pnpm.map.toScreen(x, y), r = window.pnpm.map.cv.getBoundingClientRect();
  return { x: r.left + p.x, y: r.top + p.y };
}, [x, y]);
const tokenOf = (page, char) => page.evaluate((char) => Object.values(window.pnpm.scene.tokens).find((t) => t.char === char), char);

/** Figur anklicken und mit den Pfeiltasten um ein Feld bewegen (erste freie Richtung). */
async function walk(page, char) {
  await page.locator('.throw').waitFor({ state: 'detached' });   // Würfel liegen mitten auf der Karte
  const before = await tokenOf(page, char);
  await page.evaluate((t) => window.pnpm.map.focus(t.x, t.y), before);
  await page.waitForTimeout(700);
  const at = await onMap(page, before.x, before.y);
  await page.mouse.click(at.x, at.y);
  await wait(page, (id) => window.pnpm.ui.selection?.includes(id), before.id);
  for (const key of ['ArrowRight', 'ArrowDown', 'ArrowLeft', 'ArrowUp']) {
    const free = await page.evaluate(async ([id, key]) => {
      const { canWalk } = await import('/js/core/vision.js');
      const t = window.pnpm.scene.tokens[id];
      const [dx, dy] = { ArrowRight: [1, 0], ArrowDown: [0, 1], ArrowLeft: [-1, 0], ArrowUp: [0, -1] }[key];
      const taken = Object.values(window.pnpm.scene.tokens).some((o) => o.id !== id && Math.hypot(o.x - t.x - dx, o.y - t.y - dy) < 0.6);
      return !taken && canWalk(window.pnpm.scene, t, { x: t.x + dx, y: t.y + dy });
    }, [before.id, key]);
    if (!free) continue;
    await page.keyboard.press(key);
    await wait(page, ([id, x, y]) => { const t = window.pnpm.scene.tokens[id]; return t.x !== x || t.y !== y; }, [before.id, before.x, before.y]);
    return { before, after: await tokenOf(page, char) };
  }
  throw new Error(`${char} steht rundum eingebaut.`);
}

/** Figur mit der Maus so weit nach vorn ziehen, wie der Weg frei ist. */
async function drag(page, char) {
  const t = await tokenOf(page, char);
  const to = await page.evaluate(async (t) => {
    const { canWalk } = await import('/js/core/vision.js');
    const scene = window.pnpm.scene, taken = Object.values(scene.tokens).filter((o) => o.id !== t.id);
    let best = null;
    for (let x = 0.5; x < scene.w; x++) {
      for (let y = 0.5; y < scene.h; y++) {
        const d = Math.hypot(x - t.x, y - t.y);
        if (d <= 8 && x > t.x && (!best || d > best.d) && canWalk(scene, t, { x, y }) && !taken.some((o) => Math.hypot(o.x - x, o.y - y) < 1)) best = { x, y, d };
      }
    }
    window.pnpm.map.focus(t.x + 3, t.y);
    return best;
  }, t);
  assert.ok(to, 'Kein freier Weg nach vorn');
  await page.waitForTimeout(700);
  const a = await onMap(page, t.x, t.y), b = await onMap(page, to.x, to.y);
  await page.mouse.move(a.x, a.y);
  await page.mouse.down();
  await page.mouse.move(b.x, b.y, { steps: 8 });
  await page.mouse.up();
  await wait(page, ([id, x, y]) => { const o = window.pnpm.scene.tokens[id]; return o.x !== x || o.y !== y; }, [t.id, t.x, t.y]);
}

let gm, ada, ben;
try {
  /* ───── Tisch öffnen ───── */
  gm = await open('SL', { tauri: true, width: 1440, height: 900 });
  watch(gm, 'SL');
  await gm.goto(base);
  await gm.waitForTimeout(1000);   // Symbole laden nach
  await shot(gm, '01-start');
  await button(gm, 'Beispielabenteuer').click();
  await wait(gm, () => window.pnpm.role === 'gm' && window.pnpm.status.state === 'online' && window.pnpm.map?.scene);
  const code = await gm.evaluate(() => window.pnpm.code);
  step(`Beispielabenteuer geöffnet, Raum ${code}`);

  const join_ = async (who, name) => {
    const page = await open(who);
    watch(page, who);
    await page.goto(`${base}&raum=${code}`);
    await page.locator('input[name=player]').fill(name);
    if (who === 'Ada') await shot(page, '02-einladung');
    await button(page, 'Am Tisch Platz nehmen').click();
    await wait(page, () => window.pnpm.state && window.pnpm.status.state === 'online' && window.pnpm.map?.scene);
    return page;
  };
  ada = await join_('Ada', 'Ada');
  ben = await join_('Ben', 'Ben');
  await wait(gm, () => Object.values(window.pnpm.state.players).filter((p) => p.online).length === 2);
  step('Zwei Mitspieler sitzen am Tisch');

  /* ───── Figuren ───── */
  for (const [page, id, name] of [[ada, 'rika', 'Rika Falk'], [ben, 'jost', 'Jost Eisenfaust']]) {
    await tab(page, 'chars');
    await page.locator(`.char-row[data-char="${id}"]`).getByRole('button', { name: 'Übernehmen' }).click();
    await wait(page, (id) => window.pnpm.state.chars[id].owners?.[window.pnpm.me], id);
    await page.locator('.sheet-head').waitFor();   // der Bogen öffnet sich von selbst
    assert.equal(await page.locator('.sheet-name').inputValue(), name);
  }
  await shot(ada, '03-bogen');
  step('Figuren übernommen, Bogen geöffnet');

  /* ───── Story mit Abstimmung ───── */
  await tab(gm, 'story');
  await button(gm, 'Abenteuer beginnen').click();
  await gm.getByText('Story-Karte den Spielern zeigen').click();
  for (const page of [ada, ben]) await page.locator('.story-card').waitFor();
  await shot(ada, '04-storykarte');
  await ada.locator('.story-card .sc-choice').first().click();
  await ben.locator('.story-card .sc-choice').first().click();
  await wait(gm, () => Object.keys(window.pnpm.state.story.votes).length === 2);
  await shot(gm, '05-abstimmung');
  await gm.locator('.st-choice').first().getByRole('button', { name: 'Wählen' }).click();
  await wait(ada, () => window.pnpm.state.story.card?.id === 'hedda');
  step('Story gestartet, beide stimmen ab, Spielleitung entscheidet');

  /* ───── Handout ───── */
  // Das Handout „Lenes Zeichnung“ geht beim Betreten von selbst an alle.
  for (const page of [ada, ben]) {
    await page.locator('.modal .handout').waitFor();
    if (page === ada) await shot(ada, '06-handout');
    await page.keyboard.press('Escape');
    await page.locator('.modal').waitFor({ state: 'detached' });
    await button(page, 'Einklappen').click();
  }
  await gm.locator('.st-tabs [data-tab=handouts]').click();
  await gm.getByTitle('Allen zeigen: Das Lied der Wäscherinnen').click();
  await ben.locator('.modal .handout').waitFor();
  await ben.keyboard.press('Escape');
  await ada.locator('.modal .handout').waitFor();
  await ada.keyboard.press('Escape');
  await gm.locator('.st-tabs [data-tab=story]').click();
  step('Handouts erscheinen bei allen');

  /* ───── Bewegen und würfeln ───── */
  const { after } = await walk(ada, 'rika');
  await wait(gm, (t) => { const o = window.pnpm.state.scenes.krug.tokens[t.id]; return o.x === t.x && o.y === t.y; }, after);
  step('Ada bewegt ihre Figur mit den Pfeiltasten');

  await tab(ada, 'chat');
  await ada.locator('.quick-roll').first().click();
  for (const page of [gm, ben]) await wait(page, () => Object.values(window.pnpm.state.log).some((e) => e.type === 'roll' && e.name === 'Ada'));
  await ben.locator('.throw').waitFor();
  await shot(ben, '07-wurf');
  await ada.locator('#chat-input').fill('Ich nehme das Glöckchen an mich.');
  await ada.keyboard.press('Enter');
  await wait(gm, () => Object.values(window.pnpm.state.log).some((e) => e.text === 'Ich nehme das Glöckchen an mich.'));
  step('Würfeln und Chat kommen bei allen an');

  /* ───── Szenenwechsel, Nebel, Kampf ───── */
  await tab(gm, 'story');
  await gm.locator('.st-choice', { hasText: 'ins Moor' }).getByRole('button', { name: 'Wählen' }).click();
  for (const page of [ada, ben]) await wait(page, () => window.pnpm.state.scene === 'moor' && window.pnpm.map.scene?.id === 'moor');
  await ada.locator('.topbar small', { hasText: 'Krähenmoor' }).waitFor();
  const seen = () => ada.evaluate(() => window.pnpm.scene.fog.rows.join('').split('1').length - 1);
  const before = await seen();
  assert.ok(before > 0 && before < 34 * 24, `Nebel: ${before} Felder sichtbar`);
  const hidden = await ada.evaluate(() => Object.values(window.pnpm.scene.tokens).filter((t) => t.name?.startsWith('Moorg')).length);
  assert.equal(hidden, 0, 'Versteckte Gegner dürfen nicht beim Spieler ankommen');
  await ada.locator('.story-card:not(.min)').waitFor();
  await walk(ada, 'rika');
  await ada.locator('.story-card.min').waitFor();   // Griff auf die Karte klappt die Story-Karte ein
  await drag(ada, 'rika');
  await wait(ada, (n) => window.pnpm.scene.fog.rows.join('').split('1').length - 1 > n, before);
  await shot(ada, '08-nebel');
  await shot(gm, '09-moor-sl');
  step(`Szenenwechsel ins Moor, Nebel deckt sich auf (${before} → ${await seen()} Felder)`);

  await tab(gm, 'combat');
  await button(gm, 'Alle auf der Karte').click();
  await button(gm, 'Kampf beginnen').click();
  for (const [page, name] of [[ada, 'Rika Falk'], [ben, 'Jost Eisenfaust']]) {
    await page.locator('.combat-bar').getByRole('button', { name: `Initiative: ${name}` }).click();
  }
  await wait(gm, () => Object.values(window.pnpm.state.combat.list).filter((e) => ['rika', 'jost'].includes(e.char)).every((e) => e.init !== null));
  const fehlt = gm.getByRole('button', { name: /Fehlende Initiative/ });
  if (await fehlt.count()) await fehlt.click();
  await gm.locator('.next-turn').click();
  await gm.evaluate(() => {
    const e = Object.values(window.pnpm.state.combat.list).find((x) => x.char === 'rika');
    return window.pnpm.dispatch('set', { path: ['combat', 'turn'], value: e.id });
  });
  await tab(ada, 'combat');
  await shot(ada, '10-kampf');
  await shot(gm, '11-kampf-sl');
  await ada.locator('.end-turn').click();
  await wait(gm, () => window.pnpm.state.combat.list[window.pnpm.state.combat.turn]?.char !== 'rika');
  await button(gm, 'Kampf beenden').click();
  await gm.locator('.modal').getByRole('button', { name: 'Beenden' }).click();
  await wait(ada, () => !window.pnpm.state.combat.on);
  step('Kampf: Initiative, Züge, Ende');

  /* ───── Soundboard ───── */
  await ada.evaluate(() => { window.heard = []; window.pnpm.on('*', (ev) => window.heard.push(ev.t)); });
  await tab(gm, 'soundboard');
  await gm.locator('.snd-pad').first().click();
  await wait(ada, () => window.heard.includes('sfx'));
  await tab(gm, 'chat');
  await gm.locator('.topbar').click({ position: { x: 5, y: 5 } });
  await ada.evaluate(() => { window.heard.length = 0; });
  await gm.keyboard.press('2');
  await wait(ada, () => window.heard.includes('sfx'));
  await tab(gm, 'soundboard');
  await shot(gm, '12-soundboard');
  await button(gm, 'Alles stoppen').click();
  await wait(ada, () => window.heard.includes('soundstop'));
  step('Soundboard: Taste, Zifferntaste und Stopp wirken bei den Spielern');

  /* ───── Sprach-Chat und Verhexen ───── */
  for (const page of [gm, ada, ben]) {
    await tab(page, 'voice');
    await button(page, 'Sprach-Chat beitreten').click();
    await wait(page, () => window.pnpm.voice.joined);
  }
  for (const page of [gm, ada, ben]) await wait(page, () => Object.keys(window.pnpm.state.vc || {}).length === 3);
  await wait(ada, () => window.pnpm.voice.chat.peers?.size !== 0);
  const adaId = await ada.evaluate(() => window.pnpm.me);
  await gm.getByRole('combobox', { name: 'Stimme von Ada verzaubern' }).selectOption('hex');
  await ada.locator('.snd-banner', { hasText: 'verzaubert' }).waitFor();
  await wait(ben, (id) => window.pnpm.state.voiceFx?.[id] === 'hex', adaId);
  await shot(ada, '13-verhext');
  await shot(gm, '14-stimmen-sl');
  await gm.getByRole('combobox', { name: 'Stimme von Ada verzaubern' }).selectOption('');
  await ada.locator('.snd-banner').waitFor({ state: 'detached' });
  step('Sprach-Chat zu dritt, Verhexen und wieder lösen');

  /* ───── Gespräch mit einer Figur (nachgebaute KI) ───── */
  await tab(gm, 'ai');
  await gm.locator('.ai-tabs [data-tab=models]').click();
  await gm.locator('[data-model=probe]').getByRole('button', { name: 'Starten' }).click();
  await gm.locator('[data-model=probe].on').waitFor();
  await gm.locator('.ai-tabs [data-tab=figures]').click();

  await tab(ada, 'npc');
  await ada.getByRole('radio', { name: 'Hedda Brandt' }).click();
  const say = async (text) => {
    const n = await ada.locator('.ai-history li.npc').count();
    await ada.getByRole('textbox', { name: 'Zu Hedda Brandt sagen' }).fill(text);
    await ada.keyboard.press('Enter');
    await wait(ada, (n) => document.querySelectorAll('.ai-history li.npc').length > n, n);
  };
  await ada.evaluate(() => { window.heard = []; window.pnpm.on('*', (ev) => window.heard.push(ev.t)); });
  await say('Wo ist deine Tochter?');
  await wait(ada, () => window.heard.includes('speech'));
  await shot(ada, '15-reden');
  step('Spieler schreibt mit Hedda, die Antwort kommt als Text und Stimme');

  // Sprechen mit gedrückter Taste
  const n = await ada.locator('.ai-history li.npc').count();
  const talk = ada.locator('.ai-talk');
  await talk.scrollIntoViewIfNeeded();
  await talk.hover();
  await ada.mouse.down();
  await ada.locator('.ai-talk.rec').waitFor();
  await ada.waitForTimeout(800);
  await ada.mouse.up();
  await wait(ada, (n) => document.querySelectorAll('.ai-history li.npc').length > n, n);
  await ada.getByText('Wann hast du Lene zuletzt gesehen?').first().waitFor();
  step('Gedrückt halten und sprechen wird verstanden und beantwortet');

  const undoable = await gm.evaluate(() => window.pnpm.canUndo);
  assert.equal(undoable, true);
  for (let i = 0; i < 4; i++) await say(`Erzähl uns mehr (${i + 1}).`);
  await wait(gm, () => window.pnpm.state.chars.hedda.ai.memory.includes('versprochen'));
  await gm.evaluate(() => window.pnpm.undo());
  assert.ok(await gm.evaluate(() => window.pnpm.state.chars.hedda.ai.memory.includes('versprochen')), 'Rückgängig darf das Gedächtnis nicht löschen');
  await gm.evaluate(() => window.pnpm.redo());
  await shot(gm, '16-ki-sl');
  step('Hedda merkt sich das Gespräch, Rückgängig lässt das Gedächtnis in Ruhe');

  /* ───── Szenenwechsel über den Szenen-Reiter ───── */
  await tab(gm, 'scenes');
  await shot(gm, '17-szenen');
  await gm.evaluate(() => window.pnpm.set('viewScene', 'gruft'));
  await gm.locator('.banner').getByRole('button', { name: 'Alle hierher holen' }).click();
  for (const page of [ada, ben]) await wait(page, () => window.pnpm.state.scene === 'gruft' && window.pnpm.map.scene?.id === 'gruft');
  step('Spielleitung holt alle in die Kapelle');

  /* ───── Zweiter Bildschirm ───── */
  const popup = gm.waitForEvent('popup');
  await gm.locator('[data-windows]').click();
  await gm.getByRole('menuitem', { name: /Spielerbildschirm/ }).click();
  const tv = await popup;
  await tv.locator('.screen canvas').waitFor();
  await wait(tv, () => window.pnpm.state?.scene === 'gruft');
  await tv.waitForTimeout(800);
  assert.equal(await tv.evaluate(() => Object.values(window.pnpm.state.chars).some((c) => c.ai || c.gm)), false);
  // Der aufgedeckte Raum füllt den Bildschirm, statt klein in einer Ecke zu liegen.
  await wait(tv, async () => {
    const { revealedBox } = await import('/js/windows.js');
    return !!revealedBox(window.pnpm.scene);
  });
  await shot(tv, '18-spielerbildschirm');
  await tv.close();
  step('Spielerbildschirm zeigt nur, was alle sehen dürfen');

  /* ───── Neu laden ───── */
  await ada.reload();
  await wait(ada, (id) => window.pnpm.me === id && window.pnpm.status.state === 'online' && window.pnpm.state?.scene === 'gruft', adaId);
  assert.equal(await ada.evaluate(() => !!window.pnpm.state.chars.rika.owners?.[window.pnpm.me]), true);
  await wait(ada, () => window.pnpm.map?.scene?.id === 'gruft');
  step('Ada lädt neu und behält ihre Figur');

  await gm.reload();
  await wait(gm, () => window.pnpm.role === 'gm' && window.pnpm.status.state === 'online' && window.pnpm.state.scene === 'gruft');
  assert.equal(await gm.evaluate(() => window.pnpm.code), code);
  assert.ok(await gm.evaluate(() => window.pnpm.state.chars.hedda.ai.memory.includes('versprochen')));
  for (const page of [ada, ben]) await wait(page, () => window.pnpm.status.state === 'online');
  await wait(gm, () => Object.values(window.pnpm.state.players).filter((p) => p.online).length === 2);
  await tab(ben, 'chat');
  await ben.locator('#chat-input').fill('Seid ihr noch da?');
  await ben.keyboard.press('Enter');
  await wait(gm, () => Object.values(window.pnpm.state.log).some((e) => e.text === 'Seid ihr noch da?'));
  await shot(gm, '19-nach-neuladen');
  step('Spielleitung lädt neu: Kampagne da, alle wieder verbunden');

  /* ───── Handy ───── */
  await ben.setViewportSize({ width: 390, height: 780 });
  await ben.waitForTimeout(500);
  await shot(ben, '20-handy');
  await tab(ben, 'chars');
  await shot(ben, '21-handy-figuren');
  step('Handy-Ansicht');

  assert.deepEqual(errors, []);
  console.log(`Spielabend bestanden. Bildschirmfotos: ${shots}`);
} catch (e) {
  console.error(`✘ Nach „${current}“: ${e.stack || e}`);
  for (const [name, page] of [['sl', gm], ['ada', ada], ['ben', ben]]) if (page) await shot(page, 'fehler-' + name).catch(() => {});
  if (errors.length) console.error(errors.join('\n'));
  process.exitCode = 1;
} finally {
  await browser.close();
  web.closeAllConnections?.();
  web.close();
  signal.close?.();
}
process.exit();
