// Spieltisch: Kopfzeile, Karte mit Werkzeugen, Spielerleiste, Kampfleiste und Seitenleiste mit Reitern.
import {
  html, useState, useEffect, useRef, useErrorBoundary, Btn, Art, Icon, Field, Toggle, Slider, Empty, Tabs, ColorPick, Draft, Text, COLORS,
  openModal, openMenu, confirmBox, promptBox, copyText, toast, cx,
} from './common.js';
import { app, useApp, useUI } from '../app.js';
import { PANELS, loadPanel } from './panels.js';
import { saveFile } from './lobby.js';
import { WindowsButton, DetachButton } from '../windows.js';
import { artImage, onAssets } from '../store/assets.js';
import { turnOrder, fieldValue } from '../core/actions.js';
import { newToken } from '../core/state.js';
import { uid } from '../core/util.js';
import { TERRAIN, TERRAIN_GROUPS } from '../data/terrain.js';
import { VOICE_FX } from '../audio/voicefx.js';

const isGm = () => app.role === 'gm';
const own = (c) => !!c?.owners?.[app.me];
const openSheet = (cid) => { app.set('sheet', cid); app.set('tab', 'chars'); app.set('sideOpen', true); };
const inScene = (...p) => ['scenes', app.sceneId, ...p];

/* ───── Werkzeuge ───── */

const TOOLS = [
  { id: 'select', name: 'Auswählen und ziehen', icon: 'arrow-cursor', key: 'v' },
  { id: 'pan', name: 'Karte schieben', icon: 'hand', key: 'h' },
  { id: 'paint', name: 'Gelände malen', icon: 'paint-brush', key: 'b', gm: true },
  { id: 'fog', name: 'Nebel', icon: 'fog', key: 'f', gm: true },
  { id: 'draw', name: 'Zeichnen', icon: 'quill-ink', key: 'd', when: (s) => s.settings.draw },
  { id: 'measure', name: 'Messen', icon: 'measure-tape', key: 'm' },
  { id: 'ping', name: 'Auf eine Stelle zeigen', icon: 'radar-sweep', key: 'p' },
];
const DEFAULTS = {
  paint: { ch: 'g', size: 1, shape: 'brush' }, fog: { mode: 'reveal', size: 3, shape: 'brush' },
  draw: { kind: 'free', color: '#f0c874', width: 4, fill: false }, measure: { shape: 'line' },
};
const toolsFor = () => TOOLS.filter((t) => isGm() || (!t.gm && (!t.when || t.when(app.state))));
const useTool = () => useUI('tool', { id: 'select' })[0];
const chooseTool = (id) => app.set('tool', { id, ...DEFAULTS[id], ...app.get('toolOpts', {})[id] });
function option(patch) {
  const tool = app.ui.tool;
  const { id, ...rest } = { ...tool, ...patch };
  app.ui.toolOpts = { ...app.get('toolOpts', {}), [id]: rest };
  app.set('tool', { id, ...rest });
}

let swatch = null;            // terrainSwatch aus der Kartenmaschine
const swatches = new Map();
const swatchUrl = (ch) => {
  if (!swatch) return null;
  if (!swatches.has(ch)) swatches.set(ch, swatch(ch, 40).toDataURL());
  return swatches.get(ch);
};

const Segments = ({ label, value, items, onChange }) => html`<div class="segmented" role="radiogroup" aria-label=${label}>
  ${items.map(([v, name, icon]) => html`<button type="button" key=${v} role="radio" aria-checked=${String(value === v)} class=${cx(value === v && 'on')}
    title=${name} onClick=${() => onChange(v)}>${icon ? html`<${Icon} name=${icon} title=${name}/>` : name}</button>`)}</div>`;

const SHAPES = [['brush', 'Pinsel'], ['rect', 'Rechteck'], ['fill', 'Füllen']];
const Size = ({ tool }) => tool.shape === 'brush' && html`<${Slider} label="Breite" min=${1} max=${12} step=${1} value=${tool.size} onInput=${(size) => option({ size })}/>`;

function ToolOptions() {
  const tool = useTool();
  const s = app.state, scene = app.scene;
  if (tool.id === 'paint') {
    return html`<div class="tool-options frame paint" aria-label="Gelände">
      <${Segments} label="Malweise" value=${tool.shape} items=${SHAPES} onChange=${(shape) => option({ shape })}/><${Size} tool=${tool}/>
      <div class="terrain-list">${TERRAIN_GROUPS.map((group) => {
        const list = Object.entries(TERRAIN).filter(([, t]) => t.group === group);
        return list.length > 0 && html`<h4>${group}</h4><div class="swatch-grid">${list.map(([ch, t]) => html`<button type="button" key=${ch}
          class=${cx(tool.ch === ch && 'on')} title=${t.name} aria-label=${t.name} aria-pressed=${String(tool.ch === ch)}
          style=${{ background: swatchUrl(ch) ? `url("${swatchUrl(ch)}") center/cover` : t.c[0] }} onClick=${() => option({ ch })}></button>`)}</div>`;
      })}</div>
      <p class="hint">${TERRAIN[tool.ch]?.name} · Alt-Klick nimmt Gelände auf</p></div>`;
  }
  if (tool.id === 'fog') {
    const all = (on) => app.dispatch('fog.all', { scene: app.sceneId, on });
    return html`<div class="tool-options frame" aria-label="Nebel">
      <${Field} label="Nebel in dieser Szene"><select class="input small" value=${scene?.fog?.mode || 'off'}
        onChange=${(e) => app.dispatch('set', { path: inScene('fog', 'mode'), value: e.currentTarget.value })}>
        <option value="off">Aus</option><option value="manual">Von Hand aufdecken</option><option value="auto">Automatisch nach Sicht</option></select><//>
      <${Segments} label="Pinsel wirkt" value=${tool.mode} items=${[['reveal', 'Aufdecken'], ['hide', 'Verdecken']]} onChange=${(mode) => option({ mode })}/>
      <${Segments} label="Malweise" value=${tool.shape} items=${SHAPES} onChange=${(shape) => option({ shape })}/><${Size} tool=${tool}/>
      <div class="row"><${Btn} small onClick=${() => all(true)}>Alles aufdecken<//><${Btn} small onClick=${() => all(false)}>Alles verdecken<//></div></div>`;
  }
  if (tool.id === 'draw') {
    const mine = Object.values(scene?.draws || {}).filter((d) => isGm() || d.by === app.me);
    const clear = async () => {
      if (!(await confirmBox(isGm() ? 'Alle Zeichnungen dieser Szene löschen?' : 'Alle deine Zeichnungen löschen?', { ok: 'Löschen', danger: true }))) return;
      const actions = mine.map((d) => ({ type: 'draw.del', scene: app.sceneId, id: d.id }));
      if (isGm()) app.dispatch('batch', { actions }); else for (const a of actions) await app.dispatch(a.type, a);
    };
    return html`<div class="tool-options frame" aria-label="Zeichnen">
      <${Segments} label="Form" value=${tool.kind} items=${[['free', 'Freihand', 'quill-ink'], ['line', 'Linie', 'straight-pipe'], ['rect', 'Rechteck', 'abstract-050'],
        ['circle', 'Kreis', 'circle'], ['text', 'Schrift', 'scroll-quill'], ['erase', 'Radieren', 'broom']]} onChange=${(kind) => option({ kind })}/>
      <${ColorPick} value=${tool.color} onChange=${(color) => option({ color })}/>
      <${Segments} label="Strichstärke" value=${tool.width} items=${[[2, 'Fein'], [4, 'Mittel'], [8, 'Dick'], [14, 'Balken']]} onChange=${(width) => option({ width })}/>
      <div class="row spread"><${Toggle} label="Füllen" checked=${tool.fill} onChange=${(fill) => option({ fill })}/>
        <${Btn} small icon="trash-can" disabled=${!mine.length} onClick=${clear}>${isGm() ? 'Alle löschen' : 'Meine löschen'}<//></div></div>`;
  }
  if (tool.id === 'measure') {
    return html`<div class="tool-options frame" aria-label="Messen"><${Segments} label="Messform" value=${tool.shape}
      items=${[['line', 'Strecke'], ['circle', 'Kreis'], ['cone', 'Kegel'], ['square', 'Quadrat']]} onChange=${(shape) => option({ shape })}/></div>`;
  }
  if (tool.id === 'stamp') {
    return html`<div class="tool-options frame" aria-label="Stempel"><p>Klick auf die Karte setzt <strong>${tool.token?.name || tool.name || 'die Figur'}</strong>.</p>
      <${Btn} small icon="check-mark" onClick=${() => chooseTool('select')}>Fertig<//></div>`;
  }
  return null;
}

function Toolbar() {
  const tool = useTool();
  return html`<div class="toolbar frame" role="toolbar" aria-label="Werkzeuge">
    ${toolsFor().map((t) => html`<${Btn} key=${t.id} kind="tool" icon=${t.icon} title=${`${t.name} (${t.key.toUpperCase()})`} active=${tool.id === t.id} data-tool=${t.id}
      onClick=${() => chooseTool(tool.id === t.id && t.id !== 'select' ? 'select' : t.id)}/>`)}</div>`;
}

/* ───── Kartenmenü und Auswahlkarte ───── */

const conditionItems = (tokens) => (app.state.system.conditions || []).map((c) => {
  const on = tokens.every((t) => t.conds?.[c.id]);
  return {
    label: c.name, art: c.icon, color: c.color, checked: on,
    onClick: () => app.dispatch('batch', { actions: tokens.map((t) => (on
      ? { type: 'del', path: inScene('tokens', t.id, 'conds', c.id) }
      : { type: 'merge', path: inScene('tokens', t.id, 'conds'), value: { [c.id]: true } })) }),
  };
});

function placeToken(cid, x, y) {
  const c = app.state.chars[cid], id = uid('t');
  app.dispatch('set', { path: inScene('tokens', id), value: newToken({ id, name: c.name, art: c.art, color: c.color, char: cid, x: Math.floor(x) + 0.5, y: Math.floor(y) + 0.5 }) });
}

export function mapItems({ x, y, token }) {
  const s = app.state, scene = app.scene, gm = isGm(), active = app.sceneId === s.scene;
  const sel = app.ui.selection || [];
  const ids = token ? (sel.includes(token.id) ? sel : [token.id]) : [];
  const tokens = ids.map((id) => scene.tokens[id]).filter(Boolean);
  const items = [];
  const each = (fn) => app.dispatch('batch', { actions: tokens.map(fn) });
  const merge = (value) => each((t) => ({ type: 'merge', path: inScene('tokens', t.id), value }));
  if (token) {
    const t = scene.tokens[token.id] || token, c = s.chars[t.char];
    items.push({ title: tokens.length > 1 ? `${tokens.length} ausgewählt` : t.name || c?.name || 'Figur' });
    if (c && (gm || own(c))) items.push({ label: 'Bogen öffnen', icon: 'scroll-quill', onClick: () => openSheet(t.char) });
    if (t.info) items.push({ label: 'Ansehen', icon: 'magnifying-glass', onClick: () => openModal(() => html`<${Text} text=${t.info}/>`, { title: t.name || 'Ansehen' }) });
    if (gm) {
      const sizes = [['Winzig', 0.5], ['Normal', 1], ['Groß', 2], ['Riesig', 3], ['Gewaltig', 4]];
      const radius = (key) => [0, 2, 4, 6, 9, 12, 18].map((r) => ({ label: r ? `${r} Felder` : 'Keins', checked: t[key] === r, onClick: () => merge({ [key]: r }) }));
      items.push(
        { label: 'Versteckt', icon: 'sight-disabled', checked: t.hidden, onClick: () => merge({ hidden: !t.hidden }) },
        { label: 'Festgesetzt', icon: 'padlock', checked: t.locked, onClick: () => merge({ locked: !t.locked }) },
        { label: 'Zustände', icon: 'spell-book', sub: conditionItems(tokens) },
        { label: 'Größe', icon: 'resize', sub: sizes.map(([label, size]) => ({ label, checked: t.size === size, onClick: () => merge({ size }) })) },
        { label: 'Lichtschein', icon: 'torch', sub: radius('light') },
        { label: 'Sichtweite', icon: 'eye-target', sub: radius('vision') },
        { label: 'In den Kampf', icon: 'crossed-swords', onClick: () => app.dispatch('combat.add', { tokens: ids }) },
        { label: 'Verdoppeln', icon: 'two-shadows', onClick: () => each((o) => { const id = uid('t'); return { type: 'set', path: inScene('tokens', id), value: { ...o, id, x: Math.min(o.x + 1, scene.w - 0.5) } }; }) },
      );
      const link = t.link;
      if (link) {
        items.push({ label: 'Verknüpfung folgen', icon: 'path-distance', onClick: () => {
          if (link.t === 'scene') app.set('viewScene', link.id);
          else { app.set(link.t === 'node' ? 'storyNode' : 'handout', link.id); app.set('tab', 'story'); app.set('sideOpen', true); }
        } });
      }
      items.push('-', { label: 'Löschen', icon: 'trash-can', danger: true, onClick: () => app.dispatch('tokens.del', { scene: app.sceneId, ids }) });
    }
  } else {
    const cx0 = Math.floor(x), cy0 = Math.floor(y), door = TERRAIN[scene.rows[cy0]?.[cx0]]?.door;
    if (door && (gm || s.settings.doors)) {
      items.push({ label: door === 'open' ? 'Tür schließen' : 'Tür öffnen', icon: 'door', onClick: () => app.dispatch('door', { scene: app.sceneId, x: cx0, y: cy0 }) });
    }
    const placed = new Set(Object.values(scene.tokens).map((t) => t.char));
    const free = Object.values(s.chars).filter((c) => !placed.has(c.id) && (gm || own(c)));
    if (gm && free.length) {
      items.push({ label: 'Figur hierher stellen', icon: 'meeple', sub: free.sort((a, b) => (b.kind === 'pc') - (a.kind === 'pc') || a.name.localeCompare(b.name, 'de'))
        .slice(0, 40).map((c) => ({ label: c.name, art: c.art, color: c.color, onClick: () => placeToken(c.id, x, y) })) });
    }
    if (!gm) for (const c of free) items.push({ label: `${c.name} auf die Karte`, icon: 'meeple', onClick: () => app.dispatch('token.place', { char: c.id }) });
    if (gm && active) items.push({ label: 'Alle hierhin blicken lassen', icon: 'eye-target', onClick: () => app.dispatch('focus', { x, y }) });
  }
  if (active) items.push({ label: 'Hierhin zeigen', icon: 'radar-sweep', onClick: () => app.dispatch('ping', { x, y }) });
  for (const fn of app.contextItems) items.push(...(fn({ x, y, token, ids }) || []));
  return items;
}

function SelectionCard() {
  const [selection] = useUI('selection', []);
  const scene = app.scene, s = app.state;
  const tokens = selection.map((id) => scene?.tokens?.[id]).filter(Boolean);
  if (!tokens.length) return null;
  const t = tokens[0], c = s.chars[t.char], many = tokens.length > 1, mine = isGm() || own(c);
  const conds = (s.system.conditions || []).filter((x) => t.conds?.[x.id]);
  const bars = c && !many ? (s.system.fields || []).filter((f) => f.type === 'bar' && (mine || c.values?.[f.id])).slice(0, 2) : [];
  const change = (f, d) => app.dispatch('char.set', { id: c.id, path: ['values', f.id, 'cur'], value: fieldValue(s, c, f).cur + d });
  const menu = (e) => { const r = e.currentTarget.getBoundingClientRect(); openMenu(r.left, r.top, mapItems({ x: t.x, y: t.y, token: t })); };
  return html`<div class="selection frame" aria-live="polite">
    <${Art} art=${t.art} color=${t.color} name=${t.name || c?.name} size=${44}/>
    <div class="sel-body">
      <strong>${many ? `${tokens.length} ausgewählt` : t.name || c?.name || 'Ohne Namen'}</strong>
      ${bars.map((f) => { const v = fieldValue(s, c, f); return html`<div class="hp" key=${f.id}>
        ${mine && html`<${Btn} small title=${f.name + ' verringern'} onClick=${() => change(f, -1)}>−<//>`}
        <div class="bar" title=${f.name} style=${{ '--f': v.max ? Math.max(0, Math.min(1, v.cur / v.max)) : 0, '--c': f.color }}><span>${v.cur} / ${v.max}</span></div>
        ${mine && html`<${Btn} small title=${f.name + ' erhöhen'} onClick=${() => change(f, 1)}>+<//>`}</div>`; })}
      ${!many && conds.length > 0 && html`<div class="conds">${conds.map((x) => html`<span key=${x.id} style=${{ '--c': x.color }}><${Art} art=${x.icon} color=${x.color} size=${14}/>${x.name}</span>`)}</div>`}
      ${!many && t.info && html`<p class="info">${t.info}</p>`}
    </div>
    <div class="sel-actions"><${Btn} icon="hamburger-menu" kind="ghost" title="Mehr Aktionen" aria-haspopup="menu" onClick=${menu}/>
      ${!many && c && mine && html`<${Btn} icon="scroll-quill" kind="ghost" title="Bogen öffnen" onClick=${() => openSheet(c.id)}/>`}</div>
  </div>`;
}

/* ───── Karte ───── */

export function MapView() {
  const canvas = useRef(null);
  const [ready, setReady] = useState(false);
  const [error, setError] = useState('');
  const [selection] = useUI('selection', []);
  const [preview, setPreview] = useUI('preview', false);
  const tool = useTool();
  const scene = app.scene;

  useEffect(() => {
    let dead = false, engine = null;
    import('../map/engine.js').then(({ MapEngine, terrainSwatch }) => {
      if (dead) return;
      swatch = terrainSwatch || null;
      engine = app.map = new MapEngine(canvas.current, {
        getArt: artImage,
        onAction: (a) => app.dispatch(a.type, a),
        onSelect: (ids) => app.set('selection', ids),
        onContext: (info) => openMenu(info.clientX, info.clientY, mapItems(info)),
        onTool: async (info) => {
          if (info.type === 'pick') option({ ch: info.ch });
          else if (info.type === 'text') {
            const text = await promptBox('Beschriftung', { label: 'Text auf der Karte', ok: 'Setzen' });
            if (text?.trim()) app.dispatch('draw.add', { scene: app.sceneId, draw: { kind: 'text', pts: [info.x, info.y], color: info.color, width: info.width, text: text.trim(), fill: false } });
          } else app.emit({ ...info, t: info.type });
        },
      });
      setReady(true);
    }).catch((e) => { console.error(e); if (!dead) setError('Die Karte konnte nicht geladen werden. Lade die Seite neu.'); });
    const offs = [
      onAssets(() => app.map?.invalidate()),
      app.on('ping', (ev) => app.sceneId === app.state?.scene && app.map?.ping(ev.x, ev.y, ev.color, ev.name)),
      app.on('focus', (ev) => app.sceneId === app.state?.scene && app.map?.focus(ev.x, ev.y)),
    ];
    return () => { dead = true; offs.forEach((off) => off()); engine?.destroy(); if (app.map === engine) app.map = null; };
  }, []);

  useEffect(() => {
    if (!ready) return;
    const s = app.state;
    app.map.setScene(scene, { gm: isGm(), me: app.me, chars: s.chars, players: s.players, system: s.system, combat: s.combat, preview: isGm() && preview });
  });
  useEffect(() => { if (ready) app.map.setTool(tool); }, [ready, tool]);
  useEffect(() => { if (ready) app.map.select(selection); }, [ready, selection]);
  useEffect(() => { app.set('selection', []); }, [app.sceneId]);

  return html`<div class="map-wrap">
    <canvas ref=${canvas} tabindex="0" aria-label=${`Karte ${scene?.name || ''}. Pfeiltasten bewegen die ausgewählte Figur.`}></canvas>
    ${error && html`<div class="map-note"><p>${error}</p></div>`}
    <${Toolbar}/><${ToolOptions}/><${SelectionCard}/>
    <div class="view-controls frame" role="group" aria-label="Ansicht">
      <${Btn} kind="tool" icon="expand" title="Ganze Karte zeigen (0)" onClick=${() => app.map?.fit()}/>
      <${Btn} kind="tool" title="Vergrößern (+)" onClick=${() => app.map?.zoom(1.25)}>+<//>
      <${Btn} kind="tool" title="Verkleinern (−)" onClick=${() => app.map?.zoom(0.8)}>−<//>
      ${isGm() && html`<${Btn} kind="tool" icon="eyeball" title="Spieleransicht: zeigen, was die Gruppe sieht" active=${preview} onClick=${() => setPreview(!preview)}/>`}
    </div>
  </div>`;
}

/* ───── Spielerleiste, Kampf, Hinweise ───── */

function playerMenu(e, p) {
  const s = app.state, r = e.currentTarget.getBoundingClientRect();
  const items = [{ title: p.id === app.me ? `${p.name} (du)` : p.name }];
  if (p.id !== app.me) items.push({ label: 'Zuflüstern', icon: 'quill-ink', onClick: () => { app.set('whisper', p.id); app.set('tab', 'chat'); app.set('sideOpen', true); setTimeout(() => document.getElementById('chat-input')?.focus(), 60); } });
  else if (!isGm()) items.push({ label: 'Name und Farbe ändern', icon: 'cog', onClick: openSettings });
  if (isGm()) {
    const fx = s.voiceFx?.[p.id] || '';
    items.push({ label: 'Stimme verzaubern', icon: 'music-spell', sub: [{ id: '', name: 'Keine Verzauberung' }, ...VOICE_FX].map((f) => ({
      label: f.name, checked: fx === f.id, onClick: () => app.dispatch('voice.fx', { id: p.id, effect: f.id }),
    })) });
    if (p.id !== 'gm') {
      const pcs = Object.values(s.chars).filter((c) => c.kind === 'pc');
      items.push({ label: 'Figuren zuweisen', icon: 'character', disabled: !pcs.length, sub: pcs.map((c) => ({
        label: c.name, art: c.art, color: c.color, checked: !!c.owners?.[p.id],
        onClick: () => app.dispatch(c.owners?.[p.id] ? 'del' : 'merge', c.owners?.[p.id] ? { path: ['chars', c.id, 'owners', p.id] } : { path: ['chars', c.id, 'owners'], value: { [p.id]: true } }),
      })) });
      items.push('-', { label: 'Vom Tisch entfernen', icon: 'exit-door', danger: true, onClick: async () => {
        if (await confirmBox(`${p.name} vom Tisch entfernen?`, { ok: 'Entfernen', danger: true })) app.dispatch('player.kick', { id: p.id });
      } });
    }
  }
  openMenu(r.left, r.top, items);
}

export function Players() {
  const s = app.state;
  const list = [{ id: 'gm', name: 'Spielleitung', color: '#c99a4b', online: isGm() || app.status.state === 'online' },
    ...Object.values(s.players).sort((a, b) => (b.online - a.online) || a.name.localeCompare(b.name, 'de'))];
  return html`<ul class="players" aria-label="Am Tisch">${list.map((p) => {
    const hero = p.id === 'gm' ? null : Object.values(s.chars).find((c) => c.owners?.[p.id] && c.art);
    const inVoice = s.vc?.[p.id];
    return html`<li key=${p.id}><button type="button" class=${cx('seat', !p.online && 'away', app.speaking.has(p.id) && 'speaking', p.id === app.me && 'me')}
      style=${{ '--c': p.color }} data-player=${p.id} aria-haspopup="menu" title=${`${p.name}${p.online ? '' : ' (nicht da)'}`} onClick=${(e) => playerMenu(e, p)}>
      <span class="face">${p.id === 'gm' ? html`<${Icon} name="crown" size=${20}/>` : html`<${Art} art=${hero?.art} color=${p.color} name=${p.name} size=${30}/>`}</span>
      <span class="seat-name">${p.name}</span>
      ${inVoice && html`<${Icon} class="seat-voice" name=${inVoice.muted ? 'mute' : 'microphone'} size=${13} title=${inVoice.muted ? 'stumm' : 'im Sprach-Chat'}/>`}
    </button></li>`;
  })}</ul>`;
}

export function CombatBar() {
  const s = app.state, cb = s.combat;
  if (!cb?.on) return null;
  const cur = cb.list[cb.turn], order = turnOrder(cb);
  const mine = !!cur?.char && own(s.chars[cur.char]);
  const roll = Object.values(s.chars).filter((c) => !isGm() && own(c) && !order.some((e) => e.char === c.id && e.init !== null && e.init !== undefined));
  const next = order[(order.findIndex((e) => e.id === cb.turn) + 1) % (order.length || 1)];
  return html`<div class=${cx('combat-bar frame', mine && 'my-turn')} role="status">
    <span class="round">Runde <b>${cb.round}</b></span>
    ${cur ? html`<${Art} art=${cur.art} color=${cur.color} name=${cur.name} size=${32}/><span class="turn"><small>${mine ? 'Du bist dran' : 'Am Zug'}</small><strong>${cur.name}</strong></span>`
    : html`<span class="turn"><strong>Kampf!</strong></span>`}
    ${next && next.id !== cb.turn && html`<span class="next">danach ${next.name}</span>`}
    ${roll.map((c) => html`<${Btn} small kind="primary" icon="rolling-dices" key=${c.id} onClick=${() => app.dispatch('init.roll', { char: c.id })}>Initiative: ${c.name}<//>`)}
    ${isGm() && html`<${Btn} small icon="previous-button" title="Voriger Zug" onClick=${() => app.dispatch('combat.prev')}/>
      <${Btn} small kind="primary" icon="next-button" onClick=${() => app.dispatch('combat.next')}>Weiter<//>`}
    ${!isGm() && mine && html`<${Btn} small kind="primary" icon="check-mark" onClick=${() => app.dispatch('turn.end')}>Zug beenden<//>`}
  </div>`;
}

export function Banners() {
  const s = app.state, [preview, setPreview] = useUI('preview', false);
  const away = isGm() && app.sceneId !== s.scene;
  const lost = app.status.state !== 'online' && app.status.state !== 'idle';
  return html`<div class="banners">
    ${lost && html`<div class="banner warn" role="alert"><${Icon} name="hourglass"/><span>${app.status.text}</span></div>`}
    ${away && html`<div class="banner"><span>Du bereitest <b>${app.scene?.name}</b> vor. Die Runde ist in <b>${s.scenes[s.scene]?.name}</b>.</span>
      <${Btn} small kind="primary" onClick=${() => { app.dispatch('scene.activate', { id: app.sceneId }); app.set('viewScene', ''); }}>Alle hierher holen<//>
      <${Btn} small onClick=${() => app.set('viewScene', '')}>Zurück<//></div>`}
    ${isGm() && preview && html`<div class="banner"><span>Spieleransicht – so sieht die Gruppe die Karte.</span><${Btn} small onClick=${() => setPreview(false)}>Beenden<//></div>`}
  </div>`;
}

/* ───── Einstellungen und Kopfzeile ───── */

async function leaveTable() {
  const busy = isGm() && Object.values(app.state?.players || {}).some((p) => p.online);
  if (busy && !(await confirmBox('Die Runde endet für alle. Die Kampagne bleibt gespeichert.', { title: 'Tisch schließen?', ok: 'Schließen', danger: true }))) return false;
  app.leave();
  return true;
}

function Settings({ close }) {
  useApp();
  const s = app.state;
  if (!s) return null;
  const me = s.players[app.me];
  const set = (path, value) => app.dispatch('set', { path, value });
  return html`<div class="settings">
    <section><h3>Klang</h3>
      ${[['master', 'Gesamt'], ['amb', 'Atmosphäre'], ['sfx', 'Geräusche'], ['music', 'Musik']].map(([k, n]) => html`<${Slider} key=${k} label=${n} value=${app.volume(k)} onInput=${(v) => app.volume(k, v)}/>`)}</section>
    ${!isGm() && me && html`<section><h3>Du am Tisch</h3>
      <${Field} label="Name"><${Draft} value=${me.name} maxLength="40" onSave=${(name) => name.trim() && app.setProfile({ name: name.trim() })}/><//>
      <${Field} label="Farbe" group><${ColorPick} value=${me.color} colors=${COLORS.slice(0, 8)} onChange=${(color) => app.setProfile({ color })}/><//></section>`}
    ${isGm() && html`<section><h3>Regeln am Tisch</h3>
      <${Field} label="Name der Kampagne"><${Draft} value=${s.name} maxLength="80" onSave=${(v) => v.trim() && set(['name'], v.trim())}/><//>
      ${[['createChars', 'Spieler dürfen Figuren anlegen'], ['draw', 'Spieler dürfen zeichnen'], ['doors', 'Spieler dürfen Türen öffnen'],
        ['locked', 'Bewegung der Spieler sperren'], ['gmRollsHidden', 'Meine Würfe standardmäßig verdecken'], ['npcChat', 'Spieler dürfen mit KI-Figuren reden']]
        .map(([k, n]) => html`<${Toggle} key=${k} label=${n} checked=${s.settings[k]} onChange=${(v) => set(['settings', k], v)}/>`)}</section>
    <section><h3>Raum ${app.code}</h3>
      <${Field} label="Passwort" hint="Leer lassen für keines. Gilt für neue Beitritte."><${Draft} value=${app.password} maxLength="100" autocomplete="off" onSave=${(v) => app.setPassword(v)}/><//>
      <${Btn} small icon="anticlockwise-rotation" onClick=${async () => { if (await confirmBox('Neuer Raumcode? Alle müssen mit dem neuen Code beitreten.')) app.newCode(); }}>Neuen Code würfeln<//></section>
    <section><h3>Sichern</h3><div class="row wrap">
      <${Btn} small icon="save" onClick=${() => saveFile(app.state, true)}>Als Datei sichern<//>
      <${Btn} small icon="share" onClick=${() => saveFile(app.state, false)}>Zum Weitergeben (ohne Spieler)<//></div></section>`}
    <div class="row end"><${Btn} kind="danger" icon="exit-door" onClick=${async () => { if (await leaveTable()) close(); }}>Tisch verlassen<//></div>
  </div>`;
}
const openSettings = () => openModal((close) => html`<${Settings} close=${close}/>`, { title: 'Einstellungen' });

const STATUS = { online: ['Offen', 'Verbunden'], connecting: ['Verbinde …'], offline: ['Getrennt'], reconnecting: ['Neuer Versuch …'], error: ['Fehler'], stopped: ['Beendet'], idle: [''] };

function TopBar() {
  const s = app.state, voice = app.voice;
  const [open, player = open] = STATUS[app.status.state] || [app.status.state];
  const link = app.inviteLink();
  const share = [{ label: 'Code kopieren', icon: 'key', onClick: () => copyText(app.code, 'Code kopiert.') },
    ...(link ? [{ label: 'Einladelink kopieren', icon: 'share', onClick: () => copyText(link, 'Einladelink kopiert.') }] : [])];
  return html`<header class="topbar">
    <div class="brand"><${Icon} name="dice-twenty-faces-twenty" size=${28}/><div><h1>${s?.name || 'Pen & Paper'}</h1><small>${app.scene?.name || ''}</small></div></div>
    <button type="button" class="code-chip" title="Raumcode teilen" aria-haspopup="menu" onClick=${(e) => { const r = e.currentTarget.getBoundingClientRect(); openMenu(r.left, r.bottom + 4, share); }}>
      <small>Raum</small><b>${app.code}</b></button>
    <span class="status" data-state=${app.status.state} title=${app.status.text}><i></i><span>${isGm() ? open : player}</span></span>
    <span class="spacer"></span>
    ${isGm() && html`<span class=${cx('saved', app.saving)} title=${app.saving === 'error' ? 'Speichern ist fehlgeschlagen' : 'Wird automatisch gespeichert'}>
        <${Icon} name=${app.saving === 'error' ? 'hazard-sign' : app.saving === 'saving' ? 'hourglass' : 'wax-seal'} title=${{ saved: 'Gespeichert', saving: 'Speichert …', error: 'Nicht gespeichert' }[app.saving]}/></span>
      <${Btn} kind="ghost" icon="anticlockwise-rotation" title="Rückgängig (Strg+Z)" disabled=${!app.canUndo} onClick=${() => app.undo()}/>
      <${Btn} kind="ghost" icon="clockwise-rotation" title="Wiederholen (Strg+Y)" disabled=${!app.canRedo} onClick=${() => app.redo()}/>`}
    ${voice.joined && html`<${Btn} kind="ghost" icon=${voice.muted ? 'mute' : 'microphone'} title=${voice.muted ? 'Mikrofon einschalten' : 'Stumm schalten'} active=${voice.muted} onClick=${() => voice.setMuted(!voice.muted)}/>`}
    <${WindowsButton}/>
    <${Btn} kind="ghost" icon="cog" title="Einstellungen" onClick=${openSettings}/>
    <${Btn} kind="ghost" icon="exit-door" title="Tisch verlassen" onClick=${leaveTable}/>
  </header>`;
}

/* ───── Seitenleiste ───── */

export function Safe({ children }) {
  const [error, reset] = useErrorBoundary((e) => console.error(e));
  if (error) return html`<${Empty} icon="hazard-sign" title="Hier ist etwas schiefgegangen"><${Btn} onClick=${reset}>Noch einmal versuchen<//><//>`;
  return children;
}

function Sidebar({ mods }) {
  const [tab, setTab] = useUI('tab', 'chat');
  const [open, setOpen] = useUI('sideOpen', true);
  const panels = PANELS.filter((p) => p.roles.includes(app.role));
  const current = panels.some((p) => p.id === tab) ? tab : 'chat';
  const Panel = mods[current]?.default;
  const tabs = panels.map((p) => {
    let badge = '';
    try { if (p.id !== current || !open) badge = mods[p.id]?.badge?.(app) || ''; } catch (e) { console.error(e); }
    return { ...p, badge };
  });
  return html`<aside class=${cx('side', !open && 'closed')}>
    <div class="side-head">
      <${Tabs} tabs=${tabs} value=${current} label="Bereiche" onChange=${(id) => { if (id === current) setOpen(!open); else { setTab(id); setOpen(true); } }}/>
      ${open && html`<${DetachButton} id=${current}/>`}
      <${Btn} kind="ghost" class="side-toggle" title=${open ? 'Seitenleiste einklappen' : 'Seitenleiste ausklappen'} onClick=${() => setOpen(!open)}>${open ? '▾' : '▴'}<//>
    </div>
    ${open && html`<div class="panel" role="tabpanel" data-panel=${current}>
      ${Panel ? html`<${Safe} key=${current}><${Panel} app=${app}/><//>` : html`<p class="hint">Lade …</p>`}</div>`}
  </aside>`;
}

/* ───── Tisch ───── */

export function keys(e) {
  if (e.defaultPrevented || e.target.closest?.('input,textarea,select,[contenteditable],[role="menu"],[role="tablist"],.modal') || !app.state) return;
  const k = e.key.toLowerCase();
  if (e.ctrlKey || e.metaKey) {
    if (!isGm() || (k !== 'z' && k !== 'y')) return;
    e.preventDefault();
    if (k === 'y' || e.shiftKey) app.redo(); else app.undo();
    return;
  }
  if (e.altKey) return;
  const tool = toolsFor().find((t) => t.key === k);
  const sel = (app.ui.selection || []).map((id) => app.scene?.tokens?.[id]).filter(Boolean);
  const step = { arrowleft: [-1, 0], arrowright: [1, 0], arrowup: [0, -1], arrowdown: [0, 1] }[k];
  if (tool) chooseTool(tool.id);
  else if (k === 'escape') { chooseTool('select'); app.set('selection', []); }
  else if (k === '0') app.map?.fit();
  else if (k === '+') app.map?.zoom(1.25);
  else if (k === '-') app.map?.zoom(0.8);
  else if (k === 'enter' && !e.target.closest('button')) { e.preventDefault(); app.set('tab', 'chat'); app.set('sideOpen', true); setTimeout(() => document.getElementById('chat-input')?.focus(), 60); }
  else if ((k === 'delete' || k === 'backspace') && isGm() && sel.length) app.dispatch('tokens.del', { scene: app.sceneId, ids: sel.map((t) => t.id) });
  else if (step && sel.length) {
    e.preventDefault();
    const to = (t) => [t.x + step[0], t.y + step[1]];
    if (isGm()) app.dispatch('tokens.move', { scene: app.sceneId, moves: Object.fromEntries(sel.filter((t) => !t.locked).map((t) => [t.id, to(t)])) });
    else if (own(app.state.chars[sel[0].char])) app.dispatch('token.move', { scene: app.sceneId, id: sel[0].id, x: to(sel[0])[0], y: to(sel[0])[1] });
  }
}

export function showHandout(id) {
  const h = app.state?.handouts?.[id];
  if (!h) return;
  openModal(() => html`<div class="handout parchment">${h.art && html`<${Art} art=${h.art} name=${h.title} class="handout-art" size="100%"/>`}<${Text} text=${h.text}/></div>`,
    { title: h.title || 'Handout', wide: true });
}

export default function Game() {
  useApp();
  const [mods, setMods] = useState({});
  const cleanups = useRef(null);
  const loaded = !!app.state && Object.keys(mods).length > 0;

  useEffect(() => {
    let dead = false;
    Promise.all(PANELS.filter((p) => p.roles.includes(app.role)).map(async (p) => [p.id, await loadPanel(p)]))
      .then((list) => { if (!dead) setMods(Object.fromEntries(list)); });
    addEventListener('keydown', keys);
    const off = app.on('handout', (ev) => { if (!isGm()) showHandout(ev.id); });
    return () => { dead = true; off(); removeEventListener('keydown', keys); };
  }, []);
  // Hintergrunddienste der Bereiche starten, sobald ein Zustand da ist.
  useEffect(() => {
    if (!loaded || cleanups.current) return;
    cleanups.current = [];
    for (const m of Object.values(mods)) {
      try { const stop = m.init?.(app); if (typeof stop === 'function') cleanups.current.push(stop); } catch (e) { console.error(e); }
    }
  }, [loaded]);
  useEffect(() => () => cleanups.current?.forEach((stop) => stop()), []);

  if (!app.state) {
    return html`<main class="waiting"><div class="card frame"><${Icon} name="hourglass" size=${48}/><h2>Raum ${app.code}</h2>
      <p role="status">${app.status.text || 'Verbinde …'}</p><${Btn} icon="exit-door" onClick=${() => app.leave()}>Abbrechen<//></div></main>`;
  }
  return html`<div class=${cx('game', app.role)}>
    <${TopBar}/>
    <main class="stage">
      <${MapView}/>
      <${Banners}/><${CombatBar}/><${Players}/>
      ${Object.entries(mods).map(([id, m]) => m.Overlay && html`<${Safe} key=${id}><${m.Overlay} app=${app}/><//>`)}
    </main>
    <${Sidebar} mods=${mods}/>
  </div>`;
}
