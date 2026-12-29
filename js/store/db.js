// Speicher im Browser: Kampagnen und Dateien in IndexedDB, kleine Einstellungen in localStorage.
const NAME = 'pnpm', VERSION = 1, PREF = 'pnpm.';
let opening = null;

function open() {
  opening ??= new Promise((resolve, reject) => {
    const req = indexedDB.open(NAME, VERSION);
    req.onupgradeneeded = () => {
      for (const s of ['campaigns', 'assets']) {
        if (!req.result.objectStoreNames.contains(s)) req.result.createObjectStore(s, { keyPath: 'id' });
      }
    };
    req.onsuccess = () => {
      req.result.onversionchange = () => { req.result.close(); opening = null; };
      resolve(req.result);
    };
    req.onerror = () => { opening = null; reject(new Error('Der Browser-Speicher ist nicht verfügbar.')); };
  });
  return opening;
}

async function run(store, mode, fn) {
  const db = await open();
  return new Promise((resolve, reject) => {
    const tx = db.transaction(store, mode);
    const req = fn(tx.objectStore(store));
    tx.oncomplete = () => resolve(req.result);
    tx.onabort = tx.onerror = () => reject(new Error(tx.error?.name === 'QuotaExceededError'
      ? 'Der Speicherplatz des Browsers ist voll.' : 'Speichern oder Laden ist fehlgeschlagen.'));
  });
}

// Kurzliste, zuletzt geänderte zuerst.
export async function listCampaigns() {
  const all = await run('campaigns', 'readonly', (s) => s.getAll());
  return all
    .map((c) => ({ id: c.id, name: c.name, created: c.created, updated: c.updated, system: c.system?.name || '' }))
    .sort((a, b) => (b.updated || 0) - (a.updated || 0));
}
export const loadCampaign = async (id) => (await run('campaigns', 'readonly', (s) => s.get(id))) ?? null;
export const saveCampaign = async (state) => { await run('campaigns', 'readwrite', (s) => s.put(state)); };
export const deleteCampaign = async (id) => { await run('campaigns', 'readwrite', (s) => s.delete(id)); };

export const putAsset = async (rec) => { await run('assets', 'readwrite', (s) => s.put(rec)); };
export const getAsset = async (id) => (await run('assets', 'readonly', (s) => s.get(id))) ?? null;
export const listAssets = async () => run('assets', 'readonly', (s) => s.getAll());
export const deleteAsset = async (id) => { await run('assets', 'readwrite', (s) => s.delete(id)); };

export function getPref(key, fallback = null) {
  try {
    const v = localStorage.getItem(PREF + key);
    return v === null ? fallback : JSON.parse(v);
  } catch { return fallback; }
}
export function setPref(key, val) {
  try {
    if (val === undefined) localStorage.removeItem(PREF + key);
    else localStorage.setItem(PREF + key, JSON.stringify(val));
  } catch { /* privater Modus oder voll: Einstellung gilt nur bis zum Neuladen */ }
}
