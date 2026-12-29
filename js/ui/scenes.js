// Reiter „Szenen“ (nur Spielleitung): Szenen verwalten, Aussehen, Material und ausgewählte Figuren.
import { html, Btn, Icon, Field, Toggle, Slider, ColorPick, Draft, ArtPicker, Tabs, openMenu, confirmBox, promptBox, cx } from './common.js';
import { useUI } from '../app.js';
import { newScene, fitRows, MAX_MAP } from '../core/state.js';
import { uid, clamp } from '../core/util.js';
import { TERRAIN } from '../data/terrain.js';
import { artImage } from '../store/assets.js';
import { loadStyles, Thumb, missingHeroes, placeHeroes } from './scenes-util.js';
import Material, { dropSupport } from './scenes-material.js';
import TokenEditor from './scenes-token.js';
import { openGenerator } from './scenes-generator.js';

loadStyles();

const TINTS = [['day', 'Tag'], ['dusk', 'Abendrot'], ['night', 'Nacht'], ['cave', 'Höhlendunkel'], ['blood', 'Blutrot'], ['toxic', 'Giftgrün'], ['neon', 'Neonlicht']];
const WEATHER = [['none', 'Klar'], ['rain', 'Regen'], ['storm', 'Gewitter'], ['snow', 'Schnee'], ['fog', 'Dunst'], ['embers', 'Funkenflug'], ['leaves', 'Laubtreiben'], ['stars', 'Sternenfunkeln']];

/* ───── Szenenliste ───── */

async function createScene(app) {
  const name = await promptBox('Neue Szene', { label: 'Name', value: `Szene ${Object.keys(app.state.scenes).length + 1}`, ok: 'Anlegen' });
  if (!name?.trim()) return;
  const scene = newScene({ name: name.trim() });
  await app.dispatch('set', { path: ['scenes', scene.id], value: scene });
  app.set('viewScene', scene.id);
}

async function copyScene(app, scene) {
  const copy = structuredClone(scene);
  const renew = (coll, prefix) => Object.fromEntries(Object.values(coll || {}).map((x) => { const id = uid(prefix); return [id, { ...x, id }]; }));
  Object.assign(copy, { id: uid('s'), name: `${scene.name} (Kopie)`, tokens: renew(copy.tokens, 't'), draws: renew(copy.draws, 'd') });
  await app.dispatch('set', { path: ['scenes', copy.id], value: copy });
  app.set('viewScene', copy.id);
}

async function renameScene(app, scene) {
  const name = await promptBox('Szene umbenennen', { label: 'Name', value: scene.name, ok: 'Umbenennen' });
  if (name?.trim()) app.dispatch('set', { path: ['scenes', scene.id, 'name'], value: name.trim().slice(0, 100) });
}

async function deleteScene(app, scene) {
  if (!(await confirmBox(`„${scene.name}“ mit allem darauf löschen?`, { ok: 'Löschen', danger: true }))) return;
  if (app.ui.viewScene === scene.id) app.set('viewScene', '');
  app.dispatch('del', { path: ['scenes', scene.id] });
}

function activate(app, id) {
  app.dispatch('scene.activate', { id });
  app.set('viewScene', '');
}

function SceneList({ app }) {
  const s = app.state, list = Object.values(s.scenes);
  const menu = (e, scene) => {
    const r = e.currentTarget.getBoundingClientRect();
    openMenu(r.left, r.bottom + 4, [
      { title: scene.name },
      { label: 'Die Runde hierher holen', icon: 'flying-flag', disabled: scene.id === s.scene, onClick: () => activate(app, scene.id) },
      { label: 'Umbenennen', icon: 'quill-ink', onClick: () => renameScene(app, scene) },
      { label: 'Kopieren', icon: 'two-shadows', onClick: () => copyScene(app, scene) },
      '-',
      { label: 'Löschen', icon: 'trash-can', danger: true, disabled: list.length < 2, onClick: () => deleteScene(app, scene) },
    ]);
  };
  const heroes = missingHeroes(s, app.scene);
  return html`<div class="sc-actions">
      <${Btn} small icon="treasure-map" kind="primary" onClick=${() => openGenerator(app)}>Karte erzeugen<//>
      <${Btn} small onClick=${() => createScene(app)}>+ Leere Szene<//>
    </div>
    ${heroes.length > 0 && html`<${Btn} small icon="meeple" class="sc-wide" onClick=${() => placeHeroes(app)}>Helden auf diese Karte stellen (${heroes.length})<//>`}
    <ul class="sc-list">${list.map((scene) => {
      const active = scene.id === s.scene, viewing = scene.id === app.sceneId;
      return html`<li key=${scene.id} class=${cx(viewing && 'on')} data-scene=${scene.id}>
        <button type="button" class="sc-open" aria-current=${viewing ? 'true' : null} title="Ansehen und vorbereiten" onClick=${() => app.set('viewScene', active ? '' : scene.id)}>
          <${Thumb} scene=${scene}/>
          <span class="sc-name"><strong>${scene.name}</strong><small>${scene.w}×${scene.h}${viewing && !active ? ' · du bereitest vor' : ''}</small>
            ${active && html`<em><${Icon} name="flying-flag"/> Die Runde ist hier</em>`}</span></button>
        ${!active && html`<${Btn} small icon="flying-flag" title=${`Alle zu „${scene.name}“ holen`} onClick=${() => activate(app, scene.id)}/>`}
        <${Btn} small kind="ghost" icon="hamburger-menu" title=${'Mehr zu ' + scene.name} aria-haspopup="menu" onClick=${(e) => menu(e, scene)}/>
      </li>`;
    })}</ul>`;
}

/* ───── Aussehen der Szene ───── */

function resize(app, scene, w, h) {
  w = clamp(Math.round(w) || scene.w, 5, MAX_MAP); h = clamp(Math.round(h) || scene.h, 5, MAX_MAP);
  if (w === scene.w && h === scene.h) return;
  const p = (...k) => ['scenes', scene.id, ...k];
  const actions = [
    { type: 'set', path: p('w'), value: w }, { type: 'set', path: p('h'), value: h },
    { type: 'set', path: p('rows'), value: fitRows(scene.rows, w, h, scene.bg?.art ? '.' : 'g', (c) => Object.hasOwn(TERRAIN, c)) },
    { type: 'set', path: p('fog', 'rows'), value: fitRows(scene.fog?.rows, w, h, '0', (c) => c === '1') },
    { type: 'tokens.move', scene: scene.id, moves: Object.fromEntries(Object.values(scene.tokens).map((t) => [t.id, [Math.min(t.x, w - 0.5), Math.min(t.y, h - 0.5)]])) },
  ];
  // Ein Bild, das die Karte genau ausgefüllt hat, wächst mit.
  if (scene.bg.w === scene.w && scene.bg.h === scene.h) actions.push({ type: 'merge', path: p('bg'), value: { w, h } });
  app.dispatch('batch', { actions });
}

const round2 = (n) => Math.round(n * 100) / 100;

function setBackground(app, scene, art) {
  // Unberührtes Gelände (überall dasselbe) würde das Bild verdecken.
  const uniform = art && !scene.bg.art && new Set(scene.rows.join('')).size === 1;
  const actions = [{ type: 'set', path: ['scenes', scene.id, 'bg', 'art'], value: art }];
  if (uniform) actions.push({ type: 'set', path: ['scenes', scene.id, 'rows'], value: fitRows([], scene.w, scene.h, '.') });
  app.dispatch('batch', { actions });
}

/** Kartenhöhe ans Seitenverhältnis des Bildes anpassen und das Bild deckend legen. */
function fitToImage(app, scene) {
  const img = artImage(scene.bg.art);
  const iw = img?.naturalWidth || img?.width, ih = img?.naturalHeight || img?.height;
  if (!iw || !ih) return;
  let w = scene.w, h = Math.round((w * ih) / iw);
  if (h > MAX_MAP) { h = MAX_MAP; w = Math.round((h * iw) / ih); }
  resize(app, scene, w, h);
  app.dispatch('merge', { path: ['scenes', scene.id, 'bg'], value: { x: 0, y: 0, w: round2(w), h: round2(h) } });
}

const Num = ({ label, value, onSave, id, step = 1 }) => html`<${Field} label=${label}>
  <${Draft} key=${id} type="number" step=${step} value=${value} delay=${900} class="small" onSave=${(v) => Number.isFinite(v) && onSave(v)}/><//>`;

const Select = ({ label, value, items, onChange }) => html`<${Field} label=${label}>
  <select class="input small" value=${value} onChange=${(e) => onChange(e.currentTarget.value)}>${items.map(([v, n]) => html`<option value=${v}>${n}</option>`)}</select><//>`;

function Look({ app }) {
  const scene = app.scene, id = scene.id;
  const path = (...k) => ['scenes', id, ...k];
  const set = (k, value) => app.dispatch('set', { path: path(...k), value });
  const bg = scene.bg, grid = scene.grid;
  return html`<div class="sc-look" key=${id}>
    <${Field} label="Name der Szene"><${Draft} key=${id} value=${scene.name} maxLength="100" class="small" onSave=${(v) => v.trim() && set(['name'], v.trim())}/><//>
    <div class="sc-two">
      <${Select} label="Tönung" value=${scene.tint} items=${TINTS} onChange=${(v) => set(['tint'], v)}/>
      <${Select} label="Wetter" value=${scene.weather} items=${WEATHER} onChange=${(v) => set(['weather'], v)}/>
    </div>
    <div class="sc-two">
      <${Num} label="Breite (Felder)" id=${id + 'w'} value=${scene.w} onSave=${(v) => resize(app, app.scene, v, app.scene.h)}/>
      <${Num} label="Höhe (Felder)" id=${id + 'h'} value=${scene.h} onSave=${(v) => resize(app, app.scene, app.scene.w, v)}/>
    </div>

    <details open><summary>Nebel</summary>
      <${Select} label="Nebel in dieser Szene" value=${scene.fog.mode} items=${[['off', 'Aus'], ['manual', 'Von Hand aufdecken'], ['auto', 'Automatisch nach Sicht']]} onChange=${(v) => set(['fog', 'mode'], v)}/>
      ${scene.fog.mode !== 'off' && html`<div class="row wrap">
        <${Btn} small onClick=${() => app.dispatch('fog.all', { scene: id, on: true })}>Alles aufdecken<//>
        <${Btn} small onClick=${() => app.dispatch('fog.all', { scene: id, on: false })}>Alles verdecken<//>
        <${Btn} small icon="fog" onClick=${() => app.set('tool', { id: 'fog', mode: 'reveal', size: 3, shape: 'brush' })}>Nebelpinsel<//></div>`}
    </details>

    <details open=${!!bg.art}><summary>Hintergrundbild</summary>
      <div class="row">
        <${ArtPicker} value=${bg.art} kinds=${['up', 'url']} size=${64} label="Hintergrundbild wählen" onChange=${(art) => setBackground(app, app.scene, art)}/>
        <p class="hint">${bg.art ? 'Das Bild liegt unter dem Gelände.' : 'Eigene Battlemap hochladen oder verlinken.'}</p></div>
      ${bg.art && html`<div class="row wrap">
          <${Btn} small onClick=${() => fitToImage(app, app.scene)}>Karte ans Bild anpassen<//>
          <${Btn} small onClick=${() => app.dispatch('merge', { path: path('bg'), value: { x: 0, y: 0, w: scene.w, h: scene.h } })}>Auf Karte strecken<//>
          <${Btn} small onClick=${async () => { if (await confirmBox('Alles gemalte Gelände dieser Szene entfernen, damit nur das Bild zu sehen ist?', { ok: 'Entfernen', danger: true })) set(['rows'], fitRows([], scene.w, scene.h, '.')); }}>Gelände entfernen<//>
          <${Btn} small kind="ghost" icon="trash-can" onClick=${() => setBackground(app, app.scene, '')}>Bild entfernen<//></div>
        <div class="sc-four">${[['x', 'Links'], ['y', 'Oben'], ['w', 'Breite'], ['h', 'Höhe']].map(([k, n]) => html`<${Num} key=${k} label=${n} step="0.1" id=${id + 'bg' + k} value=${bg[k]} onSave=${(v) => set(['bg', k], v)}/>`)}</div>`}
    </details>

    <details><summary>Raster</summary>
      <${Toggle} label="Raster anzeigen" checked=${grid.on} onChange=${(v) => set(['grid', 'on'], v)}/>
      <${Slider} label="Deckkraft" value=${grid.alpha} min=${0} max=${1} step=${0.05} onInput=${(v) => set(['grid', 'alpha'], v)}/>
      <${ColorPick} value=${grid.color} label="Rasterfarbe" colors=${['#000000', '#ffffff', '#c99a4b', '#63b3aa', '#e0664d']} onChange=${(v) => set(['grid', 'color'], v)}/>
      <div class="sc-two">
        <${Num} label="Ein Feld ist" step="0.5" id=${id + 'gs'} value=${grid.size} onSave=${(v) => set(['grid', 'size'], Math.max(0, v))}/>
        <${Field} label="Einheit"><${Draft} key=${id + 'gu'} value=${grid.unit} maxLength="12" class="small" onSave=${(v) => set(['grid', 'unit'], v.trim())}/><//>
      </div>
    </details>
  </div>`;
}

/* ───── Reiter ───── */

export default function Scenes({ app }) {
  const [sub, setSub] = useUI('scenesSub', 'list');
  const [selection] = useUI('selection', []);
  const count = selection.filter((id) => app.scene?.tokens?.[id]).length;
  if (!app.scene) return null;
  const tabs = [{ id: 'list', name: 'Szenen' }, { id: 'look', name: 'Aussehen' }, { id: 'material', name: 'Material' }, { id: 'token', name: 'Auswahl', badge: count || '' }];
  return html`<div class="scenes">
    <${Tabs} tabs=${tabs} value=${sub} onChange=${setSub} label="Szenenbereiche" class="sc-tabs"/>
    ${sub === 'list' && html`<${SceneList} app=${app}/>`}
    ${sub === 'look' && html`<${Look} app=${app}/>`}
    ${sub === 'material' && html`<${Material} app=${app}/>`}
    ${sub === 'token' && html`<${TokenEditor} app=${app}/>`}
  </div>`;
}

export function init(app) {
  const openProps = () => { app.set('scenesSub', 'token'); app.set('tab', 'scenes'); app.set('sideOpen', true); };
  const items = ({ x, y, token }) => {
    if (token) return [{ label: 'Eigenschaften', icon: 'cog', onClick: openProps }];
    return missingHeroes(app.state, app.scene).length ? [{ label: 'Helden hierher stellen', icon: 'meeple', onClick: () => placeHeroes(app, { x, y }) }] : [];
  };
  app.contextItems.add(items);
  // Wer im Szenen-Reiter eine Figur anklickt, will meist ihre Eigenschaften sehen (nicht beim Platzieren aus „Material“).
  const off = app.watch('selection', () => {
    if (app.ui.tab === 'scenes' && app.ui.selection?.length && (app.ui.scenesSub || 'list') !== 'material') app.set('scenesSub', 'token');
  });
  const offDrop = dropSupport(app);
  return () => { app.contextItems.delete(items); off(); offDrop(); };
}
