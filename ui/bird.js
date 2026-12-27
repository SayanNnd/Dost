// Draws a bird in a canvas and keeps it alive. It shows what Dost does: the beak moves when Dost speaks,
// and the crest stands up when the microphone is open.
import { BIRDS } from './birds.js';

const INK = '#1b1f3b';
const BRANCH = [
  '......................nn......',
  '.nn...................Nnn.....',
  '.nnN.................xNN......',
  '..NxLLLLLLLLLLLLLLLLLLx.......',
  'LLLxxxxxxLxxxxxxxxxxxxxLLL....',
  'xxxxxDxxxxxxxxxDxxxxxxxxxxLL..',
  'DDDDDDDDDxxxDDDDDDDxxDDDDDDD..',
  '.........DDN........nD........',
  '..........nn........nn........',
  '..........nN..................',
];
const FEET = ['..........lll.lll'];
// Low, middle and high.
const CREST = [
  ['.kk.kk..', 'kHHkHHkk'],
  ['kk.kk...', 'kHkHHkk.', '.kHHHHHk'],
  ['kkk.....', 'kHHkkk..', '.kHHHHkk', '..kHHHHk'],
];
// The peacock always wears its crown. It grows too.
const CROWN = [
  ['T.T.T', '.k.k.', '.kkk.'],
  ['T.T.T', 'k.k.k', '.kkk.', '..k..'],
  ['T.T.T', 'k.k.k', 'k.k.k', '.kkk.', '..k..'],
];
// The bulbul always has its pointed tuft. It leans back when nothing happens, and stands up when Dost listens.
const TUFT = [
  ['.kk.....', 'kHHk....', '.kHHkk..', '.kHHHHk.', '..kHHHHk'],
  ['..kk....', '.kHHk...', '.kHHHk..', '..kHHHk.', '..kHHHHk'],
  ['...kk...', '..kHHk..', '..kHHk..', '..kHHHk.', '..kHHHk.', '..kHHHHk'],
];
const EYE = { 2: ['kF', 'kk', 'kk'], 3: ['kkF', 'kkk', 'kkk'] };
const SHUT = { 2: ['..', '..', 'kk'], 3: ['...', '...', 'kkk'] };

const HEART = ['.q.q.', 'qqqqq', '.qqq.', '..q..'];
const LOVE = { q: '#ff5a7a' };
// How each bird moves after a pat: the steps of the head, sideways and down, and whether the feathers on its head stand up.
const JOY = {
  hop: { steps: [[0, 1], [0, -1], [0, -1], [0, 1], [0, -1], [0, 0]], crest: true },
  dance: { steps: [[-1, 0], [0, -1], [1, 0], [0, -1], [-1, 0], [0, -1], [1, 0]], crest: true },
  nod: { steps: [[0, 1], [0, 1], [0, 1], [0, 0], [0, 0], [0, 0]], crest: false },
  sing: { steps: [[0, -1], [1, -1], [0, 0], [-1, -1], [0, -1], [0, 0]], crest: true },
  show: { steps: [[0, -1], [0, -1], [0, -1], [1, -1], [1, -1]], crest: true },
  fluff: { steps: [[1, 0], [-1, 0], [1, 0], [-1, 0], [0, 1], [0, 1]], crest: true },
};
// In ticks. A tick is 120 ms.
const LASTS = { pat: 10, pet: 20 };

const WIDTH = 30;
const HEIGHT = 32;
const GROUND = 25;
const still = matchMedia('(prefers-reduced-motion: reduce)');

const parts = (color) => [1, 3, 5].map((i) => parseInt(color.slice(i, i + 2), 16));
const mix = (a, b, share) => `rgb(${parts(a).map((v, i) => Math.round(v + (parts(b)[i] - v) * share)).join(' ')})`;

export function paint({ head, wing, chest, beak, face, extra }) {
  return {
    H: head, h: mix(head, INK, 0.35), i: mix(head, '#fffaf0', 0.3), W: wing, w: mix(wing, '#fffaf0', 0.4), v: mix(wing, INK, 0.35),
    C: chest, c: mix(chest, '#be5a14', 0.35), l: mix(chest, '#fffaf0', 0.35), B: beak, b: mix(beak, INK, 0.3), F: face, T: extra, k: INK, m: '#8f2f14', j: WOOD.l,
    y: mix(beak, '#fffaf0', 0.45), p: mix(beak, INK, 0.6),
  };
}
const WOOD = { l: '#8a5230', x: '#7a4a2b', D: '#56311c', L: '#9a6238', n: '#4fae5a', N: '#2f7f44' };

const COLOR = /^#[0-9a-f]{6}$/i;
/** The picture and the colours of a choice. `custom` is the bird that the user makes. */
export function looks({ id, custom = {} }) {
  if (id !== 'custom') return BIRDS[id] ?? BIRDS.bulbul;
  const base = BIRDS[custom.bird] ?? BIRDS.bulbul;
  const own = Object.fromEntries(['head', 'wing', 'chest', 'beak'].filter((k) => COLOR.test(custom[k])).map((k) => [k, custom[k]]));
  return { ...base, pages: null, name: custom.name?.trim() || 'Mera Dost', about: 'Made by you', colors: { ...base.colors, ...own } };
}

/** Gives a page the colour of the bird, and dark or light words on it. */
export function tint(element, { pages, colors: { head, wing, chest } }) {
  const [accent, second] = pages ?? [head, wing];
  for (const [name, color] of Object.entries({ accent, second, chest })) {
    const [r, g, b] = parts(color).map((v) => (v / 255) ** 2.2);
    element.style.setProperty(`--${name}`, color);
    // At this much light, dark and light words are equally easy to read.
    element.style.setProperty(`--on-${name}`, r * 0.2126 + g * 0.7152 + b * 0.0722 > 0.2 ? '#141414' : '#ffffff');
  }
}

/** How far the middle of the picture is from the middle of the canvas, in percent of the canvas. A page uses it to put the bird in the middle of a shape. */
function middle({ back, body, head, beak }, height) {
  const [xs, ys] = [[], []];
  for (const { x = 0, y, rows } of [back ?? {}, body, head, { ...beak, rows: beak.shut }, { x: 1, y: GROUND, rows: FEET }]) {
    rows?.forEach((line, j) => [...line].forEach((letter, i) => { if (letter !== '.') { xs.push(x + i); ys.push(y + j); } }));
  }
  const off = (all, size) => 50 - (100 * (Math.min(...all) + Math.max(...all) + 1)) / 2 / size;
  return `${off(xs, WIDTH).toFixed(1)}% ${off(ys, height).toFixed(1)}%`;
}

/** The beak at its widest: one more line of the mouth. */
function widest(open) {
  const at = open.findLastIndex((line) => line.includes('m'));
  return open.toSpliced(at, 0, open[at]);
}

/** `branch: false` lets the bird stand on something else. `voice()` is the loudness of what Dost says now. */
export function bird(canvas, { branch = true, id = 'bulbul', custom, voice } = {}) {
  const own = { state: 'idle', open: false, level: 0, tick: 0, loudest: 0.05, mouth: 0, touch: null };
  let look = looks({ id, custom });
  let colors = paint(look.colors);
  canvas.width = WIDTH;
  canvas.height = branch ? HEIGHT : GROUND + 1;
  const settle = () => canvas.style.setProperty('--middle', middle(look, canvas.height));
  settle();
  const pen = canvas.getContext('2d');

  function rows(lines, x, y, box = colors) {
    lines.forEach((line, j) => [...line].forEach((letter, i) => {
      if (!box[letter]) return;
      pen.fillStyle = box[letter];
      pen.fillRect(x + i, y + j, 1, 1);
    }));
  }

  /** 0 is a shut beak, 1 open, 2 wide. It follows the sound, also when one voice is softer than another. */
  function mouth() {
    if (!voice) return [1, 2, 0, 1, 0, 0][Math.floor(own.tick) % 6];
    const loud = voice();
    own.loudest = Math.max(0.05, loud, own.loudest * 0.985);
    const share = loud / own.loudest;
    const next = share > 0.5 ? 2 : share > 0.14 ? 1 : 0;
    // A wide beak shuts in two steps.
    return Math.max(next, own.mouth - 1);
  }

  function draw() {
    const { state, open, level } = own;
    const tick = Math.floor(own.tick);
    const { back, body, head, eyes, eye, beak, crest } = look;
    const move = !still.matches;
    const talking = state === 'speaking';
    own.mouth = !talking ? 0 : move ? mouth() : 1;
    const shut = state === 'paused' || (move && tick % 34 === 0);
    let dx = 0;
    let dy = 0;
    if (move && talking) {
      // The head goes up with a loud word, and turns a little to the listener now and then.
      dy = own.mouth === 2 ? -1 : 0;
      dx = own.mouth && tick % 20 > 11 ? 1 : 0;
    }
    if (move && state === 'thinking') dx = [0, 0, 0, 1, 1, 1, 0, 0, 0, -1, -1, -1][tick % 12];
    if (state === 'asking') dy = move && tick % 16 < 8 ? -1 : 0;
    if (state === 'paused') dy = 1;
    if (move && state === 'idle' && !open) dy = tick % 24 < 12 ? 0 : 1;
    // A bird without a crest lifts its head to the voice of the user.
    if (open && !crest) dy = level > 0.35 ? -1 : 0;

    // A touch goes over the rest, and the beak still follows the voice.
    const age = own.touch ? own.tick - own.touch.from : 0;
    const joy = own.touch && (JOY[look.joy] ?? JOY.hop);
    if (joy && move) {
      const pet = own.touch.kind === 'pet';
      // A stroke makes the bird lean to and fro, slowly.
      [dx, dy] = pet ? [[0, 1, 1, 0, -1, -1][Math.floor(age / 2) % 6], 1] : joy.steps[Math.floor(age / 1.3) % joy.steps.length];
    }

    pen.clearRect(0, 0, canvas.width, canvas.height);
    if (back) rows(back.rows, 0, back.y);
    if (branch) rows(BRANCH, 0, GROUND - 3, WOOD);
    rows(body.rows, 0, body.y);
    rows(FEET, 1, GROUND, WOOD);
    if (dy < 0) rows([head.rows.at(-1)], dx, head.y + head.rows.length - 1); // The neck gets longer.
    const high = joy?.crest && !open ? 2 : open ? 1 + Math.round(level * 2) : state === 'asking' || own.mouth === 2 ? 1 : 0;
    if (crest === 'crown') {
      const lines = CROWN[Math.max(0, high - 1)];
      rows(lines, 17 + dx, head.y + dy - lines.length + 1);
    } else if (crest === 'tuft') {
      const lines = TUFT[Math.max(0, high - 1)];
      rows(lines, 9 + dx, head.y + dy - lines.length + 2);
    } else if (crest && high) {
      const lines = CREST[high - 1];
      rows(lines, crest[0] + dx, crest[1] + dy - lines.length + 1);
    }
    rows(head.rows, dx, head.y + dy);
    const glance = state === 'thinking' ? dx : 0;
    for (const [x, y] of eyes) rows((shut || joy ? SHUT : EYE)[eye], x + dx + glance, y + dy);
    if (own.mouth === 2) rows(widest(beak.open), beak.x + dx, beak.y + dy);
    else rows(beak[own.mouth ? 'open' : 'shut'], beak.x + dx, beak.y + dy);
    if (joy) {
      // Hearts go up on the free side.
      const count = own.touch.kind === 'pet' ? 2 : 1;
      for (let i = 0; i < count; i++) {
        const up = move ? Math.floor(age * 0.8 + i * 5) % 10 : 3 + i * 5;
        rows(HEART, i ? 1 : 25, 9 - up, LOVE);
      }
    }
  }

  draw();
  setInterval(() => {
    own.tick += 0.5;
    // The beak needs every step, and the rest only every second one.
    if (!still.matches && (own.touch || own.state === 'speaking' || Number.isInteger(own.tick))) draw();
  }, 60);
  const set = (key) => (value) => { own[key] = value; draw(); };
  return {
    state: set('state'),
    open: set('open'),
    level: set('level'),
    /** The user pats or pets the bird. A new touch does not wait for the end of the old one: only petting takes the place of a pat. */
    touch(kind) {
      if (own.touch && (own.touch.kind === kind || kind === 'pat')) return;
      const touch = own.touch = { kind, from: own.tick };
      canvas.dataset.touch = kind;
      draw();
      setTimeout(() => {
        if (own.touch !== touch) return;
        own.touch = null;
        delete canvas.dataset.touch;
        draw();
      }, LASTS[kind] * 120);
    },
    /** Another bird, or other colours. */
    wear(choice) {
      look = looks(choice);
      colors = paint(look.colors);
      settle();
      draw();
      return look;
    },
  };
}
