// Gemeinsame Helfer des Szenen-Reiters (ui/scenes*.js).
import { useEffect, useRef, useAssets, html } from './common.js';
import { newToken } from '../core/state.js';
import { uid, clamp } from '../core/util.js';
import { TERRAIN, isWalkable } from '../data/terrain.js';

export function loadStyles() {
  const href = new URL('../../css/scenes.css', import.meta.url).href;
  if (!document.querySelector(`link[href="${href}"]`)) document.head.append(Object.assign(document.createElement('link'), { rel: 'stylesheet', href }));
}

/** Bis zu n freie, begehbare Zellmitten rund um (cx, cy). Hintergrundkarten (leeres Gelände) gelten als begehbar. */
export function freeCells(scene, cx, cy, n) {
  const used = new Set(Object.values(scene.tokens || {}).map((t) => `${Math.floor(t.x)},${Math.floor(t.y)}`));
  const x0 = clamp(Math.floor(cx), 0, scene.w - 1), y0 = clamp(Math.floor(cy), 0, scene.h - 1), out = [];
  const ok = (x, y) => x >= 0 && y >= 0 && x < scene.w && y < scene.h && !used.has(`${x},${y}`)
    && (isWalkable(scene.rows[y][x]) || (!!scene.bg?.art && scene.rows[y][x] === '.'));
  for (let r = 0; r < Math.max(scene.w, scene.h) && out.length < n; r++) {
    for (let y = y0 - r; y <= y0 + r && out.length < n; y++) {
      for (let x = x0 - r; x <= x0 + r && out.length < n; x++) {
        if (Math.max(Math.abs(x - x0), Math.abs(y - y0)) === r && ok(x, y)) out.push({ x: x + 0.5, y: y + 0.5 });
      }
    }
  }
  while (out.length < n) out.push({ x: x0 + 0.5, y: y0 + 0.5 });
  return out;
}

export const missingHeroes = (state, scene) => {
  const there = new Set(Object.values(scene?.tokens || {}).map((t) => t.char));
  return Object.values(state.chars).filter((c) => c.kind === 'pc' && !there.has(c.id));
};

/** Neue Figurensteine für alle Helden, die auf der Szene fehlen, rund um pos. */
export function heroTokens(state, scene, pos) {
  const heroes = missingHeroes(state, scene);
  const spots = freeCells(scene, pos.x, pos.y, heroes.length);
  return heroes.map((c, i) => newToken({ id: uid('t'), name: c.name, art: c.art, color: c.color, char: c.id, ...spots[i] }));
}

/** Mitte des sichtbaren Kartenausschnitts in Zellen. */
export function viewCenter(app, scene) {
  const map = app.map;
  if (map?.cv) {
    const r = map.cv.getBoundingClientRect(), p = map.screenToCell(r.left + r.width / 2, r.top + r.height / 2);
    return { x: clamp(p.x, 0, scene.w - 1), y: clamp(p.y, 0, scene.h - 1) };
  }
  return { x: scene.w / 2, y: scene.h / 2 };
}

export function placeHeroes(app, pos) {
  const scene = app.scene;
  const tokens = heroTokens(app.state, scene, pos || viewCenter(app, scene));
  if (tokens.length) app.dispatch('batch', { actions: tokens.map((t) => ({ type: 'set', path: ['scenes', app.sceneId, 'tokens', t.id], value: t })) });
}

/** Winzige Übersicht: ein Pixel je Zelle, Figuren als Punkte. */
export function Thumb({ scene }) {
  const ref = useRef(null);
  useAssets();
  useEffect(() => {
    const cv = ref.current, k = 3;
    cv.width = scene.w * k; cv.height = scene.h * k;
    const g = cv.getContext('2d');
    for (let y = 0; y < scene.h; y++) for (let x = 0; x < scene.w; x++) {
      g.fillStyle = TERRAIN[scene.rows[y]?.[x]]?.c[0] || '#0d1614';
      g.fillRect(x * k, y * k, k, k);
    }
    for (const t of Object.values(scene.tokens)) {
      if (t.layer === 'prop') continue;
      g.fillStyle = t.color || '#fff';
      g.beginPath(); g.arc(t.x * k, t.y * k, k * 0.8 * (t.size || 1), 0, 7); g.fill();
    }
  }, [scene]);
  return html`<canvas class="sc-thumb" ref=${ref} aria-hidden="true"></canvas>`;
}
