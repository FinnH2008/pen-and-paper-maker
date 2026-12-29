// Gelände: ein Zeichen pro Kartenzelle.
//   blocks  versperrt Sicht und Weg · solid versperrt nur den Weg
//   soft    organischer, ausgefranster Rand · order: höhere Werte überlappen niedrigere
//   tex     Texturart in map/textures.js · c: [Grundfarbe, dunkler, heller]
export const TERRAIN = {
  '.': { name: 'Leer', group: 'Basis', tex: 'none', c: ['#0d1614', '#0d1614', '#0d1614'], order: 0, solid: true },
  g: { name: 'Gras', group: 'Natur', tex: 'grass', c: ['#5d7f45', '#4c6b39', '#779a58'], order: 20, soft: true },
  G: { name: 'Hohes Gras', group: 'Natur', tex: 'tallgrass', c: ['#4b7038', '#38592b', '#7da355'], order: 24, soft: true },
  f: { name: 'Waldboden', group: 'Natur', tex: 'leaves', c: ['#55512f', '#423f25', '#75693b'], order: 18, soft: true },
  e: { name: 'Erde', group: 'Natur', tex: 'dirt', c: ['#7a5f43', '#644c35', '#93765a'], order: 14, soft: true },
  p: { name: 'Kiesweg', group: 'Natur', tex: 'gravel', c: ['#978a74', '#7c705d', '#b5a88f'], order: 22, soft: true },
  s: { name: 'Sand', group: 'Natur', tex: 'sand', c: ['#d0b47c', '#b99b63', '#e3cc9a'], order: 12, soft: true },
  n: { name: 'Schnee', group: 'Natur', tex: 'snow', c: ['#dfe7ea', '#c3d0d6', '#f6fafb'], order: 30, soft: true },
  i: { name: 'Eis', group: 'Natur', tex: 'ice', c: ['#a9cddb', '#86b2c4', '#d3ebf3'], order: 10, soft: true },
  w: { name: 'Wasser', group: 'Natur', tex: 'water', c: ['#3f7f9c', '#33698a', '#6aa9bf'], order: 6, soft: true },
  W: { name: 'Tiefes Wasser', group: 'Natur', tex: 'water', c: ['#274f70', '#1e3f5c', '#3f7093'], order: 4, soft: true, solid: true },
  m: { name: 'Sumpf', group: 'Natur', tex: 'swamp', c: ['#4d5a3a', '#39452c', '#6f7d4b'], order: 8, soft: true },
  l: { name: 'Lava', group: 'Natur', tex: 'lava', c: ['#d9501e', '#7c1f10', '#ffc04a'], order: 7, soft: true, solid: true, glow: '#ff7a2a' },
  a: { name: 'Asche', group: 'Natur', tex: 'dirt', c: ['#55504d', '#413d3b', '#716b67'], order: 13, soft: true },
  r: { name: 'Felsboden', group: 'Natur', tex: 'rock', c: ['#6f6d68', '#585651', '#8b8983'], order: 16, soft: true },
  b: { name: 'Dickicht', group: 'Natur', tex: 'bush', c: ['#2f5230', '#1f3a22', '#4c7a45'], order: 40, soft: true, blocks: true },
  R: { name: 'Felswand', group: 'Natur', tex: 'cliff', c: ['#4a4743', '#302e2b', '#6d6963'], order: 60, soft: true, blocks: true },
  c: { name: 'Steinboden', group: 'Gebäude', tex: 'flagstone', c: ['#77756d', '#5d5b55', '#8f8d84'], order: 26 },
  C: { name: 'Kopfsteinpflaster', group: 'Gebäude', tex: 'cobble', c: ['#807a70', '#5f5a52', '#9c958a'], order: 26 },
  h: { name: 'Holzdielen', group: 'Gebäude', tex: 'planks', c: ['#94683f', '#744f2e', '#b0835a'], order: 27 },
  H: { name: 'Dunkles Holz', group: 'Gebäude', tex: 'planks', c: ['#5c3f2a', '#432c1c', '#785640'], order: 27 },
  t: { name: 'Marmorfliesen', group: 'Gebäude', tex: 'tiles', c: ['#c9c6bd', '#a19e95', '#e4e1d8'], order: 27 },
  k: { name: 'Roter Teppich', group: 'Gebäude', tex: 'carpet', c: ['#8f2f35', '#6e2128', '#c9964a'], order: 28 },
  K: { name: 'Blauer Teppich', group: 'Gebäude', tex: 'carpet', c: ['#2f4f86', '#223a66', '#b9a35a'], order: 28 },
  S: { name: 'Treppe', group: 'Gebäude', tex: 'stairs', c: ['#8a877d', '#55534c', '#aaa79c'], order: 29 },
  '#': { name: 'Steinmauer', group: 'Mauern', tex: 'wall', c: ['#4b4a48', '#2a2927', '#6e6c69'], order: 62, blocks: true },
  B: { name: 'Ziegelmauer', group: 'Mauern', tex: 'brick', c: ['#7b4034', '#4f2a23', '#9d5a4a'], order: 62, blocks: true },
  T: { name: 'Holzwand', group: 'Mauern', tex: 'woodwall', c: ['#56391f', '#362312', '#7a5533'], order: 62, blocks: true },
  D: { name: 'Tür (zu)', group: 'Mauern', tex: 'door', c: ['#8a5a2e', '#4b2f17', '#c98f4e'], order: 63, blocks: true, door: 'closed' },
  O: { name: 'Tür (offen)', group: 'Mauern', tex: 'dooropen', c: ['#8a5a2e', '#4b2f17', '#c98f4e'], order: 63, door: 'open' },
  Q: { name: 'Tür (verschlossen)', group: 'Mauern', tex: 'doorlock', c: ['#6d4a2c', '#3d2815', '#d3b04c'], order: 63, blocks: true, door: 'locked' },
  F: { name: 'Fenster', group: 'Mauern', tex: 'window', c: ['#8fc3d6', '#4b4a48', '#d8f0f8'], order: 62, solid: true },
  M: { name: 'Metallboden', group: 'Zukunft', tex: 'metal', c: ['#5b666d', '#465057', '#77848c'], order: 26 },
  L: { name: 'Laborfliesen', group: 'Zukunft', tex: 'tiles', c: ['#b9c9cc', '#8ea3a8', '#dbe7e9'], order: 26 },
  X: { name: 'Metallwand', group: 'Zukunft', tex: 'metalwall', c: ['#333d44', '#1d2429', '#5f7079'], order: 62, blocks: true },
  N: { name: 'Neonraster', group: 'Zukunft', tex: 'neon', c: ['#171a2c', '#0e1020', '#2fd6d0'], order: 25, glow: '#2fd6d0' },
  A: { name: 'Asphalt', group: 'Zukunft', tex: 'asphalt', c: ['#45474a', '#36383b', '#5c5f63'], order: 23 },
  Y: { name: 'Giftschleim', group: 'Zukunft', tex: 'swamp', c: ['#6f9e2a', '#42651a', '#b9e04a'], order: 9, soft: true, glow: '#a5d63a' },
  V: { name: 'Weltraum', group: 'Zukunft', tex: 'space', c: ['#0a0c18', '#05060d', '#c9d4ff'], order: 2, solid: true },
};
// '?' = für Spieler verdeckt
export const isBlocking = (ch) => !!TERRAIN[ch]?.blocks;
export const isWalkable = (ch) => ch !== '?' && !!TERRAIN[ch] && !TERRAIN[ch].blocks && !TERRAIN[ch].solid;
export const TERRAIN_GROUPS = ['Natur', 'Gebäude', 'Mauern', 'Zukunft', 'Basis'];
