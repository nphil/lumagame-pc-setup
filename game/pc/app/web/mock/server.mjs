// The built page with the fixtures behind it, under the program's own CSP:
//   npm run build && ART=<dir> node mock/server.mjs [port]
import { createServer } from 'node:http';
import { readFile } from 'node:fs/promises';
import { extname, join, normalize } from 'node:path';
import { fileURLToPath } from 'node:url';
import { api } from './api.mjs';

const DIST = fileURLToPath(new URL('../dist/', import.meta.url));
const TYPES = { '.html': 'text/html; charset=utf-8', '.js': 'text/javascript', '.css': 'text/css', '.svg': 'image/svg+xml', '.woff2': 'font/woff2' };
const CSP = "default-src 'self'; script-src 'self'; style-src 'self'; img-src 'self'; font-src 'self'; connect-src 'self'; base-uri 'none'; object-src 'none'";

export function serve(port = 0, options) {
  const handle = api(options);
  const server = createServer((req, res) => {
    handle(req, res, async () => {
      const path = normalize(new URL(req.url, 'http://mock').pathname);
      const file = join(DIST, path === '/' ? 'index.html' : path);
      const bytes = await readFile(file).catch(() => null);
      if (!bytes) return void res.writeHead(404).end();
      res.writeHead(200, { 'content-type': TYPES[extname(file)] ?? 'application/octet-stream', 'content-security-policy': CSP });
      res.end(bytes);
    }).catch((e) => {
      console.error(e);
      res.writeHead(500).end();
    });
  });
  return new Promise((ok) => server.listen(port, '127.0.0.1', () => ok(server)));
}

if (process.argv[1] === fileURLToPath(import.meta.url)) {
  const server = await serve(Number(process.argv[2] ?? 4180));
  console.log(`http://127.0.0.1:${server.address().port}/?mock=update`);
}
