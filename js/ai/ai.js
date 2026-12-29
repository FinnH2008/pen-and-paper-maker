// Brücke zur lokalen KI der Windows-App (Tauri-Befehle, siehe docs/ARCHITEKTUR.md). Im Browser gibt es sie nicht.
import { uid } from '../core/util.js';

const tauri = () => globalThis.window?.__TAURI__;

export const NO_APP = 'Die lokale KI gibt es nur in der Windows-App.';
export const available = () => typeof tauri()?.core?.invoke === 'function';

export async function call(cmd, args) {
  if (!available()) throw new Error(NO_APP);
  try {
    return await tauri().core.invoke(cmd, args);
  } catch (e) {
    throw new Error((typeof e === 'string' ? e : e?.message) || 'Die lokale KI hat nicht geantwortet.');
  }
}

/** Auf ein Ereignis der App hören → Abmelden. */
export function listen(event, fn) {
  if (!available() || !tauri().event?.listen) return () => {};
  let off = null, dead = false;
  Promise.resolve(tauri().event.listen(event, (e) => fn(e.payload)))
    .then((u) => { if (dead) u?.(); else off = u; }, (e) => console.warn(e));
  return () => { dead = true; off?.(); };
}

/* ───── Sprachmodell ───── */

export const specs = () => call('ai_specs');
export const models = () => call('ai_models');
export const download = (id) => call('ai_download', { id });
export const cancelDownload = (id) => call('ai_cancel_download', { id });
export const remove = (id) => call('ai_delete', { id });
export const load = (id) => call('ai_load', { id });
export const unload = () => call('ai_unload');
export const status = () => call('ai_status');
export const stop = (id) => call('ai_stop', { id });

/** Eine Antwort erzeugen; onToken bekommt die Stücke, sobald sie fertig sind. */
export async function generate({ id = uid('g'), messages, maxTokens = 256, temperature = 0.8, onToken }) {
  let off;
  if (onToken && available()) off = await tauri().event.listen('ai://token', (e) => { if (e.payload.id === id) onToken(e.payload.text); });
  try {
    return String(await call('ai_generate', { req: { id, messages, maxTokens, temperature } }) ?? '');
  } finally {
    off?.();
  }
}

/* ───── Sprache ───── */

export function toBase64(data) {
  const b = ArrayBuffer.isView(data) ? new Uint8Array(data.buffer, data.byteOffset, data.byteLength) : new Uint8Array(data);
  let s = '';
  for (let i = 0; i < b.length; i += 0x8000) s += String.fromCharCode(...b.subarray(i, i + 0x8000));
  return btoa(s);
}

export function fromBase64(text) {
  const s = atob(text), b = new Uint8Array(s.length);
  for (let i = 0; i < s.length; i++) b[i] = s.charCodeAt(i);
  return b.buffer;
}

export const speechModels = () => call('speech_models');
export const voices = () => call('tts_voices');

/** PCM s16le mono 16 kHz (Int16Array oder ArrayBuffer) → erkannter Text. */
export async function transcribe(pcm, lang = 'de') {
  const r = await call('stt_transcribe', { req: { pcm: toBase64(pcm), lang } });
  return String(r?.text ?? '');
}

/** → { sampleRate, pcm: ArrayBuffer (s16le mono) } */
export async function synthesize({ text, voice, speed = 1 }) {
  const r = await call('tts_speak', { req: { text, voice, speed } });
  return { sampleRate: r.sampleRate, pcm: fromBase64(r.pcm) };
}
