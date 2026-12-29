// Baut die mitgelieferten Bibliotheken (Symbole, Schriften, JS-Libs) aus den npm-Paketen.
// Nur nötig, wenn ein Paket aktualisiert wird:  npm install && npm run assets
import { readFileSync, writeFileSync, mkdirSync, rmSync, copyFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const nm = (p) => join(root, 'node_modules', p);
const json = (p) => JSON.parse(readFileSync(nm(p), 'utf8'));
const CHUNK = 100;

const out = join(root, 'assets/icons');
rmSync(out, { recursive: true, force: true });
mkdirSync(out, { recursive: true });

function writeChunks(prefix, names, bodyOf) {
  for (let i = 0; i < names.length; i += CHUNK) {
    const chunk = {};
    for (const n of names.slice(i, i + CHUNK)) chunk[n] = bodyOf(n);
    writeFileSync(join(out, `${prefix}-${i / CHUNK}.json`), JSON.stringify(chunk));
  }
}

// --- Game Icons (CC BY 3.0) ---
{
  const set = json('@iconify-json/game-icons/icons.json');
  const names = Object.keys(set.icons).sort();
  writeChunks('gi', names, (n) => set.icons[n].body);
  writeFileSync(join(out, 'gi-index.json'), JSON.stringify({ chunk: CHUNK, size: 512, names }));
  console.log('game-icons:', names.length);
}

// --- Fluent Emoji Flat (MIT), mit deutschen Suchwörtern aus emojibase ---
{
  const set = json('@iconify-json/fluent-emoji-flat/icons.json');
  const chars = json('@iconify-json/fluent-emoji-flat/chars.json');
  const meta = json('@iconify-json/fluent-emoji-flat/metadata.json');
  const norm = (h) => h.toLowerCase().replace(/-fe0f/g, '');
  const de = new Map();
  for (const e of json('emojibase-data/de/compact.json')) {
    de.set(norm(e.hexcode), e);
    for (const s of e.skins || []) de.set(norm(s.hexcode), { ...e, label: e.label });
  }
  const label = {};
  for (const [hex, name] of Object.entries(chars)) {
    const e = de.get(norm(hex));
    if (e && !label[name]) label[name] = [e.label, ...(e.tags || [])].join(' ').toLowerCase();
  }
  const cat = {};
  for (const [c, list] of Object.entries(meta.categories)) for (const n of list) cat[n] = c;
  const names = Object.keys(set.icons).sort();
  writeChunks('em', names, (n) => set.icons[n].body);
  writeFileSync(join(out, 'em-index.json'), JSON.stringify({
    chunk: CHUNK, size: 32, names,
    labels: names.map((n) => label[n] || ''),
    cats: names.map((n) => cat[n] || ''),
  }));
  console.log('fluent-emoji:', names.length, 'mit deutschem Namen:', Object.keys(label).length);
}

// --- Schriften (OFL) ---
mkdirSync(join(root, 'assets/fonts'), { recursive: true });
for (const [pkg, weights] of [['grenze', [500, 700]], ['barlow-semi-condensed', [400, 500, 600, 700]]]) {
  for (const w of weights) for (const sub of ['latin', 'latin-ext']) {
    const f = `${pkg}-${sub}-${w}-normal.woff2`;
    copyFileSync(nm(`@fontsource/${pkg}/files/${f}`), join(root, 'assets/fonts', f));
  }
}

// --- JS-Bibliotheken ---
mkdirSync(join(root, 'js/lib'), { recursive: true });
copyFileSync(nm('htm/preact/standalone.module.js'), join(root, 'js/lib/preact.js'));
copyFileSync(nm('peerjs/dist/peerjs.min.js'), join(root, 'js/lib/peerjs.min.js'));
console.log('fertig');
