// AudioWorklet: verschiebt die Tonhöhe, ohne die Sprechdauer zu ändern.
// Überlappende Körner (40 ms, halbe Überlappung); jeder Kornanfang wird wie bei WSOLA an das laufende Korn
// angeglichen, damit die Stimme nicht flattert. Läuft im Audio-Thread, wird von voicefx.js geladen.

class PitchShift extends AudioWorkletProcessor {
  static get parameterDescriptors() {
    return [{ name: 'ratio', defaultValue: 1, minValue: 0.25, maxValue: 3, automationRate: 'k-rate' }];
  }

  constructor() {
    super();
    this.mask = (1 << 15) - 1;
    this.buf = new Float32Array(this.mask + 1);
    this.w = 0; // Schreibposition (zählt immer weiter)
    this.len = Math.round(sampleRate * 0.04) & ~1;
    this.hop = this.len / 2;
    this.search = Math.round(sampleRate / 100);
    this.win = Float32Array.from({ length: this.len }, (_, i) => 0.5 - 0.5 * Math.cos((2 * Math.PI * i) / this.len));
    this.grains = [{ pos: 0, age: this.len }, { pos: 0, age: this.len }];
    this.turn = 0;
    this.since = this.hop;
    this.alive = true;
    this.port.onmessage = () => { this.alive = false; };
  }

  read(p) {
    const q = Math.min(p, this.w - 2);
    const i = Math.floor(q), a = this.buf[i & this.mask];
    return a + (this.buf[(i + 1) & this.mask] - a) * (q - i);
  }

  startGrain(ratio) {
    const g = this.grains[this.turn], prev = this.grains[this.turn ^ 1];
    this.turn ^= 1;
    const cmp = this.len >> 2;
    // Abstand zum Schreibkopf, damit das Korn nie Ungeschriebenes liest
    const base = this.search + Math.max((ratio - 1) * this.len, cmp * ratio) + 8;
    const center = this.w - base;
    let best = center;
    if (prev.age < this.len) {
      const want = prev.pos;
      const n = Math.min(cmp, Math.floor((this.w - 2 - want) / ratio));
      let top = -Infinity;
      for (let off = -this.search; off <= this.search; off += 4) {
        let xy = 0, yy = 1e-9;
        for (let k = 0; k < n; k += 6) {
          const a = this.read(want + k * ratio), b = this.read(center + off + k * ratio);
          xy += a * b;
          yy += b * b;
        }
        const score = xy / Math.sqrt(yy);
        if (score > top) { top = score; best = center + off; }
      }
    }
    g.pos = best;
    g.age = 0;
  }

  process(inputs, outputs, params) {
    const input = inputs[0]?.[0], out = outputs[0][0];
    const ratio = params.ratio[0];
    for (let i = 0; i < out.length; i++) {
      this.buf[this.w & this.mask] = input ? input[i] : 0;
      this.w++;
      if (++this.since >= this.hop) { this.since = 0; this.startGrain(ratio); }
      let y = 0;
      for (const g of this.grains) {
        if (g.age >= this.len) continue;
        y += this.win[g.age] * this.read(g.pos);
        g.pos += ratio;
        g.age++;
      }
      out[i] = y;
    }
    return this.alive;
  }
}

registerProcessor('pnp-pitch', PitchShift);
