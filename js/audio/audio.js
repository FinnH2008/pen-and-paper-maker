// Atmosphären und Geräusche, live mit Web Audio erzeugt (keine Dateien), dazu Musik aus hochgeladenen Dateien.

export const AMBIENCES = [
  { id: 'rain', name: 'Regen', icon: 'gi:raining' },
  { id: 'storm', name: 'Sturm', icon: 'gi:lightning-storm' },
  { id: 'wind', name: 'Wind', icon: 'gi:whirlwind' },
  { id: 'forest', name: 'Wald', icon: 'gi:forest' },
  { id: 'night', name: 'Nacht', icon: 'gi:night-sky' },
  { id: 'fire', name: 'Feuer', icon: 'gi:campfire' },
  { id: 'tavern', name: 'Taverne', icon: 'gi:beer-stein' },
  { id: 'cave', name: 'Höhle', icon: 'gi:stalactites' },
  { id: 'sea', name: 'Meer', icon: 'gi:big-wave' },
  { id: 'city', name: 'Stadt', icon: 'gi:village' },
  { id: 'battle', name: 'Kampf', icon: 'gi:crossed-swords' },
  { id: 'horror', name: 'Grusel', icon: 'gi:haunting' },
  { id: 'spaceship', name: 'Raumschiff', icon: 'gi:spaceship' },
];

export const SFX = [
  { id: 'dice', name: 'Würfel', icon: 'gi:dice-twenty-faces-twenty' },
  { id: 'door', name: 'Tür', icon: 'gi:wooden-door' },
  { id: 'knock', name: 'Klopfen', icon: 'gi:door-ring-handle' },
  { id: 'lock', name: 'Schloss', icon: 'gi:padlock-open' },
  { id: 'chest', name: 'Truhe', icon: 'gi:open-treasure-chest' },
  { id: 'coins', name: 'Münzen', icon: 'gi:two-coins' },
  { id: 'page', name: 'Umblättern', icon: 'gi:open-book' },
  { id: 'footsteps', name: 'Schritte', icon: 'gi:footsteps' },
  { id: 'sword', name: 'Schwerter', icon: 'gi:crossed-swords' },
  { id: 'hit', name: 'Treffer', icon: 'gi:punch-blast' },
  { id: 'arrow', name: 'Pfeil', icon: 'gi:arrow-flights' },
  { id: 'glass', name: 'Glasbruch', icon: 'gi:shattered-glass' },
  { id: 'splash', name: 'Platschen', icon: 'gi:splash' },
  { id: 'explosion', name: 'Explosion', icon: 'gi:bright-explosion' },
  { id: 'thunder', name: 'Donner', icon: 'gi:lightning-storm' },
  { id: 'magic', name: 'Zauber', icon: 'gi:magic-swirl' },
  { id: 'fireball', name: 'Feuerball', icon: 'gi:fire-ray' },
  { id: 'heal', name: 'Heilung', icon: 'gi:healing' },
  { id: 'teleport', name: 'Teleport', icon: 'gi:teleport' },
  { id: 'laser', name: 'Laser', icon: 'gi:laser-blast' },
  { id: 'alarm', name: 'Alarm', icon: 'gi:siren' },
  { id: 'bell', name: 'Glocke', icon: 'gi:ringing-bell' },
  { id: 'horn', name: 'Kriegshorn', icon: 'gi:hunting-horn' },
  { id: 'drums', name: 'Trommelwirbel', icon: 'gi:drum' },
  { id: 'roar', name: 'Monstergebrüll', icon: 'gi:dragon-head' },
  { id: 'wolf', name: 'Wolfsheulen', icon: 'gi:wolf-howl' },
  { id: 'owl', name: 'Eule', icon: 'gi:owl' },
  { id: 'scream', name: 'Schrei', icon: 'gi:screaming' },
  { id: 'heartbeat', name: 'Herzschlag', icon: 'gi:bleeding-heart' },
  { id: 'success', name: 'Erfolg', icon: 'gi:check-mark' },
  { id: 'fail', name: 'Fehlschlag', icon: 'gi:broken-shield' },
  { id: 'levelup', name: 'Stufenaufstieg', icon: 'gi:laurel-crown' },
];

// Pegelabgleich je Atmosphäre und Effekt
const AMB_TRIM = { rain: 0.65, storm: 0.6, wind: 0.7, forest: 1.7, night: 0.8, fire: 0.55, tavern: 1.1, cave: 0.55, sea: 0.8, city: 1.1, battle: 0.55, horror: 0.45, spaceship: 0.4 };
const SFX_TRIM = { dice: 3, door: 2, lock: 2.5, coins: 1.6, page: 2, footsteps: 2, magic: 2, laser: 1.8, owl: 0.6, explosion: 0.85, fireball: 0.85, bell: 0.85 };

let ctx = null, master = null, meter = null, noises = null;
const bus = {};
const volumes = { master: 0.8, amb: 0.8, sfx: 0.9, music: 0.7 };
const playing = new Map(); // id → laufende Atmosphäre
const shots = new Set();   // Abbruch-Funktionen laufender Geräusche und Tondateien
let wanted = null, resolveUrl = null, music = null, scheduler = null, urlTimer = null;

const rnd = (a, b) => a + Math.random() * (b - a);
const oneOf = (list) => list[Math.floor(Math.random() * list.length)];
const clamp01 = (v) => Math.min(1, Math.max(0, Number(v) || 0));

// ---------- Kontext und Mischpult ----------

function ensure() {
  if (ctx) return ctx;
  const AC = globalThis.AudioContext || globalThis.webkitAudioContext;
  if (!AC) return null;
  ctx = new AC();
  master = ctx.createGain();
  master.gain.value = volumes.master;
  const limit = ctx.createDynamicsCompressor();
  limit.threshold.value = -8; limit.knee.value = 6; limit.ratio.value = 14; limit.attack.value = 0.003;
  master.connect(limit).connect(ctx.destination);
  meter = ctx.createAnalyser();
  meter.fftSize = 2048;
  limit.connect(meter);
  for (const kind of ['amb', 'sfx', 'music']) {
    bus[kind] = ctx.createGain();
    bus[kind].gain.value = volumes[kind];
    bus[kind].connect(master);
  }
  noises = { white: makeNoise('white'), pink: makeNoise('pink'), brown: makeNoise('brown') };
  // Browser erlauben Ton erst nach einer Eingabe
  const wake = () => audio.unlock();
  globalThis.addEventListener?.('pointerdown', wake, true);
  globalThis.addEventListener?.('keydown', wake, true);
  return ctx;
}

function makeNoise(kind) {
  const len = ctx.sampleRate * 5, fade = ctx.sampleRate / 5;
  const raw = new Float32Array(len + fade);
  let b0 = 0, b1 = 0, b2 = 0;
  for (let i = 0; i < raw.length; i++) {
    const w = Math.random() * 2 - 1;
    if (kind === 'white') raw[i] = w * 0.6;
    else if (kind === 'brown') { b0 = (b0 + 0.02 * w) / 1.02; raw[i] = b0 * 3.2; }
    else {
      b0 = 0.99765 * b0 + w * 0.099; b1 = 0.963 * b1 + w * 0.2965; b2 = 0.57 * b2 + w * 1.0527;
      raw[i] = (b0 + b1 + b2 + w * 0.1848) * 0.16;
    }
  }
  const buf = ctx.createBuffer(1, len, ctx.sampleRate), d = buf.getChannelData(0);
  d.set(raw.subarray(0, len));
  // Ende in den Anfang blenden, damit die Schleife nicht knackt
  for (let i = 0; i < fade; i++) d[i] = raw[i] * (i / fade) + raw[len + i] * (1 - i / fade);
  return buf;
}

const reverbs = new Map();
function reverb(dest, seconds, wet) {
  let ir = reverbs.get(seconds);
  if (!ir) {
    ir = ctx.createBuffer(2, Math.ceil(ctx.sampleRate * seconds), ctx.sampleRate);
    for (let c = 0; c < 2; c++) {
      const d = ir.getChannelData(c);
      for (let i = 0; i < d.length; i++) d[i] = (Math.random() * 2 - 1) * (1 - i / d.length) ** 3;
    }
    reverbs.set(seconds, ir);
  }
  const input = ctx.createGain(), conv = ctx.createConvolver(), level = ctx.createGain();
  conv.buffer = ir;
  level.gain.value = wet;
  input.connect(dest);
  input.connect(conv).connect(level).connect(dest);
  return input;
}

// ---------- Einzelklänge ----------

// Verbindet Quelle → (Filter) → Hüllkurve → (Panorama) → Ziel und räumt danach auf.
function shape(src, dest, t, { g = 0.3, a = 0.005, hold = 0, dur = 0.3, pan, type, f, to, q = 1 }) {
  const env = ctx.createGain(), used = [src, env];
  env.gain.setValueAtTime(0, t);
  env.gain.linearRampToValueAtTime(g, t + a);
  if (hold) env.gain.setValueAtTime(g, t + a + hold);
  env.gain.exponentialRampToValueAtTime(0.0001, t + Math.max(dur, a + hold + 0.01));
  let head = src;
  if (type) {
    const flt = ctx.createBiquadFilter();
    flt.type = type;
    flt.Q.value = q;
    flt.frequency.setValueAtTime(f, t);
    if (to) flt.frequency.exponentialRampToValueAtTime(to, t + dur);
    head = head.connect(flt);
    used.push(flt);
  }
  head.connect(env);
  let tail = env;
  if (pan !== undefined && ctx.createStereoPanner) {
    const p = ctx.createStereoPanner();
    p.pan.value = pan;
    tail = env.connect(p);
    used.push(p);
  }
  tail.connect(dest);
  src.onended = () => used.forEach((n) => n.disconnect());
  src.stop(t + Math.max(dur, a + hold) + 0.05);
}

// Ton: f → to (Hz), vib = [Hz, Tiefe]
function tone(dest, t, { wave = 'sine', f, to, vib, ...o }) {
  const src = ctx.createOscillator();
  src.type = wave;
  src.frequency.setValueAtTime(f, t);
  if (to) src.frequency.exponentialRampToValueAtTime(to, t + (o.dur || 0.3));
  if (vib) {
    const lfo = ctx.createOscillator(), depth = ctx.createGain();
    lfo.frequency.value = vib[0];
    depth.gain.value = vib[1];
    lfo.connect(depth).connect(src.frequency);
    lfo.start(t);
    lfo.stop(t + (o.dur || 0.3) + 0.05);
  }
  src.start(t);
  shape(src, dest, t, { ...o, type: o.filter, f: o.cutoff });
}

// Rauschstoß: kind = white|pink|brown, gefiltert (type, f → to, q)
function burst(dest, t, { kind = 'white', ...o }) {
  const src = ctx.createBufferSource();
  src.buffer = noises[kind];
  src.loop = true;
  src.start(t, Math.random() * 4);
  shape(src, dest, t, o);
}

// Stimmähnlicher Laut: Sägezahn durch Formantfilter
function voice(dest, t, { f, to, mid, dur, g = 0.3, a = 0.04, formants, vib, pan }) {
  const src = ctx.createOscillator(), env = ctx.createGain(), used = [src, env];
  src.type = 'sawtooth';
  src.frequency.setValueAtTime(f, t);
  if (mid) src.frequency.linearRampToValueAtTime(mid, t + dur * 0.35);
  src.frequency.linearRampToValueAtTime(to || f, t + dur);
  if (vib) {
    const lfo = ctx.createOscillator(), depth = ctx.createGain();
    lfo.frequency.value = vib[0];
    depth.gain.value = vib[1];
    lfo.connect(depth).connect(src.frequency);
    lfo.start(t);
    lfo.stop(t + dur + 0.05);
  }
  for (const [ff, q, amp] of formants) {
    const flt = ctx.createBiquadFilter(), lvl = ctx.createGain();
    flt.type = 'bandpass';
    flt.frequency.value = ff;
    flt.Q.value = q;
    lvl.gain.value = amp;
    src.connect(flt).connect(lvl).connect(env);
    used.push(flt, lvl);
  }
  env.gain.setValueAtTime(0, t);
  env.gain.linearRampToValueAtTime(g, t + a);
  env.gain.setValueAtTime(g, t + Math.max(a, dur * 0.6));
  env.gain.exponentialRampToValueAtTime(0.0001, t + dur);
  let tail = env;
  if (pan !== undefined && ctx.createStereoPanner) {
    const p = ctx.createStereoPanner();
    p.pan.value = pan;
    tail = env.connect(p);
    used.push(p);
  }
  tail.connect(dest);
  src.onended = () => used.forEach((n) => n.disconnect());
  src.start(t);
  src.stop(t + dur + 0.05);
}

// Metallisches Klingen aus unharmonischen Teiltönen
function ring(dest, t, f, { g = 0.2, dur = 1, partials = [1, 2.76, 5.4, 8.9], pan } = {}) {
  partials.forEach((m, i) => tone(dest, t, { f: f * m, g: g / (i + 1), a: 0.002, dur: dur / (1 + i * 0.6), pan }));
}

const thunder = (dest, t, g = 1) => {
  burst(dest, t, { type: 'highpass', f: 1500, g: 0.35 * g, dur: 0.25 });
  burst(dest, t + 0.03, { kind: 'brown', type: 'lowpass', f: 900, to: 90, g: 1.1 * g, a: 0.05, dur: rnd(2.5, 4) });
  for (let i = 0, at = t + 0.2; i < 4; i++, at += rnd(0.15, 0.5))
    burst(dest, at, { kind: 'brown', type: 'lowpass', f: rnd(150, 450), g: rnd(0.4, 0.9) * g, a: 0.04, dur: rnd(0.5, 1.2), pan: rnd(-0.6, 0.6) });
};

const drum = (dest, t, g = 0.8, f = 90) => {
  tone(dest, t, { f: f * 1.8, to: f * 0.6, g, a: 0.002, dur: 0.35 });
  burst(dest, t, { type: 'lowpass', f: 1200, g: g * 0.35, dur: 0.07 });
};

const clash = (dest, t, g = 0.25, pan = rnd(-0.7, 0.7)) => {
  burst(dest, t, { type: 'highpass', f: 3000, g: g * 1.4, dur: 0.09, pan });
  ring(dest, t, rnd(900, 1500), { g, dur: rnd(0.35, 0.8), partials: [1, 1.48, 2.63, 3.9], pan });
};

const owl = (dest, t, g = 0.3) => {
  for (const [dt, dur] of [[0, 0.35], [0.55, 0.14], [0.75, 0.6]])
    tone(dest, t + dt, { f: 390, to: 350, g, a: 0.05, hold: dur * 0.4, dur, vib: [7, 6] });
};

const howl = (dest, t, g = 0.3, pan) => {
  voice(dest, t, { f: 280, mid: rnd(560, 640), to: 330, dur: rnd(2.2, 3), g, a: 0.3, vib: [5, 9], pan, formants: [[600, 3, 1], [1100, 6, 0.4]] });
};

const bird = (dest, t) => {
  const f = rnd(2200, 4600), pan = rnd(-0.8, 0.8), g = rnd(0.03, 0.1), kind = Math.floor(rnd(0, 3));
  if (kind === 0) for (let i = 0; i < rnd(2, 6); i++) tone(dest, t + i * 0.13, { f, to: f * 1.35, g, dur: 0.09, pan });
  else if (kind === 1) tone(dest, t, { f, to: f * 0.85, g, dur: rnd(0.4, 0.8), a: 0.03, vib: [rnd(18, 34), f * 0.08], pan });
  else [1, 0.8, 1.15].forEach((m, i) => tone(dest, t + i * 0.18, { f: f * m, to: f * m * 0.9, g, dur: 0.15, a: 0.02, pan }));
};

const syllable = (dest, t, g = 0.12) => {
  const f = rnd(95, 240), vowel = oneOf([[700, 1150], [450, 1900], [320, 800], [550, 950], [400, 1600]]);
  voice(dest, t, { f, to: f * rnd(0.85, 1.15), dur: rnd(0.12, 0.3), g: rnd(0.4, 1) * g, pan: rnd(-0.8, 0.8), formants: [[vowel[0], 6, 1], [vowel[1], 9, 0.6]] });
};

const heartbeat = (dest, t, g = 0.6) => {
  tone(dest, t, { f: 75, to: 40, g, dur: 0.18 });
  tone(dest, t + 0.26, { f: 65, to: 35, g: g * 0.7, dur: 0.18 });
};

const creak = (dest, t, g = 0.25, dur = rnd(0.5, 1.4)) => {
  const f = rnd(70, 160);
  voice(dest, t, { f, mid: f * rnd(1.3, 2.2), to: f * rnd(0.8, 1.5), dur, g, a: 0.08, vib: [rnd(25, 45), f * 0.25], formants: [[rnd(600, 900), 14, 1], [rnd(1500, 2400), 18, 0.6]] });
};

const bell = (dest, t, f = 440, g = 0.25) => ring(dest, t, f, { g, dur: 3.5, partials: [0.5, 1, 1.19, 1.5, 2, 2.67, 3.01] });

const croak = (dest, t, pan) => {
  for (let i = 0; i < 5; i++) tone(dest, t + i * 0.035, { wave: 'square', f: 420, to: 320, g: 0.035, dur: 0.03, pan, filter: 'lowpass', cutoff: 900 });
};

// ---------- Atmosphären ----------

// Baut Dauerklänge auf; every() plant zufällige Einzelereignisse.
function makeKit(out) {
  const sources = [], events = [];
  const link = (node, dest) => { node.connect(dest); return node; };
  const k = {
    out, sources, events,
    gain(v, dest = out) { const g = ctx.createGain(); g.gain.value = v; return link(g, dest); },
    filter(type, f, q, dest = out) {
      const n = ctx.createBiquadFilter();
      n.type = type; n.frequency.value = f; n.Q.value = q;
      return link(n, dest);
    },
    noise(kind, dest = out) {
      const s = ctx.createBufferSource();
      s.buffer = noises[kind]; s.loop = true;
      s.start(0, Math.random() * 4); sources.push(s);
      return link(s, dest);
    },
    osc(wave, f, dest = out) {
      const o = ctx.createOscillator();
      o.type = wave; o.frequency.value = f; o.start(); sources.push(o);
      return link(o, dest);
    },
    lfo(f, depth, param) { k.osc('sine', f, k.gain(depth, param)); },
    every(min, max, fn) { events.push({ min, max, fn, next: ctx.currentTime + 0.05 + Math.random() * (max - min) }); },
  };
  return k;
}

function rainBed(k, level) {
  k.noise('pink', k.filter('highpass', 900, 0.6, k.filter('lowpass', 7500, 0.6, k.gain(0.75 * level))));
  k.noise('brown', k.filter('lowpass', 500, 0.6, k.gain(0.3 * level)));
  k.every(0.015, 0.09, (t) => burst(k.out, t, { f: rnd(2000, 6500), q: 9, type: 'bandpass', g: rnd(0.05, 0.35) * level, dur: 0.03, pan: rnd(-1, 1) }));
}

const BUILD = {
  rain: (k) => rainBed(k, 1),

  storm(k) {
    rainBed(k, 1.1);
    const g = k.gain(0.8), band = k.filter('bandpass', 380, 1.4, g);
    k.noise('pink', band);
    k.lfo(0.09, 170, band.frequency);
    k.lfo(0.23, 90, band.frequency);
    k.lfo(0.13, 0.4, g.gain);
    k.every(7, 18, (t) => thunder(k.out, t, rnd(0.5, 0.9)));
  },

  wind(k) {
    for (const [f, q, level, speed] of [[450, 4, 1.3, 0.07], [900, 9, 0.6, 0.11], [1500, 14, 0.25, 0.17]]) {
      const g = k.gain(level), band = k.filter('bandpass', f, q, g);
      k.noise('pink', band);
      k.lfo(speed, f * 0.4, band.frequency);
      k.lfo(speed * 2.3, f * 0.12, band.frequency);
      k.lfo(speed * 1.6, level * 0.6, g.gain);
    }
    k.noise('brown', k.filter('lowpass', 180, 0.7, k.gain(0.45)));
  },

  forest(k) {
    const leaves = k.gain(0.12);
    k.noise('pink', k.filter('bandpass', 3200, 0.7, leaves));
    k.lfo(0.11, 0.06, leaves.gain);
    k.noise('brown', k.filter('lowpass', 300, 0.7, k.gain(0.18)));
    k.every(0.4, 2.4, (t) => bird(k.out, t));
    k.every(8, 18, (t) => { const n = Math.floor(rnd(8, 16)); for (let i = 0; i < n; i++) burst(k.out, t + i * 0.055, { type: 'bandpass', f: 1400, q: 6, g: 0.25, dur: 0.035, pan: 0.6 }); });
    k.every(12, 26, (t) => { for (let i = 0; i < 2; i++) { tone(k.out, t + i * 0.9, { f: 740, g: 0.06, a: 0.03, dur: 0.22, pan: -0.6 }); tone(k.out, t + i * 0.9 + 0.3, { f: 590, g: 0.06, a: 0.03, dur: 0.35, pan: -0.6 }); } });
  },

  night(k) {
    k.noise('brown', k.filter('lowpass', 250, 0.7, k.gain(0.3)));
    for (const [f, pan, min, max] of [[4400, -0.6, 0.45, 0.7], [5100, 0.55, 0.8, 1.5], [3900, 0.1, 1.6, 3.5]])
      k.every(min, max, (t) => { for (let i = 0; i < 4; i++) tone(k.out, t + i * 0.032, { f, g: 0.035, a: 0.004, dur: 0.022, pan }); });
    k.every(9, 20, (t) => owl(k.out, t, 0.16));
    k.every(3, 9, (t) => { const pan = rnd(-0.9, 0.9); croak(k.out, t, pan); croak(k.out, t + 0.3, pan); });
    k.every(25, 55, (t) => howl(k.out, t, 0.08, rnd(-0.8, 0.8)));
  },

  fire(k) {
    const roar = k.gain(0.7);
    k.noise('brown', k.filter('lowpass', 420, 0.7, roar));
    k.lfo(6.3, 0.12, roar.gain);
    k.lfo(0.37, 0.2, roar.gain);
    k.noise('pink', k.filter('highpass', 2500, 0.7, k.gain(0.05)));
    k.every(0.02, 0.18, (t) => burst(k.out, t, { type: 'highpass', f: rnd(1200, 5000), g: rnd(0.05, 0.8) ** 2, a: 0.001, dur: rnd(0.006, 0.03), pan: rnd(-0.5, 0.5) }));
    k.every(0.8, 3.5, (t) => burst(k.out, t, { type: 'bandpass', f: rnd(600, 1400), q: 3, g: 0.7, a: 0.001, dur: 0.07 }));
  },

  tavern(k) {
    const room = reverb(k.out, 0.9, 0.35);
    k.noise('brown', k.filter('lowpass', 420, 0.7, k.gain(0.2)));
    for (let i = 0; i < 2; i++) k.every(0.06, 0.24, (t) => syllable(room, t, 0.16));
    k.every(1.5, 5, (t) => { const f = rnd(1800, 2600), pan = rnd(-0.7, 0.7); ring(room, t, f, { g: 0.08, dur: 0.4, pan }); ring(room, t + 0.07, f * 1.12, { g: 0.06, dur: 0.3, pan }); });
    k.every(6, 16, (t) => { const f = rnd(150, 300), pan = rnd(-0.8, 0.8); for (let i = 0; i < 6; i++) voice(room, t + i * 0.17, { f: f * (1 - i * 0.05), to: f * (0.85 - i * 0.05), dur: 0.12, g: 0.18, pan, formants: [[800, 5, 1], [1250, 8, 0.6]] }); });
    k.every(3, 9, (t) => drum(room, t, 0.18, 110));
    // Laute: kurze Melodien
    k.every(3.6, 4.4, (t) => {
      const scale = [220, 246.9, 261.6, 293.7, 329.6, 370, 392, 440, 523.3];
      let n = Math.floor(rnd(2, 6));
      for (let i = 0; i < 10; i++) {
        n = Math.min(scale.length - 1, Math.max(0, n + oneOf([-2, -1, 1, 1, 2])));
        tone(room, t + i * 0.3, { wave: 'triangle', f: scale[n], g: 0.12, a: 0.004, dur: 0.6, pan: 0.35 });
        if (i % 4 === 0) tone(room, t + i * 0.3, { wave: 'triangle', f: scale[n % 3] / 2, g: 0.12, a: 0.004, dur: 1, pan: 0.35 });
      }
    });
  },

  cave(k) {
    const hall = reverb(k.out, 3, 0.9);
    k.noise('brown', k.filter('lowpass', 130, 0.7, k.gain(0.8)));
    const air = k.gain(0.12);
    k.noise('pink', k.filter('bandpass', 550, 1.2, air));
    k.lfo(0.08, 0.08, air.gain);
    k.every(0.4, 2.6, (t) => { const f = rnd(700, 1900); tone(hall, t, { f, to: f * 1.9, g: rnd(0.05, 0.2), a: 0.002, dur: 0.09, pan: rnd(-0.9, 0.9) }); });
    k.every(10, 24, (t) => { for (let i = 0; i < 6; i++) burst(hall, t + i * rnd(0.08, 0.2), { kind: 'brown', type: 'lowpass', f: rnd(300, 900), g: 0.5 / (1 + i * 0.4), dur: 0.2, pan: 0.5 }); });
  },

  sea(k) {
    k.noise('brown', k.filter('lowpass', 500, 0.6, k.gain(0.35)));
    k.every(4.5, 7.5, (t) => {
      const pan = rnd(-0.4, 0.4), peak = t + rnd(1.8, 2.6);
      burst(k.out, t, { kind: 'pink', type: 'lowpass', f: 300, to: 1600, g: 0.8, a: peak - t, dur: peak - t + 1.5, pan });
      burst(k.out, peak - 0.2, { kind: 'pink', type: 'lowpass', f: 5000, to: 500, g: 0.9, a: 0.35, dur: 3.5, pan });
      burst(k.out, peak + 0.6, { type: 'highpass', f: 3500, g: 0.1, a: 0.8, dur: 3, pan });
    });
    k.every(8, 20, (t) => { const pan = rnd(-0.8, 0.8); for (let i = 0; i < 3; i++) voice(k.out, t + i * 0.42, { f: 900, mid: 1350, to: 850, dur: 0.34, g: 0.09, pan, formants: [[1600, 3, 1], [3200, 6, 0.5]] }); });
  },

  city(k) {
    const street = reverb(k.out, 1.2, 0.4);
    k.noise('brown', k.filter('lowpass', 350, 0.7, k.gain(0.35)));
    k.every(0.1, 0.35, (t) => syllable(street, t, 0.1));
    k.every(5, 11, (t) => { const pan = rnd(-0.8, 0.8); for (let i = 0; i < 12; i++) burst(street, t + i * 0.24 + (i % 2) * 0.05, { type: 'bandpass', f: i % 2 ? 900 : 1200, q: 5, g: 0.45, dur: 0.05, pan }); });
    k.every(14, 30, (t) => { for (let i = 0; i < 3; i++) bell(street, t + i * 1.6, 392, 0.08); });
    k.every(7, 18, (t) => { for (let i = 0; i < 2; i++) voice(street, t + i * 0.28, { f: 420, mid: 520, to: 250, dur: 0.16, g: 0.2, a: 0.008, pan: -0.7, formants: [[800, 4, 1], [1700, 6, 0.6]] }); });
    k.every(6, 14, (t) => { for (let i = 0; i < 3; i++) ring(street, t + i * 0.55, 1050, { g: 0.07, dur: 0.35, pan: 0.7 }); });
  },

  battle(k) {
    k.noise('brown', k.filter('lowpass', 300, 0.7, k.gain(0.6)));
    k.every(2, 2, (t) => [0, 0.5, 0.75, 1, 1.5].forEach((dt, i) => drum(k.out, t + dt, i % 3 ? 0.3 : 0.55, 75)));
    k.every(0.25, 1.1, (t) => clash(k.out, t, rnd(0.04, 0.15)));
    k.every(0.5, 2, (t) => {
      const f = rnd(130, 260);
      voice(k.out, t, { f, mid: f * 1.5, to: f * 0.8, dur: rnd(0.35, 0.8), g: rnd(0.08, 0.25), pan: rnd(-0.9, 0.9), formants: [[750, 4, 1], [1200, 6, 0.7], [2500, 9, 0.3]] });
    });
    k.every(2, 6, (t) => burst(k.out, t, { type: 'bandpass', f: 700, to: 3000, q: 4, g: 0.35, a: 0.2, dur: 0.4, pan: rnd(-1, 1) }));
    k.every(0.6, 2.4, (t) => burst(k.out, t, { kind: 'brown', type: 'lowpass', f: 600, g: rnd(0.3, 0.7), dur: 0.18, pan: rnd(-0.7, 0.7) }));
  },

  horror(k) {
    const hall = reverb(k.out, 3, 0.8);
    const drone = k.gain(0.22), low = k.filter('lowpass', 260, 4, drone);
    k.osc('sawtooth', 55, low);
    k.osc('sawtooth', 58.3, low);
    k.lfo(0.06, 120, low.frequency);
    for (const [f, speed] of [[880, 0.07], [932, 0.05], [1397, 0.033]]) {
      const g = k.gain(0.012);
      k.osc('sine', f, g);
      k.lfo(speed, 0.012, g.gain);
    }
    k.every(1.15, 1.15, (t) => heartbeat(k.out, t, 0.3));
    k.every(5, 12, (t) => creak(hall, t, 0.18));
    k.every(5, 13, (t) => { const pan = rnd(-1, 1); for (let i = 0; i < 6; i++) burst(hall, t + i * rnd(0.16, 0.24), { type: 'bandpass', f: rnd(1500, 4000), q: 4, g: rnd(0.08, 0.22), a: 0.05, dur: 0.18, pan }); });
    k.every(12, 26, (t) => voice(hall, t, { f: 220, mid: 300, to: 150, dur: 2.4, g: 0.1, a: 0.6, vib: [4, 8], pan: rnd(-0.8, 0.8), formants: [[500, 6, 1], [900, 8, 0.6]] }));
  },

  spaceship(k) {
    const hum = k.gain(0.3);
    k.osc('sine', 55, hum);
    k.osc('sine', 110.6, k.gain(0.45, hum));
    k.osc('sawtooth', 82.4, k.filter('lowpass', 320, 1, k.gain(0.3, hum)));
    k.lfo(0.4, 0.05, hum.gain);
    k.noise('pink', k.filter('bandpass', 1100, 0.5, k.gain(0.11)));
    k.every(1.5, 5, (t) => {
      const pan = rnd(-0.8, 0.8), n = Math.floor(rnd(1, 6));
      for (let i = 0; i < n; i++) tone(k.out, t + i * 0.09, { f: oneOf([880, 1175, 1319, 1760, 2093]), g: 0.045, dur: 0.07, pan });
    });
    k.every(7, 13, (t) => { for (let i = 0; i < 4; i++) tone(k.out, t + i * 0.42, { f: 1480, g: 0.07 / (1 + i * 1.5), a: 0.002, dur: 0.4, pan: i % 2 ? 0.6 : -0.6 }); });
    k.every(12, 28, (t) => burst(k.out, t, { type: 'bandpass', f: 4500, to: 700, q: 1.5, g: 0.2, a: 0.1, dur: 1.1, pan: rnd(-0.7, 0.7) }));
  },
};

function startAmbience(id) {
  const out = ctx.createGain();
  out.gain.value = 0;
  out.connect(bus.amb);
  const kit = makeKit(out);
  BUILD[id](kit);
  return { out, events: kit.events, sources: kit.sources };
}

function stopAmbience(a) {
  a.events = [];
  a.out.gain.setTargetAtTime(0, ctx.currentTime, 0.3);
  setTimeout(() => {
    for (const s of a.sources) s.stop();
    a.out.disconnect();
  }, 1600);
}

// Plant die Ereignisse gut eine Sekunde im Voraus (auch in Hintergrund-Tabs reicht das).
function schedule() {
  const now = ctx.currentTime;
  for (const a of playing.values())
    for (const ev of a.events) {
      if (ev.next < now) ev.next = now + 0.02 + Math.random() * 0.1;
      while (ev.next < now + 1.2) {
        ev.fn(ev.next);
        ev.next += rnd(ev.min, ev.max);
      }
    }
}

function syncAmbiences() {
  const want = wanted?.amb || {};
  for (const [id, a] of playing)
    if (!(clamp01(want[id]) > 0)) { playing.delete(id); stopAmbience(a); }
  for (const [id, v] of Object.entries(want)) {
    const level = clamp01(v);
    if (!level || !Object.hasOwn(BUILD, id)) continue;
    let a = playing.get(id);
    if (!a) playing.set(id, (a = startAmbience(id)));
    a.out.gain.setTargetAtTime(level * (AMB_TRIM[id] ?? 1), ctx.currentTime, 0.4);
  }
  if (playing.size && !scheduler) { schedule(); scheduler = setInterval(schedule, 200); }
  else if (!playing.size && scheduler) { clearInterval(scheduler); scheduler = null; }
}

// ---------- Geräusche ----------

const PLAY = {
  dice(out, t) {
    let at = t;
    for (let i = 0; i < 8; i++) {
      const pan = rnd(-0.3, 0.3);
      burst(out, at, { type: 'bandpass', f: rnd(1800, 3800), q: 5, g: 0.9 - i * 0.07, a: 0.001, dur: 0.035, pan });
      tone(out, at, { f: rnd(600, 900), g: 0.14, a: 0.001, dur: 0.03, pan });
      at += 0.035 + i * 0.008 + rnd(0, 0.02);
    }
  },
  door(out, t) {
    burst(out, t, { type: 'bandpass', f: 2200, q: 6, g: 0.5, dur: 0.05 });
    creak(out, t + 0.1, 0.8, 1);
    drum(out, t + 1.15, 0.5, 80);
  },
  knock(out, t) {
    for (let i = 0; i < 3; i++) {
      tone(out, t + i * 0.24, { f: 190, to: 110, g: 0.6, a: 0.001, dur: 0.12 });
      burst(out, t + i * 0.24, { type: 'bandpass', f: 800, q: 3, g: 0.7, dur: 0.05 });
    }
  },
  lock(out, t) {
    for (const [dt, f] of [[0, 3200], [0.12, 2400], [0.34, 1500]]) {
      burst(out, t + dt, { type: 'bandpass', f, q: 7, g: 1.2, a: 0.001, dur: 0.04 });
      ring(out, t + dt, f * 0.7, { g: 0.07, dur: 0.15 });
    }
  },
  chest(out, t) {
    creak(out, t, 0.6, 0.8);
    drum(out, t + 0.8, 0.45, 100);
    [1568, 2093, 2637, 3136].forEach((f, i) => tone(out, t + 0.85 + i * 0.09, { f, g: 0.09, dur: 0.7 }));
  },
  coins(out, t) {
    for (let i = 0; i < 9; i++) ring(out, t + i * rnd(0.04, 0.07), rnd(2400, 4200), { g: 0.13, dur: 0.35, partials: [1, 1.51, 2.2], pan: rnd(-0.4, 0.4) });
  },
  page(out, t) {
    burst(out, t, { type: 'bandpass', f: 1800, to: 5500, q: 0.8, g: 0.45, a: 0.09, dur: 0.28 });
    burst(out, t + 0.26, { type: 'highpass', f: 2500, g: 0.3, dur: 0.09 });
  },
  footsteps(out, t) {
    for (let i = 0; i < 6; i++) {
      burst(out, t + i * 0.36, { kind: 'brown', type: 'lowpass', f: 900, g: 1, dur: 0.12, pan: i % 2 ? 0.25 : -0.25 });
      burst(out, t + i * 0.36 + 0.03, { type: 'bandpass', f: 2500, q: 1, g: 0.14, dur: 0.07, pan: i % 2 ? 0.25 : -0.25 });
    }
  },
  sword(out, t) {
    burst(out, t, { type: 'bandpass', f: 800, to: 4000, q: 3, g: 0.3, a: 0.09, dur: 0.13 });
    clash(out, t + 0.11, 0.4, -0.2);
    clash(out, t + 0.45, 0.3, 0.25);
  },
  hit(out, t) {
    tone(out, t, { f: 160, to: 45, g: 0.9, a: 0.001, dur: 0.22 });
    burst(out, t, { type: 'lowpass', f: 2500, to: 300, g: 0.8, dur: 0.14 });
  },
  arrow(out, t) {
    burst(out, t, { type: 'bandpass', f: 900, to: 4500, q: 5, g: 0.9, a: 0.22, dur: 0.3 });
    tone(out, t + 0.3, { f: 190, to: 130, g: 0.7, a: 0.001, dur: 0.25, vib: [42, 25] });
    burst(out, t + 0.3, { type: 'lowpass', f: 1800, g: 0.7, dur: 0.06 });
  },
  glass(out, t) {
    burst(out, t, { type: 'highpass', f: 2500, g: 0.9, dur: 0.22 });
    for (let i = 0; i < 16; i++) ring(out, t + rnd(0, 0.5), rnd(2000, 6000), { g: rnd(0.03, 0.12), dur: rnd(0.1, 0.45), partials: [1, 1.63], pan: rnd(-0.8, 0.8) });
  },
  splash(out, t) {
    burst(out, t, { type: 'lowpass', f: 6000, to: 500, g: 0.9, a: 0.02, dur: 0.7 });
    burst(out, t, { kind: 'brown', type: 'lowpass', f: 500, g: 0.8, dur: 0.3 });
    for (let i = 0; i < 12; i++) { const f = rnd(500, 1600); tone(out, t + rnd(0.2, 0.9), { f, to: f * 2, g: rnd(0.03, 0.12), dur: 0.06, pan: rnd(-0.6, 0.6) }); }
  },
  explosion(out, t) {
    burst(out, t, { type: 'highpass', f: 800, g: 0.8, dur: 0.18 });
    burst(out, t, { kind: 'brown', type: 'lowpass', f: 2500, to: 60, g: 1.6, a: 0.01, dur: 2.4 });
    tone(out, t, { f: 90, to: 28, g: 0.9, dur: 1.2 });
    for (let i = 0; i < 14; i++) burst(out, t + rnd(0.3, 1.6), { type: 'bandpass', f: rnd(400, 2500), q: 3, g: rnd(0.08, 0.3), dur: 0.06, pan: rnd(-1, 1) });
  },
  thunder: (out, t) => thunder(out, t, 1),
  magic(out, t) {
    const room = reverb(out, 1.8, 0.6);
    [523, 659, 784, 1047, 1319, 1568, 2093].forEach((f, i) => tone(room, t + i * 0.07, { wave: 'triangle', f, g: 0.18, dur: 0.6, vib: [9, f * 0.015], pan: i / 4 - 0.75 }));
    burst(room, t, { type: 'bandpass', f: 1000, to: 8000, q: 6, g: 0.3, a: 0.5, dur: 1 });
  },
  fireball(out, t) {
    burst(out, t, { kind: 'pink', type: 'bandpass', f: 250, to: 2500, q: 1.5, g: 1.1, a: 0.45, dur: 0.65 });
    tone(out, t, { wave: 'sawtooth', f: 70, to: 200, g: 0.2, a: 0.3, dur: 0.6, filter: 'lowpass', cutoff: 600 });
    PLAY.explosion(out, t + 0.55);
  },
  heal(out, t) {
    const room = reverb(out, 2, 0.7);
    [392, 494, 587, 784, 988].forEach((f, i) => tone(room, t + i * 0.14, { f, g: 0.14, a: 0.12, dur: 1.4, vib: [5, 3] }));
    [1976, 2349, 2794].forEach((f, i) => tone(room, t + 0.5 + i * 0.12, { f, g: 0.05, dur: 0.8 }));
  },
  teleport(out, t) {
    const room = reverb(out, 1.5, 0.5);
    tone(room, t, { f: 150, to: 2400, g: 0.25, a: 0.1, dur: 0.6, vib: [30, 90] });
    tone(room, t + 0.55, { f: 2400, to: 120, g: 0.25, dur: 0.6, vib: [24, 70] });
    burst(room, t + 0.5, { type: 'highpass', f: 3000, g: 0.4, dur: 0.2 });
  },
  laser(out, t) {
    for (let i = 0; i < 3; i++) {
      tone(out, t + i * 0.18, { wave: 'sawtooth', f: 2400, to: 180, g: 0.2, a: 0.001, dur: 0.16 });
      tone(out, t + i * 0.18, { wave: 'square', f: 1200, to: 90, g: 0.1, a: 0.001, dur: 0.16 });
    }
  },
  alarm(out, t) {
    for (let i = 0; i < 4; i++) tone(out, t + i * 0.5, { wave: 'square', f: 600, to: 950, g: 0.22, hold: 0.35, dur: 0.46, filter: 'lowpass', cutoff: 2500 });
  },
  bell: (out, t) => bell(reverb(out, 2, 0.4), t, 440, 0.35),
  horn(out, t) {
    const room = reverb(out, 2.2, 0.55);
    for (const [dt, f, dur] of [[0, 147, 0.6], [0.65, 220, 1.7]])
      for (const m of [1, 1.006, 2.003]) tone(room, t + dt, { wave: 'sawtooth', f: f * m * 0.96, to: f * m, g: 0.18, a: 0.12, hold: dur * 0.6, dur, filter: 'lowpass', cutoff: 1100 });
  },
  drums(out, t) {
    for (let i = 0; i < 24; i++) drum(out, t + i * 0.055, 0.12 + i * 0.014, 110);
    drum(out, t + 1.4, 1, 70);
    burst(out, t + 1.4, { type: 'highpass', f: 5000, g: 0.3, dur: 1.2 });
  },
  roar(out, t) {
    const room = reverb(out, 1.5, 0.4);
    for (const m of [1, 1.03, 0.5]) voice(room, t, { f: 90 * m, mid: 150 * m, to: 60 * m, dur: 1.8, g: 0.55, a: 0.15, vib: [27, 14 * m], formants: [[420, 3, 1], [900, 4, 0.8], [2200, 5, 0.25]] });
    burst(room, t, { kind: 'pink', type: 'bandpass', f: 500, to: 250, q: 1.2, g: 0.7, a: 0.2, dur: 1.8 });
  },
  wolf(out, t) {
    const room = reverb(out, 2.5, 0.6);
    howl(room, t, 0.45);
    howl(room, t + 1.3, 0.15, 0.7);
  },
  owl: (out, t) => owl(reverb(out, 1.5, 0.4), t, 0.45),
  scream(out, t) {
    const room = reverb(out, 1.8, 0.45);
    voice(room, t, { f: 600, mid: 1050, to: 700, dur: 1.3, g: 0.45, a: 0.05, vib: [8, 35], formants: [[1000, 4, 1], [1700, 6, 0.8], [3000, 8, 0.4]] });
  },
  heartbeat(out, t) {
    for (let i = 0; i < 4; i++) heartbeat(out, t + i * 0.85, 0.9);
  },
  success(out, t) {
    [523, 659, 784].forEach((f, i) => tone(out, t + i * 0.1, { wave: 'triangle', f, g: 0.25, dur: 0.3 }));
    [1047, 784, 659].forEach((f) => tone(out, t + 0.32, { wave: 'triangle', f, g: 0.15, hold: 0.2, dur: 0.8 }));
  },
  fail(out, t) {
    [311, 294, 277].forEach((f, i) => tone(out, t + i * 0.28, { wave: 'sawtooth', f, g: 0.2, hold: 0.12, dur: 0.26, filter: 'lowpass', cutoff: 1200 }));
    tone(out, t + 0.84, { wave: 'sawtooth', f: 262, to: 225, g: 0.22, hold: 0.5, dur: 1, vib: [6, 7], filter: 'lowpass', cutoff: 1000 });
  },
  levelup(out, t) {
    const room = reverb(out, 1.6, 0.4);
    [392, 523, 659, 784, 1047].forEach((f, i) => tone(room, t + i * 0.11, { wave: 'square', f, g: 0.11, hold: 0.05, dur: 0.22, filter: 'lowpass', cutoff: 3000 }));
    [523, 659, 784, 1047].forEach((f) => tone(room, t + 0.6, { wave: 'triangle', f, g: 0.15, a: 0.02, hold: 0.45, dur: 1.4, vib: [5, 3] }));
  },
};

function playSfx(id) {
  const out = ctx.createGain();
  out.gain.value = SFX_TRIM[id] ?? 1;
  out.connect(bus.sfx);
  PLAY[id](out, ctx.currentTime + 0.03);
  const end = () => { clearTimeout(timer); shots.delete(cut); out.disconnect(); };
  const cut = () => { out.gain.setTargetAtTime(0, ctx.currentTime, 0.015); clearTimeout(timer); timer = setTimeout(end, 90); };
  let timer = setTimeout(end, 8000);
  shots.add(cut);
}

// Eigene Tondatei einmal abspielen (Soundboard); läuft über die Effekt-Lautstärke.
function playOnce(url, vol) {
  const el = new Audio();
  el.preload = 'auto';
  el.src = url;
  const node = ctx.createMediaElementSource(el), gain = ctx.createGain();
  gain.gain.value = clamp01(vol);
  node.connect(gain).connect(bus.sfx);
  return new Promise((resolve) => {
    let over = false;
    const end = () => {
      if (over) return;
      over = true;
      shots.delete(end);
      el.pause();
      el.removeAttribute('src');
      el.load();
      node.disconnect();
      gain.disconnect();
      resolve();
    };
    el.onended = el.onerror = end;
    shots.add(end);
    if (ctx.state !== 'running') ctx.resume().catch(() => {});
    el.play().catch(end);
  });
}

// ---------- Musikdateien ----------

function stopMusic() {
  if (!music) return;
  const m = music;
  music = null;
  m.gain.gain.setTargetAtTime(0, ctx.currentTime, 0.2);
  setTimeout(() => { m.el.pause(); m.el.removeAttribute('src'); m.el.load(); m.node.disconnect(); m.gain.disconnect(); }, 900);
}

// Spielt ab der Stelle, an der alle sein sollten (at = Startzeit in ms bei der Spielleitung).
function seekMusic() {
  const m = music;
  if (!m || !m.el.readyState) return;
  const length = m.el.duration;
  let pos = Math.max(0, (Date.now() - (m.at || Date.now())) / 1000);
  if (Number.isFinite(length) && length > 0) {
    if (m.el.loop) pos %= length;
    else if (pos >= length) { m.done = true; m.el.pause(); return; }
  }
  m.done = false;
  if (Math.abs(m.el.currentTime - pos) > 1) m.el.currentTime = pos;
  startMusic();
}

function startMusic() {
  if (music?.on && !music.done && music.el.paused) music.el.play().catch(() => { /* bis zur ersten Eingabe gesperrt */ });
}

function syncMusic() {
  clearTimeout(urlTimer);
  const want = wanted?.music;
  if (!want?.asset || want.on === false) {
    if (music && music.asset === want?.asset) { music.on = false; music.el.pause(); }
    else stopMusic();
    return;
  }
  if (music && music.asset !== want.asset) stopMusic();
  if (!music) {
    const url = resolveUrl?.(want.asset);
    // Die Datei wird vielleicht noch geladen oder von der Spielleitung geholt
    if (!url) { urlTimer = setTimeout(syncMusic, 500); return; }
    const el = new Audio();
    el.preload = 'auto';
    el.src = url;
    const gain = ctx.createGain(), node = ctx.createMediaElementSource(el);
    gain.gain.value = 0;
    node.connect(gain).connect(bus.music);
    music = { asset: want.asset, el, node, gain, at: null, on: true };
    el.addEventListener('loadedmetadata', () => { if (music?.el === el) seekMusic(); });
    // Zu Ende ist zu Ende: die nächste Eingabe (unlock) darf es nicht von vorn starten.
    el.addEventListener('ended', () => { if (music?.el === el) music.done = true; });
  }
  const changed = music.at !== (want.at || 0) || !music.on;
  music.on = true;
  music.el.loop = !!want.loop;
  music.gain.gain.setTargetAtTime(clamp01(want.vol ?? 1), ctx.currentTime, 0.2);
  if (changed) { music.at = want.at || 0; seekMusic(); }
}

// ---------- Öffentliche Schnittstelle ----------

export const audio = {
  // Nach einer Eingabe aufrufen (beliebig oft).
  unlock() {
    if (!ensure()) return;
    if (ctx.state !== 'running') ctx.resume().then(startMusic, () => {});
    else startMusic();
  },

  setVolume(kind, v) {
    if (!Object.hasOwn(volumes, kind)) return;
    volumes[kind] = clamp01(v);
    if (!ctx) return;
    const node = kind === 'master' ? master : bus[kind];
    node.gain.setTargetAtTime(volumes[kind], ctx.currentTime, 0.05);
  },

  // state = state.audio; urlOf(assetId) → URL oder null, solange die Datei fehlt
  apply(state, urlOf) {
    wanted = state || null;
    resolveUrl = urlOf || resolveUrl;
    const idle = !Object.values(state?.amb || {}).some((v) => v > 0) && !state?.music;
    if (idle && !ctx) return;
    if (!ensure()) return;
    syncAmbiences();
    syncMusic();
  },

  sfx(id) {
    if (!Object.hasOwn(PLAY, id) || !ensure()) return;
    if (ctx.state === 'running') return playSfx(id);
    // Nicht aufstauen: gesperrte Geräusche verfallen, statt später alle gleichzeitig zu knallen.
    const asked = Date.now();
    ctx.resume().then(() => { if (Date.now() - asked < 500) playSfx(id); }, () => {});
  },

  dice() { audio.sfx('dice'); },

  // Löst auf, wenn die Datei zu Ende ist, abgebrochen wurde oder nicht abspielbar ist.
  playFile(url, vol = 1) {
    if (!url || !ensure()) return Promise.resolve();
    return playOnce(url, vol);
  },

  // Bricht alle Geräusche und Tondateien ab. Atmosphären und Musik folgen weiter dem Spielstand (apply).
  stopAll() {
    for (const stop of [...shots]) stop();
  },

  // Für weitere Klangquellen (speech.js): { ctx, node } – node führt in die Gesamtlautstärke.
  output() {
    return ensure() ? { ctx, node: master } : null;
  },

  // Ausgangspegel (0..1), z. B. für eine Aussteueranzeige
  level() {
    if (!meter) return 0;
    const data = new Float32Array(meter.fftSize);
    meter.getFloatTimeDomainData(data);
    return Math.sqrt(data.reduce((s, v) => s + v * v, 0) / data.length);
  },
};
