// Draws the pictures of the installer again, after a change to preview/installer.html or to the birds.
//   node preview/serve.mjs            in one terminal
//   node crates/app/installer/draw.mjs [port]
// Needs playwright-core and Chrome. The pictures are twice as large as in the page, and the installer makes them smaller for the screen.
import { createRequire } from 'node:module';
import { fileURLToPath } from 'node:url';

const { chromium } = createRequire(`${process.env.PLAYWRIGHT ?? process.cwd()}/`)('playwright-core');
const browser = await chromium.launch({ channel: 'chrome' });
const page = await browser.newPage({ viewport: { width: 760, height: 900 }, deviceScaleFactor: 2, reducedMotion: 'reduce' });
page.on('pageerror', (error) => { throw error; });
await page.goto(`http://localhost:${process.argv[2] ?? 5173}/preview/installer.html`);
await page.waitForSelector('[data-ready]');
for (const part of await page.$$('body > [id]')) {
  const name = await part.getAttribute('id');
  await part.screenshot({ path: fileURLToPath(new URL(`pictures/${name}.png`, import.meta.url)) });
  const { width, height } = await part.boundingBox();
  console.log(name, width, height);
}
await browser.close();
