// Reiter „Stimmen“: Sprach-Chat (beitreten, stumm, taub, Lautstärke je Person), Verzaubern, Atmosphären und Musik.
import { html, useState, useEffect, Btn, Icon, Art, Field, Slider, Toggle, cx, toast, pickFile } from './common.js';
import { voiceEffectFor } from '../core/state.js';
import { VOICE_FX } from '../audio/voicefx.js';
import { AMBIENCES } from '../audio/audio.js';
import { importFile, onAssets } from '../store/assets.js';
import { listAssets } from '../store/db.js';

// Eigene Styles für diesen und den Soundboard-Reiter
export function styles() {
  if (document.querySelector('link[data-sound-css]')) return;
  const link = document.createElement('link');
  link.rel = 'stylesheet';
  link.href = new URL('../../css/sound.css', import.meta.url).href;
  link.dataset.soundCss = '';
  document.head.append(link);
}
styles();

/** Eigene und importierte Tondateien, neueste zuerst. */
export function useSoundFiles() {
  const [list, setList] = useState([]);
  useEffect(() => {
    let live = true;
    const load = () => listAssets().then((all) => {
      if (live) setList(all.filter((a) => a.kind === 'audio' && a.own !== false).sort((a, b) => b.created - a.created));
    }, () => {});
    load();
    const off = onAssets(load);
    return () => { live = false; off(); };
  }, []);
  return list;
}

const percent = (v) => Math.round(v * 100) + ' %';
const fxName = (id) => VOICE_FX.find((f) => f.id === id);

export const badge = (app) => (app.voice.joined ? '' : Object.keys(app.state?.vc || {}).length || '');

function Controls({ app }) {
  const voice = app.voice, inside = Object.keys(app.state.vc || {}).length;
  if (!voice.joined) {
    return html`<div class="snd-join">
      <${Btn} kind="primary" icon="microphone" disabled=${voice.busy} onClick=${() => voice.join()}>${voice.busy ? 'Verbinde …' : 'Sprach-Chat beitreten'}<//>
      <p class="hint">${inside ? `${inside} ${inside === 1 ? 'Person ist' : 'Personen sind'} schon drin.` : 'Noch ist niemand drin.'} Mit Kopfhörern gibt es kein Echo.</p></div>`;
  }
  return html`<div class="row wrap">
    <${Btn} icon=${voice.muted ? 'mute' : 'microphone'} active=${voice.muted} title="Eigenes Mikrofon stumm schalten" onClick=${() => voice.setMuted(!voice.muted)}>${voice.muted ? 'Stumm' : 'Mikrofon an'}<//>
    <${Btn} icon=${voice.deafened ? 'speaker-off' : 'speaker'} active=${voice.deafened} title="Niemanden hören" onClick=${() => voice.setDeafened(!voice.deafened)}>${voice.deafened ? 'Taub' : 'Ton an'}<//>
    <span class="grow"></span>
    <${Btn} kind="danger" icon="exit-door" onClick=${() => voice.leave()}>Verlassen<//></div>`;
}

function Person({ app, p }) {
  const s = app.state, voice = app.voice, gm = app.role === 'gm', me = p.id === app.me;
  const entry = s.vc?.[p.id];
  const speaking = app.speaking.has(p.id);
  const chosen = gm ? s.voiceFx?.[p.id] || '' : '';
  const effect = gm ? voiceEffectFor(s, p.id) : s.voiceFx?.[p.id] || '';
  const fx = fxName(effect);
  const hero = p.id === 'gm' ? null : Object.values(s.chars).find((c) => c.owners?.[p.id] && c.art);
  const status = !entry ? 'nicht im Sprach-Chat' : entry.muted ? 'stumm' : speaking ? 'spricht' : 'im Sprach-Chat';
  return html`<li class=${cx('snd-person', speaking && 'speaking', !entry && 'out')} data-voice=${p.id} style=${{ '--c': p.color }}>
    <div class="row">
      <span class="snd-face">${p.id === 'gm' ? html`<${Icon} name="crown" size=${20}/>` : html`<${Art} art=${hero?.art} color=${p.color} name=${p.name} size=${30}/>`}</span>
      <span class="grow snd-name"><b>${p.name}${me ? ' (du)' : ''}</b><small class="hint">${status}</small></span>
      ${fx && html`<span class="snd-curse" title=${fx.desc}><${Icon} name=${fx.icon}/> ${fx.name}</span>`}
      ${entry && html`<${Icon} class="snd-mic" name=${entry.muted ? 'mute' : 'microphone'} size=${18}/>`}
    </div>
    ${entry && voice.joined && !me && html`<${Slider} label="Lautstärke" min=${0} max=${2} step=${0.05} value=${voice.getVolume(p.id)}
      format=${percent} onInput=${(v) => voice.setVolume(p.id, v)}/>`}
    ${gm && html`<label class="snd-hex row"><${Icon} name="music-spell"/>
      <select class="input small grow" aria-label=${'Stimme von ' + p.name + ' verzaubern'} value=${chosen}
        onChange=${(e) => app.dispatch('voice.fx', { id: p.id, effect: e.currentTarget.value })}>
        <option value="">${effect && !chosen ? `Durch Zustand: ${fx?.name || effect}` : 'Keine Verzauberung'}</option>
        ${VOICE_FX.map((f) => html`<option key=${f.id} value=${f.id} selected=${f.id === chosen}>${f.name}</option>`)}
      </select></label>`}
  </li>`;
}

function Table({ app }) {
  const s = app.state;
  const people = [{ id: 'gm', name: 'Spielleitung', color: '#c99a4b' },
    ...Object.values(s.players).filter((p) => p.online || s.vc?.[p.id]).sort((a, b) => a.name.localeCompare(b.name, 'de'))];
  const mine = app.role !== 'gm' && fxName(s.voiceFx?.[app.me]);
  return html`
    ${mine && html`<p class="snd-banner" role="status"><${Icon} name=${mine.icon}/> <span><b>Du bist verzaubert: ${mine.name}.</b> ${mine.desc}</span></p>`}
    <ul class="snd-people" aria-label="Stimmen am Tisch">${people.map((p) => html`<${Person} key=${p.id} app=${app} p=${p}/>`)}</ul>`;
}

function Atmosphere({ app }) {
  const amb = app.state.audio?.amb || {};
  const on = AMBIENCES.filter((a) => a.id in amb);
  const set = (id, v) => app.dispatch('set', { path: ['audio', 'amb', id], value: v });
  const off = (id) => app.dispatch('del', { path: ['audio', 'amb', id] });
  return html`<section><h3>Atmosphäre</h3>
    <div class="snd-ambs">${AMBIENCES.map((a) => html`<button type="button" key=${a.id} class=${cx('snd-amb', a.id in amb && 'on')} data-amb=${a.id}
      aria-pressed=${String(a.id in amb)} onClick=${() => (a.id in amb ? off(a.id) : set(a.id, 0.6))}>
      <${Icon} name=${a.icon} size=${24}/><span>${a.name}</span></button>`)}</div>
    ${on.map((a) => html`<${Slider} key=${a.id} label=${a.name} min=${0.05} max=${1} step=${0.05} value=${amb[a.id]} format=${percent} onInput=${(v) => set(a.id, v)}/>`)}
    ${on.length > 0 && html`<div class="row end"><${Btn} small icon="speaker-off" onClick=${() => app.dispatch('set', { path: ['audio', 'amb'], value: {} })}>Alle aus<//></div>`}
  </section>`;
}

function Music({ app }) {
  const music = app.state.audio?.music;
  const files = useSoundFiles();
  const put = (value) => app.dispatch('set', { path: ['audio', 'music'], value });
  const start = (file) => put({ asset: file.id, name: String(file.name).slice(0, 120), vol: music?.vol ?? 0.7, loop: music?.loop ?? true, at: Date.now(), on: true });
  const upload = async () => {
    const [file] = await pickFile('audio/*');
    if (!file) return;
    try {
      const rec = await importFile(file);
      if (rec.kind !== 'audio') throw new Error('Das ist keine Tondatei.');
      start(rec);
    } catch (e) { toast(e.message, { kind: 'error' }); }
  };
  return html`<section><h3>Musik</h3>
    ${music && html`<div class="snd-now">
      <div class="row"><${Icon} name="musical-notes"/><b class="grow">${music.name || 'Musik'}</b>
        ${music.on === false
          ? html`<${Btn} small kind="primary" icon="play-button" title="Von vorn abspielen" onClick=${() => put({ ...music, on: true, at: Date.now() })}/>`
          : html`<${Btn} small icon="stop-sign" title="Musik anhalten" onClick=${() => put({ ...music, on: false })}/>`}
        <${Btn} small kind="ghost" icon="trash-can" title="Musik entfernen" onClick=${() => put(null)}/></div>
      <${Slider} label="Für alle" min=${0} max=${1} step=${0.05} value=${music.vol ?? 1} format=${percent} onInput=${(vol) => put({ ...music, vol })}/>
      <${Toggle} label="In Schleife" checked=${music.loop} onChange=${(loop) => put({ ...music, loop })}/>
    </div>`}
    ${files.length > 0 && html`<${Field} label="Aus deinen Dateien">
      <select class="input small" value="" onChange=${(e) => { const f = files.find((x) => x.id === e.currentTarget.value); e.currentTarget.value = ''; if (f) start(f); }}>
        <option value="">Titel wählen …</option>${files.map((f) => html`<option key=${f.id} value=${f.id}>${f.name}</option>`)}</select><//>`}
    <${Btn} small icon="cloud-upload" onClick=${upload}>Musikdatei hochladen<//>
  </section>`;
}

export default function Voice({ app }) {
  return html`<div class="snd">
    <section><h3>Sprach-Chat</h3><${Controls} app=${app}/><${Table} app=${app}/></section>
    ${app.role === 'gm' && html`<${Atmosphere} app=${app}/><${Music} app=${app}/>`}
    <details><summary>Deine Lautstärke</summary>
      ${[['master', 'Gesamt'], ['amb', 'Atmosphäre'], ['sfx', 'Geräusche'], ['music', 'Musik']].map(([k, name]) =>
        html`<${Slider} key=${k} label=${name} value=${app.volume(k)} format=${percent} onInput=${(v) => app.volume(k, v)}/>`)}</details>
  </div>`;
}
