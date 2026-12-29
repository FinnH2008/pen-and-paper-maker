// KI-Bereich: Für die Spielleitung Figuren, Erfinden, Journal und Modelle – für die Gruppe das Reden mit Figuren.
import { html, useState, useEffect, useRef, Btn, Art, Icon, Field, Toggle, Tabs, Draft, Text, Empty, toast, confirmBox, copyText, cx } from './common.js';
import { useUI } from '../app.js';
import { uid } from '../core/util.js';
import { available, NO_APP } from '../ai/ai.js';
import { init as aiService } from '../ai/service.js';
import { WRITING, speakerName } from '../ai/prompts.js';
import { VOICE_FX } from '../audio/voicefx.js';
import { startRecording, playSpeech } from '../audio/speech.js';

export function init(app) {
  if (app.role !== 'gm') return undefined;
  const ai = aiService(app);
  ai.refresh();
  return app.on('ai-error', (ev) => toast(ev.text, { kind: 'error' }));
}

export const badge = (app) => (app.role === 'gm' && app.state ? aiService(app).unanswered().length || '' : '');

const fail = (e) => toast(e.message, { kind: 'error' });
const values = (o) => Object.values(o || {});
const byName = (a, b) => a.name.localeCompare(b.name, 'de');

function useService(app) {
  const ai = aiService(app);
  const [, force] = useState(0);
  useEffect(() => ai.watch(() => force((n) => n + 1)), []);
  return ai;
}

/** Läuft fn gerade? Fehler erscheinen als Hinweis. */
function useBusy() {
  const [busy, setBusy] = useState(false);
  const alive = useRef(true);
  useEffect(() => () => { alive.current = false; }, []);
  return [busy, async (fn) => {
    setBusy(true);
    try { await fn(); } catch (e) { fail(e); }
    if (alive.current) setBusy(false);
  }];
}

/* ───── Gespräch ───── */

/** Halten zum Sprechen (Maus, Finger oder Leertaste). */
function TalkButton({ app, cid, priv }) {
  const [mode, setMode] = useState('idle');
  const held = useRef(false), rec = useRef(null);
  const start = async () => {
    if (held.current || mode === 'send') return;
    held.current = true;
    try {
      const r = await startRecording();
      if (!held.current) { r.cancel(); toast('Halte die Taste gedrückt, während du sprichst.'); return; }
      rec.current = r;
      setMode('rec');
    } catch (e) {
      held.current = false;
      fail(e);
    }
  };
  const stop = async () => {
    if (!held.current) return;
    held.current = false;
    const r = rec.current;
    if (!r) return;
    rec.current = null;
    setMode('send');
    try {
      const pcm = await r.stop();
      if (pcm.length < 16000 * 0.3) toast('Halte die Taste gedrückt, während du sprichst.');
      else await app.sendSpeech(cid, pcm, priv);
    } catch (e) { fail(e); }
    setMode('idle');
  };
  useEffect(() => () => { held.current = false; rec.current?.cancel(); }, []);
  const key = (e, fn) => { if (e.key === ' ' || e.key === 'Enter') { e.preventDefault(); if (!e.repeat) fn(); } };
  return html`<button type="button" class=${cx('btn', 'ai-talk', mode)} aria-pressed=${String(mode === 'rec')}
    onPointerDown=${(e) => { if (e.button) return; e.preventDefault(); e.currentTarget.setPointerCapture?.(e.pointerId); start(); }}
    onPointerUp=${stop} onPointerCancel=${stop} onLostPointerCapture=${stop} onBlur=${stop} onContextMenu=${(e) => e.preventDefault()}
    onKeyDown=${(e) => key(e, start)} onKeyUp=${(e) => key(e, stop)}>
    <${Icon} name="microphone"/><span>${mode === 'rec' ? 'Ich höre zu – loslassen zum Senden' : mode === 'send' ? 'Wird verstanden …' : 'Halten und sprechen'}</span></button>`;
}

function History({ app, cid }) {
  const s = app.state, name = s.chars[cid]?.name;
  const list = values(s.log).filter((e) => e.type === 'chat' && (e.toNpc === cid || e.as === cid)).sort((a, b) => a.n - b.n).slice(-30);
  const box = useRef(null);
  useEffect(() => { if (box.current) box.current.scrollTop = box.current.scrollHeight; }, [list.at(-1)?.id]);
  if (!list.length) return html`<p class="hint">Noch hat niemand ${name} angesprochen.</p>`;
  return html`<ol class="ai-history" ref=${box} aria-live="polite" aria-label=${'Gespräch mit ' + name}>
    ${list.map((e) => {
      const npc = e.as === cid && e.from === 'gm';
      return html`<li key=${e.id} class=${cx(npc && 'npc', e.to && 'private')} style=${{ '--who': e.color || 'var(--brass)' }}>
        <b>${npc ? name : speakerName(s, e)}</b>${e.to && html` <em>privat</em>`}<${Text} text=${e.text}/></li>`;
    })}</ol>`;
}

function PlayerPanel({ app }) {
  const s = app.state;
  const [picked, setPicked] = useUI('npcTalk', '');
  const [priv, setPriv] = useUI('npcPrivate', false);
  const [text, setText] = useUI('npcDraft', '');
  const npcs = values(s.chars).filter((c) => c.talk).sort(byName);
  const npc = npcs.find((c) => c.id === picked) || npcs[0];
  const journal = values(s.journal).sort((a, b) => b.n - a.n);
  const send = async (e) => {
    e.preventDefault();
    const raw = text.trim();
    if (!raw) return;
    setText('');
    const r = await app.dispatch('npc.say', { char: npc.id, text: raw, private: priv });
    if (r.error) setText(raw);
  };
  return html`<div class="ai-panel">
    ${!s.settings.npcChat ? html`<${Empty} icon="gi:silenced" title="Gerade still">Die Spielleitung hat Gespräche mit Figuren ausgeschaltet.<//>`
    : !npc ? html`<${Empty} icon="gi:conversation" title="Niemand zum Reden">Sobald die Spielleitung eine Figur vorstellt, kannst du sie hier ansprechen.<//>`
    : html`
      <div class="ai-npcs" role="radiogroup" aria-label="Mit wem willst du reden?">
        ${npcs.map((c) => html`<button type="button" key=${c.id} role="radio" aria-checked=${String(c.id === npc.id)}
          class=${cx('ai-npc', c.id === npc.id && 'on')} style=${{ '--c': c.color }} onClick=${() => setPicked(c.id)}>
          <${Art} art=${c.art} color=${c.color} name=${c.name} size=${34}/><span>${c.name}</span></button>`)}</div>
      ${npc.desc && html`<p class="hint">${npc.desc}</p>`}
      <${History} app=${app} cid=${npc.id}/>
      <form class="row" onSubmit=${send}>
        <input class="input grow" maxlength="1000" aria-label=${'Zu ' + npc.name + ' sagen'} placeholder=${'Zu ' + npc.name + ' sagen …'} value=${text} onInput=${(e) => setText(e.currentTarget.value)}/>
        <${Btn} type="submit" kind="primary" icon="paper-plane" title="Sagen"/></form>
      <${Toggle} label="Unter vier Augen" hint="Nur du und die Spielleitung hören das." checked=${priv} onChange=${setPriv}/>
      <${TalkButton} key=${npc.id} app=${app} cid=${npc.id} priv=${priv}/>`}
    ${journal.length > 0 && html`<section class="ai-journal"><h3>Was bisher geschah</h3>
      ${journal.map((j, i) => html`<details key=${j.id} class="ai-card" open=${i === 0}><summary>${j.title}</summary><${Text} text=${j.text}/></details>`)}</section>`}
  </div>`;
}

/* ───── Spielleitung: Figuren ───── */

const DEFAULT_AI = { on: false, persona: '', knows: '', goal: '', memory: '', voice: '', voiceFx: '' };
const AI_FIELDS = [
  ['persona', 'Persönlichkeit', 'Wie ist die Figur, wie spricht sie?'],
  ['knows', 'Wissen', 'Was weiß sie? Alles hier kann die Gruppe herausfragen.'],
  ['goal', 'Ziel', 'Was will sie?'],
  ['memory', 'Gedächtnis', 'Schreibt die KI nach einigen Wortwechseln selbst fort.'],
];

function OpenTalks({ app, ai, onPick }) {
  const list = ai.unanswered();
  if (!list.length) return null;
  const s = app.state;
  return html`<section class="ai-card warn" aria-label="Offene Gespräche"><h3>Wartet auf Antwort</h3>
    ${list.slice(-5).map((t) => html`<div key=${t.key} class="ai-open">
      <p><b>${t.from === 'gm' ? 'Spielleitung' : s.players[t.from]?.name || 'Jemand'}</b> an <b>${s.chars[t.char]?.name || '?'}</b>${t.private && ' (privat)'}: ${t.text}</p>
      <div class="row wrap">
        ${available() && html`<${Btn} small kind="primary" onClick=${() => ai.respond(t.key)}>KI antworten<//>`}
        <${Btn} small onClick=${() => onPick(t)}>Selbst antworten<//>
        <${Btn} small kind="ghost" onClick=${() => ai.ignore(t)}>Übergehen<//></div></div>`)}</section>`;
}

function SpeakAs({ app, ai, ch }) {
  const [text, setText] = useUI('npcSay:' + ch.id, '');
  const [to, setTo] = useUI('npcSayTo', '');
  const [loud, setLoud] = useUI('npcSayLoud', true);
  const players = values(app.state.players);
  const target = players.some((p) => p.id === to) ? to : '';
  const send = async (e) => {
    e?.preventDefault();
    const raw = text.trim();
    if (!raw) return;
    setText('');
    const r = await ai.say(ch.id, raw, { to: target, loud });
    if (r.error) setText(raw);
  };
  return html`<form class="ai-card" onSubmit=${send}><h3>Als ${ch.name} sprechen</h3>
    <textarea class="input" id="ai-say" rows="2" maxlength="1000" aria-label=${'Als ' + ch.name + ' sprechen'} value=${text} onInput=${(e) => setText(e.currentTarget.value)}
      onKeyDown=${(e) => { if (e.key === 'Enter' && !e.shiftKey) send(e); }}></textarea>
    <div class="row">
      <select class="input small grow" aria-label="Empfänger" value=${target} onChange=${(e) => setTo(e.currentTarget.value)}>
        <option value="">An alle</option>${players.map((p) => html`<option key=${p.id} value=${p.id}>Nur ${p.name}</option>`)}</select>
      <${Btn} small type="submit" kind="primary" icon="paper-plane">Sagen<//></div>
    ${available() && html`<${Toggle} label="Laut vorlesen" checked=${loud} onChange=${setLoud}/>`}
  </form>`;
}

function Figures({ app, ai }) {
  const s = app.state;
  const [picked, setPicked] = useUI('npcEdit', '');
  const [busy, run] = useBusy();
  const chars = values(s.chars).filter((c) => c.kind !== 'pc' || c.ai).sort((a, b) => (!!b.ai?.on - !!a.ai?.on) || byName(a, b));
  const ch = chars.find((c) => c.id === picked) || chars[0];
  const pick = (t) => {
    setPicked(t.char);
    app.set('npcSayTo', t.private ? t.from : '');
    setTimeout(() => document.getElementById('ai-say')?.focus(), 50);
  };
  if (!ch) return html`<${OpenTalks} app=${app} ai=${ai} onPick=${pick}/><${Empty} icon="gi:character" title="Noch keine Figur">Lege im Reiter „Figuren“ eine Nichtspielerfigur an oder lass dir unter „Erfinden“ welche ausdenken.<//>`;
  const a = { ...DEFAULT_AI, ...ch.ai };
  // Stand erst beim Speichern lesen: ein später Draft darf keine neueren Felder überschreiben.
  const setAi = (cid, patch) => {
    const cur = app.state.chars[cid];
    if (!cur) return;
    const path = ['chars', cid, 'ai'];
    app.dispatch(cur.ai ? 'merge' : 'set', { path, value: cur.ai ? patch : { ...DEFAULT_AI, ...patch } });
  };
  const voices = ai.info.voices;
  return html`<${OpenTalks} app=${app} ai=${ai} onPick=${pick}/>
    <${Field} label="Figur"><select class="input" value=${ch.id} onChange=${(e) => setPicked(e.currentTarget.value)}>
      ${chars.map((c) => html`<option key=${c.id} value=${c.id}>${c.name}${c.ai?.on ? (c.shared ? ' · redet' : ' · verborgen') : ''}</option>`)}</select><//>
    <${Toggle} label="Lässt sich ansprechen" hint="Die KI antwortet in ihrem Namen." checked=${a.on} onChange=${(on) => setAi(ch.id, { on })}/>
    <${Toggle} label="Für die Gruppe sichtbar" hint="Nur sichtbare Figuren kann man ansprechen." checked=${ch.shared} onChange=${(v) => app.dispatch('set', { path: ['chars', ch.id, 'shared'], value: v })}/>
    <${SpeakAs} key=${'say' + ch.id} app=${app} ai=${ai} ch=${ch}/>
    ${AI_FIELDS.map(([k, label, hint]) => html`<${Field} key=${ch.id + k} label=${label} hint=${hint}>
      <${Draft} key=${ch.id + k} value=${a[k]} multiline rows=${k === 'goal' ? 2 : 3} maxlength="4000" onSave=${(v) => setAi(ch.id, { [k]: v })}/><//>`)}
    <${Field} label="Stimme"><select class="input" value=${a.voice} onChange=${(e) => setAi(ch.id, { voice: e.currentTarget.value })}>
      <option value="">${voices.length ? 'Automatisch' : 'Automatisch (noch keine Stimmen geladen)'}</option>
      ${voices.map((v) => html`<option key=${v.id} value=${v.id}>${v.name}${v.gender === 'f' ? ' ♀' : v.gender === 'm' ? ' ♂' : ''}</option>`)}</select><//>
    <${Field} label="Stimmfilter"><select class="input" value=${a.voiceFx} onChange=${(e) => setAi(ch.id, { voiceFx: e.currentTarget.value })}>
      <option value="">Keiner</option>${VOICE_FX.map((f) => html`<option key=${f.id} value=${f.id}>${f.name}</option>`)}</select><//>
    ${available() && html`<${Btn} small icon="speaker" disabled=${busy} onClick=${() => run(async () => {
      const { sampleRate, pcm } = await ai.synth(`Seid gegrüßt. Ich bin ${ch.name}.`, a.voice);
      await playSpeech(pcm, sampleRate, a.voiceFx);
    })}>Stimme probehören<//>`}`;
}

/* ───── Spielleitung: Erfinden ───── */

const Count = ({ value, onChange, max = 6 }) => html`<select class="input small ai-count" aria-label="Anzahl" value=${value} onChange=${(e) => onChange(+e.currentTarget.value)}>
  ${Array.from({ length: max - 1 }, (_, i) => i + 2).map((n) => html`<option key=${n} value=${n}>${n}</option>`)}</select>`;

/** Vorschläge zum Ankreuzen. */
function Picks({ list, off, setOff, title, sub }) {
  return list.map((x, i) => html`<label key=${i} class="ai-card ai-pick">
    <input type="checkbox" checked=${!off[i]} onChange=${(e) => setOff({ ...off, [i]: !e.currentTarget.checked })}/>
    <span><b>${title(x)}</b><small>${sub(x)}</small></span></label>`);
}

function Ensemble({ app, ai }) {
  const [theme, setTheme] = useUI('ensTheme', '');
  const [count, setCount] = useUI('ensCount', 4);
  const [list, setList] = useUI('ensList', null);
  const [off, setOff] = useUI('ensOff', {});
  const [shared, setShared] = useUI('ensShared', false);
  const [busy, run] = useBusy();
  const make = () => run(async () => { const l = await ai.ensemble(theme, count); setOff({}); setList(l); });
  const chosen = (list || []).filter((_, i) => !off[i]);
  return html`<section class="ai-section"><h3>Figuren-Ensemble</h3>
    <div class="row"><input class="input grow" aria-label="Thema der Figuren" placeholder="Thema, z. B. Schmugglerhafen" value=${theme} onInput=${(e) => setTheme(e.currentTarget.value)}/>
      <${Count} value=${count} onChange=${setCount}/></div>
    <${Btn} kind="primary" icon="gi:character" disabled=${busy || !available()} onClick=${make}>${busy ? 'Denkt …' : 'Figuren erfinden'}<//>
    ${list && html`<${Picks} list=${list} off=${off} setOff=${setOff} title=${(f) => f.name} sub=${(f) => [f.desc, f.persona].filter(Boolean).join(' – ')}/>
      <${Toggle} label="Gleich für die Gruppe sichtbar" checked=${shared} onChange=${setShared}/>
      <div class="row"><${Btn} small kind="primary" disabled=${!chosen.length || busy} onClick=${() => run(async () => {
        const ids = await ai.adopt(chosen, { shared });
        setList(null);
        app.set('npcEdit', ids[0]);
        toast(`${ids.length} Figuren übernommen.`, { kind: 'ok' });
      })}>Übernehmen<//><${Btn} small kind="ghost" onClick=${() => setList(null)}>Verwerfen<//></div>`}
  </section>`;
}

function Ideas({ ai }) {
  const [topic, setTopic] = useUI('ideaTopic', '');
  const [count, setCount] = useUI('ideaCount', 3);
  const [list, setList] = useUI('ideaList', null);
  const [off, setOff] = useUI('ideaOff', {});
  const [busy, run] = useBusy();
  const chosen = (list || []).filter((_, i) => !off[i]);
  return html`<section class="ai-section"><h3>Story-Ideen</h3>
    <div class="row"><input class="input grow" aria-label="Thema der Story" placeholder="Worum soll es gehen?" value=${topic} onInput=${(e) => setTopic(e.currentTarget.value)}/>
      <${Count} value=${count} onChange=${setCount}/></div>
    <${Btn} kind="primary" icon="gi:scroll-unfurled" disabled=${busy || !available()} onClick=${() => run(async () => { const l = await ai.ideas(topic, count); setOff({}); setList(l); })}>${busy ? 'Denkt …' : 'Szenen vorschlagen'}<//>
    ${list && html`<${Picks} list=${list} off=${off} setOff=${setOff} title=${(x) => x.title} sub=${(x) => x.text}/>
      <div class="row"><${Btn} small kind="primary" disabled=${!chosen.length || busy} onClick=${() => run(async () => {
        await ai.insertIdeas(chosen);
        setList(null);
        toast('Als Knoten in die Story eingefügt.', { kind: 'ok' });
      })}>In die Story einfügen<//><${Btn} small kind="ghost" onClick=${() => setList(null)}>Verwerfen<//></div>`}
  </section>`;
}

function Writing({ app, ai }) {
  const [kind, setKind] = useUI('writeKind', 'scene');
  const [wish, setWish] = useUI('writeWish', '');
  const [out, setOut] = useUI('writeOut', '');
  const [busy, run] = useBusy();
  const go = () => run(async () => {
    let text = '';
    setOut('');
    const full = await ai.write(kind, wish, (piece) => setOut((text += piece)));
    setOut(full.trim());
  });
  const keep = async () => {
    const id = uid('n'), title = (wish.trim() || WRITING.find((w) => w.id === kind).name).slice(0, 80);
    const r = await app.dispatch('set', { path: ['notes', id], value: { id, title, text: out, n: values(app.state.notes).length + 1 } });
    if (!r.error) toast('Als Notiz gespeichert.', { kind: 'ok' });
  };
  return html`<section class="ai-section"><h3>Schreibhilfe</h3>
    <select class="input" aria-label="Art der Hilfe" value=${kind} onChange=${(e) => setKind(e.currentTarget.value)}>${WRITING.map((w) => html`<option key=${w.id} value=${w.id}>${w.name}</option>`)}</select>
    <textarea class="input" rows="2" aria-label="Wunsch" placeholder="z. B. die Gruppe betritt die versunkene Kapelle" value=${wish} onInput=${(e) => setWish(e.currentTarget.value)}></textarea>
    <${Btn} kind="primary" icon="quill-ink" disabled=${busy || !available()} onClick=${go}>${busy ? 'Schreibt …' : 'Schreiben'}<//>
    ${out && html`<div class="ai-card" aria-live="polite"><${Text} text=${out}/>
      <div class="row wrap"><${Btn} small onClick=${() => copyText(out)}>Kopieren<//><${Btn} small onClick=${keep}>Als Notiz<//><${Btn} small kind="ghost" onClick=${() => setOut('')}>Verwerfen<//></div></div>`}
  </section>`;
}

/* ───── Spielleitung: Journal ───── */

function Journal({ app, ai }) {
  const [busy, run] = useBusy();
  const [progress, setProgress] = useState('');
  const list = values(app.state.journal).sort((a, b) => b.n - a.n);
  const end = () => run(async () => {
    try { await ai.summarize(setProgress); toast('Zusammenfassung liegt im Journal.', { kind: 'ok' }); }
    finally { setProgress(''); }
  });
  const merge = (id, value) => app.dispatch('merge', { path: ['journal', id], value });
  return html`<${Btn} kind="primary" icon="gi:scroll-unfurled" disabled=${busy || !available()} onClick=${end}>Abend beenden → Zusammenfassung<//>
    ${progress && html`<p class="hint" role="status">${progress}</p>`}
    ${!list.length && html`<p class="hint">Am Ende des Abends schreibt die KI hier „Was bisher geschah“. Geflüster und Verdecktes bleiben außen vor.</p>`}
    ${list.map((j) => html`<article key=${j.id} class="ai-card">
      <${Draft} key=${j.id + 't'} label="Titel" value=${j.title} maxlength="200" onSave=${(title) => merge(j.id, { title })}/>
      <${Draft} key=${j.id} label="Zusammenfassung" value=${j.text} multiline rows="8" onSave=${(text) => merge(j.id, { text })}/>
      <${Toggle} label="Für die Gruppe sichtbar" checked=${j.shared} onChange=${(shared) => merge(j.id, { shared })}/>
      <div class="row end"><${Btn} small kind="ghost" icon="trash-can" onClick=${async () => {
        if (await confirmBox(`„${j.title}“ löschen?`, { ok: 'Löschen', danger: true })) app.dispatch('del', { path: ['journal', j.id] });
      }}>Löschen<//></div></article>`)}`;
}

/* ───── Spielleitung: Modelle ───── */

const gb = (n) => `${(+n || 0).toLocaleString('de-DE', { maximumFractionDigits: 1 })} GB`;
const FITS = { gpu: 'läuft auf der Grafikkarte', cpu: 'läuft auf dem Prozessor', no: 'zu groß für diesen Rechner' };

function ModelCard({ ai, m, speech }) {
  const [busy, run] = useBusy();
  const d = ai.info.downloads[m.id];
  const running = d?.state === 'running';
  const loaded = ai.info.loaded === m.id, loading = ai.info.loading === m.id;
  const part = d?.total ? d.done / d.total : m.partialBytes / (m.sizeGb * 1e9);
  const del = async () => { if (await confirmBox(`${m.name} (${gb(m.sizeGb)}) löschen?`, { ok: 'Löschen', danger: true })) run(() => ai.remove(m.id)); };
  return html`<article class=${cx('ai-card', loaded && 'on')} data-model=${m.id}>
    <header class="row spread"><b>${m.name}</b><small>${speech ? (m.kind === 'stt' ? 'Zuhören' : 'Sprechen') : `Stufe ${m.tier} von 5`} · ${gb(m.sizeGb)}</small></header>
    <p class="hint">${m.desc}</p>
    <p class="ai-tags">${m.recommended && html`<span class="good">Empfohlen</span>`}${m.fits && html`<span class=${m.fits === 'no' ? 'bad' : ''}>${FITS[m.fits]}</span>`}
      ${m.license && html`<span>${m.license}</span>`}${loaded && html`<span class="good">Gestartet</span>`}</p>
    ${running && html`<progress max="1" value=${part || 0} aria-label=${'Laden ' + m.name}></progress>
      <p class="hint">${Math.round((part || 0) * 100)} %${d.speed ? ` · ${(d.speed / 1e6).toFixed(1)} MB/s` : ''}</p>`}
    ${d?.state === 'error' && html`<p class="ai-error">${d.error || 'Das Laden hat nicht geklappt.'}</p>`}
    <div class="row wrap">
      ${running ? html`<${Btn} small onClick=${() => run(() => ai.cancelDownload(m.id))}>Abbrechen<//>`
      : !m.downloaded ? html`<${Btn} small kind="primary" disabled=${busy} onClick=${() => run(() => ai.download(m.id))}>${m.partialBytes ? 'Weiterladen' : 'Herunterladen'}<//>`
      : speech ? html`<span class="hint">Bereit.</span>`
      : loaded ? html`<${Btn} small onClick=${() => run(() => ai.unload())}>Stoppen<//>`
      : html`<${Btn} small kind="primary" disabled=${busy || !!ai.info.loading} onClick=${() => run(() => ai.start(m.id))}>${loading ? 'Startet …' : 'Starten'}<//>`}
      ${!running && (m.downloaded || m.partialBytes > 0) && html`<${Btn} small kind="ghost" icon="trash-can" disabled=${busy} onClick=${del}>Löschen<//>`}
    </div></article>`;
}

function Models({ ai }) {
  const { specs, models, speech, error } = ai.info;
  if (!available()) return html`<${Empty} icon="gi:brain" title="Nur in der Windows-App">${NO_APP} Figuren bearbeiten und selbst als sie sprechen geht auch hier.<//>`;
  return html`${error && html`<p class="ai-error">${error}</p>`}
    ${specs && html`<section class="ai-card" aria-label="Dein Rechner"><h3>Dein Rechner</h3><dl class="ai-specs">
      <dt>Prozessor</dt><dd>${specs.cpu} (${specs.cores} Kerne)</dd>
      <dt>Arbeitsspeicher</dt><dd>${gb(specs.ramGb)}</dd>
      <dt>Grafik</dt><dd>${specs.gpus?.length ? specs.gpus.map((g) => html`<div>${g.name}${g.vramGb ? ` · ${gb(g.vramGb)}` : ''}</div>`) : 'keine passende Grafikkarte'}</dd>
      <dt>Platz frei</dt><dd>${gb(specs.diskFreeGb)}</dd>
      <dt>Rechnet mit</dt><dd>${specs.backend === 'vulkan' ? 'Grafikkarte (Vulkan)' : 'Prozessor'}</dd></dl></section>`}
    <${Toggle} label="Figuren antworten von selbst" checked=${ai.auto} onChange=${(v) => ai.setAuto(v)}/>
    <h3>Sprachmodell</h3>${models.map((m) => html`<${ModelCard} key=${m.id} ai=${ai} m=${m}/>`)}
    ${speech.length > 0 && html`<h3>Sprache</h3>${speech.map((m) => html`<${ModelCard} key=${m.id} ai=${ai} m=${m} speech=${true}/>`)}`}
    <${Btn} small kind="ghost" icon="anticlockwise-rotation" onClick=${() => ai.refresh()}>Neu einlesen<//>`;
}

function GmPanel({ app }) {
  const ai = useService(app);
  const [tab, setTab] = useUI('aiTab', 'figures');
  useEffect(() => { ai.refresh(); }, []);
  const loaded = ai.info.models.find((m) => m.id === ai.info.loaded)?.name || ai.info.loaded;
  return html`<div class="ai-panel">
    <p class="ai-status" role="status">${!available() ? NO_APP
    : ai.job ? html`<span>${ai.job} …${ai.waiting > 1 ? ` (${ai.waiting - 1} warten)` : ''}</span>
        ${ai.generating && html`<${Btn} small kind="ghost" onClick=${() => ai.stop()}>Stopp<//>`}`
    : loaded ? `${loaded} ist bereit.` : html`<span>Kein Sprachmodell gestartet.</span><${Btn} small onClick=${() => setTab('models')}>Modelle<//>`}</p>
    <${Tabs} class="ai-tabs" label="KI" value=${tab} onChange=${setTab} tabs=${[{ id: 'figures', name: 'Figuren' }, { id: 'create', name: 'Erfinden' }, { id: 'journal', name: 'Journal' }, { id: 'models', name: 'Modelle' }]}/>
    ${tab === 'create' ? html`<${Ensemble} app=${app} ai=${ai}/><${Ideas} ai=${ai}/><${Writing} app=${app} ai=${ai}/>`
    : tab === 'journal' ? html`<${Journal} app=${app} ai=${ai}/>`
    : tab === 'models' ? html`<${Models} ai=${ai}/>`
    : html`<${Figures} app=${app} ai=${ai}/>`}
  </div>`;
}

export default function Panel({ app }) {
  if (!app.state) return null;
  return app.role === 'gm' ? html`<${GmPanel} app=${app}/>` : html`<${PlayerPanel} app=${app}/>`;
}
