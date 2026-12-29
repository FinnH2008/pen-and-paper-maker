// Alle Ende-zu-Ende-Prüfungen nacheinander: npm run test:e2e
// Braucht Playwright mit Chromium (im Projekt oder global installiert).
import { spawnSync } from 'node:child_process';
import { fileURLToPath } from 'node:url';

const failed = [];
for (const name of ['net', 'voice', 'spiel']) {
  console.log(`\n── ${name} ──`);
  const r = spawnSync(process.execPath, [fileURLToPath(new URL(`./${name}.mjs`, import.meta.url))], { stdio: 'inherit', timeout: 600000 });
  if (r.status !== 0) failed.push(name);
}
console.log(failed.length ? `\nFehlgeschlagen: ${failed.join(', ')}` : '\nAlle Ende-zu-Ende-Prüfungen bestanden.');
process.exit(failed.length ? 1 : 0);
