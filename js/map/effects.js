// Tönungen, Lichtschein, Wetter und Ping.
import { TERRAIN } from '../data/terrain.js';
import { makeCanvas, rgb, mix, css, hash2, vnoise } from './textures.js';

/** Umgebungslicht je Tönung (wird multipliziert); null = volles Tageslicht. */
export const TINTS = {
  day: null, dusk: [208, 164, 156], night: [78, 98, 158], cave: [142, 134, 140],
  blood: [222, 98, 90], toxic: [164, 208, 138], neon: [156, 134, 214],
};
const TAU = Math.PI * 2;

/** Sichtpolygon einer Lichtquelle in Zellkoordinaten; blockierendes Gelände wirft Schatten. */
export function lightPolygon(rows, x, y, radius, rays = 220) {
  const h = rows.length, w = rows[0]?.length || 0;
  const inVoid = rows[Math.floor(y)]?.[Math.floor(x)] === '.';   // Bildkarten bestehen nur aus Leere
  const blocks = (i, j) => i < 0 || j < 0 || i >= w || j >= h || !!TERRAIN[rows[j][i]]?.blocks || (!inVoid && rows[j][i] === '.');
  const out = [], faces = new Set();
  const startBlocked = blocks(Math.floor(x), Math.floor(y));
  for (let r = 0; r < rays; r++) {
    const a = (r / rays) * TAU, dx = Math.cos(a), dy = Math.sin(a);
    let i = Math.floor(x), j = Math.floor(y), t = radius;
    const sx = dx > 0 ? 1 : -1, sy = dy > 0 ? 1 : -1;
    const tdx = Math.abs(1 / (dx || 1e-9)), tdy = Math.abs(1 / (dy || 1e-9));
    let tx = (dx > 0 ? i + 1 - x : x - i) * tdx, ty = (dy > 0 ? j + 1 - y : y - j) * tdy;
    while (!startBlocked) {
      let d;
      if (tx < ty) { d = tx; tx += tdx; i += sx; } else { d = ty; ty += tdy; j += sy; }
      if (d >= radius) break;
      if (blocks(i, j)) {
        const inside = i >= 0 && j >= 0 && i < w && j < h;
        // Organische Hindernisse leicht anleuchten, gebaute Mauern als ganze Zelle
        if (inside && !TERRAIN[rows[j][i]].soft) { t = d + 0.02; faces.add(j * w + i); } else t = Math.min(radius, d + 0.6);
        break;
      }
    }
    out.push(x + dx * t, y + dy * t);
  }
  // Getroffene Mauerzellen ganz beleuchten
  out.faces = [...faces].flatMap((k) => [k % w, Math.floor(k / w)]);
  return out;
}

/**
 * Berechnet Lichtkarten in Weltkoordinaten (nur bei Änderungen nötig).
 * lights: [{ x, y, r, color, poly?, terrain? }] in Zellen. Liefert { shade: Canvas|null (multiplizieren), glow: Canvas|null (addieren) }.
 */
export function buildLightmaps({ tint, lights, map }) {
  const amb = TINTS[tint] ?? null;
  const k = Math.max(10, Math.min(32, Math.floor(1800 / Math.max(map.w, map.h))));
  const make = () => {
    const c = makeCanvas(map.w * k, map.h * k), g = c.getContext('2d');
    return { c, g };
  };
  let shade = null, glow = null;
  if (amb) {
    const { c, g: s } = make();
    shade = c;
    s.fillStyle = css(amb); s.fillRect(0, 0, c.width, c.height);
    s.globalCompositeOperation = 'lighter';
    s.setTransform(k, 0, 0, k, 0, 0);
    for (const l of lights) {
      const col = l.color ? mix(rgb(l.color), [255, 232, 196], 0.55) : [255, 226, 184];
      s.save();
      if (l.poly) clipPoly(s, l.poly);
      const g = s.createRadialGradient(l.x, l.y, 0, l.x, l.y, l.r);
      g.addColorStop(0, css(col, 0.82)); g.addColorStop(0.45, css(col, 0.6)); g.addColorStop(0.75, css(col, 0.28)); g.addColorStop(1, css(col, 0));
      s.fillStyle = g; s.fillRect(l.x - l.r, l.y - l.r, l.r * 2, l.r * 2);
      s.restore();
    }
  }
  const warm = lights.filter((l) => amb || !l.terrain);       // Warmer Schein um die Quellen
  if (warm.length) {
    const { c, g: s } = make();
    glow = c;
    s.setTransform(k, 0, 0, k, 0, 0);
    s.globalCompositeOperation = 'lighter';
    for (const l of warm) {
      const col = l.color ? mix(rgb(l.color), [255, 170, 80], 0.3) : [255, 164, 72];
      const r = l.r * 0.55;
      s.save();
      if (l.poly) clipPoly(s, l.poly);
      const g = s.createRadialGradient(l.x, l.y, 0, l.x, l.y, r);
      g.addColorStop(0, css(col, amb ? (l.terrain ? 0.06 : 0.14) : 0.08)); g.addColorStop(1, css(col, 0));
      s.fillStyle = g; s.fillRect(l.x - r, l.y - r, r * 2, r * 2);
      s.restore();
    }
  }
  return { shade, glow };
}

/** Legt die Lichtkarten über die Karte. view: { k, ox, oy } (Gerätepixel = Zelle*k + o). */
export function drawLighting(ctx, maps, view, map) {
  const { k, ox, oy } = view;
  ctx.save();
  ctx.setTransform(k, 0, 0, k, ox, oy);
  if (maps.shade) { ctx.globalCompositeOperation = 'multiply'; ctx.drawImage(maps.shade, 0, 0, map.w, map.h); }
  if (maps.glow) { ctx.globalCompositeOperation = 'lighter'; ctx.drawImage(maps.glow, 0, 0, map.w, map.h); }
  ctx.restore();
}
function clipPoly(ctx, p) {
  ctx.beginPath(); ctx.moveTo(p[0], p[1]);
  for (let i = 2; i < p.length; i += 2) ctx.lineTo(p[i], p[i + 1]);
  ctx.closePath();
  const f = p.faces || [];
  for (let i = 0; i < f.length; i += 2) ctx.rect(f[i], f[i + 1], 1, 1);
  ctx.clip();
}

/* ---------- Wetter (Bildschirmkoordinaten, rein zeitabhängig) ---------- */
let mist = null;
function mistSprite() {
  if (mist) return mist;
  const S = 256;
  mist = makeCanvas(S, S);
  const c = mist.getContext('2d'), img = c.createImageData(S, S), d = img.data;
  for (let y = 0, i = 0; y < S; y++) for (let x = 0; x < S; x++, i += 4) {
    const r = Math.hypot(x - S / 2, y - S / 2) / (S / 2);
    const n = vnoise(x / 34, y / 34, 7) * 0.65 + vnoise(x / 13, y / 13, 9) * 0.35;
    d[i] = 214; d[i + 1] = 224; d[i + 2] = 228;
    d[i + 3] = Math.max(0, 1 - r * r) * Math.max(0, n - 0.18) * 330;
  }
  c.putImageData(img, 0, 0);
  return mist;
}
const wrapv = (v, n) => ((v % n) + n) % n;

/** Zeichnet Wetter über eine Fläche von W×H Pixeln; `t` in Millisekunden, `u` = Pixelverhältnis. */
export function drawWeather(ctx, type, W, H, t, u = 1) {
  if (!type || type === 'none') return;
  const s = t / 1000, w = W / u, h = H / u, area = w * h;
  const r = (i, k) => hash2(i, k, 911);
  ctx.save();
  ctx.setTransform(u, 0, 0, u, 0, 0);
  if (type === 'rain' || type === 'storm') {
    const storm = type === 'storm';
    ctx.fillStyle = storm ? 'rgba(14,24,48,.26)' : 'rgba(30,48,76,.12)';
    ctx.fillRect(0, 0, w, h);
    const n = Math.min(1100, Math.round(area / (storm ? 1500 : 3000)));
    const slant = storm ? 0.38 : 0.14;
    ctx.lineCap = 'round';
    for (let pass = 0; pass < 2; pass++) {
      ctx.strokeStyle = pass ? 'rgba(206,226,255,.5)' : 'rgba(170,196,235,.26)';
      ctx.lineWidth = pass ? 1.3 : 0.9;
      ctx.beginPath();
      for (let i = pass; i < n; i += 2) {
        const sp = (storm ? 1050 : 720) * (pass ? 1 : 0.7) * (0.8 + r(i, 1) * 0.4), len = (storm ? 26 : 18) * (pass ? 1 : 0.65);
        const y = wrapv(r(i, 2) * (h + 60) + s * sp, h + 60) - 30;
        const x = wrapv(r(i, 3) * (w + 200) + s * sp * slant, w + 200) - 100;
        ctx.moveTo(x, y); ctx.lineTo(x - len * slant, y - len);
      }
      ctx.stroke();
    }
    if (storm) {
      const slot = Math.floor(s / 3.5), phase = s - slot * 3.5 - r(slot, 9) * 2.5;
      if (r(slot, 8) < 0.6 && phase > 0 && phase < 0.55) {
        const a = phase < 0.08 ? 0.5 : phase < 0.14 ? 0.08 : phase < 0.2 ? 0.36 : Math.max(0, 0.55 - phase) * 0.6;
        ctx.fillStyle = `rgba(222,232,255,${a})`; ctx.fillRect(0, 0, w, h);
      }
    }
  } else if (type === 'snow') {
    const n = Math.min(800, Math.round(area / 3200));
    for (let i = 0; i < n; i++) {
      const depth = 0.35 + r(i, 1) * 0.65;
      const y = wrapv(r(i, 2) * (h + 20) + s * (24 + depth * 46), h + 20) - 10;
      const x = wrapv(r(i, 3) * (w + 40) + s * 14 * depth + Math.sin(s * (0.6 + r(i, 4)) + i) * 14, w + 40) - 20;
      ctx.fillStyle = `rgba(244,250,255,${0.35 + depth * 0.55})`;
      ctx.beginPath(); ctx.arc(x, y, 0.8 + depth * depth * 2.4, 0, TAU); ctx.fill();
    }
  } else if (type === 'fog') {
    ctx.fillStyle = 'rgba(196,210,214,.1)'; ctx.fillRect(0, 0, w, h);
    const img = mistSprite();
    const size = Math.max(320, Math.min(w, h) * 0.75);
    const n = Math.min(40, Math.ceil(area / (size * size * 0.22)) + 4);
    ctx.globalAlpha = 0.26;
    for (let i = 0; i < n; i++) {
      const sz = size * (0.7 + r(i, 1) * 0.8);
      const x = wrapv(r(i, 2) * (w + sz) + s * (6 + r(i, 3) * 16) * (i % 3 ? 1 : -1), w + sz) - sz;
      const y = r(i, 4) * (h + sz * 0.5) - sz * 0.6 + Math.sin(s * 0.11 + i) * 30;
      ctx.drawImage(img, x, y, sz, sz * 0.7);
    }
  } else if (type === 'embers') {
    ctx.fillStyle = 'rgba(90,26,4,.08)'; ctx.fillRect(0, 0, w, h);
    ctx.globalCompositeOperation = 'lighter';
    const n = Math.min(320, Math.round(area / 6500));
    for (let i = 0; i < n; i++) {
      const sp = 18 + r(i, 1) * 52;
      const y = h + 10 - wrapv(r(i, 2) * (h + 20) + s * sp, h + 20);
      const x = wrapv(r(i, 3) * w + Math.sin(s * (0.7 + r(i, 4)) + i) * 22 + s * 9, w);
      const fl = 0.55 + 0.45 * Math.sin(s * 9 * r(i, 5) + i), rad = 0.8 + r(i, 6) * 1.8;
      ctx.fillStyle = `rgba(255,110,30,${0.16 * fl})`; ctx.beginPath(); ctx.arc(x, y, rad * 3.4, 0, TAU); ctx.fill();
      ctx.fillStyle = `rgba(255,${170 + (r(i, 7) * 70) | 0},80,${0.95 * fl})`; ctx.beginPath(); ctx.arc(x, y, rad, 0, TAU); ctx.fill();
    }
  } else if (type === 'leaves') {
    const n = Math.min(110, Math.round(area / 15000));
    const cols = ['#c8641f', '#d99a2b', '#9b3f1c', '#8a6b24', '#b9502a'];
    for (let i = 0; i < n; i++) {
      const depth = 0.5 + r(i, 1) * 0.5;
      const y = wrapv(r(i, 2) * (h + 40) + s * (18 + 34 * depth), h + 40) - 20;
      const x = wrapv(r(i, 3) * (w + 80) + s * (30 + 40 * depth) + Math.sin(s * (0.8 + r(i, 4)) + i) * 30, w + 80) - 40;
      const a = s * (0.6 + r(i, 5) * 1.6) * (r(i, 6) < 0.5 ? 1 : -1) + i, size = 4 + depth * 5;
      ctx.save(); ctx.translate(x, y); ctx.rotate(a); ctx.scale(1, 0.35 + 0.65 * Math.abs(Math.sin(s * 1.7 + i)));
      ctx.fillStyle = cols[i % cols.length];
      ctx.beginPath(); ctx.moveTo(-size, 0); ctx.quadraticCurveTo(0, -size * 0.85, size, 0); ctx.quadraticCurveTo(0, size * 0.85, -size, 0); ctx.fill();
      ctx.strokeStyle = 'rgba(50,20,0,.55)'; ctx.lineWidth = 0.8; ctx.beginPath(); ctx.moveTo(-size * 1.3, 0); ctx.lineTo(size * 0.8, 0); ctx.stroke();
      ctx.restore();
    }
  } else if (type === 'stars') {
    ctx.globalCompositeOperation = 'lighter';
    const n = Math.min(420, Math.round(area / 4200));
    for (let i = 0; i < n; i++) {
      const x = r(i, 1) * w, y = r(i, 2) * h, tw = 0.35 + 0.65 * Math.abs(Math.sin(s * (0.4 + r(i, 3) * 1.4) + r(i, 4) * TAU));
      const rad = 0.5 + r(i, 5) ** 3 * 1.7;
      ctx.fillStyle = `rgba(${r(i, 6) < 0.3 ? '255,226,190' : '196,214,255'},${0.75 * tw})`;
      ctx.beginPath(); ctx.arc(x, y, rad, 0, TAU); ctx.fill();
      if (rad > 1.6) { ctx.fillRect(x - rad * 3 * tw, y - 0.4, rad * 6 * tw, 0.8); ctx.fillRect(x - 0.4, y - rad * 3 * tw, 0.8, rad * 6 * tw); }
    }
  }
  ctx.restore();
}

export const PING_MS = 2600;
/** Ping bei Bildschirmpunkt (x,y) in CSS-Pixeln; außerhalb der Fläche erscheint ein Pfeil am Rand. */
export function drawPing(ctx, { x, y, age, color, name }, W, H, u = 1) {
  if (age > PING_MS) return;
  const fade = Math.min(1, (PING_MS - age) / 500);
  ctx.save();
  ctx.setTransform(u, 0, 0, u, 0, 0);
  ctx.globalAlpha = fade;
  const w = W / u, h = H / u, pad = 26;
  const off = x < 0 || y < 0 || x > w || y > h;
  const px = Math.max(pad, Math.min(w - pad, x)), py = Math.max(pad, Math.min(h - pad, y));
  if (off) {
    const a = Math.atan2(y - py, x - px);
    ctx.translate(px, py); ctx.rotate(a);
    ctx.fillStyle = color; ctx.strokeStyle = 'rgba(0,0,0,.6)'; ctx.lineWidth = 2;
    ctx.beginPath(); ctx.moveTo(18, 0); ctx.lineTo(-6, -11); ctx.lineTo(-1, 0); ctx.lineTo(-6, 11); ctx.closePath(); ctx.stroke(); ctx.fill();
    ctx.rotate(-a); ctx.translate(-px, -py);
  } else {
    for (let i = 0; i < 3; i++) {
      const p = ((age - i * 280) % 1100) / 1100;
      if (age < i * 280) continue;
      for (const [lw, col] of [[5.5, 'rgba(0,0,0,.4)'], [3, color]]) {
        ctx.strokeStyle = col; ctx.lineWidth = lw * (1 - p * 0.6); ctx.globalAlpha = fade * (1 - p);
        ctx.beginPath(); ctx.arc(px, py, 6 + p * 42, 0, TAU); ctx.stroke();
      }
    }
    ctx.globalAlpha = fade;
    ctx.fillStyle = color; ctx.strokeStyle = '#fff'; ctx.lineWidth = 2;
    ctx.beginPath(); ctx.arc(px, py, 5, 0, TAU); ctx.fill(); ctx.stroke();
  }
  if (name) {
    ctx.font = '700 13px "Barlow Semi Condensed", system-ui, sans-serif';
    ctx.textAlign = 'center'; ctx.textBaseline = 'middle'; ctx.lineJoin = 'round';
    const ty = py < 46 ? py + 26 : py - 24;
    ctx.lineWidth = 4; ctx.strokeStyle = 'rgba(8,12,14,.85)'; ctx.strokeText(name, px, ty);
    ctx.fillStyle = '#fff'; ctx.fillText(name, px, ty);
  }
  ctx.restore();
}
