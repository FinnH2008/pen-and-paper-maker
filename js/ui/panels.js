// Registry der Seitenleiste. Ein Panel-Modul exportiert:
//   default   Preact-Komponente ({ app }) – Inhalt des Reiters
//   Overlay?  Komponente ({ app }), die dauerhaft über der Karte liegt (Story-Karte, Würfelanimation …)
//   init?     (app) => cleanup? – läuft einmal, wenn die Runde beginnt (Hintergrunddienste)
//   badge?    (app) => Zahl|'' – Markierung am Reiter
import { html, Empty } from './common.js';

export const PANELS = [
  { id: 'chat', name: 'Chat', icon: 'gi:conversation', roles: ['gm', 'player'], load: () => import('./chat.js') },
  { id: 'chars', name: 'Figuren', icon: 'gi:character', roles: ['gm', 'player'], load: () => import('./chars.js') },
  { id: 'combat', name: 'Kampf', icon: 'gi:crossed-swords', roles: ['gm', 'player'], load: () => import('./combat.js') },
  { id: 'scenes', name: 'Szenen', icon: 'gi:treasure-map', roles: ['gm'], load: () => import('./scenes.js') },
  { id: 'story', name: 'Story', icon: 'gi:scroll-unfurled', roles: ['gm', 'player'], load: () => import('./story.js') },
  { id: 'tables', name: 'Tabellen', icon: 'gi:perspective-dice-six-faces-random', roles: ['gm'], load: () => import('./tables.js') },
  { id: 'soundboard', name: 'Sounds', icon: 'gi:drum', roles: ['gm'], load: () => import('./soundboard.js') },
  { id: 'ai', name: 'KI', icon: 'gi:brain', roles: ['gm'], load: () => import('./ai.js') },
  { id: 'npc', name: 'Reden', icon: 'gi:conversation', roles: ['player'], load: () => import('./ai.js') },
  { id: 'voice', name: 'Stimmen', icon: 'gi:microphone', roles: ['gm', 'player'], load: () => import('./voice.js') },
];

const Missing = () => html`<${Empty} icon="hourglass" title="Noch nicht da">Dieser Bereich wird gerade gebaut.<//>`;
const cache = new Map();

/** → Promise<Modul>; fehlt die Datei oder ist sie kaputt, kommt ein Platzhalter. */
export function loadPanel(panel) {
  if (!cache.has(panel.id)) {
    cache.set(panel.id, panel.load().catch((e) => {
      console.warn(`Bereich „${panel.id}“ nicht geladen:`, e.message);
      return { default: Missing, missing: true };
    }));
  }
  return cache.get(panel.id);
}
