// Startseite: Kampagnen verwalten und hosten oder einer Runde beitreten.
import { html, useState, useEffect, useRef, Btn, Field, Icon, Menu, ColorPick, COLORS, Empty, confirmBox, toast, pickFile, downloadBlob, cx } from './common.js';
import { app, useApp } from '../app.js';
import { listCampaigns, loadCampaign, saveCampaign, deleteCampaign, getPref, setPref } from '../store/db.js';
import { exportCampaign, importCampaign } from '../store/assets.js';
import { newCampaign } from '../core/state.js';
import { normCode } from '../net/peer.js';
import { SYSTEMS } from '../data/systems.js';

const fail = (e) => { console.error(e); toast(e.message || 'Das hat nicht geklappt.', { kind: 'error' }); };
const when = (ms) => (ms ? new Date(ms).toLocaleDateString('de-DE', { day: '2-digit', month: '2-digit', year: 'numeric' }) : '');

/** Kampagne als Datei sichern. players: false lässt Mitspieler weg (zum Weitergeben). */
export async function saveFile(state, players = true) {
  try { downloadBlob(await exportCampaign(state, { players }), `${state.name}${players ? '' : ' (Weitergabe)'}.pnpm.json`); } catch (e) { fail(e); }
}

function Campaigns() {
  const [list, setList] = useState(null);
  const [name, setName] = useState('');
  const [system, setSystem] = useState(SYSTEMS[0].id);
  const [password, setPassword] = useState('');
  const load = () => listCampaigns().then(setList, (e) => { setList([]); fail(e); });
  useEffect(() => { load(); }, []);

  const open = async (id) => {
    try {
      const c = await loadCampaign(id);
      if (!c) throw new Error('Diese Kampagne wurde nicht gefunden.');
      app.host(c, password ? { password } : undefined);
    } catch (e) { fail(e); }
  };
  const create = (e) => {
    e.preventDefault();
    try {
      const campaign = newCampaign({ name: name.trim() || 'Neues Abenteuer', system: SYSTEMS.find((s) => s.id === system) });
      app.host(campaign, password ? { password } : undefined);
    } catch (err) { fail(err); }
  };
  const load_file = async () => {
    const [file] = await pickFile('.json,application/json');
    if (!file) return;
    try {
      const c = await importCampaign(file);
      await saveCampaign(c);
      toast(`„${c.name}“ wurde geladen.`, { kind: 'ok' });
      load();
    } catch (e) { fail(e); }
  };
  const exportOne = async (id, players) => saveFile(await loadCampaign(id), players);
  const remove = async (c) => {
    if (!(await confirmBox(`„${c.name}“ mit allen Szenen und Figuren endgültig löschen?`, { ok: 'Löschen', danger: true }))) return;
    try { await deleteCampaign(c.id); setPref('code.' + c.id); setPref('pw.' + c.id); load(); } catch (e) { fail(e); }
  };
  const demo = async () => {
    try {
      const { demoCampaign } = await import('../data/demo.js');
      app.host(demoCampaign(), password ? { password } : undefined);
    } catch (e) { fail(e); }
  };
  const rules = SYSTEMS.find((s) => s.id === system);

  return html`<section class="card frame gm-card" aria-labelledby="gm-title">
    <h2 id="gm-title"><${Icon} name="crown"/>Ich leite die Runde</h2>
    ${list === null ? html`<p class="hint">Lade Kampagnen …</p>` : list.length === 0
    ? html`<${Empty} icon="scroll-unfurled">Noch keine Kampagne. Lege unten deine erste an.<//>`
    : html`<ul class="campaigns">${list.map((c) => html`<li key=${c.id}>
        <button type="button" class="campaign" onClick=${() => open(c.id)}>
          <strong>${c.name}</strong><small>${c.system} · zuletzt ${when(c.updated)}</small></button>
        <${Menu} icon="hamburger-menu" kind="ghost" title=${'Mehr zu ' + c.name} items=${[
          { label: 'Öffnen', icon: 'dungeon-gate', onClick: () => open(c.id) },
          { label: 'Als Datei sichern', icon: 'save', onClick: () => exportOne(c.id, true) },
          { label: 'Zum Weitergeben (ohne Spieler)', icon: 'share', onClick: () => exportOne(c.id, false) },
          '-', { label: 'Löschen', icon: 'trash-can', danger: true, onClick: () => remove(c) },
        ]}/></li>`)}</ul>`}
    <div class="row center wrap"><${Btn} icon="ringing-bell" onClick=${demo}>Beispielabenteuer<//>
      <span class="hint">fertig vorbereitet für einen Abend</span></div>
    <form class="new-campaign" onSubmit=${create}>
      <h3>Neue Kampagne</h3>
      <${Field} label="Name"><input class="input" name="campaign" maxlength="80" placeholder="Die Krone im Nebel" value=${name} onInput=${(e) => setName(e.currentTarget.value)}/><//>
      <${Field} label="Regelwerk" hint=${rules ? rules.desc : 'Nur Lebenspunkte, Notizen und Würfel. Alles lässt sich später ändern.'}>
        <select class="input" value=${system} onChange=${(e) => setSystem(e.currentTarget.value)}>
          ${SYSTEMS.map((s) => html`<option value=${s.id}>${s.name}</option>`)}<option value="">Frei</option></select><//>
      <details><summary>Raum mit Passwort schützen</summary>
        <${Field} label="Raumpasswort" hint="Gilt auch beim Öffnen einer Kampagne oben."><input class="input" type="text" autocomplete="off" maxlength="100" value=${password}
          onInput=${(e) => setPassword(e.currentTarget.value)}/><//></details>
      <div class="row spread">
        <${Btn} type="submit" kind="primary" icon="candle-light">Anlegen & Tisch öffnen<//>
        <${Btn} icon="cloud-upload" onClick=${load_file}>Datei laden<//></div>
    </form>
  </section>`;
}

function Join({ preset }) {
  const [code, setCode] = useState(preset);
  const [name, setName] = useState(() => getPref('name', ''));
  const [color, setColor] = useState(() => getPref('color', COLORS[Math.floor(Math.random() * 7)]));
  const [password, setPassword] = useState('');
  const first = useRef(null);
  const denied = app.notice?.kind === 'denied' && /passwort/i.test(app.notice.text);
  useEffect(() => { if (preset) first.current?.focus(); }, []);
  const join = (e) => {
    e.preventDefault();
    if (normCode(code).length < 4) return toast('Bitte gib den Raumcode ein, den dir die Spielleitung geschickt hat.', { kind: 'error' });
    if (!name.trim()) return toast('Wie sollen dich die anderen nennen?', { kind: 'error' });
    app.join({ code, name: name.trim(), color, password });
  };
  return html`<section class="card frame join-card" aria-labelledby="join-title">
    <h2 id="join-title"><${Icon} name="two-shadows"/>Ich spiele mit</h2>
    <form onSubmit=${join}>
      <${Field} label="Raumcode"><input class="input code-input" name="code" maxlength="14" autocomplete="off" autocapitalize="characters" spellcheck="false"
        placeholder="ABC234" value=${code} onInput=${(e) => setCode(e.currentTarget.value.toUpperCase())}/><//>
      <${Field} label="Dein Name"><input class="input" name="player" maxlength="40" autocomplete="nickname" ref=${first} value=${name} onInput=${(e) => setName(e.currentTarget.value)}/><//>
      <${Field} label="Deine Farbe" group><${ColorPick} value=${color} onChange=${setColor} colors=${COLORS.slice(0, 8)}/><//>
      <details open=${denied}><summary>Ich habe ein Passwort</summary>
        <${Field} label="Passwort"><input class="input" type="password" autocomplete="off" maxlength="100" value=${password} onInput=${(e) => setPassword(e.currentTarget.value)}/><//></details>
      <${Btn} type="submit" kind="primary" icon="wooden-chair">Am Tisch Platz nehmen<//>
    </form>
  </section>`;
}

export default function Lobby() {
  useApp();
  const preset = normCode(app.notice?.code || new URLSearchParams(location.search).get('raum') || '');
  return html`<main class=${cx('lobby', preset && 'invited')}>
    <header class="hero">
      <${Icon} name="dice-twenty-faces-twenty" class="emblem"/>
      <h1>Pen <em>&</em> Paper Maker</h1>
      <p>Kerzen an, Würfel raus. Eure Welt, euer Abend.</p>
    </header>
    ${app.notice && html`<div class="notice frame" role="alert"><${Icon} name="hazard-sign"/><span>${app.notice.text}</span>
      <${Btn} icon="cross-mark" kind="ghost" title="Meldung schließen" onClick=${() => app.dismissNotice()}/></div>`}
    <div class="cards"><${Campaigns}/><${Join} preset=${preset}/></div>
    <footer class="hint">Kampagnen liegen nur in diesem Browser. Sichere sie ab und zu als Datei.</footer>
  </main>`;
}
