// Regelwerk-Editor der Spielleitung: Felder des Bogens, Zustände, Initiative, Schnellwürfe und Vorlagen.
import { html, useState, Btn, Art, Field, Toggle, Draft, Tabs, Empty, openModal, confirmBox, pickArt, toast, cx } from './common.js';
import { useApp } from '../app.js';
import { check, pretty } from '../core/dice.js';
import { uid } from '../core/util.js';
import { SYSTEMS } from '../data/systems.js';
import { VOICE_FX } from '../audio/voicefx.js';

const TYPES = {
  num: 'Zahl', bar: 'Leiste (z. B. Lebenspunkte)', text: 'Kurzer Text', long: 'Langer Text', check: 'Haken', pips: 'Punkte',
  select: 'Auswahl', calc: 'Berechneter Wert', dice: 'Würfelknopf',
};
const KEY = /^[\p{L}_][\p{L}\p{N}_]*$/u;
const slug = (name) => {
  const s = String(name).toLowerCase().replace(/ä/g, 'ae').replace(/ö/g, 'oe').replace(/ü/g, 'ue').replace(/ß/g, 'ss')
    .replace(/[^\p{L}\p{N}]+/gu, '_').replace(/^_+|_+$/g, '').slice(0, 40);
  return !s || /^[\p{L}_]/u.test(s) ? s : 'f_' + s;
};
const uniqueKey = (fields, base, id) => {
  const used = new Set(fields.filter((f) => f.id !== id).map((f) => String(f.key).toLowerCase()));
  let key = base, n = 2;
  while (used.has(key)) key = `${base}_${n++}`;
  return key;
};

/** Ersetzt @alt durch @neu in einer Formel (auch @alt.max). */
const rewrite = (formula, from, to) => String(formula || '').replace(/@([\p{L}_][\p{L}\p{N}_]*)/gu, (m, k) => (k.toLowerCase() === from.toLowerCase() ? '@' + to : m));
const unknownRefs = (formula, fields) => {
  const keys = new Set(fields.map((f) => String(f.key).toLowerCase()));
  return [...String(formula || '').matchAll(/@([\p{L}_][\p{L}\p{N}_]*)/gu)].map((m) => m[1]).filter((k) => !keys.has(k.toLowerCase()));
};
function problem(formula, fields) {
  if (!String(formula || '').trim()) return 'Hier fehlt die Formel.';
  const error = check(formula);
  if (error) return error;
  const unknown = unknownRefs(formula, fields);
  return unknown.length ? `Unbekannt: ${unknown.map((k) => '@' + k).join(', ')}` : '';
}

function Formula({ app, label, value, onSave, optional, id }) {
  const fields = app.state.system.fields;
  const error = optional && !value ? '' : problem(value, fields);
  return html`<${Field} label=${label} class=${cx(error && 'bad')}>
    <${Draft} key=${id} class="small" maxlength="300" value=${value || ''} onSave=${(v) => onSave(v.trim())}/>
    ${error ? html`<small class="error">${error}</small>` : value ? html`<small class="hint">${pretty(value)}</small>` : null}<//>`;
}

const save = (app, key, value) => app.dispatch('set', { path: ['system', key], value });
const patchField = (app, id, patch) => save(app, 'fields', app.state.system.fields.map((f) => (f.id === id ? { ...f, ...patch } : f)));

/** Kürzel ändern und alle Formeln mitziehen. */
function renameKey(app, id, key, more = {}) {
  const s = app.state, sys = s.system, from = sys.fields.find((f) => f.id === id)?.key;
  const fix = (v) => (from && v ? rewrite(v, from, key) : v);
  const fields = sys.fields.map((f) => {
    const out = f.id === id ? { ...f, ...more, key } : { ...f };
    if (out.formula) out.formula = fix(out.formula);
    if (out.roll) out.roll = fix(out.roll);
    return out;
  });
  const actions = [{ type: 'set', path: ['system'], value: { ...sys, fields, initiative: fix(sys.initiative), quick: (sys.quick || []).map(fix) } }];
  for (const c of Object.values(s.chars)) {
    for (const it of Object.values(c.items || {})) {
      if (it.roll && fix(it.roll) !== it.roll) actions.push({ type: 'set', path: ['chars', c.id, 'items', it.id, 'roll'], value: fix(it.roll) });
    }
  }
  app.dispatch('batch', { actions });
}

/** Passende Grundwerte, wenn der Typ wechselt. */
function retype(f, type) {
  const out = { ...f, type };
  const num = Number.isFinite(+f.def) && f.def !== '' && f.def !== null ? +f.def : null;
  if (type === 'num') out.def = num ?? 0;
  if (type === 'bar') { out.def = num || 10; out.max = +f.max || out.def; out.color = f.color || '#c0392b'; }
  if (type === 'pips') { out.def = 0; out.max = +f.max > 0 && +f.max <= 30 ? +f.max : 5; }
  if (type === 'text' || type === 'long') out.def = typeof f.def === 'string' ? f.def : '';
  if (type === 'check') out.def = false;
  if (type === 'select') { out.options = f.options?.length ? f.options : ['Erste', 'Zweite']; out.def = out.options[0]; }
  if (type === 'calc') { out.formula = f.formula || '0'; delete out.roll; }
  if (type === 'dice') out.roll = f.roll || '1d20';
  return out;
}

function FieldRule({ app, f, open, toggle, first, last }) {
  const [round, setRound] = useState(0);
  const fields = app.state.system.fields;
  const set = (patch) => patchField(app, f.id, patch);
  const move = (dir) => {
    const list = [...app.state.system.fields];
    const i = list.findIndex((x) => x.id === f.id);
    let j = i + dir;
    while (list[j] && (list[j].group || '') !== (f.group || '')) j += dir;
    if (!list[j]) return;
    [list[i], list[j]] = [list[j], list[i]];
    save(app, 'fields', list);
  };
  const remove = async () => {
    if (await confirmBox(`Feld „${f.name}“ entfernen? Die Werte auf den Bögen werden nicht mehr angezeigt.`, { ok: 'Entfernen', danger: true })) {
      save(app, 'fields', app.state.system.fields.filter((x) => x.id !== f.id));
    }
  };
  const rename = (name) => {
    name = name.trim().slice(0, 80);
    if (!name) return;
    const auto = f.key === slug(f.name) || /^neues_feld(_\d+)?$/.test(f.key);
    const key = auto && slug(name) ? uniqueKey(fields, slug(name), f.id) : f.key;
    if (key !== f.key) renameKey(app, f.id, key, { name }); else set({ name });
  };
  const setKey = (raw) => {
    const key = raw.trim().toLowerCase();
    if (!KEY.test(key) || uniqueKey(fields, key, f.id) !== key) {
      toast(KEY.test(key) ? `Das Kürzel „${key}“ ist schon vergeben.` : 'Ein Kürzel beginnt mit einem Buchstaben und hat keine Leerzeichen.', { kind: 'error' });
      return setRound(round + 1);
    }
    renameKey(app, f.id, key);
  };
  const num = (label, key, props = {}) => html`<${Field} label=${label}><${Draft} key=${f.id + key + f.type} type="number" class="small" value=${f[key] ?? ''}
    onSave=${(v) => set({ [key]: v === '' || !Number.isFinite(+v) ? 0 : +v })} ...${props}/><//>`;
  const roll = (optional) => html`<${Formula} app=${app} id=${f.id + 'roll'} label=${optional ? 'Würfelknopf (optional)' : 'Wurf'} optional=${optional} value=${f.roll}
    onSave=${(v) => set({ roll: v })}/>`;
  return html`<li class=${cx('rule', open && 'open')}>
    <div class="rule-head">
      <button type="button" class="rule-title" aria-expanded=${String(open)} onClick=${toggle}><strong>${f.name || 'Ohne Namen'}</strong><small>${TYPES[f.type]?.split(' (')[0]} · @${f.key}</small></button>
      <${Btn} small kind="ghost" title=${f.name + ' nach oben'} disabled=${first} onClick=${() => move(-1)}>▲<//>
      <${Btn} small kind="ghost" title=${f.name + ' nach unten'} disabled=${last} onClick=${() => move(1)}>▼<//>
      <${Btn} small kind="ghost" icon="trash-can" title=${f.name + ' entfernen'} onClick=${remove}/></div>
    ${open && html`<div class="rule-body">
      <${Field} label="Name"><${Draft} key=${f.id + 'name'} class="small" maxlength="80" delay=${60000} value=${f.name} onSave=${rename}/><//>
      <${Field} label="Art"><select class="input small" value=${f.type} onChange=${(e) => save(app, 'fields', app.state.system.fields.map((x) => (x.id === f.id ? retype(x, e.currentTarget.value) : x)))}>
        ${Object.entries(TYPES).map(([v, n]) => html`<option key=${v} value=${v} selected=${v === f.type}>${n}</option>`)}</select><//>
      <${Field} label="Abschnitt"><${Draft} key=${f.id + 'group'} class="small" list="rule-groups" maxlength="80" value=${f.group || ''} onSave=${(v) => set({ group: v.trim() })}/><//>
      <${Field} label="Kürzel (für Formeln)"><${Draft} key=${f.id + 'key' + round} class="small" maxlength="60" delay=${60000} value=${f.key} onSave=${setKey}/><//>
      ${f.type === 'num' && html`${num('Startwert', 'def')}${roll(true)}`}
      ${f.type === 'bar' && html`${num('Startwert', 'def')}${num('Höchstwert', 'max')}`}
      ${f.type === 'pips' && html`${num('Punkte', 'max', { min: 1, max: 30 })}${num('Startwert', 'def')}`}
      ${(f.type === 'bar' || f.type === 'pips') && html`<${Field} label="Farbe"><input type="color" class="rule-color" value=${/^#[0-9a-f]{6}$/i.test(f.color) ? f.color : '#c0392b'}
        onChange=${(e) => set({ color: e.currentTarget.value })}/><//>`}
      ${(f.type === 'text' || f.type === 'long') && html`<${Field} label="Vorgabe"><${Draft} key=${f.id + 'def'} class="small" value=${f.def || ''} onSave=${(v) => set({ def: v })}/><//>`}
      ${f.type === 'check' && html`<${Toggle} label="Anfangs angehakt" checked=${!!f.def} onChange=${(v) => set({ def: v })}/>`}
      ${f.type === 'select' && html`<${Field} label="Möglichkeiten (eine je Zeile)" class="wide"><${Draft} key=${f.id + 'opt'} multiline delay=${60000} value=${(f.options || []).join('\n')}
        onSave=${(v) => { const options = [...new Set(v.split('\n').map((x) => x.trim()).filter(Boolean))]; set({ options, def: options.includes(f.def) ? f.def : options[0] || '' }); }}/><//>`}
      ${f.type === 'calc' && html`<${Formula} app=${app} id=${f.id + 'formula'} label="Formel, z. B. floor((@st-10)/2)" value=${f.formula} onSave=${(v) => set({ formula: v })}/>`}
      ${f.type === 'dice' && roll(false)}
    </div>`}
  </li>`;
}

function Fields({ app }) {
  const [open, setOpen] = useState({});
  const fields = app.state.system.fields || [];
  const groups = new Map();
  for (const f of fields) {
    const g = f.group || '';
    if (!groups.has(g)) groups.set(g, []);
    groups.get(g).push(f);
  }
  const add = () => {
    const list = app.state.system.fields || [];
    const id = uid('f'), key = uniqueKey(list, 'neues_feld');
    save(app, 'fields', [...list, { id, key, name: 'Neues Feld', group: list.at(-1)?.group || 'Werte', type: 'num', def: 0 }]);
    setOpen({ ...open, [id]: true });
  };
  return html`<div class="rules-fields">
    <p class="hint">Diese Felder stehen auf jedem Bogen. In Formeln und Würfen nimmst du ihr Kürzel, z. B. 1W20+@kraft.</p>
    ${[...groups].map(([g, list]) => html`<section key=${g}><h4>${g || 'Ohne Abschnitt'}</h4><ul class="rule-list">
      ${list.map((f, i) => html`<${FieldRule} key=${f.id} app=${app} f=${f} first=${i === 0} last=${i === list.length - 1} open=${!!open[f.id]} toggle=${() => setOpen({ ...open, [f.id]: !open[f.id] })}/>`)}</ul></section>`)}
    ${!fields.length && html`<${Empty} icon="scroll-quill">Noch keine Felder.<//>`}
    <datalist id="rule-groups">${[...groups.keys()].filter(Boolean).map((g) => html`<option key=${g} value=${g}></option>`)}</datalist>
    <div class="row center"><${Btn} kind="primary" class="add-field" onClick=${add}>+ Neues Feld<//></div></div>`;
}

function ConditionRules({ app }) {
  const list = app.state.system.conditions || [];
  const patch = (id, p) => save(app, 'conditions', app.state.system.conditions.map((c) => (c.id === id ? { ...c, ...p } : c)));
  const icon = async (c) => { const art = await pickArt({ value: c.icon, color: c.color, kinds: ['gi', 'em'] }); if (art) patch(c.id, { icon: art }); };
  const add = () => save(app, 'conditions', [...(app.state.system.conditions || []), { id: uid('z'), name: 'Neuer Zustand', icon: 'gi:spell-book', color: '#8e44ad' }]);
  return html`<div>
    <p class="hint">Zustände heftest du an Figuren auf der Karte. Ein Stimmfilter verändert die Stimme der betroffenen Person im Sprach-Chat.</p>
    <ul class="rule-list">${list.map((c) => html`<li key=${c.id} class="rule cond-rule">
      <button type="button" class="cond-icon" title="Symbol wählen" aria-label=${'Symbol für ' + c.name} onClick=${() => icon(c)}><${Art} art=${c.icon} color=${c.color} name=${c.name} size=${28}/></button>
      <${Draft} key=${c.id} class="small grow" label="Name des Zustands" maxlength="80" value=${c.name} onSave=${(v) => v.trim() && patch(c.id, { name: v.trim() })}/>
      <input type="color" class="rule-color" aria-label=${'Farbe für ' + c.name} value=${/^#[0-9a-f]{6}$/i.test(c.color) ? c.color : '#8e44ad'} onChange=${(e) => patch(c.id, { color: e.currentTarget.value })}/>
      <select class="input small voice" aria-label=${'Stimmfilter für ' + c.name} value=${c.voice || ''} onChange=${(e) => patch(c.id, { voice: e.currentTarget.value })}>
        <option value="">Stimme bleibt</option>${VOICE_FX.map((v) => html`<option key=${v.id} value=${v.id} selected=${v.id === c.voice}>${v.name}</option>`)}</select>
      <${Btn} small kind="ghost" icon="trash-can" title=${c.name + ' entfernen'} onClick=${() => save(app, 'conditions', app.state.system.conditions.filter((x) => x.id !== c.id))}/>
    </li>`)}</ul>
    <div class="row center"><${Btn} kind="primary" onClick=${add}>+ Neuer Zustand<//></div></div>`;
}

function Rolls({ app }) {
  const sys = app.state.system;
  const bad = (sys.quick || []).map((q) => [q, problem(q, sys.fields)]).filter(([, e]) => e);
  return html`<div>
    <${Formula} app=${app} id="initiative" label="Initiative" value=${sys.initiative} onSave=${(v) => save(app, 'initiative', v || '1d20')}/>
    <${Field} label="Schnellwürfe im Chat (einer je Zeile)">
      <${Draft} key="quick" multiline rows="6" delay=${60000} value=${(sys.quick || []).join('\n')} onSave=${(v) => save(app, 'quick', v.split('\n').map((x) => x.trim()).filter(Boolean).slice(0, 50))}/><//>
    ${bad.map(([q, e]) => html`<p key=${q} class="error">${q}: ${e}</p>`)}
    <p class="hint">${'Beispiele: 1W20+@kraft · 4W6kh3 (beste drei) · (@kraft)W10>=8 (Erfolge zählen) · 1W100<=@wahrnehmung · 4dF'}</p></div>`;
}

function Basics({ app }) {
  const sys = app.state.system;
  const load = async (preset) => {
    if (!(await confirmBox(`Regelwerk durch „${preset.name}“ ersetzen? Felder, Zustände und Würfe werden ausgetauscht, die Figuren bleiben.`, { ok: 'Ersetzen', danger: true }))) return;
    await app.dispatch('set', { path: ['system'], value: structuredClone(preset) });
    toast(`Regelwerk „${preset.name}“ übernommen.`, { kind: 'ok' });
  };
  return html`<div>
    <${Field} label="Name des Regelwerks"><${Draft} key="name" class="small" maxlength="100" value=${sys.name} onSave=${(v) => save(app, 'name', v)}/><//>
    <${Field} label="Beschreibung"><${Draft} key="desc" multiline value=${sys.desc} onSave=${(v) => save(app, 'desc', v)}/><//>
    <h4>Vorlage übernehmen</h4>
    <ul class="rule-list">${SYSTEMS.map((p) => html`<li key=${p.id} class="rule preset"><div class="grow"><strong>${p.name}</strong><p class="hint">${p.desc}</p></div>
      <${Btn} small onClick=${() => load(p)}>Übernehmen<//></li>`)}</ul></div>`;
}

function Rules() {
  const app = useApp();
  const [tab, setTab] = useState('fields');
  if (!app.state || app.role !== 'gm') return null;
  const Body = { fields: Fields, conditions: ConditionRules, rolls: Rolls, basics: Basics }[tab];
  return html`<div class="rules">
    <${Tabs} label="Regelwerk" value=${tab} onChange=${setTab} tabs=${[
      { id: 'fields', name: 'Felder', icon: 'gi:scroll-quill' }, { id: 'conditions', name: 'Zustände', icon: 'gi:spell-book' },
      { id: 'rolls', name: 'Initiative & Würfe', icon: 'gi:rolling-dices' }, { id: 'basics', name: 'Vorlagen', icon: 'gi:files' }]}/>
    <${Body} app=${app}/></div>`;
}

export const openRules = () => openModal(() => html`<${Rules}/>`, { title: 'Regelwerk', wide: true });
