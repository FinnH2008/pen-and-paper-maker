// Kartengenerator mit Vorschau (core/mapgen.js).
import { html, useState, useEffect, useRef, useMemo, useAssets, Btn, Field, Toggle, openModal, confirmBox, cx } from './common.js';
import { GENERATORS, generateMap } from '../core/mapgen.js';
import { newScene, newToken } from '../core/state.js';
import { uid } from '../core/util.js';
import { artImage } from '../store/assets.js';
import { paintTerrain } from '../map/textures.js';
import { heroTokens, missingHeroes } from './scenes-util.js';

const SIZES = [['s', 'Klein', 24, 18], ['m', 'Mittel', 36, 26], ['l', 'Groß', 52, 38], ['xl', 'Riesig', 72, 56]];
const FILL = [[0, 'Leer'], [0.5, 'Sparsam'], [1, 'Normal'], [1.7, 'Voll']];
const newSeed = () => String(Math.floor(Math.random() * 1e6));

function Preview({ map }) {
  const ref = useRef(null);
  const [tick, setTick] = useState(0);
  useAssets();
  const res = Math.max(map.w, map.h) > 48 ? 16 : 24;
  const terrain = useMemo(() => {
    const cv = document.createElement('canvas');
    cv.width = map.w * res; cv.height = map.h * res;
    paintTerrain(cv.getContext('2d'), map.rows, 0, 0, map.w, map.h, res);
    return cv;
  }, [map]);
  useEffect(() => {
    const cv = ref.current;
    cv.width = terrain.width; cv.height = terrain.height;
    const g = cv.getContext('2d');
    g.drawImage(terrain, 0, 0);
    let missing = false;
    for (const t of map.tokens) {
      const img = artImage(t.art, t.color), d = t.size * res;
      if (!img) { missing = true; continue; }
      g.save();
      g.translate(t.x * res, t.y * res);
      g.rotate((t.rot * Math.PI) / 180);
      g.shadowColor = '#000c'; g.shadowBlur = res / 5;
      g.drawImage(img, -d / 2, -d / 2, d, d);
      g.restore();
    }
    // Falls ein Ladeereignis schon vorbei ist, kurz darauf noch einmal zeichnen.
    if (missing && tick < 10) { const timer = setTimeout(() => setTick(tick + 1), 250); return () => clearTimeout(timer); }
  });
  return html`<canvas class="gen-preview" ref=${ref} role="img" aria-label="Vorschau der Karte"></canvas>`;
}

function Generator({ app, close }) {
  const [form, setForm] = useState(() => ({ type: 'dungeon', theme: 'crypt', size: 'm', fill: 1, seed: newSeed(), name: '', fog: false, heroes: true, ...app.get('genForm', {}) }));
  const patch = (p) => { const next = { ...form, ...p }; setForm(next); app.ui.genForm = { ...next, name: '' }; };
  const gen = GENERATORS.find((g) => g.id === form.type) || GENERATORS[0];
  const theme = gen.themes.find((t) => t.id === form.theme) || gen.themes[0];
  const [, , w, h] = SIZES.find((s) => s[0] === form.size) || SIZES[1];
  const map = useMemo(() => generateMap({ type: gen.id, theme: theme.id, w, h, seed: form.seed, fill: form.fill }), [gen.id, theme.id, w, h, form.seed, form.fill]);
  const name = form.name.trim() || theme.name;
  const tokens = () => map.tokens.map((t) => newToken({ ...t, id: uid('t') }));
  const coll = (list) => Object.fromEntries(list.map((t) => [t.id, t]));

  const create = async () => {
    const scene = newScene({ name, w: map.w, h: map.h, rows: map.rows, tint: map.tint, weather: map.weather, tokens: coll(tokens()), fog: { mode: form.fog ? 'auto' : 'off' } });
    if (form.heroes) Object.assign(scene.tokens, coll(heroTokens(app.state, scene, map.spawn)));
    const r = await app.dispatch('set', { path: ['scenes', scene.id], value: scene });
    if (r.error) return;
    app.set('viewScene', scene.id);
    close();
    setTimeout(() => app.map?.fit(), 60);
  };
  const replace = async () => {
    const old = app.scene;
    if (!(await confirmBox(`Gelände, Objekte und Zeichnungen von „${old.name}“ werden ersetzt. Helden bleiben.`, { title: 'Szene ersetzen?', ok: 'Ersetzen', danger: true }))) return;
    const heroes = Object.values(old.tokens).filter((t) => app.state.chars[t.char]?.kind === 'pc');
    const scene = newScene({ id: old.id, name: form.name.trim() || old.name, w: map.w, h: map.h, rows: map.rows, tint: map.tint, weather: map.weather, grid: old.grid, tokens: coll(tokens()), fog: { mode: form.fog ? 'auto' : old.fog.mode } });
    // Helden an den neuen Startpunkt setzen; fehlende auf Wunsch dazu.
    const state = form.heroes ? app.state : { chars: Object.fromEntries(heroes.map((t) => [t.char, app.state.chars[t.char]])) };
    const placed = heroTokens(state, scene, map.spawn);
    for (const t of placed) { const kept = heroes.find((o) => o.char === t.char); Object.assign(scene.tokens, coll([kept ? { ...kept, x: t.x, y: t.y } : t])); }
    const r = await app.dispatch('set', { path: ['scenes', old.id], value: scene });
    if (r.error) return;
    close();
    setTimeout(() => app.map?.fit(), 60);
  };

  return html`<div class="gen">
    <div class="gen-form">
      <${Field} label="Art der Karte"><select class="input small" data-gen="type" value=${gen.id} onChange=${(e) => patch({ type: e.currentTarget.value, theme: '' })}>
        ${GENERATORS.map((g) => html`<option value=${g.id}>${g.name}</option>`)}</select><//>
      <${Field} label="Thema"><select class="input small" data-gen="theme" value=${theme.id} onChange=${(e) => patch({ theme: e.currentTarget.value })}>
        ${gen.themes.map((t) => html`<option value=${t.id}>${t.name}</option>`)}</select><//>
      <${Field} label="Größe"><select class="input small" data-gen="size" value=${form.size} onChange=${(e) => patch({ size: e.currentTarget.value })}>
        ${SIZES.map(([id, n, sw, sh]) => html`<option value=${id}>${n} (${sw}×${sh})</option>`)}</select><//>
      <${Field} label="Ausstattung"><select class="input small" value=${form.fill} onChange=${(e) => patch({ fill: +e.currentTarget.value })}>
        ${FILL.map(([v, n]) => html`<option value=${v}>${n}</option>`)}</select><//>
      <${Field} label="Startwert (Seed)" group><div class="row">
        <input class="input small grow" aria-label="Seed" data-gen="seed" value=${form.seed} maxlength="40" onChange=${(e) => patch({ seed: e.currentTarget.value.trim() || newSeed() })}/>
        <${Btn} small icon="rolling-dices" title="Neue Karte würfeln" onClick=${() => patch({ seed: newSeed() })}/></div><//>
      <${Field} label="Name"><input class="input small" maxlength="100" placeholder=${theme.name} value=${form.name} onInput=${(e) => setForm({ ...form, name: e.currentTarget.value })}/><//>
      <${Toggle} label="Nebel: automatisch nach Sicht" checked=${form.fog} onChange=${(fog) => patch({ fog })}/>
      ${Object.values(app.state.chars).some((c) => c.kind === 'pc') && html`<${Toggle} label="Helden am Start aufstellen" checked=${form.heroes} onChange=${(heroes) => patch({ heroes })}/>`}
    </div>
    <div class="gen-view">
      <${Preview} map=${map}/>
      <p class="hint">${gen.desc} ${map.rooms.length > 0 ? `${map.rooms.length} ${map.rooms.length === 1 ? 'Bereich' : 'Bereiche'}, ` : ''}${map.tokens.length} Objekte.</p>
    </div>
    <div class="row end wrap">
      <${Btn} icon="rolling-dices" onClick=${() => patch({ seed: newSeed() })}>Neu würfeln<//>
      <${Btn} onClick=${replace}>Diese Szene ersetzen<//>
      <${Btn} kind="primary" icon="treasure-map" onClick=${create}>Als neue Szene<//>
    </div>
  </div>`;
}

export const openGenerator = (app) => openModal((close) => html`<${Generator} app=${app} close=${close}/>`, { title: 'Karte erzeugen', wide: true, class: 'gen-modal' });
