#!/usr/bin/env node
// Renders the film of the video panel and encodes it. Needs Node, Playwright with Chromium, and ffmpeg.
//
//   node site/variants/friend/film/render.mjs
//
// It writes site/variants/friend/media/dost-film.mp4 (H.264, yuv420p, +faststart) and dost-film.jpg (the poster,
// which is frame 0, so the video starts on the picture that the page already shows). --frames N renders only N
// frames into film/frames/ and skips the video, to look at a few.
import http from 'node:http';
import fs from 'node:fs';
import path from 'node:path';
import { execFileSync } from 'node:child_process';
import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';

const require = createRequire(import.meta.url);
const { chromium } = require('playwright');

const here = path.dirname(fileURLToPath(import.meta.url));
const root = path.resolve(here, '../..'); // site/variants, so that ../_shared/ resolves
const frames = path.join(here, 'frames');
const media = path.resolve(here, '../media');
const only = process.argv.includes('--frames') ? Number(process.argv[process.argv.indexOf('--frames') + 1]) : 0;
const TYPES = { '.html': 'text/html; charset=utf-8', '.js': 'text/javascript; charset=utf-8', '.css': 'text/css', '.woff2': 'font/woff2' };

const server = http.createServer((request, response) => {
  const file = path.join(root, decodeURIComponent(new URL(request.url, 'http://x').pathname));
  if (!file.startsWith(root) || !fs.existsSync(file) || fs.statSync(file).isDirectory()) return response.writeHead(404).end();
  response.writeHead(200, { 'content-type': TYPES[path.extname(file)] ?? 'application/octet-stream' });
  fs.createReadStream(file).pipe(response);
});
await new Promise((done) => server.listen(0, '127.0.0.1', done));

const browser = await chromium.launch();
const page = await browser.newPage({ viewport: { width: 1280, height: 720 } });
page.on('pageerror', (error) => { console.error(error); process.exitCode = 1; });
await page.goto(`http://127.0.0.1:${server.address().port}/friend/film/film.html`);
await page.waitForFunction(() => window.film);
const { count, FPS, BG } = await page.evaluate(async () => { await window.film.ready; return window.film; });

fs.rmSync(frames, { recursive: true, force: true });
fs.mkdirSync(frames, { recursive: true });
const total = only || count;
for (let n = 0; n < total; n += 1) {
  const png = await page.evaluate((i) => { window.film.frame(i); return document.getElementById('film').toDataURL('image/png'); }, n);
  fs.writeFileSync(path.join(frames, `${String(n).padStart(4, '0')}.png`), Buffer.from(png.split(',')[1], 'base64'));
}
await browser.close();
server.close();
console.log(`${total} frames, background ${BG}`);

if (!only) {
  fs.mkdirSync(media, { recursive: true });
  const video = path.join(media, 'dost-film.mp4');
  execFileSync('ffmpeg', ['-y', '-v', 'error', '-framerate', String(FPS), '-i', path.join(frames, '%04d.png'),
    '-c:v', 'libx264', '-preset', 'slow', '-tune', 'animation', '-crf', '27', '-pix_fmt', 'yuv420p',
    '-colorspace', 'bt709', '-color_primaries', 'bt709', '-color_trc', 'bt709', '-movflags', '+faststart', '-an', video]);
  execFileSync('ffmpeg', ['-y', '-v', 'error', '-i', path.join(frames, '0000.png'), '-q:v', '4', path.join(media, 'dost-film.jpg')]);
  fs.rmSync(frames, { recursive: true, force: true });
  console.log(`${video}: ${(fs.statSync(video).size / 1e6).toFixed(2)} MB`);
}
