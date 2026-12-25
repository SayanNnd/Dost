// The Dost bird as a paper model: the pixel bird of the app, cut from card in layers.
// The shapes come from _shared/birds.js, one pixel is one small square of print.
import * as THREE from 'three';
import { BIRDS } from '../../_shared/birds.js';
import * as P2 from '../lib/paperkit-2d.js';
import { makeCard } from '../lib/paperkit-3d.js';

const INK = '#1b1f3b';
const PX = 0.095;      // one pixel of the bird, in units of the town
const FLOOR = 25;      // the pixel row of the feet (GROUND in _shared/bird.js)
const GAP = 0.1;       // between two layers: two thicknesses of card
const THICK = 0.05;
const FEET = ['..........jjj.jjj'];
const EYE = { 2: ['kF', 'kk', 'kk'], 3: ['kkF', 'kkk', 'kkk'] };
const CROWN = ['T.T.T', '.k.k.', '.kkk.'];

// The shades of paint() in _shared/bird.js, so the paper bird has the colours of the app's bird.
const inks = ({ head, wing, chest, beak, face, extra }) => ({
  H: head, h: P2.mix(head, INK, 0.35), i: P2.mix(head, '#fffaf0', 0.3), W: wing, w: P2.mix(wing, '#fffaf0', 0.4), v: P2.mix(wing, INK, 0.35),
  C: chest, c: P2.mix(chest, '#be5a14', 0.35), l: P2.mix(chest, '#fffaf0', 0.35), B: beak, b: P2.mix(beak, INK, 0.3), F: face, T: extra, k: INK, m: '#8f2f14', j: '#8a5230',
});

const key = (x, y) => x * 100 + y;
const mx = (x) => (x - 15) * PX, my = (y) => (FLOOR - y) * PX;

/** The pixels of some rows as a map, so that a later part paints over an earlier one. */
function cellsOf(into, rows, x0, y0) {
  // A tail that hangs below the feet is cut at the floor, as on the app's bird without a branch.
  rows.forEach((row, j) => [...row].forEach((letter, i) => { if (letter !== '.' && y0 + j <= FLOOR) into.set(key(x0 + i, y0 + j), { x: x0 + i, y: y0 + j, letter }); }));
  return into;
}

/** Groups of pixels that touch, also at a corner: each group is one piece of card. */
function groups(cells) {
  const left = new Map(cells), out = [];
  for (const start of cells.values()) {
    if (!left.delete(key(start.x, start.y))) continue;
    const group = [start];
    for (const c of group) for (let dx = -1; dx <= 1; dx++) for (let dy = -1; dy <= 1; dy++) {
      const k = key(c.x + dx, c.y + dy), next = left.get(k);
      if (next) { left.delete(k); group.push(next); }
    }
    out.push(group);
  }
  return out.sort((a, b) => b.length - a.length);
}

/**
 * The wing as its own layer: the wing pixels near the shoulder, with the spots that lie inside them.
 * The rule fits the five birds of the app. A long tail in the wing's colour stays on the body.
 */
function wingOf(body, top) {
  const isWing = (c) => c && 'Wwv'.includes(c.letter), at = (x, y) => body.get(key(x, y));
  const nearW = (c) => { for (let dx = -2; dx <= 2; dx++) for (let dy = -2; dy <= 2; dy++) if (at(c.x + dx, c.y + dy)?.letter === 'W') return true; return false; };
  const wing = new Map();
  for (const c of body.values()) if (isWing(c) && c.y <= top + 9 && nearW(c)) wing.set(key(c.x, c.y), c);
  for (let pass = 0; pass < 2; pass++) for (const c of body.values()) {
    const sides = [[1, 0], [-1, 0], [0, 1], [0, -1]].filter(([dx, dy]) => wing.has(key(c.x + dx, c.y + dy))).length;
    if (c.letter === 'T' && sides >= 3) wing.set(key(c.x, c.y), c);
  }
  return wing;
}

/** One group of pixels as a card: the cut follows the steps of the pixels. */
function cardOf(cells, colors, paper, seed, tone = 1) {
  const pts = P2.fromDrawing((g) => { for (const c of cells) g.fillRect(mx(c.x), my(c.y), PX, PX); }, { w: 3.2, h: 2.8, res: 8 / PX, simplify: 0.5, name: 'bird' });
  const paint = (P) => {
    P.fill(INK);
    P.draw((g) => { for (const c of cells) { g.fillStyle = colors[c.letter]; g.fillRect(mx(c.x) - 0.004, my(c.y) - 0.004, PX + 0.008, PX + 0.008); } });
  };
  const card = makeCard(pts, { paint, paper, thickness: THICK, edgeWidth: 0.03, pxPerUnit: 8 / PX, seed, back: 'mirror', folds: [], contact: { amount: 0 } });
  if (tone !== 1) for (const m of card.material) m.color.multiplyScalar(tone);
  return card;
}

/** A group that turns about a point of the model: a neck, a shoulder. */
function pivotAt(x, y, z, cards) {
  const g = new THREE.Group();
  g.position.set(x, y, z);
  for (const c of cards) { c.position.set(-x, -y, c.position.z); g.add(c); }
  return g;
}

function build(id, paper, seed) {
  const look = BIRDS[id] ?? BIRDS.neeli, colors = inks(look.colors);
  const body = cellsOf(cellsOf(new Map(), look.body.rows, 0, look.body.y), FEET, 1, FLOOR);
  const head = cellsOf(new Map(), look.head.rows, 0, look.head.y);
  if (look.crest === 'crown') cellsOf(head, CROWN, 17, look.head.y - 2);
  for (const [x, y] of look.eyes) cellsOf(head, EYE[look.eye], x, y);
  // A stray pixel in the head rows (the tip of a tail) belongs to the body.
  for (const loose of groups(head).slice(1)) for (const c of loose) { head.delete(key(c.x, c.y)); body.set(key(c.x, c.y), c); }
  const beak = cellsOf(new Map(), look.beak.shut, look.beak.x, look.beak.y);
  const wing = wingOf(body, look.body.y);

  const model = new THREE.Group();
  const cards = (cells, z, tone) => groups(cells).filter((g) => g.length > 2).map((g, i) => { const c = cardOf(g, colors, paper, seed + i, tone); c.position.z = z; return c; });
  // One by one: add() with an empty list is an error in three.
  if (look.back) for (const c of cards(cellsOf(new Map(), look.back.rows, 0, look.back.y), -GAP)) model.add(c);
  for (const c of cards(body, 0)) model.add(c);

  const rows = [...head.values()].map((c) => c.y), cols = [...head.values()].map((c) => c.x);
  const neck = pivotAt(mx((Math.min(...cols) + Math.max(...cols) + 1) / 2), my(Math.max(...rows)), GAP, [...cards(head, 0), ...cards(beak, GAP)]);
  model.add(neck);

  // Each wing hangs from its top edge. The far wing of a bird in profile is a darker twin behind the body.
  const wings = groups(wing).filter((g) => g.length > 5).flatMap((g, i, all) => {
    const top = my(Math.min(...g.map((c) => c.y)) - 1), near = pivotAt(0, top, GAP, [cardOf(g, colors, paper, seed + 20 + i)]);
    near.userData.side = 1;
    if (all.length > 1) return [near];
    const far = pivotAt(0, top, -GAP * 0.7, [cardOf(g, colors, paper, seed + 30, 0.8)]);
    far.userData.side = -1;
    return [near, far];
  });
  for (const w of wings) model.add(w);
  return { model, neck, wings };
}

/**
 * A paper bird that stands on the origin of its group and looks along +x.
 * flap(a): 0 is a wing folded on the body, 1 is a wing raised. nod(a) turns the head. lean(a) tips the body for flight.
 */
export function paperBird(paper, id = 'neeli', seed = 900) {
  const group = new THREE.Group(), tip = new THREE.Group();
  tip.position.y = 1;
  group.add(tip);
  let parts = null;
  const bird = {
    group, id,
    flap(a) { for (const w of parts.wings) w.rotation.x = -a * 2.3 * w.userData.side; },
    nod(a) { parts.neck.rotation.z = a; },
    lean(a) { tip.rotation.z = a; },
    /** Another bird of the five. The old cards are thrown away. */
    wear(next) {
      if (parts) {
        tip.remove(parts.model);
        parts.model.traverse((o) => { if (!o.isMesh) return; o.geometry.dispose(); for (const m of o.material) { m.map?.dispose(); m.dispose(); } });
      }
      bird.id = next;
      parts = build(next, paper, seed);
      parts.model.position.y = -1;
      tip.add(parts.model);
    },
  };
  bird.wear(id);
  return bird;
}
