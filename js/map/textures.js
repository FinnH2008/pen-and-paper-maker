// Prozedurale Kacheltexturen und Geländemaler. Alles wird im Browser erzeugt und gecacht.
// Eine Kachel deckt 4×4 Zellen ab und ist nahtlos (periodisches Rauschen, umlaufend gezeichnet).
import { TERRAIN } from '../data/terrain.js';
import { seeded, hashStr } from '../core/util.js';

const SPAN = 4;                       // Zellen pro Kachelseite
const TAU = Math.PI * 2;
const mod = (v, n) => ((v % n) + n) % n;

export function makeCanvas(w, h) {
  const c = document.createElement('canvas');
  c.width = Math.max(1, Math.round(w)); c.height = Math.max(1, Math.round(h));
  return c;
}

/* ---------- Farben und Rauschen ---------- */
export const rgb = (hex) => { const n = parseInt(hex.slice(1), 16); return [n >> 16 & 255, n >> 8 & 255, n & 255]; };
export const mix = (a, b, t) => [a[0] + (b[0] - a[0]) * t, a[1] + (b[1] - a[1]) * t, a[2] + (b[2] - a[2]) * t];
export const css = (c, a = 1) => `rgba(${c[0] | 0},${c[1] | 0},${c[2] | 0},${a})`;

export function hash2(x, y, s = 0) {
  let h = Math.imul(x | 0, 374761393) ^ Math.imul(y | 0, 668265263) ^ Math.imul((s | 0) + 1, 1442695041);
  h = Math.imul(h ^ (h >>> 13), 1274126177);
  return ((h ^ (h >>> 16)) >>> 0) / 4294967296;
}

export function vnoise(x, y, s = 0, p = 0) {
  const xi = Math.floor(x), yi = Math.floor(y), xf = x - xi, yf = y - yi;
  const x0 = p ? mod(xi, p) : xi, x1 = p ? mod(xi + 1, p) : xi + 1;
  const y0 = p ? mod(yi, p) : yi, y1 = p ? mod(yi + 1, p) : yi + 1;
  const u = xf * xf * (3 - 2 * xf), v = yf * yf * (3 - 2 * yf);
  const a = hash2(x0, y0, s), b = hash2(x1, y0, s), c = hash2(x0, y1, s), d = hash2(x1, y1, s);
  return a + (b - a) * u + (c - a) * v + (a - b - c + d) * u * v;
}

// x,y in Zellen; die Periode entspricht der Kachel (SPAN Zellen).
function fbm(x, y, s, f, oct = 4) {
  let sum = 0, amp = 0.5, norm = 0;
  for (let o = 0; o < oct; o++) {
    sum += amp * vnoise(x * f, y * f, s + o * 31, SPAN * f);
    norm += amp; amp *= 0.55; f *= 2;
  }
  return sum / norm;
}

const W = { f1: 0, f2: 0, id: 0, dx: 0, dy: 0 };
function worley(x, y, n, seed) {
  const xi = Math.floor(x), yi = Math.floor(y);
  let f1 = 9, f2 = 9;
  for (let j = -1; j <= 1; j++) for (let i = -1; i <= 1; i++) {
    const gx = xi + i, gy = yi + j, wx = mod(gx, n), wy = mod(gy, n);
    const dx = x - (gx + 0.12 + 0.76 * hash2(wx, wy, seed));
    const dy = y - (gy + 0.12 + 0.76 * hash2(wx, wy, seed + 5));
    const d = Math.sqrt(dx * dx + dy * dy);
    if (d < f1) { f2 = f1; f1 = d; W.id = hash2(wx, wy, seed + 9); W.dx = dx; W.dy = dy; } else if (d < f2) f2 = d;
  }
  W.f1 = f1; W.f2 = f2;
  return W;
}

// Pixelweise füllen; fn(u, v, px, py) liefert [r,g,b] (u,v in Zellen).
function pixels(ctx, S, res, fn) {
  const img = ctx.createImageData(S, S), d = img.data;
  for (let y = 0, i = 0; y < S; y++) for (let x = 0; x < S; x++, i += 4) {
    const c = fn(x / res, y / res, x, y);
    d[i] = c[0]; d[i + 1] = c[1]; d[i + 2] = c[2]; d[i + 3] = 255;
  }
  ctx.putImageData(img, 0, 0);
}
const tone = (base, dark, light, t) => (t < 0 ? mix(base, dark, Math.min(1, -t)) : mix(base, light, Math.min(1, t)));

// Zeichnet an (x,y) und an allen umlaufenden Kopien, damit die Kachel nahtlos bleibt.
function wrap(S, x, y, r, fn) {
  const xs = [0], ys = [0];
  if (x - r < 0) xs.push(S); if (x + r > S) xs.push(-S);
  if (y - r < 0) ys.push(S); if (y + r > S) ys.push(-S);
  for (const dx of xs) for (const dy of ys) fn(x + dx, y + dy);
}
function scatter(S, rng, count, r, fn) {
  for (let i = 0; i < count; i++) {
    const x = rng() * S, y = rng() * S, p = [rng(), rng(), rng(), rng()];
    wrap(S, x, y, r, (a, b) => fn(a, b, p));
  }
}
function ellipse(ctx, x, y, rx, ry, rot, fill) {
  ctx.beginPath(); ctx.ellipse(x, y, rx, ry, rot, 0, TAU); ctx.fillStyle = fill; ctx.fill();
}
function grain(ctx, S, amount, seed) {
  const img = ctx.getImageData(0, 0, S, S), d = img.data;
  for (let y = 0, i = 0; y < S; y++) for (let x = 0; x < S; x++, i += 4) {
    const n = (hash2(x, y, seed) - 0.5) * amount;
    d[i] += n; d[i + 1] += n; d[i + 2] += n;
  }
  ctx.putImageData(img, 0, 0);
}
// Stein mit Fase: helle Kante oben/links, dunkle unten/rechts.
function block(ctx, x, y, w, h, fill, bevel, jit, rng) {
  const j = () => (rng() - 0.5) * jit;
  const p = [[x + j(), y + j()], [x + w + j(), y + j()], [x + w + j(), y + h + j()], [x + j(), y + h + j()]];
  const path = () => {
    ctx.beginPath();
    for (let i = 0; i < 4; i++) {
      const a = p[i], b = p[(i + 1) % 4], k = Math.min(0.45, bevel * 2.2 / Math.max(1, Math.hypot(b[0] - a[0], b[1] - a[1])));
      const s = [a[0] + (b[0] - a[0]) * k, a[1] + (b[1] - a[1]) * k], e = [b[0] - (b[0] - a[0]) * k, b[1] - (b[1] - a[1]) * k];
      if (i === 0) ctx.moveTo(s[0], s[1]); else ctx.quadraticCurveTo(a[0], a[1], s[0], s[1]);
      ctx.lineTo(e[0], e[1]);
    }
    const s0 = p[0], s1 = p[1], k0 = Math.min(0.45, bevel * 2.2 / Math.max(1, Math.hypot(s1[0] - s0[0], s1[1] - s0[1])));
    ctx.quadraticCurveTo(s0[0], s0[1], s0[0] + (s1[0] - s0[0]) * k0, s0[1] + (s1[1] - s0[1]) * k0);
    ctx.closePath();
  };
  path(); ctx.fillStyle = fill; ctx.fill();
  ctx.save(); path(); ctx.clip();
  ctx.lineWidth = bevel * 2;
  ctx.strokeStyle = 'rgba(255,255,255,.16)';
  ctx.beginPath(); ctx.moveTo(x - jit, y + h); ctx.lineTo(x, y); ctx.lineTo(x + w, y - jit * 0.2); ctx.stroke();
  ctx.strokeStyle = 'rgba(0,0,0,.28)';
  ctx.beginPath(); ctx.moveTo(x + w, y - jit); ctx.lineTo(x + w, y + h); ctx.lineTo(x - jit, y + h); ctx.stroke();
  ctx.restore();
}
// Reihen aus Blöcken mit zufälligen Breiten, umlaufend.
function courses(ctx, S, rng, rows, minW, maxW, draw) {
  let y = 0;
  rows.forEach((h, r) => {
    const widths = []; let sum = 0;
    while (sum < S - minW) { const w = minW + rng() * (maxW - minW); widths.push(w); sum += w; }
    const scale = S / sum; let x = rng() * S;
    for (const wRaw of widths) {
      const w = wRaw * scale, seed = (rng() * 1e9) | 0;
      const bx = mod(x, S);
      draw(bx, y, w, h, seed, r);
      if (bx + w > S) draw(bx - S, y, w, h, seed, r);
      x += w;
    }
    y += h;
  });
}

/* ---------- Generatoren: (ctx, S, res, [base,dark,light], rng) ---------- */
const GEN = {
  grass(ctx, S, res, [b, d, l], rng) {
    pixels(ctx, S, res, (u, v) => tone(b, d, l, (fbm(u, v, 1, 1) - 0.5) * 2.6 + (vnoise(u * 8, v * 8, 2, 32) - 0.5) * 0.6));
    ctx.lineCap = 'round';
    scatter(S, rng, 16 * 70, res * 0.14, (x, y, [a, c, e]) => {
      const len = res * (0.05 + c * 0.08), ang = -Math.PI / 2 + (a - 0.5) * 1.8;
      ctx.strokeStyle = css(e < 0.45 ? mix(b, l, 0.4 + e) : mix(b, d, e), 0.85);
      ctx.lineWidth = Math.max(0.8, res * 0.022);
      ctx.beginPath(); ctx.moveTo(x, y); ctx.lineTo(x + Math.cos(ang) * len, y + Math.sin(ang) * len); ctx.stroke();
    });
  },
  tallgrass(ctx, S, res, [b, d, l], rng) {
    pixels(ctx, S, res, (u, v) => tone(b, d, l, (fbm(u, v, 3, 1) - 0.55) * 2.4));
    ctx.lineCap = 'round';
    scatter(S, rng, 16 * 11, res * 0.4, (x, y, [a, c]) => {
      ellipse(ctx, x, y + res * 0.04, res * 0.14, res * 0.07, 0, 'rgba(10,20,5,.28)');
      for (let k = 0; k < 9; k++) {
        const ang = -Math.PI / 2 + (k - 4) * 0.28 + (a - 0.5) * 0.5, len = res * (0.16 + hash2(k, a * 999, 4) * 0.16);
        ctx.strokeStyle = css(mix(d, l, 0.25 + hash2(k, c * 999, 5) * 0.85));
        ctx.lineWidth = Math.max(0.9, res * 0.028);
        ctx.beginPath(); ctx.moveTo(x, y);
        ctx.quadraticCurveTo(x + Math.cos(ang) * len * 0.6, y + Math.sin(ang) * len * 0.8, x + Math.cos(ang) * len * 1.15, y + Math.sin(ang) * len * 0.75);
        ctx.stroke();
      }
    });
  },
  leaves(ctx, S, res, [b, d, l], rng) {
    pixels(ctx, S, res, (u, v) => tone(b, d, l, (fbm(u, v, 5, 1) - 0.5) * 2 + (vnoise(u * 12, v * 12, 6, 48) - 0.5) * 0.8));
    const cols = [l, mix(l, [150, 100, 40], 0.6), mix(b, l, 0.4), [112, 76, 38], mix(d, b, 0.5), [128, 108, 48]];
    scatter(S, rng, 16 * 24, res * 0.16, (x, y, [a, c, e]) => {
      const r = res * (0.055 + c * 0.05), rot = a * TAU;
      ellipse(ctx, x + res * 0.015, y + res * 0.025, r, r * 0.5, rot, 'rgba(0,0,0,.22)');
      ellipse(ctx, x, y, r, r * 0.5, rot, css(cols[(e * cols.length) | 0], 0.93));
      ctx.strokeStyle = 'rgba(30,20,5,.35)'; ctx.lineWidth = Math.max(0.6, res * 0.012);
      ctx.beginPath(); ctx.moveTo(x - Math.cos(rot) * r, y - Math.sin(rot) * r); ctx.lineTo(x + Math.cos(rot) * r, y + Math.sin(rot) * r); ctx.stroke();
    });
    ctx.strokeStyle = 'rgba(48,32,14,.7)';
    scatter(S, rng, 16 * 2, res * 0.25, (x, y, [a, c]) => {
      ctx.lineWidth = Math.max(0.8, res * 0.022);
      const dx = Math.cos(a * TAU) * res * 0.18, dy = Math.sin(a * TAU) * res * 0.18;
      ctx.beginPath(); ctx.moveTo(x - dx, y - dy); ctx.quadraticCurveTo(x + dy * (c - 0.5), y - dx * (c - 0.5), x + dx, y + dy); ctx.stroke();
    });
  },
  dirt(ctx, S, res, [b, d, l], rng) {
    pixels(ctx, S, res, (u, v) => tone(b, d, l, (fbm(u, v, 7, 1, 5) - 0.5) * 2.4 + (vnoise(u * 16, v * 16, 8, 64) - 0.5) * 0.7));
    scatter(S, rng, 16 * 9, res * 0.1, (x, y, [a, c, e]) => {
      const r = res * (0.018 + c * c * 0.05);
      ellipse(ctx, x + r * 0.4, y + r * 0.5, r, r * 0.75, a * 3, 'rgba(0,0,0,.28)');
      ellipse(ctx, x, y, r, r * 0.75, a * 3, css(mix(b, l, e)));
      ellipse(ctx, x - r * 0.3, y - r * 0.3, r * 0.4, r * 0.25, a * 3, css(l, 0.6));
    });
    grain(ctx, S, 16, 9);
  },
  gravel(ctx, S, res, [b, d, l], rng) {
    pixels(ctx, S, res, (u, v) => mix(b, d, 0.45 + (fbm(u, v, 11, 2) - 0.5)));
    scatter(S, rng, 16 * 62, res * 0.14, (x, y, [a, c, e, f]) => {
      const r = res * (0.035 + c * c * 0.055);
      ellipse(ctx, x + r * 0.25, y + r * 0.45, r, r * 0.8, a * 3, 'rgba(30,22,10,.35)');
      ellipse(ctx, x, y, r, r * (0.6 + f * 0.3), a * 3, css(tone(b, d, l, (e - 0.45) * 1.6)));
      ellipse(ctx, x - r * 0.25, y - r * 0.3, r * 0.45, r * 0.3, a * 3, 'rgba(255,250,235,.22)');
    });
  },
  sand(ctx, S, res, [b, d, l]) {
    pixels(ctx, S, res, (u, v) => {
      const wob = fbm(u, v, 13, 1) * 3.2;
      const rip = Math.sin((v * 2.5 + u * 0.5 + wob) * TAU) * 0.5 + 0.5;
      return tone(b, d, l, (fbm(u, v, 14, 1) - 0.5) * 1.3 + Math.pow(rip, 3) * 0.5 - 0.16);
    });
    grain(ctx, S, 22, 15);
  },
  snow(ctx, S, res, [b, d, l], rng) {
    pixels(ctx, S, res, (u, v) => {
      const a = fbm(u, v, 17, 1, 5), e = fbm(u + 0.12, v + 0.16, 17, 1, 5);
      return tone(b, d, l, (e - a) * 7 + (a - 0.5) * 0.9 + 0.12);
    });
    scatter(S, rng, 16 * 10, 3, (x, y, [a]) => ellipse(ctx, x, y, res * 0.011, res * 0.011, 0, `rgba(255,255,255,${0.5 + a * 0.5})`));
    grain(ctx, S, 9, 18);
  },
  ice(ctx, S, res, [b, d, l], rng) {
    pixels(ctx, S, res, (u, v) => {
      const wx = u + (fbm(u, v, 19, 2) - 0.5) * 0.7, wy = v + (fbm(u, v, 20, 2) - 0.5) * 0.7;
      const w = worley(wx * 1.25, wy * 1.25, 5, 21);
      let c = tone(b, d, l, (fbm(u, v, 22, 1) - 0.5) * 2.4);
      if (w.f2 - w.f1 < 0.03) c = mix(c, [240, 252, 255], 0.55);
      return c;
    });
    ctx.lineCap = 'round';
    scatter(S, rng, 16 * 1.4, res * 0.7, (x, y, [a, c]) => {
      ctx.strokeStyle = `rgba(255,255,255,${0.1 + a * 0.15})`; ctx.lineWidth = res * (0.02 + c * 0.07);
      ctx.beginPath(); ctx.moveTo(x, y); ctx.lineTo(x + res * (0.2 + c * 0.3), y - res * (0.2 + c * 0.3)); ctx.stroke();
    });
  },
  water(ctx, S, res, [b, d, l], rng, seed) {
    const deep = b[1] < 100;
    pixels(ctx, S, res, (u, v) => {
      const wx = u + (fbm(u, v, 23, 1) - 0.5) * 1.3, wy = v + (fbm(u, v, 24, 1) - 0.5) * 1.3;
      let w = worley(wx * 1.5, wy * 1.5, 6, 25 + seed % 7);
      const line = Math.pow(Math.max(0, 1 - (w.f2 - w.f1) * 3.2), 3);
      w = worley(wy * 2.5 + 0.3, wx * 2.5, 10, 77);
      const fine = Math.pow(Math.max(0, 1 - (w.f2 - w.f1) * 3.5), 3);
      let c = tone(b, d, l, (fbm(u, v, 26, 1) - 0.5) * 2);
      return mix(c, l, line * (deep ? 0.34 : 0.6) + fine * (deep ? 0.08 : 0.18));
    });
  },
  swamp(ctx, S, res, [b, d, l], rng) {
    const toxic = b[1] > 130;
    pixels(ctx, S, res, (u, v) => {
      const n = fbm(u, v, 29, 1, 5), m = fbm(u, v, 30, 2);
      let c = tone(b, d, l, (n - 0.5) * 3);
      if (m > 0.6) c = mix(c, l, Math.min(1, (m - 0.6) * 5) * 0.55);
      return c;
    });
    scatter(S, rng, 16 * (toxic ? 5 : 3), res * 0.15, (x, y, [a, c]) => {
      const r = res * (0.02 + a * c * 0.09);
      ellipse(ctx, x, y, r, r, 0, css(l, toxic ? 0.55 : 0.25));
      ctx.strokeStyle = css(d, 0.6); ctx.lineWidth = Math.max(0.8, res * 0.015); ctx.stroke();
      ellipse(ctx, x - r * 0.35, y - r * 0.35, r * 0.25, r * 0.25, 0, `rgba(255,255,220,${toxic ? 0.8 : 0.4})`);
    });
    scatter(S, rng, 16 * 14, res * 0.06, (x, y, [a, c]) => ellipse(ctx, x, y, res * 0.016, res * 0.012, a * 3, css(c < 0.5 ? l : d, 0.6)));
  },
  lava(ctx, S, res, [b, d, l]) {
    pixels(ctx, S, res, (u, v) => {
      const wx = u + (fbm(u, v, 33, 1) - 0.5) * 1.1, wy = v + (fbm(u, v, 34, 1) - 0.5) * 1.1;
      const w = worley(wx * 1.5, wy * 1.5, 6, 35);
      const gap = w.f2 - w.f1, heat = fbm(u, v, 36, 1);
      const limit = 0.12 + heat * heat * 0.75;
      if (gap < limit) {
        const t = 1 - gap / limit;
        return t > 0.6 ? mix(b, l, (t - 0.6) * 2.5) : mix(d, b, t / 0.6);
      }
      const crust = mix([46, 20, 15], [84, 38, 26], vnoise(u * 9, v * 9, 37, 36));
      return mix(crust, d, Math.max(0, 1 - (gap - limit) * 4) * 0.8);
    });
    grain(ctx, S, 16, 38);
  },
  rock(ctx, S, res, [b, d, l]) {
    pixels(ctx, S, res, (u, v) => {
      const wx = u + (fbm(u, v, 41, 2) - 0.5) * 0.5, wy = v + (fbm(u, v, 42, 2) - 0.5) * 0.5;
      const w = worley(wx * 1.75, wy * 1.75, 7, 43);
      let c = tone(b, d, l, (w.id - 0.5) * 0.45 + (fbm(u, v, 44, 2, 5) - 0.5) * 2.2 - (w.dx + w.dy) * 0.22);
      const gap = w.f2 - w.f1, crack = vnoise(u * 2, v * 2, 45, 8);
      if (gap < 0.05 && crack > 0.42) c = mix(c, d, 0.75);
      return c;
    });
    grain(ctx, S, 20, 46);
  },
  cliff(ctx, S, res, [b, d, l]) {
    pixels(ctx, S, res, (u, v) => {
      const wx = u + (fbm(u, v, 51, 2) - 0.5) * 0.55, wy = v + (fbm(u, v, 52, 2) - 0.5) * 0.55;
      const w = worley(wx * 1.5, wy * 1.5, 6, 53);
      const lit = -(w.dx * 0.6 + w.dy * 0.8);
      let c = tone(b, d, l, lit * 1.15 + (w.id - 0.5) * 0.4 + (fbm(u, v, 54, 4) - 0.5) * 1.3);
      const gap = w.f2 - w.f1;
      if (gap < 0.16) c = mix(c, [18, 16, 14], (1 - gap / 0.16) * 0.8);
      return c;
    });
    grain(ctx, S, 18, 55);
  },
  bush(ctx, S, res, [b, d, l], rng) {
    ctx.fillStyle = css(mix(d, [0, 0, 0], 0.25)); ctx.fillRect(0, 0, S, S);
    scatter(S, rng, 16 * 46, res * 0.2, (x, y, [a, c, e]) => {
      const r = res * (0.06 + c * 0.07);
      ellipse(ctx, x + r * 0.3, y + r * 0.45, r, r * 0.65, a * TAU, 'rgba(0,0,0,.3)');
      ellipse(ctx, x, y, r, r * 0.62, a * TAU, css(tone(b, d, l, (e - 0.45) * 2)));
    });
  },
  flagstone(ctx, S, res, [b, d, l], rng) {
    ctx.fillStyle = css(mix(d, [0, 0, 0], 0.3)); ctx.fillRect(0, 0, S, S);
    const rows = []; let left = SPAN * 4;
    while (left > 0) { const k = Math.min(left, left === 5 ? 2 : 2 + ((rng() * 2) | 0)); rows.push(k === 1 ? (rows[rows.length - 1] += res / 4, 0) : k * res / 4); left -= k; }
    courses(ctx, S, rng, rows.filter(Boolean), res * 0.55, res * 1.15, (x, y, w, h, seed) => {
      const r = seeded(seed), g = res * 0.022;
      block(ctx, x + g, y + g, w - 2 * g, h - 2 * g, css(tone(b, d, l, (r() - 0.5) * 1.1)), res * 0.035, res * 0.05, r);
      if (r() < 0.22) {
        ctx.strokeStyle = css(d, 0.75); ctx.lineWidth = Math.max(0.7, res * 0.012);
        ctx.beginPath(); let cx = x + w * r(), cy = y + g; ctx.moveTo(cx, cy);
        for (let i = 0; i < 3; i++) { cx += (r() - 0.5) * res * 0.25; cy += h * 0.22; ctx.lineTo(cx, cy); }
        ctx.stroke();
      }
    });
    const img = ctx.getImageData(0, 0, S, S), px = img.data;
    for (let y = 0, i = 0; y < S; y++) for (let x = 0; x < S; x++, i += 4) {
      const n = (fbm(x / res, y / res, 61, 2, 4) - 0.5) * 44 + (hash2(x, y, 62) - 0.5) * 12;
      px[i] += n; px[i + 1] += n; px[i + 2] += n;
    }
    ctx.putImageData(img, 0, 0);
  },
  cobble(ctx, S, res, [b, d, l]) {
    pixels(ctx, S, res, (u, v) => {
      const wx = u + (vnoise(u * 4, v * 4, 63, 16) - 0.5) * 0.14, wy = v + (vnoise(u * 4, v * 4, 64, 16) - 0.5) * 0.14;
      const w = worley(wx * 3.5, wy * 3.5, 14, 65);
      const gap = w.f2 - w.f1;
      const mortar = mix(d, [20, 18, 14], 0.45);
      if (gap < 0.09) return mortar;
      const c = tone(b, d, l, (w.id - 0.5) * 1.3 - (w.dx + w.dy) * 0.95 + (vnoise(u * 14, v * 14, 66, 56) - 0.5) * 0.5);
      return gap < 0.2 ? mix(mortar, c, (gap - 0.09) / 0.11) : c;
    });
    grain(ctx, S, 14, 67);
  },
  planks(ctx, S, res, [b, d, l], rng) {
    const rows = Array(SPAN * 3).fill(res / 3);
    courses(ctx, S, rng, rows, res * 1.2, res * 2.7, (x, y, w, h, seed) => {
      const r = seeded(seed);
      const base = tone(b, d, l, (r() - 0.5) * 0.9);
      ctx.save(); ctx.beginPath(); ctx.rect(x, y, w, h); ctx.clip();
      const g = ctx.createLinearGradient(0, y, 0, y + h);
      g.addColorStop(0, css(mix(base, l, 0.18))); g.addColorStop(0.5, css(base)); g.addColorStop(1, css(mix(base, d, 0.25)));
      ctx.fillStyle = g; ctx.fillRect(x, y, w, h);
      for (let i = 0; i < 6; i++) {
        let yy = y + h * r(); const ph = r() * TAU, amp = h * 0.07 * r();
        ctx.strokeStyle = css(r() < 0.7 ? d : l, 0.22 + r() * 0.35); ctx.lineWidth = Math.max(0.6, res * (0.006 + r() * 0.014));
        ctx.beginPath();
        for (let px = x; px <= x + w; px += res * 0.18) ctx.lineTo(px, yy + Math.sin(px / res * 3 + ph) * amp);
        ctx.stroke();
      }
      if (r() < 0.45) {
        const kx = x + w * (0.2 + r() * 0.6), ky = y + h * (0.3 + r() * 0.4);
        ellipse(ctx, kx, ky, res * 0.055, res * 0.032, 0, css(mix(d, [0, 0, 0], 0.2), 0.85));
        ctx.strokeStyle = css(d, 0.5); ctx.lineWidth = Math.max(0.6, res * 0.01);
        ctx.beginPath(); ctx.ellipse(kx, ky, res * 0.1, res * 0.06, 0, 0, TAU); ctx.stroke();
      }
      ctx.restore();
      ctx.fillStyle = css(mix(d, [0, 0, 0], 0.55), 0.9);
      ctx.fillRect(x, y, Math.max(1, res * 0.02), h); ctx.fillRect(x, y + h - Math.max(1, res * 0.024), w, Math.max(1, res * 0.024));
      ctx.fillStyle = 'rgba(255,230,200,.13)'; ctx.fillRect(x, y, w, Math.max(1, res * 0.014));
      for (const nx of [x + res * 0.07, x + w - res * 0.07]) for (const ny of [y + h * 0.28, y + h * 0.7]) ellipse(ctx, nx, ny, res * 0.014, res * 0.014, 0, 'rgba(20,12,5,.7)');
    });
    grain(ctx, S, 10, 68);
  },
  tiles(ctx, S, res, [b, d, l], rng) {
    const lab = b[2] > b[0] + 8;
    const t = lab ? res / 2 : res;
    pixels(ctx, S, res, (u, v, x, y) => {
      const ix = Math.floor(x / t), iy = Math.floor(y / t);
      let c = tone(b, d, l, (hash2(ix, iy, 71) - 0.5) * (lab ? 0.35 : 0.3) + (!lab && (ix + iy) % 2 ? -0.42 : 0.12));
      if (lab) return mix(c, l, (vnoise(u * 6, v * 6, 72, 24) - 0.5) * 0.4 + 0.1);
      const n = fbm(u + ix * 1.7, v + iy * 2.3, 73, 2, 5);
      const vein = Math.pow(Math.max(0, 1 - Math.abs(n - 0.5) * 16), 2);
      c = mix(c, d, vein * 0.55);
      return mix(c, l, (fbm(u, v, 74, 1) - 0.5) * 1.1);
    });
    const g = Math.max(1, res * 0.018);
    for (let y = 0; y < S; y += t) for (let x = 0; x < S; x += t) {
      ctx.fillStyle = css(d, 0.85); ctx.fillRect(x, y, t, g); ctx.fillRect(x, y, g, t);
      ctx.fillStyle = 'rgba(255,255,255,.3)'; ctx.fillRect(x + g, y + g, t - g, g); ctx.fillRect(x + g, y + g, g, t - g);
    }
    grain(ctx, S, 8, 75);
  },
  carpet(ctx, S, res, [b, d, l]) {
    pixels(ctx, S, res, (u, v, x, y) => tone(b, d, l, (fbm(u, v, 77, 1) - 0.5) * 0.9 + (hash2(x, y, 78) - 0.5) * 0.5 + (((x >> 1) + (y >> 1)) % 2 ? -0.12 : 0.02)));
    ctx.strokeStyle = css(l, 0.2); ctx.lineWidth = Math.max(1, res * 0.025);
    for (let k = -SPAN * 2; k <= SPAN * 4; k++) {
      ctx.beginPath(); ctx.moveTo(k * res / 2, 0); ctx.lineTo(k * res / 2 + S, S); ctx.stroke();
      ctx.beginPath(); ctx.moveTo(k * res / 2, 0); ctx.lineTo(k * res / 2 - S, S); ctx.stroke();
    }
    for (let y = 0; y <= S; y += res / 2) for (let x = (y / (res / 2)) % 2 ? res / 4 : 0; x <= S; x += res / 2) ellipse(ctx, x, y, res * 0.03, res * 0.03, 0, css(l, 0.4));
  },
  wall(ctx, S, res, [b, d, l], rng) {
    ctx.fillStyle = css(mix(d, [0, 0, 0], 0.2)); ctx.fillRect(0, 0, S, S);
    courses(ctx, S, rng, Array(SPAN * 2).fill(res / 2), res * 0.45, res * 0.9, (x, y, w, h, seed) => {
      const r = seeded(seed), g = res * 0.018;
      block(ctx, x + g, y + g, w - 2 * g, h - 2 * g, css(tone(b, d, l, (r() - 0.5) * 0.85 + 0.12)), res * 0.045, res * 0.04, r);
    });
    grain(ctx, S, 26, 81);
  },
  brick(ctx, S, res, [b, d, l], rng) {
    ctx.fillStyle = '#8d7b6c'; ctx.fillRect(0, 0, S, S);
    const h = res / 4;
    for (let row = 0; row < SPAN * 4; row++) for (let i = 0; i < SPAN * 2; i++) {
      const w = res / 2, x = i * w + (row % 2) * w / 2, y = row * h, t = hash2(i, row, 82) - 0.5, g = res * 0.016;
      wrap(S, x + w / 2, y + h / 2, w / 2, (cx, cy) => block(ctx, cx - w / 2 + g, cy - h / 2 + g, w - 2 * g, h - 2 * g, css(tone(b, d, l, t * 1.3)), res * 0.02, res * 0.015, rng));
    }
    grain(ctx, S, 26, 83);
  },
  woodwall(ctx, S, res, [b, d, l]) {
    pixels(ctx, S, res, (u, v) => {
      const k = v * 3, f = k - Math.floor(k), row = Math.floor(k);
      const round = Math.sin(f * Math.PI);
      const gr = vnoise(u * 2, v * 24 + vnoise(u * 3, v * 3, 85, 12) * 3, 86 + (row % 3), 0);
      return tone(b, d, l, (round - 0.65) * 1.9 + (vnoise(u * 3, k * 6, 87, 12) - 0.5) * 0.9 + (gr - 0.5) * 0.3);
    });
    grain(ctx, S, 14, 88);
  },
  metal(ctx, S, res, [b, d, l], rng) {
    pixels(ctx, S, res, (u, v, x, y) => {
      const ix = Math.floor(u), iy = Math.floor(v);
      return tone(b, d, l, (hash2(ix, iy, 91) - 0.5) * 0.5 + (fbm(u, v, 92, 1) - 0.5) * 0.9 + (vnoise(u * 2, v * 48, 93 + ix % 2, 0) - 0.5) * 0.3);
    });
    const g = Math.max(1, res * 0.022);
    for (let y = 0; y < S; y += res) for (let x = 0; x < S; x += res) {
      ctx.fillStyle = css(mix(d, [0, 0, 0], 0.45)); ctx.fillRect(x, y, res, g); ctx.fillRect(x, y, g, res);
      ctx.fillStyle = css(l, 0.55); ctx.fillRect(x + g, y + g, res - g, g * 0.7); ctx.fillRect(x + g, y + g, g * 0.7, res - g);
      for (const [a, c] of [[0.12, 0.12], [0.88, 0.12], [0.12, 0.88], [0.88, 0.88]]) {
        ellipse(ctx, x + a * res, y + c * res + res * 0.012, res * 0.028, res * 0.028, 0, 'rgba(0,0,0,.45)');
        ellipse(ctx, x + a * res, y + c * res, res * 0.024, res * 0.024, 0, css(l));
      }
      if (hash2(x, y, 94) < 0.14) for (let i = 0; i < 5; i++) { ctx.fillStyle = 'rgba(0,0,0,.42)'; ctx.fillRect(x + res * 0.22, y + res * (0.26 + i * 0.11), res * 0.56, res * 0.045); }
    }
    grain(ctx, S, 8, 95);
  },
  metalwall(ctx, S, res, [b, d, l]) {
    ctx.fillStyle = css(b); ctx.fillRect(0, 0, S, S);
    const t = res / 2;
    for (let y = 0; y < S; y += t) for (let x = 0; x < S; x += t) {
      const g = ctx.createLinearGradient(x, y, x + t, y + t);
      g.addColorStop(0, css(mix(b, l, 0.45))); g.addColorStop(0.55, css(b)); g.addColorStop(1, css(mix(b, d, 0.6)));
      ctx.fillStyle = g; ctx.fillRect(x + t * 0.04, y + t * 0.04, t * 0.92, t * 0.92);
      ellipse(ctx, x + t * 0.18, y + t * 0.18, res * 0.022, res * 0.022, 0, css(l));
      ellipse(ctx, x + t * 0.82, y + t * 0.82, res * 0.022, res * 0.022, 0, css(d));
    }
    grain(ctx, S, 14, 96);
  },
  neon(ctx, S, res, [b, d, l], rng) {
    pixels(ctx, S, res, (u, v) => tone(b, d, mix(b, l, 0.18), (fbm(u, v, 97, 2) - 0.5) * 2.2));
    ctx.strokeStyle = css(l, 0.13); ctx.lineWidth = Math.max(0.7, res * 0.012);
    for (let i = 0; i <= SPAN * 4; i++) { const p = i * res / 4; ctx.beginPath(); ctx.moveTo(p, 0); ctx.lineTo(p, S); ctx.moveTo(0, p); ctx.lineTo(S, p); ctx.stroke(); }
    for (let i = 0; i <= SPAN; i++) for (const [w, a] of [[0.12, 0.1], [0.05, 0.22], [0.016, 0.85]]) {
      ctx.strokeStyle = css(l, a); ctx.lineWidth = res * w;
      const p = i * res; ctx.beginPath(); ctx.moveTo(p, 0); ctx.lineTo(p, S); ctx.moveTo(0, p); ctx.lineTo(S, p); ctx.stroke();
    }
    scatter(S, rng, 14, res * 0.2, (x, y, [a]) => ellipse(ctx, x, y, res * 0.035, res * 0.035, 0, a < 0.5 ? 'rgba(240,80,200,.8)' : css(l, 0.9)));
  },
  asphalt(ctx, S, res, [b, d, l], rng) {
    pixels(ctx, S, res, (u, v, x, y) => {
      const s = hash2(x >> 1, y >> 1, 101);
      return tone(b, d, l, (fbm(u, v, 102, 1) - 0.5) * 1.6 + (s > 0.88 ? 0.7 : s < 0.1 ? -0.8 : 0) * 0.8);
    });
    ctx.strokeStyle = css(mix(d, [0, 0, 0], 0.4), 0.6); ctx.lineWidth = Math.max(0.7, res * 0.012);
    scatter(S, rng, 7, res, (x, y, [a, c, e]) => {
      let cx = x, cy = y; ctx.beginPath(); ctx.moveTo(cx, cy);
      for (let i = 0; i < 5; i++) { const k = a * TAU + (hash2(i, c * 999, 103) - 0.5) * 2; cx += Math.cos(k) * res * 0.14; cy += Math.sin(k) * res * 0.14; ctx.lineTo(cx, cy); }
      ctx.stroke();
    });
  },
  space(ctx, S, res, [b, d, l], rng) {
    pixels(ctx, S, res, (u, v) => {
      const n = fbm(u, v, 105, 1, 5), m = fbm(u, v, 106, 1, 5);
      let c = mix(d, b, n);
      c = mix(c, [78, 44, 118], Math.max(0, n - 0.48) * 1.5);
      return mix(c, [30, 80, 120], Math.max(0, m - 0.52) * 1.5);
    });
    scatter(S, rng, 16 * 16, 3, (x, y, [a, c]) => ellipse(ctx, x, y, res * (0.006 + c * c * 0.016), res * (0.006 + c * c * 0.016), 0, css(l, 0.25 + a * 0.75)));
    scatter(S, rng, 7, res * 0.2, (x, y, [a]) => {
      const g = ctx.createRadialGradient(x, y, 0, x, y, res * 0.12);
      g.addColorStop(0, '#fff'); g.addColorStop(0.2, a < 0.5 ? 'rgba(170,200,255,.55)' : 'rgba(255,220,170,.55)'); g.addColorStop(1, 'rgba(0,0,0,0)');
      ctx.fillStyle = g; ctx.fillRect(x - res * 0.12, y - res * 0.12, res * 0.24, res * 0.24);
    });
  },
};
// Türen, Fenster und Treppen werden je Zelle gezeichnet; als Kachel dient ihr Untergrund.
GEN.door = GEN.dooropen = GEN.doorlock = GEN.planks;
GEN.window = GEN.wall;
GEN.stairs = GEN.flagstone;

const cache = new Map();
/** Nahtlose Kachel (4×4 Zellen) für ein Geländezeichen, `res` Pixel pro Zelle. */
export function getTexture(ch, res = 64) {
  const t = TERRAIN[ch] || TERRAIN['.'];
  const key = `${t.tex}|${t.c.join()}|${res}`;
  let c = cache.get(key);
  if (!c) {
    const S = res * SPAN;
    c = makeCanvas(S, S);
    const ctx = c.getContext('2d', { willReadFrequently: true });
    const colors = t.c.map(rgb);
    const seed = hashStr(t.tex);
    if (GEN[t.tex]) GEN[t.tex](ctx, S, res, colors, seeded(seed), hashStr(t.c[0]));
    else { ctx.fillStyle = t.c[0]; ctx.fillRect(0, 0, S, S); }
    cache.set(key, c);
  }
  return c;
}
export const clearTextureCache = () => { cache.clear(); clumps.clear(); };

/* ================= Geländemaler ================= */
const WALLS = new Set(['#', 'B', 'T', 'X', 'F']);
const DOORS = new Set(['D', 'O', 'Q']);
const isVoid = (ch) => ch === '.' || ch === '?' || !TERRAIN[ch];
const isSoft = (ch) => !!TERRAIN[ch]?.soft;
const isFloor = (ch) => !isVoid(ch) && !WALLS.has(ch) && !DOORS.has(ch);
const connects = (ch) => WALLS.has(ch) || DOORS.has(ch);
const LIQUID_RIM = { w: 'rgba(225,245,250,.42)', W: 'rgba(160,210,230,.3)', l: 'rgba(30,10,4,.85)', m: 'rgba(24,30,10,.55)', Y: 'rgba(36,58,12,.8)' };

// Zugriff auf eine Zelle: Ränder werden fortgesetzt; verdeckte '?' übernehmen einen sichtbaren Nachbarn.
function reader(rows) {
  const h = rows.length, w = rows[0]?.length || 0;
  const raw = (x, y) => rows[y < 0 ? 0 : y >= h ? h - 1 : y][x < 0 ? 0 : x >= w ? w - 1 : x] || '.';
  return (x, y) => {
    const ch = raw(x, y);
    if (ch !== '?') return ch;
    for (const [dx, dy] of N8) { const n = raw(x + dx, y + dy); if (n !== '?' && n !== '.') return n; }
    return '.';
  };
}
const N4 = [[0, -1], [-1, 0], [1, 0], [0, 1]];
const N8 = [...N4, [-1, -1], [1, -1], [-1, 1], [1, 1]];

function floorUnder(get, x, y) {
  for (const list of [N4, N8]) {
    const count = {};
    for (const [dx, dy] of list) {
      const n = get(x + dx, y + dy);
      if (isFloor(n) && n !== 'S' && !TERRAIN[n].blocks && !TERRAIN[n].solid) count[n] = (count[n] || 0) + 1;
    }
    const best = Object.entries(count).sort((a, b) => b[1] - a[1] || TERRAIN[b[0]].order - TERRAIN[a[0]].order)[0];
    if (best) return best[0];
  }
  return 'c';
}

/**
 * Malt den Bereich [x0,x0+cols)×[y0,y0+rowsN) der Karte mit `res` px pro Zelle nach (0,0) von `target`.
 * Leere Zellen bleiben transparent.
 */
export function paintTerrain(target, rows, x0, y0, cols, rowsN, res) {
  const M = 1;                                  // Rand, damit Schatten und Ränder nahtlos sind
  const ax = x0 - M, ay = y0 - M, aw = cols + 2 * M, ah = rowsN + 2 * M;
  const get = reader(rows);
  const cv = makeCanvas(aw * res, ah * res);
  const ctx = cv.getContext('2d');
  const world = (c) => c.setTransform(1, 0, 0, 1, -ax * res, -ay * res);
  world(ctx);

  // Raster inklusive 2 Zellen Vorlauf für Nachbarschaften
  const gx = ax - 2, gy = ay - 2, gw = aw + 4, gh = ah + 4;
  const raw = [], floor = [];
  for (let y = 0; y < gh; y++) for (let x = 0; x < gw; x++) {
    const ch = get(gx + x, gy + y);
    raw.push(ch);
    floor.push(DOORS.has(ch) || ch === 'S' ? floorUnder(get, gx + x, gy + y) : ch);
  }
  const at = (x, y) => raw[(y - gy) * gw + (x - gx)] ?? get(x, y);
  const fl = (x, y) => floor[(y - gy) * gw + (x - gx)] ?? get(x, y);
  const each = (fn) => { for (let y = ay; y < ay + ah; y++) for (let x = ax; x < ax + aw; x++) fn(x, y); };

  const patterns = new Map();
  const pat = (c, ch) => {
    let p = patterns.get(ch);
    if (!p) { p = c.createPattern(getTexture(ch, res), 'repeat'); patterns.set(ch, p); }
    return p;
  };

  // Vorkommende Bodenschichten nach Rangfolge
  const present = new Set();
  for (let y = ay - 1; y <= ay + ah; y++) for (let x = ax - 1; x <= ax + aw; x++) {
    const ch = fl(x, y);
    if (isFloor(ch)) present.add(ch);
  }
  const layers = [...present].sort((a, b) => TERRAIN[a].order - TERRAIN[b].order);
  const softLayers = layers.filter(isSoft);

  // Grundfüllung unter weichen Zellen, damit an inneren Übergängen keine Löcher entstehen
  if (softLayers.length) {
    ctx.fillStyle = pat(ctx, softLayers[0]);
    each((x, y) => {
      const ch = fl(x, y);
      if (isSoft(ch) && !N4.some(([dx, dy]) => isVoid(at(x + dx, y + dy)))) ctx.fillRect(x * res, y * res, res, res);
    });
  }

  /* --- organische Masken --- */
  const mr = res >= 96 ? 32 : res >= 64 ? 24 : 16; // Maskenauflösung
  const mw = aw * mr, mh = ah * mr;
  let warpX = null, warpY = null;
  const buildWarp = () => {
    // Rauschen nur auf jedem zweiten Punkt berechnen und dazwischen interpolieren
    const cw = (mw >> 1) + 2, ch = (mh >> 1) + 2;
    const cx = new Float32Array(cw * ch), cy = new Float32Array(cw * ch);
    for (let j = 0; j < ch; j++) for (let k = 0; k < cw; k++) {
      const u = ax + (k * 2 + 0.5) / mr, v = ay + (j * 2 + 0.5) / mr;
      cx[j * cw + k] = (vnoise(u * 2.1, v * 2.1, 201) - 0.5) * 0.52 + (vnoise(u * 5.5, v * 5.5, 202) - 0.5) * 0.2;
      cy[j * cw + k] = (vnoise(u * 2.1, v * 2.1, 203) - 0.5) * 0.52 + (vnoise(u * 5.5, v * 5.5, 204) - 0.5) * 0.2;
    }
    warpX = new Float32Array(mw * mh); warpY = new Float32Array(mw * mh);
    for (let j = 0, i = 0; j < mh; j++) for (let k = 0; k < mw; k++, i++) {
      const p = (j >> 1) * cw + (k >> 1), fx = (k & 1) * 0.5, fy = (j & 1) * 0.5;
      const at2 = (a) => (a[p] * (1 - fx) + a[p + 1] * fx) * (1 - fy) + (a[p + cw] * (1 - fx) + a[p + cw + 1] * fx) * fy;
      warpX[i] = ax + (k + 0.5) / mr - 0.5 + at2(cx);
      warpY[i] = ay + (j + 0.5) / mr - 0.5 + at2(cy);
    }
  };
  const maskCv = makeCanvas(mw, mh), maskCtx = maskCv.getContext('2d');
  const layerCv = makeCanvas(aw * res, ah * res), layerCtx = layerCv.getContext('2d');
  const fieldFor = (order) => {
    const f = new Uint8Array(gw * gh);
    for (let y = 1; y < gh - 1; y++) for (let x = 1; x < gw - 1; x++) {
      const ch = floor[y * gw + x];
      if (isVoid(ch)) continue;
      const t = TERRAIN[ch];
      if (t.soft) f[y * gw + x] = t.order >= order ? 1 : 0;
      else if (t.order > order) f[y * gw + x] = N8.some(([dx, dy]) => { const n = floor[(y + dy) * gw + x + dx]; return isSoft(n) && TERRAIN[n].order >= order; }) ? 1 : 0;
    }
    return f;
  };
  // Interpolierte, verzerrte Feldwerte – pro Feld nur einmal berechnet.
  const values = new Map();
  const sample = (field) => {
    let out = values.get(field);
    if (out) return out;
    if (!warpX) buildWarp();
    out = new Float32Array(mw * mh);
    for (let i = 0; i < mw * mh; i++) {
      const u = warpX[i] - gx, v = warpY[i] - gy;
      const xi = u | 0, yi = v | 0, xf = u - xi, yf = v - yi;
      const p = yi * gw + xi;
      const top = field[p] + (field[p + 1] - field[p]) * xf, bot = field[p + gw] + (field[p + gw + 1] - field[p + gw]) * xf;
      out[i] = top + (bot - top) * yf;
    }
    values.set(field, out);
    return out;
  };
  // Zeichnet die Maske des Felds (Schwelle th) mit Füllung `fill` auf ctx, optional versetzt.
  const stamp = (field, th, fill, ox = 0, oy = 0) => {
    const val = sample(field);
    const img = maskCtx.createImageData(mw, mh), d = img.data;
    const soft = 1.1 / mr;
    let x0 = mw, y0 = mh, x1 = -1, y1 = -1;        // nur den belegten Ausschnitt zusammensetzen
    for (let j = 0, i = 0; j < mh; j++) for (let k = 0; k < mw; k++, i++) {
      const a = (val[i] - th + soft) / (2 * soft);
      if (a > 0) {
        d[i * 4 + 3] = a >= 1 ? 255 : a * 255;
        if (k < x0) x0 = k; if (k > x1) x1 = k; if (j < y0) y0 = j; y1 = j;
      }
    }
    if (x1 < 0) return;
    x0 = Math.max(0, x0 - 1); y0 = Math.max(0, y0 - 1); x1 = Math.min(mw, x1 + 2); y1 = Math.min(mh, y1 + 2);
    maskCtx.putImageData(img, 0, 0);
    const f = res / mr, sx = x0 * f, sy = y0 * f, sw = (x1 - x0) * f, sh = (y1 - y0) * f;
    layerCtx.setTransform(1, 0, 0, 1, 0, 0);
    layerCtx.clearRect(sx, sy, sw, sh);
    layerCtx.globalCompositeOperation = 'source-over';
    layerCtx.drawImage(maskCv, x0, y0, x1 - x0, y1 - y0, sx, sy, sw, sh);
    layerCtx.globalCompositeOperation = 'source-in';
    world(layerCtx);
    layerCtx.fillStyle = typeof fill === 'string' ? fill : pat(layerCtx, fill.ch);
    // 'source-in' wirkt auf die ganze Fläche, deshalb auf den Ausschnitt begrenzen
    layerCtx.save();
    layerCtx.beginPath(); layerCtx.rect(ax * res + sx, ay * res + sy, sw, sh); layerCtx.clip();
    layerCtx.fillRect(ax * res + sx, ay * res + sy, sw, sh);
    layerCtx.restore();
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.drawImage(layerCv, sx, sy, sw, sh, sx + ox, sy + oy, sw, sh);
    world(ctx);
  };

  const liquids = layers.filter((c) => LIQUID_RIM[c]);
  let rimDone = false;
  for (const ch of layers) {
    const t = TERRAIN[ch];
    if (t.soft) {
      const field = fieldFor(t.order);
      let has = false, full = true;
      for (let y = 1; y < gh - 1; y++) for (let x = 1; x < gw - 1; x++) { if (field[y * gw + x]) has = true; else full = false; }
      if (!has) continue;
      if (full) { ctx.fillStyle = pat(ctx, ch); ctx.fillRect(ax * res, ay * res, aw * res, ah * res); continue; }
      if (!rimDone && liquids.length && !LIQUID_RIM[ch]) {
        rimDone = true;
        const liq = liquids[liquids.length - 1];
        stamp(field, 0.22, LIQUID_RIM[liq].replace(/[\d.]+\)$/, (m) => `${parseFloat(m) * 0.45})`));
        stamp(field, 0.36, LIQUID_RIM[liq]);
      }
      if (ch === 'R' || ch === 'b') {            // erhaben: Schlagschatten und dunkle Kante
        stamp(field, 0.4, 'rgba(0,0,0,.2)', res * 0.16, res * 0.22);
        stamp(field, 0.47, 'rgba(0,0,0,.28)', res * 0.08, res * 0.11);
        stamp(field, 0.43, 'rgba(14,12,9,.85)');
        stamp(field, 0.54, { ch });
      } else {
        if (t.order > 10) stamp(field, 0.43, 'rgba(20,16,6,.24)', res * 0.015, res * 0.03);
        stamp(field, 0.5, { ch });
      }
    } else {
      ctx.fillStyle = pat(ctx, ch);
      ctx.beginPath();
      each((x, y) => { if (fl(x, y) === ch) ctx.rect(x * res, y * res, res, res); });
      ctx.fill();
    }
  }
  // Void und Wände aus den Bodenschichten ausstanzen ist unnötig: Wände werden deckend übermalt.

  // Kanten zwischen verschiedenen gebauten Böden
  ctx.fillStyle = 'rgba(15,10,5,.3)';
  const edge = Math.max(1, res * 0.035);
  each((x, y) => {
    const a = fl(x, y);
    if (!isFloor(a) || isSoft(a)) return;
    for (const [dx, dy] of N4) {
      const b = fl(x + dx, y + dy);
      if (!isFloor(b) || b === a || (!isSoft(b) && TERRAIN[b].order === TERRAIN[a].order && dx + dy < 0)) continue;
      ctx.fillRect(x * res + (dx > 0 ? res - edge : 0), y * res + (dy > 0 ? res - edge : 0), dx ? edge : res, dy ? edge : res);
    }
  });
  // Teppichborten
  each((x, y) => { const c = fl(x, y); if (c === 'k' || c === 'K') carpetEdge(ctx, x, y, res, c, (dx, dy) => fl(x + dx, y + dy) === c); });
  // Uferkante gebauter Böden an Flüssigkeiten
  each((x, y) => {
    const c = fl(x, y);
    if (!LIQUID_RIM[c]) return;
    for (const [dx, dy] of N4) {
      const n = fl(x + dx, y + dy);
      if (!isFloor(n) || isSoft(n)) continue;
      const px = x * res, py = y * res, k = res * 0.22;
      const g = ctx.createLinearGradient(px + (dx > 0 ? res : 0), py + (dy > 0 ? res : 0), px + (dx > 0 ? res - k : dx < 0 ? k : 0), py + (dy > 0 ? res - k : dy < 0 ? k : 0));
      g.addColorStop(0, 'rgba(0,0,0,.55)'); g.addColorStop(1, 'rgba(0,0,0,0)');
      ctx.fillStyle = g; ctx.fillRect(px, py, res, res);
    }
  });

  decorate(ctx, each, fl, res);
  macro(ctx, ax, ay, aw, ah, res);

  // Felsmassive zur Mitte hin abdunkeln (1 px je Zelle, weich hochskaliert)
  const dk = makeCanvas(aw, ah), dc = dk.getContext('2d');
  let dark = false;
  each((x, y) => {
    if (at(x, y) !== 'R') return;
    let depth = 0;
    for (let r = 1; r <= 2; r++) {
      let open = false;
      for (let j = -r; j <= r && !open; j++) for (let i = -r; i <= r; i++) { const n = at(x + i, y + j); if (n !== 'R' && n !== '.') { open = true; break; } }
      if (open) break;
      depth = r;
    }
    if (depth) { dc.fillStyle = `rgba(8,6,5,${depth * 0.29})`; dc.fillRect(x - ax, y - ay, 1, 1); dark = true; }
  });
  if (dark) ctx.drawImage(dk, ax * res, ay * res, aw * res, ah * res);

  wallShadows(ctx, each, at, res);
  each((x, y) => { const c = at(x, y); if (c === 'S') stairs(ctx, x, y, res, at); });
  each((x, y) => { const c = at(x, y); if (WALLS.has(c)) wall(ctx, x, y, res, c, at, pat); });
  each((x, y) => { const c = at(x, y); if (DOORS.has(c)) door(ctx, x, y, res, c, at); });
  each((x, y) => { const c = at(x, y); if (c === 'b') canopy(ctx, x, y, res, at); });
  glow(ctx, each, fl, res);

  target.drawImage(cv, M * res, M * res, cols * res, rowsN * res, 0, 0, cols * res, rowsN * res);
}

function radial(ctx, x, y, r, color, inner = 0) {
  const g = ctx.createRadialGradient(x, y, r * inner, x, y, r);
  g.addColorStop(0, color); g.addColorStop(1, color.replace(/[\d.]+\)$/, '0)'));
  ctx.fillStyle = g; ctx.fillRect(x - r, y - r, r * 2, r * 2);
}

// Großflächige Helligkeitsschwankungen brechen die Kachelwiederholung.
function macro(ctx, ax, ay, aw, ah, res) {
  const k = 4, c = makeCanvas(aw * k, ah * k), cc = c.getContext('2d');
  const img = cc.createImageData(c.width, c.height), d = img.data;
  for (let j = 0, i = 0; j < c.height; j++) for (let x = 0; x < c.width; x++, i += 4) {
    const u = ax + (x + 0.5) / k, v = ay + (j + 0.5) / k;
    const n = vnoise(u * 0.23, v * 0.23, 301) * 0.65 + vnoise(u * 0.7, v * 0.7, 302) * 0.35 - 0.5;
    if (n > 0) { d[i] = 255; d[i + 1] = 244; d[i + 2] = 200; d[i + 3] = n * 62; } else { d[i] = 6; d[i + 1] = 10; d[i + 2] = 30; d[i + 3] = -n * 120; }
  }
  cc.putImageData(img, 0, 0);
  ctx.save();
  ctx.globalCompositeOperation = 'source-atop';
  ctx.drawImage(c, ax * res, ay * res, aw * res, ah * res);
  ctx.restore();
}

// Kleinkram pro Zelle: Blumen, Steine, Risse, Seerosen …
function decorate(ctx, each, fl, res) {
  each((x, y) => {
    const c = fl(x, y), h = hash2(x, y, 401);
    const px = (x + 0.2 + hash2(x, y, 402) * 0.6) * res, py = (y + 0.2 + hash2(x, y, 403) * 0.6) * res;
    const r = (i, j) => hash2(x * 7 + i, y * 7 + j, 404);
    if (c === 'g' && h < 0.1) {
      const col = ['#f4f0da', '#f1cf4e', '#c79ae0', '#f08a6a'][(r(0, 0) * 4) | 0];
      for (let i = 0; i < 2 + r(1, 1) * 4; i++) {
        const fx = px + (r(i, 2) - 0.5) * res * 0.34, fy = py + (r(i, 3) - 0.5) * res * 0.34;
        ellipse(ctx, fx + res * 0.012, fy + res * 0.022, res * 0.03, res * 0.026, 0, 'rgba(10,30,5,.4)');
        ellipse(ctx, fx, fy, res * 0.03, res * 0.028, 0, col);
        ellipse(ctx, fx, fy, res * 0.011, res * 0.011, 0, '#d98a1f');
      }
    } else if ((c === 'g' && h > 0.86) || (c === 'G' && h > 0.93)) {
      ctx.strokeStyle = 'rgba(146,180,90,.9)'; ctx.lineWidth = Math.max(0.8, res * 0.024); ctx.lineCap = 'round';
      for (let i = 0; i < 6; i++) { ctx.beginPath(); ctx.moveTo(px, py); ctx.quadraticCurveTo(px + (i - 2.5) * res * 0.02, py - res * 0.09, px + (i - 2.5) * res * 0.055, py - res * (0.08 + r(i, 1) * 0.09)); ctx.stroke(); }
    } else if ((c === 'g' || c === 'e' || c === 'p' || c === 'r' || c === 's' || c === 'a') && h > 0.62 && h < (c === 'r' ? 0.8 : 0.66)) {
      for (let i = 0; i < 3; i++) {
        const rr = res * (0.03 + r(i, 4) * (c === 'r' ? 0.09 : 0.05)) * (i ? 0.65 : 1), fx = px + (i ? (r(i, 5) - 0.5) * res * 0.35 : 0), fy = py + (i ? (r(i, 6) - 0.5) * res * 0.3 : 0);
        ellipse(ctx, fx + rr * 0.35, fy + rr * 0.5, rr, rr * 0.75, r(i, 7), 'rgba(0,0,0,.32)');
        ellipse(ctx, fx, fy, rr, rr * 0.75, r(i, 7), c === 's' ? '#c9ab80' : '#8f8a80');
        ellipse(ctx, fx - rr * 0.25, fy - rr * 0.25, rr * 0.5, rr * 0.3, r(i, 7), 'rgba(255,255,255,.28)');
      }
    } else if (c === 'f' && h < 0.05) {
      for (let i = 0; i < 3; i++) {
        const fx = px + (r(i, 8) - 0.5) * res * 0.25, fy = py + (r(i, 9) - 0.5) * res * 0.25, rr = res * (0.035 + r(i, 10) * 0.03);
        ellipse(ctx, fx + rr * 0.4, fy + rr * 0.6, rr, rr * 0.8, 0, 'rgba(0,0,0,.35)');
        ellipse(ctx, fx, fy, rr, rr * 0.85, 0, r(0, 11) < 0.5 ? '#b5452f' : '#c9a878');
        ellipse(ctx, fx - rr * 0.3, fy - rr * 0.3, rr * 0.22, rr * 0.2, 0, '#f4ead4');
      }
    } else if ((c === 'm' && h < 0.14) || (c === 'w' && h < 0.035)) {
      for (let i = 0; i < 2; i++) {
        const fx = px + i * res * 0.2, fy = py + i * res * 0.12, rr = res * (i ? 0.08 : 0.13), a = r(i, 12) * TAU;
        ctx.fillStyle = 'rgba(0,0,0,.25)'; ctx.beginPath(); ctx.ellipse(fx + res * 0.02, fy + res * 0.035, rr, rr * 0.9, 0, 0, TAU); ctx.fill();
        ctx.fillStyle = '#5f8a44'; ctx.beginPath(); ctx.moveTo(fx, fy); ctx.arc(fx, fy, rr, a + 0.35, a + TAU - 0.1); ctx.fill();
        ctx.strokeStyle = 'rgba(200,230,140,.45)'; ctx.lineWidth = Math.max(0.7, res * 0.012); ctx.stroke();
        if (!i && r(1, 13) < 0.4) { ellipse(ctx, fx, fy, rr * 0.35, rr * 0.35, 0, '#f0d7e6'); ellipse(ctx, fx, fy, rr * 0.12, rr * 0.12, 0, '#e8b93a'); }
      }
    } else if (c === 'c' && h < 0.05) {
      for (let i = 0; i < 14; i++) ellipse(ctx, px + (r(i, 14) - 0.5) * res * 0.6, py + (r(i, 15) - 0.5) * res * 0.5, res * (0.02 + r(i, 16) * 0.04), res * 0.025, r(i, 17) * 3, 'rgba(88,112,52,.38)');
    }
  });
}

function carpetEdge(ctx, x, y, res, ch, same) {
  const gold = rgb(TERRAIN[ch].c[2]), px = x * res, py = y * res;
  for (const [dx, dy] of N4) {
    if (same(dx, dy)) continue;
    const band = (off, w, color) => {
      ctx.fillStyle = color;
      if (dy) ctx.fillRect(px, dy < 0 ? py + off : py + res - off - w, res, w);
      else ctx.fillRect(dx < 0 ? px + off : px + res - off - w, py, w, res);
    };
    band(0, res * 0.05, 'rgba(0,0,0,.45)');
    band(res * 0.08, res * 0.07, css(gold, 0.95));
    band(res * 0.2, res * 0.022, css(gold, 0.75));
  }
}

function wallShadows(ctx, each, at, res) {
  const grad = (x, y, w, h, x1, y1, x2, y2, a) => {
    const g = ctx.createLinearGradient(x1, y1, x2, y2);
    g.addColorStop(0, `rgba(5,4,8,${a})`); g.addColorStop(1, 'rgba(5,4,8,0)');
    ctx.fillStyle = g; ctx.fillRect(x, y, w, h);
  };
  each((x, y) => {
    const c = at(x, y);
    if (isVoid(c) || WALLS.has(c)) return;
    const px = x * res, py = y * res;
    const n = WALLS.has(at(x, y - 1)), w = WALLS.has(at(x - 1, y)), e = WALLS.has(at(x + 1, y)), s = WALLS.has(at(x, y + 1));
    if (n) grad(px, py, res, res * 0.55, px, py, px, py + res * 0.55, 0.52);
    if (w) grad(px, py, res * 0.42, res, px, py, px + res * 0.42, py, 0.42);
    if (e) grad(px + res * 0.8, py, res * 0.2, res, px + res, py, px + res * 0.8, py, 0.25);
    if (s) grad(px, py + res * 0.82, res, res * 0.18, px, py + res, px, py + res * 0.82, 0.22);
    if (!n && !w && WALLS.has(at(x - 1, y - 1))) { ctx.save(); ctx.beginPath(); ctx.rect(px, py, res, res); ctx.clip(); radial(ctx, px, py, res * 0.45, 'rgba(5,4,8,.42)'); ctx.restore(); }
  });
}

function wall(ctx, x, y, res, ch, at, pat) {
  const px = x * res, py = y * res;
  const tex = ch === 'F' ? (N4.map(([dx, dy]) => at(x + dx, y + dy)).find((n) => WALLS.has(n) && n !== 'F') || '#') : ch;
  const open = (dx, dy) => !connects(at(x + dx, y + dy));
  const front = open(0, 1) && !isVoid(at(x, y + 1));
  ctx.fillStyle = pat(ctx, tex);
  ctx.fillRect(px, py, res, res);
  const interior = !N8.some(([dx, dy]) => { const n = at(x + dx, y + dy); return !isVoid(n) && !WALLS.has(n); });
  ctx.fillStyle = interior ? 'rgba(0,0,0,.42)' : 'rgba(255,245,225,.07)';
  ctx.fillRect(px, py, res, res);
  const fh = res * 0.32;
  if (front) {
    ctx.fillStyle = 'rgba(6,4,6,.52)'; ctx.fillRect(px, py + res - fh, res, fh);
    const g = ctx.createLinearGradient(0, py + res - fh, 0, py + res);
    g.addColorStop(0, 'rgba(0,0,0,0)'); g.addColorStop(1, 'rgba(0,0,0,.4)');
    ctx.fillStyle = g; ctx.fillRect(px, py + res - fh, res, fh);
    ctx.fillStyle = 'rgba(255,240,215,.34)'; ctx.fillRect(px, py + res - fh - res * 0.02, res, res * 0.045);
  }
  const lw = Math.max(1.2, res * 0.06), hl = Math.max(1, res * 0.04);
  ctx.fillStyle = 'rgba(12,9,8,.88)';
  if (open(0, -1)) ctx.fillRect(px, py, res, lw);
  if (open(-1, 0)) ctx.fillRect(px, py, lw, res);
  if (open(1, 0)) ctx.fillRect(px + res - lw, py, lw, res);
  if (open(0, 1)) ctx.fillRect(px, py + res - lw * 0.8, res, lw * 0.8);
  ctx.fillStyle = 'rgba(255,240,215,.2)';
  const hh = front ? res - fh : res - lw;
  if (open(0, -1)) ctx.fillRect(px + (open(-1, 0) ? lw : 0), py + lw, res - (open(-1, 0) ? lw : 0) - (open(1, 0) ? lw : 0), hl);
  if (open(-1, 0)) ctx.fillRect(px + lw, py + (open(0, -1) ? lw : 0), hl, hh - (open(0, -1) ? lw : 0));
  if (ch === 'F') {
    const horiz = connects(at(x - 1, y)) || connects(at(x + 1, y));
    ctx.save(); ctx.translate(px + res / 2, py + res / 2); if (!horiz) ctx.rotate(Math.PI / 2);
    const w = res * 0.78, h = res * 0.26, oy = horiz && front ? res * 0.18 : 0;
    ctx.fillStyle = '#2a211a'; ctx.fillRect(-w / 2 - res * 0.04, oy - h / 2 - res * 0.04, w + res * 0.08, h + res * 0.08);
    const g = ctx.createLinearGradient(-w / 2, -h, w / 2, h);
    g.addColorStop(0, '#d8f0f8'); g.addColorStop(0.45, '#8fc3d6'); g.addColorStop(0.55, '#c4e6f2'); g.addColorStop(1, '#5d93ac');
    ctx.fillStyle = g; ctx.fillRect(-w / 2, oy - h / 2, w, h);
    ctx.fillStyle = '#4a3a2a'; ctx.fillRect(-res * 0.02, oy - h / 2, res * 0.04, h);
    ctx.restore();
  }
}

function door(ctx, x, y, res, ch, at) {
  const horiz = connects(at(x - 1, y)) || connects(at(x + 1, y)) || !(connects(at(x, y - 1)) || connects(at(x, y + 1)));
  const s = res, t = TERRAIN[ch];
  ctx.save();
  ctx.translate((x + 0.5) * s, (y + 0.5) * s);
  if (!horiz) ctx.rotate(Math.PI / 2);
  const post = (px) => {
    ctx.fillStyle = 'rgba(0,0,0,.35)'; ctx.fillRect(px - s * 0.07, -s * 0.18, s * 0.17, s * 0.43);
    ctx.fillStyle = '#6b665e'; ctx.fillRect(px - s * 0.085, -s * 0.22, s * 0.17, s * 0.42);
    ctx.strokeStyle = '#17120e'; ctx.lineWidth = Math.max(1, s * 0.035); ctx.strokeRect(px - s * 0.085, -s * 0.22, s * 0.17, s * 0.42);
    ctx.fillStyle = 'rgba(255,240,215,.25)'; ctx.fillRect(px - s * 0.06, -s * 0.19, s * 0.12, s * 0.06);
  };
  const leaf = (len, thick) => {
    ctx.fillStyle = t.c[0]; ctx.fillRect(0, -thick / 2, len, thick);
    ctx.fillStyle = 'rgba(255,225,180,.22)'; ctx.fillRect(0, -thick / 2, len, thick * 0.3);
    ctx.fillStyle = 'rgba(0,0,0,.28)'; ctx.fillRect(0, thick * 0.18, len, thick * 0.32);
    ctx.fillStyle = t.c[1];
    for (let i = 1; i < 5; i++) ctx.fillRect(len * i / 5, -thick / 2, Math.max(1, s * 0.016), thick);
    ctx.fillStyle = '#3b3f43';
    for (const k of [0.1, 0.82]) ctx.fillRect(len * k, -thick / 2, len * 0.08, thick);
    ctx.strokeStyle = '#1a0f07'; ctx.lineWidth = Math.max(1, s * 0.035); ctx.strokeRect(0, -thick / 2, len, thick);
  };
  if (ch === 'O') {
    ctx.fillStyle = 'rgba(0,0,0,.22)'; ctx.fillRect(-s * 0.42, -s * 0.06, s * 0.84, s * 0.12);
    ctx.setLineDash([s * 0.05, s * 0.05]); ctx.strokeStyle = 'rgba(255,235,200,.45)'; ctx.lineWidth = Math.max(1, s * 0.018);
    ctx.beginPath(); ctx.arc(-s * 0.42, 0, s * 0.72, 0, Math.PI / 2); ctx.stroke(); ctx.setLineDash([]);
    ctx.save(); ctx.translate(-s * 0.36, 0); ctx.rotate(Math.PI / 2 - 0.12);
    ctx.fillStyle = 'rgba(0,0,0,.3)'; ctx.fillRect(s * 0.04, -s * 0.14, s * 0.74, s * 0.18);
    leaf(s * 0.74, s * 0.17); ctx.restore();
  } else {
    ctx.fillStyle = 'rgba(0,0,0,.34)'; ctx.fillRect(-s * 0.4, -s * 0.05, s * 0.84, s * 0.32);
    ctx.save(); ctx.translate(-s * 0.43, 0); leaf(s * 0.86, s * 0.3); ctx.restore();
    if (ch === 'D') ellipse(ctx, s * 0.2, s * 0.02, s * 0.045, s * 0.045, 0, t.c[2]);
    else {
      ctx.strokeStyle = '#8b7326'; ctx.lineWidth = s * 0.045;
      ctx.beginPath(); ctx.arc(0, -s * 0.05, s * 0.09, Math.PI, 0); ctx.stroke();
      ctx.fillStyle = t.c[2]; ctx.fillRect(-s * 0.13, -s * 0.05, s * 0.26, s * 0.2);
      ctx.strokeStyle = '#2b2008'; ctx.lineWidth = Math.max(1, s * 0.025); ctx.strokeRect(-s * 0.13, -s * 0.05, s * 0.26, s * 0.2);
      ellipse(ctx, 0, s * 0.035, s * 0.028, s * 0.028, 0, '#2b2008'); ctx.fillStyle = '#2b2008'; ctx.fillRect(-s * 0.012, s * 0.04, s * 0.024, s * 0.07);
    }
  }
  post(-s * 0.43); post(s * 0.43);
  ctx.restore();
}

function stairs(ctx, x, y, res, at) {
  const vert = at(x - 1, y) === 'S' || at(x + 1, y) === 'S' || !(at(x, y - 1) === 'S' || at(x, y + 1) === 'S');
  ctx.save();
  ctx.translate((x + 0.5) * res, (y + 0.5) * res);
  if (!vert) ctx.rotate(-Math.PI / 2);
  const s = res, n = 5, c = TERRAIN.S.c.map(rgb);
  ctx.fillStyle = 'rgba(0,0,0,.4)'; ctx.fillRect(-s * 0.47, -s * 0.47, s * 0.94, s * 0.94);
  for (let i = 0; i < n; i++) {
    const t = i / (n - 1), inset = s * (0.05 + t * 0.05), h = s * 0.9 / n, yy = -s * 0.45 + i * h;
    ctx.fillStyle = css(mix(c[2], mix(c[1], [0, 0, 0], 0.5), t));
    ctx.fillRect(-s / 2 + inset, yy, s - 2 * inset, h);
    ctx.fillStyle = 'rgba(255,255,255,.28)'; ctx.fillRect(-s / 2 + inset, yy, s - 2 * inset, s * 0.028);
    ctx.fillStyle = 'rgba(0,0,0,.5)'; ctx.fillRect(-s / 2 + inset, yy + h - s * 0.04, s - 2 * inset, s * 0.04);
  }
  ctx.restore();
}

// Baumkronen/Dickicht: vorgerenderte Laubbüschel, die leicht über die Zelle ragen.
const clumps = new Map();
function clump(res, variant, snowy) {
  const key = `${res}|${variant}|${snowy}`;
  let c = clumps.get(key);
  if (c) return c;
  const t = TERRAIN.b.c.map(rgb), rng = seeded(977 + variant * 131);
  const r = res * 0.5, S = Math.ceil(r * 3);
  c = makeCanvas(S, S);
  const ctx = c.getContext('2d'), mid = S / 2;
  const base = variant % 3 === 0 ? t[0] : variant % 3 === 1 ? mix(t[0], t[2], 0.55) : mix(t[0], t[1], 0.4);
  radial(ctx, mid + r * 0.26, mid + r * 0.34, r * 1.15, 'rgba(0,0,0,.52)', 0.45);
  for (let i = 0; i < 54; i++) {
    const a = rng() * TAU, d = Math.sqrt(rng()) * r * 0.9;
    const lx = mid + Math.cos(a) * d, ly = mid + Math.sin(a) * d;
    const light = -((lx - mid) * 0.6 + (ly - mid) * 0.8) / r + (rng() - 0.5) * 0.5;
    let col = tone(base, mix(t[1], [0, 0, 0], 0.25), mix(t[2], [190, 214, 110], 0.4), light * 0.95);
    if (snowy && light > 0.08) col = mix(col, [236, 244, 248], Math.min(0.92, 0.35 + light * 0.9));
    ellipse(ctx, lx, ly, r * 0.2, r * 0.13, rng() * TAU, css(col));
  }
  clumps.set(key, c);
  return c;
}
function canopy(ctx, x, y, res, at) {
  let snowy = false;                             // Dickicht im Schnee trägt Schnee
  for (let j = -4; j <= 4 && !snowy; j += 2) for (let i = -4; i <= 4; i += 2) if (at(x + i, y + j) === 'n' || at(x + i + 1, y + j + 1) === 'n') { snowy = true; break; }
  const inner = N4.every(([dx, dy]) => at(x + dx, y + dy) === 'b');
  const rng = seeded((Math.imul(x + 101, 73856093) ^ Math.imul(y + 303, 19349663)) >>> 0);
  const count = inner ? 2 : 3;
  for (let k = 0; k < count; k++) {
    const cx = (x + 0.5 + (rng() - 0.5) * 0.62) * res, cy = (y + 0.5 + (rng() - 0.5) * 0.62) * res;
    const img = clump(res, (rng() * 9) | 0, snowy);
    const size = img.width * (0.62 + rng() * 0.42);
    ctx.drawImage(img, cx - size / 2, cy - size / 2, size, size);
  }
}

function glow(ctx, each, fl, res) {
  ctx.save();
  ctx.globalCompositeOperation = 'lighter';
  each((x, y) => {
    const c = fl(x, y), t = TERRAIN[c];
    if (!t?.glow) return;
    const rim = N4.some(([dx, dy]) => fl(x + dx, y + dy) !== c);
    if (!rim && (x + y) % 2) return;
    const col = rgb(t.glow);
    radial(ctx, (x + 0.5) * res, (y + 0.5) * res, res * (rim ? 1.15 : 0.85), css(col, c === 'N' ? 0.05 : 0.13));
  });
  ctx.restore();
}

const swatches = new Map();
/** Kleine Vorschau eines Geländes (für Malpaletten). */
export function terrainSwatch(ch, size = 48) {
  const key = ch + size;
  let c = swatches.get(key);
  if (!c) {
    c = makeCanvas(size, size);
    const ctx = c.getContext('2d');
    if (isVoid(ch)) { ctx.fillStyle = TERRAIN['.'].c[0]; ctx.fillRect(0, 0, size, size); }
    else {
      const floor = TERRAIN[ch].tex === 'wall' || connects(ch) ? 'c' : ch;
      const mid = connects(ch) ? (WALLS.has(ch) ? ch.repeat(3) : `#${ch}#`) : ch.repeat(3);
      paintTerrain(ctx, [floor.repeat(3), mid, floor.repeat(3)], 1, 1, 1, 1, size);
    }
    swatches.set(key, c);
  }
  return c;
}
