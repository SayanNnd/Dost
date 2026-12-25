// The figures of the page: 3D shapes drawn cell by cell in letters. The engine in ./engine draws them, and its
// shapes.js has the shapes. This file gives the engine the signs and the colours of Dost.
import { mount, GLYPH_SETS, PALETTES } from './engine/glyph3d.js';
import { BIRDS } from '../_shared/birds.js';
import { pixels } from '../_shared/pixels.js';

const NIGHT = '#0d0f24';
const SAFFRON = '#ff7a1a';
/** One letter from each of ten scripts. */
export const MIX = 'अ த ব ક ਪ ಕ മ ଓ తె a';
const LOOK = { ground: NIGHT, grid: 'square', signs: 'dots', palette: 'dost-ink', cell: 11, glow: 0.45, bright: 1.5, variation: 0.35 };
// ?flat shows the page as a browser without WebGL2 sees it.
const FLAT = new URLSearchParams(location.search).has('flat');

const hex = (color) => [1, 3, 5].map((i) => parseInt(color.slice(i, i + 2), 16));
const mix = (a, b, share) => `#${hex(a).map((v, i) => Math.round(v + (hex(b)[i] - v) * share).toString(16).padStart(2, '0')).join('')}`;
const light = (color) => { const [r, g, b] = hex(color); return 0.3 * r + 0.59 * g + 0.11 * b; };

// A palette runs from shade to light, and the engine picks a colour by the light on a cell. So a bird gives its two
// body colours to the shade and its chest to the light. Saffron is above all of them: only a part that a shape
// marks as hot (an albedo of 20) gets there.
const ramp = (deep, bright, pale) => ({
  bg: NIGHT,
  stops: [mix(deep, NIGHT, 0.85), mix(deep, NIGHT, 0.2), deep, bright, pale, pale, pale, SAFFRON, SAFFRON],
});
// The colours of the app are made for paper. On the night ground they need more light.
const lift = (color) => mix(color, '#ffffff', 0.2);
for (const [id, { colors }] of Object.entries(BIRDS)) {
  const [deep, bright] = [colors.head, colors.wing].sort((a, b) => light(a) - light(b));
  PALETTES[`dost-${id}`] = ramp(lift(deep), lift(bright), colors.chest);
}
PALETTES['dost-ink'] = ramp('#474c80', '#b3adc9', '#f7f0e2');

// The page's own type draws the letters: a canvas takes each one from the first family of --type that has it.
const type = () => getComputedStyle(document.documentElement).getPropertyValue('--type');
const letters = (text) => [...new Intl.Segmenter().segment(text)].map((part) => part.segment).filter((part) => part.trim());

/** A sign for the engine: one letter in the unit box, fitted by its ink, so every script fills a cell the same way. */
function sign(letter) {
  return (pen) => {
    pen.save();
    pen.scale(0.01, 0.01);
    pen.font = `600 64px ${type()}`;
    const m = pen.measureText(letter);
    const width = m.actualBoundingBoxLeft + m.actualBoundingBoxRight;
    const height = m.actualBoundingBoxAscent + m.actualBoundingBoxDescent;
    const fit = 78 / Math.max(width, height);
    pen.translate(50, 50);
    pen.scale(fit, fit);
    // A thin edge on top of the fill: a letter is about ten pixels on the screen and needs the weight.
    pen.lineWidth = 4 / fit;
    pen.lineJoin = 'round';
    for (const draw of ['fillText', 'strokeText']) pen[draw](letter, m.actualBoundingBoxLeft - width / 2, m.actualBoundingBoxAscent - height / 2);
    pen.restore();
  };
}

function ink(draw) {
  const pen = document.createElement('canvas').getContext('2d');
  pen.canvas.width = pen.canvas.height = 32;
  pen.scale(32, 32);
  pen.fillStyle = '#fff';
  draw(pen);
  return pen.getImageData(0, 0, 32, 32).data.reduce((sum, value, i) => (i % 4 === 3 ? sum + value : sum), 0);
}

/** Puts the letters of `text` into the engine as the sign set `name`, faint to dense as the engine expects. */
function signs(name, text) {
  const glyphs = letters(text).slice(0, 12).map(sign);
  GLYPH_SETS[name] = { glyphs: glyphs.map((draw) => [ink(draw), draw]).sort((a, b) => a[0] - b[0]).map(([, draw]) => draw) };
  return name;
}

/** No WebGL2: the pixel bird of the app, each pixel a letter. */
function flat(canvas, id, text) {
  // shortcut: every call leaves one hidden painter of bird.js running, change this if the birds change often.
  const { width, height, pixels: list } = pixels(id);
  const cell = Math.max(4, Math.floor(Math.min(canvas.clientWidth / width, canvas.clientHeight / height)));
  const scale = Math.min(devicePixelRatio, 2);
  canvas.width = canvas.clientWidth * scale;
  canvas.height = canvas.clientHeight * scale;
  const pen = canvas.getContext('2d');
  pen.scale(scale, scale);
  pen.translate((canvas.clientWidth - width * cell) / 2, (canvas.clientHeight - height * cell) / 2);
  pen.font = `600 ${cell}px ${type()}`;
  pen.textAlign = 'center';
  pen.textBaseline = 'middle';
  const set = letters(text);
  for (const { x, y, color } of list) {
    pen.fillStyle = color === '#1b1f3b' ? '#474c80' : color; // The ink edge of the app does not show on the night ground.
    pen.fillText(set[(x + y * 7) % set.length], (x + 0.5) * cell, (y + 0.5) * cell);
  }
}

/**
 * Mounts a figure. It starts in dots and changes to letters when their font is there, so the shape never waits
 * for a font. `wear` gives it other letters and `tint` the colours of a bird.
 */
export function figure(canvas, options) {
  const state = { id: 'neeli', name: '', text: MIX };
  const isBird = options.shape === 'bird';
  let fig = null;
  if (!FLAT) try { fig = mount(canvas, { ...LOOK, ...options }); } catch { /* No WebGL2. */ }
  if (!fig && !isBird) canvas.hidden = true;
  const redraw = () => { if (!fig && isBird) flat(canvas, state.id, state.text); };

  async function wear(name, text) {
    state.name = name;
    await document.fonts.load(`600 64px ${type()}`, text).catch(() => {});
    if (state.name !== name) return; // The visitor chose again while the font came.
    state.text = text;
    fig?.set({ signs: signs(name, text) });
    redraw();
  }
  function tint(id) {
    state.id = id;
    fig?.set({ palette: `dost-${id}` });
    redraw();
  }
  if (isBird) tint(state.id);
  wear('mix', MIX);
  return { wear, tint, set: (patch) => fig?.set(patch), replay: () => (fig ? fig.replay() : redraw()) };
}

/** Mounts a figure when its box comes near the screen. */
export function later(canvas, options) {
  new IntersectionObserver(([entry], watch) => {
    if (!entry.isIntersecting) return;
    watch.disconnect();
    figure(canvas, options);
  }, { rootMargin: '240px' }).observe(canvas);
}
