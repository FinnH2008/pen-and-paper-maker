// Figuren: Bogen mit allen Feldtypen des Regelwerks, Gegenstände/Fähigkeiten, Zustände und die Bibliothek für NSC und Monster.
// Einige Bausteine (Leiste, Zustände, Vorlagen) nutzt auch combat.js.
import {
  html, useState, useRef, Btn, Art, Icon, Field, Toggle, Draft, Tabs, ColorPick, Empty, Text, ArtPicker,
  openModal, openMenu, confirmBox, promptBox, pickArt, toast, cx, COLORS,
} from './common.js';
import { useApp, useUI } from '../app.js';
import { rollDice } from './chat.js';
import { openRules } from './chars-rules.js';
import { fieldValue } from '../core/actions.js';
import { pretty } from '../core/dice.js';
import { uid } from '../core/util.js';

if (typeof document !== 'undefined' && !document.getElementById('chars-css')) {
  const link = Object.assign(document.createElement('link'), { id: 'chars-css', rel: 'stylesheet', href: new URL('../../css/chars.css', import.meta.url).href });
  document.head.append(link);
}

export const KINDS = { pc: 'Held', npc: 'NSC', monster: 'Monster' };
const PLURAL = { pc: 'Helden', npc: 'Nebenfiguren', monster: 'Monster' };
const LOOK = { pc: { art: 'gi:swordman', color: '#5b9bd5' }, npc: { art: 'gi:hooded-figure', color: '#e9b949' }, monster: { art: 'gi:goblin-head', color: '#e5533d' } };
const TEMPLATE_FOLDER = 'Vorlagen';

const byName = (a, b) => a.name.localeCompare(b.name, 'de', { numeric: true });
const isMine = (app, c) => c?.owners?.[app.me] === true;
const ownerNames = (s, c) => Object.keys(c.owners || {}).map((id) => s.players[id]?.name).filter(Boolean).join(', ');

export const hpField = (s) => {
  const f = s.system.fields || [];
  return f.find((x) => x.type === 'bar' && x.key === 'lp') || f.find((x) => x.type === 'bar');
};
export function openSheet(app, cid) { app.set('sheet', cid); app.set('tab', 'chars'); app.set('sideOpen', true); }
export const tokensOf = (app, cid) => Object.values(app.scene?.tokens || {}).filter((t) => t.char === cid);

export function showToken(app, t) {
  app.map?.focus(t.x, t.y);
  app.map?.select([t.id]);
  app.set('selection', [t.id]);
}

/** Spieler sehen Änderungen erst nach der Antwort des Hosts: schnelle Klicks rechnen auf dem zuletzt Gesendeten weiter. */
function useFlight() {
  const ref = useRef({ n: 0, v: undefined });
  return (read, next, send) => {
    const v = next(ref.current.n ? ref.current.v : read());
    ref.current = { n: ref.current.n + 1, v };
    return send(v).finally(() => { ref.current.n--; });
  };
}

const setValue = (app, cid, f, value) => app.dispatch('char.set', { id: cid, path: ['values', f.id], value });
const liveValue = (app, cid, f) => fieldValue(app.state, app.state.chars[cid], f);

/* ───── Leiste (Lebenspunkte und andere) ───── */

export function BarControl({ app, ch, field: f, compact, readOnly }) {
  const [amount, setAmount] = useState(1);
  const fly = useFlight();
  const v = fieldValue(app.state, ch, f);
  const pct = v.max > 0 ? Math.max(0, Math.min(100, (v.cur / v.max) * 100)) : 0;
  const change = (sign) => fly(() => liveValue(app, ch.id, f), (b) => {
    const d = sign * (Math.abs(+amount) || 1);
    let cur = b.cur + d;
    if (d > 0 && b.max > 0) cur = Math.min(cur, Math.max(b.max, b.cur));
    if (d < 0) cur = Math.max(cur, Math.min(0, b.cur));
    return { ...b, cur };
  }, (next) => setValue(app, ch.id, f, next));
  const edit = (key, raw) => {
    if (raw === '' || !Number.isFinite(+raw)) return;
    setValue(app, ch.id, f, { ...liveValue(app, ch.id, f), [key]: +raw });
  };
  const track = html`<div class="bar-track" role="meter" aria-label=${f.name} aria-valuemin="0" aria-valuemax=${v.max} aria-valuenow=${v.cur}>
    <i style=${{ width: pct + '%', background: f.color || '#c0392b' }}></i>${compact && html`<span>${f.name} ${v.cur}/${v.max}</span>`}</div>`;
  if (readOnly) {
    return html`<div class=${cx('bar-ctl', compact && 'compact')}>${!compact && html`<div class="bar-head"><span class="f-name">${f.name}</span><b>${v.cur} / ${v.max}</b></div>`}${track}</div>`;
  }
  const minus = html`<${Btn} small class="minus" title=${`${f.name} um ${amount || 1} verringern`} onClick=${() => change(-1)}>−<//>`;
  const plus = html`<${Btn} small class="plus" title=${`${f.name} um ${amount || 1} erhöhen`} onClick=${() => change(1)}>+<//>`;
  const step = html`<input class="input small amount" type="number" min="1" aria-label=${'Schrittweite für ' + f.name} title="Um wie viel" value=${amount}
    onInput=${(e) => setAmount(e.currentTarget.value)} onFocus=${(e) => e.currentTarget.select()}/>`;
  if (compact) return html`<div class="bar-ctl compact">${minus}${track}${step}${plus}</div>`;
  return html`<div class="bar-ctl">
    <div class="bar-head"><span class="f-name">${f.name}</span>
      <span class="bar-nums"><${Draft} key=${ch.id + f.id + 'c'} type="number" class="small num" label=${f.name + ' aktuell'} value=${v.cur} onSave=${(x) => edit('cur', x)}/>
        <span>/</span><${Draft} key=${ch.id + f.id + 'm'} type="number" class="small num" label=${f.name + ' höchstens'} value=${v.max} onSave=${(x) => edit('max', x)}/></span></div>
    ${track}
    <div class="row center">${minus}${step}${plus}</div></div>`;
}

/* ───── Zustände (liegen auf den Figuren der Karte) ───── */

function toggleCond(app, tokens, cond, on) {
  const path = (t) => ['scenes', app.sceneId, 'tokens', t.id, 'conds'];
  app.dispatch('batch', { actions: tokens.map((t) => (on ? { type: 'del', path: [...path(t), cond.id] } : { type: 'merge', path: path(t), value: { [cond.id]: true } })) });
}

export function Conditions({ app, tokens, hint }) {
  const gm = app.role === 'gm';
  const all = app.state.system.conditions || [];
  if (!all.length) return null;
  if (!tokens.length) return gm && hint ? html`<p class="hint conds-hint">Zustände gibt es, sobald die Figur auf der Karte steht.</p>` : null;
  const has = (c) => tokens.some((t) => t.conds?.[c.id]);
  const active = all.filter(has);
  if (!gm && !active.length) return null;
  const menu = (e) => {
    const r = e.currentTarget.getBoundingClientRect();
    openMenu(r.left, r.bottom + 4, all.map((c) => ({ label: c.name, art: c.icon, color: c.color, checked: has(c), onClick: () => toggleCond(app, tokens, c, has(c)) })));
  };
  return html`<div class="conds" aria-label="Zustände">
    ${active.map((c) => html`<button type="button" key=${c.id} class="cond" style=${{ '--c': c.color }} disabled=${!gm}
      title=${gm ? c.name + ' entfernen' : c.name} onClick=${() => toggleCond(app, tokens, c, true)}>
      <${Art} art=${c.icon} color=${c.color} name=${c.name} size=${18}/><span>${c.name}</span></button>`)}
    ${gm && html`<${Btn} small kind="ghost" class="add-cond" icon="spell-book" aria-haspopup="menu" onClick=${menu}>Zustand<//>`}</div>`;
}

/* ───── Felder des Bogens ───── */

function Pips({ app, ch, f }) {
  const fly = useFlight();
  const v = fieldValue(app.state, ch, f);
  const max = Math.max(1, Math.min(30, Math.round(+f.max || 5)));
  const set = (i) => fly(() => liveValue(app, ch.id, f), (b) => (b === i ? i - 1 : i), (next) => setValue(app, ch.id, f, next));
  return html`<div class="f wide" role="group" aria-label=${f.name}><span class="f-name">${f.name}</span>
    <div class="pips">${Array.from({ length: max }, (_, i) => html`<button type="button" key=${i} class=${cx('pip', i < v && 'on')}
      style=${f.color ? { '--c': f.color } : null} aria-pressed=${String(i < v)} aria-label=${`${f.name} ${i + 1}`} onClick=${() => set(i + 1)}></button>`)}</div></div>`;
}

function NumberField({ app, ch, f, roll }) {
  const fly = useFlight();
  const v = fieldValue(app.state, ch, f);
  const step = (d) => fly(() => liveValue(app, ch.id, f), (b) => b + d, (next) => setValue(app, ch.id, f, next));
  return html`<div class="f" role="group" aria-label=${f.name}><span class="f-name">${f.name}${roll}</span>
    <div class="num-row"><${Btn} small title=${f.name + ' verringern'} onClick=${() => step(-1)}>−<//>
      <${Draft} key=${ch.id + f.id} type="number" class="small num" label=${f.name} value=${v}
        onSave=${(x) => setValue(app, ch.id, f, x === '' || !Number.isFinite(+x) ? +f.def || 0 : +x)}/>
      <${Btn} small title=${f.name + ' erhöhen'} onClick=${() => step(1)}>+<//></div></div>`;
}

function FieldView({ app, ch, f }) {
  const roll = f.roll && f.type !== 'dice' && html`<button type="button" class="f-roll" title=${`${f.name} würfeln (${pretty(f.roll)})`}
    aria-label=${f.name + ' würfeln'} onClick=${() => rollDice(app, f.roll, { label: f.name, char: ch.id })}><${Icon} name="rolling-dices"/></button>`;
  const value = fieldValue(app.state, ch, f);
  const save = (v) => setValue(app, ch.id, f, v);
  switch (f.type) {
    case 'num': return html`<${NumberField} app=${app} ch=${ch} f=${f} roll=${roll}/>`;
    case 'bar': return html`<div class="f wide"><${BarControl} app=${app} ch=${ch} field=${f}/>${roll}</div>`;
    case 'pips': return html`<${Pips} app=${app} ch=${ch} f=${f}/>`;
    case 'calc': return html`<div class="f calc" title=${f.formula}><span class="f-name">${f.name}${roll}</span><output>${value}</output></div>`;
    case 'check': return html`<div class="f"><${Toggle} label=${f.name} checked=${value} onChange=${save}/>${roll}</div>`;
    case 'text': return html`<div class="f wide"><span class="f-name">${f.name}${roll}</span>
      <${Draft} key=${ch.id + f.id} class="small" label=${f.name} value=${value} maxlength="500" onSave=${save}/></div>`;
    case 'long': return html`<div class="f wide"><span class="f-name">${f.name}${roll}</span>
      <${Draft} key=${ch.id + f.id} multiline label=${f.name} value=${value} maxlength="4000" onSave=${save}/></div>`;
    case 'select': {
      const options = [...(f.options || [])];
      if (value && !options.includes(value)) options.unshift(value);
      return html`<div class="f"><span class="f-name">${f.name}${roll}</span>
        <select class="input small" aria-label=${f.name} value=${value} onChange=${(e) => save(e.currentTarget.value)}>
          <option value="">–</option>${options.map((o) => html`<option key=${o} value=${o} selected=${o === value}>${o}</option>`)}</select></div>`;
    }
    case 'dice': return html`<button type="button" class="f dice-field" onClick=${() => rollDice(app, f.roll || '1d20', { label: f.name, char: ch.id })}>
      <strong>${f.name}</strong><small>${pretty(f.roll || '1d20')}</small></button>`;
    default: return null;
  }
}

function Values({ app, ch }) {
  const groups = new Map();
  for (const f of app.state.system.fields || []) {
    const g = f.group || '';
    if (!groups.has(g)) groups.set(g, []);
    groups.get(g).push(f);
  }
  const gm = app.role === 'gm';
  if (!groups.size) {
    return html`<${Empty} icon="scroll-quill" title="Noch keine Felder">${gm ? 'Lege im Regelwerk fest, was auf den Bogen gehört.' : 'Die Spielleitung legt fest, was auf den Bogen gehört.'}<//>
      ${gm && html`<div class="row center"><${Btn} icon="cog" onClick=${() => openRules()}>Regelwerk bearbeiten<//></div>`}`;
  }
  return html`<div class="values">${[...groups].map(([g, fields]) => html`<section key=${g}>${g && html`<h4>${g}</h4>`}
    <div class="fgrid">${fields.map((f) => html`<${FieldView} key=${ch.id + f.id} app=${app} ch=${ch} f=${f}/>`)}</div></section>`)}</div>`;
}

/* ───── Gegenstände und Fähigkeiten ───── */

const CATS = [['item', 'Gegenstände', 'Gegenstand', 'knapsack'], ['skill', 'Fähigkeiten', 'Fähigkeit', 'skills']];

function Item({ app, ch, it, open, toggle }) {
  const set = (prop, value) => app.dispatch('char.set', { id: ch.id, path: ['items', it.id, prop], value });
  const fly = useFlight();
  const qty = (d) => fly(() => app.state.chars[ch.id]?.items?.[it.id]?.qty ?? 0, (q) => Math.max(0, q + d), (next) => set('qty', next));
  const art = async () => { const a = await pickArt({ value: it.art }); if (a !== null) set('art', a); };
  const remove = async () => {
    if (await confirmBox(`„${it.name}“ entfernen?`, { ok: 'Entfernen', danger: true })) app.dispatch('char.del', { id: ch.id, path: ['items', it.id] });
  };
  const give = (e) => {
    const r = e.currentTarget.getBoundingClientRect();
    const others = Object.values(app.state.chars).filter((c) => c.id !== ch.id).sort((a, b) => (b.kind === 'pc') - (a.kind === 'pc') || byName(a, b)).slice(0, 40);
    openMenu(r.left, r.bottom + 4, [{ title: 'Weitergeben an' }, ...others.map((c) => ({
      label: c.name, art: c.art, color: c.color,
      onClick: () => app.dispatch('batch', { actions: [
        { type: 'set', path: ['chars', c.id, 'items', it.id], value: it },
        { type: 'del', path: ['chars', ch.id, 'items', it.id] },
      ] }).then((res) => res.error || toast(`${it.name} liegt jetzt bei ${c.name}.`, { kind: 'ok' })),
    }))]);
  };
  return html`<li class=${cx('item', open && 'open')}>
    <div class="item-head">
      <button type="button" class="item-art" title="Bild wählen" aria-label=${'Bild für ' + it.name} onClick=${art}><${Art} art=${it.art || (it.cat === 'skill' ? 'gi:skills' : 'gi:swap-bag')} name=${it.name} size=${26}/></button>
      <button type="button" class="item-name" aria-expanded=${String(!!open)} onClick=${toggle}><strong>${it.name || 'Ohne Namen'}</strong>${it.roll && html`<small>${pretty(it.roll)}</small>`}</button>
      ${it.cat !== 'skill' && html`<div class="qty" role="group" aria-label=${'Anzahl ' + it.name}>
        <${Btn} small kind="ghost" title="Weniger" onClick=${() => qty(-1)}>−<//><output>${it.qty}</output><${Btn} small kind="ghost" title="Mehr" onClick=${() => qty(1)}>+<//></div>`}
      ${it.roll && html`<${Btn} small kind="primary" icon="rolling-dices" title=${it.name + ' würfeln'} onClick=${() => rollDice(app, it.roll, { label: it.name, char: ch.id })}/>`}
    </div>
    ${!open && it.text ? html`<p class="item-teaser">${it.text}</p>` : null}
    ${open && html`<div class="item-body">
      <${Field} label="Name"><${Draft} key=${it.id + 'n'} class="small" maxlength="120" value=${it.name} onSave=${(v) => set('name', v)}/><//>
      <${Field} label="Wurf (leer = keiner)"><${Draft} key=${it.id + 'r'} class="small" placeholder="z. B. 1W8+@mst" maxlength="300" value=${it.roll} onSave=${(v) => set('roll', v.trim())}/><//>
      <${Field} label="Beschreibung"><${Draft} key=${it.id + 't'} multiline maxlength="4000" value=${it.text} onSave=${(v) => set('text', v)}/><//>
      <div class="row spread">
        <${Btn} small kind="ghost" onClick=${() => set('cat', it.cat === 'skill' ? 'item' : 'skill')}>${it.cat === 'skill' ? 'Zu den Gegenständen' : 'Zu den Fähigkeiten'}<//>
        ${app.role === 'gm' && html`<${Btn} small kind="ghost" icon="trade" aria-haspopup="menu" onClick=${give}>Weitergeben<//>`}
        <${Btn} small kind="danger" icon="trash-can" onClick=${remove}>Entfernen<//></div></div>`}
  </li>`;
}

function Items({ app, ch }) {
  const [open, setOpen] = useState({});
  const all = Object.values(ch.items || {}).sort((a, b) => (a.n || 0) - (b.n || 0) || byName(a, b));
  const add = async (cat, label) => {
    const id = uid('i'), n = 1 + Math.max(0, ...all.map((i) => i.n || 0));
    const r = await app.dispatch('char.set', { id: ch.id, path: ['items', id], value: { id, name: label, qty: 1, art: '', text: '', roll: '', cat, n } });
    if (!r.error) setOpen((o) => ({ ...o, [id]: true }));
  };
  return html`<div class="items">${CATS.map(([cat, title, one, icon]) => {
    const list = all.filter((i) => (i.cat || 'item') === cat);
    return html`<section key=${cat}><div class="row spread"><h4>${title}</h4>
        <${Btn} small icon=${icon} onClick=${() => add(cat, cat === 'skill' ? 'Neue Fähigkeit' : 'Neuer Gegenstand')}>${one} dazu<//></div>
      ${list.length ? html`<ul>${list.map((it) => html`<${Item} key=${it.id} app=${app} ch=${ch} it=${it} open=${open[it.id]} toggle=${() => setOpen((o) => ({ ...o, [it.id]: !o[it.id] }))}/>`)}</ul>`
      : html`<p class="hint">Noch nichts dabei.</p>`}</section>`;
  })}</div>`;
}

/* ───── Bogen ───── */

/** Ändert Name, Bild oder Farbe. Die GM zieht Figuren auf der Karte gleich mit. */
function setLook(app, ch, key, value) {
  if (app.role !== 'gm') return app.dispatch('char.set', { id: ch.id, path: [key], value });
  if (key === 'name' && !String(value).trim()) return null;
  const actions = [{ type: 'char.set', id: ch.id, path: [key], value }];
  for (const [sid, scene] of Object.entries(app.state.scenes)) {
    for (const t of Object.values(scene.tokens)) if (t.char === ch.id && t[key] === ch[key]) actions.push({ type: 'set', path: ['scenes', sid, 'tokens', t.id, key], value });
  }
  return app.dispatch('batch', { actions });
}

const uniqueName = (chars, name, taken = new Set()) => {
  const used = new Set([...Object.values(chars).map((c) => c.name), ...taken]);
  if (!used.has(name)) return name;
  const base = name.replace(/ \d+$/, '');
  let n = 2;
  while (used.has(`${base} ${n}`)) n++;
  return `${base} ${n}`;
};

/** GM: legt `count` Kopien einer Figur an (eigene Lebenspunkte). → Promise<ids> */
export async function copyChar(app, source, count = 1, over = {}) {
  const taken = new Set(), ids = [], actions = [];
  for (let i = 0; i < count; i++) {
    const id = uid('c'), name = uniqueName(app.state.chars, over.name || source.name, taken);
    taken.add(name);
    ids.push(id);
    actions.push({ type: 'char.create', char: { ...structuredClone(source), owners: {}, shared: false, ...over, id, name } });
  }
  const r = await app.dispatch('batch', { actions });
  return r.error ? [] : ids;
}

async function removeChar(app, ch) {
  if (!(await confirmBox(`„${ch.name}“ endgültig löschen? (Rückgängig geht mit Strg+Z.)`, { ok: 'Löschen', danger: true }))) return;
  if (app.get('sheet') === ch.id) app.set('sheet', '');
  app.dispatch('del', { path: ['chars', ch.id] });
}

export function stampChar(app, ch) {
  app.set('tool', { id: 'stamp', token: { name: ch.name, art: ch.art, color: ch.color, size: 1, layer: 'token', char: ch.id } });
  if (window.innerWidth <= 820) app.set('sideOpen', false);
  toast(`Klick auf die Karte, um ${ch.name} abzusetzen.`);
}

const folders = (s) => [...new Set(Object.values(s.chars).map((c) => c.folder).filter(Boolean))].sort((a, b) => a.localeCompare(b, 'de'));
const moveTo = (app, ch, folder) => app.dispatch('char.set', { id: ch.id, path: ['folder'], value: folder });

function gmItems(app, ch, x, y) {
  const s = app.state, placed = tokensOf(app, ch.id)[0];
  return [
    { title: ch.name },
    { label: 'Bogen öffnen', icon: 'scroll-quill', onClick: () => openSheet(app, ch.id) },
    { label: 'Auf die Karte stellen', icon: 'meeple', onClick: () => stampChar(app, ch) },
    placed && { label: 'Auf der Karte zeigen', icon: 'position-marker', onClick: () => showToken(app, placed) },
    { label: 'In den Kampf', icon: 'crossed-swords', onClick: () => app.dispatch('combat.add', { chars: [ch.id] }).then((r) => r.error || toast(`${ch.name} kämpft mit.`, { kind: 'ok' })) },
    { label: 'Verdoppeln', icon: 'two-shadows', onClick: () => copyChar(app, ch) },
    { label: 'In Ordner', icon: 'open-folder', sub: [
      { label: 'Ohne Ordner', checked: !ch.folder, onClick: () => moveTo(app, ch, '') },
      ...folders(s).map((f) => ({ label: f, checked: ch.folder === f, onClick: () => moveTo(app, ch, f) })),
      { label: 'Neuer Ordner …', icon: 'open-folder', onClick: async () => {
        const name = (await promptBox('Neuer Ordner', { label: 'Name' }))?.trim();
        if (name) moveTo(app, ch, name.slice(0, 80));
      } },
    ] },
    ch.folder !== TEMPLATE_FOLDER && { label: 'Als Vorlage merken', icon: 'files', onClick: () => copyChar(app, ch, 1, { folder: TEMPLATE_FOLDER, name: ch.name })
      .then((ids) => ids.length && toast('Vorlage gespeichert.', { kind: 'ok' })) },
    placed && { label: 'Aussehen auf die Karte übertragen', icon: 'eyeball', onClick: () => app.dispatch('batch', {
      actions: tokensOf(app, ch.id).map((t) => ({ type: 'merge', path: ['scenes', app.sceneId, 'tokens', t.id], value: { name: ch.name, art: ch.art, color: ch.color } })),
    }) },
    '-',
    { label: 'Löschen', icon: 'trash-can', danger: true, onClick: () => removeChar(app, ch) },
  ].filter(Boolean);
}

const menuAt = (e, items) => {
  e.preventDefault();
  const r = e.currentTarget.getBoundingClientRect();
  openMenu(e.type === 'contextmenu' ? e.clientX : r.left, e.type === 'contextmenu' ? e.clientY : r.bottom + 4, items);
};

function MapButton({ app, ch }) {
  const placed = tokensOf(app, ch.id)[0];
  if (app.role === 'gm') return html`<${Btn} small icon="meeple" onClick=${() => stampChar(app, ch)}>Auf die Karte<//>`;
  return placed ? html`<${Btn} small icon="position-marker" onClick=${() => showToken(app, placed)}>Zeigen<//>`
    : html`<${Btn} small kind="primary" icon="meeple" onClick=${() => app.dispatch('token.place', { char: ch.id })}>Auf die Karte<//>`;
}

function Notes({ app, ch }) {
  const gm = app.role === 'gm';
  return html`<div>
    <${Field} label="Beschreibung" hint=${ch.kind === 'pc' ? 'Sehen alle am Tisch.' : ch.shared ? 'Sehen alle am Tisch.' : 'Sehen Spieler erst, wenn du die Figur zeigst (Reiter „Mehr“).'}>
      <${Draft} key=${ch.id + 'desc'} multiline maxlength="4000" value=${ch.desc} onSave=${(v) => app.dispatch('char.set', { id: ch.id, path: ['desc'], value: v })}/><//>
    ${gm && html`<${Field} label="Geheime Notizen" hint="Nur für die Spielleitung.">
      <${Draft} key=${ch.id + 'gm'} multiline maxlength="4000" value=${ch.gm} onSave=${(v) => app.dispatch('char.set', { id: ch.id, path: ['gm'], value: v })}/><//>`}
  </div>`;
}

function Details({ app, ch }) {
  const s = app.state, gm = app.role === 'gm';
  const set = (key, value) => app.dispatch('char.set', { id: ch.id, path: [key], value });
  const color = html`<${Field} label="Farbe" group><${ColorPick} value=${ch.color} onChange=${(c) => setLook(app, ch, 'color', c)}/><//>`;
  if (!gm) {
    const release = async () => {
      if (!(await confirmBox(`${ch.name} abgeben? Die Figur ist dann wieder frei.`, { ok: 'Abgeben' }))) return;
      app.set('sheet', '');
      app.dispatch('char.release', { id: ch.id });
    };
    return html`<div>${color}<${Btn} icon="exit-door" onClick=${release}>Figur abgeben<//></div>`;
  }
  const players = Object.values(s.players).sort(byName);
  return html`<div>
    <${Field} label="Art der Figur" group><div class="segmented" role="radiogroup" aria-label="Art der Figur">${Object.entries(KINDS).map(([k, n]) => html`<button type="button" key=${k}
      role="radio" aria-checked=${String(ch.kind === k)} class=${cx(ch.kind === k && 'on')} onClick=${() => set('kind', k)}>${n}</button>`)}</div><//>
    ${ch.kind !== 'pc' && html`<${Toggle} label="Für Spieler sichtbar" hint="Porträt, Name und Beschreibung – keine Werte." checked=${ch.shared} onChange=${(v) => set('shared', v)}/>`}
    <${Field} label="Wer spielt sie?" group>${players.length ? players.map((p) => html`<${Toggle} key=${p.id} label=${p.name} checked=${ch.owners?.[p.id] === true}
      onChange=${(on) => { const owners = { ...ch.owners }; if (on) owners[p.id] = true; else delete owners[p.id]; set('owners', owners); }}/>`)
    : html`<p class="hint">Noch sitzt niemand am Tisch.</p>`}<//>
    <${Field} label="Ordner"><${Draft} key=${ch.id + 'folder'} class="small" list="char-folders" maxlength="80" value=${ch.folder} onSave=${(v) => set('folder', v.trim())}/><//>
    <datalist id="char-folders">${folders(s).map((f) => html`<option key=${f} value=${f}></option>`)}</datalist>
    ${color}
    <div class="row wrap">
      <${Btn} small icon="two-shadows" onClick=${() => copyChar(app, ch).then((ids) => ids[0] && app.set('sheet', ids[0]))}>Verdoppeln<//>
      <${Btn} small kind="danger" icon="trash-can" onClick=${() => removeChar(app, ch)}>Löschen<//></div>
  </div>`;
}

/** Was man von fremden Figuren sieht. */
function Summary({ app, ch }) {
  const bars = (app.state.system.fields || []).filter((f) => f.type === 'bar' && ch.kind === 'pc');
  return html`<div class="summary">
    <${Art} art=${ch.art} color=${ch.color} name=${ch.name} size=${128}/>
    <h3>${ch.name}</h3><p class="hint">${ownerNames(app.state, ch) || KINDS[ch.kind]}</p>
    <${Conditions} app=${app} tokens=${tokensOf(app, ch.id)}/>
    ${bars.map((f) => html`<${BarControl} key=${f.id} app=${app} ch=${ch} field=${f} readOnly/>`)}
    ${ch.desc && html`<${Text} text=${ch.desc}/>`}</div>`;
}

function Sheet({ app, ch }) {
  const gm = app.role === 'gm', editable = gm || isMine(app, ch);
  const [tab, setTab] = useUI('sheetTab', 'values');
  const [hidden, setHidden] = useUI('hiddenRoll', null);
  const back = html`<${Btn} small kind="ghost" icon="return-arrow" onClick=${() => app.set('sheet', '')}>Alle Figuren<//>`;
  if (!editable) return html`<div class="sheet"><div class="row">${back}</div><${Summary} app=${app} ch=${ch}/></div>`;
  const secret = hidden ?? (gm && !!app.state.settings.gmRollsHidden);
  const tabs = [
    { id: 'values', name: 'Werte', icon: 'gi:scroll-quill' }, { id: 'items', name: 'Inventar', icon: 'gi:knapsack' },
    { id: 'notes', name: 'Notizen', icon: 'gi:quill-ink' }, { id: 'details', name: 'Mehr', icon: 'gi:cog' },
  ];
  const current = tabs.some((t) => t.id === tab) ? tab : 'values';
  const Body = { values: Values, items: Items, notes: Notes, details: Details }[current];
  return html`<div class="sheet">
    <div class="row spread">${back}<div class="row">
      <${Btn} small kind="ghost" icon=${secret ? 'sight-disabled' : 'eyeball'} active=${secret} onClick=${() => setHidden(!secret)}
        title=${secret ? 'Würfe vom Bogen sind verdeckt' : 'Würfe vom Bogen sehen alle'}/>
      <${MapButton} app=${app} ch=${ch}/>
      ${gm && html`<${Btn} small kind="ghost" icon="hamburger-menu" title="Mehr zur Figur" onClick=${(e) => menuAt(e, gmItems(app, ch))}/>`}</div></div>
    <header class="sheet-head" style=${{ '--c': ch.color }}>
      <${ArtPicker} key=${ch.id} value=${ch.art} color=${ch.color} name=${ch.name} size=${56} onChange=${(a) => setLook(app, ch, 'art', a)}/>
      <div class="grow"><${Draft} key=${ch.id} class="sheet-name" label="Name der Figur" maxlength="80" value=${ch.name}
          onSave=${(v) => v.trim() && setLook(app, ch, 'name', v.trim())}/>
        <p class="hint">${KINDS[ch.kind]}${ownerNames(app.state, ch) ? ' · ' + ownerNames(app.state, ch) : ''}${ch.folder ? ' · ' + ch.folder : ''}</p></div>
    </header>
    <${Conditions} app=${app} tokens=${tokensOf(app, ch.id)} hint/>
    <${Tabs} class="sub-tabs" label="Bogen" tabs=${tabs} value=${current} onChange=${setTab}/>
    <${Body} key=${ch.id} app=${app} ch=${ch}/>
  </div>`;
}

/* ───── Vorlagen ───── */

const T = (name, kind, art, lp, desc, items = []) => ({ name, kind, art: 'gi:' + art, lp, desc, items });
const TEMPLATES = [
  T('Goblin', 'monster', 'goblin-head', 7, 'Klein, gemein und selten allein.', [['Krummdolch', '1d6'], ['Kurzbogen', '1d6']]),
  T('Wolf', 'monster', 'wolf-head', 10, 'Jagt im Rudel und riecht Angst.', [['Biss', '2d4']]),
  T('Bandit', 'monster', 'bandit', 11, 'Will dein Gold, zur Not auch mehr.', [['Säbel', '1d8'], ['Armbrust', '1d8']]),
  T('Skelett', 'monster', 'skeleton', 9, 'Klappert, aber gibt nicht auf.', [['Rostiges Schwert', '1d6']]),
  T('Zombie', 'monster', 'shambling-zombie', 16, 'Langsam, zäh und hungrig.', [['Schlag', '1d6+1']]),
  T('Ork', 'monster', 'orc-head', 15, 'Laut, groß und streitlustig.', [['Große Axt', '1d12']]),
  T('Riesenspinne', 'monster', 'spider-alt', 14, 'Ihre Netze hängen höher als gedacht.', [['Giftbiss', '1d8']]),
  T('Kultist', 'monster', 'cultist', 9, 'Murmelt Namen, die man nicht nennt.', [['Opferdolch', '1d4+1']]),
  T('Geist', 'monster', 'ghost', 14, 'Kalt wie ein Grab im Januar.', [['Eiskalter Griff', '2d6']]),
  T('Troll', 'monster', 'troll', 40, 'Wunden schließen sich, während man zusieht.', [['Pranke', '2d6']]),
  T('Drache', 'monster', 'dragon-head', 90, 'Alt, klug und sehr auf seinen Hort bedacht.', [['Biss', '2d10'], ['Feueratem', '6d6']]),
  T('Kampfdrohne', 'monster', 'robot-golem', 14, 'Summt, zielt und fragt nicht.', [['Blaster', '2d6']]),
  T('Fremdwesen', 'monster', 'alien-stare', 18, 'Niemand hat es bisher von vorne beschrieben.', [['Klauen', '2d6']]),
  T('Wache', 'npc', 'guards', 12, 'Steht sich seit Stunden die Beine in den Bauch.', [['Speer', '1d6']]),
  T('Wirtsleute', 'npc', 'beer-stein', 8, 'Wissen alles, was im Ort geredet wird.'),
  T('Händler', 'npc', 'coins', 8, 'Hat genau das, was du suchst – zum Sonderpreis.'),
];

function fromTemplate(state, t) {
  const f = hpField(state);
  const values = {};
  if (f) {
    const base = +(f.def?.cur ?? f.def) || 10;
    const lp = Math.max(1, Math.round((t.lp * base) / 10));
    values[f.id] = { cur: lp, max: lp };
  }
  const items = Object.fromEntries(t.items.map(([name, roll], n) => { const id = uid('i'); return [id, { id, name, qty: 1, art: '', text: '', roll, cat: 'skill', n }]; }));
  return { name: t.name, kind: t.kind, art: t.art, color: LOOK[t.kind].color, desc: t.desc, values, items };
}

/** Auswahl aus eigenen und mitgelieferten Vorlagen; onDone(ids) bekommt die neuen Figuren. */
function Templates({ close, onDone, initial = 1 }) {
  const app = useApp();
  const [count, setCount] = useState(initial);
  const own = Object.values(app.state.chars).filter((c) => c.folder === TEMPLATE_FOLDER).sort(byName);
  const make = async (source, over) => {
    const ids = await copyChar(app, source, Math.max(1, Math.min(12, Math.round(+count) || 1)), over);
    if (!ids.length) return;
    close();
    onDone?.(ids);
  };
  const tile = (key, c, sub, onClick) => html`<button type="button" key=${key} class="template" onClick=${onClick}>
    <${Art} art=${c.art} color=${c.color} name=${c.name} size=${44}/><strong>${c.name}</strong><small>${sub}</small></button>`;
  const hp = hpField(app.state);
  return html`<div>
    <${Field} label="Wie viele?"><input class="input small count" type="number" min="1" max="12" value=${count} onInput=${(e) => setCount(e.currentTarget.value)}/><//>
    ${own.length > 0 && html`<h4>Eigene Vorlagen</h4><div class="templates">${own.map((c) => tile(c.id, c, KINDS[c.kind], () => make(c, { folder: '' })))}</div>`}
    <h4>Mitgeliefert</h4><div class="templates">${TEMPLATES.map((t) => {
      const c = fromTemplate(app.state, t);
      return tile(t.name, c, `${KINDS[t.kind]}${hp ? ` · ${c.values[hp.id].max} ${hp.name}` : ''}`, () => make(fromTemplate(app.state, t)));
    })}</div>
    <p class="hint">Jede Figur lässt sich über ihr Menü mit „Als Vorlage merken“ hier ablegen.</p></div>`;
}

export const openTemplates = (onDone, initial) => openModal((close) => html`<${Templates} close=${close} onDone=${onDone} initial=${initial}/>`, { title: 'Aus Vorlage', wide: true });

/* ───── Neue Figur ───── */

async function newByGm(app, kind) {
  const name = (await promptBox(`Neue Figur: ${KINDS[kind]}`, { label: 'Name', ok: 'Anlegen' }))?.trim();
  if (!name) return;
  const r = await app.dispatch('char.create', { char: { name: name.slice(0, 80), kind, ...LOOK[kind] } });
  if (r.result) { app.set('sheetTab', 'values'); app.set('sheet', r.result); }
}

function NewHero({ close }) {
  const app = useApp();
  const [name, setName] = useState('');
  const [art, setArt] = useState('gi:swordman');
  const [color, setColor] = useState(app.state.players[app.me]?.color || COLORS[4]);
  const [desc, setDesc] = useState('');
  const [busy, setBusy] = useState(false);
  const submit = async (e) => {
    e.preventDefault();
    if (!name.trim() || busy) return;
    setBusy(true);
    const r = await app.dispatch('char.create', { char: { name: name.trim(), art, color, desc } });
    setBusy(false);
    if (!r.result) return;
    close();
    app.set('sheetTab', 'values');
    app.set('sheet', r.result);
  };
  return html`<form onSubmit=${submit}>
    <div class="row"><${ArtPicker} value=${art} color=${color} name=${name} onChange=${setArt} size=${64}/>
      <div class="grow"><${Field} label="Name"><input class="input" name="hero" maxlength="80" autofocus value=${name} onInput=${(e) => setName(e.currentTarget.value)}/><//></div></div>
    <${Field} label="Farbe" group><${ColorPick} value=${color} onChange=${setColor}/><//>
    <${Field} label="Wer bist du?" hint="Aussehen, Herkunft, Macken – sehen alle."><textarea class="input" rows="3" maxlength="4000" value=${desc} onInput=${(e) => setDesc(e.currentTarget.value)}></textarea><//>
    <div class="row end"><${Btn} onClick=${() => close()}>Abbrechen<//><${Btn} type="submit" kind="primary" disabled=${!name.trim() || busy}>Figur anlegen<//></div></form>`;
}

/* ───── Liste ───── */

function Row({ app, ch, children, onMenu }) {
  const s = app.state, f = hpField(s);
  const showBar = f && (!ch.partial || ch.kind === 'pc');
  const v = showBar && fieldValue(s, ch, f);
  const sub = [KINDS[ch.kind], ownerNames(s, ch), tokensOf(app, ch.id).length ? 'auf der Karte' : ''].filter(Boolean).join(' · ');
  return html`<li class="char-row" style=${{ '--c': ch.color }} data-char=${ch.id} onContextMenu=${onMenu}>
    <button type="button" class="char-main" onClick=${() => app.set('sheet', ch.id)}>
      <${Art} art=${ch.art} color=${ch.color} name=${ch.name} size=${38}/>
      <span class="char-text"><strong>${ch.name}</strong><small>${sub}</small>
        ${showBar && html`<span class="mini-bar" title=${`${f.name} ${v.cur}/${v.max}`}><i style=${{ width: Math.max(0, Math.min(100, v.max ? (v.cur / v.max) * 100 : 0)) + '%', background: f.color }}></i></span>`}</span>
    </button>${children}</li>`;
}

function Library({ app }) {
  const s = app.state;
  const [query, setQuery] = useUI('charQuery', '');
  const [kind, setKind] = useUI('charKind', '');
  const [closed, setClosed] = useUI('charClosed', { [TEMPLATE_FOLDER]: true });
  const q = query.trim().toLowerCase();
  const list = Object.values(s.chars).filter((c) => (!kind || c.kind === kind) && (!q || `${c.name} ${c.folder}`.toLowerCase().includes(q))).sort(byName);
  const groups = [];
  const names = [...new Set(list.map((c) => c.folder).filter(Boolean))].sort((a, b) => (a === TEMPLATE_FOLDER) - (b === TEMPLATE_FOLDER) || a.localeCompare(b, 'de'));
  for (const k of Object.keys(KINDS)) {
    const chars = list.filter((c) => !c.folder && c.kind === k);
    if (chars.length) groups.push({ key: ':' + k, name: PLURAL[k], chars });
  }
  for (const f of names) groups.push({ key: f, name: f, folder: true, chars: list.filter((c) => c.folder === f) });
  const folderMenu = (name) => (e) => menuAt(e, [
    { label: 'Umbenennen', icon: 'quill-ink', onClick: async () => {
      const next = (await promptBox('Ordner umbenennen', { label: 'Name', value: name }))?.trim();
      if (next) app.dispatch('batch', { actions: Object.values(app.state.chars).filter((c) => c.folder === name).map((c) => ({ type: 'set', path: ['chars', c.id, 'folder'], value: next.slice(0, 80) })) });
    } },
    { label: 'Ordner auflösen', icon: 'open-folder', onClick: () => app.dispatch('batch', { actions: Object.values(app.state.chars).filter((c) => c.folder === name).map((c) => ({ type: 'set', path: ['chars', c.id, 'folder'], value: '' })) }) },
  ]);
  const create = (e) => menuAt(e, [
    { label: 'Held', art: LOOK.pc.art, color: LOOK.pc.color, onClick: () => newByGm(app, 'pc') },
    { label: 'Nebenfigur (NSC)', art: LOOK.npc.art, color: LOOK.npc.color, onClick: () => newByGm(app, 'npc') },
    { label: 'Monster', art: LOOK.monster.art, color: LOOK.monster.color, onClick: () => newByGm(app, 'monster') },
    '-',
    { label: 'Aus Vorlage …', icon: 'files', onClick: () => openTemplates((ids) => ids.length === 1 && app.set('sheet', ids[0])) },
  ]);
  return html`<div class="library">
    <div class="row">
      <${Btn} kind="primary" icon="character" class="new-char" aria-haspopup="menu" onClick=${create}>Neu<//>
      <${Btn} icon="files" onClick=${() => openTemplates()}>Vorlagen<//>
      <span class="grow"></span>
      <${Btn} icon="cog" class="rules-btn" onClick=${() => openRules()}>Regelwerk<//></div>
    <input class="input small" type="search" aria-label="Figuren durchsuchen" placeholder="Suchen …" value=${query} onInput=${(e) => setQuery(e.currentTarget.value)}/>
    <div class="segmented" role="radiogroup" aria-label="Welche Figuren">${[['', 'Alle'], ['pc', 'Helden'], ['npc', 'NSC'], ['monster', 'Monster']].map(([k, n]) => html`<button type="button" key=${k}
      role="radio" aria-checked=${String(kind === k)} class=${cx(kind === k && 'on')} onClick=${() => setKind(k)}>${n}</button>`)}</div>
    ${!list.length && html`<${Empty} icon="character" title=${q || kind ? 'Nichts gefunden' : 'Noch niemand da'}>${q || kind ? 'Probier eine andere Suche.' : 'Lege Helden, Nebenfiguren und Monster an – oder lass deine Mitspieler ihre Helden selbst bauen.'}<//>`}
    ${groups.map((g) => {
      const shut = !q && closed[g.key];
      return html`<section class="char-group" key=${g.key}>
        <div class="group-head">
          <button type="button" aria-expanded=${String(!shut)} onClick=${() => setClosed({ ...closed, [g.key]: !shut })} onContextMenu=${g.folder ? folderMenu(g.name) : null}>
            <span class="caret">${shut ? '▸' : '▾'}</span>${g.folder && html`<${Art} art="gi:open-folder" size=${16}/>`}<h4>${g.name}</h4><small>${g.chars.length}</small></button>
          ${g.folder && html`<${Btn} small kind="ghost" icon="hamburger-menu" title=${'Ordner ' + g.name} onClick=${folderMenu(g.name)}/>`}</div>
        ${!shut && html`<ul class="char-list">${g.chars.map((c) => html`<${Row} key=${c.id} app=${app} ch=${c} onMenu=${(e) => menuAt(e, gmItems(app, c))}>
          <${Btn} small kind="ghost" icon="meeple" title=${c.name + ' auf die Karte stellen'} onClick=${() => stampChar(app, c)}/>
          <${Btn} small kind="ghost" icon="hamburger-menu" title=${'Mehr zu ' + c.name} onClick=${(e) => menuAt(e, gmItems(app, c))}/><//>`)}</ul>`}
      </section>`;
    })}</div>`;
}

function Party({ app }) {
  const s = app.state;
  const all = Object.values(s.chars).sort(byName);
  const mine = all.filter((c) => isMine(app, c));
  const free = all.filter((c) => !isMine(app, c) && c.kind === 'pc' && !Object.values(c.owners || {}).includes(true));
  const group = all.filter((c) => !isMine(app, c) && c.kind === 'pc' && !free.includes(c));
  const known = all.filter((c) => !isMine(app, c) && c.kind !== 'pc');
  const claim = async (c) => {
    const r = await app.dispatch('char.claim', { id: c.id });
    if (!r.error) { app.set('sheet', c.id); toast(`Du spielst jetzt ${c.name}.`, { kind: 'ok' }); }
  };
  const section = (title, chars, extra) => chars.length > 0 && html`<section class="char-group"><h4>${title}</h4>
    <ul class="char-list">${chars.map((c) => html`<${Row} key=${c.id} app=${app} ch=${c}>${extra?.(c)}<//>`)}</ul></section>`;
  const create = () => openModal((close) => html`<${NewHero} close=${close}/>`, { title: 'Deine neue Figur' });
  return html`<div class="library">
    ${!mine.length && html`<${Empty} icon="character" title="Wer bist du heute Abend?">${free.length ? 'Übernimm einen freien Helden' : ''}${free.length && s.settings.createChars ? ' oder ' : ''}${s.settings.createChars ? 'erschaff deine eigene Figur.' : free.length ? '.' : 'Die Spielleitung teilt dir eine Figur zu.'}<//>`}
    ${s.settings.createChars && html`<div class="row center"><${Btn} kind=${mine.length ? null : 'primary'} icon="character" class="new-char" onClick=${create}>Neue Figur<//></div>`}
    ${section('Meine Figuren', mine, (c) => html`<${MapButton} app=${app} ch=${c}/>`)}
    ${section('Freie Helden', free, (c) => html`<${Btn} small kind="primary" onClick=${() => claim(c)}>Übernehmen<//>`)}
    ${section('Die Gruppe', group)}
    ${section('Bekannte Gesichter', known)}
  </div>`;
}

export default function Panel({ app }) {
  const [sheet] = useUI('sheet', '');
  const s = app.state;
  if (!s) return null;
  const ch = sheet ? s.chars[sheet] : null;
  return html`<div class="chars">${ch ? html`<${Sheet} key=${ch.id} app=${app} ch=${ch}/>` : app.role === 'gm' ? html`<${Library} app=${app}/>` : html`<${Party} app=${app}/>`}</div>`;
}
