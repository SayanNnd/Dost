// Takes the pictures of the film with a browser that has no window. Run it in the root of the repo.
//
//   node design/film/render.mjs --stills 0,300,900-960/12 --out shots/film    some frames as PNG files
//   node design/film/render.mjs --film design/film/.cache/picture.mkv          the film without sound, with no loss
//
// More for --film: --from 0 --to 1740 (frames), --workers 8, --sharp 2 (draws at twice the size, so edges that move are smooth),
// --blur 4 (pictures for one frame, so fast moves leave a soft trail), --events FILE (what the sound needs, as JSON).
// Playwright comes from NODE_PATH or from a node_modules folder. ffmpeg must be on the PATH.
import { spawn } from 'node:child_process';
import { once } from 'node:events';
import { existsSync, mkdirSync, rmSync, writeFileSync } from 'node:fs';
import { createRequire } from 'node:module';
import { dirname, resolve, sep } from 'node:path';
import { parseArgs } from 'node:util';

const names = ['stills', 'out', 'film', 'from', 'to', 'workers', 'sharp', 'blur', 'events', 'part'];
const { values: want } = parseArgs({ options: Object.fromEntries(names.map((name) => [name, { type: 'string' }])) });
const sharp = Number(want.sharp ?? 1);
const blur = Number(want.blur ?? 1);
const root = process.cwd();

/** Opens the film. Every file comes from this folder, and nothing comes from the network. */
async function open() {
  const { chromium } = createRequire(import.meta.url)('playwright');
  const browser = await chromium.launch({ args: ['--font-render-hinting=none', '--disable-lcd-text', '--force-color-profile=srgb', '--hide-scrollbars'] });
  const page = await browser.newPage({ viewport: { width: 1920, height: 1080 }, deviceScaleFactor: sharp, reducedMotion: 'no-preference', colorScheme: 'light' });
  // A mistake in the film stops the render. A film with a silent mistake in it is worse than no film.
  page.on('pageerror', (error) => { throw error; });
  page.on('console', (message) => { if (['error', 'assert'].includes(message.type())) throw new Error(message.text()); });
  await page.route('**', (route) => {
    const file = resolve(root, `.${decodeURIComponent(new URL(route.request().url()).pathname)}`);
    return file.startsWith(root + sep) && existsSync(file) ? route.fulfill({ path: file }) : route.abort();
  });
  await page.goto('http://film/design/film/film.html');
  await page.waitForFunction('window.film');
  const tab = await page.context().newCDPSession(page);
  const picture = async (frame, part = 0) => {
    await page.evaluate(([f, p]) => window.film.seek(f, p), [frame, part]);
    const { data } = await tab.send('Page.captureScreenshot', { format: 'png', optimizeForSpeed: true });
    return Buffer.from(data, 'base64');
  };
  return { browser, page, picture };
}

async function ended(child, name) {
  const [code] = await once(child, 'exit');
  if (code) throw new Error(`${name} stopped with code ${code}.`);
}

if (want.stills) {
  const out = want.out ?? 'shots/film';
  mkdirSync(out, { recursive: true });
  const { browser, picture } = await open();
  // "0,300,900-960/12": frames 0 and 300, then every twelfth frame from 900 to 960.
  for (const item of want.stills.split(',')) {
    const [range, step = 1] = item.split('/');
    const [first, last = first] = range.split('-').map(Number);
    for (let f = first; f <= last; f += Number(step)) writeFileSync(`${out}/f${String(f).padStart(4, '0')}.png`, await picture(f));
  }
  await browser.close();
} else if (want.part) {
  // One worker: a browser makes the pictures, and ffmpeg packs them as they come.
  const [first, last] = want.part.split('-').map(Number);
  const { browser, picture } = await open();
  const filters = [sharp > 1 && 'scale=1920:1080:flags=area', blur > 1 && `tmix=frames=${blur}`, blur > 1 && `select='not(mod(n+1,${blur}))'`, 'setpts=N/(60*TB)'];
  const ffmpeg = spawn('ffmpeg', ['-y', '-v', 'error', '-f', 'image2pipe', '-framerate', 60 * blur, '-c:v', 'png', '-i', '-', '-vf', filters.filter(Boolean).join(','),
    '-r', 60, '-c:v', 'libx264rgb', '-qp', 0, '-preset', 'ultrafast', '-threads', 2, want.film].map(String), { stdio: ['pipe', 'inherit', 'inherit'] });
  for (let f = first; f < last; f++) {
    // The shutter is open for half of the time of a frame.
    for (let n = 0; n < blur; n++) if (!ffmpeg.stdin.write(await picture(f, (0.5 * n) / blur))) await once(ffmpeg.stdin, 'drain');
  }
  ffmpeg.stdin.end();
  await ended(ffmpeg, 'ffmpeg');
  await browser.close();
} else if (want.film) {
  mkdirSync(dirname(want.film), { recursive: true });
  const { browser, page } = await open();
  const { frames, events } = await page.evaluate('({ frames: film.frames, events: film.events })');
  await browser.close();
  if (want.events) writeFileSync(want.events, JSON.stringify({ frames, fps: 60, events }));
  const first = Number(want.from ?? 0);
  const last = Number(want.to ?? frames);
  // shortcut: one browser and one ffmpeg for each worker, about two cores each. The build machine allows 16 cores for a job.
  const workers = Math.min(8, Number(want.workers ?? 8));
  const share = Math.ceil((last - first) / workers);
  const parts = [];
  for (let f = first; f < last; f += share) parts.push({ range: `${f}-${Math.min(last, f + share)}`, file: `${resolve(want.film)}.${parts.length}.mkv` });
  await Promise.all(parts.map(({ range, file }) => ended(
    spawn(process.execPath, [process.argv[1], '--part', range, '--film', file, '--sharp', sharp, '--blur', blur].map(String), { stdio: 'inherit' }), `The worker for ${range}`,
  )));
  const list = `${resolve(want.film)}.txt`;
  writeFileSync(list, parts.map(({ file }) => `file '${file}'\n`).join(''));
  await ended(spawn('ffmpeg', ['-y', '-v', 'error', '-f', 'concat', '-safe', '0', '-i', list, '-c', 'copy', want.film], { stdio: 'inherit' }), 'ffmpeg');
  for (const file of [list, ...parts.map((part) => part.file)]) rmSync(file);
} else {
  console.error('Use --stills or --film. See the top of this file.');
  process.exit(2);
}
