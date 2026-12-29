// Reiter „Story“: Die Spielleitung führt durch die Geschichte, Spieler lesen und stimmen ab; Handouts und Journal.
import {
  html, useEffect, Btn, Art, Icon, Field, Toggle, Draft, Text, Empty, Tabs, Menu, ArtPicker, openModal, confirmBox, toast, cx,
} from './common.js';
import { app, useApp, useUI } from '../app.js';
import { KINDS, condText, checkText, nodeOf, nodeList, storySet, showHandout, VarList } from './story-parts.js';
import { openEditor } from './story-editor.js';
import { fillVars, testCond } from '../core/story.js';
import { uid } from '../core/util.js';

// Eigene Styles, ohne index.html anzufassen.
const CSS = new URL('../../css/story.css', import.meta.url).href;
document.head.append(Object.assign(document.createElement('link'), { rel: 'stylesheet', href: CSS }));

const isGm = () => app.role === 'gm';
const byN = (coll) => Object.values(coll || {}).sort((a, b) => (a.n || 0) - (b.n || 0));
const nextN = (coll) => Math.max(0, ...Object.values(coll || {}).map((x) => x.n || 0)) + 1;

export function badge() {
  const story = app.state?.story;
  if (!story) return '';
  if (isGm()) return story.shown ? Object.keys(story.votes || {}).length || '' : '';
  return story.card?.choices.length && !story.votes?.[app.me] ? '!' : '';
}

/* ═════ Story-Karte für Spieler ═════ */

function Voters({ choice }) {
  const s = app.state;
  const list = Object.entries(s.story.votes || {}).filter(([, v]) => v === choice).map(([pid]) => s.players[pid]).filter(Boolean);
  return list.length > 0 && html`<span class="voters" title=${list.map((p) => p.name).join(', ')}>
    ${list.map((p) => html`<i key=${p.id} style=${{ '--c': p.color }}>${[...p.name][0]}</i>`)}</span>`;
}

function CardBody({ card }) {
  const mine = app.state.story.votes?.[app.me] || '';
  return html`<div class="sc-body parchment">
      ${card.art && html`<${Art} art=${card.art} name=${card.title} class="sc-art" size=${56}/>`}<${Text} text=${card.text}/></div>
    ${card.choices.length > 0 && html`<div class="sc-choices" role="group" aria-label="Abstimmen">
      ${card.choices.map((c) => html`<button type="button" key=${c.id} class=${cx('sc-choice', mine === c.id && 'mine')} aria-pressed=${String(mine === c.id)}
        onClick=${() => app.dispatch('vote', { choice: mine === c.id ? '' : c.id })}><span>${c.text}</span><${Voters} choice=${c.id}/></button>`)}
      <small class="hint">${mine ? 'Deine Stimme zählt. Noch einmal tippen nimmt sie zurück.' : 'Stimmt ab – die Spielleitung entscheidet.'}</small></div>`}`;
}

export function Overlay() {
  const [closed, setClosed] = useUI('storyCardClosed', '');
  const card = !isGm() && app.state?.story?.card;
  const min = !!card && closed === card.id;
  // Wer auf die Karte greift, will die Figuren sehen: die Story-Karte macht Platz.
  useEffect(() => {
    if (!card || min) return undefined;
    const fold = (e) => { if (e.target.closest?.('.map-wrap canvas')) setClosed(card.id); };
    addEventListener('pointerdown', fold, true);
    return () => removeEventListener('pointerdown', fold, true);
  }, [card?.id, min]);
  if (!card) return null;
  return html`<section class=${cx('story-card frame', min && 'min')} aria-label="Story-Karte">
    <header><${Icon} name=${KINDS[card.kind]?.icon || 'scroll-unfurled'}/><h3>${card.title}</h3>
      <${Btn} small title=${min ? 'Story-Karte aufklappen' : 'Story-Karte einklappen'} aria-expanded=${String(!min)} onClick=${() => setClosed(min ? '' : card.id)}>${min ? 'Lesen' : 'Einklappen'}<//></header>
    ${!min && html`<${CardBody} card=${card}/>`}
  </section>`;
}

/* ═════ Spielleitung führt durch die Story ═════ */

function goto(id) { return app.dispatch('story.goto', { id }); }

function choose(c, outcome) {
  app.dispatch('story.choose', { choice: c.id, ...(outcome ? { outcome } : {}) }).then((r) => {
    if (!r.error && c.check && !outcome) toast(r.result === 'ok' ? 'Probe gelungen.' : 'Probe misslungen.', { kind: r.result === 'ok' ? 'ok' : 'error' });
  });
}

function ChoiceRow({ c }) {
  const story = app.state.story;
  const open = testCond(story.vars, c.cond);
  const target = nodeOf(c.to), fail = c.check && nodeOf(c.check.fail);
  return html`<div class=${cx('st-choice', !open && 'blocked')}>
    <div class="row spread"><strong>${fillVars(c.text, story.vars)}</strong><${Voters} choice=${c.id}/></div>
    <small>→ ${target?.title || 'bleibt hier'}${c.check ? ` · Probe ${checkText(c.check)} · sonst → ${fail?.title || 'bleibt hier'}` : ''}</small>
    ${c.cond?.length > 0 && html`<small class="st-cond"><${Icon} name=${open ? 'check-mark' : 'padlock'}/>${open ? 'Erfüllt' : 'Braucht'}: ${condText(c.cond)}</small>`}
    <div class="row wrap">
      ${!open ? html`<${Btn} small kind="ghost" onClick=${() => choose(c, c.check ? 'ok' : undefined)}>Trotzdem wählen<//>`
        : c.check ? html`<${Btn} small kind="primary" icon="rolling-dices" onClick=${() => choose(c)}>Würfeln<//>
          <${Btn} small onClick=${() => choose(c, 'ok')}>Gelingt<//><${Btn} small onClick=${() => choose(c, 'fail')}>Scheitert<//>`
          : html`<${Btn} small kind="primary" onClick=${() => choose(c)}>Wählen<//>`}
    </div>
  </div>`;
}

/** NSC und Gegner auf der Karte dieser Szene: einblenden und zum Reden freigeben. */
function Cast({ node }) {
  const s = app.state, sid = s.scenes[node.scene] ? node.scene : s.scene;
  const list = Object.values(s.scenes[sid]?.tokens || {}).filter((t) => s.chars[t.char] && s.chars[t.char].kind !== 'pc');
  if (!list.length) return null;
  return html`<details class="st-cast"><summary>Figuren auf „${s.scenes[sid].name}“ (${list.length})</summary>
    ${list.map((t) => {
      const c = s.chars[t.char];
      return html`<div class="row" key=${t.id}>
        <button type="button" class="st-figure grow" title="Bogen öffnen" onClick=${() => { app.set('sheet', c.id); app.set('tab', 'chars'); }}>
          <${Art} art=${t.art} color=${t.color} name=${t.name} size=${26}/><span>${t.name}</span></button>
        <${Btn} small active=${!t.hidden} title=${t.hidden ? 'Auf der Karte versteckt – einblenden' : 'Auf der Karte sichtbar – verstecken'}
          icon=${t.hidden ? 'sight-disabled' : 'eyeball'} onClick=${() => app.dispatch('merge', { path: ['scenes', sid, 'tokens', t.id], value: { hidden: !t.hidden } })}/>
        ${c.ai?.on && html`<${Btn} small active=${!!c.shared} icon="conversation" title=${c.shared ? 'Spieler dürfen mit der Figur reden – sperren' : 'Für Spieler zum Reden freigeben'}
          onClick=${() => app.dispatch('set', { path: ['chars', c.id, 'shared'], value: !c.shared })}/>`}
      </div>`;
    })}</details>`;
}

function Run() {
  const story = app.state.story, nodes = nodeList();
  const node = nodeOf(story.current);
  const jump = () => nodes.map((n) => ({ label: n.title, icon: KINDS[n.kind]?.icon, checked: n.id === story.current, onClick: () => goto(n.id) }));
  const top = html`<div class="row wrap st-top">
    <${Btn} small kind="primary" icon="family-tree" onClick=${() => openEditor(node ? node.id : undefined)}>Story-Editor<//>
    ${nodes.length > 0 && html`<${Menu} small label="Springen zu …" items=${jump}/>`}
  </div>`;
  if (!nodes.length) {
    return html`${top}<${Empty} icon="scroll-unfurled" title="Noch keine Geschichte">Im Story-Editor legst du Szenen als Knoten an und verbindest sie durch Entscheidungen.<//>`;
  }
  if (!node) {
    const start = nodeOf(story.start) || nodes[0];
    return html`${top}<div class="st-begin"><${Art} art=${start.art || 'gi:scroll-unfurled'} size=${64}/><h3>${start.title}</h3>
      <p class="hint">Die Runde steht noch am Anfang.</p>
      <${Btn} kind="primary" icon="play-button" onClick=${() => goto(start.id)}>Abenteuer beginnen<//></div>`;
  }
  const kind = KINDS[node.kind] || KINDS.scene;
  const votes = Object.keys(story.votes || {}).length;
  return html`${top}
    <${Toggle} label="Story-Karte den Spielern zeigen" checked=${story.shown} onChange=${(on) => app.dispatch('story.show', { on })}/>
    <header class="st-head" style=${{ '--kind': kind.color }}>
      <${Art} art=${node.art || 'gi:' + kind.icon} name=${node.title} size=${36} color=${kind.color}/>
      <div><small>${kind.name}</small><h3>${node.title}</h3></div></header>
    ${node.gm && html`<div class="st-gm" aria-label="Notizen für die Spielleitung"><${Text} text=${fillVars(node.gm, story.vars)}/></div>`}
    ${node.text && html`<div class="st-read parchment"><${Text} text=${fillVars(node.text, story.vars)}/></div>`}
    <${Cast} node=${node}/>
    ${node.choices?.length > 0 && html`<h4>Wie geht es weiter?${votes ? ` (${votes} ${votes === 1 ? 'Stimme' : 'Stimmen'})` : ''}</h4>`}
    ${(node.choices || []).map((c) => html`<${ChoiceRow} key=${c.id} c=${c}/>`)}
    ${node.kind === 'end' && html`<div class="st-begin"><p><strong>Hier endet diese Geschichte.</strong></p>
      <${Btn} small icon="quill-ink" onClick=${() => { app.set('storyTab', 'journal'); draftFromLog(); }}>Ins Journal schreiben<//></div>`}
    <details class="st-cast"><summary>Variablen</summary><${VarList} compact/></details>`;
}

/* ═════ Handouts ═════ */

const readHandout = (id) => {
  const h = app.state.handouts[id];
  if (!h) return;
  openModal(() => html`<div class="handout parchment">${h.art && html`<${Art} art=${h.art} name=${h.title} class="handout-art" size="100%"/>`}<${Text} text=${h.text}/></div>`,
    { title: h.title || 'Handout', wide: true });
};

function HandoutForm({ id }) {
  useApp();
  const h = app.state?.handouts?.[id];
  if (!h) return html`<p class="hint">Dieses Handout gibt es nicht mehr.</p>`;
  const set = (value) => app.state.handouts[id] && app.dispatch('merge', { path: ['handouts', id], value });
  return html`<div class="st-form">
    <div class="row"><${ArtPicker} value=${h.art} name=${h.title} onChange=${(art) => set({ art })}/>
      <div class="grow"><${Field} label="Titel"><${Draft} key=${id} value=${h.title} onSave=${(title) => set({ title })}/><//></div></div>
    <${Field} label="Text" hint="Überschriften mit #, Zitate mit >, **fett**, *kursiv*."><${Draft} key=${id + 't'} multiline rows="9" value=${h.text} onSave=${(text) => set({ text })}/><//>
    <h4>Vorschau</h4><div class="handout parchment"><${Text} text=${h.text}/></div>
  </div>`;
}
const editHandout = (id) => openModal(() => html`<${HandoutForm} id=${id}/>`, { title: 'Handout bearbeiten', wide: true });

function newHandout() {
  const id = uid('h');
  app.dispatch('set', { path: ['handouts', id], value: { id, title: 'Neues Handout', text: '', art: '', to: 'none', n: nextN(app.state.handouts) } });
  editHandout(id);
}

const audience = (h) => {
  if (h.to === 'all') return 'Alle haben es';
  if (h.to === 'none') return 'Noch verdeckt';
  return 'Für ' + Object.keys(h.to).map((pid) => app.state.players[pid]?.name || 'jemanden').join(', ');
};

function handoutItems(h) {
  const players = Object.values(app.state.players);
  const has = (pid) => h.to === 'all' || h.to?.[pid] === true;
  const toggle = (pid) => {
    const to = Object.fromEntries(players.filter((p) => (p.id === pid ? !has(pid) : has(p.id))).map((p) => [p.id, true]));
    showHandout(h.id, Object.keys(to).length ? to : 'none');
  };
  return [
    { label: 'Nur an …', icon: 'character', disabled: !players.length, sub: players.map((p) => ({ label: p.name, checked: has(p.id), onClick: () => toggle(p.id) })) },
    { label: 'Ansehen', icon: 'magnifying-glass', onClick: () => readHandout(h.id) },
    { label: 'Bearbeiten', icon: 'quill-ink', onClick: () => editHandout(h.id) },
    { label: 'Verdecken', icon: 'sight-disabled', disabled: h.to === 'none', onClick: () => showHandout(h.id, 'none') },
    '-',
    { label: 'Löschen', icon: 'trash-can', danger: true, onClick: async () => {
      if (await confirmBox(`Handout „${h.title}“ löschen?`, { ok: 'Löschen', danger: true })) app.dispatch('del', { path: ['handouts', h.id] });
    } },
  ];
}

function Handouts() {
  const list = byN(app.state.handouts);
  return html`${isGm() && html`<div class="row st-top"><${Btn} small kind="primary" icon="quill-ink" onClick=${newHandout}>Neues Handout<//></div>`}
    ${!list.length && html`<${Empty} icon="tied-scroll" title="Keine Handouts">${isGm() ? 'Briefe, Karten, Rätsel – leg eines an und zeig es der Runde.' : 'Was du erhältst, sammelt sich hier.'}<//>`}
    <ul class="st-handouts">${list.map((h) => html`<li key=${h.id}>
      <button type="button" class="st-figure grow" onClick=${() => readHandout(h.id)}>
        <${Art} art=${h.art || 'gi:tied-scroll'} name=${h.title} size=${36}/>
        <span><strong>${h.title || 'Ohne Titel'}</strong>${isGm() && html`<small class="hint">${audience(h)}</small>`}</span></button>
      ${isGm() && html`<${Btn} small kind=${h.to === 'all' ? undefined : 'primary'} title=${'Allen zeigen: ' + h.title} onClick=${() => showHandout(h.id)}>Zeigen<//>
        <${Menu} small kind="ghost" icon="hamburger-menu" title=${'Mehr zu ' + h.title} items=${() => handoutItems(h)}/>`}
    </li>`)}</ul>`;
}

/* ═════ Journal ═════ */

function JournalForm({ id }) {
  useApp();
  const j = app.state?.journal?.[id];
  if (!j) return html`<p class="hint">Diesen Eintrag gibt es nicht mehr.</p>`;
  const set = (value) => app.state.journal[id] && app.dispatch('merge', { path: ['journal', id], value });
  return html`<div class="st-form">
    <${Field} label="Titel"><${Draft} key=${id} value=${j.title} onSave=${(title) => set({ title })}/><//>
    <${Field} label="Was bisher geschah"><${Draft} key=${id + 't'} multiline rows="12" value=${j.text} onSave=${(text) => set({ text })}/><//>
    <${Toggle} label="Mit Spielern teilen" checked=${j.shared} onChange=${(shared) => set({ shared })}/>
  </div>`;
}
const editJournal = (id) => openModal(() => html`<${JournalForm} id=${id}/>`, { title: 'Journal-Eintrag', wide: true });

const covered = () => Math.max(0, ...Object.values(app.state.journal || {}).map((j) => j.until || 0));

function addEntry(text, until) {
  const id = uid('j'), n = nextN(app.state.journal);
  app.dispatch('set', { path: ['journal', id], value: { id, n, at: Date.now(), title: `Kapitel ${n}`, text, until, shared: false } });
  editJournal(id);
}

/** Entwurf aus dem, was seit dem letzten Eintrag offen im Protokoll steht. */
function draftFromLog() {
  const s = app.state, from = covered();
  const log = Object.values(s.log).filter((e) => e.n > from && !e.hidden && !e.to).sort((a, b) => a.n - b.n);
  let parts = log.filter((e) => e.type === 'story').map((e) => (e.name ? `**${e.name}**\n${e.text}` : e.text));
  if (!parts.length) parts = [...new Set(s.story.trail)].map(nodeOf).filter(Boolean).map((x) => `- ${x.title}`);
  if (!parts.length) return toast('Es gibt noch nichts zusammenzufassen.');
  addEntry(parts.join('\n\n'), Math.max(from, ...log.map((e) => e.n)));
}

function Journal() {
  const list = byN(app.state.journal).reverse();
  return html`${isGm() && html`<div class="row wrap st-top">
      <${Btn} small kind="primary" icon="quill-ink" onClick=${() => addEntry('', covered())}>Neuer Eintrag<//>
      <${Btn} small onClick=${draftFromLog}>Entwurf aus dem Protokoll<//></div>`}
    ${!list.length && html`<${Empty} icon="open-book" title="Was bisher geschah">${isGm() ? 'Halte fest, was passiert ist, und teile es mit der Runde.' : 'Die Spielleitung hat noch nichts geteilt.'}<//>`}
    ${list.map((j) => html`<article class="st-entry parchment" key=${j.id}>
      <header><h4>${j.title || 'Eintrag'}</h4>${isGm() && html`<small>${j.shared ? 'geteilt' : 'nur du'}</small>`}</header>
      <${Text} text=${j.text}/>
      ${isGm() && html`<div class="row wrap">
        <${Btn} small active=${!!j.shared} onClick=${() => app.dispatch('set', { path: ['journal', j.id, 'shared'], value: !j.shared })}>${j.shared ? 'Teilen beenden' : 'Mit Spielern teilen'}<//>
        <${Btn} small icon="quill-ink" title="Bearbeiten" onClick=${() => editJournal(j.id)}/>
        <${Btn} small icon="trash-can" title="Löschen" onClick=${async () => { if (await confirmBox(`„${j.title}“ löschen?`, { ok: 'Löschen', danger: true })) app.dispatch('del', { path: ['journal', j.id] }); }}/>
      </div>`}
    </article>`)}`;
}

/* ═════ Reiter ═════ */

function PlayerStory() {
  const card = app.state.story?.card;
  if (!card) return html`<${Empty} icon="candle-light" title="Die Geschichte läuft">Hör der Spielleitung zu. Wenn ihr entscheiden sollt, erscheint hier die Story-Karte.<//>`;
  return html`<h3 class="st-title">${card.title}</h3><${CardBody} card=${card}/>`;
}

export default function Panel() {
  const [tab, setTab] = useUI('storyTab', 'story');
  const [target, setTarget] = useUI('storyNode', '');
  const [handout, setHandout] = useUI('handout', '');
  // Sprungziele von der Karte („Verknüpfung folgen“).
  useEffect(() => { if (target && isGm()) { setTarget(''); app.ui.editorShow = true; openEditor(target); } }, [target]);
  useEffect(() => { if (handout) { setHandout(''); setTab('handouts'); readHandout(handout); } }, [handout]);
  const s = app.state;
  const tabs = [
    { id: 'story', name: isGm() ? 'Leiten' : 'Story' },
    { id: 'handouts', name: 'Handouts', badge: isGm() ? '' : Object.keys(s.handouts).length || '' },
    { id: 'journal', name: 'Journal' },
  ];
  return html`<div class="st">
    <${Tabs} class="st-tabs" tabs=${tabs} value=${tab} onChange=${setTab} label="Story"/>
    ${tab === 'handouts' ? html`<${Handouts}/>` : tab === 'journal' ? html`<${Journal}/>` : isGm() ? html`<${Run}/>` : html`<${PlayerStory}/>`}
  </div>`;
}
