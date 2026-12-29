// Stellt die Web-Oberfläche für die Windows-App zusammen: kopiert sie nach dist/.
import { cp, mkdir, rm, stat } from 'node:fs/promises';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = join(dirname(fileURLToPath(import.meta.url)), '..');
const dist = join(root, 'dist');
const parts = ['index.html', 'css', 'js', 'assets'];

for (const part of parts) {
  if (!(await stat(join(root, part)).catch(() => null))) {
    console.error(`build-web: ${part} fehlt`);
    process.exit(1);
  }
}
await rm(dist, { recursive: true, force: true });
await mkdir(dist);
for (const part of parts) await cp(join(root, part), join(dist, part), { recursive: true });
console.log(`build-web: ${parts.join(', ')} → dist/`);
