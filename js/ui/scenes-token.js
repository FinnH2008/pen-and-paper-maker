// Eigenschaften der auf der Karte ausgewählten Figuren und Objekte.
import { html, Btn, Art, Field, Toggle, Slider, ColorPick, Draft, ArtPicker, Empty, cx } from './common.js';
import { uid } from '../core/util.js';

const SIZES = [[0.5, 'Winzig'], [1, 'Normal'], [2, 'Groß'], [3, 'Riesig'], [4, 'Gewaltig']];
const LINKS = [['scene', 'Szene'], ['node', 'Story-Karte'], ['handout', 'Handout']];

const Seg = ({ label, value, items, onChange }) => html`<div class="segmented" role="radiogroup" aria-label=${label}>
  ${items.map(([v, name]) => html`<button type="button" key=${v} role="radio" aria-checked=${String(value === v)} class=${cx(value === v && 'on')} onClick=${() => onChange(v)}>${name}</button>`)}</div>`;

export default function TokenEditor({ app }) {
  const s = app.state, scene = app.scene;
  const tokens = (app.ui.selection || []).map((id) => scene.tokens[id]).filter(Boolean);
  if (!tokens.length) {
    return html`<${Empty} icon="arrow-cursor" title="Nichts ausgewählt">Klick eine Figur oder ein Objekt auf der Karte an. Mit Umschalt oder einem Rahmen wählst du mehrere.<//>`;
  }
  const t = tokens[0], many = tokens.length > 1, id = t.id;
  const base = (tid) => ['scenes', app.sceneId, 'tokens', tid];
  const merge = (value) => app.dispatch('batch', { actions: tokens.map((o) => ({ type: 'merge', path: base(o.id), value })) });
  const all = (key) => tokens.every((o) => o[key]);
  const conds = s.system.conditions || [];
  const toggleCond = (c) => {
    const on = tokens.every((o) => o.conds?.[c.id]);
    app.dispatch('batch', { actions: tokens.map((o) => (on ? { type: 'del', path: [...base(o.id), 'conds', c.id] } : { type: 'merge', path: [...base(o.id), 'conds'], value: { [c.id]: true } })) });
  };
  const duplicate = () => {
    const copies = tokens.map((o) => ({ ...o, id: uid('t'), x: Math.min(o.x + 1, scene.w - 0.5) }));
    app.dispatch('batch', { actions: copies.map((o) => ({ type: 'set', path: base(o.id), value: o })) })
      .then(() => app.set('selection', copies.map((o) => o.id)));
  };
  const targets = {
    scene: Object.values(s.scenes).map((x) => [x.id, x.name]),
    node: Object.values(s.story.nodes).map((x) => [x.id, x.title]),
    handout: Object.values(s.handouts).map((x) => [x.id, x.title]),
  };
  const link = t.link;
  const chars = Object.values(s.chars).sort((a, b) => a.name.localeCompare(b.name, 'de'));

  return html`<div class="sc-token" key=${tokens.map((o) => o.id).join()}>
    <div class="row">
      ${many ? html`<${Art} art=${t.art} color=${t.color} name=${t.name} size=${52}/><strong class="grow">${tokens.length} ausgewählt – Änderungen gelten für alle</strong>`
    : html`<${ArtPicker} value=${t.art} color=${t.color} name=${t.name} size=${52} label="Bild der Figur ändern" onChange=${(art) => merge({ art })}/>
        <${Field} label="Name" class="grow"><${Draft} key=${id} value=${t.name} maxLength="80" class="small" onSave=${(name) => app.dispatch('merge', { path: base(id), value: { name } })}/><//>`}
    </div>
    <${Seg} label="Art" value=${t.layer} items=${[['token', 'Figur'], ['prop', 'Objekt']]} onChange=${(layer) => merge({ layer })}/>
    <${Field} label="Farbe" group><${ColorPick} value=${t.color} onChange=${(color) => merge({ color })}/><//>
    <${Field} label="Größe" group><${Seg} label="Größe" value=${t.size} items=${SIZES} onChange=${(size) => merge({ size })}/><//>
    <${Slider} label="Feinmaß" min=${0.25} max=${8} step=${0.25} value=${t.size} format=${(v) => v + ' F'} onInput=${(size) => merge({ size })}/>
    <${Slider} label="Drehung" min=${0} max=${345} step=${15} value=${((t.rot % 360) + 360) % 360} format=${(v) => v + '°'} onInput=${(rot) => merge({ rot })}/>
    <${Slider} label="Licht" min=${0} max=${24} step=${1} value=${t.light} format=${(v) => (v ? v + ' F' : 'aus')} onInput=${(light) => merge({ light })}/>
    <${Slider} label="Sichtweite" min=${0} max=${30} step=${1} value=${t.vision} format=${(v) => (v ? v + ' F' : 'Std.')} onInput=${(vision) => merge({ vision })}/>
    <div class="sc-toggles">
      <${Toggle} label="Versteckt" checked=${all('hidden')} onChange=${(hidden) => merge({ hidden })}/>
      <${Toggle} label="Festgesetzt" checked=${all('locked')} onChange=${(locked) => merge({ locked })}/>
      <${Toggle} label="Gespiegelt" checked=${all('flip')} onChange=${(flip) => merge({ flip })}/>
    </div>
    ${conds.length > 0 && html`<${Field} label="Zustände" group><div class="sc-chips">${conds.map((c) => {
      const on = tokens.every((o) => o.conds?.[c.id]);
      return html`<button type="button" key=${c.id} class=${cx('sc-chip', on && 'on')} aria-pressed=${String(on)} style=${{ '--c': c.color }} onClick=${() => toggleCond(c)}>
        <${Art} art=${c.icon} color=${c.color} size=${16}/>${c.name}</button>`;
    })}</div><//>`}
    ${!many && html`
      <${Field} label="Info" hint="Sehen alle beim Anklicken."><${Draft} key=${id} multiline rows="3" value=${t.info} class="small" onSave=${(info) => app.dispatch('merge', { path: base(id), value: { info } })}/><//>
      <${Field} label="Charakterbogen"><select class="input small" value=${t.char} onChange=${(e) => merge({ char: e.currentTarget.value })}>
        <option value="">Keiner</option>${chars.map((c) => html`<option value=${c.id}>${c.name}</option>`)}</select><//>
      <${Field} label="Verknüpfung (nur du)" group><div class="sc-two">
        <select class="input small" aria-label="Art der Verknüpfung" value=${link?.t || ''} onChange=${(e) => {
          const type = e.currentTarget.value;
          merge({ link: type ? { t: type, id: targets[type][0]?.[0] || '' } : null });
        }}><option value="">Keine</option>${LINKS.map(([v, n]) => html`<option value=${v} disabled=${!targets[v].length}>${n}</option>`)}</select>
        ${link && html`<select class="input small" aria-label="Ziel der Verknüpfung" value=${link.id} onChange=${(e) => merge({ link: { t: link.t, id: e.currentTarget.value } })}>
          ${targets[link.t].map(([v, n]) => html`<option value=${v}>${n}</option>`)}</select>`}
      </div><//>`}
    <div class="row wrap">
      <${Btn} small icon="two-shadows" onClick=${duplicate}>Verdoppeln<//>
      <${Btn} small icon="crossed-swords" onClick=${() => app.dispatch('combat.add', { tokens: tokens.map((o) => o.id) })}>In den Kampf<//>
      <${Btn} small kind="danger" icon="trash-can" onClick=${() => app.dispatch('tokens.del', { scene: app.sceneId, ids: tokens.map((o) => o.id) })}>Löschen<//>
    </div>
  </div>`;
}
