// glyph3d: a 3D shape drawn as a grid of glyphs.
//
// How it works (reverse engineered from modal.com's hero, rebuilt from scratch):
//   1. Shape pass   raymarch a signed distance function at grid resolution,
//                   one lit brightness value per cell (cheap: ~200x120 pixels).
//   2. Glyph pass   split the screen into hex or square cells. Each cell reads
//                   the brightness at its centre, snaps it to a tier, and the
//                   tier picks a colour (palette ramp) and a glyph (atlas).
//   3. Bloom        threshold, dual-kawase down and up, soft rolloff.
//   4. Intro        cells pop in from the centre, scaled from 10%, with a flash.
//
// No dependencies. WebGL2.
//
//   import { mount } from './glyph3d.js';
//   const fig = mount(canvas, { shape: 'Earth', signs: 'orbit', palette: 'bone' });
//   fig.set({ shape: 'Saturn' });   // morphs
//   fig.replay();                   // intro again
//   fig.destroy();

import { HELPERS, SHAPES, TEXT_SHAPE, resolveShape } from './shapes.js';
import { LAND_B64, LAND_W, LAND_H } from './land.js';
import { signsFromRecipe, shuffleRecipe, fillRecipe, parseRecipe, registerTokens } from './signs.js';

export { SHAPES, resolveShape, signsFromRecipe, shuffleRecipe, fillRecipe, parseRecipe };

// ---------------------------------------------------------------- presets

export const DEFAULTS = {
  shape: 'Earth',     // any word: a known shape, or the word itself in 3D
  formula: '',        // optional GLSL body of float SD(vec3 p); overrides shape
  signs: 'orbit',     // glyph set, see GLYPH_SETS
  letters: '.:-+*=#%@', // characters for the 'letters' set, faint to dense
  recipe: '',         // a shuffled sign set (signs: 'shuffle'), see signs.js
  grid: 'hex',        // see GRIDS: hex, square, brick, diamond, triangle, radial, scatter
  cell: 10,           // cell size in CSS pixels
  palette: 'bone',    // figure colours: see PALETTES, or 'custom' with colors
  colors: '',         // custom figure colours: 'shadow,light' hex, e.g. '#3b2f63,#ffd9a8'
  ground: '',         // background hex; '' uses the palette's own. Fix it and
                      // palettes only recolour the figure, never the background.
  glow: 0.6,          // bloom strength (dark grounds only)
  spin: 0.35,         // turns per ~18 s; 0 stops it
  bright: 1.6,        // brightness before tiering
  levels: 16,         // brightness tiers, 2..16
  variation: 0.3,     // share of cells that pick a random glyph
  zoom: 1,            // figure size
  hover: true,        // pointer tilts the figure
  intro: true,        // cells pop in on load
  seed: 1,
};

// Grid forms, in the order the shader numbers them.
export const GRIDS = ['hex', 'square', 'brick', 'diamond', 'triangle', 'radial', 'scatter'];

export const PALETTES = {
  bone:     { bg: '#0c0b0a', stops: ['#24211d', '#4a443b', '#7d7466', '#b3a893', '#ddd2bc', '#f6efe2'] },
  context:  { bg: '#f7f7f4', ink: true, stops: ['#c9cffd', '#9aa5f8', '#6e7cf1', '#4555e4', '#2a37c2'] },
  ember:    { bg: '#0f0907', stops: ['#3a160c', '#8a2f12', '#e2552a', '#ff9a4d', '#ffe1a8'] },
  // colour by sign instead of by brightness
  chroma:   { bg: '#0b0b0d', stops: ['#3a3a3a', '#7a7a7a', '#c4c4c4', '#ffffff'],
              byGlyph: ['#f4efe6', '#ff8a5c', '#6f9bff', '#ffd166', '#ff8a5c', '#6f9bff', '#ffd166', '#f4efe6'] },
  // warmer and louder: raspberry and cobalt in the body, red-orange against
  // cobalt where it vibrates, amber and cream on the brightest signs
  riso:     { bg: '#0c0a0a', stops: ['#3a3a3a', '#7a7a7a', '#c4c4c4', '#ffffff'],
              byGlyph: ['#ff3d6e', '#4a82ff', '#ff5a36', '#4a82ff', '#ff5a36', '#ffc21a', '#fff1dc', '#ffc21a'] },
  // greens in the body, chartreuse in the middle, sunflower and cream on top
  nature:   { bg: '#0b0c0a', stops: ['#3a3a3a', '#7a7a7a', '#c4c4c4', '#ffffff'],
              byGlyph: ['#2f8f4e', '#45b86f', '#2f8f4e', '#86cf46', '#45b86f', '#d6e64a', '#ffd23f', '#fff6cf'] },
  // violet and indigo in the body, orange sparks and lavender on top
  violet:   { bg: '#0c0a0e', stops: ['#3a3a3a', '#7a7a7a', '#c4c4c4', '#ffffff'],
              byGlyph: ['#4b1fb8', '#3d5bff', '#7a3cff', '#3d5bff', '#9b5cff', '#ff8a3d', '#e9ddff', '#ff8a3d'] },
  paper:    { bg: '#f4f1ea', ink: true, stops: ['#c2bdb1', '#8a8478', '#55503f', '#2b2720', '#100e0b'] },
};

// The palette in use. A palette is figure colours ordered faint to strong;
// `ground` is the background and stays put whatever palette is picked. A
// light ground means ink mode (shadows dense and dark, no bloom), so the
// same shadow and light colours read right on either ground.
const isHex = (c) => /^#[0-9a-f]{6}$/i.test(c || '');
const luma = (h) => { const [r, g, b] = hex(h); return (0.299 * r + 0.587 * g + 0.114 * b) / 255; };
const NEUTRAL = ['#3a3a3a', '#7a7a7a', '#c4c4c4', '#ffffff'];
export function paletteOf(cfg) {
  let base = PALETTES[cfg.palette] || PALETTES.bone;
  let ground = isHex(cfg.ground) ? cfg.ground : '';
  if (cfg.palette === 'custom') {
    const parts = String(cfg.colors || '').split(',').map((c) => c.trim()).filter(isHex);
    const bgOf = (g) => ground || g || PALETTES.bone.bg;
    // five or more colours: one per sign, like chroma and riso
    // (body, body, vivid, highlight, brightest), laid out across the tiers
    if (parts.length >= 5) {
      const [c0, c1, c2, c3, c4] = parts;
      const bg = bgOf();
      return { bg, ink: luma(bg) > 0.5, stops: NEUTRAL, byGlyph: [c0, c1, c2, c1, c2, c3, c4, c3] };
    }
    // three is an older link: 'ground,shadow,light'; two is 'shadow,light'
    const [g, shadow, light] = parts.length === 3 ? parts : [null, ...parts];
    if (shadow && light) {
      const bg = bgOf(g);
      const ink = luma(bg) > 0.5;
      return { bg, ink, stops: ink ? [light, shadow] : [shadow, light] };
    }
  }
  if (!ground) return base;
  const ink = luma(ground) > 0.5;
  // a palette made for the other kind of ground runs the other way
  const stops = ink === !!base.ink ? base.stops : [...base.stops].reverse();
  return { ...base, bg: ground, ink, stops };
}

// The five colours behind any sign palette (custom or preset), in the
// order `colors` takes them.
export function signColors(p) {
  const g = p.byGlyph;
  return g ? [g[0], g[1], g[2], g[5], g[6]] : null;
}

// A random sign palette with contrast and taste, built like riso and chroma:
// a warm base (red, orange or yellow), contrasting partners from a harmony
// that spreads the hues apart, never neighbours, and lightness that climbs
// from the body to the brightest signs. Colours are made in OKLCH so every
// role has an even, intended brightness instead of neon full saturation.
function oklchHex(L, C, h) {
  const a = C * Math.cos((h * Math.PI) / 180), b = C * Math.sin((h * Math.PI) / 180);
  const l = (L + 0.3963377774 * a + 0.2158037573 * b) ** 3;
  const m = (L - 0.1055613458 * a - 0.0638541728 * b) ** 3;
  const s = (L - 0.0894841775 * a - 1.291485548 * b) ** 3;
  const lin = [4.0767416621 * l - 3.3077115913 * m + 0.2309699292 * s,
    -1.2684380046 * l + 2.6097574011 * m - 0.3413193965 * s,
    -0.0041960863 * l - 0.7034186147 * m + 1.707614701 * s];
  return '#' + lin.map((x) => {
    const v = x <= 0.0031308 ? 12.92 * x : 1.055 * Math.max(x, 0) ** (1 / 2.4) - 0.055;
    return Math.round(Math.min(1, Math.max(0, v)) * 255).toString(16).padStart(2, '0');
  }).join('');
}
// partner offsets from the warm base: complement + neighbour, split, triad, square
const HARMONIES = [[180, 35], [150, 210], [120, 240], [90, 180]];
// Yellow only reads as yellow when it is light; darker, it turns to olive
// and mud, so a dark yellow is nudged toward orange.
const tone = (L, C, h) => {
  const hue = ((h % 360) + 360) % 360;
  return oklchHex(L, C, L < 0.75 && hue > 70 && hue < 125 ? hue - 40 : hue);
};
export function randomColors(ground = PALETTES.bone.bg) {
  const r = (a, b) => a + Math.random() * (b - a);
  const pick = (list) => list[Math.floor(Math.random() * list.length)];
  const warm = r(-25, 100);                     // OKLCH hue: pink -20, red 25, orange 55, yellow 95
  const [o1, o2] = pick(HARMONIES);
  const p1 = warm + o1 + r(-10, 10), p2 = warm + o2 + r(-10, 10);
  const glow = pick([warm + r(10, 30), p1, p2]);  // the highlight can be any of the three
  if (luma(ground) > 0.5) {
    // paper: the densest signs are the shadows, so they take the coolest hue
    // in the set (or indigo) as a deep ink; lighter signs carry the colour
    const norm = (h) => ((h % 360) + 360) % 360;
    const cool = [p1, p2].map(norm).find((h) => h >= 180 && h <= 330) ?? 265;
    return [tone(0.68, 0.14, p2), tone(0.62, 0.16, p1), tone(0.6, 0.18, warm),
            tone(0.46, 0.15, cool), tone(0.32, 0.12, cool)].join(',');
  }
  // dark ground: two body colours, a vivid warm, a bright highlight, a pale top
  return [tone(0.64, 0.15, p2), tone(0.62, 0.17, p1), tone(0.7, 0.19, warm),
          tone(0.8, 0.14, glow), tone(0.94, 0.05, glow)].join(',');
}
// The three editable colours of whatever is showing.
export function colorsOf(cfg) {
  const p = paletteOf(cfg);
  // a sign palette: its body colour and its brightest sign
  if (p.byGlyph) return { ground: p.bg, shadow: p.byGlyph[0], light: p.byGlyph[6] || p.byGlyph[p.byGlyph.length - 1], signs: signColors(p) };
  const [faint, strong] = [p.stops[0], p.stops[p.stops.length - 1]];
  return { ground: p.bg, shadow: p.ink ? strong : faint, light: p.ink ? faint : strong };
}

// Each glyph is drawn white into a unit box (0..1, y down). Order: faint to dense.
const TAU = Math.PI * 2;
function arc(c, arcs, w = 0.1) {
  c.lineWidth = w; c.lineCap = 'round';
  for (const [x, y, r, a0, a1] of arcs) { c.beginPath(); c.arc(x, y, r, a0 * TAU, a1 * TAU); c.stroke(); }
}
const circle = (r) => (c) => { c.beginPath(); c.arc(0.5, 0.5, r, 0, TAU); c.fill(); };
const ring = (r, w) => (c) => { c.lineWidth = w; c.beginPath(); c.arc(0.5, 0.5, r, 0, TAU); c.stroke(); };
const square = (s) => (c) => c.fillRect(0.5 - s / 2, 0.5 - s / 2, s, s);
const char = (ch) => (c) => {
  c.save(); c.scale(1 / 100, 1 / 100);
  c.font = '700 82px ui-monospace, "SF Mono", Menlo, Consolas, monospace';
  c.textAlign = 'center'; c.textBaseline = 'middle';
  c.fillText(ch, 50, 54);
  c.restore();
};

export const GLYPH_SETS = {
  // Orbit: curves on a square, faint to dense. Every cell turns its sign a
  // random quarter turn, so the corner arcs link up into winding paths
  // (Truchet tiles) and faces read as a living texture, not a halftone.
  orbit: { glyphs: [
    circle(0.08),                                                  // seed
    (c) => arc(c, [[0, 0, 0.5, 0, 0.25]]),                         // corner arc
    (c) => arc(c, [[0, 0, 0.5, 0, 0.25], [1, 1, 0.5, 0.5, 0.75]]), // Truchet tile
    (c) => arc(c, [[0.5, 0.5, 0.3, 0.125, 0.875]]),                // open ring
    (c) => { arc(c, [[0.5, 0.5, 0.31, 0, 1]]); circle(0.1)(c); }, // target
    (c) => { // disc with a quarter cut out
      c.beginPath(); c.moveTo(0.5, 0.5); c.arc(0.5, 0.5, 0.4, 0, 0.75 * TAU); c.closePath(); c.fill();
    },
    circle(0.4),                                                   // full disc
  ],
  turn: true,
  // like Modal, the sign is not just a function of brightness: it drifts
  // across the tiers, so every face carries a mix and colour carries light
  cycle: [0, 1, 0, 2, 1, 2, 3, 2, 4, 3, 4, 5, 4, 5, 6, 6] },
  dots:    { glyphs: [0.1, 0.16, 0.22, 0.28, 0.34, 0.4, 0.46].map(circle) },
  rings:   { glyphs: [circle(0.1), ring(0.2, 0.06), ring(0.27, 0.09), ring(0.32, 0.14), circle(0.38), square(0.7)] },
  squares: { glyphs: [0.16, 0.28, 0.4, 0.52, 0.64, 0.78, 0.92].map(square) },
  binary:  { glyphs: ['0', '1'].map(char), random: true },
  letters: null, // built from config.letters
};

// Named signs inside a shuffled set: a letter for the set, then the index.
// 'o3' = orbit's fourth sign, 'd2' = a dot, 'b1' = binary 1, 'L65' = letter A.
const TOKEN_SETS = { o: 'orbit', d: 'dots', r: 'rings', s: 'squares', b: 'binary' };
registerTokens((t) => {
  const m = /^([A-Za-z]{1,2})(\d+)$/.exec(t);
  if (!m) return null;
  if (m[1] === 'L') return char(String.fromCodePoint(Number(m[2])));
  const set = GLYPH_SETS[TOKEN_SETS[m[1]]];
  return set ? set.glyphs[Number(m[2])] || null : null;
});
// A preset as sign names, six spread evenly across it (or all, if fewer).
export function presetTokens(name) {
  const key = Object.keys(TOKEN_SETS).find((k) => TOKEN_SETS[k] === name);
  const n = GLYPH_SETS[name].glyphs.length;
  const idx = n > 6 ? Array.from({ length: 6 }, (_, i) => Math.round((i * (n - 1)) / 5)) : Array.from({ length: n }, (_, i) => i);
  return { tokens: idx.map((i) => key + i), turn: !!GLYPH_SETS[name].turn };
}
// Typed letters as sign names, up to six, spaces ignored.
export function letterTokens(text) {
  return [...String(text).replace(/\s/g, '')].slice(0, 6).map((ch) => 'L' + ch.codePointAt(0));
}

// ---------------------------------------------------------------- GL helpers

const VERT = `#version 300 es
in vec2 aPos;
out vec2 vUv;
void main() { vUv = aPos * 0.5 + 0.5; gl_Position = vec4(aPos, 0.0, 1.0); }`;

function compile(gl, type, src) {
  const s = gl.createShader(type);
  gl.shaderSource(s, src);
  gl.compileShader(s);
  if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) {
    const log = gl.getShaderInfoLog(s) || 'compile failed';
    gl.deleteShader(s);
    throw new Error(log);
  }
  return s;
}
function program(gl, frag) {
  const p = gl.createProgram();
  const v = compile(gl, gl.VERTEX_SHADER, VERT);
  const f = compile(gl, gl.FRAGMENT_SHADER, frag);
  gl.attachShader(p, v); gl.attachShader(p, f);
  gl.bindAttribLocation(p, 0, 'aPos');
  gl.linkProgram(p);
  gl.deleteShader(v); gl.deleteShader(f);
  if (!gl.getProgramParameter(p, gl.LINK_STATUS)) throw new Error(gl.getProgramInfoLog(p) || 'link failed');
  const cache = new Map();
  p.u = (name) => {
    if (!cache.has(name)) cache.set(name, gl.getUniformLocation(p, name));
    return cache.get(name);
  };
  return p;
}
function target(gl, w, h) {
  const tex = gl.createTexture();
  gl.bindTexture(gl.TEXTURE_2D, tex);
  gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, w, h, 0, gl.RGBA, gl.UNSIGNED_BYTE, null);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
  gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
  const fb = gl.createFramebuffer();
  gl.bindFramebuffer(gl.FRAMEBUFFER, fb);
  gl.framebufferTexture2D(gl.FRAMEBUFFER, gl.COLOR_ATTACHMENT0, gl.TEXTURE_2D, tex, 0);
  return { tex, fb, w, h };
}
function freeTarget(gl, t) { if (t) { gl.deleteTexture(t.tex); gl.deleteFramebuffer(t.fb); } }

const hex = (h) => {
  const n = parseInt(h.replace('#', '').padEnd(6, '0').slice(0, 6), 16);
  return [(n >> 16) & 255, (n >> 8) & 255, n & 255];
};

// cubic-bezier easing, solved by bisection
function bezier(x1, y1, x2, y2) {
  const f = (t, a, b) => 3 * a * t * (1 - t) ** 2 + 3 * b * t * t * (1 - t) + t ** 3;
  return (x) => {
    if (x <= 0) return 0; if (x >= 1) return 1;
    let lo = 0, hi = 1, t = x;
    for (let i = 0; i < 24; i++) { t = (lo + hi) / 2; f(t, x1, x2) < x ? (lo = t) : (hi = t); }
    return f(t, y1, y2);
  };
}
const easeIntro = bezier(0.22, 1, 0.36, 1);
const easeMorph = bezier(0.64, 0, 0.03, 1);

// ---------------------------------------------------------------- text SDF

function edt1d(f, d, v, z, n) {
  let k = 0; v[0] = 0; z[0] = -1e20; z[1] = 1e20;
  for (let q = 1; q < n; q++) {
    let s = (f[q] + q * q - (f[v[k]] + v[k] * v[k])) / (2 * q - 2 * v[k]);
    while (s <= z[k]) { k--; s = (f[q] + q * q - (f[v[k]] + v[k] * v[k])) / (2 * q - 2 * v[k]); }
    k++; v[k] = q; z[k] = s; z[k + 1] = 1e20;
  }
  k = 0;
  for (let q = 0; q < n; q++) { while (z[k + 1] < q) k++; d[q] = (q - v[k]) ** 2 + f[v[k]]; }
}
function edt(grid, w, h) {
  const n = Math.max(w, h);
  const f = new Float64Array(n), d = new Float64Array(n), v = new Int32Array(n), z = new Float64Array(n + 1);
  for (let x = 0; x < w; x++) {
    for (let y = 0; y < h; y++) f[y] = grid[y * w + x];
    edt1d(f, d, v, z, h);
    for (let y = 0; y < h; y++) grid[y * w + x] = d[y];
  }
  for (let y = 0; y < h; y++) {
    for (let x = 0; x < w; x++) f[x] = grid[y * w + x];
    edt1d(f, d, v, z, w);
    for (let x = 0; x < w; x++) grid[y * w + x] = d[x];
  }
  return grid;
}
const SPREAD = 14; // px of distance stored each side of the edge
function textSDF(word) {
  const c = document.createElement('canvas').getContext('2d');
  const font = '800 96px "Helvetica Neue", Helvetica, Arial, sans-serif';
  c.font = font;
  const m = c.measureText(word);
  const pad = SPREAD + 4;
  const w = Math.max(32, Math.ceil(m.width) + pad * 2), h = 96 + pad * 2;
  c.canvas.width = w; c.canvas.height = h;
  c.font = font; c.textAlign = 'center'; c.textBaseline = 'middle'; c.fillStyle = '#fff';
  c.fillText(word, w / 2, h / 2 + 4);
  const a = c.getImageData(0, 0, w, h).data;
  const inside = new Float64Array(w * h), outside = new Float64Array(w * h);
  for (let i = 0; i < w * h; i++) {
    const on = a[i * 4 + 3] > 127;
    inside[i] = on ? 1e20 : 0;   // distance to nearest outside pixel
    outside[i] = on ? 0 : 1e20;  // distance to nearest inside pixel
  }
  edt(inside, w, h); edt(outside, w, h);
  const out = new Uint8Array(w * h);
  for (let i = 0; i < w * h; i++) {
    const sd = Math.sqrt(outside[i]) - Math.sqrt(inside[i]); // + outside
    out[i] = Math.max(0, Math.min(255, Math.round((0.5 + sd / (2 * SPREAD)) * 255)));
  }
  // world size: 3.3 wide at most, 1.5 tall at most
  const inkW = w - pad * 2, inkH = 96;
  let worldW = 3.3, scale = worldW / inkW;
  if (inkH * scale > 1.5) scale = 1.5 / inkH;
  return { data: out, w, h, size: [w * scale, h * scale], range: 2 * SPREAD * scale };
}

// ---------------------------------------------------------------- shaders

function slotCode(def, slot) {
  const sd = (def.sd || 'return 1.0;').replace(/textSdf\(/g, `textSdf_${slot}(`);
  const albedo = def.albedo || 'return 1.0;';
  return `
float textSdf_${slot}(vec3 p) {
  vec2 uv = vec2(p.x / uTextSize${slot}.x + 0.5, 0.5 - p.y / uTextSize${slot}.y);
  vec2 c = clamp(uv, 0.0, 1.0);
  float d2 = (texture(uText${slot}, c).r - 0.5) * uTextRange${slot} + length((uv - c) * uTextSize${slot});
  return extrude(d2, p.z, 0.26) - 0.03;
}
float sd_${slot}(vec3 p) {
${sd}
}
float albedo_${slot}(vec3 p) {
${albedo}
}
vec3 obj_${slot}(vec3 p) {
  p.xy = rot2(uTilt${slot}) * p.xy;
  p.xz = rot2(uSpin${slot}) * p.xz;
  return p;
}`;
}

function shapeFrag(A, B) {
  const morph = !!B;
  return `#version 300 es
precision highp float;
in vec2 vUv;
out vec4 outColor;
uniform float uAspect, uOrtho, uAz, uEl, uBlend, uTime, uBound;
uniform float uTiltA, uTiltB, uSpinA, uSpinB;
uniform sampler2D uLand, uTextA, uTextB;
uniform vec2 uTextSizeA, uTextSizeB;
uniform float uTextRangeA, uTextRangeB;
uniform vec3 uKey, uFill;
${HELPERS}
${slotCode(A, 'A')}
${slotCode(B || A, 'B')}
float map(vec3 p) {
  float a = sd_A(obj_A(p));
  ${morph ? 'return mix(a, sd_B(obj_B(p)), uBlend);' : 'return a;'}
}
float albedo(vec3 p) {
  float a = albedo_A(obj_A(p));
  ${morph ? 'return mix(a, albedo_B(obj_B(p)), uBlend);' : 'return a;'}
}
vec3 normalAt(vec3 p) {
  const vec2 e = vec2(1.0, -1.0) * 0.0008;
  return normalize(e.xyy * map(p + e.xyy) + e.yyx * map(p + e.yyx) + e.yxy * map(p + e.yxy) + e.xxx * map(p + e.xxx));
}
float occlusion(vec3 p, vec3 n) {
  float o = 0.0, w = 1.0;
  for (int i = 1; i <= 4; i++) {
    float d = float(i) * 0.09;
    o += (d - map(p + n * d)) * w;
    w *= 0.7;
  }
  return clamp(1.0 - o * 2.4, 0.0, 1.0);
}
void main() {
  vec2 uv = (vUv * 2.0 - 1.0) * vec2(uAspect, 1.0);
  float az = radians(uAz), el = radians(uEl);
  vec3 dir = vec3(sin(az) * cos(el), sin(el), cos(az) * cos(el));
  vec3 fwd = -dir;
  vec3 right = normalize(cross(fwd, vec3(0.0, 1.0, 0.0)));
  vec3 up = cross(right, fwd);
  vec3 ro = dir * 6.0 + (right * uv.x + up * uv.y) * uOrtho;
  vec3 rd = fwd;
  float b = dot(ro, rd);
  float h = b * b - (dot(ro, ro) - uBound * uBound);
  if (h < 0.0) { outColor = vec4(0.0); return; }
  float t = max(-b - sqrt(h), 0.0), tEnd = -b + sqrt(h);
  bool hit = false;
  for (int i = 0; i < 96; i++) {
    float d = map(ro + rd * t);
    if (d < 0.0015) { hit = true; break; }
    t += d * 0.9;
    if (t > tEnd) break;
  }
  if (!hit) { outColor = vec4(0.0); return; }
  vec3 p = ro + rd * t;
  vec3 n = normalAt(p);
  vec3 v = -rd;
  float key = max(dot(n, uKey), 0.0);
  float fill = max(dot(n, uFill), 0.0);
  float spec = pow(max(dot(n, normalize(uKey + v)), 0.0), 20.0);
  float rim = pow(1.0 - max(dot(n, v), 0.0), 2.5);
  float alb = albedo(p);
  float l = 0.6 * alb * (0.33 + key * 1.15 + fill * 0.55) * occlusion(p, n);
  l += spec * 0.75 * alb + rim * 0.5 * alb;
  l = l / (l + 1.0);
  outColor = vec4(l, 0.0, 0.0, 1.0);
}`;
}

const GLYPH_FRAG = `#version 300 es
precision highp float;
in vec2 vUv;
out vec4 outColor;
uniform sampler2D uShape, uAtlas, uRamp;
uniform vec2 uRes;
uniform float uCell, uLevels, uBright, uDither, uVar, uSeed, uGlyphScale, uCount, uRandom, uInk;
uniform int uGrid, uByGlyph;
uniform vec3 uGlyphColors[8];
uniform float uIntro, uFlash;
uniform int uCycleLen, uTurn;
uniform float uCycle[16];

float hash(vec2 p, float s) { return fract(sin(dot(p, vec2(12.9898, 78.233)) + s) * 43758.5453); }

// nearest centre on a pointy-top hex lattice: two offset rectangular grids
vec4 hexCell(vec2 p) {
  const vec2 s = vec2(1.0, 1.7320508);
  vec2 ia = floor(p / s), ib = floor((p - 0.5 * s) / s);
  vec2 a = p - (ia + 0.5) * s;
  vec2 b = p - (ib + 1.0) * s;
  return dot(a, a) < dot(b, b) ? vec4(a, ia * 2.0) : vec4(b, ib * 2.0 + 1.0);
}

// Every grid form: c = the cell's centre (in cell units, origin at the
// canvas centre), id = a stable id for the cell, k = how much the glyph box
// scales inside it (1 = a glyph as wide as a square cell).
float hash1(vec2 p) { return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453); }
void gridCell(vec2 p, out vec2 c, out vec2 id, out float k) {
  k = 1.0; id = floor(p); c = id + 0.5;
  if (uGrid == 0) {                       // hex
    vec4 h = hexCell(p); c = p - h.xy; id = h.zw;
  } else if (uGrid == 2) {                // brick: every other row shifted half a cell
    float row = floor(p.y);
    float off = mod(row, 2.0) * 0.5;
    float col = floor(p.x - off);
    c = vec2(col + 0.5 + off, row + 0.5); id = vec2(col, row);
  } else if (uGrid == 3) {                // diamond: squares turned 45 degrees
    vec2 q = vec2(p.x + p.y, p.y - p.x) * 0.70710678;
    vec2 g = floor(q);
    vec2 m = g + 0.5;
    c = vec2(m.x - m.y, m.x + m.y) * 0.70710678; id = g; k = 1.2;
  } else if (uGrid == 4) {                // triangle: up and down, side 1.5 so density matches
    vec2 t = p / 1.5;
    vec2 sk = vec2(t.x - t.y * 0.57735027, t.y * 1.15470054);
    vec2 g = floor(sk), f = fract(sk);
    bool up = f.x + f.y < 1.0;
    vec2 m = g + (up ? vec2(1.0 / 3.0) : vec2(2.0 / 3.0));
    c = vec2(m.x + m.y * 0.5, m.y * 0.8660254) * 1.5;
    id = vec2(g.x * 2.0 + (up ? 0.0 : 1.0), g.y); k = 1.05;
  } else if (uGrid == 5) {                // radial: rings around the centre
    float r = length(p);
    float ring = floor(r);
    float rc = ring + 0.5;
    float n = max(1.0, floor(6.2831853 * rc));
    float a = atan(p.y, p.x);
    float idx = floor((a / 6.2831853 + 0.5) * n);
    float ac = (idx + 0.5) / n * 6.2831853 - 3.14159265;
    c = rc * vec2(cos(ac), sin(ac)); id = vec2(ring, idx);
  } else if (uGrid == 6) {                // scatter: one jittered point per cell, nearest wins
    vec2 g = floor(p);
    float best = 1e9;
    for (int y = -1; y <= 1; y++) for (int x = -1; x <= 1; x++) {
      vec2 n = g + vec2(float(x), float(y));
      vec2 o = n + 0.2 + 0.6 * vec2(hash1(n), hash1(n + 17.3));
      float d = dot(p - o, p - o);
      if (d < best) { best = d; c = o; id = n; }
    }
  } else {                                // square
    id = floor(p); c = id + 0.5;
  }
}

void main() {
  vec2 p = (gl_FragCoord.xy - 0.5 * uRes) / uCell;
  vec2 c, id; float k;
  gridCell(p, c, id, k);
  vec2 local = (p - c) * k;
  // triangle grids: signs in the downward triangles point down too
  if (uGrid == 4 && mod(id.x, 2.0) > 0.5) local.y = -local.y;
  vec2 centre = c * uCell + 0.5 * uRes;
  vec4 s = texture(uShape, centre / uRes);
  if (s.a < 0.5) { outColor = vec4(0.0); return; }

  float lum = clamp(s.r * uBright, 0.0, 1.0);
  if (uInk > 0.5) lum = 1.0 - lum;
  float dither = (hash(id, uSeed * 11.7) - 0.5) * uDither / uLevels;
  float tier = clamp(floor((lum + dither) * uLevels), 0.0, uLevels - 1.0);
  float tn = (tier + 0.5) / uLevels;
  // Modal boosts the tier colour by the same brightness and renormalises,
  // so the palette's top stops stay saturated instead of clipping to white.
  vec3 col = texture(uRamp, vec2(tn, 0.5)).rgb * (uInk > 0.5 ? 1.0 : uBright);
  col /= max(max(col.r, max(col.g, col.b)), 1.0);

  float g = uRandom > 0.5 ? floor(hash(id, uSeed * 3.1) * uCount) : min(floor(tn * uCount), uCount - 1.0);
  if (uCycleLen > 0) g = uCycle[int(min(floor(tn * 16.0), 15.0))];
  if (hash(id, uSeed * 17.13 + 5.0) < uVar) g = floor(hash(id, uSeed * 31.4 + 9.0) * uCount);
  g = min(g, uCount - 1.0);
  // sign colours: on a dark ground the light still shades them; on paper they
  // print as they are, since darkening a colour on paper only muddies it
  if (uByGlyph == 1) col = uGlyphColors[int(g)] * (uInk > 0.5 ? 1.0 : max(col.r, max(col.g, col.b)));

  float reveal = 1.0;
  if (uIntro < 0.999) {
    float radial = clamp(length(centre - 0.5 * uRes) / (min(uRes.x, uRes.y) * 0.43), 0.0, 1.0);
    float start = (radial + hash(id, uSeed * 7.31 + 3.0) * 0.55) / 1.55 * 0.75;
    reveal = clamp((uIntro * 1.1 - start) / 0.35, 0.0, 1.0);
  }
  float ease = reveal * (2.0 - reveal);
  float size = uGlyphScale * mix(0.1, 1.0, ease);
  vec2 guv = local / size + 0.5;
  float mask = 0.0;
  if (guv.x >= 0.0 && guv.x <= 1.0 && guv.y >= 0.0 && guv.y <= 1.0) {
    if (uTurn == 1) { // a random quarter turn per cell
      vec2 q = guv - 0.5;
      float k = floor(hash(id, uSeed * 5.3 + 1.0) * 4.0);
      q = k < 1.0 ? q : k < 2.0 ? vec2(-q.y, q.x) : k < 3.0 ? -q : vec2(q.y, -q.x);
      guv = q + 0.5;
    }
    vec2 auv = vec2((g + guv.x) / uCount, 1.0 - guv.y);
    float d = 1.0 / (uCell * size);
    mask = textureGrad(uAtlas, auv, vec2(d / uCount, 0.0), vec2(0.0, d)).a;
  }
  float flash = 1.0 + uFlash * reveal * (1.0 - reveal) * 4.0;
  float a = mask * smoothstep(0.0, 0.7, reveal);
  outColor = vec4(min(col * flash, vec3(1.0)) * a, a);
}`;

const PREFILTER_FRAG = `#version 300 es
precision highp float;
in vec2 vUv; out vec4 outColor;
uniform sampler2D uSrc; uniform vec2 uTexel;
void main() {
  vec3 c = 0.25 * (texture(uSrc, vUv + uTexel).rgb + texture(uSrc, vUv - uTexel).rgb
    + texture(uSrc, vUv + vec2(uTexel.x, -uTexel.y)).rgb + texture(uSrc, vUv - vec2(uTexel.x, -uTexel.y)).rgb);
  float l = dot(c, vec3(0.2126, 0.7152, 0.0722));
  outColor = vec4(c * smoothstep(0.39, 1.13, l) * 1.2, 1.0);
}`;
const DOWN_FRAG = `#version 300 es
precision highp float;
in vec2 vUv; out vec4 outColor;
uniform sampler2D uSrc; uniform vec2 uHalf;
void main() {
  vec3 s = texture(uSrc, vUv).rgb * 4.0;
  s += texture(uSrc, vUv - uHalf).rgb + texture(uSrc, vUv + uHalf).rgb;
  s += texture(uSrc, vUv + vec2(uHalf.x, -uHalf.y)).rgb + texture(uSrc, vUv - vec2(uHalf.x, -uHalf.y)).rgb;
  outColor = vec4(s / 8.0, 1.0);
}`;
const UP_FRAG = `#version 300 es
precision highp float;
in vec2 vUv; out vec4 outColor;
uniform sampler2D uSrc; uniform vec2 uHalf;
void main() {
  vec3 s = texture(uSrc, vUv + vec2(-uHalf.x * 2.0, 0.0)).rgb;
  s += texture(uSrc, vUv + vec2(-uHalf.x, uHalf.y)).rgb * 2.0;
  s += texture(uSrc, vUv + vec2(0.0, uHalf.y * 2.0)).rgb;
  s += texture(uSrc, vUv + vec2(uHalf.x, uHalf.y)).rgb * 2.0;
  s += texture(uSrc, vUv + vec2(uHalf.x * 2.0, 0.0)).rgb;
  s += texture(uSrc, vUv + vec2(uHalf.x, -uHalf.y)).rgb * 2.0;
  s += texture(uSrc, vUv + vec2(0.0, -uHalf.y * 2.0)).rgb;
  s += texture(uSrc, vUv + vec2(-uHalf.x, -uHalf.y)).rgb * 2.0;
  outColor = vec4(s / 12.0, 1.0);
}`;
const COMPOSITE_FRAG = `#version 300 es
precision highp float;
in vec2 vUv; out vec4 outColor;
uniform sampler2D uScene, uBloom; uniform float uGlow;
void main() {
  vec4 sc = texture(uScene, vUv);
  vec3 bl = uGlow > 0.0 ? texture(uBloom, vUv).rgb * uGlow : vec3(0.0);
  vec3 c = sc.rgb + bl;
  float peak = max(c.r, max(c.g, c.b));
  const float knee = 0.22;
  float rolled = peak <= knee ? peak : knee + (1.0 - knee) * (1.0 - exp((knee - peak) / (1.0 - knee)));
  c *= rolled / max(peak, 0.0001);
  float glow = max(bl.r, max(bl.g, bl.b));
  float a = clamp(sc.a + glow, 0.0, 1.0);
  outColor = vec4(min(c, vec3(a)), a);
}`;

// ---------------------------------------------------------------- atlas

const SLOT = 96;
function glyphList(cfg) {
  if (cfg.signs === 'shuffle') return signsFromRecipe(cfg.recipe);
  if (cfg.signs === 'letters') {
    const chars = [...(cfg.letters || '').replace(/\s/g, '')].slice(0, 12);
    return { glyphs: (chars.length ? chars : ['*']).map(char), random: false };
  }
  return GLYPH_SETS[cfg.signs] || GLYPH_SETS.orbit;
}
export function drawGlyphs(canvas, set, size = 24, color = '#000') {
  const c = canvas.getContext('2d');
  const n = set.glyphs.length;
  canvas.width = n * size; canvas.height = size;
  c.clearRect(0, 0, canvas.width, canvas.height);
  c.fillStyle = color; c.strokeStyle = color;
  set.glyphs.forEach((draw, i) => {
    c.save(); c.translate(i * size, 0); c.scale(size, size);
    c.fillStyle = color; c.strokeStyle = color;
    draw(c);
    c.restore();
  });
  return canvas;
}
export { glyphList };

// ---------------------------------------------------------------- mount

export function mount(canvas, options = {}) {
  const gl = canvas.getContext('webgl2', { premultipliedAlpha: true, alpha: true, antialias: false });
  if (!gl) throw new Error('WebGL2 is not available');

  let cfg = { ...DEFAULTS, ...options };
  // clock: 'manual' stops the animation loop; the caller draws frames with
  // renderAt(seconds), so a video capture gets the same frames every time
  const manual = options.clock === 'manual';
  let manualNow = 0;
  const clock = () => (manual ? manualNow : performance.now());
  const reduce = window.matchMedia?.('(prefers-reduced-motion: reduce)');
  const api = { onError: null, onShape: null };

  // geometry: one big triangle
  const vao = gl.createVertexArray();
  gl.bindVertexArray(vao);
  const vbo = gl.createBuffer();
  gl.bindBuffer(gl.ARRAY_BUFFER, vbo);
  gl.bufferData(gl.ARRAY_BUFFER, new Float32Array([-1, -1, 3, -1, -1, 3]), gl.STATIC_DRAW);
  gl.enableVertexAttribArray(0);
  gl.vertexAttribPointer(0, 2, gl.FLOAT, false, 0, 0);

  const progs = {
    glyph: program(gl, GLYPH_FRAG),
    pre: program(gl, PREFILTER_FRAG),
    down: program(gl, DOWN_FRAG),
    up: program(gl, UP_FRAG),
    comp: program(gl, COMPOSITE_FRAG),
  };

  // land texture
  const land = gl.createTexture();
  {
    const bin = atob(LAND_B64);
    const px = new Uint8Array(LAND_W * LAND_H);
    for (let i = 0; i < px.length; i++) px[i] = (bin.charCodeAt(i >> 3) >> (7 - (i & 7))) & 1 ? 255 : 0;
    gl.bindTexture(gl.TEXTURE_2D, land);
    gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.R8, LAND_W, LAND_H, 0, gl.RED, gl.UNSIGNED_BYTE, px);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.REPEAT);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
  }

  // text textures, one per morph slot
  function makeTextTex() {
    const t = gl.createTexture();
    gl.bindTexture(gl.TEXTURE_2D, t);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.R8, 1, 1, 0, gl.RED, gl.UNSIGNED_BYTE, new Uint8Array([255]));
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
    return { tex: t, size: [1, 1], range: 1 };
  }
  function fillText(slot, word) {
    const s = textSDF(word);
    gl.bindTexture(gl.TEXTURE_2D, slot.tex);
    gl.pixelStorei(gl.UNPACK_ALIGNMENT, 1);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.R8, s.w, s.h, 0, gl.RED, gl.UNSIGNED_BYTE, s.data);
    slot.size = s.size; slot.range = s.range;
  }

  // atlas + ramp
  const atlas = gl.createTexture();
  const ramp = gl.createTexture();
  let glyphCount = 1, glyphRandom = false, glyphCycle = null, glyphTurn = false;
  function buildAtlas() {
    const set = glyphList(cfg);
    glyphCount = set.glyphs.length; glyphRandom = !!set.random; glyphCycle = set.cycle || null; glyphTurn = !!set.turn;
    const cv = document.createElement('canvas');
    drawGlyphs(cv, set, SLOT, '#fff');
    gl.bindTexture(gl.TEXTURE_2D, atlas);
    gl.pixelStorei(gl.UNPACK_ALIGNMENT, 4);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, cv);
    gl.generateMipmap(gl.TEXTURE_2D);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
  }
  function buildRamp() {
    const pal = paletteOf(cfg);
    const stops = pal.stops.map(hex);
    const N = 64, px = new Uint8Array(N * 4);
    for (let i = 0; i < N; i++) {
      const t = (i / (N - 1)) * (stops.length - 1);
      const k = Math.min(Math.floor(t), stops.length - 2), f = t - k;
      for (let c = 0; c < 3; c++) px[i * 4 + c] = Math.round(stops[k][c] * (1 - f) + stops[k + 1][c] * f);
      px[i * 4 + 3] = 255;
    }
    gl.bindTexture(gl.TEXTURE_2D, ramp);
    gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA8, N, 1, 0, gl.RGBA, gl.UNSIGNED_BYTE, px);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.NEAREST);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.NEAREST);
    gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
  }
  buildAtlas(); buildRamp();

  // ------------------------------------------------ shape state
  const text = { A: makeTextTex(), B: makeTextTex() };
  let A = null, B = null;    // current and incoming shape defs
  let shapeProg = null;      // compiled for A (and B while morphing)
  let morphT = 1, morphStart = 0;
  let spinA = 0, spinB = 0;

  function defFor(c) {
    const r = resolveShape(c.shape);
    let def = { ...r.def, word: r.word, key: r.key };
    // A typed formula keeps the shape's surface (Earth keeps its land) and view,
    // stands upright, and gets a roomy bound, since its size is unknown.
    if (c.formula && c.formula.trim()) {
      def = { ...def, sd: c.formula, key: 'formula', text: /textSdf\(/.test(c.formula) && def.text, bound: 1.9, extent: [1.75, 1.75], tilt: 0 };
    }
    return def;
  }
  function setProgram(a, b) {
    const next = program(gl, shapeFrag(a, b)); // throws on a bad formula
    if (shapeProg) gl.deleteProgram(shapeProg);
    shapeProg = next;
  }
  function loadShape(def, slot) {
    if (def.text) {
      fillText(text[slot], def.word || '?');
      const [w, h] = text[slot].size;
      def.extent = [w * 0.5 * 0.92, h * 0.5 + 0.35];
      def.bound = Math.hypot(w * 0.5, h * 0.5, 0.3) + 0.05;
    }
  }
  // half width and half height the camera must fit
  const extentOf = (def) => def.extent || [def.bound, def.bound];
  function changeShape(def, animate) {
    const motionOk = animate && !reduce?.matches && A;
    if (!motionOk) {
      loadShape(def, 'A');
      setProgram(def, null);
      A = def; B = null; morphT = 1;
      spinA = 0;
      return;
    }
    if (B) { // a morph is running: settle it first
      A = morphT > 0.5 ? B : A;
      if (A === B) { [text.A, text.B] = [text.B, text.A]; spinA = spinB; }
      B = null; morphT = 1;
      setProgram(A, null);
    }
    loadShape(def, 'B');
    setProgram(A, def);
    // a swaying shape (a word, a bridge) arrives facing front; a spinning one carries the turn on
    B = def; morphT = 0; morphStart = clock(); spinB = def.motion === 'sway' ? 0 : spinA;
  }
  function finishMorph() {
    [text.A, text.B] = [text.B, text.A];
    A = B; B = null; spinA = spinB;
    setProgram(A, null);
  }

  // ------------------------------------------------ targets
  let W = 0, H = 0, dpr = 1, cellPx = 10;
  let shapeT = null, sceneT = null, bloomT = [];
  function resize() {
    const r = canvas.getBoundingClientRect();
    dpr = Math.min(window.devicePixelRatio || 1, 2);
    const w = Math.max(2, Math.round(r.width * dpr)), h = Math.max(2, Math.round(r.height * dpr));
    cellPx = Math.max(3, cfg.cell * dpr);
    const sw = Math.max(2, Math.ceil((w / cellPx) * 2)), sh = Math.max(2, Math.ceil((h / cellPx) * 2));
    const sizeChanged = w !== W || h !== H;
    if (!shapeT || shapeT.w !== sw || shapeT.h !== sh) { freeTarget(gl, shapeT); shapeT = target(gl, sw, sh); }
    if (!sizeChanged) return;
    W = w; H = h; canvas.width = w; canvas.height = h;
    freeTarget(gl, sceneT); sceneT = target(gl, w, h);
    bloomT.forEach((t) => freeTarget(gl, t));
    bloomT = [];
    for (let i = 0; i < 5; i++) bloomT.push(target(gl, Math.max(1, w >> (i + 1)), Math.max(1, h >> (i + 1))));
  }

  // ------------------------------------------------ time + input
  let introStart = clock() + 100;
  let introOn = cfg.intro && !reduce?.matches;
  const hover = { x: 0, y: 0, tx: 0, ty: 0 };
  function onMove(e) {
    if (!cfg.hover || e.pointerType === 'touch') return;
    const r = canvas.getBoundingClientRect();
    hover.tx = Math.max(-1.2, Math.min(1.2, ((e.clientX - r.left) / r.width - 0.5) * 2));
    hover.ty = Math.max(-1.2, Math.min(1.2, ((e.clientY - r.top) / r.height - 0.5) * 2));
  }
  function onLeave() { hover.tx = 0; hover.ty = 0; }
  window.addEventListener('pointermove', onMove, { passive: true });
  document.documentElement.addEventListener('mouseleave', onLeave);
  window.addEventListener('blur', onLeave);

  let visible = true;
  const io = new IntersectionObserver(([e]) => { visible = e.isIntersecting; if (visible) kick(); });
  io.observe(canvas);
  const ro = new ResizeObserver(() => { resize(); kick(); });
  ro.observe(canvas);
  const onVis = () => kick();
  document.addEventListener('visibilitychange', onVis);

  // ------------------------------------------------ draw
  function bindTex(unit, tex) { gl.activeTexture(gl.TEXTURE0 + unit); gl.bindTexture(gl.TEXTURE_2D, tex); }
  function pass(prog, t) {
    gl.useProgram(prog);
    gl.bindFramebuffer(gl.FRAMEBUFFER, t ? t.fb : null);
    gl.viewport(0, 0, t ? t.w : W, t ? t.h : H);
  }
  const lightDir = (az, el) => {
    const a = (az * Math.PI) / 180, e = (el * Math.PI) / 180;
    return [Math.sin(a) * Math.cos(e), Math.sin(e), Math.cos(a) * Math.cos(e)];
  };
  const spinRate = (def) => (def.motion === 'still' ? 0 : 1);

  let last = clock(), raf = 0, time = 0;
  function frame(now) {
    raf = 0;
    if (!manual && (!visible || document.hidden)) { setTimeout(kick, 400); return; }
    const dt = Math.min(0.05, (now - last) / 1000);
    last = now; time += dt;
    const still = reduce?.matches;

    // morph
    if (B) {
      morphT = still ? 1 : Math.min(1, (now - morphStart) / 900);
      if (morphT >= 1) finishMorph();
    }
    const blend = B ? easeMorph(morphT) : 0;

    // spin: a full turn takes 18 s at spin = 1
    const rate = still ? 0 : cfg.spin * (TAU / 18);
    const advance = (def, s) => (def.motion === 'sway' ? s + dt : s + rate * dt * spinRate(def));
    spinA = advance(A, spinA);
    if (B) spinB = advance(B, spinB);
    const angle = (def, s) => (def.motion === 'sway' ? Math.sin(s * 0.7 * Math.max(cfg.spin, 0.0001) * 2.2) * (def.swing ?? 0.5) * Math.min(1, cfg.spin * 3) : s);

    // hover spring
    const k = 1 - Math.exp(-4.5 * dt);
    hover.x += (hover.tx - hover.x) * k; hover.y += (hover.ty - hover.y) * k;

    const vA = A.view, vB = B ? B.view : A.view;
    const az = vA[0] + (vB[0] - vA[0]) * blend + (cfg.hover ? hover.x * 18 : 0);
    const el = vA[1] + (vB[1] - vA[1]) * blend - (cfg.hover ? hover.y * 8 : 0);
    const bound = Math.max(A.bound, B ? B.bound : 0);
    const aspect = W / H;
    const fit = (def) => { const [ex, ey] = extentOf(def); return Math.max(ey, ex / aspect); };
    const ortho = (fit(A) + ((B ? fit(B) : fit(A)) - fit(A)) * blend) / (0.74 * (cfg.zoom || 1));

    // 1. shape
    pass(shapeProg, shapeT);
    gl.disable(gl.BLEND);
    gl.uniform1f(shapeProg.u('uAspect'), aspect);
    gl.uniform1f(shapeProg.u('uOrtho'), ortho);
    gl.uniform1f(shapeProg.u('uAz'), az);
    gl.uniform1f(shapeProg.u('uEl'), el);
    gl.uniform1f(shapeProg.u('uBlend'), blend);
    gl.uniform1f(shapeProg.u('uTime'), time);
    gl.uniform1f(shapeProg.u('uBound'), bound + 0.05);
    gl.uniform1f(shapeProg.u('uTiltA'), A.tilt || 0);
    gl.uniform1f(shapeProg.u('uTiltB'), B ? B.tilt || 0 : 0);
    gl.uniform1f(shapeProg.u('uSpinA'), angle(A, spinA));
    gl.uniform1f(shapeProg.u('uSpinB'), B ? angle(B, spinB) : 0);
    gl.uniform3fv(shapeProg.u('uKey'), lightDir(az + 40, 32));
    gl.uniform3fv(shapeProg.u('uFill'), lightDir(az - 150, -25));
    bindTex(0, land); gl.uniform1i(shapeProg.u('uLand'), 0);
    bindTex(1, text.A.tex); gl.uniform1i(shapeProg.u('uTextA'), 1);
    bindTex(2, text.B.tex); gl.uniform1i(shapeProg.u('uTextB'), 2);
    gl.uniform2fv(shapeProg.u('uTextSizeA'), text.A.size);
    gl.uniform2fv(shapeProg.u('uTextSizeB'), text.B.size);
    gl.uniform1f(shapeProg.u('uTextRangeA'), text.A.range);
    gl.uniform1f(shapeProg.u('uTextRangeB'), text.B.range);
    gl.drawArrays(gl.TRIANGLES, 0, 3);

    // 2. glyphs into the scene target
    const pal = paletteOf(cfg);
    const g = progs.glyph;
    pass(g, sceneT);
    gl.clearColor(0, 0, 0, 0); gl.clear(gl.COLOR_BUFFER_BIT);
    bindTex(0, shapeT.tex); gl.uniform1i(g.u('uShape'), 0);
    bindTex(1, atlas); gl.uniform1i(g.u('uAtlas'), 1);
    bindTex(2, ramp); gl.uniform1i(g.u('uRamp'), 2);
    gl.uniform2f(g.u('uRes'), W, H);
    gl.uniform1f(g.u('uCell'), cellPx);
    gl.uniform1i(g.u('uGrid'), Math.max(0, GRIDS.indexOf(cfg.grid)));
    gl.uniform1f(g.u('uLevels'), Math.max(2, Math.min(16, Math.round(cfg.levels))));
    gl.uniform1f(g.u('uBright'), cfg.bright);
    gl.uniform1f(g.u('uDither'), 0.5);
    gl.uniform1f(g.u('uVar'), cfg.variation);
    gl.uniform1f(g.u('uSeed'), cfg.seed);
    gl.uniform1f(g.u('uGlyphScale'), cfg.grid === 'hex' ? 0.92 : 0.94);
    gl.uniform1f(g.u('uCount'), glyphCount);
    gl.uniform1f(g.u('uRandom'), glyphRandom ? 1 : 0);
    gl.uniform1i(g.u('uCycleLen'), glyphCycle ? glyphCycle.length : 0);
    gl.uniform1i(g.u('uTurn'), glyphTurn ? 1 : 0);
    if (glyphCycle) gl.uniform1fv(g.u('uCycle[0]'), glyphCycle);
    gl.uniform1f(g.u('uInk'), pal.ink ? 1 : 0);
    gl.uniform1i(g.u('uByGlyph'), pal.byGlyph ? 1 : 0);
    if (pal.byGlyph) gl.uniform3fv(g.u('uGlyphColors'), pal.byGlyph.flatMap((h) => hex(h).map((v) => v / 255)));
    const intro = introOn ? easeIntro(Math.max(0, (now - introStart) / 1600)) : 1;
    gl.uniform1f(g.u('uIntro'), intro);
    gl.uniform1f(g.u('uFlash'), pal.ink ? 0.4 : 2.2);
    gl.drawArrays(gl.TRIANGLES, 0, 3);

    // 3. bloom (dark grounds only)
    const glow = pal.ink ? 0 : cfg.glow;
    if (glow > 0) {
      pass(progs.pre, bloomT[0]);
      bindTex(0, sceneT.tex); gl.uniform1i(progs.pre.u('uSrc'), 0);
      gl.uniform2f(progs.pre.u('uTexel'), Math.max(0.5 / bloomT[0].w - 1 / W, 0), Math.max(0.5 / bloomT[0].h - 1 / H, 0));
      gl.drawArrays(gl.TRIANGLES, 0, 3);
      for (let i = 1; i < bloomT.length; i++) {
        pass(progs.down, bloomT[i]);
        bindTex(0, bloomT[i - 1].tex); gl.uniform1i(progs.down.u('uSrc'), 0);
        gl.uniform2f(progs.down.u('uHalf'), 0.8 / bloomT[i - 1].w, 0.8 / bloomT[i - 1].h);
        gl.drawArrays(gl.TRIANGLES, 0, 3);
      }
      gl.enable(gl.BLEND); gl.blendFunc(gl.ONE, gl.ONE);
      for (let i = bloomT.length - 1; i > 0; i--) {
        pass(progs.up, bloomT[i - 1]);
        bindTex(0, bloomT[i].tex); gl.uniform1i(progs.up.u('uSrc'), 0);
        gl.uniform2f(progs.up.u('uHalf'), 0.8 / bloomT[i].w, 0.8 / bloomT[i].h);
        gl.drawArrays(gl.TRIANGLES, 0, 3);
      }
      gl.disable(gl.BLEND);
    }

    // 4. composite to the canvas
    const c = progs.comp;
    pass(c, null);
    gl.clearColor(0, 0, 0, 0); gl.clear(gl.COLOR_BUFFER_BIT);
    bindTex(0, sceneT.tex); gl.uniform1i(c.u('uScene'), 0);
    bindTex(1, bloomT[0].tex); gl.uniform1i(c.u('uBloom'), 1);
    gl.uniform1f(c.u('uGlow'), glow);
    gl.drawArrays(gl.TRIANGLES, 0, 3);

    const animating = B || (introOn && now - introStart < 1800) || (!still && (cfg.spin > 0 || Math.abs(hover.x - hover.tx) > 1e-3 || Math.abs(hover.y - hover.ty) > 1e-3)) || A.key === 'sun';
    if (animating) kick();
  }
  function kick() { if (manual) return; if (!raf) { last = performance.now(); raf = requestAnimationFrame(frame); } }

  // ------------------------------------------------ public api
  const first = defFor(cfg);
  changeShape(first, false);
  resize();
  kick();

  api.set = (patch) => {
    const prev = cfg;
    const next = { ...cfg, ...patch };
    try {
      if (next.shape !== prev.shape || next.formula !== prev.formula) {
        const def = defFor(next);
        changeShape(def, true);
        api.onShape?.(def);
      }
    } catch (err) {
      api.onError?.(err);
      // keep the old shape and formula
      next.shape = prev.shape; next.formula = prev.formula;
      cfg = next;
      kick();
      return false;
    }
    cfg = next;
    if (next.signs !== prev.signs || next.letters !== prev.letters || next.recipe !== prev.recipe) buildAtlas();
    if (next.palette !== prev.palette || next.colors !== prev.colors || next.ground !== prev.ground) buildRamp();
    if (next.cell !== prev.cell) resize();
    if (next.intro !== prev.intro) introOn = next.intro && !reduce?.matches;
    kick();
    return true;
  };
  api.replay = () => { introOn = cfg.intro && !reduce?.matches; introStart = clock(); kick(); };
  api.shape = () => B || A;
  // Draw one frame now, even where requestAnimationFrame is paused (hidden tabs, snapshots).
  api.render = () => { cancelAnimationFrame(raf); raf = 0; frame(clock()); };
  // Draw the frame at a given time in seconds (with clock: 'manual').
  api.renderAt = (seconds) => { manualNow = seconds * 1000; frame(manualNow); };
  Object.defineProperty(api, 'config', { get: () => ({ ...cfg }) });
  api.destroy = () => {
    cancelAnimationFrame(raf);
    io.disconnect(); ro.disconnect();
    window.removeEventListener('pointermove', onMove);
    document.documentElement.removeEventListener('mouseleave', onLeave);
    window.removeEventListener('blur', onLeave);
    document.removeEventListener('visibilitychange', onVis);
    gl.getExtension('WEBGL_lose_context')?.loseContext();
  };
  return api;
}
