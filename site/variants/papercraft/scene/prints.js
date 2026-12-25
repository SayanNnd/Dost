// The prints of the town. Every print is a small paper collage: a base sheet in two tones,
// two or three cut layers with a lip and a short shadow, and one ornament.
import * as P2 from '../lib/paperkit-2d.js';
import { C } from './palette.js';

const { shade, rgba } = P2;
export const D = P2.draw2;

/** Lines across a region, for planks, bars, shelves and ruled paper. */
function rule(g, x0, y0, x1, y1, n, { vertical = false, from = 1, to = n - 1 } = {}) {
  for (let i = from; i <= to; i++) {
    const t = i / n;
    g.beginPath();
    if (vertical) { g.moveTo(x0 + (x1 - x0) * t, y0); g.lineTo(x0 + (x1 - x0) * t, y1); } else { g.moveTo(x0, y0 + (y1 - y0) * t); g.lineTo(x1, y0 + (y1 - y0) * t); }
    g.stroke();
  }
}

/** A lime-washed wall with a painted dado band and weather stains. `features` are painted on it as cut layers. */
export function wall(col, features = [], { dado = shade(col, -0.22), dadoH = 0.9 } = {}) {
  return (P) => {
    const { box } = P;
    P.gradient(shade(col, 0.07), shade(col, -0.09), 0.5); P.felt(0.9);
    P.marks('dab', { color: shade(col, -0.3), alpha: 0.1, size: 0.1, density: 0.22 });
    if (dado) P.layer((g) => g.fillRect(box.x0 - 1, box.y0 - 1, box.w + 2, dadoH + 1), dado, { lip: 0.8, depth: 0.8 });
    for (const f of features) f(P);
    P.innerShade(shade(col, -0.6), { alpha: 0.3, blurPx: 10 });
  };
}

/** A wooden door with two leaves, panels and a brass latch. x is its middle, the foot is on the base line. */
export const door = (x, w, h, col, { frame = C.woodDark } = {}) => (P) => {
  const f = w * 0.1;
  P.layer((g) => g.fillRect(x - w / 2 - f, -1, w + 2 * f, h + f + 1), frame, { lip: 0.7, depth: 0.8 });
  P.layer((g) => { g.fillRect(x - w / 2, -1, w / 2 - f * 0.2, h + 1); g.fillRect(x + f * 0.2, -1, w / 2 - f * 0.2, h + 1); }, col, { lip: 0.8, depth: 0.6 });
  P.draw((g) => {
    g.strokeStyle = rgba(shade(col, -0.5), 0.6); g.lineWidth = w * 0.03;
    for (const s of [-1, 1]) for (const [a, b] of [[0.1, 0.42], [0.52, 0.9]]) g.strokeRect(x + s * w * 0.26 - w * 0.15, h * a, w * 0.3, h * (b - a));
    g.fillStyle = C.chest; g.beginPath(); g.arc(x - w * 0.07, h * 0.47, w * 0.04, 0, 7); g.fill();
  });
};

/** A window with iron bars, a sill and open shutters. x is its middle, y its lower edge. */
export const windowAt = (x, y, w, h, { frame = C.woodDark, shutter = C.teal, dark = '#3a3550' } = {}) => (P) => {
  const f = w * 0.1;
  if (shutter) P.layer((g) => { g.fillRect(x - w / 2 - f - w * 0.42, y - f * 0.5, w * 0.4, h + f); g.fillRect(x + w / 2 + f + w * 0.02, y - f * 0.5, w * 0.4, h + f); }, shutter, { lip: 0.8, depth: 0.6 });
  P.layer((g) => g.fillRect(x - w / 2 - f, y - f, w + 2 * f, h + 2 * f), frame, { lip: 0.8, depth: 0.7 });
  P.draw((g) => {
    g.fillStyle = dark; g.fillRect(x - w / 2, y, w, h);
    g.strokeStyle = rgba(C.tin, 0.9); g.lineWidth = w * 0.04;
    rule(g, x - w / 2, y, x + w / 2, y + h, 4, { vertical: true });
    if (!shutter) return;
    g.strokeStyle = rgba(shade(shutter, -0.45), 0.6); g.lineWidth = w * 0.025;
    for (const sx of [x - w / 2 - f - w * 0.22, x + w / 2 + f + w * 0.22]) rule(g, sx - w * 0.14, y, sx + w * 0.14, y + h, 5);
  });
  P.layer((g) => g.fillRect(x - w / 2 - f * 1.6, y - f * 1.9, w + f * 3.2, f), shade(frame, 0.25), { lip: 0.7, depth: 0.5 });
};

/** A painted band across a wall, from y0 to y1. */
export const band = (y0, y1, col) => (P) => P.layer((g) => g.fillRect(P.box.x0 - 1, y0, P.box.w + 2, y1 - y0), col, { lip: 0.7, depth: 0.6 });

/** A board on a wall: a cut rectangle with a border. `art(g, x, y, w, h)` prints on it. */
export const board = (x, y, w, h, col, art = null, { border = shade(col, -0.35) } = {}) => (P) => {
  P.layer((g) => g.fillRect(x - w / 2, y, w, h), border, { lip: 0.8, depth: 0.9 });
  P.layer((g) => g.fillRect(x - w / 2 + h * 0.08, y + h * 0.08, w - h * 0.16, h * 0.84), col, { lip: 0.5, depth: 0.4, shadow: 0.5 });
  if (art) P.draw((g) => art(g, x - w / 2 + h * 0.14, y + h * 0.14, w - h * 0.28, h * 0.72));
};

/** Mangalore tiles on a roof slope: scalloped rows and a ridge strip. */
export const tiles = (col, rows = 5) => (P) => {
  const { box } = P;
  P.gradient(shade(col, 0.08), shade(col, -0.1), 0); P.felt(0.8);
  P2.scallopTiles(P, box, { color: col, rows });
  P.layer((g) => g.fillRect(box.x0 - 1, box.y1 - box.h * 0.09, box.w + 2, box.h * 0.09 + 1), shade(col, -0.3), { rim: 0.8 });
  P.innerShade(shade(col, -0.6), { alpha: 0.25, blurPx: 8 });
};

/** Corrugated tin: ribs down the slope, a rust patch, a row of rivets. */
export const tin = (col = C.tin) => (P) => {
  const { box } = P, n = Math.round(box.w / 0.32);
  P.gradient(shade(col, 0.12), shade(col, -0.12), 0.3); P.felt(0.6);
  P.draw((g) => {
    g.lineWidth = box.w / n * 0.34;
    g.strokeStyle = rgba(shade(col, -0.45), 0.4); rule(g, box.x0, box.y0, box.x1, box.y1, n, { vertical: true, from: 0, to: n });
    g.strokeStyle = rgba('#fff8e8', 0.35); rule(g, box.x0 + box.w / n * 0.4, box.y0, box.x1 + box.w / n * 0.4, box.y1, n, { vertical: true, from: 0, to: n });
  });
  P.marks('dab', { color: C.brick, alpha: 0.22, size: 0.16, density: 0.12 });
  P.marks('rivet', { color: shade(col, -0.5), alpha: 0.7, size: 0.1, region: { ...box, y0: box.y1 - box.h * 0.16 } });
  P.innerShade(shade(col, -0.6), { alpha: 0.3, blurPx: 8 });
};

/** A flat cement roof: a parapet line, water stains, a patch of repair. */
export const slab = (col = '#d9cfbb') => (P) => {
  const { box } = P, m = Math.min(box.w, box.h) * 0.07;
  P.gradient(shade(col, 0.06), shade(col, -0.08), 0.6); P.felt(1);
  P.marks('dab', { color: shade(col, -0.35), alpha: 0.14, size: 0.14, density: 0.3 });
  P.layer((g) => { g.fillRect(box.x0, box.y0, box.w, m); g.fillRect(box.x0, box.y1 - m, box.w, m); g.fillRect(box.x0, box.y0, m, box.h); g.fillRect(box.x1 - m, box.y0, m, box.h); }, shade(col, -0.16), { lip: 0.8, depth: 0.8 });
  P.innerShade(shade(col, -0.6), { alpha: 0.25, blurPx: 8 });
};

/** Planks of wood. */
export const wood = (col = C.wood, { planks = 4, vertical = false } = {}) => (P) => {
  const { box } = P;
  P.gradient(shade(col, 0.1), shade(col, -0.12), 0.5); P.felt(0.7);
  P.draw((g) => { g.strokeStyle = rgba(shade(col, -0.5), 0.55); g.lineWidth = 0.03; rule(g, box.x0, box.y0, box.x1, box.y1, planks, { vertical }); });
  P.marks('tick', { color: shade(col, -0.4), alpha: 0.3, size: 0.06, density: 0.5 });
  P.innerShade(shade(col, -0.6), { alpha: 0.3, blurPx: 8 });
};

/** One flat colour of card with a little life in it, for small plain parts. */
export const plain = (col, { speckle = true } = {}) => (P) => {
  P.gradient(shade(col, 0.08), shade(col, -0.1), 0.4); P.felt(0.8);
  if (speckle) P.marks('dot', { color: shade(col, -0.3), alpha: 0.3, size: 0.04, density: 0.4 });
  P.innerShade(shade(col, -0.6), { alpha: 0.3, blurPx: 8 });
};

/** Stripes for an awning or a cloth, from the wall down. */
export const stripes = (a, b, n = 7) => (P) => {
  const { box } = P;
  P.fill(a); P.felt(0.7);
  P.layer((g) => { for (let i = 0; i < n; i += 2) g.fillRect(box.x0 + box.w * i / n, box.y0 - 1, box.w / n, box.h + 2); }, b, { lip: 0.6, depth: 0.5 });
  P.layer((g) => { const s = box.w / (n * 2); for (let i = 0; i <= n * 2; i++) { g.beginPath(); g.arc(box.x0 + i * s, box.y0, s * 0.62, 0, Math.PI); g.fill(); } }, shade(a, -0.12), { lip: 0.6, depth: 0.5 });
  P.innerShade(shade(b, -0.6), { alpha: 0.28, blurPx: 8 });
};

/** A sheet of office paper: a coloured head, ruled lines, a stamp. `kind` changes the head and the marks. */
export const sheet = (kind = 'bill') => (P) => {
  const { box } = P, head = { bill: C.saffron, form: C.neeli, list: C.leaf, note: C.marigold }[kind] ?? C.saffron;
  P.fill(C.paperWhite); P.felt(0.5);
  P.layer((g) => g.fillRect(box.x0 - 1, box.y1 - box.h * 0.2, box.w + 2, box.h), head, { lip: 0.6, depth: 0.5 });
  P.draw((g) => {
    g.strokeStyle = rgba(C.inkSoft, 0.55); g.lineWidth = box.h * 0.035; g.lineCap = 'round';
    for (let i = 0; i < 4; i++) { const y = box.y0 + box.h * (0.16 + i * 0.15); g.beginPath(); g.moveTo(box.x0 + box.w * 0.12, y); g.lineTo(box.x0 + box.w * (i % 2 ? 0.66 : 0.86), y); g.stroke(); }
  });
  if (kind === 'bill') P.layer((g) => { g.beginPath(); g.arc(box.x1 - box.w * 0.22, box.y0 + box.h * 0.2, box.w * 0.11, 0, 7); g.fill(); }, rgba(C.postRed, 0.75), { lip: 0.3, shadow: 0.4, depth: 0.4 });
  P.innerShade(C.umber, { alpha: 0.2, blurPx: 6 });
};

/** An envelope seen from the back: the flap as a cut layer, a saffron seal. */
export const envelope = (col = C.paperWhite) => (P) => {
  const { box } = P, cx = (box.x0 + box.x1) / 2;
  P.gradient(shade(col, 0.04), shade(col, -0.06), 0.3); P.felt(0.5);
  P.draw((g) => { g.strokeStyle = rgba(C.kraft, 0.8); g.lineWidth = box.h * 0.02; g.beginPath(); g.moveTo(box.x0, box.y0); g.lineTo(cx, box.y0 + box.h * 0.5); g.lineTo(box.x1, box.y0); g.stroke(); });
  P.layer((g) => { g.beginPath(); g.moveTo(box.x0 - 0.1, box.y1 + 0.1); g.lineTo(cx, box.y0 + box.h * 0.4); g.lineTo(box.x1 + 0.1, box.y1 + 0.1); g.closePath(); g.fill(); }, shade(col, -0.05), { lip: 0.9, depth: 0.7 });
  P.layer((g) => { g.beginPath(); g.arc(cx, box.y0 + box.h * 0.44, box.h * 0.1, 0, 7); g.fill(); }, C.saffron, { lip: 0.6, depth: 0.5 });
  P.innerShade(C.umber, { alpha: 0.2, blurPx: 6 });
};

