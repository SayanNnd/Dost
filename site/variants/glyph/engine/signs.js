// Random sign sets. Every shuffle invents a family of 6 signs from a small
// grammar (dots, rings, arcs, lines, polygons, cuts), drawn with one shared
// stroke weight so the set feels designed, then sorted faint to dense.
//
// A set is fully described by a short recipe string, so it can be saved in a
// URL, copied into code and rebuilt exactly:
//
//   "c2tv417-81723.9921.4410.77.5021.3"
//    |||  |    \___ one seed per sign
//    |||  vocabulary seed: which 3 primitives the whole set is built from
//    ||'t' = each cell turns its sign a random quarter turn
//    |weight index (0..3)
//    family: c curves, a angles, m mixed

const TAU = Math.PI * 2;
const WEIGHTS = [0.07, 0.09, 0.11, 0.13];
export const SIGN_COUNT = 6;

function rng(seed) {
  let a = seed >>> 0;
  return () => {
    a = (a + 0x6d2b79f5) >>> 0;
    let t = a;
    t = Math.imul(t ^ (t >>> 15), t | 1);
    t ^= t + Math.imul(t ^ (t >>> 7), t | 61);
    return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
  };
}
const pick = (r, list) => list[Math.floor(r() * list.length)];
const range = (r, a, b) => a + (b - a) * r();
const newSeed = () => 1 + Math.floor(Math.random() * 99998);

const C = [0.5, 0.5];
const CORNERS = [[0.12, 0.12], [0.88, 0.12], [0.88, 0.88], [0.12, 0.88]];
const MIDS = [[0.5, 0.12], [0.88, 0.5], [0.5, 0.88], [0.12, 0.5]];
const POINTS = [C, ...CORNERS, ...MIDS];

// ------------------------------------------------------------ primitives
// Each returns an op: a function (ctx, w) that draws in the unit box.

const CURVES = {
  dot: (r) => { const p = pick(r, [C, C, C, ...MIDS]); const s = range(r, 0.07, 0.15); return (c) => { c.beginPath(); c.arc(p[0], p[1], s, 0, TAU); c.fill(); }; },
  ring: (r) => { const s = range(r, 0.16, 0.36); return (c) => { c.beginPath(); c.arc(0.5, 0.5, s, 0, TAU); c.stroke(); }; },
  arc: (r) => { const s = range(r, 0.2, 0.36), a = r(), span = pick(r, [0.25, 0.5, 0.75]); return (c) => { c.beginPath(); c.arc(0.5, 0.5, s, a * TAU, (a + span) * TAU); c.stroke(); }; },
  cornerArc: (r) => { const k = Math.floor(r() * 4), p = [[0, 0], [1, 0], [1, 1], [0, 1]][k], s = pick(r, [0.5, 0.38]); return (c) => { c.beginPath(); c.arc(p[0], p[1], s, (k * 0.25) * TAU, (k * 0.25 + 0.25) * TAU); c.stroke(); }; },
  half: (r) => { const a = Math.floor(r() * 4) * 0.25, s = range(r, 0.26, 0.4); return (c) => { c.beginPath(); c.arc(0.5, 0.5, s, a * TAU, (a + 0.5) * TAU); c.closePath(); c.fill(); }; },
  pie: (r) => { const a = Math.floor(r() * 4) * 0.25, f = pick(r, [0.25, 0.75]), s = range(r, 0.28, 0.4); return (c) => { c.beginPath(); c.moveTo(0.5, 0.5); c.arc(0.5, 0.5, s, a * TAU, (a + f) * TAU); c.closePath(); c.fill(); }; },
  dots: (r) => { const n = pick(r, [2, 3]), s = n === 2 ? 0.09 : 0.065; return (c) => { for (let i = 0; i < n; i++) for (let j = 0; j < n; j++) { const x = 0.5 + (i - (n - 1) / 2) * (n === 2 ? 0.34 : 0.27), y = 0.5 + (j - (n - 1) / 2) * (n === 2 ? 0.34 : 0.27); c.beginPath(); c.arc(x, y, s, 0, TAU); c.fill(); } }; },
  wave: (r) => { const y = range(r, 0.35, 0.65), amp = range(r, 0.1, 0.2); return (c) => { c.beginPath(); c.moveTo(0.12, y); c.bezierCurveTo(0.35, y - amp * 2, 0.65, y + amp * 2, 0.88, y); c.stroke(); }; },
};

function poly(n, s, rot) {
  const pts = [];
  for (let i = 0; i < n; i++) { const a = rot + (i / n) * TAU; pts.push([0.5 + s * Math.cos(a), 0.5 + s * Math.sin(a)]); }
  return pts;
}
function path(c, pts, close) { c.beginPath(); pts.forEach(([x, y], i) => (i ? c.lineTo(x, y) : c.moveTo(x, y))); if (close) c.closePath(); }

const ANGLES = {
  line: (r) => { const a = pick(r, POINTS), b = pick(r, POINTS.filter((p) => p !== a)); return (c) => { path(c, [a, b]); c.stroke(); }; },
  plus: (r) => { const s = range(r, 0.22, 0.38); return (c) => { path(c, [[0.5 - s, 0.5], [0.5 + s, 0.5]]); c.stroke(); path(c, [[0.5, 0.5 - s], [0.5, 0.5 + s]]); c.stroke(); }; },
  cross: (r) => { const s = range(r, 0.16, 0.3); return (c) => { path(c, [[0.5 - s, 0.5 - s], [0.5 + s, 0.5 + s]]); c.stroke(); path(c, [[0.5 + s, 0.5 - s], [0.5 - s, 0.5 + s]]); c.stroke(); }; },
  shape: (r) => {
    const n = pick(r, [3, 4, 4, 8]), s = range(r, 0.2, 0.4), fill = r() < 0.5;
    const rot = n === 4 ? pick(r, [0, TAU / 8]) : n === 3 ? pick(r, [-TAU / 4, TAU / 4]) : TAU / 16;
    return (c) => { path(c, poly(n, s, rot), true); fill ? c.fill() : c.stroke(); };
  },
  chevron: (r) => { const k = Math.floor(r() * 4), s = range(r, 0.18, 0.3); return (c) => { c.save(); c.translate(0.5, 0.5); c.rotate(k * TAU / 4); path(c, [[-s, -s * 0.6], [0, s * 0.6], [s, -s * 0.6]]); c.stroke(); c.restore(); }; },
  bars: (r) => { const n = pick(r, [2, 3]), vert = r() < 0.5, len = range(r, 0.24, 0.36); return (c) => { for (let i = 0; i < n; i++) { const o = 0.5 + (i - (n - 1) / 2) * 0.24; vert ? path(c, [[o, 0.5 - len], [o, 0.5 + len]]) : path(c, [[0.5 - len, o], [0.5 + len, o]]); c.stroke(); } }; },
  bracket: (r) => { const k = Math.floor(r() * 4), s = range(r, 0.25, 0.36); return (c) => { c.save(); c.translate(0.5, 0.5); c.rotate(k * TAU / 4); path(c, [[-s, 0], [-s, -s], [0, -s]]); c.stroke(); c.restore(); }; },
  block: (r) => { const k = Math.floor(r() * 4); return (c) => { c.save(); c.translate(0.5, 0.5); c.rotate(k * TAU / 4); c.fillRect(-0.36, -0.36, 0.36, 0.72); c.restore(); }; },
};

const FAMILIES = { c: CURVES, a: ANGLES, m: { ...CURVES, ...ANGLES } };
const FILLED = ['dot', 'half', 'pie', 'dots', 'shape', 'block'];

// A set shares a vocabulary of 3 primitives, at least one of them filled, so
// the six signs read as one family (Modal's are all hexagon parts; ours vary).
function vocabulary(family, vocab) {
  const pool = FAMILIES[family] || FAMILIES.m;
  const r = rng(vocab * 7919 + family.charCodeAt(0));
  const names = Object.keys(pool);
  const filled = names.filter((n) => FILLED.includes(n));
  const chosen = [pick(r, filled)];
  while (chosen.length < 3) {
    const n = pick(r, names);
    if (!chosen.includes(n)) chosen.push(n);
  }
  return chosen;
}

// one sign: 1 or 2 primitives from the set's vocabulary, sometimes a cut
function signFrom(seed, family, vocab) {
  const r = rng(seed);
  const pool = FAMILIES[family] || FAMILIES.m;
  const names = vocabulary(family, vocab);
  const count = pick(r, [1, 1, 2, 2, 2]);
  const ops = [];
  for (let i = 0; i < count; i++) {
    const op = pool[pick(r, names)](r);
    const cut = i > 0 && r() < 0.2;
    ops.push({ op, cut });
  }
  return (c, w) => {
    c.lineCap = 'round'; c.lineJoin = 'round';
    for (const { op, cut } of ops) {
      c.globalCompositeOperation = cut ? 'destination-out' : 'source-over';
      c.lineWidth = cut ? w * 1.3 : w;
      op(c);
    }
    c.globalCompositeOperation = 'source-over';
  };
}

// ------------------------------------------------------------ recipes

// A set is six tokens. A number is a generated sign (its seed). Anything
// else names a sign from somewhere else, resolved by the engine: 'o3' is
// orbit's fourth sign, 'd2' a dot, 'b1' the binary 1, 'L65' the letter A.
// So one set can mix shuffled, preset and typed signs, and keeping a sign
// works the same whatever it came from.
const isGen = (t) => /^\d+$/.test(t);
let resolveToken = () => null;
export function registerTokens(fn) { resolveToken = fn; }

export function parseRecipe(text) {
  const m = /^([acm])([0-3])(t?)(?:v(\d+))?-([A-Za-z0-9.]+)$/.exec(String(text || '').trim());
  if (!m) return null;
  const seeds = m[5].split('.').filter((t) => /^(\d+|[A-Za-z]{1,2}\d+)$/.test(t) && t !== '0').slice(0, SIGN_COUNT);
  if (!seeds.length) return null;
  return { family: m[1], weight: Number(m[2]), turn: m[3] === 't', vocab: Number(m[4] || 1), seeds };
}
export function recipeText(r) {
  return `${r.family}${r.weight}${r.turn ? 't' : ''}v${r.vocab}-${r.seeds.join('.')}`;
}

// New random signs for every slot not in `keep`. When kept signs include
// generated ones, the family, weight, turn and vocabulary stay, so the new
// signs still belong with them.
export function shuffleRecipe(previous, keep = []) {
  const prev = parseRecipe(previous);
  const held = prev ? keep.map(String).filter((s) => prev.seeds.includes(s)) : [];
  const family = held.some(isGen) ? prev.family : pick(Math.random, ['c', 'a', 'm', 'm']);
  const weight = held.some(isGen) ? prev.weight : Math.floor(Math.random() * WEIGHTS.length);
  const turn = held.some(isGen) ? prev.turn : Math.random() < 0.55;
  const vocab = held.some(isGen) ? prev.vocab : newSeed();
  const seeds = [...held];
  while (seeds.length < SIGN_COUNT) seeds.push(String(newSeed()));
  return recipeText({ family, weight, turn, vocab, seeds });
}

// Fill every slot not in `keep` from a list of tokens (a preset's signs, or
// typed letters), repeating the list when it is shorter than the free slots.
export function fillRecipe(previous, keep = [], tokens = [], turn) {
  const prev = parseRecipe(previous);
  const held = prev ? keep.map(String).filter((s) => prev.seeds.includes(s)) : [];
  const pool = tokens.map(String).filter((t) => !held.includes(t));
  const seeds = [...held];
  for (let i = 0; seeds.length < SIGN_COUNT && pool.length; i++) seeds.push(pool[i % pool.length]);
  return recipeText({
    family: prev?.family || 'm', weight: prev?.weight ?? 1,
    turn: turn ?? prev?.turn ?? false, vocab: prev?.vocab || 1, seeds,
  });
}

const cache = new Map();
// Build a glyph set the engine can use: { glyphs, seeds, cycle, turn }.
// Signs come back sorted faint to dense, each still tagged with its seed.
export function signsFromRecipe(text) {
  const recipe = parseRecipe(text) || parseRecipe('m1t-11.22.33.44.55.66');
  const key = recipeText(recipe);
  if (cache.has(key)) return cache.get(key);
  const w = WEIGHTS[recipe.weight];
  const probe = document.createElement('canvas');
  probe.width = probe.height = 32;
  const pc = probe.getContext('2d', { willReadFrequently: true });
  let items = recipe.seeds.map((seed) => {
    const named = isGen(seed) ? null : resolveToken(seed);
    const draw = named ? (c) => named(c) : signFrom(Number(seed), recipe.family, recipe.vocab);
    const glyph = (c) => draw(c, w);
    pc.clearRect(0, 0, 32, 32);
    pc.save(); pc.scale(32, 32); pc.fillStyle = '#fff'; pc.strokeStyle = '#fff'; glyph(pc); pc.restore();
    const a = pc.getImageData(0, 0, 32, 32).data;
    let ink = 0;
    for (let i = 3; i < a.length; i += 4) ink += a[i];
    return { seed, glyph, ink };
  });
  // a sign that drew almost nothing becomes a dot, so no tier is blank
  items = items.map((it) => (it.ink < 2000 ? { ...it, glyph: (c) => { c.beginPath(); c.arc(0.5, 0.5, 0.1, 0, TAU); c.fill(); } } : it));
  items.sort((a, b) => a.ink - b.ink);
  const n = items.length;
  // tiers drift across neighbouring signs instead of a strict ramp
  const cycle = Array.from({ length: 16 }, (_, t) => {
    const base = Math.floor((t / 16) * n);
    return Math.max(0, Math.min(n - 1, base + [0, -1, 0, 1][t % 4]));
  });
  const set = { glyphs: items.map((it) => it.glyph), seeds: items.map((it) => it.seed), cycle, turn: recipe.turn };
  cache.set(key, set);
  return set;
}
