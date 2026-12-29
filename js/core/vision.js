// Sichtlinien, Aufdecken und Laufwege auf dem Zellraster. Positionen sind Zellkoordinaten (float).
import { TERRAIN, isBlocking, isWalkable } from '../data/terrain.js';
import { own, fitRows } from './state.js';

export const SIGHT = 8; // Sichtweite einer Figur ohne eigene Angabe (Zellen)
const EPS = 1e-9;

/**
 * Besucht der Reihe nach jede Zelle, die die Strecke schneidet. Geht sie genau durch eine Ecke, entscheidet
 * corner(ax, ay, bx, by) über die beiden Nachbarzellen. false = abgebrochen.
 */
function line(x0, y0, x1, y1, visit, corner) {
  let x = Math.floor(x0), y = Math.floor(y0);
  const ex = Math.floor(x1), ey = Math.floor(y1);
  const dx = x1 - x0, dy = y1 - y0, sx = Math.sign(dx), sy = Math.sign(dy);
  const stepX = dx ? Math.abs(1 / dx) : Infinity, stepY = dy ? Math.abs(1 / dy) : Infinity;
  let tx = dx ? (sx > 0 ? x + 1 - x0 : x0 - x) * stepX : Infinity;
  let ty = dy ? (sy > 0 ? y + 1 - y0 : y0 - y) * stepY : Infinity;
  if (!visit(x, y)) return false;
  for (let i = 0; i < 1000; i++) {
    if ((x === ex && y === ey) || Math.min(tx, ty) > 1 + EPS) return true;
    if (Math.abs(tx - ty) < EPS) {
      if (!corner(x + sx, y, x, y + sy)) return false;
      x += sx; y += sy; tx += stepX; ty += stepY;
    } else if (tx < ty) { x += sx; tx += stepX; } else { y += sy; ty += stepY; }
    if (!visit(x, y)) return false;
  }
  return false;
}

/** Alle von (x, y) aus sichtbaren Zellen als Index y*w+x. Mauern stoppen den Blick, sind aber selbst sichtbar. */
export function visibleCells(scene, x, y, radius) {
  const out = new Set();
  const { w, h } = scene;
  if (![x, y, radius].every(Number.isFinite) || radius < 0 || x < 0 || y < 0 || x > w || y > h) return out;
  const r = Math.min(radius, 120);
  const ox = Math.min(w - 1, Math.floor(x)), oy = Math.min(h - 1, Math.floor(y));
  const px = Math.min(x, w - EPS * 10), py = Math.min(y, h - EPS * 10);
  const blocks = (cx, cy) => isBlocking(scene.rows[cy]?.[cx]);
  const corner = (ax, ay, bx, by) => !blocks(ax, ay) || !blocks(bx, by);
  for (let cy = Math.max(0, Math.floor(py - r)); cy <= Math.min(h - 1, Math.floor(py + r)); cy++) {
    for (let cx = Math.max(0, Math.floor(px - r)); cx <= Math.min(w - 1, Math.floor(px + r)); cx++) {
      if (Math.hypot(cx + 0.5 - px, cy + 0.5 - py) > r + 0.5) continue;
      const open = (a, b) => (a === cx && b === cy) || (a === ox && b === oy) || !blocks(a, b);
      // Bei Mauern zusätzlich die Seitenmitten anpeilen, sonst bleiben schräg gesehene Wände lückenhaft.
      const aim = blocks(cx, cy) ? [[0.5, 0.5], [0.02, 0.5], [0.98, 0.5], [0.5, 0.02], [0.5, 0.98]] : [[0.5, 0.5]];
      if (aim.some(([u, v]) => line(px, py, cx + u, cy + v, open, corner))) out.add(cy * w + cx);
    }
  }
  out.add(oy * w + ox);
  return out;
}

/** Neue fog.rows: Alles, was Tokens mit PC-Figur sehen, wird aufgedeckt (Entdecktes bleibt). Ohne Änderung dieselbe Referenz. */
export function reveal(scene, state) {
  const { w, h } = scene;
  const old = scene.fog?.rows;
  const rows = old?.length === h && old.every((r) => r.length === w) ? old : fitRows(old, w, h, '0', (c) => c === '1');
  const seen = new Set();
  for (const t of Object.values(scene.tokens || {})) {
    if (own(state.chars, t.char)?.kind !== 'pc') continue;
    for (const i of visibleCells(scene, t.x, t.y, Math.max(t.vision || 0, t.light || 0) || SIGHT)) seen.add(i);
  }
  const changed = new Map();
  for (const i of seen) {
    const x = i % w, y = (i - x) / w;
    if (rows[y][x] === '1') continue;
    if (!changed.has(y)) changed.set(y, rows[y].split(''));
    changed.get(y)[x] = '1';
  }
  if (!changed.size) return rows;
  return rows.map((r, y) => (changed.has(y) ? changed.get(y).join('') : r));
}

/** Kommt man in gerader Linie von from nach to ({x,y} oder [x,y])? Die versperrte Startzelle darf man verlassen. */
export function canWalk(scene, from, to) {
  const [x0, y0] = Array.isArray(from) ? from : [from?.x, from?.y];
  const [x1, y1] = Array.isArray(to) ? to : [to?.x, to?.y];
  if (![x0, y0, x1, y1].every(Number.isFinite)) return false;
  if (x1 < 0 || y1 < 0 || x1 >= scene.w || y1 >= scene.h) return false;
  const sx = Math.floor(x0), sy = Math.floor(y0);
  const free = (x, y) => {
    const ch = scene.rows[y]?.[x];
    // Auf Bild-Karten ist leeres Gelände begehbar: Der Boden steckt im Bild.
    return Object.hasOwn(TERRAIN, ch ?? '') && (isWalkable(ch) || (ch === '.' && !!scene.bg?.art));
  };
  return line(x0, y0, x1, y1, (x, y) => (x === sx && y === sy) || free(x, y), (ax, ay, bx, by) => free(ax, ay) || free(bx, by));
}
