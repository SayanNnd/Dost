// The film of the video panel: two birds made of letters talk across the title, standing on a wave of
// letters from nine Indian scripts. Every motion repeats exactly in LOOP seconds, so the video loops
// without a seam. render.mjs calls window.film.frame(n) for each frame.
import { measure, draw, ORDER } from '../ascii.js';
import { paintedBird, readPixels, ALL } from '../painter.js';

const FPS = 24;
const LOOP = 12;
const BG = '#989898'; // the panel grey of the page, so the video has no edge
const W = 1280;
const H = 720;
const CELL = 12;
const COLS = Math.ceil(W / CELL);
const ROWS = Math.ceil(H / CELL);
const SEGMENT = LOOP / 3; // one pair of birds
const FORM = 0.7; // seconds to come together from letters, and to fall apart
const BASE = 50; // row of the calm wave
const TALK = [[0.9, 2.0], [2.15, 3.15]]; // when the left and the right bird speak, in a segment

const pen = document.getElementById('film').getContext('2d');
const pairs = [0, 1, 2].map((k) => [ALL[(2 * k) % ALL.length], ALL[(2 * k + 1) % ALL.length]]);
const voice = {};
const painters = Object.fromEntries(ALL.map(({ id }) => {
  const canvas = document.createElement('canvas');
  voice[id] = 0;
  return [id, { canvas, bird: paintedBird(canvas, { branch: false, id, voice: () => voice[id] }) }];
}));
let steps = 0;
let table;

const fade = (x) => Math.min(1, Math.max(0, x));
const smooth = (x) => fade(x) * fade(x) * (3 - 2 * fade(x));
const noise = (c, r) => {
  let h = Math.imul(c * 73856093 ^ r * 19349663, 0x9e3779b1);
  h ^= h >>> 15;
  return (h >>> 0) / 4294967296;
};
const hex = (r, g, b) => `#${[r, g, b].map((v) => Math.round(v).toString(16).padStart(2, '0')).join('')}`;
const mix = (a, b, share) => a.map((v, i) => v + (b[i] - v) * share);

/** A sound that opens and shuts the beak: syllables at about 4 a second. */
const loudness = (t) => Math.max(0, Math.sin(t * 2 * Math.PI * 4.2)) * (0.55 + 0.45 * Math.sin(t * 2 * Math.PI * 0.9));

function crest(c, t, bump) {
  const turn = (t / LOOP) * 2 * Math.PI;
  return BASE + 2.2 * Math.sin((c / COLS) * 1.5 * 2 * Math.PI + turn) + 0.8 * Math.sin((c / COLS) * 3 * 2 * Math.PI - 2 * turn) - bump(c);
}

function frame(n) {
  const t = n / FPS;
  // The painters of the birds run on the clock of the film, 60 ms a step. Three steps first, so no bird blinks at 0.
  while (steps < 3 + Math.floor((t * 1000) / 60)) {
    for (const { bird } of Object.values(painters)) bird.step();
    steps += 1;
  }
  const u = (t + FORM) % LOOP;
  const index = Math.floor(u / SEGMENT);
  const local = u - index * SEGMENT;
  const shown = local < FORM ? smooth(local / FORM) : smooth((SEGMENT - local) / FORM);
  const speaking = TALK.map(([from, to]) => local > from && local < to);
  const birds = pairs[index].map((look, side) => {
    const { canvas, bird } = painters[look.id];
    voice[look.id] = speaking[side] ? loudness(local) : 0;
    bird.state(speaking[side] ? 'speaking' : 'idle');
    return { look, side, pixels: readPixels(canvas), script: ORDER[(index * 2 + side) % ORDER.length] };
  });
  const talker = speaking.indexOf(true);
  const bump = (c) => {
    if (talker < 0) return 0;
    const at = talker === 0 ? 17 : COLS - 17;
    return 1.6 * loudness(local) * Math.exp(-(((c - at) / 14) ** 2));
  };

  // Each bird stands on the wave, the right one turned to face the left one.
  for (const b of birds) {
    b.col = b.side === 0 ? 4 : COLS - 4 - b.pixels.width;
    b.row = Math.round(crest(b.col + 14, t, bump)) - b.pixels.height;
  }
  const flying = speech(birds, talker, local);
  const band = (c) => ORDER[Math.floor((c / COLS) * ORDER.length + (t / LOOP) * ORDER.length) % ORDER.length];

  pen.fillStyle = BG;
  pen.fillRect(0, 0, W, H);
  draw(pen, table, {
    cols: COLS,
    rows: ROWS,
    cell: CELL,
    seed: Math.floor(t * 6),
    size: 1.05,
    weight: 500,
    cellAt(c, r) {
      for (const b of birds) {
        const x = c - b.col;
        const y = r - b.row;
        if (x < 0 || y < 0 || x >= b.pixels.width || y >= b.pixels.height) continue;
        const i = (y * b.pixels.width + (b.side ? b.pixels.width - 1 - x : x)) * 4;
        const { data } = b.pixels;
        if (data[i + 3] < 128 || noise(c, r) > shown) continue;
        const ink = (0.2126 * data[i] + 0.7152 * data[i + 1] + 0.0722 * data[i + 2]) / 255;
        return { value: 0.5 + 0.5 * (1 - ink), script: b.script, color: hex(data[i], data[i + 1], data[i + 2]), weight: 600 };
      }
      const letter = flying.get(c * 1000 + r);
      if (letter) return letter;
      const depth = r - crest(c, t, bump);
      if (depth < 0) return null;
      const value = Math.exp(-depth / 4.5) * (0.82 + 0.18 * noise(c, r));
      return { value, script: band(c), color: hex(...mix([168, 168, 166], [246, 246, 244], value)) };
    },
  });
}

/** Letters that leave the beak of the bird that speaks and fly over the title to the other bird. */
function speech(birds, talker, local) {
  const cells = new Map();
  if (talker < 0) return cells;
  const [from, to] = TALK[talker];
  const me = birds[talker];
  const you = birds[1 - talker];
  const start = [me.side ? me.col + 4 : me.col + 26, me.row + 7];
  const end = [you.side ? you.col + 6 : you.col + 24, you.row + 4];
  const top = [COLS / 2, 6];
  for (let k = 0; k < 9; k += 1) {
    const born = from + k * 0.11;
    const life = (local - born) / 1.25;
    if (life <= 0 || life >= 1) continue;
    const s = smooth(life);
    const bez = (i) => (1 - s) ** 2 * start[i] + 2 * (1 - s) * s * top[i] + s ** 2 * end[i];
    const c = Math.round(bez(0) + (noise(k, 3) - 0.5) * 4);
    const r = Math.round(bez(1) + (noise(k, 9) - 0.5) * 3);
    const value = 0.55 + 0.4 * Math.sin(Math.PI * life);
    cells.set(c * 1000 + r, { value, script: me.script, color: hex(...mix([210, 210, 208], [255, 255, 255], Math.sin(Math.PI * life))) });
  }
  return cells;
}

window.film = {
  FPS,
  LOOP,
  BG,
  count: FPS * LOOP,
  frame,
  ready: measure().then((measured) => { table = measured; }),
};
