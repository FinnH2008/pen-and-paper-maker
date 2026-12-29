// Sprechende NPCs: Mikrofon für die Spracherkennung aufnehmen und erzeugte Stimmen abspielen.
import { MIC, micError } from './voice.js';
import { createVoiceChain, prepareVoiceFx } from './voicefx.js';
import { audio } from './audio.js';

const RATE = 16000;     // Hz, so erwartet es die Spracherkennung
const MAX_SECONDS = 30;
const TAIL = 4000;      // ms, so lange dürfen Hall und Echo ausklingen

// ---------- Aufnahme ----------

async function toPcm(chunks) {
  const blob = new Blob(chunks, { type: chunks[0]?.type });
  if (!blob.size) return new Int16Array(0);
  let buffer;
  try {
    // decodeAudioData rechnet gleich auf die Abtastrate des Kontexts um
    buffer = await new OfflineAudioContext(1, 1, RATE).decodeAudioData(await blob.arrayBuffer());
  } catch {
    if (blob.size < 2000) return new Int16Array(0); // nur kurz angetippt
    throw new Error('Die Aufnahme konnte nicht gelesen werden.');
  }
  const channels = Array.from({ length: buffer.numberOfChannels }, (_, c) => buffer.getChannelData(c));
  const pcm = new Int16Array(Math.min(buffer.length, RATE * MAX_SECONDS));
  for (let i = 0; i < pcm.length; i++) {
    const v = channels.reduce((sum, d) => sum + d[i], 0) / channels.length;
    pcm[i] = Math.round(Math.max(-1, Math.min(1, v)) * 32767);
  }
  return pcm;
}

// Öffnet eine eigene Mikrofon-Spur, unabhängig vom Sprach-Chat (auch wenn man dort stumm ist).
// Löst mit { stop(): Promise<Int16Array>, cancel() } auf; nach 30 s endet die Aufnahme von selbst.
export async function startRecording() {
  if (!navigator.mediaDevices?.getUserMedia || !window.MediaRecorder)
    throw new Error('Aufnehmen geht hier nicht: Es braucht einen aktuellen Browser und eine sichere Verbindung (https oder localhost).');
  let stream;
  try {
    stream = await navigator.mediaDevices.getUserMedia(MIC);
  } catch (e) {
    throw new Error(micError(e));
  }
  const release = () => stream.getTracks().forEach((t) => t.stop());
  const chunks = [];
  let recorder, finished;
  try {
    recorder = new MediaRecorder(stream);
    recorder.ondataavailable = (e) => { if (e.data.size) chunks.push(e.data); };
    finished = new Promise((resolve) => { recorder.onstop = resolve; });
    recorder.start();
  } catch {
    release();
    throw new Error('Die Aufnahme konnte nicht gestartet werden.');
  }
  const halt = () => {
    clearTimeout(timer);
    if (recorder.state !== 'inactive') recorder.stop();
    release();
  };
  const timer = setTimeout(halt, MAX_SECONDS * 1000);
  let cancelled = false, result;
  return {
    stop() {
      halt();
      result ||= finished.then(() => (cancelled ? new Int16Array(0) : toPcm(chunks)));
      return result;
    },
    cancel() {
      cancelled = true;
      halt();
    },
  };
}

// ---------- Wiedergabe ----------

const running = new Set();
let queue = Promise.resolve();
let epoch = 0; // zählt bei stopSpeech(), verwirft Wartende

async function play(data, sampleRate, fx, mine) {
  const pcm = data instanceof Int16Array ? data : new Int16Array(data, 0, data.byteLength >> 1);
  const out = audio.output();
  if (!out || !pcm.length || !(sampleRate >= 8000 && sampleRate <= 96000)) return;
  const { ctx, node } = out;
  if (ctx.state !== 'running') {
    await Promise.race([ctx.resume().catch(() => {}), new Promise((r) => setTimeout(r, 3000))]);
    if (ctx.state !== 'running') return; // noch keine Eingabe: verfallen lassen statt später nachholen
  }
  if (fx) await prepareVoiceFx(ctx).catch(() => {});
  if (mine !== epoch) return;

  const buffer = ctx.createBuffer(1, pcm.length, sampleRate), samples = buffer.getChannelData(0);
  for (let i = 0; i < pcm.length; i++) samples[i] = pcm[i] / 32768;
  const source = ctx.createBufferSource();
  source.buffer = buffer;
  const chain = createVoiceChain(ctx, source, fx);
  chain.output.connect(node);

  await new Promise((resolve) => {
    let tail, guard;
    const stop = () => {
      clearTimeout(tail);
      clearTimeout(guard);
      running.delete(stop);
      source.onended = null;
      try { source.stop(); } catch { /* schon zu Ende */ }
      chain.stop();
      resolve();
    };
    source.onended = () => {
      clearTimeout(guard);
      tail = setTimeout(stop, TAIL);
      resolve(); // der Nächste darf sprechen, während der Hall ausklingt
    };
    guard = setTimeout(stop, buffer.duration * 1000 + 3000);
    running.add(stop);
    source.start();
  });
}

// int16: Int16Array oder ArrayBuffer mit s16le mono. Mehrere Aufrufe werden nacheinander abgespielt.
export function playSpeech(int16, sampleRate, fx = '') {
  const mine = epoch;
  const done = queue.then(() => (mine === epoch ? play(int16, sampleRate, fx, mine) : undefined));
  queue = done.catch(() => {});
  return done;
}

export function stopSpeech() {
  epoch++;
  queue = Promise.resolve();
  for (const stop of [...running]) stop();
}
