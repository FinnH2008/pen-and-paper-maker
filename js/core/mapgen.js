// Karten-Generatoren. Ohne DOM, reproduzierbar per seed. Alles Begehbare hängt zusammen (Türen zählen als Durchgang).
import { TERRAIN, isWalkable } from '../data/terrain.js';
import { seeded, hashStr, clamp } from './util.js';

const themes = (...l) => l.map(([id, name]) => ({ id, name }));
export const GENERATORS = [
  { id: 'dungeon', name: 'Dungeon', desc: 'Räume und Gänge mit Türen, Schätzen und Gefahren.', themes: themes(['crypt', 'Gruft'], ['fortress', 'Verlies'], ['temple', 'Tempel'], ['sewer', 'Kanalisation']) },
  { id: 'cave', name: 'Höhle', desc: 'Verwinkelte Kammern im Fels.', themes: themes(['natural', 'Tropfsteinhöhle'], ['crystal', 'Kristallhöhle'], ['lava', 'Lavahöhle'], ['mine', 'Bergwerk']) },
  { id: 'forest', name: 'Wald', desc: 'Lichtungen, Pfade und ein Fluss.', themes: themes(['summer', 'Sommerwald'], ['autumn', 'Herbstwald'], ['winter', 'Winterwald'], ['swamp', 'Sumpfwald']) },
  { id: 'village', name: 'Dorf', desc: 'Häuser, Wege, Brunnen und Felder.', themes: themes(['farm', 'Bauerndorf'], ['winter', 'Winterdorf'], ['desert', 'Wüstendorf']) },
  { id: 'tavern', name: 'Innenraum', desc: 'Ein großes Haus mit mehreren Räumen.', themes: themes(['tavern', 'Taverne'], ['manor', 'Herrenhaus'], ['library', 'Bibliothek']) },
  { id: 'city', name: 'Stadtviertel', desc: 'Straßenzüge, Häuserblocks und ein Platz.', themes: themes(['medieval', 'Altstadt'], ['modern', 'Moderne Stadt'], ['cyber', 'Neonviertel']) },
  { id: 'island', name: 'Insel & Küste', desc: 'Strand, Meer und wildes Land.', themes: themes(['tropical', 'Tropeninsel'], ['coast', 'Hafenküste'], ['volcano', 'Vulkaninsel'], ['arctic', 'Eisinsel']) },
  { id: 'spaceship', name: 'Raumschiff', desc: 'Decks, Schleusen und Maschinenräume im All.', themes: themes(['freighter', 'Frachter'], ['station', 'Raumstation'], ['alien', 'Alienschiff'], ['lab', 'Forschungsschiff']) },
];

export const isPassable = (ch) => isWalkable(ch) || ch === 'D' || ch === 'O';
const N4 = [[0, -1], [1, 0], [0, 1], [-1, 0]];
const N8 = [...N4, [-1, -1], [1, -1], [1, 1], [-1, 1]];

/* ---------- Props: [art, Name, Farbe, Größe, Lichtradius] ---------- */
const PROP = {
  barrel: ['gi:barrel', 'Fass', '#c98c52', 0.85], barrels: ['gi:cellar-barrels', 'Fässer', '#c4854a', 1.05], crate: ['gi:wooden-crate', 'Kiste', '#c29456', 0.82],
  cargo: ['gi:cargo-crate', 'Frachtcontainer', '#c7813a', 0.95], chest: ['gi:chest', 'Truhe', '#d29c46', 0.8], lockedChest: ['gi:locked-chest', 'Verschlossene Truhe', '#c99a3e', 0.82],
  treasure: ['gi:open-treasure-chest', 'Schatztruhe', '#f0c64a', 0.95], coins: ['gi:coins-pile', 'Münzhaufen', '#f4cf52', 0.7], gem: ['em:gem-stone', 'Edelstein', '', 0.5],
  table: ['gi:round-table', 'Tisch', '#e6b374', 1.25], longtable: ['gi:table', 'Tisch', '#e0aa6a', 1.2], chair: ['gi:wooden-chair', 'Stuhl', '#d9a063', 0.75], stool: ['gi:bar-stool', 'Hocker', '#d9a063', 0.65],
  bed: ['gi:bed', 'Bett', '#c25648', 1.15], bunk: ['gi:bunk-beds', 'Stockbett', '#8d9aa8', 1.05], shelf: ['gi:bookshelf', 'Regal', '#d39a5e', 1], books: ['em:books', 'Bücher', '', 0.55],
  candles: ['gi:candles', 'Kerzen', '#f6dc92', 0.6, 2.5], candelabra: ['gi:candle-holder', 'Kerzenleuchter', '#f0d080', 0.7, 3], torch: ['gi:torch', 'Fackel', '#ffb347', 0.62, 4],
  brazier: ['gi:fire-bowl', 'Feuerschale', '#ff9a3c', 0.9, 5], campfire: ['gi:campfire', 'Lagerfeuer', '#ff8a2a', 1.15, 6], hearth: ['em:fire', 'Kaminfeuer', '', 0.8, 5],
  altar: ['gi:star-altar', 'Altar', '#d6cfbd', 1.5, 2], sarcophagus: ['gi:sarcophagus', 'Sarkophag', '#c2b99f', 1.2], coffin: ['em:coffin', 'Sarg', '', 1], tombstone: ['gi:tombstone', 'Grabstein', '#aeb4b0', 0.75],
  bones: ['gi:crossed-bones', 'Gebeine', '#e4dac0', 0.55], skull: ['em:skull', 'Schädel', '', 0.45], web: ['gi:cobweb', 'Spinnweben', '#cfd4d4', 1],
  bust: ['gi:stone-bust', 'Statue', '#cfccc2', 0.95], throne: ['gi:stone-throne', 'Thron', '#d4ab4e', 1.3], weapons: ['gi:crossed-swords', 'Waffenständer', '#c4ced6', 0.8],
  anvil: ['gi:anvil', 'Amboss', '#8d979e', 0.8], cauldron: ['gi:cauldron', 'Kessel', '#6d767d', 0.85], pot: ['gi:camp-cooking-pot', 'Kochtopf', '#8a9096', 0.8],
  well: ['gi:well', 'Brunnen', '#b9b4a8', 1.6], thruster: ['gi:rocket-thruster', 'Triebwerk', '#7ef4ff', 1.6, 3], bush: ['gi:berry-bush', 'Strauch', '#639a4c', 0.9],
  mushrooms: ['gi:mushrooms-cluster', 'Leuchtpilze', '#9ff0b4', 0.8, 2], mushroom: ['em:brown-mushroom', 'Pilz', '', 0.6], toadstool: ['em:mushroom', 'Fliegenpilz', '', 0.55],
  crystal: ['gi:crystal-cluster', 'Kristalle', '#8ef0f8', 0.95, 3], crystal2: ['gi:crystal-growth', 'Kristallader', '#d29cff', 0.9, 2.5], rock: ['em:rock', 'Felsbrocken', '', 0.85],
  log: ['gi:log', 'Baumstamm', '#a8743f', 1.1], stump: ['gi:axe-in-stump', 'Hackklotz', '#a8743f', 0.8], tent: ['gi:camping-tent', 'Zelt', '#d8b274', 1.8], wagon: ['gi:old-wagon', 'Karren', '#a8743f', 1.6],
  wheat: ['gi:wheat', 'Weizen', '#e8c45c', 0.85], pumpkin: ['gi:pumpkin', 'Kürbis', '#ee8a2e', 0.65], fence: ['gi:wooden-fence', 'Zaun', '#b08452', 1],
  boat: ['gi:small-fishing-sailboat', 'Fischerboot', '#c49a68', 2.2], wreck: ['gi:ship-wreck', 'Schiffswrack', '#8a6a4a', 3], anchor: ['em:anchor', 'Anker', '', 0.8],
  piano: ['gi:grand-piano', 'Flügel', '#4a4654', 1.6], potion: ['gi:round-potion', 'Trank', '#e070c0', 0.5], alembic: ['em:alembic', 'Destille', '', 0.65],
  globe: ['em:globe-showing-europe-africa', 'Globus', '', 0.75], scroll: ['em:scroll', 'Schriftrolle', '', 0.5], beer: ['em:beer-mug', 'Bierkrug', '', 0.4], bread: ['em:bread', 'Brot', '', 0.45], meat: ['em:meat-on-bone', 'Braten', '', 0.5],
  oak: ['em:deciduous-tree', 'Laubbaum', '', 1.8], pine: ['em:evergreen-tree', 'Tanne', '', 1.8], palm: ['em:palm-tree', 'Palme', '', 1.9], cactus: ['em:cactus', 'Kaktus', '', 1],
  flower: ['em:sunflower', 'Sonnenblume', '', 0.6], leaf: ['em:fallen-leaf', 'Laub', '', 0.5], herb: ['em:potted-plant', 'Topfpflanze', '', 0.65], shell: ['em:spiral-shell', 'Muschel', '', 0.4], crab: ['em:crab', 'Krabbe', '', 0.5],
  snowman: ['em:snowman-without-snow', 'Schneemann', '', 0.9], igloo: ['gi:igloo', 'Iglu', '#f0f6fa', 2],
  car: ['em:automobile', 'Auto', '', 1.6], truck: ['em:delivery-truck', 'Lieferwagen', '', 1.8], taxi: ['em:taxi', 'Taxi', '', 1.6], bench: ['gi:park-bench', 'Bank', '#a8743f', 1], trash: ['gi:trash-can', 'Mülltonne', '#8d989e', 0.65],
  lamp: ['gi:street-light', 'Laterne', '#f4e2a8', 1, 5], neonlamp: ['gi:street-light', 'Neonlaterne', '#5ef0e8', 1, 5],
  console: ['em:desktop-computer', 'Konsole', '', 0.85, 1.5], radar: ['gi:radar-sweep', 'Sensorpult', '#6ef0c8', 1, 2], server: ['gi:server-rack', 'Serverschrank', '#9fb6c4', 0.9],
  reactor: ['gi:reactor', 'Reaktor', '#6ef4ff', 2, 6], cryo: ['gi:cryo-chamber', 'Kryokapsel', '#b4e8f8', 1.1, 1.5], pod: ['gi:egg-pod', 'Kokon', '#b6e25a', 1, 2], egg: ['gi:alien-egg', 'Alien-Ei', '#c89adc', 0.8],
  pipes: ['gi:pipes', 'Rohre', '#aab4ba', 0.9], desk: ['gi:desk', 'Schreibtisch', '#a8845c', 1], sofa: ['gi:sofa', 'Sofa', '#7a94c0', 1.2], microscope: ['em:microscope', 'Mikroskop', '', 0.65],
  biohazard: ['em:biohazard', 'Gefahrstoff', '', 0.6], fuel: ['gi:fuel-tank', 'Tank', '#d8804a', 1], stove: ['gi:gas-stove', 'Herd', '#c8ccd0', 0.9],
  minecart: ['gi:mine-wagon', 'Lore', '#b09070', 1], ladder: ['gi:ladder', 'Leiter', '#b8905c', 1],
};

/* ---------- Zufall und Rauschen ---------- */
function random(seedNum) {
  const r = seeded(seedNum);
  const rng = () => r();
  rng.int = (a, b) => a + Math.floor(r() * (b - a + 1));
  rng.pick = (l) => l[Math.floor(r() * l.length)];
  rng.chance = (p) => r() < p;
  rng.shuffle = (l) => { for (let i = l.length - 1; i > 0; i--) { const j = Math.floor(r() * (i + 1)); [l[i], l[j]] = [l[j], l[i]]; } return l; };
  return rng;
}
function makeNoise(seedNum) {
  const h = (x, y) => { let v = Math.imul(x, 374761393) ^ Math.imul(y, 668265263) ^ Math.imul(seedNum | 0, 1442695041); v = Math.imul(v ^ (v >>> 13), 1274126177); return ((v ^ (v >>> 16)) >>> 0) / 4294967296; };
  const n = (x, y) => {
    const xi = Math.floor(x), yi = Math.floor(y), xf = x - xi, yf = y - yi, u = xf * xf * (3 - 2 * xf), v = yf * yf * (3 - 2 * yf);
    const a = h(xi, yi), b = h(xi + 1, yi), c = h(xi, yi + 1), d = h(xi + 1, yi + 1);
    return a + (b - a) * u + (c - a) * v + (a - b - c + d) * u * v;
  };
  return (x, y, f = 0.15) => n(x * f, y * f) * 0.65 + n(x * f * 2.3 + 17, y * f * 2.3 + 5) * 0.25 + n(x * f * 5 + 3, y * f * 5 + 31) * 0.1;
}

/* ---------- Raster ---------- */
class Grid {
  constructor(w, h, ch) { this.w = w; this.h = h; this.a = new Array(w * h).fill(ch); }
  in(x, y) { return x >= 0 && y >= 0 && x < this.w && y < this.h; }
  get(x, y) { return this.in(x, y) ? this.a[y * this.w + x] : null; }
  set(x, y, ch) { if (this.in(x, y)) this.a[y * this.w + x] = ch; }
  rect(x, y, w, h, ch) { for (let j = y; j < y + h; j++) for (let i = x; i < x + w; i++) this.set(i, j, ch); }
  disc(cx, cy, r, ch, noise, rough = 0) {
    for (let y = Math.floor(cy - r - 2); y <= cy + r + 2; y++) for (let x = Math.floor(cx - r - 2); x <= cx + r + 2; x++) {
      const d = Math.hypot(x - cx, y - cy) + (noise ? (noise(x, y, 0.4) - 0.5) * rough : 0);
      if (d <= r) this.set(x, y, ch);
    }
  }
  each(fn) { for (let y = 0; y < this.h; y++) for (let x = 0; x < this.w; x++) fn(x, y, this.a[y * this.w + x]); }
  rows() { const out = []; for (let y = 0; y < this.h; y++) out.push(this.a.slice(y * this.w, (y + 1) * this.w).join('')); return out; }
}

function components(g) {
  const label = new Int32Array(g.w * g.h).fill(-1), comps = [];
  for (let i = 0; i < g.a.length; i++) {
    if (label[i] >= 0 || !isPassable(g.a[i])) continue;
    const cells = [i]; label[i] = comps.length;
    for (let k = 0; k < cells.length; k++) {
      const x = cells[k] % g.w, y = (cells[k] / g.w) | 0;
      for (const [dx, dy] of N4) {
        const nx = x + dx, ny = y + dy, n = ny * g.w + nx;
        if (g.in(nx, ny) && label[n] < 0 && isPassable(g.a[n])) { label[n] = comps.length; cells.push(n); }
      }
    }
    comps.push(cells);
  }
  return { label, comps };
}

// Verbindet getrennte Gebiete: winzige werden zugeschüttet, größere über den billigsten Weg angeschlossen.
// cost(ch,x,y): Aufwand, ein Hindernis zu durchbrechen (Infinity = nie); carve(ch,x,y): neues Zeichen; fill(ch): Zeichen zum Zuschütten.
function connect(g, { cost = () => 5, carve, fill, minSize = 6, after }) {
  for (let guard = 0; guard < 400; guard++) {
    const { label, comps } = components(g);
    if (comps.length <= 1) return;
    let main = 0;
    comps.forEach((c, i) => { if (c.length > comps[main].length) main = i; });
    let did = false;
    comps.forEach((c, i) => {
      if (i !== main && c.length < minSize && fill) { for (const k of c) g.a[k] = fill(g.a[k], k % g.w, (k / g.w) | 0); did = true; }
    });
    if (did) continue;
    const other = main === 0 ? 1 : 0;
    // Dijkstra mit kleinen Kosten (Eimer-Warteschlange)
    const dist = new Float64Array(g.w * g.h).fill(Infinity), prev = new Int32Array(g.w * g.h).fill(-1), buckets = [];
    const push = (i, d) => { (buckets[d] ||= []).push(i); };
    for (const k of comps[other]) { dist[k] = 0; push(k, 0); }
    let hit = -1;
    for (let d = 0; d < buckets.length && hit < 0; d++) {
      for (let q = 0; buckets[d] && q < buckets[d].length; q++) {
        const k = buckets[d][q];
        if (dist[k] !== d) continue;
        if (label[k] >= 0 && label[k] !== other) { hit = k; break; }
        const x = k % g.w, y = (k / g.w) | 0;
        for (const [dx, dy] of N4) {
          const nx = x + dx, ny = y + dy;
          if (!g.in(nx, ny)) continue;
          const n = ny * g.w + nx, ch = g.a[n];
          const c = isPassable(ch) ? 1 : Math.round(cost(ch, nx, ny));
          if (!Number.isFinite(c)) continue;
          if (d + c < dist[n]) { dist[n] = d + c; prev[n] = k; push(n, d + c); }
        }
      }
    }
    if (hit < 0) { for (const k of comps[other]) g.a[k] = fill ? fill(g.a[k], k % g.w, (k / g.w) | 0) : '.'; continue; }
    for (let k = hit; k >= 0; k = prev[k]) if (!isPassable(g.a[k])) {
      const x = k % g.w, y = (k / g.w) | 0;
      g.a[k] = carve(g.a[k], x, y);
      after?.(x, y);
    }
  }
}

/* ---------- Kontext ---------- */
function makeCtx(w, h, rng, noise, density, fillCh) {
  const g = new Grid(w, h, fillCh);
  const tokens = [], used = new Set(), rooms = [];
  const nearDoor = (x, y) => N4.some(([dx, dy]) => { const c = g.get(x + dx, y + dy); return c === 'D' || c === 'O'; });
  const cellsOf = (x, y, size) => {
    const n = Math.max(1, Math.round(size)), out = [];
    for (let j = 0; j < n; j++) for (let i = 0; i < n; i++) out.push([x + i, y + j]);
    return out;
  };
  const free = (x, y, size = 1, any = false) => cellsOf(x, y, size).every(([i, j]) => g.in(i, j) && (any || isWalkable(g.get(i, j))) && !used.has(j * w + i) && !nearDoor(i, j) && g.get(i, j) !== 'S' && g.get(i, j) !== 'D' && g.get(i, j) !== 'O');
  // Setzt ein Prop mit linker oberer Zelle (x,y); gibt true zurück, wenn Platz war.
  const put = (key, x, y, extra = {}) => {
    const [art, name, color, size, light = 0] = PROP[key];
    const s = extra.size || size, n = Math.max(1, Math.round(s));
    if (!density || tokens.length >= 600 || !free(x, y, s, extra.any)) return false;
    for (const [i, j] of cellsOf(x, y, s)) used.add(j * w + i);
    const jit = extra.jitter || 0;
    tokens.push({
      layer: 'prop', name, art, color: extra.color || color, x: x + n / 2 + (rng() - 0.5) * jit, y: y + n / 2 + (rng() - 0.5) * jit,
      size: s, rot: extra.rot || 0, flip: !!extra.flip, char: '', hidden: false, locked: false, conds: {}, light: extra.light ?? light, vision: 0, info: '', link: null, z: extra.z || 0,
    });
    return true;
  };
  // Verstreut `count` Props auf zufällige passende Zellen.
  const sprinkle = (keys, count, test = () => true, extra) => {
    count = Math.round(count * density);
    const list = [].concat(keys);
    for (let i = 0, tries = 0; i < count && tries < count * 30; tries++) {
      const x = rng.int(0, w - 1), y = rng.int(0, h - 1);
      if (test(x, y, g.get(x, y)) && put(rng.pick(list), x, y, typeof extra === 'function' ? extra() : extra)) i++;
    }
  };
  // Zellen eines Raums, getrennt nach Wandplätzen und freier Mitte.
  const slots = (r) => {
    const wall = [], mid = [], corner = [];
    for (let y = r.y; y < r.y + r.h; y++) for (let x = r.x; x < r.x + r.w; x++) {
      if (!isWalkable(g.get(x, y))) continue;
      const blocked = N4.filter(([dx, dy]) => { const c = g.get(x + dx, y + dy); return c === null || (!isPassable(c)); });
      if (blocked.length >= 2 && blocked.some((b) => b[0]) && blocked.some((b) => b[1])) corner.push([x, y]);
      if (blocked.length) wall.push([x, y]); else mid.push([x, y]);
    }
    return { wall: rng.shuffle(wall), mid: rng.shuffle(mid), corner: rng.shuffle(corner) };
  };
  const along = (list, key, count, extra) => {
    let n = Math.round(count * density);
    for (const [x, y] of list) { if (n <= 0) break; if (put(key, x, y, extra)) n--; }
  };
  return { w, h, g, rng, noise, density, tokens, rooms, used, put, free, sprinkle, slots, along, spawn: { x: 1, y: 1 }, tint: 'day', weather: 'none' };
}

// Überlappungsfreie Rechtecke
const overlaps = (a, b, pad) => a.x < b.x + b.w + pad && a.x + a.w + pad > b.x && a.y < b.y + b.h + pad && a.y + a.h + pad > b.y;
function mst(points, rng, extra = 0) {
  const edges = [], inTree = [0], rest = points.map((_, i) => i).slice(1);
  const d = (a, b) => Math.hypot(points[a].x - points[b].x, points[a].y - points[b].y);
  while (rest.length) {
    let best = null;
    for (const a of inTree) for (const b of rest) if (!best || d(a, b) < best[2]) best = [a, b, d(a, b)];
    edges.push([best[0], best[1]]); inTree.push(best[1]); rest.splice(rest.indexOf(best[1]), 1);
  }
  const more = [];
  for (let a = 0; a < points.length; a++) for (let b = a + 1; b < points.length; b++) if (!edges.some((e) => (e[0] === a && e[1] === b) || (e[0] === b && e[1] === a))) more.push([a, b, d(a, b)]);
  more.sort((a, b) => a[2] - b[2]);
  for (const [a, b] of rng.shuffle(more.slice(0, extra * 3)).slice(0, extra)) edges.push([a, b]);
  return edges;
}
// Umrandet alle Bodenzellen, die an Leere grenzen, mit Mauern.
function wallAround(g, wall, voids = '.') {
  const add = [];
  g.each((x, y, c) => {
    if (c !== voids) return;
    if (N8.some(([dx, dy]) => { const n = g.get(x + dx, y + dy); return n !== null && n !== voids && !TERRAIN[n].blocks; })) add.push([x, y]);
  });
  for (const [x, y] of add) g.set(x, y, wall);
}
// Boden am Kartenrand schließen.
function sealEdge(g, ch) {
  g.each((x, y, c) => { if ((x === 0 || y === 0 || x === g.w - 1 || y === g.h - 1) && isPassable(c)) g.set(x, y, ch); });
}

// Brunnenbecken aus Wasser mit Figur in der Mitte.
function basin(c, x, y) {
  for (let j = -1; j <= 1; j++) for (let i = -1; i <= 1; i++) if (i || j) c.g.set(x + i, y + j, 'w');
  c.put('bust', x, y, { any: true });
}

/* ================= Dungeon ================= */
function dungeon(c, theme) {
  const { g, rng, w, h } = c;
  const T = {
    crypt: { floor: 'c', alt: 'r', wall: '#', tint: 'cave' },
    fortress: { floor: 'c', alt: 'h', wall: '#', tint: 'dusk' },
    temple: { floor: 't', alt: 'c', wall: '#', tint: 'cave' },
    sewer: { floor: 'c', alt: 'C', wall: 'B', tint: 'toxic' },
  }[theme];
  c.tint = T.tint;
  const rooms = [];
  const maxSide = clamp(Math.floor(Math.min(w, h) / 3), 4, 11);
  const target = Math.max(2, Math.round((w * h) / 95));
  for (let i = 0; i < target * 25 && rooms.length < target; i++) {
    const rw = rng.int(Math.min(4, maxSide), maxSide), rh = rng.int(Math.min(4, maxSide), Math.max(4, maxSide - 1));
    if (w - rw - 2 < 1 || h - rh - 2 < 1) continue;
    const r = { x: rng.int(1, w - rw - 1), y: rng.int(1, h - rh - 1), w: rw, h: rh };
    if (!rooms.some((o) => overlaps(r, o, 2))) rooms.push(r);
  }
  if (rooms.length < 2) rooms.splice(0, rooms.length, { x: 1, y: 1, w: Math.max(3, (w >> 1) - 2), h: Math.max(3, (h >> 1) - 1) }, { x: (w >> 1) + 1, y: (h >> 1) + 1, w: Math.max(3, w - (w >> 1) - 2), h: Math.max(3, h - (h >> 1) - 2) });
  for (const r of rooms) { r.cx = r.x + (r.w >> 1); r.cy = r.y + (r.h >> 1); }
  const centers = rooms.map((r) => ({ x: r.cx, y: r.cy }));
  const inRoom = (x, y) => rooms.some((r) => x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h);
  for (const r of rooms) {
    const floor = rng.chance(0.2) && theme !== 'temple' ? T.alt : T.floor;
    r.floor = floor;
    g.rect(r.x, r.y, r.w, r.h, floor);
    if (r.w >= 7 && r.h >= 7 && rng.chance(0.4)) for (const [i, j] of [[0, 0], [1, 0], [0, 1]]) for (const [sx, sy] of [[1, 1], [-1, 1], [1, -1], [-1, -1]]) {
      g.set((sx > 0 ? r.x + i : r.x + r.w - 1 - i), (sy > 0 ? r.y + j : r.y + r.h - 1 - j), '.');
    }
  }
  for (const [a, b] of mst(centers, rng, Math.max(1, rooms.length >> 3))) {
    let { x, y } = centers[a];
    const t = centers[b], xFirst = rng.chance(0.5);
    const step = () => { if (g.get(x, y) === '.') g.set(x, y, T.floor); };
    if (xFirst) { while (x !== t.x) { x += Math.sign(t.x - x); step(); } while (y !== t.y) { y += Math.sign(t.y - y); step(); } } else { while (y !== t.y) { y += Math.sign(t.y - y); step(); } while (x !== t.x) { x += Math.sign(t.x - x); step(); } }
  }
  wallAround(g, T.wall);
  // Türen an Raumeingängen
  const solidAt = (x, y) => { const ch = g.get(x, y); return ch === T.wall || ch === '.' || ch === null; };
  g.each((x, y, ch) => {
    if (ch !== T.floor || inRoom(x, y)) return;
    const horiz = solidAt(x - 1, y) && solidAt(x + 1, y) && (inRoom(x, y - 1) || inRoom(x, y + 1));
    const vert = solidAt(x, y - 1) && solidAt(x, y + 1) && (inRoom(x - 1, y) || inRoom(x + 1, y));
    if ((horiz || vert) && !N4.some(([dx, dy]) => 'DO'.includes(g.get(x + dx, y + dy) || '?')) && rng.chance(0.82)) g.set(x, y, rng.chance(0.78) ? 'D' : 'O');
  });

  const start = rooms.reduce((a, b) => (a.x + a.y < b.x + b.y ? a : b));
  const boss = rooms.reduce((a, b) => (Math.hypot(a.cx - start.cx, a.cy - start.cy) > Math.hypot(b.cx - start.cx, b.cy - start.cy) ? a : b));
  g.set(start.cx, start.cy, 'S');
  c.spawn = { x: start.cx + 1.5, y: start.cy + 0.5 };
  if (!isWalkable(g.get(start.cx + 1, start.cy))) c.spawn = { x: start.cx + 0.5, y: start.cy + 0.5 };

  const kinds = {
    crypt: ['Grabkammer', 'Beinhaus', 'Kapelle', 'Gruft'], fortress: ['Wachstube', 'Schlafsaal', 'Waffenkammer', 'Lager', 'Folterkammer'],
    temple: ['Gebetshalle', 'Bibliothek', 'Ritualraum', 'Novizenzellen'], sewer: ['Becken', 'Pumpenraum', 'Versteck', 'Sammelkanal'],
  }[theme];
  rooms.forEach((r, i) => {
    const name = r === start ? 'Eingang' : r === boss ? (theme === 'temple' ? 'Allerheiligstes' : 'Schatzkammer') : kinds[(i + rng.int(0, 9)) % kinds.length];
    c.rooms.push({ x: r.x, y: r.y, w: r.w, h: r.h, name });
    // Säulen in großen Hallen
    if (r !== start && r.w >= 7 && r.h >= 6 && rng.chance(0.65)) {
      for (const px of [r.x + 2, r.x + r.w - 3]) for (let py = r.y + 2; py <= r.y + r.h - 3; py += 3) g.set(px, py, T.wall);
    }
    if (theme === 'temple' && (r === boss || rng.chance(0.4))) g.rect(r.cx - (r.w > 5 ? 1 : 0), r.y + 1, r.w > 5 ? 2 : 1, r.h - 2, r === boss ? 'k' : rng.pick(['k', 'K']));
    if (theme === 'sewer' && r !== start && r.w >= 5 && r.h >= 5 && rng.chance(0.6)) {
      const liquid = rng.chance(0.3) ? 'Y' : 'w';
      for (let y = r.y + 1; y < r.y + r.h - 1; y++) for (let x = r.x + 1; x < r.x + r.w - 1; x++) if (isWalkable(g.get(x, y))) g.set(x, y, liquid);
      if (r.w > 5) g.rect(r.cx, r.y + 1, 1, r.h - 2, 'h');
    }
    const s = c.slots(r);
    const big = r.w * r.h;
    c.along(s.corner, theme === 'sewer' ? 'torch' : theme === 'temple' ? 'brazier' : 'torch', r === boss ? 4 : rng.int(1, 2));
    if (r === start) { c.along(s.wall, 'crate', 1); return; }
    if (r === boss) {
      c.put(theme === 'temple' ? 'altar' : 'throne', r.cx - (theme === 'temple' ? 1 : 0), r.y) || c.put('altar', r.cx, r.cy);
      c.along(s.wall, 'treasure', 1); c.along(s.wall, 'coins', 4); c.along(s.wall, 'lockedChest', 1); c.along(s.mid, 'gem', 2);
      return;
    }
    switch (name) {
      case 'Grabkammer': case 'Gruft': for (let y = r.y + 1; y < r.y + r.h - 1; y += 3) for (let x = r.x + 1; x < r.x + r.w - 1; x += 3) if (c.density) c.put('sarcophagus', x, y); c.along(s.wall, 'candles', 1); break;
      case 'Beinhaus': c.along(s.wall, 'bones', big / 6); c.along(s.wall, 'skull', big / 9); c.along(s.corner, 'web', 2); c.along(s.mid, 'coffin', 1); break;
      case 'Kapelle': case 'Ritualraum': case 'Gebetshalle': c.put('altar', r.cx, r.y + 1) || c.put('altar', r.cx, r.cy); c.along(s.wall, 'candelabra', 2); c.along(s.wall, 'bust', 2); break;
      case 'Wachstube': c.put('table', r.cx, r.cy); c.put('chair', r.cx - 1, r.cy); c.put('chair', r.cx + 1, r.cy); c.along(s.wall, 'weapons', 2); c.along(s.wall, 'barrel', 2); break;
      case 'Schlafsaal': case 'Novizenzellen': c.along(s.wall, 'bed', big / 8); c.along(s.wall, 'chest', 2); break;
      case 'Waffenkammer': c.along(s.wall, 'weapons', big / 7); c.along(s.wall, 'anvil', 1); c.along(s.mid, 'crate', 2); break;
      case 'Lager': case 'Versteck': c.along(s.wall, 'crate', big / 8); c.along(s.wall, 'barrel', big / 10); c.along(s.wall, 'chest', 1); break;
      case 'Folterkammer': c.along(s.wall, 'bones', 3); c.along(s.mid, 'cauldron', 1); c.along(s.wall, 'skull', 2); c.along(s.mid, 'longtable', 1); break;
      case 'Bibliothek': c.along(s.wall, 'shelf', big / 6); c.put('table', r.cx, r.cy); c.along(s.mid, 'books', 2); c.along(s.wall, 'scroll', 1); break;
      default: c.along(s.wall, 'barrel', 3); c.along(s.wall, 'bones', 2); c.along(s.corner, 'web', 1); c.along(s.wall, 'pipes', 2); break;
    }
    if (rng.chance(0.25)) c.along(s.corner, 'web', 1);
  });
  c.sprinkle(['bones', 'skull'], rooms.length * 0.5, (x, y) => !inRoom(x, y));
  connect(g, { cost: (ch) => (ch === T.wall ? 6 : 10), carve: () => T.floor, fill: () => T.wall });
  return rooms;
}

/* ================= Höhle ================= */
function cave(c, theme) {
  const { g, rng, noise, w, h } = c;
  const T = {
    natural: { floor: 'r', patch: 'e', pool: 'w', deep: 'W', tint: 'cave' },
    crystal: { floor: 'r', patch: 'a', pool: 'i', deep: 'w', tint: 'cave' },
    lava: { floor: 'a', patch: 'r', pool: 'l', deep: 'l', tint: 'cave' },
    mine: { floor: 'e', patch: 'p', pool: 'w', deep: 'w', tint: 'cave' },
  }[theme];
  c.tint = T.tint;
  if (theme === 'lava') c.weather = 'embers';
  const chambers = [];
  const target = Math.max(3, Math.round((w * h) / 140));
  const maxR = clamp(Math.min(w, h) / 7, 2, 6);
  for (let i = 0; i < target * 30 && chambers.length < target; i++) {
    const r = theme === 'mine' ? rng.int(2, 3) : 2 + rng() * (maxR - 2);
    const x = rng.int(3, w - 4), y = rng.int(3, h - 4);
    if (!chambers.some((o) => Math.hypot(o.x - x, o.y - y) < o.r + r + 1.5)) chambers.push({ x, y, r });
  }
  if (chambers.length < 2) chambers.push({ x: 3, y: 3, r: 2 }, { x: w - 4, y: h - 4, r: 2 });
  for (const ch of chambers) g.disc(ch.x, ch.y, ch.r, T.floor, theme === 'mine' ? null : noise, ch.r * 1.4);
  for (const [a, b] of mst(chambers, rng, chambers.length >> 2)) {
    const A = chambers[a], B = chambers[b], len = Math.ceil(Math.hypot(B.x - A.x, B.y - A.y) * 1.5);
    for (let i = 0; i <= len; i++) {
      const t = i / len, wob = theme === 'mine' ? 0 : Math.sin(t * Math.PI);
      let x = A.x + (B.x - A.x) * t + (noise(i, a * 9 + 3, 0.18) - 0.5) * 6 * wob, y = A.y + (B.y - A.y) * t + (noise(i, b * 9 + 50, 0.18) - 0.5) * 6 * wob;
      if (theme === 'mine') { const half = i <= len / 2; x = half ? A.x + (B.x - A.x) * t * 2 : B.x; y = half ? A.y : A.y + (B.y - A.y) * (t - 0.5) * 2; }
      g.disc(x, y, theme === 'mine' ? 0.8 : 1 + noise(i, 7, 0.2) * 0.8, T.floor);
    }
  }
  // Rand schließen, restlicher Stein ist Fels
  g.each((x, y, ch) => { if (ch === '.' || x === 0 || y === 0 || x === w - 1 || y === h - 1) g.set(x, y, 'R'); });
  // Glätten
  if (theme !== 'mine') for (let it = 0; it < 1; it++) {
    const next = g.a.slice();
    g.each((x, y, ch) => {
      if (x === 0 || y === 0 || x === w - 1 || y === h - 1) return;
      let walls = 0;
      for (const [dx, dy] of N8) if (g.get(x + dx, y + dy) === 'R') walls++;
      if (ch === 'R' && walls <= 2) next[y * w + x] = T.floor; else if (ch !== 'R' && walls >= 6) next[y * w + x] = 'R';
    });
    g.a = next;
  }
  // Untergrundflecken und Teiche
  g.each((x, y, ch) => {
    if (ch !== T.floor) return;
    if (noise(x + 100, y, 0.17) > 0.62) g.set(x, y, T.patch);
  });
  const level = (theme === 'lava' ? 0.62 : theme === 'mine' ? 0.8 : 0.66) + (Math.min(w, h) < 18 ? 0.14 : 0);   // kleine Höhlen: kaum Teiche
  g.each((x, y, ch) => {
    if (ch === 'R') return;
    const n = noise(x, y + 200, 0.14);
    if (n > level) g.set(x, y, n > level + 0.08 ? T.deep : T.pool);
  });
  if (theme === 'mine') g.each((x, y, ch) => { if (ch !== 'R' && (x * 7 + y * 3) % 11 === 0 && noise(x, y, 0.3) > 0.5) g.set(x, y, 'h'); });
  const join = {
    cost: (ch, x, y) => (x === 0 || y === 0 || x === w - 1 || y === h - 1 ? Infinity : ch === 'R' ? 6 : 3),
    carve: (ch) => (ch === 'l' || ch === 'W' ? (theme === 'lava' ? 'r' : 'w') : T.floor),
  };
  connect(g, { ...join, fill: () => 'R' });
  // Eingang: am weitesten links liegende Kammer bis zum Rand
  const entry = chambers.reduce((a, b) => (a.x < b.x ? a : b));
  const ey = clamp(Math.round(entry.y), 1, h - 2);
  for (let x = 0; x <= Math.round(entry.x); x++) {
    for (const yy of [ey, ey + (ey < h - 2 ? 1 : -1)]) if (!isPassable(g.get(x, yy))) g.set(x, yy, T.floor);
  }
  connect(g, { ...join, minSize: 0 });
  // Zu wenig Platz (kleine Karten): tiefe Teiche trockenlegen und Kammern weiten
  const room = () => g.a.filter(isPassable).length;
  if (room() < w * h * 0.2) {
    g.each((x, y, ch) => { if (ch === 'l' || ch === 'W') g.set(x, y, T.patch); });
    for (let i = 0; i < 12 && room() < w * h * 0.2; i++) g.disc(rng.int(3, w - 4), rng.int(3, h - 4), 2, T.floor);
    g.each((x, y) => { if (x === 0 || y === 0 || x === w - 1 || y === h - 1) { if (!(x === 0 && (y === ey || y === ey + (ey < h - 2 ? 1 : -1)))) g.set(x, y, 'R'); } });
    connect(g, { ...join, minSize: 0 });
  }
  c.spawn = { x: 1.5, y: ey + 0.5 };
  chambers.forEach((ch, i) => {
    const r = Math.ceil(ch.r);
    const room = { x: clamp(ch.x - r, 0, w - 1), y: clamp(ch.y - r, 0, h - 1), w: 0, h: 0, name: ch === entry ? 'Eingang' : `${theme === 'mine' ? 'Stollen' : 'Kammer'} ${i + 1}` };
    room.w = Math.min(w - room.x, r * 2 + 1); room.h = Math.min(h - room.y, r * 2 + 1);
    c.rooms.push(room);
    const s = c.slots(room);
    if (ch === entry) { c.along(s.wall, 'torch', 1); return; }
    switch (theme) {
      case 'crystal': c.along(s.wall, 'crystal', rng.int(2, 4)); c.along(s.wall, 'crystal2', rng.int(1, 3)); c.along(s.wall, 'rock', 2); break;
      case 'lava': c.along(s.wall, 'rock', rng.int(2, 4)); c.along(s.wall, 'bones', 1); if (rng.chance(0.3)) c.along(s.mid, 'brazier', 1); break;
      case 'mine': c.along(s.corner, 'torch', 2); c.along(s.mid, 'minecart', 1); c.along(s.wall, 'crate', 2); c.along(s.wall, 'gem', rng.int(0, 2)); c.along(s.wall, 'barrel', 1); break;
      default:
        c.along(s.wall, 'rock', rng.int(2, 4)); c.along(s.wall, 'mushrooms', rng.int(0, 2)); c.along(s.wall, 'mushroom', rng.int(0, 2));
        if (rng.chance(0.3)) { c.along(s.mid, 'campfire', 1); c.along(s.mid, 'bones', 2); } else if (rng.chance(0.3)) c.along(s.wall, 'chest', 1);
    }
  });
  c.sprinkle(theme === 'crystal' ? ['gem', 'rock'] : ['rock', 'bones', 'rock', 'skull'], (w * h) / 110, (x, y) => N4.some(([dx, dy]) => g.get(x + dx, y + dy) === 'R'));
}

/* ================= Wald ================= */
function wanderPath(c, vertical, offset, amp, width, paint) {
  const { noise, w, h } = c;
  const len = vertical ? h : w, span = vertical ? w : h, pts = [];
  for (let i = 0; i < len; i++) {
    const p = clamp(Math.round(offset * span + (noise(i, offset * 97, 0.11) - 0.5) * amp * 1.7 + Math.sin(i * 0.21 + offset * 9) * amp * 0.24), 1, span - 2);
    const prev = pts.length ? pts[pts.length - 1] : p;
    for (let k = Math.min(prev, p); k <= Math.max(prev, p) + width - 1; k++) vertical ? paint(k, i) : paint(i, k);
    pts.push(p);
  }
  return pts;
}

function forest(c, theme) {
  const { g, rng, noise, w, h } = c;
  const T = {
    summer: { base: 'g', alt: 'G', floor: 'f', path: 'p', water: 'w', tree: 'oak', tree2: 'pine' },
    autumn: { base: 'f', alt: 'g', floor: 'e', path: 'p', water: 'w', tree: 'oak', tree2: 'pine' },
    winter: { base: 'n', alt: 'n', floor: 'r', path: 'p', water: 'i', tree: 'pine', tree2: 'pine' },
    swamp: { base: 'f', alt: 'm', floor: 'G', path: 'e', water: 'm', tree: 'oak', tree2: 'pine' },
  }[theme];
  c.weather = { summer: 'none', autumn: 'leaves', winter: 'snow', swamp: 'fog' }[theme];
  c.tint = theme === 'swamp' ? 'toxic' : 'day';
  g.each((x, y) => {
    const a = noise(x, y, 0.13), b = noise(x + 300, y + 120, 0.11);
    g.set(x, y, a > 0.63 ? T.alt : b > 0.6 ? T.floor : T.base);
  });
  if (theme === 'swamp') g.each((x, y) => { const n = noise(x + 77, y + 9, 0.14); if (n > 0.66) g.set(x, y, 'W'); else if (n > 0.55) g.set(x, y, 'w'); });
  // Dickicht, am Kartenrand dichter
  g.each((x, y, ch) => {
    const edge = Math.min(x, y, w - 1 - x, h - 1 - y) / Math.max(4, Math.min(w, h) * 0.22);
    const n = noise(x + 500, y + 41, 0.19) + Math.max(0, 1 - edge) * 0.2;
    if (n > 0.66 && ch !== 'W' && ch !== 'w') g.set(x, y, 'b');
  });
  // Lichtung
  const clear = { x: rng.int(Math.floor(w * 0.3), Math.floor(w * 0.7)), y: rng.int(Math.floor(h * 0.3), Math.floor(h * 0.7)), r: clamp(Math.min(w, h) * 0.16, 3, 8) };
  g.disc(clear.x, clear.y, clear.r, T.base, noise, 3);
  g.disc(clear.x, clear.y, 1.6, T.path === 'p' ? 'e' : T.path, noise, 2);
  // Fluss
  const vert = rng.chance(0.5);
  const riverAt = rng.chance(0.5) ? 0.18 + rng() * 0.1 : 0.72 + rng() * 0.1;
  const river = new Set();
  if (theme !== 'swamp' || rng.chance(0.5)) {
    const rw = w >= 28 && h >= 28 ? 3 : 2;
    wanderPath(c, vert, riverAt, Math.min(w, h) * 0.3, rw, (x, y) => { if (g.in(x, y)) { g.set(x, y, T.water); river.add(y * w + x); } });
    for (const i of river) { const x = i % w, y = (i / w) | 0; for (const [dx, dy] of N4) { const n = g.get(x + dx, y + dy); if (n && n !== T.water && rng.chance(0.4)) g.set(x + dx, y + dy, theme === 'winter' ? 'n' : theme === 'swamp' ? 'm' : 's'); } }
  }
  // Weg quer zum Fluss, mit Brücke
  const pathCells = [];
  const track = (x, y) => {
    if (!g.in(x, y)) return;
    const i = y * w + x;
    g.set(x, y, river.has(i) ? 'h' : T.path);
    pathCells.push([x, y]);
  };
  const at = 0.3 + rng() * 0.4;
  wanderPath(c, !vert, at, Math.min(w, h) * 0.35, 2, track);
  // Brücke als sauberes Rechteck über den Fluss
  const span = g.a.map((ch, i) => (ch === 'h' && river.has(i) ? i : -1)).filter((i) => i >= 0);
  if (span.length) {
    const along = span.map((i) => (vert ? i % w : (i / w) | 0)), across = span.map((i) => (vert ? (i / w) | 0 : i % w));
    const a0 = Math.min(...along), a1 = Math.max(...along), c0 = Math.min(...across), c1 = Math.min(Math.max(...across), c0 + 3);
    for (const i of span) g.a[i] = T.water;
    for (let a = a0; a <= a1; a++) for (let b = c0; b <= c1; b++) vert ? g.set(a, b, 'h') : g.set(b, a, 'h');
  }
  // Stichweg zur Lichtung
  let [sx, sy] = pathCells.reduce((b, p) => (Math.hypot(p[0] - clear.x, p[1] - clear.y) < Math.hypot(b[0] - clear.x, b[1] - clear.y) ? p : b));
  while (sx !== clear.x || sy !== clear.y) {
    if (sx !== clear.x && (sy === clear.y || rng.chance(0.5))) sx += Math.sign(clear.x - sx); else sy += Math.sign(clear.y - sy);
    if (g.get(sx, sy) !== 'h' && Math.hypot(sx - clear.x, sy - clear.y) > 1.6) g.set(sx, sy, river.has(sy * w + sx) ? 'h' : T.path);
  }
  connect(g, { cost: (ch) => (ch === 'b' ? 4 : 6), carve: (ch) => (ch === 'W' ? 'w' : T.floor), fill: (ch) => (ch === 'W' ? 'W' : 'b') });
  const first = pathCells.find(([x, y]) => isWalkable(g.get(x, y))) || [clear.x, clear.y];
  c.spawn = { x: first[0] + 0.5, y: first[1] + 0.5 };
  c.rooms.push({ x: Math.max(0, clear.x - Math.round(clear.r)), y: Math.max(0, clear.y - Math.round(clear.r)), w: Math.round(clear.r * 2), h: Math.round(clear.r * 2), name: 'Lichtung' });
  // Lager auf der Lichtung
  c.put('campfire', clear.x, clear.y);
  c.put('tent', clear.x - 4, clear.y - 3) || c.put('tent', clear.x + 2, clear.y - 3);
  if (rng.chance(0.6)) c.put('tent', clear.x + 2, clear.y + 1);
  c.put('log', clear.x - 2, clear.y + 1); c.put('log', clear.x + 2, clear.y, { rot: 90 }); c.put('crate', clear.x - 3, clear.y + 1); c.put('stump', clear.x + 1, clear.y - 2);
  const open = (x, y, ch) => ch !== T.path && ch !== 'h' && ch !== 'w' && ch !== 'i' && Math.hypot(x - clear.x, y - clear.y) > clear.r;
  c.sprinkle([T.tree, T.tree, T.tree2], (w * h) / 38, open, () => ({ jitter: 0.5, size: 1.5 + rng() * 0.7, any: true }));
  c.sprinkle(['rock'], (w * h) / 160, open, () => ({ jitter: 0.4 }));
  c.sprinkle(theme === 'winter' ? ['rock', 'log'] : ['bush', 'bush', 'log'], (w * h) / 110, open, () => ({ jitter: 0.4, rot: rng.int(-30, 30) }));
  c.sprinkle(theme === 'autumn' ? ['toadstool', 'mushroom', 'leaf'] : theme === 'winter' ? ['bones'] : ['toadstool', 'mushroom', 'flower'], (w * h) / 130, open, () => ({ jitter: 0.5 }));
}

/* ================= Gebäude-Helfer ================= */
// Haus mit Mauern, Boden, Tür an der gewünschten Seite (0 oben,1 rechts,2 unten,3 links) und Fenstern.
function house(c, r, { wall, floor, side, windows = true, open = false }) {
  const { g, rng } = c;
  g.rect(r.x, r.y, r.w, r.h, wall);
  g.rect(r.x + 1, r.y + 1, r.w - 2, r.h - 2, floor);
  const mid = [[r.x + (r.w >> 1), r.y], [r.x + r.w - 1, r.y + (r.h >> 1)], [r.x + (r.w >> 1), r.y + r.h - 1], [r.x, r.y + (r.h >> 1)]];
  const [dx, dy] = mid[side];
  g.set(dx, dy, open ? 'O' : rng.chance(0.75) ? 'D' : 'O');
  if (windows) for (let i = 2; i < r.w - 2; i += 2) for (const y of [r.y, r.y + r.h - 1]) if (g.get(r.x + i, y) === wall && !(Math.abs(r.x + i - dx) < 2 && y === dy) && rng.chance(0.7)) g.set(r.x + i, y, 'F');
  if (windows) for (let j = 2; j < r.h - 2; j += 2) for (const x of [r.x, r.x + r.w - 1]) if (g.get(x, r.y + j) === wall && !(x === dx && Math.abs(r.y + j - dy) < 2) && rng.chance(0.7)) g.set(x, r.y + j, 'F');
  return { door: [dx, dy], inner: { x: r.x + 1, y: r.y + 1, w: r.w - 2, h: r.h - 2 } };
}
const OUT = [[0, -1], [1, 0], [0, 1], [-1, 0]];

function furnish(c, room, kind) {
  const s = c.slots(room), big = room.w * room.h, rng = c.rng;
  const cx = room.x + (room.w >> 1), cy = room.y + (room.h >> 1);
  const set = (x, y) => { c.put('table', x, y); c.put('chair', x - 1, y); if (rng.chance(0.7)) c.put('chair', x + 1, y, { flip: true }); if (rng.chance(0.3)) c.put('chair', x, y - 1); };
  switch (kind) {
    case 'Wohnhaus': c.along(s.corner, 'bed', 1); c.along(s.wall, 'hearth', 1); if (big >= 9) set(cx, cy); c.along(s.wall, 'chest', 1); c.along(s.wall, 'shelf', rng.int(0, 1)); c.along(s.wall, 'barrel', rng.int(0, 1)); break;
    case 'Schmiede': c.along(s.wall, 'hearth', 1); c.along(s.mid.length ? s.mid : s.wall, 'anvil', 1); c.along(s.wall, 'weapons', 2); c.along(s.wall, 'barrel', 2); break;
    case 'Laden': c.along(s.wall, 'shelf', 3); c.along(s.wall, 'crate', 2); c.along(s.wall, 'barrel', 2); c.along(s.mid, 'longtable', 1); c.along(s.wall, 'potion', 2); break;
    case 'Lager': case 'Vorratsraum': c.along(s.wall, 'crate', big / 5); c.along(s.wall, 'barrel', big / 7); c.along(s.wall, 'barrels', 1); c.along(s.mid, 'crate', big / 14); break;
    case 'Schankraum':
      for (let y = room.y + 1; y < room.y + room.h - 1; y += 3) for (let x = room.x + 2; x < room.x + room.w - 2; x += 4) if (rng.chance(0.85)) { set(x, y); if (rng.chance(0.5)) c.put('beer', x, y + 1); }
      c.along(s.corner, 'barrel', 2); c.along(s.wall, 'hearth', 1); c.along(s.wall, 'candelabra', 2); c.along(s.wall, 'barrels', 1); break;
    case 'Küche': c.along(s.wall, 'hearth', 1); c.along(s.wall, 'cauldron', 1); c.along(s.wall, 'stove', 1); c.along(s.wall, 'barrel', 2); c.put('longtable', cx, cy); c.along(s.mid, 'bread', 1); c.along(s.mid, 'meat', 1); break;
    case 'Gästezimmer': case 'Schlafgemach': c.along(s.corner, 'bed', big > 14 ? 2 : 1); c.along(s.wall, 'chest', 1); c.along(s.wall, 'candles', 1); if (big >= 12) c.along(s.mid, 'chair', 1); break;
    case 'Schreibstube': case 'Studierzimmer': c.along(s.wall, 'shelf', 2); c.put('desk', cx, cy); c.put('chair', cx, cy + 1); c.along(s.wall, 'lockedChest', 1); c.along(s.wall, 'globe', 1); c.along(s.wall, 'candles', 1); break;
    case 'Speisesaal': {
      const len = clamp(room.w - 6, 3, 9), from = cx - (len >> 1);
      const lines = room.h >= 11 ? [room.y + Math.floor(room.h / 3), room.y + Math.floor((room.h * 2) / 3)] : [cy];
      for (const ty of lines) for (let x = from; x < from + len; x++) { c.put('longtable', x, ty); c.put('chair', x, ty - 1); c.put('chair', x, ty + 1); if (rng.chance(0.3)) c.put('candles', x, ty, { any: true }); }
      c.along(s.corner, 'candelabra', 4); c.along(s.wall, 'bust', 4); c.along(s.wall, 'hearth', 2); c.along(s.wall, 'shelf', 2);
      break;
    }
    case 'Salon': c.along(s.wall, 'sofa', 2); c.put('table', cx, cy); c.along(s.wall, 'piano', 1); c.along(s.wall, 'hearth', 1); c.along(s.corner, 'herb', 3); break;
    case 'Bibliothek': case 'Archiv':
      for (let y = room.y + 1; y < room.y + room.h - 1; y += 3) for (let x = room.x + 1; x < room.x + room.w - 1; x++) if ((x - room.x) % 6 !== 0 && (x - room.x) % 6 !== 5) c.put('shelf', x, y);
      c.along(s.wall, 'shelf', big / 9); c.along(s.mid, 'books', 3); c.along(s.corner, 'candelabra', 2); break;
    case 'Lesesaal': for (let y = room.y + 2; y < room.y + room.h - 2; y += 3) for (let x = room.x + 2; x < room.x + room.w - 2; x += 4) { c.put('desk', x, y); c.put('chair', x, y + 1); if (rng.chance(0.5)) c.put('books', x + 1, y); } c.along(s.wall, 'shelf', big / 7); c.along(s.corner, 'globe', 1); c.along(s.corner, 'candelabra', 3); break;
    case 'Alchemielabor': c.along(s.wall, 'alembic', 2); c.along(s.wall, 'cauldron', 1); c.along(s.wall, 'potion', 3); c.put('longtable', cx, cy); c.along(s.wall, 'shelf', 2); break;
    case 'Flur': c.along(s.corner, 'herb', 2); c.along(s.wall, 'bust', 2); c.along(s.corner, 'candelabra', 2); break;
    default: break;
  }
}

/* ================= Dorf ================= */
function village(c, theme) {
  const { g, rng, noise, w, h } = c;
  const T = {
    farm: { base: 'g', alt: 'G', road: 'p', square: 'C', walls: ['T', 'T', '#', 'B'], floor: 'h', tree: 'oak', field: 'e' },
    winter: { base: 'n', alt: 'n', road: 'p', square: 'C', walls: ['T', 'T', '#'], floor: 'h', tree: 'pine', field: 'r' },
    desert: { base: 's', alt: 's', road: 'p', square: 'c', walls: ['B', '#'], floor: 'c', tree: 'palm', field: 'e' },
  }[theme];
  if (theme === 'winter') c.weather = 'snow';
  g.each((x, y) => g.set(x, y, noise(x, y, 0.16) > 0.64 ? T.alt : T.base));
  const sq = { w: clamp(Math.round(w * 0.22), 5, 11), h: clamp(Math.round(h * 0.22), 5, 9) };
  sq.x = ((w - sq.w) >> 1) + rng.int(-2, 2); sq.y = ((h - sq.h) >> 1) + rng.int(-2, 2);
  const cx = sq.x + (sq.w >> 1), cy = sq.y + (sq.h >> 1);
  const roadW = 2;
  // zwei Hauptstraßen, leicht geschwungen
  const road = (vertical) => {
    const len = vertical ? h : w, mid = vertical ? cx : cy, centre = vertical ? cy : cx;
    for (let i = 0; i < len; i++) {
      const bend = Math.round((noise(i, vertical ? 11 : 63, 0.08) - 0.5) * 9 * clamp((Math.abs(i - centre) - 4) / 8, 0, 1));
      for (let k = -1; k < roadW; k++) if (k >= 0 || noise(i, k + 90, 0.3) > 0.55) vertical ? g.set(mid + bend + k, i, T.road) : g.set(i, mid + bend + k, T.road);
    }
  };
  road(true); road(false);
  g.rect(sq.x, sq.y, sq.w, sq.h, T.square);
  for (const [x, y] of [[sq.x, sq.y], [sq.x + sq.w - 1, sq.y], [sq.x, sq.y + sq.h - 1], [sq.x + sq.w - 1, sq.y + sq.h - 1]]) g.set(x, y, T.road);
  // Häuser
  const blocked = (r) => {
    if (r.x < 1 || r.y < 1 || r.x + r.w > w - 1 || r.y + r.h > h - 1 || overlaps(r, sq, 1)) return true;
    for (let y = r.y - 1; y <= r.y + r.h; y++) for (let x = r.x - 1; x <= r.x + r.w; x++) if (g.get(x, y) === T.road) return true;
    return false;
  };
  const houses = [];
  const target = Math.max(2, Math.round((w * h) / 170));
  for (let i = 0; i < target * 60 && houses.length < target; i++) {
    const r = { x: rng.int(1, w - 6), y: rng.int(1, h - 6), w: rng.int(5, w < 24 ? 6 : 9), h: rng.int(5, h < 24 ? 6 : 8) };
    if (blocked(r) || houses.some((o) => overlaps(r, o, 2))) continue;
    // nicht zu weit vom Weg entfernt
    if (i < target * 40 && Math.min(Math.abs(r.x + r.w / 2 - cx), Math.abs(r.y + r.h / 2 - cy)) > Math.max(9, r.w + 2)) continue;
    houses.push(r);
  }
  const kinds = ['Schmiede', 'Laden', 'Lager', 'Wohnhaus', 'Wohnhaus', 'Wohnhaus', 'Wohnhaus', 'Schankraum'];
  houses.forEach((r, i) => {
    const dx = cx - (r.x + r.w / 2), dy = cy - (r.y + r.h / 2);
    const side = Math.abs(dx) / r.w < Math.abs(dy) / r.h ? (Math.abs(dx) < Math.abs(dy) ? (dy > 0 ? 2 : 0) : (dx > 0 ? 1 : 3)) : (dx > 0 ? 1 : 3);
    const wall = rng.pick(T.walls), floor = wall === 'T' ? T.floor : rng.pick([T.floor, 'c']);
    const { door, inner } = house(c, r, { wall, floor, side });
    // Weg von der Tür zum Platz
    let [px, py] = [door[0] + OUT[side][0], door[1] + OUT[side][1]];
    for (let k = 0; k < w + h; k++) {
      const ch = g.get(px, py);
      if (!ch || ch === T.road || ch === T.square) break;
      g.set(px, py, T.road);
      const tx = cx - px, ty = cy - py;
      const opts = Math.abs(tx) > Math.abs(ty) ? [[Math.sign(tx), 0], [0, Math.sign(ty) || 1]] : [[0, Math.sign(ty)], [Math.sign(tx) || 1, 0]];
      const step = opts.find(([a, b]) => !houses.some((o) => px + a >= o.x && px + a < o.x + o.w && py + b >= o.y && py + b < o.y + o.h));
      if (!step) break;
      px += step[0]; py += step[1];
    }
    const name = kinds[i % kinds.length];
    c.rooms.push({ x: r.x, y: r.y, w: r.w, h: r.h, name });
    furnish(c, inner, name);
  });
  // Teich und Felder
  for (let n = 0, tries = 0; theme !== 'winter' && n < Math.max(1, (w * h) / 700) && tries < 200; tries++) {
    const r = { x: rng.int(1, w - 8), y: rng.int(1, h - 7), w: rng.int(4, 7), h: rng.int(3, 6) };
    if (blocked(r) || houses.some((o) => overlaps(r, o, 1))) continue;
    houses.push(r); n++;
    g.rect(r.x, r.y, r.w, r.h, T.field);
    const crop = rng.pick(['wheat', 'wheat', 'pumpkin']);
    for (let y = r.y; y < r.y + r.h; y += 1) for (let x = r.x; x < r.x + r.w; x++) if ((y - r.y) % 2 === 0) c.put(theme === 'desert' ? 'herb' : crop, x, y, { jitter: 0.15 });
    c.rooms.push({ ...r, name: 'Feld' });
  }
  for (let tries = 0; tries < 60; tries++) {
    const x = rng.int(4, Math.max(4, w - 5)), y = rng.int(4, Math.max(4, h - 5)), r = { x: x - 3, y: y - 3, w: 7, h: 7 };
    if (blocked(r) || houses.some((o) => overlaps(r, o, 0))) continue;
    g.disc(x, y, 2.8, theme === 'winter' ? 'i' : 'w', noise, 2.4);
    break;
  }
  connect(g, { cost: (ch) => (TERRAIN[ch].blocks ? 30 : 3), carve: (ch) => (TERRAIN[ch].blocks ? 'O' : T.road), fill: (ch) => (ch === 'w' || ch === 'i' ? ch : T.walls[0]) });
  c.rooms.push({ x: sq.x, y: sq.y, w: sq.w, h: sq.h, name: 'Dorfplatz' });
  c.spawn = { x: cx + 0.5, y: Math.min(h - 1, sq.y + sq.h) - 0.5 };
  if (theme === 'desert') basin(c, cx, cy); else c.put('well', cx - 1, cy - 1);
  c.put('wagon', sq.x, sq.y + 1); c.put('barrel', sq.x + sq.w - 1, sq.y + 1); c.put('barrel', sq.x + sq.w - 1, sq.y + 2); c.put('crate', sq.x + sq.w - 2, sq.y + 1);
  c.put('bench', sq.x + 1, sq.y + sq.h - 1); c.put('lamp', sq.x + sq.w - 1, sq.y + sq.h - 2); c.put('lamp', sq.x, sq.y);
  const outside = (x, y, ch) => ch === T.base || ch === T.alt;
  const clearOfHouses = (x, y, ch) => outside(x, y, ch) && !houses.some((o) => x >= o.x - 1 && x <= o.x + o.w && y >= o.y - 1 && y <= o.y + o.h);
  c.sprinkle([T.tree], (w * h) / 55, clearOfHouses, () => ({ jitter: 0.4, size: 1.4 + rng() * 0.6 }));
  c.sprinkle(theme === 'desert' ? ['cactus', 'rock'] : theme === 'winter' ? ['rock', 'log'] : ['bush', 'flower', 'bush'], (w * h) / 90, clearOfHouses, () => ({ jitter: 0.4 }));
  c.sprinkle(['barrel', 'crate', 'stump'], houses.length, (x, y, ch) => outside(x, y, ch) && N4.some(([dx, dy]) => TERRAIN[g.get(x + dx, y + dy)]?.blocks));
  if (theme === 'winter') c.sprinkle(['snowman'], 2, clearOfHouses);
}

/* ================= Innenraum ================= */
function tavern(c, theme) {
  const { g, rng, noise, w, h } = c;
  const T = {
    tavern: { wall: 'T', outer: '#', floor: 'h', ground: 'g', tint: 'dusk' },
    manor: { wall: '#', outer: '#', floor: 'h', ground: 'g', tint: 'day' },
    library: { wall: '#', outer: '#', floor: 'H', ground: 'C', tint: 'dusk' },
  }[theme];
  c.tint = T.tint;
  g.each((x, y) => g.set(x, y, T.ground === 'g' && noise(x, y, 0.2) > 0.62 ? 'G' : T.ground));
  const m = Math.min(w, h) < 18 ? 1 : 3;
  const b = { x: m, y: m, w: w - 2 * m, h: h - 2 * m - (m > 1 ? 1 : 0) };
  g.rect(b.x, b.y, b.w, b.h, T.outer);
  g.rect(b.x + 1, b.y + 1, b.w - 2, b.h - 2, T.floor);
  // Aufteilung: Haupthalle links/oben, Rest rekursiv
  const leaves = [], splits = [];
  const split = (r, depth, maxSize) => {
    const canV = r.w >= 9, canH = r.h >= 9;
    if (depth > 4 || (!canV && !canH) || (r.w * r.h <= maxSize && rng.chance(0.85))) { leaves.push(r); return; }
    const vert = canV && (!canH || r.w > r.h * 1.1 || (r.w * 1.1 >= r.h && rng.chance(0.5)));
    const size = vert ? r.w : r.h;
    const at = rng.int(4, size - 5);
    if (vert) {
      splits.push({ vert: true, at: r.x + at, from: r.y, to: r.y + r.h });
      g.rect(r.x + at, r.y, 1, r.h, T.wall);
      split({ x: r.x, y: r.y, w: at, h: r.h }, depth + 1, maxSize);
      split({ x: r.x + at + 1, y: r.y, w: r.w - at - 1, h: r.h }, depth + 1, maxSize);
    } else {
      splits.push({ vert: false, at: r.y + at, from: r.x, to: r.x + r.w });
      g.rect(r.x, r.y + at, r.w, 1, T.wall);
      split({ x: r.x, y: r.y, w: r.w, h: at }, depth + 1, maxSize);
      split({ x: r.x, y: r.y + at + 1, w: r.w, h: r.h - at - 1 }, depth + 1, maxSize);
    }
  };
  const inner = { x: b.x + 1, y: b.y + 1, w: b.w - 2, h: b.h - 2 };
  const roomSize = clamp((inner.w * inner.h) / 9, 24, 80);
  if (inner.w >= 16 && inner.h >= 8) {
    const hall = { x: inner.x, y: inner.y, w: Math.round(inner.w * 0.56), h: inner.h };
    const wx = hall.x + hall.w;
    g.rect(wx, inner.y, 1, inner.h, T.wall);
    splits.push({ vert: true, at: wx, from: inner.y, to: inner.y + inner.h, doors: 2 });
    leaves.push(hall);
    split({ x: wx + 1, y: inner.y, w: inner.w - hall.w - 1, h: inner.h }, 1, roomSize);
  } else split(inner, 0, roomSize);
  // Türen: in jeder Trennwand dort, wo beide Seiten begehbar sind
  for (const s of splits) {
    const spots = [];
    for (let i = s.from; i < s.to; i++) {
      const [x, y] = s.vert ? [s.at, i] : [i, s.at];
      const ok = s.vert ? isWalkable(g.get(x - 1, y)) && isWalkable(g.get(x + 1, y)) : isWalkable(g.get(x, y - 1)) && isWalkable(g.get(x, y + 1));
      if (ok) spots.push([x, y]);
    }
    if (!spots.length) continue;
    const n = s.doors && spots.length > 8 ? 2 : 1;
    for (let k = 0; k < n; k++) {
      const part = spots.slice(Math.floor((spots.length * k) / n), Math.floor((spots.length * (k + 1)) / n));
      const [x, y] = part[rng.int(Math.min(1, part.length - 1), Math.max(0, part.length - 2))] || part[0];
      g.set(x, y, rng.chance(0.7) ? 'D' : 'O');
    }
  }
  // Fenster
  const outerWin = (x, y, ix, iy) => { if (g.get(x, y) === T.outer && isWalkable(g.get(ix, iy))) g.set(x, y, 'F'); };
  for (let x = b.x + 2; x < b.x + b.w - 2; x += 3) { outerWin(x, b.y, x, b.y + 1); outerWin(x, b.y + b.h - 1, x, b.y + b.h - 2); }
  for (let y = b.y + 2; y < b.y + b.h - 2; y += 3) { outerWin(b.x, y, b.x + 1, y); outerWin(b.x + b.w - 1, y, b.x + b.w - 2, y); }
  // Haupteingang an der größten Halle unten
  const bySize = [...leaves].sort((p, q) => q.w * q.h - p.w * p.h);
  const main = bySize.find((r) => r.y + r.h === inner.y + inner.h) || bySize[0];
  const ex = main.x + (main.w >> 1), ey = b.y + b.h - 1;
  let entry = [ex, ey];
  if (main.y + main.h === inner.y + inner.h) g.set(ex, ey, 'O');
  else { entry = [b.x, main.y + (main.h >> 1)]; g.set(entry[0], entry[1], 'O'); }
  for (const [dx, dy] of N4) { const n = g.get(entry[0] + dx, entry[1] + dy); if (n === 'F') g.set(entry[0] + dx, entry[1] + dy, T.outer); }
  // Weg zum Eingang
  if (entry[1] === ey) for (let y = ey + 1; y < h; y++) { g.set(ex, y, 'p'); g.set(ex - 1, y, 'p'); }
  else for (let x = entry[0] - 1; x >= 0; x--) { g.set(x, entry[1], 'p'); g.set(x, entry[1] - 1, 'p'); }

  const names = {
    tavern: ['Schankraum', 'Küche', 'Vorratsraum', 'Gästezimmer', 'Gästezimmer', 'Schreibstube', 'Gästezimmer', 'Gästezimmer', 'Gästezimmer'],
    manor: ['Speisesaal', 'Salon', 'Bibliothek', 'Küche', 'Schlafgemach', 'Studierzimmer', 'Schlafgemach', 'Vorratsraum', 'Flur'],
    library: ['Lesesaal', 'Bibliothek', 'Archiv', 'Studierzimmer', 'Alchemielabor', 'Bibliothek', 'Schreibstube', 'Archiv'],
  }[theme];
  [main, ...bySize.filter((r) => r !== main)].forEach((r, i) => {
    const name = names[i % names.length];
    c.rooms.push({ ...r, name });
    const rw = Math.max(1, r.w - 2), rh = Math.max(1, r.h - 2);
    // Teppiche als Mittelstück, nicht wandfüllend
    const rug = (mw, mh, ch) => { const a = Math.min(rw, mw), b = Math.min(rh, mh); g.rect(r.x + ((r.w - a) >> 1), r.y + ((r.h - b) >> 1), a, b, ch); };
    if (name === 'Salon') rug(5, 4, 'k');
    if (name === 'Schlafgemach') rug(3, 4, 'K');
    if (name === 'Speisesaal') rug(11, r.h >= 11 ? r.h - 4 : 5, 'k');
    if (name === 'Lesesaal') rug(3, rh, 'K');
    if (name === 'Küche' || name === 'Vorratsraum' || name === 'Alchemielabor') g.rect(r.x, r.y, r.w, r.h, 'c');
    if (name === 'Schankraum' && r.w >= 7 && r.h >= 7) {
      // Theke mit Zapffässern
      const len = Math.min(r.w - 3, 7), ty = r.y + 2;
      g.rect(r.x + 1, ty, len, 1, 'H');
      for (let k = 0; k < len; k++) { if (k % 2 === 1) c.put(rng.pick(['beer', 'beer', 'bread', 'candles']), r.x + 1 + k, ty); if (k % 2 === 0) c.put('stool', r.x + 1 + k, ty + 1); c.put(k % 3 === 2 ? 'barrels' : 'barrel', r.x + 1 + k, r.y); }
      furnish(c, { x: r.x, y: ty + 2, w: r.w, h: r.y + r.h - ty - 2 }, name);
    } else furnish(c, r, name);
  });
  connect(g, { cost: (ch) => (TERRAIN[ch].blocks ? 8 : 3), carve: (ch) => (TERRAIN[ch].blocks ? 'O' : T.floor), fill: () => T.wall });
  c.spawn = entry[1] === ey ? { x: ex + 0.5, y: ey - 0.5 } : { x: entry[0] + 1.5, y: entry[1] + 0.5 };
  if (!isWalkable(g.get(Math.floor(c.spawn.x), Math.floor(c.spawn.y)))) c.spawn = { x: entry[0] + 0.5, y: entry[1] + 0.5 };
  const garden = (x, y, ch) => (ch === 'g' || ch === 'G' || ch === 'C') && (x < b.x - 1 || y < b.y - 1 || x > b.x + b.w || y > b.y + b.h);
  c.sprinkle(T.ground === 'g' ? ['oak', 'bush', 'bush', 'flower'] : ['barrel', 'crate', 'lamp'], (w * h) / 60, garden, () => ({ jitter: 0.3 }));
  if (m > 1 && entry[1] === ey) { c.put('lamp', ex - 3, ey + 1); c.put('lamp', ex + 2, ey + 1); }
}

/* ================= Stadtviertel ================= */
function city(c, theme) {
  const { g, rng, w, h } = c;
  const T = {
    medieval: { street: 'C', walk: 'p', walls: ['B', 'T', '#', 'B'], floors: ['h', 'h', 'c', 'H'], lamp: 'lamp', tint: 'dusk' },
    modern: { street: 'A', walk: 'c', walls: ['B', '#', 'B'], floors: ['t', 'h', 'L'], lamp: 'lamp', tint: 'day' },
    cyber: { street: 'A', walk: 'M', walls: ['X'], floors: ['M', 'L', 'M'], lamp: 'neonlamp', tint: 'neon' },
  }[theme];
  c.tint = T.tint;
  if (theme === 'cyber') c.weather = 'rain';
  g.each((x, y) => g.set(x, y, T.street));
  const streetW = Math.min(w, h) >= 30 ? 3 : 2;
  const cuts = (len) => {
    const blocks = [];
    let p = rng.int(0, 2);
    while (p < len) {
      let size = rng.int(8, 13);
      if (len - p - size < 7) size = len - p;
      if (size >= 5) blocks.push([p, Math.min(size, len - p)]);
      p += size + streetW;
    }
    return blocks;
  };
  const xs = cuts(w), ys = cuts(h);
  const plaza = [rng.int(0, xs.length - 1), rng.int(0, ys.length - 1)];
  const names = theme === 'medieval' ? ['Wohnhaus', 'Laden', 'Schmiede', 'Schankraum', 'Lager', 'Wohnhaus'] : theme === 'modern' ? ['Büro', 'Laden', 'Wohnung', 'Café', 'Lager', 'Wohnung'] : ['Nudelbar', 'Werkstatt', 'Wohnkapsel', 'Serverraum', 'Club', 'Lager'];
  let n = 0;
  const lots = [];
  xs.forEach(([bx, bw], i) => ys.forEach(([by, bh], j) => {
    g.rect(bx, by, bw, bh, T.walk);
    if (i === plaza[0] && j === plaza[1]) {
      g.rect(bx + 1, by + 1, bw - 2, bh - 2, theme === 'cyber' ? 'N' : theme === 'modern' ? 'g' : 'c');
      if (theme === 'modern') { g.rect(bx + (bw >> 1), by + 1, 1, bh - 2, T.walk); g.rect(bx + 1, by + (bh >> 1), bw - 2, 1, T.walk); }
      c.rooms.push({ x: bx, y: by, w: bw, h: bh, name: theme === 'modern' ? 'Park' : 'Marktplatz' });
      c.spawn = { x: bx + 1.5, y: by + 1.5 };
      const mx = bx + (bw >> 1), my = by + (bh >> 1);
      if (theme === 'cyber') c.put('reactor', mx - 1, my - 1, { color: '#f070d8' }); else basin(c, mx, my);
      for (const [x, y] of [[bx + 1, by + 1], [bx + bw - 2, by + 1], [bx + 1, by + bh - 2], [bx + bw - 2, by + bh - 2]]) c.put(theme === 'modern' ? 'oak' : T.lamp, x, y);
      if (theme === 'medieval') for (let x = bx + 2; x < bx + bw - 2; x += 2) { c.put(rng.pick(['longtable', 'crate', 'wagon']), x, by + 1); c.put(rng.pick(['barrel', 'crate', 'bread']), x, by + bh - 2); }
      else c.sprinkle(['bench'], 4, (x, y) => x > bx && x < bx + bw - 1 && y > by && y < by + bh - 1);
      return;
    }
    // Block in Häuser teilen (mit schmalen Gassen)
    const parts = [];
    const cut = (r, d) => {
      const canV = r.w >= 11, canH = r.h >= 11;
      if (d > 2 || (!canV && !canH)) { parts.push(r); return; }
      const vert = canV && (!canH || r.w >= r.h);
      const at = rng.int(5, (vert ? r.w : r.h) - 6);
      if (vert) { cut({ x: r.x, y: r.y, w: at, h: r.h }, d + 1); cut({ x: r.x + at + 1, y: r.y, w: r.w - at - 1, h: r.h }, d + 1); }
      else { cut({ x: r.x, y: r.y, w: r.w, h: at }, d + 1); cut({ x: r.x, y: r.y + at + 1, w: r.w, h: r.h - at - 1 }, d + 1); }
    };
    cut({ x: bx + (bw > 6 ? 1 : 0), y: by + (bh > 6 ? 1 : 0), w: bw > 6 ? bw - 2 : bw, h: bh > 6 ? bh - 2 : bh }, 0);
    for (const r of parts) if (r.w >= 4 && r.h >= 4) lots.push({ ...r, bx, by, bw, bh });
  }));
  for (const r of lots) {
    const space = [r.y - r.by, r.bx + r.bw - (r.x + r.w), r.by + r.bh - (r.y + r.h), r.x - r.bx];
    const min = Math.min(...space);
    const side = rng.pick([0, 1, 2, 3].filter((s) => space[s] === min));
    const wall = rng.pick(T.walls), floor = rng.pick(T.floors);
    const { inner } = house(c, r, { wall, floor, side });
    const name = names[n++ % names.length];
    c.rooms.push({ x: r.x, y: r.y, w: r.w, h: r.h, name });
    if (theme === 'medieval') furnish(c, inner, name);
    else {
      const s = c.slots(inner);
      const sets = {
        Büro: [['desk', 3], ['chair', 2], ['console', 2], ['herb', 1]], Laden: [['shelf', 4], ['crate', 2], ['longtable', 1]], Wohnung: [['bed', 1], ['sofa', 1], ['table', 1], ['herb', 1], ['stove', 1]],
        Café: [['table', 3], ['chair', 4], ['stove', 1]], Lager: [['cargo', 4], ['crate', 3], ['barrel', 2]], Nudelbar: [['stool', 4], ['longtable', 3], ['stove', 2], ['pot', 1]],
        Werkstatt: [['anvil', 1], ['pipes', 3], ['cargo', 2], ['console', 1]], Wohnkapsel: [['bunk', 3], ['console', 1], ['crate', 1]], Serverraum: [['server', 8], ['console', 2]], Club: [['sofa', 3], ['table', 3], ['reactor', 1]],
      };
      for (const [key, count] of sets[name] || []) c.along(key === 'table' || key === 'longtable' ? [...s.mid, ...s.wall] : s.wall, key, count);
    }
  }
  if (!c.rooms.length) house(c, { x: 2, y: 2, w: w - 4, h: h - 4 }, { wall: T.walls[0], floor: T.floors[0], side: 2 });
  connect(g, { cost: (ch) => (TERRAIN[ch].blocks ? 20 : 3), carve: (ch) => (TERRAIN[ch].blocks ? 'O' : T.walk), fill: () => T.walls[0] });
  const sidewalk = (x, y, ch) => ch === T.walk && N4.some(([dx, dy]) => g.get(x + dx, y + dy) === T.street);
  c.sprinkle([T.lamp], (w * h) / 110, sidewalk);
  if (theme === 'medieval') c.sprinkle(['barrel', 'crate', 'wagon', 'trash', 'barrel'], (w * h) / 90, (x, y, ch) => ch === T.walk && N4.some(([dx, dy]) => TERRAIN[g.get(x + dx, y + dy)]?.blocks));
  else {
    c.sprinkle(theme === 'cyber' ? ['cargo', 'trash', 'trash', 'fuel'] : ['trash', 'bench', 'herb'], (w * h) / 100, (x, y, ch) => ch === T.walk && N4.some(([dx, dy]) => TERRAIN[g.get(x + dx, y + dy)]?.blocks));
    c.sprinkle(['car', 'car', 'taxi', 'truck'], (w * h) / 220, (x, y, ch) => ch === T.street && g.get(x + 1, y + 1) === T.street && g.get(x, y - 1) === T.walk, () => ({ flip: rng.chance(0.5) }));
  }
  if (theme === 'cyber') g.each((x, y, ch) => { if (ch === 'A' && c.noise(x, y, 0.22) > 0.66) g.set(x, y, 'N'); });
  if (!isWalkable(g.get(Math.floor(c.spawn.x), Math.floor(c.spawn.y)))) g.each((x, y, ch) => { if (c.spawn.done) return; if (ch === T.street) c.spawn = { x: x + 0.5, y: y + 0.5, done: true }; });
  delete c.spawn.done;
}

/* ================= Insel & Küste ================= */
function island(c, theme) {
  const { g, rng, noise, w, h } = c;
  if (theme === 'arctic') c.weather = 'snow';
  if (theme === 'volcano') c.weather = 'embers';
  const side = rng.int(0, 3);
  const height = (x, y) => {
    const n = (noise(x, y, 0.09) - 0.5) * 0.75 + (noise(x + 91, y + 13, 0.2) - 0.5) * 0.3;
    if (theme === 'coast') {
      const t = [y / h, 1 - x / w, 1 - y / h, x / w][side];
      return t * 1.25 - 0.22 + n * 0.8;
    }
    const d = Math.hypot((x + 0.5 - w / 2) / (w / 2), (y + 0.5 - h / 2) / (h / 2));
    return 0.92 - d * d * 0.95 + n * (theme === 'arctic' ? 1.1 : 0.95);
  };
  g.each((x, y) => {
    const e = height(x, y), m = noise(x + 40, y + 160, 0.16);
    let ch = e < 0.06 ? 'W' : e < 0.22 ? 'w' : 'g';
    if (theme === 'arctic') {
      if (e >= 0.22) ch = m > 0.67 && e > 0.45 ? 'R' : 'n'; else if (e > -0.1 && m > 0.6) ch = 'i';
    } else if (theme === 'volcano') {
      if (e >= 0.22) ch = e < 0.34 ? 's' : e < 0.55 ? (m > 0.55 ? 'b' : 'g') : e < 0.68 ? 'a' : e < 0.8 ? (m > 0.45 ? 'R' : 'r') : e < 0.86 ? 'R' : 'l';
    } else if (e >= 0.22) {
      ch = e < 0.36 ? 's' : m > 0.6 && e > 0.45 ? 'b' : e > 0.9 && m < 0.4 ? 'R' : noise(x + 7, y + 7, 0.2) > 0.6 ? 'G' : 'g';
    }
    g.set(x, y, ch);
  });
  if (theme === 'volcano') {
    const r = clamp(Math.min(w, h) * 0.11, 1.6, 6);
    g.disc(w / 2, h / 2, r + 2.6, 'a', noise, 3);
    g.disc(w / 2, h / 2, r + 1.2, 'R', noise, 2);
    g.disc(w / 2, h / 2, r, 'l', noise, 2.5);
  }
  connect(g, {
    minSize: 14, cost: (ch) => (ch === 'W' ? 3 : ch === 'b' ? 5 : ch === 'l' ? 14 : 8),
    carve: (ch) => (ch === 'W' ? (theme === 'arctic' ? 'i' : 'w') : ch === 'R' || ch === 'l' ? 'r' : theme === 'arctic' ? 'n' : 'g'),
    fill: (ch) => (ch === 'w' || ch === 'i' || ch === 's' ? 'W' : ch === 'R' ? 'R' : 'b'),
  });
  // Strandpunkt suchen
  const beach = [];
  g.each((x, y, ch) => { if ((ch === 's' || (theme === 'arctic' && ch === 'n')) && N4.some(([dx, dy]) => g.get(x + dx, y + dy) === 'w')) beach.push([x, y]); });
  if (!beach.length) g.each((x, y, ch) => { if (isWalkable(ch)) beach.push([x, y]); });
  if (!beach.length) { g.disc(w / 2, h / 2, 4, theme === 'arctic' ? 'n' : 's'); beach.push([w >> 1, h >> 1]); }
  rng.shuffle(beach);
  let land = beach[0];
  if (theme === 'coast') {
    // Steg mit Booten
    const dir = [[0, -1], [1, 0], [0, 1], [-1, 0]][side];
    let best = null;
    for (const [x, y] of beach.slice(0, 80)) {
      let k = 1; while (k < 12 && 'wW'.includes(g.get(x + dir[0] * k, y + dir[1] * k) || '')) k++;
      if (!best || k > best[2]) best = [x, y, k];
    }
    if (best) {
      const [x, y, len] = best; land = [x, y];
      for (let k = -1; k < Math.min(len, 8); k++) for (let o = 0; o < 2; o++) g.set(x + dir[0] * k + (dir[1] ? o : 0), y + dir[1] * k + (dir[0] ? o : 0), 'h');
      const tip = Math.min(len, 8) - 2, px = x + dir[0] * tip, py = y + dir[1] * tip;
      c.put('boat', px + (dir[1] ? 2 : 0), py + (dir[0] ? 2 : 0), { any: true });
      c.put('barrel', x + dir[0] * 2, y + dir[1] * 2); c.put('crate', x + dir[0] * 3 + (dir[1] ? 1 : 0), y + dir[1] * 3 + (dir[0] ? 1 : 0)); c.put('lamp', x, y);
      // Hütten am Hafen
      const huts = [];
      for (let i = 0; i < 400 && huts.length < Math.max(2, (w * h) / 450); i++) {
        const r = { x: rng.int(1, w - 8), y: rng.int(1, h - 8), w: rng.int(5, 7), h: rng.int(5, 6) };
        if (huts.some((o) => overlaps(r, o, 2))) continue;
        let ok = true;
        for (let j = r.y - 1; j <= r.y + r.h && ok; j++) for (let k = r.x - 1; k <= r.x + r.w; k++) if (!'sgGbR'.includes(g.get(k, j) || 'W')) { ok = false; break; }
        if (!ok || Math.hypot(r.x - x, r.y - y) > Math.max(16, w / 2)) continue;
        huts.push(r);
        g.rect(r.x - 1, r.y - 1, r.w + 2, r.h + 2, 'p');
        const { inner } = house(c, r, { wall: 'T', floor: 'h', side: (side + 2) % 4 });
        const name = ['Schankraum', 'Wohnhaus', 'Lager', 'Laden'][huts.length % 4];
        c.rooms.push({ ...r, name }); furnish(c, inner, name);
      }
    }
  } else if (theme !== 'arctic') {
    const wrecks = beach.find(([x, y]) => 'w'.includes(g.get(x, y + 1) || '') && x > 2 && y < h - 4);
    if (wrecks) c.put('wreck', wrecks[0] - 1, wrecks[1] + 1, { any: true, rot: rng.int(-25, 25) });
  }
  connect(g, {
    minSize: 8, cost: (ch) => (TERRAIN[ch].blocks ? 6 : 3), carve: (ch) => (ch === 'W' ? 'w' : TERRAIN[ch].blocks && 'TBF#'.includes(ch) ? 'O' : theme === 'arctic' ? 'n' : ch === 'R' || ch === 'l' ? 'r' : 'g'),
    fill: (ch) => (ch === 'w' || ch === 'i' ? 'W' : 'b'),
  });
  if (!isWalkable(g.get(land[0], land[1]))) { const f = beach.find(([x, y]) => isWalkable(g.get(x, y))); land = f || land; }
  if (!isWalkable(g.get(land[0], land[1]))) g.each((x, y, ch) => { if (isWalkable(ch) && !isWalkable(g.get(land[0], land[1]))) land = [x, y]; });
  c.spawn = { x: land[0] + 0.5, y: land[1] + 0.5 };
  c.rooms.push({ x: clamp(land[0] - 3, 0, w - 6), y: clamp(land[1] - 3, 0, h - 6), w: 6, h: 6, name: 'Landeplatz' });
  const inland = (x, y, ch) => ch === 'g' || ch === 'G' || ch === 'n';
  const sand = (x, y, ch) => ch === 's';
  if (theme === 'arctic') {
    c.sprinkle(['pine'], (w * h) / 120, inland, () => ({ jitter: 0.4 }));
    c.sprinkle(['rock', 'rock', 'bones'], (w * h) / 100, inland);
    c.sprinkle(['igloo'], 2, (x, y, ch) => ch === 'n' && g.get(x + 1, y + 1) === 'n');
  } else {
    c.sprinkle(theme === 'coast' ? ['oak', 'oak', 'pine'] : ['palm', 'palm', 'oak'], (w * h) / (theme === 'coast' ? 70 : 55), inland, () => ({ jitter: 0.5, size: 1.5 + rng() * 0.7 }));
    c.sprinkle(['palm'], theme === 'coast' ? 0 : (w * h) / 130, sand, () => ({ jitter: 0.4 }));
    c.sprinkle(['shell', 'shell', 'crab', 'rock'], (w * h) / 90, sand, () => ({ jitter: 0.6 }));
    c.sprinkle(['rock', 'bush'], (w * h) / 110, inland, () => ({ jitter: 0.4 }));
    if (theme !== 'coast') { c.sprinkle(['treasure'], 1, inland); c.sprinkle(['campfire'], 1, sand); }
    if (theme === 'volcano') c.sprinkle(['rock', 'skull', 'bones'], (w * h) / 150, (x, y, ch) => ch === 'a' || ch === 'r');
  }
}

/* ================= Raumschiff ================= */
const SHIP_ROOMS = {
  freighter: ['Frachtraum', 'Quartiere', 'Messe', 'Frachtraum', 'Krankenstation', 'Werkstatt', 'Lager', 'Kryokammer'],
  station: ['Quartiere', 'Labor', 'Messe', 'Krankenstation', 'Lager', 'Kommunikation', 'Werkstatt', 'Kryokammer'],
  alien: ['Brutkammer', 'Nährbecken', 'Kokonlager', 'Seziersaal', 'Steuerorgan', 'Brutkammer', 'Lager'],
  lab: ['Labor', 'Serverraum', 'Probenlager', 'Quarantäne', 'Labor', 'Quartiere', 'Kryokammer', 'Messe'],
};
function deckRoom(c, r, name, theme) {
  const s = c.slots(r), g = c.g, rng = c.rng;
  const cx = r.x + (r.w >> 1), cy = r.y + (r.h >> 1);
  const floor = (ch) => { for (let y = r.y; y < r.y + r.h; y++) for (let x = r.x; x < r.x + r.w; x++) if (isWalkable(g.get(x, y))) g.set(x, y, ch); };
  const k = Math.max(1, (r.w * r.h) / 40);
  const a = (key, n, list = s.wall) => c.along(list, key, n * k);
  switch (name) {
    case 'Brücke': floor(theme === 'alien' ? 'M' : 'N'); c.put('radar', cx, cy - 1) || c.put('radar', cx, cy); a('console', 6); c.put('chair', cx, cy + 1); a('chair', 2, s.mid); break;
    case 'Maschinenraum': c.put('reactor', cx - 1, cy - 1) || c.put('reactor', cx, cy); a('pipes', 4); a('fuel', 3); a('console', 2); break;
    case 'Frachtraum': for (let y = r.y; y < r.y + r.h; y += 2) for (let x = r.x; x < r.x + r.w; x += 2) if (rng.chance(0.45)) c.put(rng.pick(['cargo', 'cargo', 'crate', 'barrel']), x, y); break;
    case 'Quartiere': floor('h'); a('bunk', 3); a('chest', 2); a('herb', 1); break;
    case 'Messe': c.put('longtable', cx - 1, cy); c.put('longtable', cx, cy); c.put('chair', cx - 1, cy - 1); c.put('chair', cx, cy - 1); c.put('chair', cx - 1, cy + 1); c.put('chair', cx, cy + 1); a('stove', 2); a('crate', 1); break;
    case 'Krankenstation': floor('L'); a('bed', 3); a('microscope', 1); a('console', 1); break;
    case 'Labor': floor('L'); c.put('longtable', cx, cy); a('microscope', 2); a('console', 3); a('biohazard', 1); a('alembic', 1); break;
    case 'Serverraum': floor(theme === 'lab' ? 'N' : 'M'); for (let y = r.y + 1; y < r.y + r.h - 1; y += 2) for (let x = r.x + 1; x < r.x + r.w - 1; x++) c.put('server', x, y); a('console', 1); break;
    case 'Kryokammer': floor('L'); a('cryo', 6); a('console', 1); break;
    case 'Quarantäne': floor('L'); if (r.w >= 4 && r.h >= 4) g.rect(cx - 1, cy - 1, 2, 2, 'Y'); a('biohazard', 3); a('cryo', 1); break;
    case 'Kommunikation': a('radar', 1); a('console', 4); a('server', 2); break;
    case 'Probenlager': a('cryo', 2); a('cargo', 3); a('biohazard', 1); break;
    case 'Brutkammer': a('egg', 7); a('pod', 2); c.along(s.mid, 'egg', 4); break;
    case 'Nährbecken': if (r.w >= 4 && r.h >= 4) g.rect(r.x + 1, r.y + 1, r.w - 2, r.h - 2, 'Y'); a('pod', 3); break;
    case 'Kokonlager': a('pod', 6); a('web', 2); a('bones', 2); break;
    case 'Seziersaal': c.put('longtable', cx, cy, { color: '#c8ccd4' }); a('bones', 2); a('cryo', 1); a('alembic', 2); break;
    case 'Steuerorgan': c.put('reactor', cx - 1, cy - 1, { color: '#d27cf0' }); a('pod', 3); break;
    case 'Werkstatt': a('anvil', 1); a('pipes', 3); a('crate', 2); c.put('longtable', cx, cy); break;
    default: a('crate', 4); a('barrel', 2); a('cargo', 2);
  }
}

function spaceship(c, theme) {
  const { g, rng, noise, w, h } = c;
  c.tint = theme === 'alien' ? 'toxic' : 'day';
  g.each((x, y) => g.set(x, y, 'V'));
  const floor = 'M', wall = 'X';
  const roomList = [];
  const names = rng.shuffle([...SHIP_ROOMS[theme]]);
  let ni = 0;
  const windows = [];
  if (theme === 'station') {
    const cx = w >> 1, cy = h >> 1;
    const R = clamp(Math.floor(Math.min(w, h) * 0.17), 2, 8);
    const mods = [[0, -1], [1, 0], [0, 1], [-1, 0]];
    g.disc(cx, cy, R + 0.3, floor);
    const rects = mods.map(([dx, dy]) => {
      const reach = dx ? (w >> 1) - 2 : (h >> 1) - 2;
      const len = clamp(Math.floor((reach - R) * 0.7), 3, 14), wide = clamp(Math.floor((dx ? h : w) * 0.36), 3, 15);
      const start = reach - len + 1;
      for (let k = R - 1; k <= start; k++) { const x = cx + dx * k, y = cy + dy * k; g.set(x, y, floor); g.set(x + Math.abs(dy), y + Math.abs(dx), floor); }
      const a = start, b = start + len - 1;
      const r = dx ? { x: dx > 0 ? cx + a : cx - b, y: cy - (wide >> 1), w: len, h: wide } : { x: cx - (wide >> 1), y: dy > 0 ? cy + a : cy - b, w: wide, h: len };
      return r;
    });
    // Ringkorridor
    const ring = Math.round((R + (Math.min(w, h) >> 1) - 3) / 2);
    if (ring > R + 2 && Math.min(w, h) >= 30) {
      const pts = [[cx, cy - ring], [cx + ring, cy], [cx, cy + ring], [cx - ring, cy]];
      pts.forEach(([ax, ay], i) => {
        const [bx, by] = pts[(i + 1) % 4];
        const steps = ring * 4;
        const a0 = Math.atan2(ay - cy, ax - cx);
        for (let s = 0; s <= steps; s++) { const an = a0 + (s / steps) * (Math.PI / 2); g.disc(cx + Math.cos(an) * ring, cy + Math.sin(an) * ring, 0.8, floor); }
        void bx; void by;
      });
    }
    rects.forEach((r, i) => {
      const x = clamp(r.x, 1, w - 4), y = clamp(r.y, 1, h - 4);
      const rr = { x, y, w: Math.min(r.w, w - 1 - x), h: Math.min(r.h, h - 1 - y) };
      g.rect(rr.x - 1, rr.y - 1, rr.w + 2, rr.h + 2, wall);
      g.rect(rr.x, rr.y, rr.w, rr.h, floor);
      // Schleuse zum Korridor
      const [dx, dy] = mods[i];
      const bx = dx ? (dx > 0 ? rr.x - 1 : rr.x + rr.w) : cx, by = dy ? (dy > 0 ? rr.y - 1 : rr.y + rr.h) : cy;
      g.set(bx, by, 'D'); g.set(bx + Math.abs(dy), by + Math.abs(dx), 'D');
      roomList.push({ ...rr, name: i === 0 ? 'Brücke' : i === 2 ? 'Maschinenraum' : names[ni++ % names.length] });
    });
    roomList.push({ x: cx - R + 1, y: cy - R + 1, w: R * 2 - 1, h: R * 2 - 1, name: 'Zentrale' });
    g.set(cx, cy, 'S');
    c.spawn = { x: cx + 1.5, y: cy + 0.5 };
  } else {
    const horiz = w >= h;
    const L = horiz ? w : h, B = horiz ? h : w;
    const set = (a, b, ch) => (horiz ? g.set(L - 1 - a, b, ch) : g.set(b, a, ch)); // a=0 ist der Bug
    const get = (a, b) => (horiz ? g.get(L - 1 - a, b) : g.get(b, a));
    const mid = (B - 1) / 2;
    const maxHalf = Math.min(Math.floor(B / 2) - 1, 16);
    const a0 = 1, a1 = L - 2;
    const half = (a) => {
      const t = (a - a0) / (a1 - a0);
      let k = t < 0.3 ? 0.36 + (t / 0.3) * 0.56 : t < 0.78 ? 0.92 : 0.92 - (t - 0.78) * 0.5;
      if (theme === 'freighter' && t > 0.36 && t < 0.7) k = 1;
      if (theme === 'alien') k *= 0.8 + noise(a, 3, 0.22) * 0.45;
      return Math.min(maxHalf, Math.max(2, k * maxHalf));
    };
    for (let a = a0; a <= a1; a++) for (let b = 0; b < B; b++) if (Math.abs(b - mid) <= half(a) + 0.01 && b > 0 && b < B - 1) set(a, b, floor);
    // Aufteilung in Abschnitte
    const corr = [Math.floor(mid), Math.ceil(mid) === Math.floor(mid) ? Math.floor(mid) + 1 : Math.ceil(mid)];
    const bounds = [a0];
    const bridgeLen = clamp(Math.floor(L * 0.17), 3, 9), engLen = clamp(Math.floor(L * 0.17), 3, 9);
    bounds.push(a0 + bridgeLen);
    let p = a0 + bridgeLen + 1;
    const end = a1 - engLen - 1;
    while (end - p > 9) { const step = rng.int(5, 7); p += step; bounds.push(p); p += 1; }
    bounds.push(end + 1);
    for (let i = 1; i < bounds.length; i++) for (let b = 0; b < B; b++) if (get(bounds[i], b) === floor) set(bounds[i], b, wall);
    const sections = [];
    for (let i = 1; i < bounds.length - 1; i++) sections.push([bounds[i] + 1, bounds[i + 1] - 1]);
    const hasSides = maxHalf >= 5;
    if (hasSides) for (const [from, to] of sections) for (let a = from; a <= to; a++) for (const b of [corr[0] - 1, corr[1] + 1]) if (get(a, b) === floor) set(a, b, wall);
    // Hülle
    const hull = [];
    g.each((x, y, ch) => { if (ch === floor && (x === 0 || y === 0 || x === w - 1 || y === h - 1 || N8.some(([dx, dy]) => g.get(x + dx, y + dy) === 'V'))) hull.push([x, y]); });
    for (const [x, y] of hull) g.set(x, y, wall);
    const toRect = (from, to, bFrom, bTo) => (horiz ? { x: L - 1 - to, y: bFrom, w: to - from + 1, h: bTo - bFrom + 1 } : { x: bFrom, y: from, w: bTo - bFrom + 1, h: to - from + 1 });
    const extent = (from, to, sgn) => {
      let best = 0;
      for (let a = from; a <= to; a++) for (let k = 0; k < B; k++) { const b = sgn < 0 ? corr[0] - k : corr[1] + k; if (get(a, b) === floor || (b !== corr[0] && b !== corr[1] && get(a, b) === wall && get(a, b + sgn) === floor)) best = Math.max(best, k); }
      return best;
    };
    const door = (a, b) => set(a, b, 'D');
    // Schleusen in den Querwänden
    for (let i = 1; i < bounds.length; i++) for (const b of corr) {
      const a = bounds[i];
      if (isWalkable(get(a - 1, b)) && isWalkable(get(a + 1, b))) door(a, b);
    }
    for (const [from, to] of sections) {
      for (const sgn of [-1, 1]) {
        const k = extent(from, to, sgn);
        if (!hasSides || k < 3) continue;
        const b0 = sgn < 0 ? corr[0] - k : corr[1] + 2, b1 = sgn < 0 ? corr[0] - 2 : corr[1] + k;
        const bw = sgn < 0 ? corr[0] - 1 : corr[1] + 1;
        const am = from + ((to - from) >> 1);
        const spot = [am, am + 1, am - 1, from, to].find((a) => isWalkable(get(a, bw - sgn)) && isWalkable(get(a, bw + sgn)));
        if (spot === undefined) continue;
        door(spot, bw);
        roomList.push({ ...toRect(from, to, b0, b1), name: names[ni++ % names.length] });
      }
    }
    roomList.unshift({ ...toRect(a0 + 1, a0 + bridgeLen - 1, Math.floor(mid - half(a0 + bridgeLen - 1)) + 1, Math.ceil(mid + half(a0 + bridgeLen - 1)) - 1), name: 'Brücke' });
    roomList.push({ ...toRect(end + 2, a1 - 1, Math.floor(mid - half(a1 - 1)) + 1, Math.ceil(mid + half(a1 - 1)) - 1), name: 'Maschinenraum' });
    // Bugfenster und Seitenfenster
    for (let a = a0; a <= a1 - engLen; a++) for (let b = 0; b < B; b++) if (get(a, b) === wall && (a < a0 + bridgeLen - 1 || (a % 4 === 2))) {
      const space = N4.some(([dx, dy]) => { const gx = horiz ? L - 1 - a : b, gy = horiz ? b : a; return g.get(gx + dx, gy + dy) === 'V'; });
      if (space && N4.some(([da, db]) => isWalkable(get(a + da, b + db)))) windows.push(horiz ? [L - 1 - a, b] : [b, a]);
    }
    // Triebwerke am Heck
    const eh = Math.max(1, Math.floor(half(a1) * 0.6));
    for (const off of [-eh, eh]) for (let b = -1; b <= 1; b++) set(a1 + 1, Math.round(mid + off + b * 0.9), wall);
    for (const off of [-eh, eh]) {
      const b = Math.round(mid + off), [tx, ty] = horiz ? [0, b] : [b, h - 1];
      c.put('thruster', tx, ty, { any: true, size: 1, rot: horiz ? 45 : -45 });
    }
    const sa = a0 + bridgeLen + 2;
    const s = horiz ? [L - 1 - sa, corr[0]] : [corr[0], sa];
    c.spawn = { x: s[0] + 0.5, y: s[1] + 0.5 };
  }
  for (const [x, y] of windows) g.set(x, y, 'F');
  wallAround(g, wall, 'V');
  connect(g, { cost: (ch) => (ch === wall || ch === 'F' ? 8 : ch === 'V' ? 14 : 6), carve: (ch) => (ch === wall || ch === 'F' ? 'D' : floor), fill: () => wall, after: () => wallAround(g, wall, 'V') });
  if (!isWalkable(g.get(Math.floor(c.spawn.x), Math.floor(c.spawn.y)))) { let done = false; g.each((x, y, ch) => { if (!done && isWalkable(ch)) { c.spawn = { x: x + 0.5, y: y + 0.5 }; done = true; } }); }
  if (theme === 'alien') g.each((x, y, ch) => { if (ch === floor && noise(x, y, 0.25) > 0.65) g.set(x, y, 'Y'); });
  for (const r of roomList) {
    c.rooms.push(r);
    if (r.name === 'Zentrale') { c.along(c.slots(r).wall, 'console', 6); c.along(c.slots(r).mid, 'chair', 3); continue; }
    deckRoom(c, r, r.name, theme);
  }
  if (theme === 'alien') c.sprinkle(['egg', 'pod', 'web', 'bones'], (w * h) / 80, (x, y) => N4.some(([dx, dy]) => g.get(x + dx, y + dy) === wall));
}

const RUN = { dungeon, cave, forest, village, tavern, city, island, spaceship };
const EMPTY = { dungeon: '.', cave: '.', forest: 'g', village: 'g', tavern: 'g', city: 'C', island: 'W', spaceship: 'V' };

/** fill: true/1 normale Ausstattung, false/0 keine Gegenstände, Zahl 0…2 als Dichte. */
export function generateMap({ type = 'dungeon', theme, w = 32, h = 24, seed, fill = true } = {}) {
  const gen = GENERATORS.find((x) => x.id === type) || GENERATORS[0];
  const th = gen.themes.some((t) => t.id === theme) ? theme : gen.themes[0].id;
  w = clamp(Math.round(+w) || 32, 12, 80); h = clamp(Math.round(+h) || 24, 12, 80);
  if (seed === undefined || seed === null || seed === '') seed = (Math.random() * 1e9) | 0;
  const num = typeof seed === 'number' ? seed >>> 0 : hashStr(String(seed));
  const rng = random((num ^ hashStr(`${gen.id}/${th}`)) >>> 0);
  const density = fill === false ? 0 : typeof fill === 'number' ? clamp(fill, 0, 2) : 1;
  const c = makeCtx(w, h, rng, makeNoise(num), density, EMPTY[gen.id]);
  RUN[gen.id](c, th);
  return { w, h, rows: c.g.rows(), tokens: c.tokens, spawn: c.spawn, tint: c.tint, weather: c.weather, rooms: c.rooms, seed };
}
