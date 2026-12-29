// Material: Vorlagen, Symbolsuche (deutsch) und eigene Uploads – per Klick (Stempel) oder Ziehen auf die Karte.
import { html, useState, useEffect, useRef, useAssets, Btn, Art, Icon, ColorPick, Tabs, pickFile, confirmBox, promptBox, openMenu, toast, cx, COLORS } from './common.js';
import { useUI } from '../app.js';
import { searchIcons, iconCats, importFile, assetUrl } from '../store/assets.js';
import { listAssets, putAsset, deleteAsset } from '../store/db.js';
import { newToken } from '../core/state.js';
import { uid } from '../core/util.js';

const DRAG = 'application/x-pnp-stamp';
const AUDIO = 'audio/*,.mp3,.ogg,.wav,.m4a,.flac';

/* Vorlagen: [art, Name, Farbe, Größe, Licht] */
const M = (art, name, color = '', size = 1, light = 0) => ({ art, name, color, size, light });
const PRESETS = [
  ['Gegner', 'token', [M('gi:goblin-head', 'Goblin', '#7cb342'), M('gi:orc-head', 'Ork', '#558b2f'), M('gi:skeleton', 'Skelett', '#cfc9b4'), M('gi:shambling-zombie', 'Zombie', '#8a9a6a'),
    M('gi:wolf-head', 'Wolf', '#8d8d93'), M('gi:spider-face', 'Riesenspinne', '#6a4a7a', 2), M('em:rat', 'Ratte', '#8a7a6a', 0.5), M('gi:snake', 'Schlange', '#8bc34a'),
    M('gi:bear-head', 'Bär', '#8d6748', 2), M('gi:troll', 'Troll', '#5f8f6a', 2), M('gi:slime', 'Schleim', '#66d9a0'), M('gi:ghost', 'Geist', '#cfe8f0'),
    M('gi:vampire-dracula', 'Vampir', '#b0303a'), M('gi:daemon-skull', 'Dämon', '#d8432f', 2), M('gi:wyvern', 'Lindwurm', '#b5652f', 3), M('gi:dragon-head', 'Drache', '#d8432f', 4),
    M('gi:hooded-assassin', 'Meuchler', '#6b5b95'), M('gi:pirate-captain', 'Pirat', '#c0563b'), M('gi:alien-stare', 'Alien', '#7ee06a'), M('gi:robot-golem', 'Roboter', '#8fb4c8', 2)]],
  ['Leute', 'token', [M('gi:hooded-figure', 'Fremde Gestalt', '#7f8c8d'), M('gi:wizard-face', 'Zauberkundige', '#7e57c2'), M('gi:farmer', 'Bauersleute', '#a1887f'), M('gi:old-king', 'König', '#d4a017'),
    M('gi:queen-crown', 'Königin', '#c2185b'), M('gi:monk-face', 'Mönch', '#a1704a'), M('gi:nurse-female', 'Heilerin', '#e57373'), M('gi:person', 'Person', '#5b9bd5'),
    M('em:horse', 'Pferd', '#a1704a', 2), M('em:dog', 'Hund', '#c49a6c', 0.5), M('em:cat', 'Katze', '#9e9e9e', 0.5), M('em:chicken', 'Huhn', '#e0e0e0', 0.5)]],
  ['Einrichtung', 'prop', [M('gi:round-table', 'Tisch', '#e6b374', 1.25), M('gi:wooden-chair', 'Stuhl', '#d9a063', 0.75), M('gi:bed', 'Bett', '#c25648', 1.15), M('gi:bookshelf', 'Regal', '#d39a5e'),
    M('gi:barrel', 'Fass', '#c98c52', 0.85), M('gi:wooden-crate', 'Kiste', '#c29456', 0.82), M('gi:stone-throne', 'Thron', '#d4ab4e', 1.3), M('gi:anvil', 'Amboss', '#8d979e', 0.8),
    M('gi:cauldron', 'Kessel', '#6d767d', 0.85), M('gi:sofa', 'Sofa', '#7a94c0', 1.2), M('gi:desk', 'Schreibtisch', '#a8845c'), M('gi:ladder', 'Leiter', '#b8905c'),
    M('gi:star-altar', 'Altar', '#d6cfbd', 1.5, 2), M('gi:sarcophagus', 'Sarkophag', '#c2b99f', 1.2)]],
  ['Schätze', 'prop', [M('gi:chest', 'Truhe', '#d29c46', 0.8), M('gi:locked-chest', 'Verschlossene Truhe', '#c99a3e', 0.82), M('gi:open-treasure-chest', 'Schatztruhe', '#f0c64a'),
    M('gi:coins-pile', 'Münzhaufen', '#f4cf52', 0.7), M('gi:key', 'Schlüssel', '#e8c45c', 0.5), M('gi:round-potion', 'Trank', '#e070c0', 0.5), M('gi:scroll-unfurled', 'Schriftrolle', '#e6d8b5', 0.6),
    M('gi:gem-pendant', 'Amulett', '#5ad1c8', 0.5), M('gi:crown', 'Krone', '#f4cf52', 0.6)]],
  ['Licht', 'prop', [M('gi:torch', 'Fackel', '#ffb347', 0.62, 4), M('gi:candles', 'Kerzen', '#f6dc92', 0.6, 3), M('gi:candle-holder', 'Kerzenleuchter', '#f0d080', 0.7, 3),
    M('gi:fire-bowl', 'Feuerschale', '#ff9a3c', 0.9, 5), M('gi:campfire', 'Lagerfeuer', '#ff8a2a', 1.15, 6), M('gi:lantern-flame', 'Laterne', '#f4d27a', 0.7, 5), M('gi:street-light', 'Straßenlaterne', '#f4e2a8', 1, 5)]],
  ['Draußen', 'prop', [M('em:deciduous-tree', 'Laubbaum', '', 1.8), M('em:evergreen-tree', 'Tanne', '', 1.8), M('em:palm-tree', 'Palme', '', 1.9), M('gi:berry-bush', 'Strauch', '#639a4c', 0.9),
    M('em:rock', 'Felsbrocken', '', 0.85), M('gi:log', 'Baumstamm', '#a8743f', 1.1), M('gi:mushrooms-cluster', 'Pilze', '#9ff0b4', 0.8), M('gi:crystal-cluster', 'Kristalle', '#8ef0f8', 0.95, 3),
    M('gi:camping-tent', 'Zelt', '#d8b274', 1.8), M('gi:well', 'Brunnen', '#b9b4a8', 1.6), M('gi:old-wagon', 'Karren', '#a8743f', 1.6), M('gi:sailboat', 'Boot', '#c49a68', 2),
    M('gi:tombstone', 'Grabstein', '#aeb4b0', 0.75), M('em:automobile', 'Auto', '', 1.6)]],
  ['Gefahren', 'prop', [M('gi:wolf-trap', 'Falle', '#c4ced6', 0.8), M('gi:spikes', 'Stacheln', '#aab4ba'), M('gi:land-mine', 'Mine', '#8d989e', 0.6), M('gi:poison-bottle', 'Gift', '#9ccc3c', 0.5),
    M('gi:cobweb', 'Spinnweben', '#cfd4d4'), M('gi:crossed-bones', 'Gebeine', '#e4dac0', 0.55), M('gi:magic-portal', 'Portal', '#b388ff', 2, 3), M('em:fire', 'Feuer', '', 1, 4)]],
  ['Zukunft', 'prop', [M('gi:server-rack', 'Serverschrank', '#9fb6c4', 0.9), M('gi:reactor', 'Reaktor', '#6ef4ff', 2, 6), M('gi:cryo-chamber', 'Kryokapsel', '#b4e8f8', 1.1, 1.5),
    M('gi:console-controller', 'Konsole', '#6ef0c8', 0.85, 1.5), M('gi:alien-egg', 'Alien-Ei', '#c89adc', 0.8), M('gi:rocket-thruster', 'Triebwerk', '#7ef4ff', 1.6, 3)]],
];

const EM_CATS = {
  'Animals & Nature': 'Tiere & Natur', 'People & Body': 'Leute', Objects: 'Gegenstände', 'Food & Drink': 'Essen & Trinken', 'Travel & Places': 'Orte & Reisen',
  Activities: 'Freizeit', 'Smileys & Emotion': 'Gesichter', Symbols: 'Zeichen', Flags: 'Flaggen',
};
const SIZES = [[0.5, 'Winzig'], [1, 'Normal'], [2, 'Groß'], [3, 'Riesig'], [4, 'Gewaltig']];

/* ───── Stempel und Ziehen ───── */

/** Kartenfigur aus einem Material-Eintrag. Objekte aus Vorlagen behalten Größe, Licht und Farbe. */
function stampOf(app, entry) {
  const o = app.get('stampOpts', {});
  const layer = o.layer || entry.layer || 'prop';
  const color = entry.color || (entry.art.startsWith('gi:') || layer === 'token' ? o.color || '#d9dfe0' : '');
  return { layer, art: entry.art, name: entry.name || '', color, size: o.size || entry.size || 1, light: entry.light || 0, hidden: !!o.hidden };
}

const useStamp = (app, entry) => () => app.set('tool', { id: 'stamp', token: stampOf(app, entry) });

/** Macht die Karte zum Ablageziel. Gibt die Aufräumfunktion zurück. */
export function dropSupport(app) {
  const onMap = (e) => app.map && e.target === app.map.cv && e.dataTransfer?.types.includes(DRAG);
  const over = (e) => { if (onMap(e)) { e.preventDefault(); e.dataTransfer.dropEffect = 'copy'; } };
  const drop = (e) => {
    if (!onMap(e)) return;
    e.preventDefault();
    let data;
    try { data = JSON.parse(e.dataTransfer.getData(DRAG)); } catch { return; }
    const id = uid('t'), token = newToken({ ...data, id });
    const at = app.map.screenToCell(e.clientX, e.clientY);
    Object.assign(token, app.map.snap(token, at.x, at.y, e.altKey));
    app.dispatch('set', { path: ['scenes', app.sceneId, 'tokens', id], value: token });
  };
  document.addEventListener('dragover', over);
  document.addEventListener('drop', drop);
  return () => { document.removeEventListener('dragover', over); document.removeEventListener('drop', drop); };
}

function Tile({ app, entry, active, onMenu, label }) {
  return html`<button type="button" class=${cx('sc-tile', active && 'on', label && 'named')} draggable="true" title=${entry.name || entry.art.slice(3)}
    aria-label=${entry.name || entry.art.slice(3)} data-art=${entry.art} onClick=${useStamp(app, entry)}
    onDragStart=${(e) => { e.dataTransfer.setData(DRAG, JSON.stringify(stampOf(app, entry))); e.dataTransfer.effectAllowed = 'copy'; }}
    onContextMenu=${onMenu && ((e) => { e.preventDefault(); onMenu(e.clientX, e.clientY); })}>
    <${Art} art=${entry.art} color=${entry.color || (entry.art.startsWith('gi:') ? app.get('stampOpts', {}).color || '#d9dfe0' : '')} name=${entry.name} size=${34}/>
    ${label && html`<span>${entry.name}</span>`}</button>`;
}

/* ───── Vorlagen und Suche ───── */

function Presets({ app, current }) {
  const [group, setGroup] = useUI('presetGroup', 'Gegner');
  const [, layer, list] = PRESETS.find((p) => p[0] === group) || PRESETS[0];
  return html`<div class="sc-chips">${PRESETS.map(([name]) => html`<button type="button" key=${name} class=${cx('sc-chip', name === group && 'on')} aria-pressed=${String(name === group)} onClick=${() => setGroup(name)}>${name}</button>`)}</div>
    <div class="sc-grid named">${list.map((m) => html`<${Tile} key=${m.art + m.name} app=${app} entry=${{ ...m, layer }} active=${current === m.art} label/>`)}</div>`;
}

function Search({ app, current }) {
  const [q, setQ] = useUI('matQuery', '');
  const [set, setSet] = useUI('matSet', '');
  const [cat, setCat] = useUI('matCat', '');
  const [cats, setCats] = useState([]);
  const [limit, setLimit] = useState(60);
  const [res, setRes] = useState({ total: 0, items: [] });
  useEffect(() => { iconCats().then(setCats, () => {}); }, []);
  useEffect(() => {
    let live = true;
    searchIcons(q, { set: set || undefined, cat: cat || undefined, limit }).then((r) => live && setRes(r), () => live && setRes({ total: 0, items: [], error: true }));
    return () => { live = false; };
  }, [q, set, cat, limit]);
  const word = q.trim().replace(/^\p{L}/u, (c) => c.toUpperCase());
  return html`<input class="input small" type="search" placeholder="Suchen, z. B. Drache oder Schlüssel" aria-label="Symbole suchen" value=${q}
      onInput=${(e) => { setQ(e.currentTarget.value); setLimit(60); }}/>
    <div class="sc-two">
      <select class="input small" aria-label="Stil" value=${set} onChange=${(e) => { setSet(e.currentTarget.value); if (e.currentTarget.value === 'gi') setCat(''); setLimit(60); }}>
        <option value="">Alle Stile</option><option value="gi">Einfarbig</option><option value="em">Bunt</option></select>
      <select class="input small" aria-label="Kategorie" value=${cat} disabled=${set === 'gi'} onChange=${(e) => { setCat(e.currentTarget.value); setLimit(60); }}>
        <option value="">Alle Kategorien</option>${cats.map((c) => html`<option value=${c}>${EM_CATS[c] || c}</option>`)}</select>
    </div>
    <div class="sc-grid">${res.items.map((art) => html`<${Tile} key=${art} app=${app} entry=${{ art, name: word }} active=${current === art}/>`)}</div>
    ${!res.items.length && html`<p class="hint">${res.error ? 'Die Symbole konnten nicht geladen werden.' : 'Nichts gefunden.'}</p>`}
    ${res.total > res.items.length && html`<${Btn} small onClick=${() => setLimit(limit + 120)}>Mehr zeigen (${res.total - res.items.length})<//>`}`;
}

/* ───── Eigene Uploads ───── */

let player = null; // Vorhören nur bei der Spielleitung
function preview(app, id, redraw) {
  const same = player?.id === id;
  player?.el.pause();
  player = null;
  const url = assetUrl(id);
  if (!same && url) {
    const el = new Audio(url);
    el.volume = app.volume('master');
    el.onended = () => { player = null; redraw(); };
    el.play().catch(() => toast('Diese Datei lässt sich nicht abspielen.', { kind: 'error' }));
    player = { id, el };
  }
  redraw();
}

const baseName = (name) => name.replace(/\.[^.]+$/, '');

function Uploads({ app, current }) {
  const [list, setList] = useState(null);
  const [, tick] = useState(0);
  const alive = useRef(true);
  useAssets();
  const load = () => listAssets().then((all) => alive.current && setList(all.filter((a) => a.own !== false).sort((a, b) => b.created - a.created)), () => alive.current && setList([]));
  useEffect(() => { alive.current = true; load(); return () => { alive.current = false; player?.el.pause(); player = null; }; }, []);
  const redraw = () => alive.current && tick((n) => n + 1);
  const add = async (files) => {
    for (const f of files) try { await importFile(f); } catch (e) { toast(`${f.name}: ${e.message}`, { kind: 'error' }); }
    load();
  };
  const rename = async (a) => {
    const name = await promptBox('Umbenennen', { label: 'Name', value: a.name, ok: 'Speichern' });
    if (name?.trim()) { await putAsset({ ...a, name: name.trim().slice(0, 120) }); load(); }
  };
  const remove = async (a) => {
    const used = JSON.stringify(app.state).includes(a.id);
    if (!(await confirmBox(used ? `„${a.name}“ wird in dieser Kampagne noch benutzt. Trotzdem löschen?` : `„${a.name}“ löschen?`, { ok: 'Löschen', danger: true }))) return;
    if (player?.id === a.id) preview(app, a.id, redraw);
    await deleteAsset(a.id);
    load();
  };
  const common = (a) => [{ label: 'Umbenennen', icon: 'quill-ink', onClick: () => rename(a) }, { label: 'Datei löschen', icon: 'trash-can', danger: true, onClick: () => remove(a) }];
  const imageMenu = (a) => (x, y) => openMenu(x, y, [
    { title: a.name },
    { label: 'Als Hintergrundbild', icon: 'treasure-map', onClick: () => app.dispatch('set', { path: ['scenes', app.sceneId, 'bg', 'art'], value: 'up:' + a.id }) },
    ...common(a),
  ]);
  const toBoard = (a) => {
    const id = uid('b');
    app.dispatch('set', { path: ['board', id], value: { id, name: baseName(a.name).slice(0, 80), icon: 'gi:drum', sfx: '', asset: a.id, vol: 1, n: Object.keys(app.state.board || {}).length + 1 } })
      .then((r) => !r.error && toast('Liegt jetzt auf dem Soundboard.', { kind: 'ok' }));
  };
  const music = app.state.audio.music;
  const toMusic = (a) => app.dispatch('set', { path: ['audio', 'music'], value: { asset: a.id, name: baseName(a.name), vol: music?.vol ?? 0.7, loop: true, at: Date.now(), on: true } });
  const images = (list || []).filter((a) => a.kind === 'image'), sounds = (list || []).filter((a) => a.kind === 'audio');
  return html`<div class="sc-uploads" onDragOver=${(e) => { if (e.dataTransfer.types.includes('Files')) e.preventDefault(); }}
      onDrop=${(e) => { if (e.dataTransfer.files.length) { e.preventDefault(); add([...e.dataTransfer.files]); } }}>
    <div class="row wrap">
      <${Btn} small kind="primary" icon="cloud-upload" onClick=${async () => add(await pickFile('image/*', true))}>Bilder<//>
      <${Btn} small kind="primary" icon="cloud-upload" onClick=${async () => add(await pickFile(AUDIO, true))}>Töne<//>
      <span class="hint">oder Dateien hierher ziehen</span></div>
    ${images.length > 0 && html`<h4>Bilder</h4><div class="sc-grid big">${images.map((a) => html`<div class="sc-upload" key=${a.id}>
      <${Tile} app=${app} entry=${{ art: 'up:' + a.id, name: baseName(a.name) }} active=${current === 'up:' + a.id} onMenu=${imageMenu(a)}/>
      <${Btn} small kind="ghost" icon="hamburger-menu" title=${'Mehr zu ' + a.name} aria-haspopup="menu" onClick=${(e) => { const r = e.currentTarget.getBoundingClientRect(); imageMenu(a)(r.left, r.bottom); }}/>
    </div>`)}</div>`}
    ${sounds.length > 0 && html`<h4>Töne</h4><ul class="sc-sounds">${sounds.map((a) => {
      const playing = music?.on && music.asset === a.id;
      return html`<li key=${a.id}>
        <${Btn} small icon=${player?.id === a.id ? 'pause-button' : 'play-button'} title=${(player?.id === a.id ? 'Anhalten: ' : 'Nur für dich vorhören: ') + a.name} onClick=${() => preview(app, a.id, redraw)}/>
        <span class="grow" title=${a.name}>${a.name}${playing && html` <em>läuft für alle</em>`}</span>
        <${Btn} small kind="ghost" icon="hamburger-menu" title=${'Mehr zu ' + a.name} aria-haspopup="menu" onClick=${(e) => { const r = e.currentTarget.getBoundingClientRect(); openMenu(r.left, r.bottom, [
          { title: a.name },
          { label: 'Aufs Soundboard legen', icon: 'drum', onClick: () => toBoard(a) },
          playing ? { label: 'Musik stoppen', icon: 'mute', onClick: () => app.dispatch('set', { path: ['audio', 'music', 'on'], value: false }) }
            : { label: 'Als Musik für alle abspielen', icon: 'musical-notes', onClick: () => toMusic(a) },
          ...common(a),
        ]); }}/></li>`;
    })}</ul>`}
    ${list && !list.length && html`<p class="hint">Noch nichts hochgeladen. Eigene Bilder werden Figuren, Objekte oder Hintergründe; Töne kommen aufs Soundboard oder laufen als Musik.</p>`}
  </div>`;
}

/* ───── Reiter „Material“ ───── */

export default function Material({ app }) {
  const [tab, setTab] = useUI('matTab', 'presets');
  const [opts, setOpts] = useUI('stampOpts', {});
  const [tool] = useUI('tool', { id: 'select' });
  const current = tool.id === 'stamp' ? tool.token?.art : '';
  // Geänderte Einstellungen wirken sofort auf den laufenden Stempel.
  const option = (patch) => {
    setOpts({ ...opts, ...patch });
    if (tool.id === 'stamp' && tool.token) app.set('tool', { id: 'stamp', token: { ...tool.token, ...Object.fromEntries(Object.entries(patch).filter(([, v]) => v)), ...('hidden' in patch ? { hidden: patch.hidden } : {}) } });
  };
  return html`<div class="sc-material">
    <${Tabs} tabs=${[{ id: 'presets', name: 'Vorlagen' }, { id: 'search', name: 'Suche' }, { id: 'up', name: 'Eigene' }]} value=${tab} onChange=${setTab} label="Materialquelle" class="sc-tabs sub"/>
    <p class="hint sc-how"><${Icon} name="arrow-cursor"/> Anklicken und auf die Karte klicken – oder direkt auf die Karte ziehen.</p>
    <details class="sc-opts"><summary>Wie soll es stehen?</summary>
      <div class="sc-two">
        <select class="input small" aria-label="Als Figur oder Objekt" value=${opts.layer || ''} onChange=${(e) => option({ layer: e.currentTarget.value })}>
          <option value="">Figur/Objekt: passend</option><option value="token">Immer als Figur</option><option value="prop">Immer als Objekt</option></select>
        <select class="input small" aria-label="Größe" value=${opts.size || ''} onChange=${(e) => option({ size: +e.currentTarget.value })}>
          <option value="">Größe: passend</option>${SIZES.map(([v, n]) => html`<option value=${v}>${n}</option>`)}</select></div>
      <${ColorPick} value=${opts.color} label="Farbe für Symbole" colors=${['#d9dfe0', ...COLORS.slice(0, 7)]} onChange=${(color) => option({ color })}/>
      <label class="row"><input type="checkbox" checked=${!!opts.hidden} onChange=${(e) => option({ hidden: e.currentTarget.checked })}/> Versteckt platzieren</label>
    </details>
    ${tab === 'presets' && html`<${Presets} app=${app} current=${current}/>`}
    ${tab === 'search' && html`<${Search} app=${app} current=${current}/>`}
    ${tab === 'up' && html`<${Uploads} app=${app} current=${current}/>`}
  </div>`;
}
