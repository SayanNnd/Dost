// Shows the pages of Dost in a browser, with imitations of the engine and of Chrome. Nothing is built.
//   node preview/serve.mjs [port]
// A saved change to ui/, extension/ or preview/ shows at once. This folder is not in the app or in the extension.
import { existsSync, readFileSync, watch } from 'node:fs';
import { readFile } from 'node:fs/promises';
import { createServer } from 'node:http';
import { extname, join } from 'node:path';
import { fileURLToPath } from 'node:url';

const root = fileURLToPath(new URL('..', import.meta.url));
const port = Number(process.argv[2]) || 5173;
const SHOWN = ['ui', 'extension', 'preview', 'mobile/page'];
const TYPES = { '.html': 'text/html', '.css': 'text/css', '.js': 'text/javascript', '.json': 'application/json', '.svg': 'image/svg+xml', '.woff2': 'font/woff2', '.png': 'image/png' };

/** The languages and voices of the real app. */
function tables() {
  const source = readFileSync(join(root, 'crates/core/src/languages.rs'), 'utf8');
  const table = (name) => [...source.split(`pub const ${name}:`)[1].split('];')[0].matchAll(/\("([^"]+)",\s*"([^"]+)"\)/g)].map((m) => [m[1], m[2]]);
  const languages = table('LANGUAGES');
  const voices = [...source.split('pub const VOICES:')[1].split('];')[0].matchAll(/\("([a-z_]+)", (?:true|false)\)/g)].map(([, id]) => [id, id.replaceAll('_', ', ')]);
  return { languages, voices };
}

const open = new Set();
let soon;
for (const folder of SHOWN) {
  watch(join(root, folder), { recursive: true }, () => {
    clearTimeout(soon);
    soon = setTimeout(() => open.forEach((page) => page.write('data: changed\n\n')), 100);
  });
}

const server = createServer(async (request, response) => {
  const path = decodeURIComponent(new URL(request.url, 'http://localhost').pathname);
  const send = (type, body) => response.writeHead(200, { 'content-type': `${type}; charset=utf-8`, 'cache-control': 'no-store' }).end(body);
  if (path === '/changes') {
    response.writeHead(200, { 'content-type': 'text/event-stream', 'cache-control': 'no-store' }).write('\n');
    open.add(response);
    return request.on('close', () => open.delete(response));
  }
  try {
    if (path === '/') return send('text/html', await readFile(join(root, 'preview/index.html')));
    if (path === '/preview/tables.json') return send('application/json', JSON.stringify(tables()));
    // The real file comes from Rust. The preview has its own.
    const file = join(root, path === '/extension/wasm/dost.js' ? 'preview/dost.js' : path);
    if (!SHOWN.some((folder) => file.startsWith(join(root, folder, '/'))) || !existsSync(file)) return response.writeHead(404).end();
    const type = TYPES[extname(file)] ?? 'application/octet-stream';
    let body = await readFile(file);
    if (type === 'text/html') body = String(body).replace('<head>', '<head>\n  <script src="/preview/fake.js"></script>');
    // The Android app adds the same files: Pages.kt.
    if (new URL(request.url, 'http://localhost').searchParams.has('phone')) body = body.replace('</head>', '<link rel="stylesheet" href="/mobile/page/phone.css">\n<script defer src="/mobile/page/words.js"></script>\n<script defer src="/mobile/page/phone.js"></script>\n<script defer src="/mobile/page/family.js"></script>\n</head>');
    send(type, body);
  } catch (error) {
    response.writeHead(500).end(String(error));
  }
});
server.on('error', (error) => {
  console.error(error.code === 'EADDRINUSE' ? `Port ${port} is in use. Give another one: node preview/serve.mjs 5174` : error);
  process.exit(1);
});
server.listen(port, '127.0.0.1', () => console.log(`Dost preview: http://localhost:${port}   (Ctrl+C to stop)`));
