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
const EYE = { 2: ['kF', 'kk', 'kk'], 3: ['kkF', 'kkk', 'kkk'] };
const SHUT = { 2: ['..', '..', 'kk'], 3: ['...', '...', 'kkk'] };

const WIDTH = 30;
const HEIGHT = 32;
const GROUND = 25;
const still = matchMedia('(prefers-reduced-motion: reduce)');

const parts = (color) => [1, 3, 5].map((i) => parseInt(color.slice(i, i + 2), 16));
const mix = (a, b, share) => `rgb(${parts(a).map((v, i) => Math.round(v + (parts(b)[i] - v) * share)).join(' ')})`;

function paint({ head, wing, chest, beak, face, extra }) {
  return {
    H: head, h: mix(head, INK, 0.35), i: mix(head, '#fffaf0', 0.3), W: wing, w: mix(wing, '#fffaf0', 0.4), v: mix(wing, INK, 0.35),
    C: chest, c: mix(chest, '#be5a14', 0.35), l: mix(chest, '#fffaf0', 0.35), B: beak, b: mix(beak, INK, 0.3), F: face, T: extra, k: INK, m: '#8f2f14', j: WOOD.l,
  };
}
const WOOD = { l: '#8a5230', x: '#7a4a2b', D: '#56311c', L: '#9a6238', n: '#4fae5a', N: '#2f7f44' };

const COLOR = /^#[0-9a-f]{6}$/i;
/** The picture and the colours of a choice. `custom` is the bird that the user makes. */
export function looks({ id, custom = {} }) {
  if (id !== 'custom') return BIRDS[id] ?? BIRDS.neeli;
  const base = BIRDS[custom.bird] ?? BIRDS.neeli;
  const own = Object.fromEntries(['head', 'wing', 'chest', 'beak'].filter((k) => COLOR.test(custom[k])).map((k) => [k, custom[k]]));
  return { ...base, name: custom.name?.trim() || 'Mera Dost', about: 'Made by you', colors: { ...base.colors, ...own } };
}

/** Gives a page the colour of the bird, and dark or light words on it. */
export function tint(element, { colors: { head } }) {
  const [r, g, b] = parts(head);
  element.style.setProperty('--accent', head);
  element.style.setProperty('--on-accent', r * 0.3 + g * 0.59 + b * 0.11 > 140 ? INK : '#fffaf0');
}

/** The beak at its widest: one more line of the mouth. */
function widest(open) {
  const at = open.findLastIndex((line) => line.includes('m'));
  return open.toSpliced(at, 0, open[at]);
}

/** `branch: false` lets the bird stand on something else. `voice()` is the loudness of what Dost says now. */
export function bird(canvas, { branch = true, id = 'neeli', custom, voice } = {}) {
  const own = { state: 'idle', open: false, level: 0, tick: 0, loudest: 0.05, mouth: 0 };
  let look = looks({ id, custom });
  let colors = paint(look.colors);
  canvas.width = WIDTH;
  canvas.height = branch ? HEIGHT : GROUND + 1;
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

    pen.clearRect(0, 0, canvas.width, canvas.height);
    if (back) rows(back.rows, 0, back.y);
    if (branch) rows(BRANCH, 0, GROUND - 3, WOOD);
    rows(body.rows, 0, body.y);
    rows(FEET, 1, GROUND, WOOD);
    if (dy < 0) rows([head.rows.at(-1)], dx, head.y + head.rows.length - 1); // The neck gets longer.
    const high = open ? 1 + Math.round(level * 2) : state === 'asking' || own.mouth === 2 ? 1 : 0;
    if (crest === 'crown') {
      const lines = CROWN[Math.max(0, high - 1)];
      rows(lines, 17 + dx, head.y + dy - lines.length + 1);
    } else if (crest && high) {
      const lines = CREST[high - 1];
      rows(lines, crest[0] + dx, crest[1] + dy - lines.length + 1);
    }
    rows(head.rows, dx, head.y + dy);
    const glance = state === 'thinking' ? dx : 0;
    for (const [x, y] of eyes) rows((shut ? SHUT : EYE)[eye], x + dx + glance, y + dy);
    if (own.mouth === 2) rows(widest(beak.open), beak.x + dx, beak.y + dy);
    else rows(beak[own.mouth ? 'open' : 'shut'], beak.x + dx, beak.y + dy);
  }

  draw();
  setInterval(() => {
    own.tick += 0.5;
    // The beak needs every step, and the rest only every second one.
    if (!still.matches && (own.state === 'speaking' || Number.isInteger(own.tick))) draw();
  }, 60);
  const set = (key) => (value) => { own[key] = value; draw(); };
  return {
    state: set('state'),
    open: set('open'),
    level: set('level'),
    /** Another bird, or other colours. */
    wear(choice) {
      look = looks(choice);
      colors = paint(look.colors);
      draw();
      return look;
    },
  };
}
