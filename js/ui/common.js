// Bausteine der Oberfläche. Signaturen stehen in ui/README.md. Nie innerHTML: alles läuft über Preact-Knoten.
import {
  h, html, render, useState, useReducer, useEffect, useLayoutEffect, useRef, useMemo, useCallback, useContext,
  createContext, useErrorBoundary,
} from '../lib/preact.js';
import { artUrl, onAssets, importFile, searchIcons, iconCats } from '../store/assets.js';
import { listAssets } from '../store/db.js';
import { COLORS } from '../core/util.js';
import { isArt } from '../core/state.js';

export {
  h, html, render, useState, useReducer, useEffect, useLayoutEffect, useRef, useMemo, useCallback, useContext,
  createContext, useErrorBoundary, COLORS,
};

export const cx = (...a) => a.filter(Boolean).join(' ');
const px = (v) => (typeof v === 'number' ? v + 'px' : v);
const useForce = () => useReducer((n) => n + 1, 0)[1];

/* ───── Symbole und Bilder ───── */

/** Zeichnet neu, sobald Symbole oder Dateien nachgeladen sind. */
export function useAssets() {
  const force = useForce();
  useLayoutEffect(() => onAssets(force), []);
}

const mask = (url) => (url ? { maskImage: `url("${url}")`, WebkitMaskImage: `url("${url}")` } : {});

export function Icon({ name, size, title, class: cls, style }) {
  useAssets();
  const url = name ? artUrl(name.includes(':') ? name : 'gi:' + name, '#000') : null;
  return html`<span class=${cx('icon', !url && 'loading', cls)} style=${{ '--s': size ? px(size) : null, ...mask(url), ...style }}
    role=${title ? 'img' : null} aria-label=${title} aria-hidden=${title ? null : 'true'} title=${title}></span>`;
}

const initials = (name) => String(name || '?').trim().split(/\s+/).slice(0, 2).map((w) => [...w][0] || '').join('').toUpperCase() || '?';

export function Art({ art, color, size, name, title, class: cls }) {
  useAssets();
  const style = { '--s': size ? px(size) : null };
  if (art?.startsWith('gi:')) {
    const url = artUrl(art, '#000');
    return html`<span class=${cx('art', 'art-gi', !url && 'loading', cls)} style=${style} title=${title}>
      <i style=${{ background: url ? color || 'currentColor' : 'transparent', ...mask(url) }}></i></span>`;
  }
  const url = art ? artUrl(art, color) : null;
  if (url) return html`<img class=${cx('art', cls)} style=${style} src=${url} alt=${title || name || ''} title=${title} draggable="false" referrerpolicy="no-referrer"/>`;
  return html`<span class=${cx('art', 'art-tx', cls)} style=${{ ...style, background: color || null }} title=${title} aria-hidden="true">${initials(name)}</span>`;
}

/* ───── Knöpfe, Felder ───── */

export function Btn({ icon, kind, small, active, class: cls, children, title, type = 'button', ...rest }) {
  const bare = children === undefined || children === null || children === false;
  return html`<button type=${type} class=${cx('btn', kind, small && 'small', active && 'on', bare && 'bare', cls)} title=${title}
    aria-label=${bare ? title : null} aria-pressed=${active === undefined ? null : String(!!active)} ...${rest}>
    ${icon && html`<${Icon} name=${icon}/>`}${!bare && html`<span>${children}</span>`}</button>`;
}

export const Field = ({ label, hint, group, children, class: cls }) => {
  const Tag = group ? 'div' : 'label';
  return html`<${Tag} class=${cx('field', cls)} role=${group ? 'group' : null} aria-label=${group ? label : null}>
    ${label && html`<span class="field-label">${label}</span>`}${children}${hint && html`<small class="hint">${hint}</small>`}<//>`;
};

export const Toggle = ({ checked, onChange, label, hint, disabled }) => html`<label class="toggle">
  <input type="checkbox" role="switch" checked=${!!checked} disabled=${disabled} onChange=${(e) => onChange(e.currentTarget.checked)}/>
  <span class="knob" aria-hidden="true"></span><span>${label}${hint && html`<small class="hint">${hint}</small>`}</span></label>`;

export const Slider = ({ label, value, min = 0, max = 1, step = 0.01, onInput, format }) => html`<label class="slider">
  <span class="field-label">${label}</span>
  <input type="range" min=${min} max=${max} step=${step} value=${value} onInput=${(e) => onInput(+e.currentTarget.value)}/>
  <output>${format ? format(value) : max === 1 ? Math.round(value * 100) + ' %' : value}</output></label>`;

export const Empty = ({ icon, title, children }) => html`<div class="empty">
  ${icon && html`<${Icon} name=${icon} size=${42}/>`}${title && html`<h3>${title}</h3>`}${children && html`<p>${children}</p>`}</div>`;

export const ColorPick = ({ value, onChange, label = 'Farbe', colors = COLORS }) => html`<div class="swatches" role="radiogroup" aria-label=${label}>
  ${colors.map((c) => html`<button type="button" key=${c} class=${cx('swatch', c === value && 'on')} style=${{ '--c': c }}
    role="radio" aria-checked=${String(c === value)} aria-label=${'Farbe ' + c} onClick=${() => onChange(c)}></button>`)}
  <input type="color" class="swatch custom" value=${/^#[0-9a-f]{6}$/i.test(value) ? value : '#888888'} title="Eigene Farbe"
    aria-label="Eigene Farbe" onChange=${(e) => onChange(e.currentTarget.value)}/></div>`;

/** Eingabe, die erst beim Verlassen, mit Enter oder nach kurzer Pause speichert. Je Datensatz mit key versehen. */
export function Draft({ value, onSave, multiline, type = 'text', delay = 500, class: cls, label, ...rest }) {
  const [text, setText] = useState(value ?? '');
  const edit = useRef(null); // { text, save } solange ungespeichert
  const timer = useRef(0);
  const commit = () => {
    clearTimeout(timer.current);
    const e = edit.current;
    if (!e) return;
    edit.current = null;
    const out = type === 'number' && e.text !== '' && Number.isFinite(+e.text) ? +e.text : e.text;
    if (out !== value) e.save(out);
  };
  const last = useRef(commit);
  last.current = commit;
  useEffect(() => { if (!edit.current) setText(value ?? ''); }, [value]);
  useEffect(() => () => last.current(), []);
  const props = {
    class: cx('input', cls), value: text, 'aria-label': label, ...rest,
    onInput: (e) => {
      const v = e.currentTarget.value;
      setText(v);
      edit.current = { text: v, save: edit.current?.save || onSave };
      clearTimeout(timer.current);
      timer.current = setTimeout(() => last.current(), delay);
    },
    onBlur: () => last.current(),
    onKeyDown: (e) => { if (e.key === 'Enter' && !multiline) last.current(); rest.onKeyDown?.(e); },
  };
  return multiline ? html`<textarea rows="4" ...${props}></textarea>` : html`<input type=${type} ...${props}/>`;
}

/** Reiter: tabs = [{ id, name, icon?, badge? }] */
export function Tabs({ tabs, value, onChange, label, class: cls }) {
  const move = (e) => {
    const d = { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[e.key];
    if (!d) return;
    e.preventDefault();
    const i = (tabs.findIndex((t) => t.id === value) + d + tabs.length) % tabs.length;
    onChange(tabs[i].id);
    e.currentTarget.children[i]?.focus();
  };
  return html`<div class=${cx('tabs', cls)} role="tablist" aria-label=${label} onKeyDown=${move}>
    ${tabs.map((t) => html`<button type="button" key=${t.id} role="tab" class=${cx('tab', t.id === value && 'on')}
      aria-selected=${String(t.id === value)} tabindex=${t.id === value ? 0 : -1} title=${t.name} data-tab=${t.id} onClick=${() => onChange(t.id)}>
      ${t.icon && html`<${Icon} name=${t.icon}/>`}<span class="tab-name">${t.name}</span>
      ${t.badge ? html`<span class="badge">${t.badge}</span>` : null}</button>`)}</div>`;
}

/** Sicheres Mini-Markdown: Überschriften, Listen, Zitate, ---, **fett**, *kursiv*, `Code`. */
function inline(s) {
  const out = [];
  const re = /\*\*([^*]+)\*\*|\*([^*\n]+)\*|(?<![\p{L}\p{N}])_([^_\n]+)_(?![\p{L}\p{N}])|`([^`\n]+)`/gu;
  let at = 0, m;
  while ((m = re.exec(s))) {
    if (m.index > at) out.push(s.slice(at, m.index));
    out.push(m[1] ? h('strong', null, inline(m[1])) : m[4] ? h('code', null, m[4]) : h('em', null, inline(m[2] || m[3])));
    at = re.lastIndex;
  }
  if (at < s.length) out.push(s.slice(at));
  return out;
}

export function Text({ text, class: cls }) {
  const nodes = useMemo(() => {
    const out = [];
    let para = [], list = null, quote = [];
    const flush = () => {
      if (para.length) out.push(h('p', null, para.flatMap((l, i) => (i ? [h('br'), ...inline(l)] : inline(l)))));
      if (list) out.push(h(list.tag, null, list.items.map((i) => h('li', null, inline(i)))));
      if (quote.length) out.push(h('blockquote', null, quote.flatMap((l, i) => (i ? [h('br'), ...inline(l)] : inline(l)))));
      para = []; list = null; quote = [];
    };
    for (const line of String(text ?? '').split('\n')) {
      let m;
      if (!line.trim()) flush();
      else if ((m = /^(#{1,3})\s+(.*)/.exec(line))) { flush(); out.push(h('h' + (m[1].length + 2), null, inline(m[2]))); }
      else if (/^\s*(---|\*\*\*)\s*$/.test(line)) { flush(); out.push(h('hr')); }
      else if ((m = /^\s*(?:([-*•])|\d+[.)])\s+(.*)/.exec(line))) {
        const tag = m[1] ? 'ul' : 'ol';
        if (para.length || quote.length || (list && list.tag !== tag)) flush();
        (list ??= { tag, items: [] }).items.push(m[2]);
      } else if ((m = /^>\s?(.*)/.exec(line))) { if (para.length || list) flush(); quote.push(m[1]); }
      else { if (list || quote.length) flush(); para.push(line); }
    }
    flush();
    return out;
  }, [text]);
  return html`<div class=${cx('md', cls)}>${nodes}</div>`;
}

/* ───── Ebenen: Fenster, Menüs, Hinweise ───── */

function Portal({ children }) {
  const el = useRef(null);
  useLayoutEffect(() => {
    el.current = document.body.appendChild(document.createElement('div'));
    return () => { render(null, el.current); el.current.remove(); };
  }, []);
  useLayoutEffect(() => { render(children, el.current); });
  return null;
}

const FOCUSABLE = 'button:not([disabled]),input:not([disabled]),select,textarea,[href],[tabindex]:not([tabindex="-1"])';
const modalStack = [];

function ModalBox({ title, onClose, footer, wide, class: cls, children }) {
  const box = useRef(null);
  useLayoutEffect(() => {
    const before = document.activeElement, me = box.current;
    modalStack.push(me);
    (me.querySelector('[autofocus]') || me.querySelector('.modal-body ' + FOCUSABLE.split(',').join(',.modal-body ')) || me).focus();
    return () => { modalStack.splice(modalStack.indexOf(me), 1); before?.focus?.(); };
  }, []);
  const keys = (e) => {
    if (modalStack.at(-1) !== box.current) return;
    if (e.key === 'Escape') { e.stopPropagation(); onClose?.(); }
    if (e.key !== 'Tab') return;
    const all = [...box.current.querySelectorAll(FOCUSABLE)].filter((x) => x.offsetParent !== null);
    const first = all[0], end = all.at(-1);
    if (e.shiftKey && (document.activeElement === first || document.activeElement === box.current)) { e.preventDefault(); end?.focus(); }
    else if (!e.shiftKey && document.activeElement === end) { e.preventDefault(); first?.focus(); }
  };
  return html`<div class="backdrop" onPointerDown=${(e) => { if (e.target === e.currentTarget) onClose?.(); }} onKeyDown=${keys}>
    <div class=${cx('modal', 'frame', wide && 'wide', cls)} role="dialog" aria-modal="true" aria-label=${title} tabindex="-1" ref=${box}>
      <header><h2>${title}</h2>${onClose && html`<button type="button" class="btn ghost bare close" title="Schließen" aria-label="Schließen" onClick=${onClose}>✕</button>`}</header>
      <div class="modal-body">${children}</div>
      ${footer && html`<footer>${footer}</footer>`}
    </div></div>`;
}

export const Modal = (props) => html`<${Portal}><${ModalBox} ...${props}/><//>`;

const layers = new Map(), toasts = new Map(), subs = new Set();
let seq = 0;
const bump = () => subs.forEach((f) => f());

/** Legt etwas über die Seite; render(close) → Knoten. Gibt close() zurück. */
export function openLayer(renderFn, onClosed) {
  const id = ++seq;
  const close = (value) => { if (layers.delete(id)) { bump(); onClosed?.(value); } };
  layers.set(id, { render: renderFn, close });
  bump();
  return close;
}

export const openModal = (body, { title = '', wide, class: cls, footer, onClose } = {}) =>
  openLayer((close) => html`<${ModalBox} title=${title} wide=${wide} class=${cls} footer=${footer?.(close)} onClose=${() => close()}>${body(close)}<//>`, onClose);

export function toast(text, { kind = 'info', ms } = {}) {
  if (!text) return;
  for (const [id, t] of toasts) if (t.text === text) toasts.delete(id);
  const id = ++seq;
  toasts.set(id, { text, kind });
  bump();
  setTimeout(() => { toasts.delete(id); bump(); }, ms ?? (kind === 'error' ? 5000 : 2800));
}

export function UiRoot() {
  const force = useForce();
  useLayoutEffect(() => { subs.add(force); force(); return () => subs.delete(force); }, []);
  return html`<div>${[...layers].map(([id, l]) => html`<div key=${id}>${l.render(l.close)}</div>`)}</div>
    <div class="toasts" role="status" aria-live="polite">${[...toasts].map(([id, t]) => html`<div key=${id} class=${cx('toast', t.kind)}>${t.text}</div>`)}</div>`;
}

export const confirmBox = (text, { title = 'Bist du sicher?', ok = 'Ja', cancel = 'Abbrechen', danger } = {}) => new Promise((resolve) => {
  openModal((close) => html`<p>${text}</p><div class="row end">
    <${Btn} onClick=${() => close(false)}>${cancel}<//>
    <${Btn} kind=${danger ? 'danger' : 'primary'} autofocus onClick=${() => close(true)}>${ok}<//></div>`,
  { title, onClose: (v) => resolve(v === true) });
});

function PromptForm({ close, label, value, placeholder, multiline, ok, type }) {
  const [v, setV] = useState(value);
  const submit = (e) => { e?.preventDefault(); close(v); };
  const props = {
    class: 'input', value: v, placeholder, autofocus: true, onInput: (e) => setV(e.currentTarget.value),
    onKeyDown: (e) => { if (e.key === 'Enter' && (!multiline || e.ctrlKey || e.metaKey)) submit(e); },
  };
  return html`<form onSubmit=${submit}><${Field} label=${label}>
      ${multiline ? html`<textarea rows="6" ...${props}></textarea>` : html`<input type=${type} ...${props}/>`}<//>
    <div class="row end"><${Btn} onClick=${() => close(null)}>Abbrechen<//><${Btn} type="submit" kind="primary">${ok}<//></div></form>`;
}

export const promptBox = (title, { label, value = '', placeholder, multiline, ok = 'OK', type = 'text' } = {}) => new Promise((resolve) => {
  openModal((close) => html`<${PromptForm} close=${close} label=${label} value=${value} placeholder=${placeholder} multiline=${multiline} ok=${ok} type=${type}/>`,
    { title, onClose: (v) => resolve(typeof v === 'string' ? v : null) });
});

function MenuBox({ x, y, items, close, replace }) {
  const box = useRef(null);
  useLayoutEffect(() => {
    const el = box.current, r = el.getBoundingClientRect();
    el.style.left = Math.max(6, Math.min(x, window.innerWidth - r.width - 6)) + 'px';
    el.style.top = Math.max(6, Math.min(y, window.innerHeight - r.height - 6)) + 'px';
    el.querySelector('button:not([disabled])')?.focus();
  }, [items]);
  useEffect(() => {
    const before = document.activeElement;
    return () => before?.focus?.({ preventScroll: true });
  }, []);
  const keys = (e) => {
    if (e.key === 'Escape' || e.key === 'Tab') { e.preventDefault(); e.stopPropagation(); close(); return; }
    const d = { ArrowDown: 1, ArrowUp: -1 }[e.key];
    if (!d) return;
    e.preventDefault();
    const all = [...box.current.querySelectorAll('button:not([disabled])')];
    all[(all.indexOf(document.activeElement) + d + all.length) % all.length]?.focus();
  };
  return html`<div class="menu-veil" onPointerDown=${(e) => { if (e.target === e.currentTarget) close(); }} onContextMenu=${(e) => e.preventDefault()}>
    <div class="menu frame" role="menu" ref=${box} style=${{ left: x + 'px', top: y + 'px' }} onKeyDown=${keys}>
      ${items.filter((i) => i !== false && i !== undefined).map((i) => {
        if (i === null || i === '-') return html`<hr/>`;
        if (i.title) return html`<div class="menu-title">${i.title}</div>`;
        return html`<button type="button" role=${i.checked === undefined ? 'menuitem' : 'menuitemcheckbox'} aria-checked=${i.checked === undefined ? null : String(!!i.checked)}
          class=${cx(i.danger && 'danger', i.checked && 'on')} disabled=${i.disabled}
          onClick=${() => { if (i.sub) return replace(i.sub); close(); i.onClick?.(); }}>
          ${i.art ? html`<${Art} art=${i.art} color=${i.color} name=${i.label} size=${20}/>` : html`<${Icon} name=${i.icon || (i.checked ? 'check-mark' : '')}/>`}
          <span class="menu-label">${i.label}</span>${i.sub && html`<span class="more">›</span>`}</button>`;
      })}
    </div></div>`;
}

/** Menü an Bildschirmkoordinaten. items: {label, icon?, onClick?, danger?, disabled?, checked?, sub?: items} | {title} | '-' */
export function openMenu(x, y, items) {
  let current = items;
  return openLayer((close) => html`<${MenuBox} x=${x} y=${y} items=${current} close=${() => close()}
    replace=${(next) => { current = next; bump(); }}/>`);
}

export function Menu({ label, icon, items, title, kind, small, class: cls }) {
  const open = (e) => {
    const r = e.currentTarget.getBoundingClientRect();
    openMenu(r.left, r.bottom + 4, typeof items === 'function' ? items() : items);
  };
  return html`<${Btn} icon=${icon} title=${title || label} kind=${kind} small=${small} class=${cls} aria-haspopup="menu" onClick=${open}>${label}<//>`;
}

/* ───── Dateien und Zwischenablage ───── */

export const pickFile = (accept, multiple = false) => new Promise((resolve) => {
  const input = Object.assign(document.createElement('input'), { type: 'file', accept: accept || '', multiple });
  input.onchange = () => resolve([...input.files]);
  input.oncancel = () => resolve([]);
  input.click();
});

export function downloadBlob(blob, filename) {
  const a = Object.assign(document.createElement('a'), { href: URL.createObjectURL(blob), download: filename.replace(/[\\/:*?"<>|]+/g, '_') });
  document.body.appendChild(a).click();
  a.remove();
  setTimeout(() => URL.revokeObjectURL(a.href), 30000);
}

export async function copyText(text, done = 'Kopiert.') {
  try { await navigator.clipboard.writeText(text); toast(done, { kind: 'ok' }); }
  catch { promptBox('Zum Kopieren markieren', { value: text, ok: 'Fertig' }); }
}

/* ───── Bildauswahl ───── */

const TABS = [
  { id: 'gi', name: 'Symbole', icon: 'sword-in-stone' }, { id: 'em', name: 'Bunte Bilder', icon: 'paint-brush' },
  { id: 'up', name: 'Eigene', icon: 'cloud-upload' }, { id: 'url', name: 'Link', icon: 'share' }, { id: 'tx', name: 'Initialen', icon: 'quill-ink' },
];

function IconGrid({ set, color, value, onPick }) {
  const [q, setQ] = useState('');
  const [cat, setCat] = useState('');
  const [cats, setCats] = useState([]);
  const [limit, setLimit] = useState(120);
  const [res, setRes] = useState({ total: 0, items: [] });
  useEffect(() => { if (set === 'em') iconCats().then(setCats, () => {}); }, [set]);
  useEffect(() => {
    let live = true;
    searchIcons(q, { set, cat: cat || undefined, limit }).then((r) => live && setRes(r), () => live && setRes({ total: 0, items: [], error: true }));
    return () => { live = false; };
  }, [set, q, cat, limit]);
  return html`<div class="row"><input class="input grow" type="search" autofocus placeholder="Suchen, z. B. Drache oder Schlüssel" aria-label="Suchen"
      value=${q} onInput=${(e) => { setQ(e.currentTarget.value); setLimit(120); }}/>
    ${set === 'em' && html`<select class="input" aria-label="Kategorie" value=${cat} onChange=${(e) => setCat(e.currentTarget.value)}>
      <option value="">Alle Kategorien</option>${cats.map((c) => html`<option value=${c}>${c}</option>`)}</select>`}</div>
    <div class="art-grid">${res.items.map((a) => html`<button type="button" key=${a} class=${cx(a === value && 'on')} title=${a.slice(3)} onClick=${() => onPick(a)}>
      <${Art} art=${a} color=${color} size=${36}/></button>`)}</div>
    ${!res.items.length && html`<p class="hint">${res.error ? 'Die Symbole konnten nicht geladen werden.' : 'Nichts gefunden.'}</p>`}
    ${res.total > res.items.length && html`<div class="row center"><${Btn} onClick=${() => setLimit(limit + 240)}>Mehr zeigen (${res.total - res.items.length})<//></div>`}`;
}

function Uploads({ value, onPick }) {
  const [list, setList] = useState(null);
  const load = () => listAssets().then((all) => setList(all.filter((a) => a.kind === 'image' && a.own !== false).sort((a, b) => b.created - a.created)), () => setList([]));
  useEffect(() => { load(); }, []);
  const add = async (files) => {
    let last;
    for (const f of files) try { last = await importFile(f); } catch (e) { toast(e.message, { kind: 'error' }); }
    if (files.length === 1 && last) onPick('up:' + last.id); else load();
  };
  return html`<div class="drop" onDragOver=${(e) => e.preventDefault()} onDrop=${(e) => { e.preventDefault(); add([...e.dataTransfer.files]); }}>
    <div class="row"><${Btn} kind="primary" icon="cloud-upload" onClick=${async () => add(await pickFile('image/*', true))}>Bild hochladen<//>
      <span class="hint">oder Dateien hierher ziehen</span></div>
    <div class="art-grid big">${(list || []).map((a) => html`<button type="button" key=${a.id} class=${cx('up:' + a.id === value && 'on')} title=${a.name}
      onClick=${() => onPick('up:' + a.id)}><${Art} art=${'up:' + a.id} name=${a.name} size=${72}/></button>`)}</div>
    ${list && !list.length && html`<p class="hint">Noch keine eigenen Bilder.</p>`}</div>`;
}

function ArtDialog({ close, value, color, kinds }) {
  const tabs = TABS.filter((t) => kinds.includes(t.id));
  const [tab, setTab] = useState(() => (tabs.find((t) => value?.startsWith(t.id + ':')) || tabs[0]).id);
  const [url, setUrl] = useState(value?.startsWith('url:') ? value.slice(4) : '');
  const [tx, setTx] = useState(value?.startsWith('tx:') ? value.slice(3) : '');
  const submit = (art) => (e) => {
    e.preventDefault();
    if (isArt(art)) close(art); else toast('Das geht so nicht. Links müssen mit https:// beginnen.', { kind: 'error' });
  };
  return html`<${Tabs} tabs=${tabs} value=${tab} onChange=${setTab} label="Bildquelle"/>
    <div class="art-pane">
      ${(tab === 'gi' || tab === 'em') && html`<${IconGrid} key=${tab} set=${tab} color=${color} value=${value} onPick=${close}/>`}
      ${tab === 'up' && html`<${Uploads} value=${value} onPick=${close}/>`}
      ${tab === 'url' && html`<form onSubmit=${submit('url:' + url.trim())}><${Field} label="Bildadresse (https)" hint="Mitspieler laden das Bild direkt von dort.">
        <input class="input" type="url" autofocus value=${url} placeholder="https://…" onInput=${(e) => setUrl(e.currentTarget.value)}/><//>
        <${Btn} type="submit" kind="primary">Übernehmen<//></form>`}
      ${tab === 'tx' && html`<form onSubmit=${submit('tx:' + tx.trim())}><${Field} label="Initialen (bis 2 Zeichen)">
        <input class="input" autofocus maxlength="2" value=${tx} onInput=${(e) => setTx(e.currentTarget.value)}/><//>
        <${Btn} type="submit" kind="primary">Übernehmen<//></form>`}
    </div>
    <div class="row end"><${Btn} icon="trash-can" kind="ghost" onClick=${() => close('')}>Kein Bild<//></div>`;
}

/** → art-String, '' (kein Bild) oder null (abgebrochen). */
export const pickArt = ({ value = '', color, kinds = ['gi', 'em', 'up', 'url', 'tx'] } = {}) => new Promise((resolve) => {
  openModal((close) => html`<${ArtDialog} close=${close} value=${value} color=${color} kinds=${kinds}/>`,
    { title: 'Bild wählen', wide: true, onClose: (v) => resolve(typeof v === 'string' ? v : null) });
});

export const ArtPicker = ({ value, color, onChange, kinds, name, size = 56, label = 'Bild wählen' }) => html`<button type="button" class="art-pick"
  title=${label} aria-label=${label} onClick=${async () => { const a = await pickArt({ value, color, kinds }); if (a !== null) onChange(a); }}>
  <${Art} art=${value} color=${color} name=${name} size=${size}/></button>`;
