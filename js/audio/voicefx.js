// Stimmfilter für den Sprach-Chat (nur Web Audio). Sie wirken beim Empfänger.
// createVoiceChain(ctx, quelle, effektId) → { output, stop() }; '' oder unbekannt = unverändert.

export const VOICE_FX = [
  { id: 'hex', name: 'Verhext', icon: 'gi:witch-face', desc: 'Die Stimme eiert, schrillt und brummt zugleich – ein Fluch liegt auf ihr.' },
  { id: 'demon', name: 'Dämon', icon: 'gi:daemon-skull', desc: 'Tief, doppelt und grollend aus der Unterwelt.' },
  { id: 'fairy', name: 'Fee', icon: 'gi:fairy', desc: 'Winzig und hell, mit funkelndem Feenstaub.' },
  { id: 'ghost', name: 'Geist', icon: 'gi:ghost', desc: 'Hauchig und schwebend, mit langem Nachhall aus dem Jenseits.' },
  { id: 'robot', name: 'Roboter', icon: 'gi:robot-golem', desc: 'Blechern und mechanisch.' },
  { id: 'giant', name: 'Riese', icon: 'gi:giant', desc: 'Groß, tief und dröhnend.' },
  { id: 'water', name: 'Unter Wasser', icon: 'gi:water-splash', desc: 'Dumpf, wabernd und voller Blasen.' },
  { id: 'radio', name: 'Funkgerät', icon: 'gi:radio-tower', desc: 'Schmal und verzerrt, mit Rauschen und Knacken.' },
  { id: 'cave', name: 'Höhle', icon: 'gi:cave-entrance', desc: 'Weiter Hall mit Echo.' },
  { id: 'silence', name: 'Stille', icon: 'gi:silenced', desc: 'Magisch verstummt: Niemand hört etwas.' },
];

const loading = new WeakMap(); // ctx → Promise
const loaded = new WeakSet();

// Lädt das Tonhöhen-Worklet vorab, damit die ersten Effekte sofort wirken.
export function prepareVoiceFx(ctx) {
  let p = loading.get(ctx);
  if (!p) {
    p = ctx.audioWorklet
      ? ctx.audioWorklet.addModule(new URL('./pitch-worklet.js', import.meta.url).href).then(() => { loaded.add(ctx); })
      : Promise.reject(new Error('AudioWorklet fehlt'));
    loading.set(ctx, p);
    p.catch(() => loading.delete(ctx));
  }
  return p;
}

// ---------- Puffer (je AudioContext einmal erzeugt) ----------

const caches = new WeakMap();
function cached(ctx, key, make) {
  let c = caches.get(ctx);
  if (!c) caches.set(ctx, (c = new Map()));
  if (!c.has(key)) c.set(key, make());
  return c.get(key);
}

function buffer(ctx, seconds, fill) {
  const b = ctx.createBuffer(1, Math.ceil(ctx.sampleRate * seconds), ctx.sampleRate);
  fill(b.getChannelData(0), ctx.sampleRate);
  return b;
}

const noiseBuf = (ctx) => cached(ctx, 'noise', () => buffer(ctx, 2, (d) => { for (let i = 0; i < d.length; i++) d[i] = Math.random() * 2 - 1; }));

// Kurze Töne an zufälligen Stellen (Blasen, Feenstaub).
function blips(ctx, key, seconds, count, make) {
  return cached(ctx, key, () => buffer(ctx, seconds, (d, sr) => {
    for (let n = 0; n < count; n++) {
      const { f0, f1, dur, amp } = make();
      const len = Math.floor(dur * sr), at = Math.floor(Math.random() * (d.length - len));
      let phase = 0;
      for (let i = 0; i < len; i++) {
        const x = i / len;
        phase += (2 * Math.PI * (f0 + (f1 - f0) * x)) / sr;
        d[at + i] += Math.sin(phase) * amp * Math.min(1, x * 12) * (1 - x) ** 2;
      }
    }
  }));
}

// Hallantwort: abklingendes Rauschen; swell > 0 lässt den Hall erst anschwellen (geisterhaft).
function impulse(ctx, seconds, decay, { swell = 0, damp = 0, early = false } = {}) {
  return cached(ctx, `ir:${seconds}:${decay}:${swell}:${damp}:${early}`, () => buffer(ctx, seconds, (d, sr) => {
    let last = 0;
    for (let i = 0; i < d.length; i++) {
      const t = i / sr;
      last = last * damp + (Math.random() * 2 - 1) * (1 - damp);
      d[i] = last * (1 - i / d.length) ** decay * (swell ? Math.min(1, t / swell) ** 2 : 1);
    }
    if (early) for (const [t, a] of [[0.019, 0.9], [0.037, -0.7], [0.061, 0.6], [0.097, -0.5]]) d[Math.floor(t * sr)] += a * 3;
  }));
}

// ---------- Baukasten ----------

function makeRig(ctx) {
  const nodes = [], sources = [];
  const rig = { ctx, nodes, sources, stopped: false };
  const add = (n) => { nodes.push(n); return n; };
  const set = (param, v) => { param.value = v; };

  rig.gain = (v = 1) => { const g = add(ctx.createGain()); set(g.gain, v); return g; };
  rig.filter = (type, freq, q = 0.707, db = 0) => {
    const f = add(ctx.createBiquadFilter());
    f.type = type; set(f.frequency, freq); set(f.Q, q); set(f.gain, db);
    return f;
  };
  rig.delay = (time, max = 1) => { const d = add(ctx.createDelay(max)); set(d.delayTime, time); return d; };
  rig.osc = (freq, type = 'sine') => {
    const o = add(ctx.createOscillator());
    o.type = type; set(o.frequency, freq); o.start(); sources.push(o);
    return o;
  };
  rig.lfo = (freq, depth, param, type = 'sine') => chain(rig.osc(freq, type), rig.gain(depth)).connect(param);
  rig.loop = (buf) => {
    const s = add(ctx.createBufferSource());
    s.buffer = buf; s.loop = true; s.start(0, Math.random() * buf.duration); sources.push(s);
    return s;
  };
  rig.shaper = (fn) => {
    const w = add(ctx.createWaveShaper()), curve = new Float32Array(2049);
    for (let i = 0; i < curve.length; i++) curve[i] = fn(i / 1024 - 1);
    w.curve = curve; w.oversample = '2x';
    return w;
  };
  rig.drive = (k) => rig.shaper((x) => Math.tanh(k * x) / Math.tanh(k));
  rig.reverb = (buf) => { const c = add(ctx.createConvolver()); c.buffer = buf; return c; };

  // Echo mit Rückkopplung; liefert { input, output } (nur das Echo, ohne Original).
  rig.echo = (time, feedback, damp = 4000) => {
    const d = rig.delay(time), f = rig.filter('lowpass', damp), fb = rig.gain(feedback);
    chain(d, f, fb, d);
    return { input: d, output: f };
  };

  // Hüllkurve der Stimme steuert die Lautstärke eines Zusatzgeräuschs (nur hörbar, während jemand spricht).
  rig.gated = (voice, sound, amount, out) => {
    const g = rig.gain(0), env = rig.shaper(Math.abs);
    env.oversample = 'none';
    chain(voice, env, rig.filter('lowpass', 12), rig.gain(amount)).connect(g.gain);
    chain(sound, g, out);
  };

  // Tonhöhe um den Faktor ratio verschieben; lfos: [[Hz, Tiefe]] wackeln am Faktor.
  rig.pitch = (ratio, lfos = []) => {
    const input = rig.gain(), output = rig.gain();
    const build = () => {
      if (rig.stopped) return;
      const node = add(new AudioWorkletNode(ctx, 'pnp-pitch', { outputChannelCount: [1], channelCount: 1, channelCountMode: 'explicit' }));
      const p = node.parameters.get('ratio');
      p.value = ratio;
      for (const [hz, depth] of lfos) rig.lfo(hz, depth, p);
      chain(input, node, output);
    };
    if (loaded.has(ctx)) build();
    // Ohne Worklet bleibt die Tonhöhe, der Rest des Effekts wirkt trotzdem.
    else prepareVoiceFx(ctx).then(build, () => { if (!rig.stopped) input.connect(output); });
    return { input, output };
  };
  return rig;
}

function chain(...list) {
  for (let i = 0; i < list.length - 1; i++) (list[i].output || list[i]).connect(list[i + 1].input || list[i + 1]);
  const last = list[list.length - 1];
  return last.output || last;
}

// ---------- Effekte: (Baukasten, Eingang, Ausgang) ----------

const EFFECTS = {
  hex(r, input, out) {
    const high = r.pitch(1.3, [[6.5, 0.17], [0.7, 0.16]]), low = r.pitch(0.74, [[4.3, 0.1]]);
    const mix = r.gain();
    input.connect(high.input); input.connect(low.input);
    chain(high.output, r.gain(0.9), mix);
    chain(low.output, r.gain(0.55), mix);
    // Flanger mit starker Rückkopplung
    const d = r.delay(0.0045, 0.05), fb = r.gain(0.72);
    r.lfo(0.9, 0.0032, d.delayTime);
    chain(mix, d, fb, d);
    chain(mix, r.gain(0.6), out);
    chain(d, r.gain(0.45), out);
    chain(mix, r.reverb(impulse(r.ctx, 1.1, 3)), r.gain(0.25), out);
  },

  demon(r, input, out) {
    const main = r.pitch(0.68), sub = r.pitch(0.5);
    const mix = r.gain(), growl = r.gain(0.75);
    input.connect(main.input); input.connect(sub.input);
    chain(main.output, r.gain(1), mix);
    chain(sub.output, r.gain(0.7), mix);
    r.lfo(31, 0.3, growl.gain); // Grollen
    const body = chain(mix, growl, r.drive(3.2), r.filter('lowshelf', 220, 0.7, 6), r.filter('lowpass', 3600), r.gain(0.36));
    body.connect(out);
    chain(body, r.reverb(impulse(r.ctx, 2.4, 2.5, { damp: 0.8 })), r.gain(0.55), out);
  },

  fairy(r, input, out) {
    const up = r.pitch(1.6, [[6.5, 0.035]]);
    input.connect(up.input);
    const body = chain(up.output, r.filter('highpass', 380), r.filter('highshelf', 3500, 0.7, 5), r.gain(0.9));
    body.connect(out);
    chain(body, r.echo(0.085, 0.4, 7000), r.gain(0.3), out);
    chain(body, r.reverb(impulse(r.ctx, 1.3, 3)), r.gain(0.28), out);
    const dust = blips(r.ctx, 'dust', 4, 45, () => {
      const f = 3000 + Math.random() * 4000;
      return { f0: f, f1: f * 1.01, dur: 0.12 + Math.random() * 0.2, amp: 0.3 };
    });
    r.gated(input, r.loop(dust), 2.5, out);
  },

  ghost(r, input, out) {
    const a = r.pitch(1.09, [[0.6, 0.04]]), b = r.pitch(0.9, [[0.43, 0.04]]);
    const mix = r.gain(), trem = r.gain(0.75);
    input.connect(a.input); input.connect(b.input);
    chain(a.output, r.gain(0.65), mix);
    chain(b.output, r.gain(0.65), mix);
    r.lfo(4.5, 0.25, trem.gain);
    const body = chain(mix, r.filter('highpass', 380), trem);
    chain(body, r.gain(0.75), out);
    chain(body, r.reverb(impulse(r.ctx, 3.6, 2, { swell: 0.45 })), r.gain(0.85), out);
    chain(body, r.echo(0.36, 0.45, 2500), r.gain(0.3), out);
    r.gated(input, chain(r.loop(noiseBuf(r.ctx)), r.filter('bandpass', 2600, 1.2)), 0.9, out); // Hauch
  },

  robot(r, input, out) {
    const ring = r.gain(0), mix = r.gain();
    r.osc(58).connect(ring.gain);
    chain(input, ring, r.gain(1.1), mix);
    chain(input, r.gain(0.35), mix);
    const comb = r.delay(0.0072, 0.05), fb = r.gain(0.68);
    chain(mix, comb, fb, comb);
    chain(comb, r.filter('highpass', 160), r.filter('peaking', 1800, 1.4, 7),
      r.shaper((x) => Math.round(x * 24) / 24), r.gain(0.5), out);
    chain(mix, r.gain(0.45), out);
  },

  giant(r, input, out) {
    const down = r.pitch(0.73);
    input.connect(down.input);
    const body = chain(down.output, r.filter('lowshelf', 200, 0.7, 9), r.filter('lowpass', 3200), r.gain(0.48));
    body.connect(out);
    chain(body, r.echo(0.14, 0.28, 1500), r.gain(0.45), out);
    chain(body, r.reverb(impulse(r.ctx, 1.8, 3, { damp: 0.7 })), r.gain(0.4), out);
  },

  water(r, input, out) {
    const wobble = r.delay(0.009, 0.05), low = r.filter('lowpass', 850, 7);
    r.lfo(7.5, 0.0022, wobble.delayTime);
    r.lfo(2.9, 0.0016, wobble.delayTime);
    r.lfo(8.7, 420, low.frequency);
    r.lfo(5.3, 260, low.frequency);
    chain(input, wobble, low, r.gain(0.65), out);
    chain(wobble, r.filter('lowpass', 1800), r.gain(0.4), out);
    const bubbles = blips(r.ctx, 'bubbles', 3, 70, () => {
      const f = 250 + Math.random() * 700;
      return { f0: f, f1: f * (1.6 + Math.random()), dur: 0.03 + Math.random() * 0.07, amp: 0.5 };
    });
    r.gated(input, r.loop(bubbles), 3, out);
  },

  radio(r, input, out) {
    chain(input, r.filter('highpass', 500, 0.9), r.filter('highpass', 500, 0.9), r.filter('lowpass', 2700, 0.9),
      r.filter('lowpass', 2700, 0.9), r.filter('peaking', 1500, 1, 8), r.drive(7), r.filter('lowpass', 3400), r.gain(0.22), out);
    const hiss = chain(r.loop(noiseBuf(r.ctx)), r.filter('bandpass', 2400, 0.6));
    chain(hiss, r.gain(0.008), out);
    r.gated(input, hiss, 0.55, out);
    const crackle = cached(r.ctx, 'crackle', () => buffer(r.ctx, 3, (d) => {
      for (let n = 0; n < 60; n++) {
        const at = Math.floor(Math.random() * (d.length - 200)), a = Math.random();
        for (let i = 0; i < 120; i++) d[at + i] = (Math.random() * 2 - 1) * a * (1 - i / 120);
      }
    }));
    r.gated(input, r.loop(crackle), 2.5, out);
  },

  cave(r, input, out) {
    chain(input, r.gain(0.75), out);
    const echo = r.echo(0.27, 0.45, 2200);
    chain(input, echo);
    chain(echo.output, r.gain(0.45), out);
    const verb = r.reverb(impulse(r.ctx, 3.2, 2.8, { damp: 0.45, early: true }));
    chain(input, verb, r.gain(0.6), out);
    echo.output.connect(verb);
  },
};

export function createVoiceChain(ctx, sourceNode, effectId) {
  const rig = makeRig(ctx);
  const input = rig.gain(), output = rig.gain();
  if (effectId === 'silence') output.gain.value = 0; // nichts verbunden
  else if (Object.hasOwn(EFFECTS, effectId)) {
    const bus = rig.gain(), limit = ctx.createDynamicsCompressor();
    rig.nodes.push(limit);
    limit.threshold.value = -8; limit.knee.value = 6; limit.ratio.value = 12;
    limit.attack.value = 0.003; limit.release.value = 0.2;
    EFFECTS[effectId](rig, input, bus);
    chain(bus, limit, output);
  } else input.connect(output);
  sourceNode.connect(input);

  return {
    output,
    stop() {
      if (rig.stopped) return;
      rig.stopped = true;
      try { sourceNode.disconnect(input); } catch { /* war schon getrennt */ }
      for (const s of rig.sources) try { s.stop(); } catch { /* egal */ }
      for (const n of rig.nodes) { n.port?.postMessage('stop'); n.disconnect(); }
    },
  };
}
