// Protokoll, Chat, Flüstern und Würfel – samt der Würfelanimation über dem Tisch.
import { html, useState, useEffect, useLayoutEffect, useRef, Btn, Art, Icon, Text, toast, cx } from './common.js';
import { useUI, useApp } from '../app.js';
import { pretty, check } from '../core/dice.js';
import { audio } from '../audio/audio.js';

const SHOWN = 150;
const entries = (s) => Object.values(s?.log || {}).sort((a, b) => a.n - b.n);
const nameOf = (s, id) => (id === 'gm' ? 'Spielleitung' : s.players[id]?.name || 'jemand');
const face = (sides, v) => (sides === 'F' ? (v > 0 ? '+' : v < 0 ? '−' : '0') : v);
const ownChars = (app) => Object.values(app.state.chars).filter((c) => c.owners?.[app.me]);

/* ───── Würfel senden ───── */

/** Würfelt. Braucht die Formel @Werte, wird die gewählte (oder einzige eigene) Figur genommen. */
export function rollDice(app, formula, { label, adv = app.get('adv', 0), char, dc } = {}) {
  let f = String(formula).trim();
  if (adv) f = f.replace(/(^|[^\d])1?[dw]20(?!\d|k)/i, (_, pre) => `${pre}2d20${adv > 0 ? 'kh1' : 'kl1'}`);
  const refuse = (error) => { toast(error, { kind: 'error' }); return Promise.resolve({ error }); };
  const error = check(f);
  if (error) return refuse(error);
  let as = char ?? app.get('chatAs', '');
  if (!as && f.includes('@')) {
    if (app.role === 'player') as = ownChars(app)[0]?.id || '';
    if (!as) return refuse('Wähle zuerst, mit welcher Figur du würfelst.');
  }
  const hidden = app.ui.hiddenRoll ?? (app.role === 'gm' && !!app.state.settings.gmRollsHidden);
  app.set('adv', 0);
  return app.dispatch('roll', { formula: f, label, char: as || undefined, dc, hidden });
}

/* ───── Protokoll ───── */

function Dice({ roll }) {
  return html`<span class="chips">${roll.groups.map((g) => g.dice.map((d) => html`<span
    class=${cx('chip', d.drop && 'drop', d.x && 'boom', d.ok === true && 'ok', d.ok === false && 'no', g.sides === 20 && !d.drop && (d.v === 20 ? 'hit' : d.v === 1 && 'miss'))}
    title=${g.sides === 'F' ? 'Fate-Würfel' : 'W' + g.sides}>${face(g.sides, d.v)}</span>`))}</span>`;
}

const verdict = (r) => (r.ok !== undefined ? (r.ok ? 'Geschafft' : 'Misslungen') : r.crit === 'hit' ? 'Volltreffer!' : r.crit === 'miss' ? 'Patzer!' : '');

function Entry({ e, app }) {
  const s = app.state;
  if (e.type === 'sys') return html`<li class="log-sys">${e.text}</li>`;
  if (e.type === 'story') return html`<li class="log-story parchment">${e.name && html`<h4>${e.name}</h4>`}<${Text} text=${e.text}/></li>`;
  if (e.type === 'table') return html`<li class=${cx('log-table', e.hidden && 'secret')}><div class="log-head"><${Icon} name="perspective-dice-six-faces-random"/><strong>${e.name}</strong>
    ${e.hidden && html`<em>nur Spielleitung</em>`}</div><${Text} text=${e.text}/></li>`;
  const mine = e.from === app.me;
  const whisper = e.to ? 'flüstert an ' + Object.keys(e.to).filter((id) => id !== e.from).map((id) => (id === app.me ? 'dich' : nameOf(s, id))).join(', ') : '';
  const art = e.as ? s.chars[e.as]?.art : '';
  const r = e.roll;
  return html`<li class=${cx('log-msg', r && 'roll', mine && 'mine', e.to && 'whisper', e.hidden && 'secret')} style=${{ '--who': e.color || 'var(--brass)' }}>
    <div class="log-head">
      ${art ? html`<${Art} art=${art} color=${e.color} name=${e.name} size=${20}/>` : null}
      <strong>${e.name}</strong>
      ${e.from === 'gm' && e.as ? html`<em>gespielt von der Spielleitung</em>` : null}
      ${whisper && html`<em>${whisper}</em>`}
      ${e.hidden && html`<em>${app.role === 'gm' && mine ? 'nur für dich' : 'verdeckt'}</em>`}
      <time>${new Date(e.at).toLocaleTimeString('de-DE', { hour: '2-digit', minute: '2-digit' })}</time>
    </div>
    ${r ? html`<div class=${cx('log-roll', r.crit, r.ok === true && 'hit', r.ok === false && 'miss')}>
      <div class="roll-info"><span class="roll-label">${e.text || r.label || 'Wurf'}</span><code>${pretty(r.formula)}${r.dc !== undefined && !r.success ? ` gegen ${r.dc}` : ''}</code><${Dice} roll=${r}/></div>
      <div class="roll-total"><b>${r.total}</b>${r.success !== undefined && html`<small>${r.total === 1 ? 'Erfolg' : 'Erfolge'}</small>`}${verdict(r) && html`<small>${verdict(r)}</small>`}</div>
    </div>` : e.emote ? html`<p class="emote">${e.text}</p>` : html`<${Text} text=${e.text}/>`}
  </li>`;
}

function Log({ app }) {
  const [limit, setLimit] = useState(SHOWN);
  const box = useRef(null), stick = useRef(true);
  const all = entries(app.state);
  const list = all.slice(-limit);
  const top = list.at(-1)?.n || 0;
  useLayoutEffect(() => { if (stick.current) box.current.scrollTop = box.current.scrollHeight; }, [top, list.length]);
  useEffect(() => { app.set('chatSeen', top); }, [top]);
  return html`<ol class="log" ref=${box} aria-live="polite" aria-label="Protokoll" tabindex="0"
    onScroll=${(e) => { const el = e.currentTarget; stick.current = el.scrollHeight - el.scrollTop - el.clientHeight < 60; }}>
    ${all.length > list.length && html`<li class="more"><${Btn} small kind="ghost" onClick=${() => { stick.current = false; setLimit(limit + SHOWN); }}>Ältere zeigen<//></li>`}
    ${!all.length && html`<li class="log-sys">Noch ist es still am Tisch.</li>`}
    ${list.map((e) => html`<${Entry} key=${e.id} e=${e} app=${app}/>`)}
  </ol>`;
}

/* ───── Eingabe ───── */

function command(app, raw, to, as) {
  const m = /^\/(\S+)\s*([\s\S]*)$/.exec(raw);
  if (!m) return app.dispatch('chat', { text: raw, to, as });
  const [, cmd, rest] = m;
  const whisper = (id, text) => app.dispatch('chat', { text, to: { [id]: true }, as });
  if (/^(r|w|wurf)$/i.test(cmd)) {
    const [f, ...label] = rest.split('#');
    return rollDice(app, f, { label: label.join('#').trim() || undefined, adv: 0 });
  }
  if (/^me$/i.test(cmd)) return app.dispatch('chat', { text: rest, to, as, emote: true });
  if (/^(gm|sl)$/i.test(cmd)) return whisper('gm', rest);
  if (/^(f|fl)$/i.test(cmd)) {
    const low = rest.toLowerCase();
    const hit = Object.values(app.state.players).sort((a, b) => b.name.length - a.name.length).find((p) => low.startsWith(p.name.toLowerCase() + ' '));
    if (!hit) return toast('So geht es: /f Name Nachricht', { kind: 'error' });
    return whisper(hit.id, rest.slice(hit.name.length + 1));
  }
  toast('/w 2W6+1 würfelt · /me lacht · /sl geheim an die Spielleitung · /f Name flüstert', { ms: 7000 });
  return Promise.resolve({ error: 'unbekannt' });
}

function Composer({ app }) {
  const s = app.state, gm = app.role === 'gm';
  const [text, setText] = useUI('chatDraft', '');
  const [as, setAs] = useUI('chatAs', '');
  const [to, setTo] = useUI('whisper', '');
  const chars = gm ? Object.values(s.chars).sort((a, b) => a.name.localeCompare(b.name, 'de')) : ownChars(app);
  const speaker = chars.some((c) => c.id === as) ? as : '';
  const targets = [...(gm ? [] : [['gm', 'Spielleitung']]), ...Object.values(s.players).filter((p) => p.id !== app.me).map((p) => [p.id, p.name])];
  const target = targets.some(([id]) => id === to) ? to : '';
  const send = async (e) => {
    e?.preventDefault();
    const raw = text.trim();
    if (!raw) return;
    setText('');
    const r = await command(app, raw, target ? { [target]: true } : undefined, speaker || undefined);
    if (r?.error) setText(raw);
  };
  return html`<form class="composer" onSubmit=${send}>
    <div class="row">
      <select class="input small grow" aria-label="Sprechen und würfeln als" value=${speaker} onChange=${(e) => setAs(e.currentTarget.value)}>
        <option value="">Als ${gm ? 'Spielleitung' : 'ich selbst'}</option>${chars.map((c) => html`<option key=${c.id} value=${c.id}>Als ${c.name}</option>`)}</select>
      <select class=${cx('input small grow', target && 'whisper')} aria-label="Empfänger" value=${target} onChange=${(e) => setTo(e.currentTarget.value)}>
        <option value="">An alle</option>${targets.map(([id, n]) => html`<option key=${id} value=${id}>Flüstern: ${n}</option>`)}</select>
    </div>
    <div class="row">
      <textarea class="input grow" id="chat-input" rows="1" maxlength="4000" aria-label="Nachricht" placeholder=${target ? 'Flüstern …' : 'Sag etwas … (/w 2W6 würfelt)'}
        value=${text} onInput=${(e) => setText(e.currentTarget.value)}
        onKeyDown=${(e) => { if (e.key === 'Enter' && !e.shiftKey) send(e); if (e.key === 'Escape') e.currentTarget.blur(); }}></textarea>
      <${Btn} type="submit" kind="primary" icon="paper-plane" title="Senden"/>
    </div>
  </form>`;
}

const DICE = [4, 6, 8, 10, 12, 20, 100];

function DiceTray({ app }) {
  const s = app.state;
  const [open, setOpen] = useUI('diceOpen', window.innerHeight > 700 && window.innerWidth > 820);
  const [count, setCount] = useUI('diceCount', 1);
  const [mod, setMod] = useUI('diceMod', 0);
  const [adv, setAdv] = useUI('adv', 0);
  const [choice, setHidden] = useUI('hiddenRoll', null);   // null: wie in den Einstellungen
  const hidden = choice ?? (app.role === 'gm' && !!s.settings.gmRollsHidden);
  const [formula, setFormula] = useState('');
  const signed = mod ? (mod > 0 ? '+' + mod : String(mod)) : '';
  const stepper = (label, value, set, min, max) => html`<div class="stepper" role="group" aria-label=${label}>
    <span>${label}</span><${Btn} small title=${label + ' verringern'} onClick=${() => set(Math.max(min, value - 1))}>−<//>
    <output>${label === 'Bonus' && value > 0 ? '+' : ''}${value}</output><${Btn} small title=${label + ' erhöhen'} onClick=${() => set(Math.min(max, value + 1))}>+<//></div>`;
  return html`<section class="dice-tray" aria-label="Würfel">
    <div class="quick">
      <${Btn} small kind="ghost" icon="rolling-dices" title=${open ? 'Würfelbrett einklappen' : 'Würfelbrett ausklappen'} active=${open} onClick=${() => setOpen(!open)}/>
      ${(s.system.quick || []).map((q) => html`<${Btn} small key=${q} class="quick-roll" onClick=${() => rollDice(app, q)}>${pretty(q)}<//>`)}
    </div>
    ${open && html`<div class="tray-body">
      <div class="dice-row">${DICE.map((d) => html`<button type="button" key=${d} class=${cx('die', 'd' + d)} title=${`${count}W${d}${signed} würfeln`}
        onClick=${() => rollDice(app, `${count}d${d}${signed}`)}><${DieShape} sides=${d} value=${d}/></button>`)}</div>
      <div class="row wrap">${stepper('Anzahl', count, setCount, 1, 30)}${stepper('Bonus', mod, setMod, -50, 50)}</div>
      <div class="row wrap">
        <div class="segmented" role="radiogroup" aria-label="Vorteil oder Nachteil beim W20">${[[-1, 'Nachteil'], [0, 'Normal'], [1, 'Vorteil']].map(([v, n]) => html`<button type="button"
          role="radio" aria-checked=${String(adv === v)} class=${cx(adv === v && 'on')} onClick=${() => setAdv(v)}>${n}</button>`)}</div>
        <${Btn} small icon=${hidden ? 'sight-disabled' : 'eyeball'} active=${hidden} onClick=${() => setHidden(!hidden)}
          title=${app.role === 'gm' ? 'Ergebnis siehst nur du' : 'Ergebnis sehen nur du und die Spielleitung'}>Verdeckt<//>
      </div>
      <form class="row" onSubmit=${(e) => { e.preventDefault(); if (formula.trim()) rollDice(app, formula); }}>
        <input class="input small grow" aria-label="Eigene Formel" placeholder="Eigene Formel, z. B. 4W6kh3" value=${formula} onInput=${(e) => setFormula(e.currentTarget.value)}/>
        <${Btn} small type="submit">Würfeln<//></form>
    </div>`}
  </section>`;
}

export default function Chat() {
  const app = useApp();
  if (!app.state) return null;
  return html`<div class="chat"><${Log} app=${app}/><${DiceTray} app=${app}/><${Composer} app=${app}/></div>`;
}

export function init(app) { app.set('chatSeen', entries(app.state).at(-1)?.n || 0); }
export const badge = (app) => {
  const seen = app.get('chatSeen', 0);
  return Object.values(app.state?.log || {}).filter((e) => e.n > seen && e.from !== app.me).length || '';
};

/* ───── Würfel auf dem Tisch ───── */

const SHAPES = {
  4: ['50,6 96,88 4,88', 66], 6: ['14,14 86,14 86,86 14,86', 52], 8: ['50,3 93,50 50,97 7,50', 52],
  10: ['50,3 95,40 50,97 5,40', 50], 12: ['50,4 96,38 79,93 21,93 4,38', 56], 20: ['50,3 92,26 92,74 50,97 8,74 8,26', 55],
};

export function DieShape({ sides, value }) {
  const [points, y] = SHAPES[sides] || (sides === 'F' ? SHAPES[6] : ['50,4 73,10 90,27 96,50 90,73 73,90 50,96 27,90 10,73 4,50 10,27 27,10', 52]);
  return html`<svg viewBox="0 0 100 100" aria-hidden="true"><polygon class="face" points=${points}/>
    ${sides === 20 && html`<polygon class="ridge" points="50,20 80,71 20,71"/>`}${sides === 10 && html`<path class="ridge" d="M5 40L30 62H70L95 40M50 97L30 62M50 97L70 62"/>`}
    <text x="50" y=${y} text-anchor="middle" dominant-baseline="central" font-size=${String(value).length > 2 ? 26 : 34}>${value}</text></svg>`;
}

function Throw({ e, onClose }) {
  const r = e.roll;
  const dice = r.groups.flatMap((g) => g.dice.map((d) => ({ ...d, sides: g.sides })));
  const shown = dice.slice(0, 14);
  const still = matchMedia('(prefers-reduced-motion: reduce)').matches;
  const [rolling, setRolling] = useState(!still && !!shown.length);
  const [, tick] = useState(0);
  useEffect(() => {
    if (!rolling) return;
    const flicker = setInterval(() => tick((n) => n + 1), 70);
    const stop = setTimeout(() => setRolling(false), 750);
    return () => { clearInterval(flicker); clearTimeout(stop); };
  }, []);
  const any = (sides) => (sides === 'F' ? Math.floor(Math.random() * 3) - 1 : 1 + Math.floor(Math.random() * sides));
  return html`<button type="button" class=${cx('throw', rolling && 'rolling', !rolling && r.crit)} onClick=${onClose} style=${{ '--who': e.color || 'var(--brass)' }}
    aria-label=${`${e.name} würfelt ${r.total}. Schließen`}>
    <span class="throw-who">${e.name}${e.text ? ' · ' + e.text : ''}${e.hidden ? ' · verdeckt' : ''}</span>
    <span class="throw-dice">${shown.map((d, i) => html`<span class=${cx('die', !rolling && d.drop && 'drop')} style=${{ '--i': i }}>
      <${DieShape} sides=${d.sides} value=${face(d.sides, rolling ? any(d.sides) : d.v)}/></span>`)}
      ${dice.length > shown.length && html`<span class="hint">+${dice.length - shown.length}</span>`}</span>
    <span class="throw-total">${rolling ? '…' : r.total}</span>
    <span class="throw-verdict">${!rolling && verdict(r)}</span>
  </button>`;
}

export function Overlay({ app }) {
  const [list, setList] = useState([]);
  useEffect(() => {
    const timers = new Set();
    const drop = (id) => setList((l) => l.filter((x) => x.id !== id));
    const off = app.on('roll', (ev) => {
      const e = app.state?.log?.[ev.id];
      if (!e?.roll) return;
      audio.dice();
      setList((l) => [...l.slice(-1), e]);
      timers.add(setTimeout(() => drop(e.id), 3800));
    });
    return () => { off(); timers.forEach(clearTimeout); };
  }, []);
  return html`<div class="throws">${list.map((e) => html`<${Throw} key=${e.id} e=${e} onClose=${() => setList((l) => l.filter((x) => x.id !== e.id))}/>`)}</div>`;
}
