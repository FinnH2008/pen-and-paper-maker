// Story-Editor: Knotengraph im Vollbild – ziehen, verbinden, zoomen; rechts der Knoten im Detail.
import {
  html, useState, useEffect, useLayoutEffect, useRef, Btn, Icon, Field, Toggle, Draft, Menu, ArtPicker, openLayer, openMenu, toast, cx,
} from './common.js';
import { app, useApp, useUI } from '../app.js';
import {
  KINDS, OPS, checkText, nodeOf, nodeList, storySet, patchNode, patchChoices, patchChoice, newChoice, createNode, deleteNode, VarList,
} from './story-parts.js';
import { AMBIENCES, SFX } from '../audio/audio.js';
import { check as checkFormula } from '../core/dice.js';
import { uid, clamp } from '../core/util.js';

const W = 230, HEAD = 40, ROW = 28;
let closeEditor = null;

/** Öffnet den Editor (oder wählt im offenen den Knoten aus). */
export function openEditor(nodeId) {
  if (nodeId !== undefined) app.set('editorNode', nodeId);
  if (closeEditor) return;
  closeEditor = openLayer((close) => html`<${Editor} close=${close}/>`, () => { closeEditor = null; });
}

/* ───── Geometrie ───── */

/** Ausgänge eines Knotens in der Reihenfolge, in der sie gezeichnet werden. */
const outs = (n) => (n.choices || []).flatMap((c) => [
  { port: 'c:' + c.id, label: c.text || 'Ohne Text', to: c.to, c },
  ...(c.check ? [{ port: 'f:' + c.id, label: 'bei Misserfolg', to: c.check.fail, fail: true, c }] : []),
]);
const height = (n) => HEAD + (outs(n).length + 1) * ROW + 6;
const outPos = (n, i) => ({ x: n.x + W, y: n.y + HEAD + i * ROW + ROW / 2 });
const inPos = (n) => ({ x: n.x, y: n.y + HEAD / 2 });
function curve(a, b) {
  const dx = b.x > a.x ? Math.max(40, (b.x - a.x) / 2) : 90 + Math.min(220, (a.x - b.x) / 4);
  return `M${a.x} ${a.y}C${a.x + dx} ${a.y} ${b.x - dx} ${b.y} ${b.x} ${b.y}`;
}

/** Ordnet nach Entfernung vom Start in Spalten an. */
function arrange() {
  const nodes = app.state.story.nodes, depth = new Map();
  const queue = nodeOf(app.state.story.start) ? [app.state.story.start] : [];
  queue.forEach((id) => depth.set(id, 0));
  for (let i = 0; i < queue.length; i++) {
    for (const o of outs(nodes[queue[i]])) {
      if (nodes[o.to] && !depth.has(o.to)) { depth.set(o.to, depth.get(queue[i]) + 1); queue.push(o.to); }
    }
  }
  const last = Math.max(-1, ...depth.values()) + 1;
  for (const n of nodeList()) if (!depth.has(n.id)) { depth.set(n.id, last); queue.push(n.id); }
  const bottom = [];
  app.dispatch('batch', {
    actions: queue.map((id) => {
      const col = depth.get(id), y = bottom[col] || 0;
      bottom[col] = y + height(nodes[id]) + 40;
      return { type: 'merge', path: ['story', 'nodes', id], value: { x: col * 310, y } };
    }),
  });
}

/** Verbindet einen Ausgang mit einem Knoten ('' löst die Verbindung). */
function connect(from, port, to) {
  const node = nodeOf(from);
  if (!node) return;
  if (port === 'new') return patchNode(from, { choices: [...(node.choices || []), newChoice({ text: nodeOf(to)?.title || 'Weiter', to })] });
  const [kind, cid] = port.split(':');
  const c = node.choices.find((x) => x.id === cid);
  if (c) patchChoice(from, cid, kind === 'c' ? { to } : { check: { ...c.check, fail: to } });
}

/** Neuer Knoten an (x, y), verbunden mit dem Ausgang – ein einziger Rückgängig-Schritt. */
function createLinked(from, port, x, y) {
  const source = nodeOf(from);
  return createNode(x, y, { scene: source?.scene || '' }, (to) => {
    if (!source) return [];
    const [kind, cid] = port.split(':');
    const choices = port === 'new' ? [...(source.choices || []), newChoice({ to })]
      : source.choices.map((c) => (c.id !== cid ? c : kind === 'c' ? { ...c, to } : { ...c, check: { ...c.check, fail: to } }));
    return [{ type: 'merge', path: ['story', 'nodes', from], value: { choices } }];
  });
}

/* ───── Zeichenfläche ───── */

function Node({ n, selected, onPortKey, onSelect }) {
  const story = app.state.story, kind = KINDS[n.kind] || KINDS.scene, list = outs(n);
  const key = (e) => { if (e.target === e.currentTarget && (e.key === 'Enter' || e.key === ' ')) { e.preventDefault(); onSelect(n.id); } };
  const port = (p, label, on) => html`<button type="button" class=${cx('se-port', on && 'on')} data-port=${p} title=${label} aria-label=${label}
    onClick=${(e) => { if (e.detail === 0) onPortKey(n.id, p, e.currentTarget); }}></button>`;
  return html`<div class=${cx('se-node', selected && 'selected', story.current === n.id && 'current', n.seen && 'seen')} data-node=${n.id} tabindex="0"
      role="group" aria-label=${`${kind.name}: ${n.title}`} style=${{ left: n.x + 'px', top: n.y + 'px', width: W + 'px', '--kind': kind.color }} onKeyDown=${key}>
    <div class="se-head"><${Icon} name=${kind.icon} title=${kind.name}/><strong>${n.title || 'Ohne Titel'}</strong>
      ${story.start === n.id && html`<span class="se-tag">Start</span>`}${story.current === n.id && html`<span class="se-tag now">Jetzt</span>`}</div>
    ${list.map((o) => html`<div class=${cx('se-out', o.fail && 'fail')} key=${o.port}>
      <span>${o.label}</span>${!o.fail && o.c.cond?.length ? html`<${Icon} name="padlock" title="Mit Bedingung" size=${13}/>` : null}
      ${!o.fail && o.c.check ? html`<${Icon} name="rolling-dices" title=${'Probe ' + checkText(o.c.check)} size=${14}/>` : null}
      ${port(o.port, `Verbinden: ${o.label}`, !!o.to)}</div>`)}
    <div class="se-out add"><span>+ Entscheidung</span>${port('new', 'Neue Entscheidung verbinden', false)}</div>
  </div>`;
}

function Canvas({ selected, onSelect, api }) {
  const box = useRef(null), gesture = useRef(null), pointers = useRef(new Map());
  const [view, setView] = useState(app.ui.storyView || null);
  const [moving, setMoving] = useState(null); // { id, x, y }
  const [wire, setWire] = useState(null);     // { from: {x,y}, to: {x,y} }
  const nodes = nodeList().map((n) => (moving?.id === n.id ? { ...n, ...moving } : n));
  const byId = Object.fromEntries(nodes.map((n) => [n.id, n]));
  const v = view || { x: 40, y: 40, k: 1 };
  const live = useRef(v);
  live.current = v;

  const save = (next) => { app.ui.storyView = next; live.current = next; setView(next); };
  const size = () => box.current.getBoundingClientRect();
  const world = (cx0, cy0) => { const r = size(), s = live.current; return { x: (cx0 - r.left - s.x) / s.k, y: (cy0 - r.top - s.y) / s.k }; };
  const zoomAt = (px, py, factor) => {
    const s = live.current, k = clamp(s.k * factor, 0.2, 1.8);
    save({ k, x: px - ((px - s.x) / s.k) * k, y: py - ((py - s.y) / s.k) * k });
  };
  const zoom = (factor) => { const r = size(); zoomAt(r.width / 2, r.height / 2, factor); };
  const fit = () => {
    const list = nodeList(), r = size();
    if (!list.length) return save({ x: 60, y: 60, k: 1 });
    const x0 = Math.min(...list.map((n) => n.x)), y0 = Math.min(...list.map((n) => n.y));
    const w = Math.max(...list.map((n) => n.x + W)) - x0, h = Math.max(...list.map((n) => n.y + height(n))) - y0;
    const k = clamp(Math.min((r.width - 40) / w, (r.height - 40) / h), 0.2, 1);
    save({ k, x: (r.width - w * k) / 2 - x0 * k, y: (r.height - h * k) / 2 - y0 * k });
  };
  const show = (id) => {
    const n = nodeOf(id), r = size(), k = Math.max(live.current.k, 0.8);
    if (n) save({ k, x: r.width / 2 - (n.x + W / 2) * k, y: r.height / 2 - (n.y + height(n) / 2) * k });
  };
  api.current = { zoom, fit, show, center: () => { const r = size(); return world(r.left + r.width / 2 - W / 2, r.top + r.height / 2 - HEAD); } };

  useLayoutEffect(() => {
    if (!app.ui.storyView) { if (nodeOf(selected)) show(selected); else fit(); } else if (nodeOf(selected) && app.ui.editorShow) show(selected);
    app.ui.editorShow = false;
    const wheel = (e) => {
      e.preventDefault();
      const r = size();
      zoomAt(e.clientX - r.left, e.clientY - r.top, Math.exp(-e.deltaY * 0.0015));
    };
    const el = box.current;
    el.addEventListener('wheel', wheel, { passive: false });
    return () => el.removeEventListener('wheel', wheel);
  }, []);

  const portMenu = (from, port, x, y) => {
    const out = outs(nodeOf(from)).find((o) => o.port === port);
    openMenu(x, y, [
      { label: 'Verbinden mit …', icon: 'path-distance', disabled: !nodeList().length, sub: nodeList().map((n) => ({ label: n.title, icon: KINDS[n.kind]?.icon, checked: out?.to === n.id, onClick: () => connect(from, port, n.id) })) },
      { label: 'Neuer Knoten dahinter', icon: 'quill-ink', onClick: () => { const n = nodeOf(from); onSelect(createLinked(from, port, n.x + W + 80, n.y)); } },
      ...(out?.to ? [{ label: 'Verbindung lösen', icon: 'cross-mark', onClick: () => connect(from, port, '') }] : []),
    ]);
  };

  const down = (e) => {
    if (e.button > 1) return;
    box.current.setPointerCapture(e.pointerId);
    pointers.current.set(e.pointerId, { x: e.clientX, y: e.clientY });
    if (pointers.current.size === 2) { // zwei Finger: zoomen
      setMoving(null);
      setWire(null);
      const [a, b] = [...pointers.current.values()];
      gesture.current = { type: 'pinch', dist: Math.hypot(a.x - b.x, a.y - b.y) };
      return;
    }
    const port = e.target.closest('[data-port]'), card = e.target.closest('[data-node]');
    (port || card || box.current).focus({ preventScroll: true });
    const base = { sx: e.clientX, sy: e.clientY, moved: false };
    const n = card && byId[card.dataset.node];
    if (port && n) {
      const i = outs(n).findIndex((o) => o.port === port.dataset.port);
      gesture.current = { ...base, type: 'link', id: n.id, port: port.dataset.port, a: outPos(n, i < 0 ? outs(n).length : i) };
    } else if (n) gesture.current = { ...base, type: 'node', id: n.id, x: n.x, y: n.y };
    else gesture.current = { ...base, type: 'pan', view: live.current };
  };
  const move = (e) => {
    if (!pointers.current.has(e.pointerId)) return;
    pointers.current.set(e.pointerId, { x: e.clientX, y: e.clientY });
    const g = gesture.current;
    if (!g) return;
    if (g.type === 'pinch') {
      if (pointers.current.size < 2) return;
      const [a, b] = [...pointers.current.values()], dist = Math.hypot(a.x - b.x, a.y - b.y), r = size();
      zoomAt((a.x + b.x) / 2 - r.left, (a.y + b.y) / 2 - r.top, dist / (g.dist || dist));
      g.dist = dist;
      return;
    }
    const dx = e.clientX - g.sx, dy = e.clientY - g.sy;
    if (!g.moved && Math.hypot(dx, dy) < 5) return;
    g.moved = true;
    if (g.type === 'pan') save({ ...g.view, x: g.view.x + dx, y: g.view.y + dy });
    else if (g.type === 'node') setMoving((g.last = { id: g.id, x: Math.round((g.x + dx / live.current.k) / 10) * 10, y: Math.round((g.y + dy / live.current.k) / 10) * 10 }));
    else setWire({ from: g.a, to: world(e.clientX, e.clientY) });
  };
  const up = (e) => {
    pointers.current.delete(e.pointerId);
    const g = gesture.current;
    if (!g) return;
    if (g.type === 'pinch') { if (!pointers.current.size) gesture.current = null; return; }
    gesture.current = null;
    setMoving(null);
    setWire(null);
    if (e.type === 'pointercancel') return;
    if (g.type === 'pan') { if (!g.moved) onSelect(''); return; }
    if (g.type === 'node') {
      if (g.moved && g.last) patchNode(g.id, { x: g.last.x, y: g.last.y }); else onSelect(g.id);
      return;
    }
    if (!g.moved) return portMenu(g.id, g.port, e.clientX, e.clientY);
    const hit = document.elementFromPoint(e.clientX, e.clientY);
    const target = hit?.closest('[data-node]')?.dataset.node;
    if (target) connect(g.id, g.port, target);
    else if (hit && box.current.contains(hit)) { const p = world(e.clientX, e.clientY); onSelect(createLinked(g.id, g.port, p.x, p.y - HEAD / 2)); }
  };
  const dbl = (e) => {
    if (document.elementFromPoint(e.clientX, e.clientY)?.closest('[data-node]')) return;
    const p = world(e.clientX, e.clientY);
    onSelect(createNode(p.x - W / 2, p.y - HEAD / 2));
  };

  return html`<div class="se-canvas" ref=${box} tabindex="-1" aria-label="Story-Karte: ziehen verschiebt, Mausrad zoomt, Doppelklick legt einen Knoten an"
      style=${{ backgroundPosition: `${v.x}px ${v.y}px`, backgroundSize: `${40 * v.k}px ${40 * v.k}px` }}
      onPointerDown=${down} onPointerMove=${move} onPointerUp=${up} onPointerCancel=${up} onDblClick=${dbl}>
    <div class="se-world" style=${{ transform: `translate(${v.x}px, ${v.y}px) scale(${v.k})` }}>
      <svg class="se-edges" width="1" height="1" aria-hidden="true">
        <defs>${['', 'fail'].map((k) => html`<marker id=${'se-arrow' + k} class=${k} viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto">
          <path d="M0 0L10 5L0 10z"/></marker>`)}</defs>
        ${nodes.flatMap((n) => outs(n).map((o, i) => byId[o.to] && html`<path key=${n.id + o.port} d=${curve(outPos(n, i), inPos(byId[o.to]))}
          class=${cx(o.fail && 'fail', (n.id === selected || o.to === selected) && 'hot')} marker-end=${`url(#se-arrow${o.fail ? 'fail' : ''})`}/>`))}
        ${wire && html`<path class="wire" d=${curve(wire.from, wire.to)}/>`}
      </svg>
      ${nodes.map((n) => html`<${Node} key=${n.id} n=${n} selected=${n.id === selected} onSelect=${onSelect}
        onPortKey=${(from, port, el) => { const r = el.getBoundingClientRect(); portMenu(from, port, r.right, r.top); }}/>`)}
    </div>
    ${!nodes.length && html`<div class="se-hint"><p>Noch keine Knoten. <b>Doppelklick</b> legt den ersten an.</p></div>`}
  </div>`;
}

/* ───── Knoten im Detail ───── */

const Select = ({ label, value, onChange, options, none }) => html`<select class="input small" aria-label=${label} value=${value || ''}
  onChange=${(e) => onChange(e.currentTarget.value)}>
  ${none !== undefined && html`<option value="">${none}</option>`}
  ${options.map(([v, name]) => html`<option value=${v} key=${v}>${name}</option>`)}</select>`;

const nodeOptions = () => nodeList().map((n) => [n.id, n.title || 'Ohne Titel']);

const FX = {
  var: { name: 'Variable ändern', make: () => ({ t: 'var', v: Object.keys(app.state.story.vars)[0] || 'hinweise', op: '+', val: 1 }) },
  handout: { name: 'Handout zeigen', make: () => ({ t: 'handout', id: '' }) },
  item: { name: 'Gegenstand geben', make: () => ({ t: 'item', name: 'Gegenstand', art: 'gi:key' }) },
  sfx: { name: 'Geräusch', make: () => ({ t: 'sfx', id: 'bell' }) },
  amb: { name: 'Atmosphäre', make: () => ({ t: 'amb', id: '' }) },
  scene: { name: 'Szene wechseln', make: () => ({ t: 'scene', id: app.state.scene }) },
  log: { name: 'Ins Protokoll schreiben', make: () => ({ t: 'log', text: '' }) },
};

/** Effektliste. change(fn) bekommt die frische Liste und speichert das Ergebnis. */
function FxList({ list = [], change, id, label }) {
  const set = (i, patch) => change((l) => l.map((e, j) => (j === i ? { ...e, ...patch } : e)));
  const s = app.state;
  const body = (e, i) => {
    const key = `${id}-${i}-${e.t}`;
    if (e.t === 'var') {
      return html`<${Draft} key=${key + 'v'} class="small" label="Variable" value=${e.v} list="se-vars" onSave=${(x) => set(i, { v: String(x).trim() })}/>
        <${Select} label="Rechnung" value=${e.op} options=${[['=', 'wird'], ['+', 'plus']]} onChange=${(op) => set(i, { op })}/>
        <${Draft} key=${key + 'w'} class="small se-num" label="Wert" value=${String(e.val ?? '')} onSave=${(x) => set(i, { val: Number.isFinite(+x) && x !== '' ? +x : x })}/>`;
    }
    if (e.t === 'item') {
      return html`<${ArtPicker} value=${e.art} size=${22} onChange=${(art) => set(i, { art })}/>
        <${Draft} key=${key} class="small" label="Gegenstand" value=${e.name} onSave=${(name) => set(i, { name })}/>`;
    }
    if (e.t === 'log') return html`<${Draft} key=${key} class="small" label="Text" value=${e.text} onSave=${(text) => set(i, { text })}/>`;
    const [options, none] = e.t === 'handout' ? [Object.values(s.handouts).map((h) => [h.id, h.title]), '– wählen –']
      : e.t === 'scene' ? [Object.values(s.scenes).map((x) => [x.id, x.name]), '– wählen –']
        : e.t === 'sfx' ? [SFX.map((x) => [x.id, x.name]), '– wählen –']
          : [AMBIENCES.map((x) => [x.id, x.name]), 'Stille'];
    return html`<${Select} label=${FX[e.t]?.name} value=${e.id} options=${options} none=${none} onChange=${(v) => set(i, { id: v })}/>`;
  };
  return html`<div class="se-list">
    ${list.map((e, i) => html`<div class="se-row" key=${i + e.t}><small>${FX[e.t]?.name || e.t}</small>${body(e, i)}
      <${Btn} small kind="ghost" icon="cross-mark" title="Effekt entfernen" onClick=${() => change((l) => l.filter((_, j) => j !== i))}/></div>`)}
    <${Menu} small label=${label || '+ Effekt'} items=${() => Object.values(FX).map((f) => ({ label: f.name, onClick: () => change((l) => [...l, f.make()]) }))}/>
  </div>`;
}

function CondList({ c, change }) {
  const set = (i, patch) => change((l) => l.map((q, j) => (j === i ? { ...q, ...patch } : q)));
  return html`<div class="se-list">
    ${(c.cond || []).map((q, i) => html`<div class="se-row" key=${i}><small>nur wenn</small>
      <${Draft} key=${`${c.id}-${i}v`} class="small" label="Variable" value=${q.v} list="se-vars" onSave=${(v) => set(i, { v: String(v).trim() })}/>
      <${Select} label="Vergleich" value=${q.op} options=${Object.entries(OPS)} onChange=${(op) => set(i, { op })}/>
      <${Draft} key=${`${c.id}-${i}w`} class="small se-num" label="Vergleichswert" value=${String(q.val ?? '')} onSave=${(x) => set(i, { val: Number.isFinite(+x) && x !== '' ? +x : x })}/>
      <${Btn} small kind="ghost" icon="cross-mark" title="Bedingung entfernen" onClick=${() => change((l) => l.filter((_, j) => j !== i))}/></div>`)}
    <${Btn} small onClick=${() => change((l) => [...l, { v: Object.keys(app.state.story.vars)[0] || 'hinweise', op: '>=', val: 1 }])}>+ Bedingung<//>
  </div>`;
}

function Choice({ nodeId, c, index, count }) {
  const fresh = () => nodeOf(nodeId)?.choices?.find((x) => x.id === c.id);
  const set = (patch) => patchChoice(nodeId, c.id, patch);
  const move = (d) => patchChoices(nodeId, (l) => { const out = [...l], i = out.findIndex((x) => x.id === c.id); [out[i], out[i + d]] = [out[i + d], out[i]]; return out; });
  const error = c.check && checkFormula(c.check.formula || '');
  return html`<fieldset class="se-choice">
    <legend>Entscheidung ${index + 1}</legend>
    <div class="row">
      <${Draft} key=${c.id} label="Text der Entscheidung" value=${c.text} onSave=${(text) => set({ text })}/>
      <${Btn} small kind="ghost" title="Nach oben" disabled=${!index} onClick=${() => move(-1)}>↑<//>
      <${Btn} small kind="ghost" title="Nach unten" disabled=${index === count - 1} onClick=${() => move(1)}>↓<//>
      <${Btn} small kind="ghost" icon="trash-can" title="Entscheidung löschen" onClick=${() => patchChoices(nodeId, (l) => l.filter((x) => x.id !== c.id))}/>
    </div>
    <label class="row"><small>führt zu</small><${Select} label="Ziel" value=${c.to} options=${nodeOptions()} none="– bleibt hier –" onChange=${(to) => set({ to })}/></label>
    <${CondList} c=${c} change=${(fn) => set({ cond: fn(fresh()?.cond || []) })}/>
    <${Toggle} label="Probe verlangen" checked=${!!c.check} onChange=${(on) => set({ check: on ? { formula: '1d20', dc: 10, fail: '' } : null })}/>
    ${c.check && html`<div class="se-check">
      <div class="row"><small>Wurf</small><${Draft} key=${c.id + 'f'} class="small" label="Würfelformel" value=${c.check.formula} onSave=${(formula) => set({ check: { ...fresh()?.check, formula } })}/>
        <small>Ziel</small><${Draft} key=${c.id + 'd'} type="number" class="small se-num" label="Zielwert" value=${c.check.dc} onSave=${(dc) => set({ check: { ...fresh()?.check, dc: +dc || 0 } })}/></div>
      ${error && html`<small class="se-error">${error}</small>`}
      <label class="row"><small>Misserfolg</small><${Select} label="Ziel bei Misserfolg" value=${c.check.fail} options=${nodeOptions()} none="– bleibt hier –"
        onChange=${(fail) => set({ check: { ...fresh()?.check, fail } })}/></label></div>`}
    <${FxList} id=${c.id} label=${c.check ? '+ Effekt bei Erfolg' : '+ Effekt'} list=${c.fx} change=${(fn) => set({ fx: fn(fresh()?.fx || []) })}/>
  </fieldset>`;
}

function NodeForm({ n, onSelect }) {
  const s = app.state;
  const set = (patch) => patchNode(n.id, patch);
  const duplicate = () => onSelect(createNode(n.x + 40, n.y + 40, {
    ...n, id: uid('n'), title: n.title + ' (Kopie)', seen: false, choices: (n.choices || []).map((c) => ({ ...c, id: uid('o') })),
  }));
  return html`<div class="se-form">
    <div class="row wrap">
      <${Btn} small kind="primary" icon="play-button" onClick=${() => { app.dispatch('story.goto', { id: n.id }); toast(`Die Runde ist jetzt bei „${n.title}“.`, { kind: 'ok' }); }}>Hier weiterspielen<//>
      <${Btn} small icon="flying-flag" disabled=${s.story.start === n.id} onClick=${() => storySet('start', n.id)}>Als Start<//>
      <${Btn} small onClick=${duplicate}>Verdoppeln<//>
      <${Btn} small kind="danger" icon="trash-can" title="Knoten löschen" onClick=${async () => { if (await deleteNode(n.id)) onSelect(''); }}/>
    </div>
    <div class="row"><${ArtPicker} value=${n.art} name=${n.title} size=${34} onChange=${(art) => set({ art })}/>
      <div class="grow"><${Draft} key=${n.id} label="Titel" value=${n.title} onSave=${(title) => set({ title })}/></div></div>
    <div class="row">
      <${Field} label="Art" class="grow"><${Select} label="Art" value=${n.kind} options=${Object.entries(KINDS).map(([k, v]) => [k, v.name])} onChange=${(kind) => set({ kind })}/><//>
      <${Field} label="Karte" class="grow"><${Select} label="Karte" value=${n.scene} options=${Object.values(s.scenes).map((x) => [x.id, x.name])} none="– bleibt –" onChange=${(scene) => set({ scene })}/><//>
      <${Field} label="Atmosphäre" class="grow"><${Select} label="Atmosphäre" value=${n.amb} options=${AMBIENCES.map((a) => [a.id, a.name])} none="– bleibt –" onChange=${(amb) => set({ amb })}/><//>
    </div>
    <${Field} label="Text für alle" hint="{name} setzt den Wert einer Variable ein. **fett**, *kursiv*.">
      <${Draft} key=${n.id + 't'} multiline rows="6" value=${n.text} onSave=${(text) => set({ text })}/><//>
    <${Field} label="Notizen nur für dich"><${Draft} key=${n.id + 'g'} multiline rows="4" value=${n.gm} onSave=${(gm) => set({ gm })}/><//>
    <h4>Beim Betreten</h4>
    <${FxList} id=${n.id} list=${n.fx} change=${(fn) => set({ fx: fn(nodeOf(n.id)?.fx || []) })}/>
    <h4>Entscheidungen</h4>
    ${(n.choices || []).map((c, i) => html`<${Choice} key=${c.id} nodeId=${n.id} c=${c} index=${i} count=${n.choices.length}/>`)}
    <${Btn} small kind="primary" onClick=${() => patchChoices(n.id, (l) => [...l, newChoice({ text: 'Neue Entscheidung' })])}>+ Entscheidung<//>
  </div>`;
}

function Overview({ onSelect }) {
  return html`<div class="se-form">
    <h4>Variablen</h4>
    <p class="hint">Damit merkt sich die Geschichte, was passiert ist: für Bedingungen, Proben (@name) und Texte ({name}).</p>
    <${VarList}/>
    <h4>Knoten</h4>
    <ul class="se-index">${nodeList().map((n) => html`<li key=${n.id}><button type="button" onClick=${() => onSelect(n.id, true)}>
      <${Icon} name=${KINDS[n.kind]?.icon}/><span>${n.title || 'Ohne Titel'}</span></button></li>`)}</ul>
  </div>`;
}

/* ───── Fenster ───── */

function Editor({ close }) {
  useApp();
  const [selected, setSelected] = useUI('editorNode', '');
  const root = useRef(null), api = useRef(null);
  const gone = !app.state || app.role !== 'gm';
  const node = gone ? null : nodeOf(selected);
  const select = (id, center) => { setSelected(id); if (center) api.current?.show(id); };

  useEffect(() => { if (gone) close(); }, [gone]);
  const keys = (e) => {
    const typing = e.target.closest?.('input,textarea,select');
    const k = e.key.toLowerCase();
    if (k === 'escape') {
      e.preventDefault();
      if (typing) { e.target.blur(); root.current.focus(); } else if (selected) { setSelected(''); root.current.focus(); } else close();
      return;
    }
    if (typing) return;
    if ((e.ctrlKey || e.metaKey) && (k === 'z' || k === 'y')) { e.preventDefault(); if (k === 'y' || e.shiftKey) app.redo(); else app.undo(); return; }
    const card = e.target.closest?.('[data-node]');
    const step = { arrowleft: [-20, 0], arrowright: [20, 0], arrowup: [0, -20], arrowdown: [0, 20] }[k];
    if ((k === 'delete' || k === 'backspace') && node) { e.preventDefault(); deleteNode(node.id).then((ok) => { if (ok) { setSelected(''); root.current?.focus(); } }); }
    else if (step && card && nodeOf(card.dataset.node)) { e.preventDefault(); const n = nodeOf(card.dataset.node); patchNode(n.id, { x: n.x + step[0], y: n.y + step[1] }); }
    else if (k === '+') api.current.zoom(1.2);
    else if (k === '-') api.current.zoom(1 / 1.2);
    else if (k === '0') api.current.fit();
  };
  const latest = useRef(keys);
  latest.current = keys;

  useEffect(() => {
    const before = document.activeElement;
    root.current?.focus();
    // Liegt der Fokus nirgends, dürfen die Kartenkürzel dahinter trotzdem nicht greifen.
    const lost = (e) => { if (e.target === document.body) { e.stopPropagation(); latest.current(e); } };
    addEventListener('keydown', lost, true);
    return () => { removeEventListener('keydown', lost, true); before?.focus?.(); };
  }, []);

  if (gone) return null;
  const add = (kind) => { const p = api.current.center(); select(createNode(p.x, p.y, { kind, scene: app.state.scene, title: 'Neuer Knoten' })); };
  return html`<div class="se" role="dialog" aria-modal="true" aria-label="Story-Editor" tabindex="-1" ref=${root}
      onKeyDown=${(e) => { e.stopPropagation(); keys(e); }}>
    <header class="se-bar">
      <h2><${Icon} name="family-tree"/>Story-Editor</h2>
      <${Menu} small kind="primary" label="+ Knoten" items=${Object.entries(KINDS).map(([k, x]) => ({ label: x.name, icon: x.icon, onClick: () => add(k) }))}/>
      <${Btn} small onClick=${() => { arrange(); setTimeout(() => api.current?.fit(), 50); }}>Anordnen<//>
      <${Btn} small icon="expand" title="Alles zeigen (0)" onClick=${() => api.current.fit()}/>
      <${Btn} small title="Verkleinern (−)" onClick=${() => api.current.zoom(1 / 1.25)}>−<//>
      <${Btn} small title="Vergrößern (+)" onClick=${() => api.current.zoom(1.25)}>+<//>
      <${Btn} small kind="ghost" icon="anticlockwise-rotation" title="Rückgängig (Strg+Z)" disabled=${!app.canUndo} onClick=${() => app.undo()}/>
      <${Btn} small kind="ghost" icon="clockwise-rotation" title="Wiederholen (Strg+Y)" disabled=${!app.canRedo} onClick=${() => app.redo()}/>
      <span class="spacer"></span>
      <span class="hint se-help">Vom Punkt rechts ziehen verbindet · Doppelklick: neuer Knoten</span>
      <${Btn} small icon="cross-mark" onClick=${close}>Schließen<//>
    </header>
    <datalist id="se-vars">${Object.keys(app.state.story.vars).map((k) => html`<option value=${k} key=${k}></option>`)}</datalist>
    <div class="se-main">
      <${Canvas} selected=${selected} onSelect=${select} api=${api}/>
      <aside class=${cx('se-inspector', node && 'open')} aria-label=${node ? 'Knoten bearbeiten' : 'Übersicht'}>
        ${node ? html`<${NodeForm} key=${node.id} n=${node} onSelect=${select}/>` : html`<${Overview} onSelect=${select}/>`}
      </aside>
    </div>
  </div>`;
}
