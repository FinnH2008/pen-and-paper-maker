// Kleiner Dateiserver zum Ausprobieren: node tools/serve.mjs [--port 8080] [--host 0.0.0.0]
// Ausgeliefert werden nur index.html, css/, js/ und assets/.
import { createServer } from 'node:http';
import { readFile } from 'node:fs/promises';
import { extname, join, normalize, sep } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const ROOT = fileURLToPath(new URL('..', import.meta.url));
const TYPES = {
  '.html': 'text/html; charset=utf-8', '.js': 'text/javascript; charset=utf-8', '.css': 'text/css; charset=utf-8',
  '.json': 'application/json; charset=utf-8', '.woff2': 'font/woff2', '.svg': 'image/svg+xml', '.png': 'image/png', '.ico': 'image/x-icon',
};

export function serve({ port = 8080, host = '127.0.0.1' } = {}) {
  const server = createServer(async (req, res) => {
    try {
      let path = normalize(decodeURIComponent(new URL(req.url, 'http://x').pathname)).split(sep).filter(Boolean).join('/');
      if (!path || path === '.') path = 'index.html';
      if (!/^(index\.html$|(css|js|assets)\/)/.test(path) || path.split('/').some((p) => p.startsWith('.'))) throw new Error('nicht erlaubt');
      const body = await readFile(join(ROOT, path));
      res.writeHead(200, { 'content-type': TYPES[extname(path)] || 'application/octet-stream', 'cache-control': 'no-store', 'x-content-type-options': 'nosniff' });
      res.end(body);
    } catch {
      res.writeHead(404, { 'content-type': 'text/plain; charset=utf-8' });
      res.end('Nicht gefunden');
    }
  });
  return new Promise((resolve, reject) => server.once('error', reject).listen(port, host, () => resolve(server)));
}

if (import.meta.url === pathToFileURL(process.argv[1] || '').href) {
  const arg = (name, fallback) => { const i = process.argv.indexOf('--' + name); return i > 0 ? process.argv[i + 1] : fallback; };
  const host = arg('host', process.env.HOST || '127.0.0.1');
  const server = await serve({ port: +arg('port', process.env.PORT || 8080), host });
  console.log(`Pen & Paper Maker: http://${host === '0.0.0.0' ? 'localhost' : host}:${server.address().port}/`);
}
