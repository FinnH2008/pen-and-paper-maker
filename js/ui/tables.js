// Zufallstabellen (mitgelieferte übernehmen, eigene bearbeiten, offen oder verdeckt würfeln) und die Notizen der Spielleitung.
import { html, useState, Btn, Field, Draft, Empty, Text, Toggle, openModal, openMenu, confirmBox, toast, cx } from './common.js';
import { useApp, useUI } from '../app.js';
import { TABLES } from '../data/tables.js';
import { parseEntries, rollTable, findTable } from '../core/tables.js';
import { hasDice } from '../core/dice.js';
import { uid } from '../core/util.js';
import './chars.js'; // gemeinsame Styles (css/chars.css)

const byName = (a, b) => a.name.localeCompare(b.name, 'de');
const refs = (entries) => [...String(entries).matchAll(/\{([^{}]+)\}/g)].map((m) => m[1]).filter((r) => !hasDice(r));
const presetByName = (name) => TABLES.find((t) => t.name.toLowerCase() === name.trim().toLowerCase());

/** Übernimmt Vorlagen samt allem, worauf sie verweisen. */
async function adopt(app, presets) {
  const todo = [...presets], add = new Map();
  while (todo.length) {
    const p = todo.shift();
    if (add.has(p.id) || app.state.tables[p.id] || findTable(app.state.tables, p.name)) continue;
    add.set(p.id, { id: p.id, name: p.name, group: p.group, entries: p.entries.trim() });
    for (const r of refs(p.entries)) { const t = presetByName(r); if (t) todo.push(t); }
  }
  if (!add.size) return;
  const r = await app.dispatch('batch', { actions: [...add.values()].map((t) => ({ type: 'set', path: ['tables', t.id], value: t })) });
  if (!r.error) toast(add.size === 1 ? `„${[...add.values()][0].name}“ übernommen.` : `${add.size} Tabellen übernommen.`, { kind: 'ok' });
}

function Import() {
  const app = useApp();
  if (!app.state) return null;
  const have = (p) => !!(app.state.tables[p.id] || findTable(app.state.tables, p.name));
  const groups = [...new Set(TABLES.map((t) => t.group))];
  return html`<div class="import">${groups.map((g) => {
    const list = TABLES.filter((t) => t.group === g);
    return html`<section key=${g}><div class="row spread"><h4>${g}</h4>
      <${Btn} small disabled=${list.every(have)} onClick=${() => adopt(app, list)}>Alle ${g}<//></div>
      <div class="import-list">${list.map((t) => html`<button type="button" key=${t.id} class=${cx('import-item', have(t) && 'have')} disabled=${have(t)} onClick=${() => adopt(app, [t])}
        title=${parseEntries(t.entries).slice(0, 6).map((e) => e.text).join(' · ')}>${have(t) ? '✓ ' : '+ '}${t.name}</button>`)}</div></section>`;
  })}</div>`;
}

function Editor({ id }) {
  const app = useApp();
  const [probe, setProbe] = useState('');
  const t = app.state?.tables?.[id];
  if (!t) return html`<p class="hint">Diese Tabelle gibt es nicht mehr.</p>`;
  const set = (key, value) => app.dispatch('set', { path: ['tables', id, key], value });
  const entries = parseEntries(t.entries);
  const unknown = [...new Set(refs(t.entries).filter((r) => !r.includes('|') && !findTable(app.state.tables, r)))];
  const groups = [...new Set(Object.values(app.state.tables).map((x) => x.group).filter(Boolean))];
  return html`<div class="table-editor">
    <div class="row">
      <${Field} label="Name" class="grow"><${Draft} key="name" class="small" maxlength="100" value=${t.name} onSave=${(v) => v.trim() && set('name', v.trim())}/><//>
      <${Field} label="Gruppe"><${Draft} key="group" class="small" list="table-groups" maxlength="80" value=${t.group} onSave=${(v) => set('group', v.trim())}/><//></div>
    <datalist id="table-groups">${groups.map((g) => html`<option key=${g} value=${g}></option>`)}</datalist>
    <${Field} label=${`Einträge – einer je Zeile (${entries.length})`} hint="3x Ork = dreimal so wahrscheinlich · {Andere Tabelle} · {2d6} Goldstücke · [rot|grün|blau]">
      <${Draft} key="entries" multiline rows="12" maxlength="20000" value=${t.entries} onSave=${(v) => set('entries', v)}/><//>
    ${unknown.length > 0 && html`<p class="error">Diese Verweise zeigen ins Leere: ${unknown.join(', ')}</p>`}
    <div class="row"><${Btn} small icon="rolling-dices" disabled=${!entries.length} onClick=${() => setProbe(rollTable(app.state.tables, id))}>Probewurf<//>
      <span class="grow probe">${probe}</span></div></div>`;
}

const edit = (id) => openModal(() => html`<${Editor} id=${id}/>`, { title: 'Tabelle bearbeiten', wide: true });

function Tables({ app }) {
  const s = app.state;
  const [hidden, setHidden] = useUI('tableHidden', true);
  const [query, setQuery] = useUI('tableQuery', '');
  const q = query.trim().toLowerCase();
  const all = Object.values(s.tables || {}).filter((t) => !q || `${t.name} ${t.group}`.toLowerCase().includes(q)).sort(byName);
  const groups = [...new Set(all.map((t) => t.group || 'Eigene'))].sort((a, b) => a.localeCompare(b, 'de'));
  const results = Object.values(s.log).filter((e) => e.type === 'table').sort((a, b) => b.n - a.n).slice(0, 3);
  const roll = (t, secret = hidden) => app.dispatch('table.roll', { id: t.id, hidden: secret });
  const create = async () => {
    const id = uid('r');
    const r = await app.dispatch('set', { path: ['tables', id], value: { id, name: 'Neue Tabelle', group: 'Eigene', entries: '' } });
    if (!r.error) edit(id);
  };
  const menu = (e, t) => {
    const r = e.currentTarget.getBoundingClientRect();
    openMenu(r.left, r.bottom + 4, [
      { title: t.name },
      { label: 'Offen würfeln', icon: 'eyeball', onClick: () => roll(t, false) },
      { label: 'Verdeckt würfeln', icon: 'sight-disabled', onClick: () => roll(t, true) },
      { label: 'Bearbeiten', icon: 'quill-ink', onClick: () => edit(t.id) },
      { label: 'Verdoppeln', icon: 'two-shadows', onClick: () => { const id = uid('r'); app.dispatch('set', { path: ['tables', id], value: { ...t, id, name: t.name + ' (Kopie)' } }); } },
      '-',
      { label: 'Löschen', icon: 'trash-can', danger: true, onClick: async () => {
        if (await confirmBox(`Tabelle „${t.name}“ löschen?`, { ok: 'Löschen', danger: true })) app.dispatch('del', { path: ['tables', t.id] });
      } },
    ]);
  };
  return html`<div class="tables">
    <div class="row wrap">
      <${Btn} kind=${Object.keys(s.tables).length ? null : 'primary'} icon="files" class="import-btn" onClick=${() => openModal(() => html`<${Import}/>`, { title: 'Mitgelieferte Tabellen', wide: true })}>Vorlagen<//>
      <${Btn} icon="quill-ink" class="new-table" onClick=${create}>Neue Tabelle<//></div>
    <${Toggle} label="Verdeckt würfeln" hint=${hidden ? 'Das Ergebnis siehst nur du.' : 'Alle am Tisch sehen das Ergebnis.'} checked=${hidden} onChange=${setHidden}/>
    ${results.length > 0 && html`<ul class="results" aria-label="Letzte Ergebnisse" aria-live="polite">${results.map((e) => html`<li key=${e.id} class=${cx(e.hidden && 'secret')}>
      <div class="grow"><small>${e.name}${e.hidden ? ' · verdeckt' : ''}</small><${Text} text=${e.text}/></div>
      ${e.hidden && html`<${Btn} small kind="ghost" icon="eyeball" title="Allen im Chat zeigen" onClick=${() => app.dispatch('chat', { text: `**${e.name}:** ${e.text}` })
        .then((r) => r.error || toast('Steht jetzt im Chat.', { kind: 'ok' }))}/>`}</li>`)}</ul>`}
    ${Object.keys(s.tables).length > 6 && html`<input class="input small" type="search" aria-label="Tabellen durchsuchen" placeholder="Suchen …" value=${query} onInput=${(e) => setQuery(e.currentTarget.value)}/>`}
    ${!all.length && html`<${Empty} icon="perspective-dice-six-faces-random" title=${q ? 'Nichts gefunden' : 'Noch keine Tabellen'}>${q ? '' : 'Hol dir Namen, Gerüchte und Begegnungen aus den Vorlagen oder schreib eigene.'}<//>`}
    ${groups.map((g) => html`<section key=${g}><h4>${g}</h4><ul class="table-list">${all.filter((t) => (t.group || 'Eigene') === g).map((t) => html`<li key=${t.id}>
      <button type="button" class="table-roll" title=${t.name + ' würfeln'} onClick=${() => roll(t)}><span>${t.name}</span></button>
      <${Btn} small kind="ghost" icon="hamburger-menu" title=${'Mehr zu ' + t.name} aria-haspopup="menu" onClick=${(e) => menu(e, t)}/></li>`)}</ul></section>`)}
  </div>`;
}

function Notes({ app }) {
  const notes = Object.values(app.state.notes || {}).sort((a, b) => (b.n || 0) - (a.n || 0));
  const [open, setOpen] = useUI('noteOpen', {});
  const add = async () => {
    const id = uid('m'), n = 1 + Math.max(0, ...notes.map((x) => x.n || 0));
    const r = await app.dispatch('set', { path: ['notes', id], value: { id, title: '', text: '', n } });
    if (!r.error) setOpen({ ...app.get('noteOpen'), [id]: 'edit' });
  };
  return html`<div class="notes">
    <div class="row"><${Btn} icon="quill-ink" kind=${notes.length ? null : 'primary'} class="new-note" onClick=${add}>Neue Notiz<//></div>
    ${!notes.length && html`<${Empty} icon="notebook" title="Dein Notizbuch">Geheimnisse, Namen, offene Fäden – nur du siehst sie.<//>`}
    ${notes.map((x) => {
      const mode = open[x.id];
      const set = (key, value) => app.dispatch('set', { path: ['notes', x.id, key], value });
      const toggle = (next) => setOpen({ ...open, [x.id]: next });
      const remove = async () => {
        if (await confirmBox(`Notiz „${x.title || 'Ohne Titel'}“ löschen?`, { ok: 'Löschen', danger: true })) app.dispatch('del', { path: ['notes', x.id] });
      };
      return html`<article key=${x.id} class="note">
        <div class="row">
          <button type="button" class="note-caret" aria-expanded=${String(!!mode)} title=${mode ? 'Zuklappen' : 'Aufklappen'} onClick=${() => toggle(mode ? '' : x.text ? 'read' : 'edit')}>${mode ? '▾' : '▸'}</button>
          <${Draft} key=${x.id} class="small grow note-title" label="Titel der Notiz" placeholder="Titel" maxlength="200" value=${x.title} onSave=${(v) => set('title', v)}/>
          <${Btn} small kind="ghost" icon="trash-can" title="Notiz löschen" onClick=${remove}/></div>
        ${mode === 'edit' && html`<${Draft} key=${x.id + 'text'} multiline rows="8" label="Text der Notiz" placeholder="Schreib hier … (**fett**, - Liste)" maxlength="20000" value=${x.text} onSave=${(v) => set('text', v)}/>
          <div class="row end"><${Btn} small onClick=${() => toggle('read')}>Fertig<//></div>`}
        ${mode === 'read' && html`<${Text} text=${x.text}/><div class="row end"><${Btn} small onClick=${() => toggle('edit')}>Bearbeiten<//></div>`}
      </article>`;
    })}</div>`;
}

export default function Panel({ app }) {
  const [tab, setTab] = useUI('tablesTab', 'tables');
  if (!app.state || app.role !== 'gm') return null;
  return html`<div class="tables-panel">
    <div class="segmented" role="tablist" aria-label="Tabellen und Notizen">${[['tables', 'Tabellen'], ['notes', 'Notizen']].map(([v, n]) => html`<button type="button" key=${v}
      role="tab" aria-selected=${String(tab === v)} class=${cx(tab === v && 'on')} onClick=${() => setTab(v)}>${n}</button>`)}</div>
    ${tab === 'notes' ? html`<${Notes} app=${app}/>` : html`<${Tables} app=${app}/>`}</div>`;
}
