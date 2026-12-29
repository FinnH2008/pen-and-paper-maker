// Soundboard der Spielleitung: große Tasten für Geräusche und eigene Tondateien, Zifferntasten 1–9.
import { html, useEffect, Btn, Art, Icon, Field, Slider, Draft, ArtPicker, Empty, cx, toast, pickFile, openModal, openMenu, confirmBox } from './common.js';
import { app, useApp, useUI } from '../app.js';
import { audio, SFX } from '../audio/audio.js';
import { importFile, assetUrl, onAssets } from '../store/assets.js';
import { uid } from '../core/util.js';
import { styles, useSoundFiles } from './voice.js';

styles();

const STARTER = ['thunder', 'door', 'sword', 'dice', 'explosion', 'wolf', 'magic', 'scream', 'bell'];
const pads = (s) => Object.values(s?.board || {}).sort((a, b) => a.n - b.n || a.id.localeCompare(b.id));
const nextN = () => Math.max(0, ...pads(app.state).map((b) => b.n || 0)) + 1;
const padValue = (over) => ({ id: uid('b'), name: 'Neue Taste', icon: 'gi:drum', sfx: '', asset: '', vol: 1, n: nextN(), ...over });
const save = (list) => app.dispatch('batch', { actions: list.map((value) => ({ type: 'set', path: ['board', value.id], value })) });
const change = (id, value) => app.dispatch('merge', { path: ['board', id], value });

let flashTimer = 0;
function play(pad) {
  app.set('boardHit', pad.id);
  clearTimeout(flashTimer);
  flashTimer = setTimeout(() => app.set('boardHit', ''), 350);
  app.dispatch('board.play', { id: pad.id });
}

// Nur für die Spielleitung selbst, ohne dass die Gruppe etwas hört
function preview(pad) {
  audio.stopAll();
  if (!pad.asset) return audio.sfx(pad.sfx);
  const url = assetUrl(pad.asset);
  if (url) return audio.playFile(url, pad.vol);
  const off = onAssets(() => { const u = assetUrl(pad.asset); if (u) { off(); audio.playFile(u, pad.vol); } });
  setTimeout(off, 5000);
}

async function upload(files) {
  const added = [];
  let n = nextN();
  for (const file of files) {
    try {
      const rec = await importFile(file);
      if (rec.kind !== 'audio') throw new Error(`„${file.name}“ ist keine Tondatei.`);
      added.push(padValue({ name: file.name.replace(/\.[^.]+$/, '').slice(0, 80), icon: 'gi:musical-notes', asset: rec.id, n: n++ }));
    } catch (e) { toast(e.message, { kind: 'error' }); }
  }
  if (added.length) save(added);
}
const chooseFiles = async () => upload(await pickFile('audio/*', true));

const fromSfx = (f, n) => padValue({ name: f.name, icon: f.icon, sfx: f.id, n });
const starter = () => save(STARTER.map((id, i) => fromSfx(SFX.find((f) => f.id === id), nextN() + i)));

function addMenu(e) {
  const r = e.currentTarget.getBoundingClientRect();
  openMenu(r.left, r.top, [
    { label: 'Eigene Tondatei hochladen', icon: 'cloud-upload', onClick: chooseFiles },
    { label: 'Eingebautes Geräusch', icon: 'drum', sub: SFX.map((f) => ({ label: f.name, icon: f.icon, onClick: () => save([fromSfx(f, nextN())]) })) },
  ]);
}

// Reihenfolge tauschen; die Zifferntasten folgen der Reihenfolge.
function move(pad, step) {
  const list = pads(app.state);
  const at = list.findIndex((b) => b.id === pad.id), to = at + step;
  if (at < 0 || to < 0 || to >= list.length) return;
  [list[at], list[to]] = [list[to], list[at]];
  save(list.map((b, i) => ({ ...b, n: i + 1 })));
}

async function remove(pad, close) {
  if (!(await confirmBox(`Taste „${pad.name}“ löschen?`, { ok: 'Löschen', danger: true }))) return;
  close?.();
  app.dispatch('del', { path: ['board', pad.id] });
}

function Editor({ id, close }) {
  useApp();
  const pad = app.state?.board?.[id];
  const files = useSoundFiles();
  useEffect(() => { if (!pad) close(); }, [!pad]);
  if (!pad) return null;
  const source = pad.asset ? 'file:' + pad.asset : pad.sfx ? 'sfx:' + pad.sfx : '';
  const pick = (value) => {
    const [kind, ref] = value.split(':');
    change(id, { sfx: kind === 'sfx' ? ref : '', asset: kind === 'file' ? ref : '' });
  };
  const uploadHere = async () => {
    const [file] = await pickFile('audio/*');
    if (!file) return;
    try {
      const rec = await importFile(file);
      if (rec.kind !== 'audio') throw new Error('Das ist keine Tondatei.');
      change(id, { asset: rec.id, sfx: '' });
    } catch (e) { toast(e.message, { kind: 'error' }); }
  };
  return html`<div class="snd-editor">
    <div class="row">
      <${ArtPicker} value=${pad.icon} kinds=${['gi', 'em']} name=${pad.name} label="Symbol wählen" onChange=${(icon) => change(id, { icon })}/>
      <div class="grow"><${Field} label="Name"><${Draft} key=${id} value=${pad.name} maxLength="80" onSave=${(name) => name.trim() && change(id, { name: name.trim() })}/><//></div>
    </div>
    <${Field} label="Klang">
      <select class="input" value=${source} onChange=${(e) => pick(e.currentTarget.value)}>
        ${!source && html`<option value="">– noch keiner –</option>`}
        <optgroup label="Eingebaut">${SFX.map((f) => html`<option key=${f.id} value=${'sfx:' + f.id} selected=${source === 'sfx:' + f.id}>${f.name}</option>`)}</optgroup>
        <optgroup label="Eigene Dateien">
          ${pad.asset && !files.some((f) => f.id === pad.asset) && html`<option value=${'file:' + pad.asset} selected>Datei dieser Taste</option>`}
          ${files.map((f) => html`<option key=${f.id} value=${'file:' + f.id} selected=${source === 'file:' + f.id}>${f.name}</option>`)}</optgroup>
      </select><//>
    <${Btn} small icon="cloud-upload" onClick=${uploadHere}>Datei hochladen<//>
    ${pad.asset && html`<${Slider} label="Lautstärke" min=${0} max=${1} step=${0.05} value=${pad.vol} onInput=${(vol) => change(id, { vol })}/>`}
    <div class="row wrap end">
      <${Btn} kind="danger" icon="trash-can" onClick=${() => remove(pad, close)}>Löschen<//>
      <span class="grow"></span>
      <${Btn} icon="headphones" disabled=${!source} onClick=${() => preview(pad)}>Nur ich<//>
      <${Btn} kind="primary" onClick=${() => close()}>Fertig<//></div>
  </div>`;
}
const edit = (id) => openModal((close) => html`<${Editor} id=${id} close=${close}/>`, { title: 'Taste bearbeiten' });

function padMenu(e, pad) {
  e.preventDefault();
  openMenu(e.clientX, e.clientY, [
    { title: pad.name },
    { label: 'Abspielen', icon: 'play-button', onClick: () => play(pad) },
    { label: 'Bearbeiten', icon: 'quill-ink', onClick: () => edit(pad.id) },
    { label: 'Nach vorn', icon: 'previous-button', onClick: () => move(pad, -1) },
    { label: 'Nach hinten', icon: 'next-button', onClick: () => move(pad, 1) },
    '-',
    { label: 'Löschen', icon: 'trash-can', danger: true, onClick: () => remove(pad) },
  ]);
}

export default function Soundboard() {
  const [editing, setEditing] = useUI('boardEdit', false);
  const [hit] = useUI('boardHit', '');
  const list = pads(app.state);
  const drop = (e) => { e.preventDefault(); upload([...e.dataTransfer.files]); };
  return html`<div class="snd snd-board" onDragOver=${(e) => e.preventDefault()} onDrop=${drop}>
    <${Btn} kind="danger" icon="speaker-off" class="snd-stop" onClick=${() => app.dispatch('board.stop')}>Alles stoppen<//>
    ${!list.length && html`<${Empty} icon="drum" title="Noch keine Tasten">Lege eine Grundausstattung an oder ziehe eigene Tondateien hierher.<//>
      <div class="row center wrap"><${Btn} kind="primary" icon="drum" onClick=${starter}>Grundausstattung<//></div>`}
    <div class=${cx('snd-pads', editing && 'editing')}>${list.map((pad, i) => html`<button type="button" key=${pad.id} class=${cx('snd-pad', hit === pad.id && 'hit')}
      data-pad=${pad.id} title=${editing ? `„${pad.name}“ bearbeiten` : `${pad.name} – Rechtsklick zum Bearbeiten`}
      onClick=${() => (editing ? edit(pad.id) : play(pad))} onContextMenu=${(e) => padMenu(e, pad)}>
      ${i < 9 && html`<kbd>${i + 1}</kbd>`}
      ${editing ? html`<span class="snd-pen"><${Icon} name="quill-ink"/></span>` : pad.asset ? html`<span class="snd-pen"><${Icon} name="musical-notes" title="eigene Datei"/></span>` : null}
      <${Art} art=${pad.icon} name=${pad.name} size=${40}/><span>${pad.name}</span></button>`)}</div>
    <div class="row wrap">
      <${Btn} icon="drum" aria-haspopup="menu" onClick=${addMenu}>Neue Taste<//>
      ${list.length > 0 && html`<${Btn} icon="quill-ink" active=${editing} onClick=${() => setEditing(!editing)}>${editing ? 'Fertig' : 'Bearbeiten'}<//>`}</div>
    <p class="hint">Die Tasten 1–9 spielen die ersten neun, auch wenn dieser Reiter zu ist. Alle am Tisch hören mit.</p>
  </div>`;
}

export function init(game) {
  const keys = (e) => {
    if (game.role !== 'gm' || e.defaultPrevented || e.repeat || e.ctrlKey || e.metaKey || e.altKey || !/^[1-9]$/.test(e.key)) return;
    if (e.target.closest?.('input:not([type=range]):not([type=checkbox]),textarea,select,[contenteditable],[role="menu"]')) return;
    if (document.querySelector('.backdrop')) return; // ein Fenster ist offen
    const pad = pads(game.state)[+e.key - 1];
    if (!pad) return;
    e.preventDefault();
    play(pad);
  };
  addEventListener('keydown', keys);
  return () => removeEventListener('keydown', keys);
}
