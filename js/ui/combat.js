// Kampf: Initiative, Runden, Lebenspunkte mit einem Klick und Zustände.
import { html, useState, Btn, Art, Draft, Empty, openMenu, confirmBox, promptBox, toast, cx } from './common.js';
import { turnOrder } from '../core/actions.js';
import { BarControl, Conditions, hpField, openSheet, showToken, openTemplates, KINDS } from './chars.js';

const own = (app, cid) => app.state.chars[cid]?.owners?.[app.me] === true;
const unrolled = (e) => e.init === null || e.init === undefined;

function tokenOf(app, e) {
  const tokens = Object.values(app.scene?.tokens || {});
  return (e.token && tokens.find((t) => t.id === e.token)) || (!e.token && e.char && tokens.find((t) => t.char === e.char)) || null;
}

const menuAt = (ev, items) => {
  const r = ev.currentTarget.getBoundingClientRect();
  openMenu(r.left, r.bottom + 4, items);
};

function Fighter({ app, e, current }) {
  const s = app.state, gm = app.role === 'gm', ch = s.chars[e.char], token = tokenOf(app, e);
  const f = hpField(s);
  // Von fremden Gegnern sehen Spieler keine Werte.
  const bar = ch && f && (!ch.partial || ch.kind === 'pc');
  const more = (ev) => menuAt(ev, [
    { title: e.name },
    ch && { label: 'Bogen öffnen', icon: 'scroll-quill', onClick: () => openSheet(app, ch.id) },
    token && { label: 'Auf der Karte zeigen', icon: 'position-marker', onClick: () => showToken(app, token) },
    { label: 'Jetzt am Zug', icon: 'play-button', disabled: !s.combat.on || current, onClick: () => app.dispatch('set', { path: ['combat', 'turn'], value: e.id }) },
    { label: 'Vor Spielern verbergen', icon: 'sight-disabled', checked: !!e.hidden, onClick: () => app.dispatch('set', { path: ['combat', 'list', e.id, 'hidden'], value: !e.hidden }) },
    ch && { label: 'Initiative neu würfeln', icon: 'rolling-dices', onClick: () => app.dispatch('init.roll', { char: ch.id }) },
    '-',
    { label: 'Aus dem Kampf', icon: 'cross-mark', danger: true, onClick: () => app.dispatch('combat.del', { id: e.id }) },
  ].filter(Boolean));
  return html`<li class=${cx('fighter', current && 'current', e.hidden && 'secret')} style=${{ '--c': e.color || 'var(--brass)' }} data-fighter=${e.name} aria-current=${current ? 'true' : null}>
    <div class="init">${gm ? html`<${Draft} key=${e.id} type="number" class="small num" label=${'Initiative von ' + e.name} placeholder="–" value=${e.init ?? ''}
      onSave=${(v) => app.dispatch('combat.set', { id: e.id, init: v === '' || !Number.isFinite(+v) ? null : +v })}/>` : html`<b>${e.init ?? '–'}</b>`}</div>
    <div class="fighter-body">
      <div class="fighter-head">
        <${Art} art=${e.art} color=${e.color} name=${e.name} size=${30}/>
        <span class="fighter-name"><strong>${e.name}</strong>${(e.hidden || (current && own(app, e.char))) && html`<small>${e.hidden ? 'verborgen' : 'Du bist dran'}</small>`}</span>
        ${gm && html`<${Btn} small kind="ghost" icon="hamburger-menu" title=${'Mehr zu ' + e.name} aria-haspopup="menu" onClick=${more}/>`}
      </div>
      ${bar && html`<${BarControl} key=${ch.id} app=${app} ch=${ch} field=${f} compact readOnly=${!gm && !own(app, ch.id)}/>`}
      <${Conditions} app=${app} tokens=${token ? [token] : []}/>
    </div>
  </li>`;
}

/** Wen die Spielleitung hinzufügen kann. */
function AddBar({ app }) {
  const s = app.state, list = Object.values(s.combat.list);
  const onMap = Object.values(app.scene?.tokens || {}).filter((t) => t.layer !== 'prop' && (t.char || t.name)
    && !list.some((e) => e.token === t.id || (t.char && e.char === t.char && !e.token)));
  const add = (payload) => app.dispatch('combat.add', payload);
  const chars = (ev) => {
    const free = Object.values(s.chars).filter((c) => !list.some((e) => e.char === c.id) && c.folder !== 'Vorlagen')
      .sort((a, b) => Object.keys(KINDS).indexOf(a.kind) - Object.keys(KINDS).indexOf(b.kind) || a.name.localeCompare(b.name, 'de', { numeric: true }));
    const heroes = free.filter((c) => c.kind === 'pc');
    menuAt(ev, free.length ? [
      heroes.length > 1 && { label: 'Alle Helden', icon: 'character', onClick: () => add({ chars: heroes.map((c) => c.id) }) },
      ...free.slice(0, 60).map((c) => ({ label: c.name, art: c.art, color: c.color, onClick: () => add({ chars: [c.id] }) })),
    ].filter(Boolean) : [{ title: 'Alle Figuren sind schon dabei.' }]);
  };
  const free = async () => {
    const name = (await promptBox('Freier Eintrag', { label: 'Name, z. B. „Einstürzende Decke“', ok: 'Dazu' }))?.trim();
    if (name) add({ name });
  };
  return html`<div class="combat-add" role="group" aria-label="Zum Kampf hinzufügen">
    <${Btn} small icon="meeple" disabled=${!onMap.length} onClick=${() => add({ tokens: onMap.map((t) => t.id) })}>Alle auf der Karte<//>
    <${Btn} small icon="character" aria-haspopup="menu" onClick=${chars}>Figur<//>
    <${Btn} small icon="goblin-head" onClick=${() => openTemplates((ids) => add({ chars: ids }), 3)}>Gegner<//>
    <${Btn} small icon="quill-ink" onClick=${free}>Frei<//></div>`;
}

export default function Panel({ app }) {
  const s = app.state;
  if (!s) return null;
  const cb = s.combat, gm = app.role === 'gm';
  const order = turnOrder(cb);
  const missing = [...new Set(order.filter((e) => unrolled(e) && s.chars[e.char]).map((e) => e.char))];
  const current = cb.list[cb.turn];

  if (!gm) {
    if (!cb.on) return html`<${Empty} icon="crossed-swords" title="Kein Kampf">Noch ist alles ruhig. Wenn es losgeht, würfelst du hier deine Initiative.<//>`;
    const toRoll = Object.values(s.chars).filter((c) => own(app, c.id) && (!order.some((e) => e.char === c.id) || missing.includes(c.id)));
    const mine = !!current?.char && own(app, current.char);
    return html`<div class="combat">
      <header class=${cx('combat-head', mine && 'my-turn')}><span class="round">Runde <b>${cb.round}</b></span>
        <span class="grow">${mine ? 'Du bist dran!' : current ? `${current.name} ist am Zug` : ''}</span>
        ${mine && html`<${Btn} kind="primary" icon="check-mark" class="end-turn" onClick=${() => app.dispatch('turn.end')}>Zug beenden<//>`}</header>
      ${toRoll.map((c) => html`<${Btn} key=${c.id} kind="primary" icon="rolling-dices" class="roll-init" onClick=${() => app.dispatch('init.roll', { char: c.id })}>Initiative: ${c.name}<//>`)}
      <ol class="fighters">${order.map((e) => html`<${Fighter} key=${e.id} app=${app} e=${e} current=${e.id === cb.turn}/>`)}</ol>
    </div>`;
  }

  const end = async () => {
    if (await confirmBox(cb.on ? 'Den Kampf beenden? Die Reihenfolge wird geleert.' : 'Die Liste leeren?', { ok: cb.on ? 'Beenden' : 'Leeren', danger: true })) app.dispatch('combat.end');
  };
  const rollAll = async () => { for (const char of missing) await app.dispatch('init.roll', { char }); };
  const start = () => (order.length ? app.dispatch('combat.start') : toast('Füge erst jemanden hinzu.', { kind: 'error' }));
  return html`<div class="combat">
    ${cb.on ? html`<header class="combat-head"><span class="round">Runde <b>${cb.round}</b></span>
        <span class="grow">${current ? current.name : ''}</span>
        <${Btn} small icon="previous-button" title="Voriger Zug" onClick=${() => app.dispatch('combat.prev')}/>
        <${Btn} kind="primary" icon="next-button" class="next-turn" onClick=${() => app.dispatch('combat.next')}>Nächster Zug<//></header>`
    : html`<header class="combat-head"><span class="grow">${order.length ? 'Bereit?' : 'Wer kämpft mit?'}</span>
        <${Btn} kind="primary" icon="crossed-swords" class="start-fight" disabled=${!order.length} onClick=${start}>Kampf beginnen<//></header>`}
    <${AddBar} app=${app}/>
    ${missing.length > 0 && html`<${Btn} small icon="rolling-dices" class="roll-missing" onClick=${rollAll}>Fehlende Initiative würfeln (${missing.length})<//>`}
    ${order.length ? html`<ol class="fighters">${order.map((e) => html`<${Fighter} key=${e.id} app=${app} e=${e} current=${cb.on && e.id === cb.turn}/>`)}</ol>`
    : html`<${Empty} icon="crossed-swords">Nimm die Figuren von der Karte, aus deiner Bibliothek oder stell frische Gegner aus den Vorlagen auf.<//>`}
    ${(cb.on || order.length > 0) && html`<div class="row end"><${Btn} small kind="danger" class="end-fight" onClick=${end}>${cb.on ? 'Kampf beenden' : 'Liste leeren'}<//></div>`}
  </div>`;
}

export const badge = (app) => {
  const cb = app.state?.combat;
  return app.role === 'player' && cb?.on && own(app, cb.list[cb.turn]?.char) ? '!' : '';
};
