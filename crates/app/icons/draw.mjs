// Draws the icons of Dost again, after a change to the bulbul in ui/birds.js or ui/bird.js.
//   node crates/app/icons/draw.mjs
// The logo is the bulbul itself, with nothing behind it. It makes dost.svg, the PNG files, icon.ico and the icons of the Android app, and needs no packages.
import { writeFileSync } from 'node:fs';
import { crc32, deflateSync } from 'node:zlib';

// The painter needs only this much of a browser. `matches` asks for less movement, so the bird stands still with its eyes open.
globalThis.matchMedia = () => ({ matches: true });
globalThis.setInterval = () => 0;
const { bird } = await import('../../../ui/bird.js');

const cells = new Map();
let color;
const pen = {
  clearRect: () => cells.clear(),
  set fillStyle(value) { color = value.startsWith('#') ? value.match(/\w\w/g).map((v) => parseInt(v, 16)) : value.match(/\d+/g).map(Number); },
  fillRect: (x, y) => cells.set(`${x},${y}`, color),
};
bird({ style: { setProperty() {} }, getContext: () => pen }, { id: 'bulbul', branch: false });

const spots = [...cells.keys()].map((key) => key.split(',').map(Number));
const [left, top] = [0, 1].map((i) => Math.min(...spots.map((spot) => spot[i])));
const [width, height] = [[0, left], [1, top]].map(([i, first]) => Math.max(...spots.map((spot) => spot[i])) - first + 1);
const cell = (x, y) => cells.get(`${x + left},${y + top}`);

const save = (name, data) => writeFileSync(new URL(name, import.meta.url), data);

/** One path for each colour, on a grid of 32 by 32, so 32, 64 and 128 pixels are sharp. */
function svg() {
  const grid = 32;
  const [right, down] = [width, height].map((size) => Math.floor((grid - size) / 2));
  const paths = {};
  for (let y = 0; y < height; y++) {
    for (let x = 0, run; x < width; x += run) {
      const found = cell(x, y);
      run = 1;
      while (x + run < width && String(cell(x + run, y)) === String(found)) run++;
      if (found) (paths[`#${found.map((v) => v.toString(16).padStart(2, '0')).join('')}`] ??= []).push(`M${x + right} ${y + down}h${run}v1h-${run}z`);
    }
  }
  const body = Object.entries(paths).map(([fill, steps]) => `<path fill="${fill}" d="${steps.join('')}"/>`).join('');
  return `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 ${grid} ${grid}" shape-rendering="crispEdges">${body}</svg>\n`;
}

/** Whole pixels when they fill most of the picture. If not, the bird fills it and each pixel is the average of what is under it. */
function png(size) {
  const whole = Math.floor(size / width);
  const scale = whole * width > size * 0.72 ? whole : size / width;
  const [right, down] = [width, height].map((side) => Math.floor((size - Math.round(side * scale)) / 2));
  const fine = scale === whole ? 1 : 16;
  const lines = [];
  for (let y = 0; y < size; y++) {
    const line = Buffer.alloc(1 + size * 4);
    for (let x = 0; x < size; x++) {
      const sum = [0, 0, 0];
      let hits = 0;
      for (let j = 0; j < fine; j++) {
        for (let i = 0; i < fine; i++) {
          const found = cell(Math.floor((x - right + (i + 0.5) / fine) / scale), Math.floor((y - down + (j + 0.5) / fine) / scale));
          if (!found) continue;
          hits++;
          found.forEach((v, at) => { sum[at] += v; });
        }
      }
      if (hits) line.set([...sum.map((v) => Math.round(v / hits)), Math.round((255 * hits) / fine ** 2)], 1 + x * 4);
    }
    lines.push(line);
  }
  const chunk = (name, data) => {
    const body = Buffer.concat([Buffer.from(name), data]);
    const [length, sum] = [Buffer.alloc(4), Buffer.alloc(4)];
    length.writeUInt32BE(data.length);
    sum.writeUInt32BE(crc32(body));
    return Buffer.concat([length, body, sum]);
  };
  const head = Buffer.alloc(13);
  head.writeUInt32BE(size, 0);
  head.writeUInt32BE(size, 4);
  head.set([8, 6], 8); // 8 bits, with transparency
  const start = Buffer.from([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a]);
  return Buffer.concat([start, chunk('IHDR', head), chunk('IDAT', deflateSync(Buffer.concat(lines), { level: 9 })), chunk('IEND', Buffer.alloc(0))]);
}

/** Windows picks the size that it needs. Tauri takes the first one for the windows of the app. */
function ico(sizes) {
  const pictures = sizes.map(png);
  const head = Buffer.alloc(6 + 16 * sizes.length);
  head.writeUInt16LE(1, 2);
  head.writeUInt16LE(sizes.length, 4);
  let at = head.length;
  sizes.forEach((size, i) => {
    const entry = 6 + 16 * i;
    head.set([size % 256, size % 256, 0, 0, 1, 0, 32, 0], entry); // 0 means 256
    head.writeUInt32LE(pictures[i].length, entry + 8);
    head.writeUInt32LE(at, entry + 12);
    at += pictures[i].length;
  });
  return Buffer.concat([head, ...pictures]);
}

save('dost.svg', svg());
for (const size of [16, 48, 128, 512]) save(`${size}.png`, png(size));
save('icon.ico', ico([48, 16, 32, 128, 256]));

/** The same picture for Android. `size` is the room for it, and `space` is how much of that the bird gets. */
function vector(size, space, about, plain) {
  const scale = space / width;
  const paths = svg().matchAll(/fill="(#\w+)" d="([^"]+)"/g);
  const [right, down] = [width, height].map((side) => Math.floor((32 - side) / 2));
  const at = [[width, right], [height, down]].map(([side, from]) => (size / 2 - (from + side / 2) * scale).toFixed(2));
  const body = [...paths].map(([, fill, d]) => `        <path android:fillColor="${plain ?? fill.toUpperCase()}" android:pathData="${d}" />\n`).join('');
  return `<?xml version="1.0" encoding="utf-8"?>\n<!-- ${about} crates/app/icons/draw.mjs makes this file. -->\n<vector xmlns:android="http://schemas.android.com/apk/res/android" android:width="${size}dp" android:height="${size}dp" android:viewportWidth="${size}" android:viewportHeight="${size}">\n    <group android:scaleX="${scale.toFixed(3)}" android:scaleY="${scale.toFixed(3)}" android:translateX="${at[0]}" android:translateY="${at[1]}">\n${body}    </group>\n</vector>\n`;
}
const android = '../../../mobile/app/src/main/res/drawable';
save(`${android}/icon_bird.xml`, vector(108, 56, 'Inside the safe area of an adaptive icon.'));
save(`${android}/small.xml`, vector(24, 22, 'For notifications: Android uses only the shape.', '#FFFFFF'));
