// Gemeinsames für Story-Reiter und Story-Editor: Knotenarten, Schreibzugriffe, Variablenliste.
import { html, useState, Btn, Draft, confirmBox, toast } from './common.js';
import { app } from '../app.js';
import { own, safeKey, newNode } from '../core/state.js';
import { toNum } from '../core/story.js';
import { pretty } from '../core/dice.js';
import { uid } from '../core/util.js';

export const KINDS = {
  scene: { name: 'Szene', icon: 'treasure-map', color: '#63b3aa' },
  choice: { name: 'Entscheidung', icon: 'direction-signs', color: '#e9b949' },
  fight: { name: 'Kampf', icon: 'crossed-swords', color: '#e0664d' },
  secret: { name: 'Geheimnis', icon: 'padlock', color: '#a996ee' },
  end: { name: 'Ende', icon: 'checkered-flag', color: '#d9d2c0' },
};
export const OPS = { '=': '=', '!=': '≠', '>=': '≥', '<=': '≤', '>': '>', '<': '<' };

export const condText = (conds) => (conds || []).filter((c) => c.v).map((c) => `${c.v} ${OPS[c.op] || c.op} ${c.val}`).join(' und ');
export const checkText = (check) => `${pretty(check.formula || '1d20')} ≥ ${check.dc ?? 0}`;

export const nodeOf = (id) => own(app.state.story.nodes, id);
export const nodeList = () => Object.values(app.state.story.nodes).sort((a, b) => a.x - b.x || a.y - b.y);
export const storySet = (key, value) => app.dispatch('set', { path: ['story', key], value });

/* Alle Änderungen lesen den frischen Stand: Eingabefelder speichern auch noch verspätet. */
export const patchNode = (id, value) => (nodeOf(id) ? app.dispatch('merge', { path: ['story', 'nodes', id], value }) : null);
export const patchChoices = (id, fn) => { const n = nodeOf(id); if (n) patchNode(id, { choices: fn(n.choices || []) }); };
export const patchChoice = (id, cid, value) => patchChoices(id, (list) => list.map((c) => (c.id === cid ? { ...c, ...value } : c)));
export const newChoice = (over = {}) => ({ id: uid('o'), text: 'Weiter', to: '', cond: [], check: null, fx: [], ...over });

const snap = (v) => Math.round(v / 10) * 10;

/** Legt einen Knoten an; `also` hängt weitere Aktionen an denselben Rückgängig-Schritt. */
export function createNode(x, y, over = {}, also = () => []) {
  const node = newNode({ title: 'Neuer Knoten', ...over, x: snap(x), y: snap(y) });
  const actions = [{ type: 'set', path: ['story', 'nodes', node.id], value: node }];
  if (!nodeOf(app.state.story.start)) actions.push({ type: 'set', path: ['story', 'start'], value: node.id });
  app.dispatch('batch', { actions: [...actions, ...also(node.id)] });
  return node.id;
}

export async function deleteNode(id) {
  const node = nodeOf(id);
  if (!node || !(await confirmBox(`„${node.title}“ löschen? Verbindungen dorthin werden gelöst.`, { ok: 'Löschen', danger: true }))) return false;
  const story = app.state.story;
  const actions = [{ type: 'del', path: ['story', 'nodes', id] }];
  for (const other of Object.values(story.nodes)) {
    if (other.id === id || !other.choices?.some((c) => c.to === id || c.check?.fail === id)) continue;
    const choices = other.choices.map((c) => ({ ...c, to: c.to === id ? '' : c.to, check: c.check?.fail === id ? { ...c.check, fail: '' } : c.check }));
    actions.push({ type: 'merge', path: ['story', 'nodes', other.id], value: { choices } });
  }
  for (const key of ['start', 'current']) if (story[key] === id) actions.push({ type: 'set', path: ['story', key], value: '' });
  app.dispatch('batch', { actions });
  return true;
}

export const showHandout = (id, to = 'all') => app.dispatch('handout.show', { id, to }).then((r) => {
  if (!r.error) toast(to === 'none' ? 'Handout ist wieder verdeckt.' : 'Handout gezeigt.', { kind: 'ok' });
});

/** Story-Variablen ansehen, ändern, anlegen. */
export function VarList({ compact }) {
  const vars = app.state.story.vars;
  const [name, setName] = useState('');
  const [value, setValue] = useState('0');
  const parse = (v) => toNum(v) ?? String(v);
  const add = (e) => {
    e.preventDefault();
    const key = name.trim();
    if (!safeKey(key)) return toast('Gib der Variable einen Namen.', { kind: 'error' });
    app.dispatch('set', { path: ['story', 'vars', key], value: parse(value) });
    setName('');
    setValue('0');
  };
  return html`<div class="st-vars">
    ${Object.entries(vars).map(([key, v]) => html`<div class="row" key=${key}>
      <code class="grow">${key}</code>
      <${Draft} key=${key} class="small" label=${'Wert von ' + key} value=${String(v)} onSave=${(x) => app.dispatch('set', { path: ['story', 'vars', key], value: parse(x) })}/>
      ${!compact && html`<${Btn} small kind="ghost" icon="trash-can" title=${key + ' löschen'} onClick=${() => app.dispatch('del', { path: ['story', 'vars', key] })}/>`}
    </div>`)}
    ${!compact && html`<form class="row" onSubmit=${add}>
      <input class="input small grow" placeholder="neue Variable" aria-label="Name der Variable" maxlength="60" value=${name} onInput=${(e) => setName(e.currentTarget.value)}/>
      <input class="input small" aria-label="Startwert" value=${value} onInput=${(e) => setValue(e.currentTarget.value)}/>
      <${Btn} small type="submit">Anlegen<//></form>`}
    ${compact && !Object.keys(vars).length && html`<p class="hint">Keine Variablen.</p>`}
  </div>`;
}
