// Canvas-Karte: Darstellung und Bedienung (Maus und Touch). Weltkoordinaten sind Zellen.
// Werkzeuge (setTool):
//   select · pan · ping
//   paint  { ch, size, shape: 'brush'|'rect'|'fill' }   (Alt+Klick nimmt Gelände auf → onTool 'pick')
//   fog    { mode: 'reveal'|'hide', size, shape: 'brush'|'rect'|'fill' }
//   stamp  { token: { art, color, name, size, layer, light, … } } → Aktion 'set' auf scenes.<sid>.tokens.<id>
//   draw   { kind: 'free'|'line'|'rect'|'circle'|'text'|'erase', color, width /*1/64 Zelle*/, fill, text }
//   measure{ shape: 'line'|'circle'|'cone'|'square' }
// onTool(info): { type: 'measure', cells, distance, unit } · { type: 'text', x, y } · { type: 'stamp', id, x, y } · { type: 'pick', ch } · { type: 'zoom', scale }
import { TERRAIN } from '../data/terrain.js';
import { clamp, uid } from '../core/util.js';
import { paintTerrain, getTexture, makeCanvas, rgb, mix, css, terrainSwatch } from './textures.js';
import { buildLightmaps, drawLighting, drawWeather, drawPing, lightPolygon, PING_MS } from './effects.js';

export { terrainSwatch };

const N = 8;                          // Zellen pro Geländekachel
const CACHE_PIXELS = 36e6;            // Obergrenze für gecachte Geländepixel
const VOID = '#0b1211';
const FONT = '"Barlow Semi Condensed", system-ui, sans-serif';
const TAU = Math.PI * 2;
const WALL = new Set(['#', 'B', 'T', 'X', 'F']);
const has = (o, k) => Object.prototype.hasOwnProperty.call(o || {}, k);
const ready = (img) => !!img && !('naturalWidth' in img && (!img.complete || !img.naturalWidth));
const hpColor = (f) => (f > 0.6 ? '#6fbf73' : f > 0.3 ? '#e9b949' : '#e5533d');

export class MapEngine {
  constructor(canvas, opts = {}) {
    this.cv = canvas;
    this.ctx = canvas.getContext('2d');
    this.opts = opts;
    this.scene = null;
    this.viewer = { gm: true, me: null, chars: {}, players: {}, system: {}, combat: null, preview: false };
    this.cam = { x: 0, y: 0, s: 48 };
    this.tool = { id: 'select' };
    this.sel = new Set();
    this.chunks = new Map();
    this.base = makeCanvas(1, 1);
    this.dirty = true;
    this.pings = [];
    this.anims = new Map();           // Token-Bewegungen
    this.pending = new Map();         // eigene, noch nicht bestätigte Positionen
    this.preview = null;              // gemalte, noch nicht bestätigte Zellen
    this.sprites = new Map();
    this.polys = new Map();
    this.pointers = new Map();
    this.drag = null;
    this.hover = null;
    this.measure = null;
    this.retries = 0;
    this.cw = 0; this.ch = 0; this.dpr = 1;
    this.needFit = true;
    this.reduced = !!window.matchMedia?.('(prefers-reduced-motion: reduce)').matches;

    canvas.style.touchAction = 'none';
    canvas.style.userSelect = 'none';
    canvas.style.webkitUserSelect = 'none';
    canvas.style.display ||= 'block';
    canvas.style.width ||= '100%';
    canvas.style.height ||= '100%';

    this.listeners = [];
    const on = (el, type, fn, o) => { el.addEventListener(type, fn, o); this.listeners.push([el, type, fn, o]); };
    on(canvas, 'pointerdown', (e) => this.onDown(e));
    on(canvas, 'pointermove', (e) => this.onMove(e));
    on(canvas, 'pointerup', (e) => this.onUp(e));
    on(canvas, 'pointercancel', (e) => this.onUp(e, true));
    on(canvas, 'pointerleave', (e) => { if (!this.pointers.has(e.pointerId)) { this.hover = null; this.request(); } });
    on(canvas, 'wheel', (e) => this.onWheel(e), { passive: false });
    on(canvas, 'contextmenu', (e) => e.preventDefault());
    on(window, 'keydown', (e) => this.onKey(e, true));
    on(window, 'keyup', (e) => this.onKey(e, false));
    this.observer = window.ResizeObserver ? new ResizeObserver(() => this.resize()) : null;
    this.observer?.observe(canvas);
    if (!this.observer) on(window, 'resize', () => this.resize());
    document.fonts?.ready.then(() => !this.dead && this.invalidate());
    this.resize();
  }

  destroy() {
    this.dead = true;
    cancelAnimationFrame(this.raf);
    clearTimeout(this.retryTimer); clearTimeout(this.pressTimer); clearTimeout(this.previewTimer);
    for (const [el, type, fn, o] of this.listeners) el.removeEventListener(type, fn, o);
    this.observer?.disconnect();
    this.chunks.clear(); this.sprites.clear();
  }

  /* ================= Öffentliche Schnittstelle ================= */
  setScene(scene, viewer = {}) {
    const prev = this.scene;
    const roleChanged = viewer.gm !== undefined && viewer.gm !== this.viewer.gm;
    this.viewer = { ...this.viewer, ...viewer };
    this.viewer.chars ||= {}; this.viewer.system ||= {};
    this.scene = scene || null;
    if (!scene) { this.chunks.clear(); this.sel.clear(); this.invalidate(); return; }
    if (!prev || prev.id !== scene.id || prev.w !== scene.w || prev.h !== scene.h) {
      this.chunks.clear(); this.sel.clear(); this.anims.clear(); this.pending.clear(); this.polys.clear();
      this.preview = null; this.measure = null; this.drag = null; this.fog = null; this.gridPath = null; this.lightCache = null;
      if (!prev || prev.id !== scene.id) { this.needFit = true; if (this.cw) this.fit(); }
    } else {
      if (prev.rows !== scene.rows) this.markChanged(prev.rows, scene.rows);
      const now = performance.now();
      for (const [id, t] of Object.entries(scene.tokens || {})) {
        const old = prev.tokens?.[id];
        const mine = this.pending.get(id);
        if (!old || (old.x === t.x && old.y === t.y)) { if (mine && Math.hypot(t.x - mine.x, t.y - mine.y) < 0.01) this.pending.delete(id); continue; }
        const from = mine || this.posOf({ ...old, id }, now);
        this.pending.delete(id);
        if (Math.hypot(from.x - t.x, from.y - t.y) > 0.05 && !this.reduced) this.anims.set(id, { x: from.x, y: from.y, t0: now, dur: clamp(Math.hypot(from.x - t.x, from.y - t.y) * 70, 140, 420) });
      }
      if (this.preview && !this.drag) this.preview = null;
    }
    for (const id of [...this.sel]) if (!has(scene.tokens, id)) this.sel.delete(id);
    if (roleChanged) this.fog = null;
    this.retries = 0;
    this.invalidate();
  }

  setTool(tool) {
    const changed = tool?.id !== this.tool.id;
    this.tool = { ...(tool || { id: 'select' }) };
    if (changed) { this.cancelDrag(); this.measure = null; }
    this.setCursor();
    this.request();
  }

  ping(x, y, color = '#e9b949', name = '') { this.pings.push({ x, y, color, name, t0: performance.now() }); this.request(); }

  focus(x, y) {
    if (!this.cw) { this.cam.x = x; this.cam.y = y; return; }
    this.needFit = false;
    const s = Math.max(this.cam.s, 40);
    if (this.reduced) { Object.assign(this.cam, { x, y, s }); this.invalidate(); return; }
    this.camAnim = { from: { ...this.cam }, to: { x, y, s }, t0: performance.now(), dur: 480 };
    this.request();
  }

  /** Ganze Szene zeigen, oder den Ausschnitt box = {x,y,w,h} in Zellen. */
  fit(box) {
    if (!this.scene || !this.cw || !this.ch) { this.needFit = true; return; }
    this.needFit = false;
    this.camAnim = null;
    const { x = 0, y = 0, w, h } = box || this.scene;
    const s = Math.min((this.cw - 24) / w, (this.ch - 24) / h);
    this.cam = { x: (box ? x : 0) + w / 2, y: (box ? y : 0) + h / 2, s: clamp(s, 3, 140) };
    this.invalidate();
  }

  zoom(factor, sx = this.cw / 2, sy = this.ch / 2) {
    const before = this.toWorld(sx, sy);
    const min = this.scene ? Math.min(12, Math.min(this.cw / this.scene.w, this.ch / this.scene.h) * 0.6) : 6;
    this.cam.s = clamp(this.cam.s * factor, Math.max(3, min), 220);
    const after = this.toWorld(sx, sy);
    this.cam.x += before.x - after.x; this.cam.y += before.y - after.y;
    this.camAnim = null; this.needFit = false;
    this.clampCam();
    this.opts.onTool?.({ type: 'zoom', scale: this.cam.s });
    this.invalidate();
  }

  invalidate() { this.dirty = true; this.request(); }

  select(ids) { this.sel = new Set([].concat(ids || []).filter((id) => has(this.scene?.tokens, id))); this.invalidate(); }

  screenToCell(clientX, clientY) {
    const r = this.cv.getBoundingClientRect();
    return this.toWorld(clientX - r.left, clientY - r.top);
  }

  snapshot(maxPx = 1024) {
    const sc = this.scene;
    if (!sc) return makeCanvas(1, 1);
    const k = maxPx / Math.max(sc.w, sc.h);
    const out = makeCanvas(sc.w * k, sc.h * k);
    this.renderWorld(out.getContext('2d'), { k, ox: 0, oy: 0, W: out.width, H: out.height, css: 1, sync: true, snapshot: true });
    return out;
  }

  /* ================= Geometrie ================= */
  toWorld(sx, sy) { return { x: (sx - this.cw / 2) / this.cam.s + this.cam.x, y: (sy - this.ch / 2) / this.cam.s + this.cam.y }; }
  toScreen(x, y) { return { x: (x - this.cam.x) * this.cam.s + this.cw / 2, y: (y - this.cam.y) * this.cam.s + this.ch / 2 }; }
  clampCam() {
    if (!this.scene) return;
    this.cam.x = clamp(this.cam.x, -1, this.scene.w + 1);
    this.cam.y = clamp(this.cam.y, -1, this.scene.h + 1);
  }
  resize() {
    const w = this.cv.clientWidth, h = this.cv.clientHeight;
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    if (!w || !h) return;
    if (w === this.cw && h === this.ch && dpr === this.dpr && this.cv.width === Math.round(w * dpr)) return;
    this.cw = w; this.ch = h; this.dpr = dpr;
    this.cv.width = Math.round(w * dpr); this.cv.height = Math.round(h * dpr);
    this.base.width = this.cv.width; this.base.height = this.cv.height;
    if (this.needFit) this.fit();
    this.dirty = true;
    this.frame(performance.now());
  }

  /* ================= Sichtbarkeit ================= */
  fogOn() { return !!this.scene?.fog && this.scene.fog.mode !== 'off'; }
  hiddenCell(x, y) {
    const sc = this.scene, i = Math.floor(x), j = Math.floor(y);
    if (i < 0 || j < 0 || i >= sc.w || j >= sc.h) return false;
    if (!this.viewer.gm && sc.rows[j]?.[i] === '?') return true;
    return this.fogOn() && sc.fog.rows?.[j]?.[i] !== '1';
  }
  owns(t) { return !!t.char && !!this.viewer.chars?.[t.char]?.owners?.[this.viewer.me]; }
  visible(t) {
    if (this.viewer.gm) return true;
    if (this.owns(t)) return true;
    return !t.hidden && !this.hiddenCell(t.x, t.y);
  }
  tokens() {
    return Object.entries(this.scene?.tokens || {}).map(([id, t]) => ({ ...t, id }))
      .filter((t) => this.visible(t))
      .sort((a, b) => (a.layer === 'prop' ? 0 : 1) - (b.layer === 'prop' ? 0 : 1) || (a.z || 0) - (b.z || 0) || a.y - b.y);
  }
  posOf(t, now) {
    if (this.drag?.mode === 'tokens' && this.drag.pos?.has(t.id)) return this.drag.pos.get(t.id);
    const p = this.pending.get(t.id);
    if (p) { if (now < p.until) return p; this.pending.delete(t.id); }
    const a = this.anims.get(t.id);
    if (a) {
      const k = clamp((now - a.t0) / a.dur, 0, 1), e = 1 - (1 - k) ** 3;
      return { x: a.x + (t.x - a.x) * e, y: a.y + (t.y - a.y) * e };
    }
    return { x: t.x, y: t.y };
  }
  moving(id) { return this.anims.has(id) || (this.drag?.mode === 'tokens' && this.drag.moved && this.drag.pos?.has(id)); }

  /* ================= Zeichenschleife ================= */
  request() {
    if (this.raf || this.dead) return;
    this.raf = requestAnimationFrame((t) => { this.raf = 0; this.frame(t); });
  }

  frame(now) {
    if (this.dead || !this.cw) return;
    now = performance.now();
    let again = false;
    if (this.camAnim) {
      const a = this.camAnim, k = clamp((now - a.t0) / a.dur, 0, 1), e = k < 0.5 ? 4 * k ** 3 : 1 - (-2 * k + 2) ** 3 / 2;
      for (const key of ['x', 'y', 's']) this.cam[key] = a.from[key] + (a.to[key] - a.from[key]) * e;
      this.dirty = true;
      if (k >= 1) this.camAnim = null; else again = true;
    }
    for (const [id, a] of this.anims) if (now - a.t0 >= a.dur) { this.anims.delete(id); this.dirty = true; }
    if (this.anims.size) again = true;
    const d = this.dpr, k = this.cam.s * d;
    const view = { k, ox: (this.cw * d) / 2 - this.cam.x * k, oy: (this.ch * d) / 2 - this.cam.y * k, W: this.cv.width, H: this.cv.height, css: d, now };
    if (this.dirty) {
      this.dirty = false;
      this.renderWorld(this.base.getContext('2d'), view);
    }
    const ctx = this.ctx;
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.drawImage(this.base, 0, 0);
    if (this.scene) {
      this.renderOverlay(ctx, view);
      const w = this.scene.weather;
      if (w && w !== 'none') { drawWeather(ctx, w, view.W, view.H, this.reduced ? 4000 : now, d); if (!this.reduced) again = true; }
      this.pings = this.pings.filter((p) => now - p.t0 < PING_MS);
      for (const p of this.pings) { const s = this.toScreen(p.x, p.y); drawPing(ctx, { ...s, age: now - p.t0, color: p.color, name: p.name }, view.W, view.H, d); }
      if (this.pings.length) again = true;
      if (this.turnTokens().length && !this.reduced) again = true;
    }
    if (again || this.dirty) this.request();
  }

  renderWorld(ctx, view) {
    const { k, ox, oy, W, H } = view;
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.globalCompositeOperation = 'source-over'; ctx.globalAlpha = 1;
    ctx.fillStyle = VOID; ctx.fillRect(0, 0, W, H);
    const sc = this.scene;
    if (!sc) return;
    const world = () => ctx.setTransform(k, 0, 0, k, ox, oy);
    this.missing = false;
    world();
    ctx.imageSmoothingQuality = view.snapshot ? 'high' : 'low';
    if (sc.bg?.art) {
      const img = this.art(sc.bg.art);
      if (img) { ctx.imageSmoothingQuality = 'high'; ctx.drawImage(img, sc.bg.x || 0, sc.bg.y || 0, sc.bg.w || sc.w, sc.bg.h || sc.h); ctx.imageSmoothingQuality = 'low'; }
    }
    this.drawChunks(ctx, view);
    world();
    this.drawGrid(ctx, view);

    const tokens = this.tokens();
    const inView = (t) => { const r = (t.size || 1) + 2; return (t.x + r) * k + ox > 0 && (t.x - r) * k + ox < W && (t.y + r) * k + oy > 0 && (t.y - r) * k + oy < H; };
    const still = tokens.filter((t) => (view.snapshot || !this.moving(t.id)) && (this.moving(t.id) || inView(t)));
    for (const t of still) this.drawToken(ctx, t, this.posOf(t, view.now || 0), view);

    drawLighting(ctx, this.lightmaps(tokens), view, sc);
    world();
    for (const d of Object.values(sc.draws || {})) this.drawShape(ctx, d);
    this.drawFog(ctx, view);
    for (const t of still) this.drawDecor(ctx, t, this.posOf(t, view.now || 0), view);

    if (this.missing && this.retries < 30 && !view.snapshot) {
      clearTimeout(this.retryTimer);
      this.retryTimer = setTimeout(() => this.invalidate(), 80 + 60 * this.retries++);
    }
  }

  /* ---------- Gelände-Cache ---------- */
  markChanged(a, b) {
    const marks = new Set();
    const open = (ch) => ch !== '.' && ch !== '?' && ch !== 'V' && !WALL.has(ch);
    let grid = false, light = false;
    for (let y = 0; y < b.length; y++) {
      if (a?.[y] === b[y]) continue;
      for (let x = 0; x < b[y].length; x++) {
        const p = a?.[y]?.[x], q = b[y][x];
        if (p === q) continue;
        if (open(p) !== open(q)) grid = true;
        if (!!TERRAIN[p]?.blocks !== !!TERRAIN[q]?.blocks || TERRAIN[p]?.glow || TERRAIN[q]?.glow) light = true;
        const r = p === 'n' || q === 'n' ? 5 : 2;      // Schnee wirkt weiter (verschneites Dickicht)
        for (let j = Math.floor((y - r) / N); j <= Math.floor((y + r) / N); j++) for (let i = Math.floor((x - r) / N); i <= Math.floor((x + r) / N); i++) marks.add(`${i}:${j}`);
      }
    }
    if (grid) this.gridPath = null;
    if (light) { this.polys.clear(); this.lightCache = null; }
    for (const c of this.chunks.values()) if (marks.has(c.pos)) c.stale = true;
  }

  chunkFor(cx, cy, res) {
    const key = `${res}:${cx}:${cy}`;
    let c = this.chunks.get(key);
    if (!c) { c = { pos: `${cx}:${cy}`, res, cv: null, stale: true }; this.chunks.set(key, c); }
    return c;
  }
  renderChunk(c, cx, cy) {
    const sc = this.scene;
    const cols = Math.min(N, sc.w - cx * N), rows = Math.min(N, sc.h - cy * N);
    c.cv ||= makeCanvas(cols * c.res, rows * c.res);
    const g = c.cv.getContext('2d');
    g.clearRect(0, 0, c.cv.width, c.cv.height);
    paintTerrain(g, sc.rows, cx * N, cy * N, cols, rows, c.res);
    c.stale = false;
  }

  drawChunks(ctx, view) {
    const sc = this.scene, { k, ox, oy, W, H } = view;
    if (!sc.rows?.length) return;
    const res = k <= 38 ? 32 : k <= 86 ? 64 : 96;
    const x0 = Math.max(0, Math.floor(-ox / k / N)), x1 = Math.min(Math.ceil(sc.w / N) - 1, Math.floor((W - ox) / k / N));
    const y0 = Math.max(0, Math.floor(-oy / k / N)), y1 = Math.min(Math.ceil(sc.h / N) - 1, Math.floor((H - oy) / k / N));
    const start = performance.now();
    this.stamp = (this.stamp || 0) + 1;
    ctx.save();
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    let later = false;
    for (let cy = y0; cy <= y1; cy++) for (let cx = x0; cx <= x1; cx++) {
      let c = this.chunkFor(cx, cy, res);
      if (c.stale) {
        if (view.sync || performance.now() - start < 24) this.renderChunk(c, cx, cy);
        else later = true;
      }
      if (!c.cv) c = [64, 32, 96].map((r) => this.chunks.get(`${r}:${cx}:${cy}`)).find((o) => o?.cv) || c;
      const cols = Math.min(N, sc.w - cx * N), rows = Math.min(N, sc.h - cy * N);
      const dx = Math.round(ox + cx * N * k), dy = Math.round(oy + cy * N * k);
      const dw = Math.round(ox + (cx * N + cols) * k) - dx, dh = Math.round(oy + (cy * N + rows) * k) - dy;
      if (c.cv) { c.used = this.stamp; ctx.drawImage(c.cv, dx, dy, dw, dh); }
      else {
        // grobe Farbvorschau, bis die Kachel gezeichnet ist
        for (let j = 0; j < rows; j++) for (let i = 0; i < cols; i++) {
          const ch = sc.rows[cy * N + j][cx * N + i];
          if (ch === '.' || ch === '?') continue;
          ctx.fillStyle = TERRAIN[ch]?.c[0] || VOID;
          ctx.fillRect(dx + Math.floor((i * dw) / cols), dy + Math.floor((j * dh) / rows), Math.ceil(dw / cols), Math.ceil(dh / rows));
        }
      }
    }
    ctx.restore();
    if (later) { this.dirty = true; this.request(); }
    this.trim();
  }
  trim() {
    let total = 0;
    for (const c of this.chunks.values()) total += c.cv ? c.cv.width * c.cv.height : 0;
    if (total <= CACHE_PIXELS) return;
    const old = [...this.chunks.entries()].filter(([, c]) => c.used !== this.stamp).sort((a, b) => (a[1].used || 0) - (b[1].used || 0));
    for (const [key, c] of old) {
      total -= c.cv ? c.cv.width * c.cv.height : 0;
      this.chunks.delete(key);
      if (total <= CACHE_PIXELS) break;
    }
  }

  drawGrid(ctx, view) {
    const sc = this.scene, g = sc.grid;
    if (!g?.on || view.k < 9) return;
    const full = !!sc.bg?.art;
    if (!this.gridPath || this.gridFull !== full) {
      const p = new Path2D();
      const open = (x, y) => {
        if (x < 0 || y < 0 || x >= sc.w || y >= sc.h) return false;
        if (full) return true;
        const ch = sc.rows[y]?.[x];
        return ch !== '.' && ch !== '?' && !WALL.has(ch) && ch !== 'V';
      };
      // Zusammenhängende Stücke als eine Linie (deutlich schneller)
      for (let y = 0; y <= sc.h; y++) for (let x = 0, from = -1; x <= sc.w; x++) {
        const on = x < sc.w && (open(x, y) || open(x, y - 1));
        if (on && from < 0) from = x;
        else if (!on && from >= 0) { p.moveTo(from, y); p.lineTo(x, y); from = -1; }
      }
      for (let x = 0; x <= sc.w; x++) for (let y = 0, from = -1; y <= sc.h; y++) {
        const on = y < sc.h && (open(x, y) || open(x - 1, y));
        if (on && from < 0) from = y;
        else if (!on && from >= 0) { p.moveTo(x, from); p.lineTo(x, y); from = -1; }
      }
      this.gridPath = p; this.gridFull = full;
    }
    ctx.save();
    ctx.globalAlpha = clamp(g.alpha ?? 0.22, 0, 1) * clamp((view.k - 9) / 16, 0.25, 1);
    ctx.strokeStyle = g.color || '#000000';
    ctx.lineWidth = Math.max(1, view.css || 1) / view.k;
    ctx.stroke(this.gridPath);
    ctx.restore();
  }

  /* ---------- Bilder ---------- */
  art(art, color) {
    if (!art || art.startsWith('tx:')) return null;
    const img = this.opts.getArt?.(art, color) || null;
    if (!ready(img)) { this.missing = true; return null; }
    return img;
  }

  // Prop-Bild mit Schlagschatten und dunkler Kontur, gecacht.
  sprite(art, color, px) {
    const size = px <= 72 ? 64 : px <= 150 ? 128 : 256;
    const key = `${art}|${color}|${size}`;
    let s = this.sprites.get(key);
    if (s) return s;
    const gi = art.startsWith('gi:');
    const img = this.art(art, gi ? color || '#c9bfa8' : color);
    if (!img) return null;
    const pad = Math.round(size * 0.12), full = size + pad * 2;
    const iw = img.naturalWidth || img.width || size, ih = img.naturalHeight || img.height || size;
    const f = size / Math.max(iw, ih), w = iw * f, h = ih * f;
    const layer = (fill) => {
      const c = makeCanvas(size, size), g = c.getContext('2d');
      g.drawImage(img, (size - w) / 2, (size - h) / 2, w, h);
      if (fill) { g.globalCompositeOperation = 'source-in'; g.fillStyle = fill; g.fillRect(0, 0, size, size); }
      return c;
    };
    const dark = layer('#160e08'), top = layer(null);
    s = makeCanvas(full, full);
    const g = s.getContext('2d');
    g.globalAlpha = 0.2;
    for (const o of [0.04, 0.065, 0.09]) g.drawImage(dark, pad + size * o * 0.8, pad + size * o);
    g.globalAlpha = 1;
    if (!art.startsWith('up:') && !art.startsWith('url:') && art !== 'gi:cobweb') {
      const r = size * (gi ? 0.028 : 0.014);
      g.globalAlpha = gi ? 1 : 0.65;
      for (let i = 0; i < 12; i++) g.drawImage(dark, pad + Math.cos((i / 12) * TAU) * r, pad + Math.sin((i / 12) * TAU) * r);
      g.globalAlpha = 1;
    }
    if (art === 'gi:cobweb') g.globalAlpha = 0.6;
    g.drawImage(top, pad, pad);
    s.pad = pad / size;
    this.sprites.set(key, s);
    if (this.sprites.size > 500) this.sprites.delete(this.sprites.keys().next().value);
    return s;
  }

  /* ---------- Tokens ---------- */
  drawToken(ctx, t, p, view, alpha = 1) {
    const size = t.size || 1, r = size / 2;
    ctx.save();
    ctx.translate(p.x, p.y);
    ctx.globalAlpha = alpha * (t.hidden ? 0.5 : 1);
    if (t.layer === 'prop') {
      ctx.rotate(((t.rot || 0) * Math.PI) / 180);
      if (t.flip) ctx.scale(-1, 1);
      const s = t.art && !t.art.startsWith('tx:') ? this.sprite(t.art, t.color, size * view.k) : null;
      if (s) { const d = size * (1 + s.pad * 2) * 0.98; ctx.drawImage(s, -d / 2, -d / 2, d, d); }
      else this.drawInitials(ctx, t, size * 0.8);
    } else {
      this.drawDisc(ctx, t, r * 0.92);
    }
    ctx.restore();
    if (t.hidden) {
      ctx.save();
      ctx.setLineDash([0.12, 0.09]); ctx.lineWidth = 0.035; ctx.strokeStyle = 'rgba(230,240,255,.85)';
      ctx.beginPath(); ctx.arc(p.x, p.y, r * 0.98, 0, TAU); ctx.stroke();
      ctx.restore();
    }
  }
  drawInitials(ctx, t, d) {
    const text = (t.art?.startsWith('tx:') ? t.art.slice(3) : (t.name || '?').split(/\s+/).map((w) => w[0]).join('')).slice(0, 2).toUpperCase();
    ctx.fillStyle = '#f4efe4';
    ctx.font = `700 ${d * 0.52}px ${FONT}`;
    ctx.textAlign = 'center'; ctx.textBaseline = 'middle';
    ctx.fillText(text, 0, d * 0.03);
  }
  drawDisc(ctx, t, R) {
    const color = /^#[0-9a-f]{6}$/i.test(t.color || '') ? t.color : '#8fa3a0';
    const c = rgb(color);
    // Schlagschatten
    const sh = ctx.createRadialGradient(R * 0.1, R * 0.2, R * 0.7, R * 0.1, R * 0.2, R * 1.22);
    sh.addColorStop(0, 'rgba(0,0,0,.55)'); sh.addColorStop(1, 'rgba(0,0,0,0)');
    ctx.fillStyle = sh; ctx.beginPath(); ctx.arc(R * 0.1, R * 0.2, R * 1.22, 0, TAU); ctx.fill();
    const em = t.art?.startsWith('em:'), pic = t.art?.startsWith('up:') || t.art?.startsWith('url:');
    const bg = ctx.createRadialGradient(-R * 0.3, -R * 0.4, 0, 0, 0, R);
    if (em) { bg.addColorStop(0, css(mix(c, [255, 252, 240], 0.82))); bg.addColorStop(1, css(mix(c, [225, 214, 190], 0.55))); }
    else { bg.addColorStop(0, css(mix(c, [30, 34, 38], 0.38))); bg.addColorStop(1, css(mix(c, [8, 10, 14], 0.72))); }
    ctx.fillStyle = bg; ctx.beginPath(); ctx.arc(0, 0, R, 0, TAU); ctx.fill();
    ctx.save();
    ctx.beginPath(); ctx.arc(0, 0, R * 0.9, 0, TAU); ctx.clip();
    ctx.rotate(((t.rot || 0) * Math.PI) / 180);
    if (t.flip) ctx.scale(-1, 1);
    const img = this.art(t.art, em || pic ? undefined : '#f6f1e4');
    if (img) {
      const iw = img.naturalWidth || img.width || 100, ih = img.naturalHeight || img.height || 100;
      const box = pic ? R * 1.82 : em ? R * 1.42 : R * 1.34;
      const f = pic ? box / Math.min(iw, ih) : box / Math.max(iw, ih);
      ctx.drawImage(img, (-iw * f) / 2, (-ih * f) / 2, iw * f, ih * f);
    } else this.drawInitials(ctx, t, R * 2);
    ctx.restore();
    // Ring
    ctx.lineWidth = R * 0.17; ctx.strokeStyle = 'rgba(10,8,6,.9)';
    ctx.beginPath(); ctx.arc(0, 0, R * 0.95, 0, TAU); ctx.stroke();
    const ring = ctx.createLinearGradient(-R, -R, R, R);
    ring.addColorStop(0, css(mix(c, [255, 255, 255], 0.45))); ring.addColorStop(0.5, color); ring.addColorStop(1, css(mix(c, [0, 0, 0], 0.35)));
    ctx.lineWidth = R * 0.11; ctx.strokeStyle = ring;
    ctx.beginPath(); ctx.arc(0, 0, R * 0.95, 0, TAU); ctx.stroke();
    if (t.rot) {
      ctx.save(); ctx.rotate(((t.rot - 90) * Math.PI) / 180);
      ctx.fillStyle = color; ctx.strokeStyle = 'rgba(10,8,6,.9)'; ctx.lineWidth = R * 0.05;
      ctx.beginPath(); ctx.moveTo(R * 1.2, 0); ctx.lineTo(R * 0.96, -R * 0.17); ctx.lineTo(R * 0.96, R * 0.17); ctx.closePath(); ctx.stroke(); ctx.fill();
      ctx.restore();
    }
  }

  bar(t) {
    const ch = this.viewer.chars?.[t.char];
    if (!ch) return null;
    const fields = [].concat(this.viewer.system?.fields || []).filter((f) => f.type === 'bar');
    fields.sort((a, b) => (/^(lp|hp|tp|leben|health)/i.test(b.key || '') ? 1 : 0) - (/^(lp|hp|tp|leben|health)/i.test(a.key || '') ? 1 : 0));
    const f = fields[0], v = f && ch.values?.[f.id];
    const max = +(v?.max ?? f?.max);
    if (!v || !(max > 0)) return null;
    return { cur: +v.cur || 0, max };
  }

  // LP-Balken, Zustände und Name: über Tönung und Nebel, damit sie lesbar bleiben.
  drawDecor(ctx, t, p, view) {
    const { k, ox, oy } = view, u = view.css || 1;
    const size = t.size || 1, R = (size / 2) * 0.92;
    const cell = k / u;                                  // CSS-Pixel pro Zelle
    if (t.layer === 'prop') { if (this.sel.has(t.id) && t.name && !view.snapshot) this.label(ctx, t.name, ox + p.x * k, oy + (p.y + size / 2) * k + 3 * u, u, cell); return; }
    ctx.save();
    ctx.setTransform(k, 0, 0, k, ox, oy);
    ctx.translate(p.x, p.y);
    ctx.globalAlpha = t.hidden ? 0.6 : 1;
    const bar = this.bar(t);
    if (bar && cell >= 14) {
      const w = R * 1.6, h = Math.max(0.085, 4 / cell) * Math.min(1.6, Math.sqrt(size)), y = R * 0.74;
      const f = clamp(bar.cur / bar.max, 0, 1);
      roundRect(ctx, -w / 2 - 0.02, y - 0.02, w + 0.04, h + 0.04, h / 2); ctx.fillStyle = 'rgba(8,10,10,.9)'; ctx.fill();
      if (f > 0) { roundRect(ctx, -w / 2, y, Math.max(h, w * f), h, h / 2); ctx.fillStyle = hpColor(f); ctx.fill(); }
      ctx.fillStyle = 'rgba(255,255,255,.28)'; ctx.fillRect(-w / 2 + h / 2, y + h * 0.12, Math.max(0, w * f - h), h * 0.22);
    }
    const conds = Object.keys(t.conds || {}).filter((c) => t.conds[c]);
    if (conds.length && cell >= 16) {
      const list = this.viewer.system?.conditions || [];
      const br = clamp(0.17 * Math.sqrt(size), 0.12, 0.26), step = Math.min(TAU / conds.length, (br * 2.05) / R);
      conds.slice(0, 8).forEach((id, i) => {
        const def = list.find((c) => c.id === id) || { name: id, color: '#b05ad0' };
        const a = -Math.PI / 2 + (i - (Math.min(conds.length, 8) - 1) / 2) * step;
        const x = Math.cos(a) * R * 1.02, y = Math.sin(a) * R * 1.02;
        ctx.fillStyle = def.color || '#b05ad0'; ctx.strokeStyle = 'rgba(8,8,8,.92)'; ctx.lineWidth = br * 0.22;
        ctx.beginPath(); ctx.arc(x, y, br, 0, TAU); ctx.fill(); ctx.stroke();
        const img = this.art(def.icon, '#ffffff');
        if (img) ctx.drawImage(img, x - br * 0.72, y - br * 0.72, br * 1.44, br * 1.44);
        else { ctx.fillStyle = '#fff'; ctx.font = `700 ${br * 1.2}px ${FONT}`; ctx.textAlign = 'center'; ctx.textBaseline = 'middle'; ctx.fillText((def.name || '?')[0], x, y); }
      });
    }
    ctx.restore();
    if (t.name && cell >= 24) this.label(ctx, t.name, ox + p.x * k, oy + (p.y + size / 2) * k + 1 * u, u, cell, t.hidden);
  }
  label(ctx, text, x, y, u, cell, dim) {
    const fs = clamp(cell * 0.23, 11, 15) * u;
    ctx.save();
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.font = `600 ${fs}px ${FONT}`;
    ctx.textAlign = 'center'; ctx.textBaseline = 'middle';
    const str = text.length > 24 ? `${text.slice(0, 23)}…` : text;
    const w = ctx.measureText(str).width + fs * 0.8, h = fs * 1.3;
    ctx.globalAlpha = dim ? 0.65 : 1;
    roundRect(ctx, x - w / 2, y, w, h, h / 2);
    ctx.fillStyle = 'rgba(10,14,16,.74)'; ctx.fill();
    ctx.fillStyle = '#f3eee2'; ctx.fillText(str, x, y + h / 2 + fs * 0.04);
    ctx.restore();
  }

  turnTokens() {
    const c = this.viewer.combat;
    if (!c?.on || !c.turn || !this.scene) return [];
    const e = c.list?.[c.turn];
    if (!e) return [];
    return this.tokens().filter((t) => t.layer !== 'prop' && (e.token ? t.id === e.token : e.char && t.char === e.char));
  }

  /* ---------- Licht und Nebel ---------- */
  // Lichtkarten nur neu berechnen, wenn sich Lichter, Tönung oder Gelände ändern.
  lightmaps(tokens) {
    const sc = this.scene;
    let key = sc.tint;
    for (const t of tokens) if (t.light > 0) { const p = this.posOf(t, performance.now()); key += `;${p.x.toFixed(1)},${p.y.toFixed(1)},${t.light},${t.color}`; }
    if (this.lightCache?.key !== key) this.lightCache = { key, maps: buildLightmaps({ tint: sc.tint, lights: this.lights(tokens), map: sc }) };
    return this.lightCache.maps;
  }
  lights(tokens) {
    const sc = this.scene, out = [];
    for (const t of tokens) {
      if (!(t.light > 0)) continue;
      const p = this.posOf(t, performance.now());
      const key = `${p.x.toFixed(1)},${p.y.toFixed(1)},${t.light}`;
      let poly = this.polys.get(key);
      if (!poly) { poly = lightPolygon(sc.rows, p.x, p.y, t.light + 0.5); this.polys.set(key, poly); if (this.polys.size > 600) this.polys.clear(); }
      out.push({ x: p.x, y: p.y, r: t.light + 0.5, color: t.layer === 'prop' && t.art?.startsWith('gi:') ? t.color : null, poly });
    }
    for (let y = 0; y < sc.rows.length; y++) for (let x = 0; x < sc.w; x++) {
      const t = TERRAIN[sc.rows[y][x]];
      if (t?.glow && (x * 5 + y * 3) % 4 === 0) out.push({ x: x + 0.5, y: y + 0.5, r: 2.2, color: t.glow, terrain: true });
    }
    return out;
  }

  drawFog(ctx, view) {
    const sc = this.scene, gm = this.viewer.gm;
    const questions = !gm && sc.rows.some((r) => r.includes('?'));
    if (!this.fogOn() && !questions) return;
    const key = this.fogOn() ? sc.fog.rows : null;
    const rows = gm ? null : sc.rows;                  // nur Spieler hängen auch an '?'
    if (!this.fog || this.fog.key !== key || this.fog.rows !== rows || this.fog.gm !== gm) this.fog = { key, rows, gm, cv: this.fogMask() };
    ctx.save();
    ctx.setTransform(view.k, 0, 0, view.k, view.ox, view.oy);
    ctx.beginPath(); ctx.rect(0, 0, sc.w, sc.h); ctx.clip();
    ctx.globalAlpha = gm ? 0.58 : 1;
    ctx.imageSmoothingEnabled = true;
    ctx.drawImage(this.fog.cv, 0, 0, sc.w, sc.h);
    ctx.restore();
  }
  fogMask() {
    const sc = this.scene, S = 8;
    const cv = makeCanvas(sc.w * S, sc.h * S), g = cv.getContext('2d');
    const img = g.createImageData(cv.width, cv.height), d = img.data;
    const hid = new Uint8Array(sc.w * sc.h);
    for (let y = 0; y < sc.h; y++) for (let x = 0; x < sc.w; x++) hid[y * sc.w + x] = this.hiddenCell(x + 0.5, y + 0.5) ? 1 : 0;
    const gm = this.viewer.gm;
    for (let y = 0; y < sc.h; y++) for (let x = 0; x < sc.w; x++) {
      const near = [];
      if (!hid[y * sc.w + x]) {
        for (let j = -1; j <= 1; j++) for (let i = -1; i <= 1; i++) if (x + i >= 0 && y + j >= 0 && x + i < sc.w && y + j < sc.h && hid[(y + j) * sc.w + x + i]) near.push([x + i, y + j]);
        if (!near.length) continue;
      }
      for (let v = 0; v < S; v++) for (let u = 0; u < S; u++) {
        const px = x * S + u, py = y * S + v;
        let a = 1;
        if (near.length) {
          const wx = x + (u + 0.5) / S, wy = y + (v + 0.5) / S;
          let best = 9;
          for (const [i, j] of near) best = Math.min(best, Math.hypot(Math.max(i - wx, 0, wx - i - 1), Math.max(j - wy, 0, wy - j - 1)));
          a = clamp(1 - best / 0.55, 0, 1) ** 1.4;
        }
        if (a <= 0) continue;
        const o = (py * cv.width + px) * 4;
        const n = (((px * 13) ^ (py * 7)) % 5) - 2;
        d[o] = (gm ? 6 : 7) + n; d[o + 1] = (gm ? 10 : 11) + n; d[o + 2] = (gm ? 20 : 13) + n; d[o + 3] = a * 255;
      }
    }
    g.putImageData(img, 0, 0);
    return cv;
  }

  /* ---------- Zeichnungen ---------- */
  drawShape(ctx, d) {
    const p = d.pts || [];
    if (p.length < 2) return;
    ctx.save();
    const w = (d.width || 4) / 64;
    ctx.strokeStyle = d.color || '#e9b949'; ctx.fillStyle = d.color || '#e9b949';
    ctx.lineWidth = w; ctx.lineCap = 'round'; ctx.lineJoin = 'round';
    ctx.shadowColor = 'rgba(0,0,0,.55)'; ctx.shadowBlur = 4; ctx.shadowOffsetY = 1.5;
    const fill = () => {
      if (!d.fill) return;
      ctx.save(); ctx.globalAlpha = 0.28; ctx.shadowColor = 'transparent';
      if (typeof d.fill === 'string') ctx.fillStyle = d.fill;
      ctx.fill(); ctx.restore();
    };
    if (d.kind === 'text') {
      const fs = Math.max(0.3, (d.width || 4) * 0.09);
      ctx.font = `700 ${fs}px ${FONT}`; ctx.textAlign = 'center'; ctx.textBaseline = 'middle'; ctx.lineWidth = fs * 0.18; ctx.shadowColor = 'transparent';
      ctx.strokeStyle = 'rgba(8,10,12,.85)';
      ctx.strokeText(d.text || '', p[0], p[1]); ctx.fillText(d.text || '', p[0], p[1]);
    } else if (d.kind === 'rect') {
      ctx.beginPath(); ctx.rect(Math.min(p[0], p[2]), Math.min(p[1], p[3]), Math.abs(p[2] - p[0]), Math.abs(p[3] - p[1])); fill(); ctx.stroke();
    } else if (d.kind === 'circle') {
      ctx.beginPath(); ctx.arc(p[0], p[1], Math.hypot(p[2] - p[0], p[3] - p[1]), 0, TAU); fill(); ctx.stroke();
    } else {
      ctx.beginPath(); ctx.moveTo(p[0], p[1]);
      if (d.kind === 'free' && p.length > 4) {
        for (let i = 2; i < p.length - 2; i += 2) ctx.quadraticCurveTo(p[i], p[i + 1], (p[i] + p[i + 2]) / 2, (p[i + 1] + p[i + 3]) / 2);
        ctx.lineTo(p[p.length - 2], p[p.length - 1]);
      } else {
        for (let i = 2; i < p.length; i += 2) ctx.lineTo(p[i], p[i + 1]);
        if (p.length === 2) ctx.lineTo(p[0] + 0.001, p[1]);
      }
      if (d.fill) fill();
      ctx.stroke();
    }
    ctx.restore();
  }

  /* ================= Überlagerungen ================= */
  renderOverlay(ctx, view) {
    const { k, ox, oy, now } = view, sc = this.scene, drag = this.drag, u = view.css;
    const world = () => ctx.setTransform(k, 0, 0, k, ox, oy);
    const px = u / k;                                    // ein CSS-Pixel in Zellen
    ctx.save();
    world();
    const tokens = this.tokens();
    // bewegte Tokens samt Weg
    for (const t of tokens) {
      if (!this.moving(t.id)) continue;
      const p = this.posOf(t, now);
      if (drag?.mode === 'tokens' && drag.moved && drag.pos.has(t.id)) {
        ctx.save(); world();
        const from = { x: t.x, y: t.y };
        this.drawToken(ctx, t, from, view, 0.35);
        ctx.setLineDash([8 * px, 6 * px]); ctx.lineWidth = 2.5 * px; ctx.strokeStyle = 'rgba(255,248,225,.9)';
        ctx.beginPath(); ctx.moveTo(from.x, from.y); ctx.lineTo(p.x, p.y); ctx.stroke();
        ctx.restore();
      }
      world();
      this.drawToken(ctx, t, p, view);
      this.drawDecor(ctx, t, p, view);
    }
    if (drag?.mode === 'tokens' && drag.moved) {
      const t = tokens.find((o) => o.id === drag.primary);
      if (t) { const p = this.posOf(t, now); const d = Math.hypot(p.x - t.x, p.y - t.y); if (d > 0.05) this.chip(ctx, this.distance(d), ox + p.x * k, oy + (p.y - (t.size || 1) / 2) * k - 16 * u, u); }
    }
    world();
    // Zugmarkierung im Kampf
    const pulse = this.reduced ? 0.5 : 0.5 + 0.5 * Math.sin(now / 260);
    for (const t of this.turnTokens()) {
      const p = this.posOf(t, now), r = (t.size || 1) / 2;
      ctx.lineWidth = (3 + pulse * 2) * px; ctx.strokeStyle = `rgba(255,207,82,${0.75 + pulse * 0.25})`;
      ctx.beginPath(); ctx.arc(p.x, p.y, r + 0.04 + pulse * 0.07, 0, TAU); ctx.stroke();
      ctx.lineWidth = 8 * px; ctx.strokeStyle = `rgba(255,207,82,${0.14 + pulse * 0.16})`; ctx.stroke();
      ctx.fillStyle = '#ffcf52'; ctx.strokeStyle = 'rgba(0,0,0,.8)'; ctx.lineWidth = 1.5 * px;
      const ty = p.y - r - 0.16 - pulse * 0.08;
      ctx.beginPath(); ctx.moveTo(p.x, ty); ctx.lineTo(p.x - 0.13, ty - 0.2); ctx.lineTo(p.x + 0.13, ty - 0.2); ctx.closePath(); ctx.fill(); ctx.stroke();
    }
    // Auswahl
    for (const t of tokens) {
      if (!this.sel.has(t.id)) continue;
      const p = this.posOf(t, now), r = (t.size || 1) / 2;
      for (const [w, col, dash] of [[4, 'rgba(0,0,0,.6)', []], [2, '#fff6d8', [7 * px, 4 * px]]]) {
        ctx.setLineDash(dash); ctx.lineWidth = w * px; ctx.strokeStyle = col;
        ctx.beginPath();
        if (t.layer === 'prop') ctx.rect(p.x - r, p.y - r, r * 2, r * 2); else ctx.arc(p.x, p.y, r + 0.02, 0, TAU);
        ctx.stroke();
      }
      ctx.setLineDash([]);
      if (this.viewer.gm && this.sel.size === 1) for (const [rad, col] of [[t.light, 'rgba(255,196,90,.8)'], [t.vision, 'rgba(130,200,255,.8)']]) {
        if (!(rad > 0)) continue;
        ctx.setLineDash([4 * px, 6 * px]); ctx.lineWidth = 1.5 * px; ctx.strokeStyle = col;
        ctx.beginPath(); ctx.arc(p.x, p.y, rad + 0.5, 0, TAU); ctx.stroke(); ctx.setLineDash([]);
      }
    }
    // Vorschau beim Malen und beim Nebel
    if (this.preview) {
      const { cells, ch, on } = this.preview;
      ctx.save();
      if (ch !== undefined) {
        if (ch === '.') ctx.fillStyle = VOID;
        else { const pat = ctx.createPattern(getTexture(ch, 32), 'repeat'); pat.setTransform(new DOMMatrix().scale(1 / 32)); ctx.fillStyle = pat; }
      } else ctx.fillStyle = on ? 'rgba(255,235,170,.3)' : 'rgba(5,8,20,.65)';
      ctx.beginPath();
      for (const i of cells) ctx.rect(i % sc.w, (i / sc.w) | 0, 1, 1);
      ctx.fill();
      ctx.restore();
    }
    const tool = this.tool.id;
    if (drag?.mode === 'area' || drag?.mode === 'box') {
      const a = drag.from, b = drag.to;
      let x = Math.min(a.x, b.x), y = Math.min(a.y, b.y), w = Math.abs(b.x - a.x), h = Math.abs(b.y - a.y);
      if (drag.mode === 'area') { x = Math.floor(x); y = Math.floor(y); w = Math.floor(Math.max(a.x, b.x)) - x + 1; h = Math.floor(Math.max(a.y, b.y)) - y + 1; }
      ctx.fillStyle = 'rgba(255,240,190,.14)'; ctx.fillRect(x, y, w, h);
      ctx.setLineDash([6 * px, 4 * px]); ctx.lineWidth = 2 * px; ctx.strokeStyle = '#fff1c4'; ctx.strokeRect(x, y, w, h); ctx.setLineDash([]);
      if (drag.mode === 'area') this.chip(ctx, `${w} × ${h}`, ox + (x + w / 2) * k, oy + y * k - 14 * u, u);
    }
    world();
    if (this.hover && !drag && (tool === 'paint' || tool === 'fog') && this.tool.shape !== 'fill' && this.tool.shape !== 'rect') {
      const cells = this.brush(this.hover);
      ctx.fillStyle = 'rgba(255,245,200,.18)'; ctx.strokeStyle = 'rgba(255,245,210,.85)'; ctx.lineWidth = 1.5 * px;
      ctx.beginPath(); for (const i of cells) ctx.rect(i % sc.w, (i / sc.w) | 0, 1, 1); ctx.fill(); ctx.stroke();
    } else if (this.hover && !drag && (tool === 'paint' || tool === 'fog')) {
      ctx.strokeStyle = 'rgba(255,245,210,.85)'; ctx.lineWidth = 1.5 * px; ctx.strokeRect(Math.floor(this.hover.x), Math.floor(this.hover.y), 1, 1);
    }
    if (this.hover && tool === 'stamp' && this.viewer.gm && (!drag || drag.mode === 'click')) {
      const t = this.stampToken(this.hover);
      if (t) this.drawToken(ctx, t, t, view, 0.62);
    }
    if (drag?.mode === 'draw') this.drawShape(ctx, drag.shape);
    if (this.measure) this.drawMeasure(ctx, view);
    if (drag?.long) { world(); ctx.lineWidth = 3 * px; ctx.strokeStyle = 'rgba(255,240,200,.85)'; ctx.beginPath(); ctx.arc(drag.fromW.x, drag.fromW.y, 26 * px, 0, TAU); ctx.stroke(); }
    ctx.restore();
  }
  chip(ctx, text, x, y, u) {
    ctx.save();
    ctx.setTransform(1, 0, 0, 1, 0, 0);
    ctx.font = `700 ${14 * u}px ${FONT}`; ctx.textAlign = 'center'; ctx.textBaseline = 'middle';
    const w = ctx.measureText(text).width + 14 * u, h = 22 * u;
    roundRect(ctx, x - w / 2, y - h / 2, w, h, 6 * u);
    ctx.fillStyle = 'rgba(12,18,20,.9)'; ctx.fill(); ctx.strokeStyle = 'rgba(255,240,200,.5)'; ctx.lineWidth = u; ctx.stroke();
    ctx.fillStyle = '#fff4d6'; ctx.fillText(text, x, y + u);
    ctx.restore();
  }
  distance(cells) {
    const g = this.scene.grid || {};
    const v = cells * (g.size ?? 1.5);
    return `${(Math.round(v * 10) / 10).toLocaleString('de-DE')} ${g.unit || 'm'}`;
  }
  drawMeasure(ctx, view) {
    const { k, ox, oy } = view, u = view.css, px = u / k;
    const { a, b, shape = 'line' } = this.measure;
    const dx = b.x - a.x, dy = b.y - a.y, d = Math.hypot(dx, dy), ang = Math.atan2(dy, dx);
    ctx.save();
    ctx.setTransform(k, 0, 0, k, ox, oy);
    const area = () => {
      ctx.beginPath();
      if (shape === 'circle') ctx.arc(a.x, a.y, d, 0, TAU);
      else if (shape === 'cone') { const half = Math.atan(0.5); ctx.moveTo(a.x, a.y); ctx.arc(a.x, a.y, d, ang - half, ang + half); ctx.closePath(); }
      else if (shape === 'square') { const s = Math.max(Math.abs(dx), Math.abs(dy)); ctx.rect(a.x - s, a.y - s, s * 2, s * 2); }
    };
    if (shape !== 'line') { area(); ctx.fillStyle = 'rgba(255,190,70,.2)'; ctx.fill(); ctx.lineWidth = 2 * px; ctx.strokeStyle = '#ffd27a'; ctx.stroke(); }
    for (const [w, col, dash] of [[5, 'rgba(0,0,0,.65)', []], [2.5, '#ffd27a', [9 * px, 5 * px]]]) {
      ctx.setLineDash(dash); ctx.lineWidth = w * px; ctx.strokeStyle = col;
      ctx.beginPath(); ctx.moveTo(a.x, a.y); ctx.lineTo(b.x, b.y); ctx.stroke();
    }
    ctx.setLineDash([]);
    for (const p of [a, b]) { ctx.beginPath(); ctx.arc(p.x, p.y, 4.5 * px, 0, TAU); ctx.fillStyle = '#ffd27a'; ctx.fill(); ctx.lineWidth = 1.5 * px; ctx.strokeStyle = '#000'; ctx.stroke(); }
    ctx.restore();
    this.chip(ctx, this.distance(d), ox + b.x * k, oy + b.y * k - 20 * u, u);
  }

  /* ================= Bedienung ================= */
  emit(action) { this.opts.onAction?.(action); }
  setCursor(t) {
    const id = this.tool.id;
    let c = id === 'pan' ? 'grab' : id === 'select' ? 'default' : 'crosshair';
    if (this.space || this.drag?.mode === 'pan') c = this.drag ? 'grabbing' : 'grab';
    else if (this.drag?.mode === 'tokens') c = 'grabbing';
    else if (t) c = t;
    if (this.cv.style.cursor !== c) this.cv.style.cursor = c;
  }
  onKey(e, down) {
    const tag = e.target?.tagName;
    if (tag === 'INPUT' || tag === 'TEXTAREA' || tag === 'SELECT' || e.target?.isContentEditable) return;
    if (e.code === 'Space' && (this.hover || !down)) { this.space = down; if (down) e.preventDefault(); this.setCursor(); }
    else if (e.key === 'Escape' && down) { this.cancelDrag(); this.measure = null; this.request(); }
  }
  local(e) { const r = this.cv.getBoundingClientRect(); return { x: e.clientX - r.left, y: e.clientY - r.top, cx: e.clientX, cy: e.clientY }; }

  hit(w) {
    const min = 11 / this.cam.s;
    const list = this.tokens().reverse();
    const hits = list.filter((t) => {
      const p = this.posOf(t, performance.now()), r = Math.max((t.size || 1) / 2, min);
      return t.layer === 'prop' ? Math.abs(w.x - p.x) <= r * 0.95 && Math.abs(w.y - p.y) <= r * 0.95 : Math.hypot(w.x - p.x, w.y - p.y) <= r;
    });
    // Stehen Figuren übereinander, greift ein Spieler immer zuerst die eigene.
    return (!this.viewer.gm && hits.find((t) => this.owns(t))) || hits[0] || null;
  }
  canDrag(t) {
    if (this.viewer.preview) return false;
    if (this.viewer.gm) return !t.locked;
    return t.layer !== 'prop' && !t.locked && this.owns(t);
  }
  snap(t, x, y, free) {
    const sc = this.scene, size = t.size || 1;
    let nx = x, ny = y;
    if (!free) {
      if (size < 0.75) { nx = Math.floor(x * 2) / 2 + 0.25; ny = Math.floor(y * 2) / 2 + 0.25; }
      else if (Math.max(1, Math.round(size)) % 2) { nx = Math.floor(x) + 0.5; ny = Math.floor(y) + 0.5; }
      else { nx = Math.round(x); ny = Math.round(y); }
    }
    const m = Math.min(size, 1) / 2;
    return { x: clamp(nx, m, sc.w - m), y: clamp(ny, m, sc.h - m) };
  }

  doorAt(w) {
    const x = Math.floor(w.x), y = Math.floor(w.y);
    return TERRAIN[this.scene.rows[y]?.[x]]?.door ? { x, y } : null;
  }
  context(p) {
    const w = this.toWorld(p.x, p.y);
    const token = this.hit(w);
    if (token && !this.sel.has(token.id)) this.setSelection([token.id]);
    this.opts.onContext?.({ x: w.x, y: w.y, token, clientX: p.cx, clientY: p.cy });
  }
  setSelection(ids) {
    const next = new Set(ids);
    if (next.size === this.sel.size && [...next].every((id) => this.sel.has(id))) return;
    this.sel = next;
    this.invalidate();
    this.opts.onSelect?.([...next]);
  }

  brush(w) {
    const sc = this.scene, n = clamp(Math.round(this.tool.size || 1), 1, 15), out = [];
    const x0 = Math.round(w.x - n / 2), y0 = Math.round(w.y - n / 2);
    for (let j = 0; j < n; j++) for (let i = 0; i < n; i++) {
      if (n >= 4 && Math.hypot(i + 0.5 - n / 2, j + 0.5 - n / 2) > n / 2) continue;
      const x = x0 + i, y = y0 + j;
      if (x >= 0 && y >= 0 && x < sc.w && y < sc.h) out.push(y * sc.w + x);
    }
    return out;
  }
  flood(w) {
    const sc = this.scene, x0 = Math.floor(w.x), y0 = Math.floor(w.y);
    if (x0 < 0 || y0 < 0 || x0 >= sc.w || y0 >= sc.h) return [];
    const fog = this.tool.id === 'fog';
    const val = (x, y) => (fog ? sc.fog?.rows?.[y]?.[x] : sc.rows[y][x]);
    const target = val(x0, y0), seen = new Set([y0 * sc.w + x0]), list = [y0 * sc.w + x0];
    for (let i = 0; i < list.length; i++) {
      const x = list[i] % sc.w, y = (list[i] / sc.w) | 0;
      for (const [nx, ny] of [[x + 1, y], [x - 1, y], [x, y + 1], [x, y - 1]]) {
        const n = ny * sc.w + nx;
        if (nx >= 0 && ny >= 0 && nx < sc.w && ny < sc.h && !seen.has(n) && val(nx, ny) === target) { seen.add(n); list.push(n); }
      }
    }
    return list;
  }
  commitCells(cells) {
    if (!cells.size) { this.preview = null; return; }
    const sc = this.scene, flat = [];
    for (const i of cells) flat.push(i % sc.w, (i / sc.w) | 0);
    const fog = this.tool.id === 'fog';
    this.preview = fog ? { cells, on: this.tool.mode !== 'hide' } : { cells, ch: this.tool.ch || 'g' };
    this.emit(fog ? { type: 'fog.paint', scene: sc.id, on: this.tool.mode !== 'hide', cells: flat } : { type: 'terrain.paint', scene: sc.id, ch: this.tool.ch || 'g', cells: flat });
    clearTimeout(this.previewTimer);
    this.previewTimer = setTimeout(() => { if (!this.drag) { this.preview = null; this.request(); } }, 700);
  }

  stampToken(w) {
    const o = this.tool.token || this.tool;
    if (!o.art && !o.name && !this.tool.token) return null;
    const t = {
      layer: o.layer || 'prop', name: o.name || '', art: o.art || '', color: o.color || '', size: o.size || 1, rot: o.rot || 0, flip: !!o.flip,
      char: o.char || '', hidden: !!o.hidden, locked: !!o.locked, conds: {}, light: o.light || 0, vision: o.vision || 0, info: o.info || '', link: o.link || null, z: o.z || 0,
    };
    Object.assign(t, this.snap(t, w.x, w.y, this.free));
    return t;
  }

  cancelDrag() {
    clearTimeout(this.pressTimer);
    if (this.drag) { this.drag = null; this.preview = null; this.dirty = true; this.request(); }
  }

  onDown(e) {
    if (!this.scene) return;
    const p = this.local(e);
    try { this.cv.setPointerCapture(e.pointerId); } catch { /* Zeiger bereits weg */ }
    this.pointers.set(e.pointerId, p);
    this.camAnim = null;
    if (this.pointers.size >= 2) {
      const [a, b] = [...this.pointers.values()];
      this.cancelDrag();
      this.drag = { mode: 'pinch', d: Math.hypot(a.x - b.x, a.y - b.y) || 1, mid: { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 } };
      return;
    }
    const w = this.toWorld(p.x, p.y);
    const touch = e.pointerType === 'touch';
    const base = { from: w, to: w, fromW: w, start: p, moved: false, touch, button: e.button };
    this.free = e.altKey;
    this.hover = w;
    const tool = this.tool.id, view = this.viewer;
    if (e.button === 1 || e.button === 2 || this.space) this.drag = { ...base, mode: 'pan', last: p };
    else if (e.altKey && tool === 'select' && !this.hit(w)) { this.emit({ type: 'ping', x: w.x, y: w.y }); return; }
    else if (tool === 'pan') this.drag = { ...base, mode: 'pan', last: p };
    else if (view.preview) this.drag = { ...base, mode: 'pan', last: p };
    else if (tool === 'select') this.downSelect(e, base);
    else if ((tool === 'paint' || tool === 'fog') && view.gm) {
      this.measure = null;
      if (tool === 'paint' && e.altKey) { const ch = this.scene.rows[Math.floor(w.y)]?.[Math.floor(w.x)]; if (ch) this.opts.onTool?.({ type: 'pick', ch }); return; }
      if (this.tool.shape === 'rect') this.drag = { ...base, mode: 'area' };
      else if (this.tool.shape === 'fill') this.drag = { ...base, mode: 'click' };
      else {
        this.drag = { ...base, mode: 'stroke', cells: new Set(this.brush(w)) };
        this.preview = tool === 'fog' ? { cells: this.drag.cells, on: this.tool.mode !== 'hide' } : { cells: this.drag.cells, ch: this.tool.ch || 'g' };
      }
    } else if (tool === 'draw') {
      const kind = this.tool.kind || 'free';
      if (kind === 'erase') { this.drag = { ...base, mode: 'erase', done: new Set() }; this.erase(w); }
      else if (kind === 'text') this.drag = { ...base, mode: 'click' };
      else this.drag = { ...base, mode: 'draw', shape: { kind, pts: kind === 'free' ? [w.x, w.y] : [w.x, w.y, w.x, w.y], color: this.tool.color || '#e9b949', width: this.tool.width || 4, text: '', fill: this.tool.fill || false } };
    } else if (tool === 'measure') {
      const a = this.measurePoint(w, e.altKey);
      this.drag = { ...base, mode: 'measure' };
      this.measure = { a, b: a, shape: this.tool.shape || 'line' };
    } else if (tool === 'ping' || tool === 'stamp') this.drag = { ...base, mode: 'click' };
    else this.drag = { ...base, mode: 'pan', last: p };

    if (touch && this.drag && ['tokens', 'empty', 'pan'].includes(this.drag.mode)) {
      clearTimeout(this.pressTimer);
      this.pressTimer = setTimeout(() => {
        if (this.drag && !this.drag.moved && this.pointers.size === 1) { this.drag.long = true; navigator.vibrate?.(15); this.request(); }
      }, 500);
    }
    this.setCursor();
    this.request();
  }

  downSelect(e, base) {
    const t = this.hit(base.from);
    const add = e.shiftKey || e.ctrlKey || e.metaKey;
    if (t) {
      if (add && this.viewer.gm) {
        const next = new Set(this.sel);
        next.has(t.id) ? next.delete(t.id) : next.add(t.id);
        this.setSelection(next);
        this.drag = { ...base, mode: 'none' };
        return;
      }
      if (!this.sel.has(t.id)) this.setSelection([t.id]);
      if (this.canDrag(t)) {
        const ids = this.viewer.gm ? [...this.sel] : [t.id];
        const items = this.tokens().filter((o) => ids.includes(o.id) && this.canDrag(o));
        this.drag = { ...base, mode: 'tokens', primary: t.id, items, pos: new Map(items.map((o) => [o.id, { x: o.x, y: o.y }])) };
      } else this.drag = { ...base, mode: 'empty', token: t };
    } else this.drag = { ...base, mode: 'empty', add };
  }

  measurePoint(w, free) { return free ? w : { x: Math.floor(w.x) + 0.5, y: Math.floor(w.y) + 0.5 }; }

  erase(w) {
    const tol = Math.max(0.25, 8 / this.cam.s), done = this.drag.done;
    for (const [id, d] of Object.entries(this.scene.draws || {})) {
      if (done.has(id) || (!this.viewer.gm && d.by !== this.viewer.me)) continue;
      const p = d.pts || [];
      let dist = Infinity;
      const seg = (ax, ay, bx, by) => {
        const vx = bx - ax, vy = by - ay, t = clamp(((w.x - ax) * vx + (w.y - ay) * vy) / (vx * vx + vy * vy || 1), 0, 1);
        dist = Math.min(dist, Math.hypot(w.x - ax - vx * t, w.y - ay - vy * t));
      };
      if (d.kind === 'text') dist = Math.hypot(w.x - p[0], w.y - p[1]) - 0.4;
      else if (d.kind === 'circle') dist = Math.abs(Math.hypot(w.x - p[0], w.y - p[1]) - Math.hypot(p[2] - p[0], p[3] - p[1]));
      else if (d.kind === 'rect') { seg(p[0], p[1], p[2], p[1]); seg(p[2], p[1], p[2], p[3]); seg(p[2], p[3], p[0], p[3]); seg(p[0], p[3], p[0], p[1]); }
      else { if (p.length === 2) seg(p[0], p[1], p[0], p[1]); for (let i = 0; i + 3 < p.length; i += 2) seg(p[i], p[i + 1], p[i + 2], p[i + 3]); }
      if (dist <= tol + (d.width || 4) / 128) { done.add(id); this.emit({ type: 'draw.del', scene: this.scene.id, id }); }
    }
  }

  onMove(e) {
    if (!this.scene) return;
    const p = this.local(e);
    const w = this.toWorld(p.x, p.y);
    this.free = e.altKey;
    const drag = this.drag;
    if (this.pointers.has(e.pointerId)) this.pointers.set(e.pointerId, p);
    if (e.pointerType !== 'touch') this.hover = w;

    if (!drag || !this.pointers.has(e.pointerId)) {
      if (this.tool.id === 'select' && !this.space) {
        const t = this.hit(w);
        this.setCursor(t ? (this.canDrag(t) ? 'grab' : 'pointer') : this.doorAt(w) && !this.viewer.preview ? 'pointer' : 'default');
      } else this.setCursor();
      if (['paint', 'fog', 'stamp'].includes(this.tool.id)) this.request();
      return;
    }
    if (drag.mode === 'pinch') {
      if (this.pointers.size < 2) return;
      const [a, b] = [...this.pointers.values()];
      const d = Math.hypot(a.x - b.x, a.y - b.y) || 1, mid = { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 };
      this.cam.x -= (mid.x - drag.mid.x) / this.cam.s; this.cam.y -= (mid.y - drag.mid.y) / this.cam.s;
      this.zoom(d / drag.d, mid.x, mid.y);
      drag.d = d; drag.mid = mid;
      return;
    }
    if (drag.mode === 'none') return;
    if (!drag.moved) {
      if (Math.hypot(p.x - drag.start.x, p.y - drag.start.y) < (drag.touch ? 8 : 4) && !['stroke', 'draw', 'measure'].includes(drag.mode)) return;
      drag.moved = true;
      clearTimeout(this.pressTimer);
      if (drag.mode === 'empty') {
        const box = this.viewer.gm && !this.viewer.preview && (!drag.touch || drag.long);
        drag.mode = box ? 'box' : 'pan';
        drag.last = drag.start;
      }
      drag.long = false;
      if (drag.mode === 'tokens') this.dirty = true;
      this.setCursor();
    }
    drag.to = w;
    if (drag.mode === 'pan') {
      this.cam.x -= (p.x - drag.last.x) / this.cam.s; this.cam.y -= (p.y - drag.last.y) / this.cam.s;
      drag.last = p;
      this.needFit = false;
      this.clampCam();
      this.dirty = true;
    } else if (drag.mode === 'tokens') {
      const main = drag.items.find((t) => t.id === drag.primary) || drag.items[0];
      if (!main) return;
      const snapped = this.snap(main, main.x + w.x - drag.from.x, main.y + w.y - drag.from.y, e.altKey);
      const dx = snapped.x - main.x, dy = snapped.y - main.y;
      for (const t of drag.items) drag.pos.set(t.id, t === main ? snapped : this.snap(t, t.x + dx, t.y + dy, true));
    } else if (drag.mode === 'stroke') {
      const steps = Math.max(1, Math.ceil(Math.hypot(w.x - drag.prev?.x || 0, w.y - drag.prev?.y || 0) * 2));
      const from = drag.prev || drag.from;
      for (let i = 1; i <= steps; i++) for (const c of this.brush({ x: from.x + ((w.x - from.x) * i) / steps, y: from.y + ((w.y - from.y) * i) / steps })) drag.cells.add(c);
      drag.prev = w;
    } else if (drag.mode === 'draw') {
      const s = drag.shape;
      if (s.kind === 'free') {
        const n = s.pts.length;
        if (Math.hypot(w.x - s.pts[n - 2], w.y - s.pts[n - 1]) > 0.07 && n < 1600) s.pts.push(w.x, w.y);
      } else { s.pts[2] = w.x; s.pts[3] = w.y; }
    } else if (drag.mode === 'erase') this.erase(w);
    else if (drag.mode === 'measure') {
      this.measure.b = this.measurePoint(w, e.altKey);
      const d = Math.hypot(this.measure.b.x - this.measure.a.x, this.measure.b.y - this.measure.a.y);
      this.opts.onTool?.({ type: 'measure', cells: d, distance: d * (this.scene.grid?.size ?? 1.5), unit: this.scene.grid?.unit || 'm' });
    }
    this.request();
  }

  onUp(e, cancelled = false) {
    if (!this.pointers.has(e.pointerId)) return;
    this.pointers.delete(e.pointerId);
    clearTimeout(this.pressTimer);
    const drag = this.drag;
    if (!drag || !this.scene) return;
    if (drag.mode === 'pinch') { if (!this.pointers.size) this.drag = null; return; }
    if (cancelled) { this.cancelDrag(); return; }
    const p = this.local(e), w = this.toWorld(p.x, p.y), sc = this.scene;
    this.drag = null;
    if (drag.long && !drag.moved) this.context(p);
    else if (drag.button === 2) { if (!drag.moved) this.context(p); }
    else if (drag.mode === 'empty') {
      if (drag.token) { /* nur ansehen */ }
      else {
        if (!drag.add) this.setSelection([]);
        const door = this.doorAt(w);
        if (door && !this.viewer.preview) this.emit({ type: 'door', scene: sc.id, x: door.x, y: door.y });
      }
    } else if (drag.mode === 'tokens') {
      if (drag.moved) {
        const moves = {};
        for (const t of drag.items) {
          const q = drag.pos.get(t.id);
          if (Math.abs(q.x - t.x) < 0.001 && Math.abs(q.y - t.y) < 0.001) continue;
          moves[t.id] = [q.x, q.y];
          this.pending.set(t.id, { x: q.x, y: q.y, until: performance.now() + 900 });
        }
        const ids = Object.keys(moves);
        if (ids.length === 1 && (drag.items.length === 1 || !this.viewer.gm)) this.emit({ type: 'token.move', scene: sc.id, id: ids[0], x: moves[ids[0]][0], y: moves[ids[0]][1] });
        else if (ids.length) this.emit({ type: 'tokens.move', scene: sc.id, moves });
        setTimeout(() => !this.dead && this.invalidate(), 950);
      } else if (this.sel.size > 1) this.setSelection([drag.primary]);
    } else if (drag.mode === 'box') {
      const x0 = Math.min(drag.from.x, w.x), x1 = Math.max(drag.from.x, w.x), y0 = Math.min(drag.from.y, w.y), y1 = Math.max(drag.from.y, w.y);
      const inside = this.tokens().filter((t) => !t.locked && t.x >= x0 && t.x <= x1 && t.y >= y0 && t.y <= y1);
      const figures = inside.filter((t) => t.layer !== 'prop');
      const picked = (figures.length ? figures : inside).map((t) => t.id);
      this.setSelection(drag.add ? [...this.sel, ...picked] : picked);
    } else if (drag.mode === 'stroke') this.commitCells(drag.cells);
    else if (drag.mode === 'area') {
      const cells = new Set();
      for (let y = Math.max(0, Math.floor(Math.min(drag.from.y, w.y))); y <= Math.min(sc.h - 1, Math.floor(Math.max(drag.from.y, w.y))); y++)
        for (let x = Math.max(0, Math.floor(Math.min(drag.from.x, w.x))); x <= Math.min(sc.w - 1, Math.floor(Math.max(drag.from.x, w.x))); x++) cells.add(y * sc.w + x);
      this.commitCells(cells);
    } else if (drag.mode === 'click' && !drag.moved) {
      const tool = this.tool.id;
      if (tool === 'ping') this.emit({ type: 'ping', x: w.x, y: w.y });
      else if (tool === 'paint' || tool === 'fog') this.commitCells(new Set(this.flood(w)));
      else if (tool === 'stamp' && this.viewer.gm) {
        const t = this.stampToken(w);
        if (t) {
          const id = uid('t');
          this.emit({ type: 'set', path: ['scenes', sc.id, 'tokens', id], value: { id, ...t } });
          this.opts.onTool?.({ type: 'stamp', id, x: t.x, y: t.y });
        }
      } else if (tool === 'draw') {
        const shape = { kind: 'text', pts: [w.x, w.y], color: this.tool.color || '#e9b949', width: this.tool.width || 4, text: this.tool.text || '', fill: false };
        if (shape.text) this.emit({ type: 'draw.add', scene: sc.id, draw: shape });
        else this.opts.onTool?.({ type: 'text', x: w.x, y: w.y, color: shape.color, width: shape.width });
      }
    } else if (drag.mode === 'draw') {
      const s = drag.shape;
      const long = s.kind === 'free' ? s.pts.length >= 4 : Math.hypot(s.pts[2] - s.pts[0], s.pts[3] - s.pts[1]) > 0.15;
      if (long) this.emit({ type: 'draw.add', scene: sc.id, draw: { ...s, pts: s.pts.map((v) => Math.round(v * 100) / 100) } });
    } else if (drag.mode === 'measure' && !drag.moved) this.measure = null;
    this.setCursor();
    this.invalidate();
  }

  onWheel(e) {
    if (!this.scene) return;
    e.preventDefault();
    const p = this.local(e);
    const unit = e.deltaMode === 1 ? 16 : e.deltaMode === 2 ? this.ch : 1;
    if (e.shiftKey && !e.ctrlKey) {
      this.cam.x += ((e.deltaX || e.deltaY) * unit) / this.cam.s;
      this.needFit = false; this.clampCam(); this.invalidate();
      return;
    }
    this.zoom(Math.exp(-clamp(e.deltaY * unit, -300, 300) * (e.ctrlKey ? 0.01 : 0.0016)), p.x, p.y);
  }
}

function roundRect(ctx, x, y, w, h, r) {
  ctx.beginPath();
  if (ctx.roundRect) ctx.roundRect(x, y, w, h, Math.min(r, w / 2, h / 2));
  else ctx.rect(x, y, w, h);
}
