// Small pieces of street life. Each one is a drawing that is cut and printed in one go:
// every fill is its own layer of paper, a 'print' ink is a flat detail. Each returns [outline, print].
import * as P2 from '../lib/paperkit-2d.js';
import { C } from './palette.js';
import { D } from './prints.js';

const { shade } = P2;
const piece = (w, h, name, draw) => P2.drawnPiece(draw, { w, h, name });

/** Card between the bars of a frame takes the colour of the ground, so the gaps read as open. */
const onGround = ([pts, paint]) => [pts, (P) => { P.fill(C.ground); paint(P); }];

/** A line as a thin cut strip, so that it is part of the outline. */
function bar(g, x0, y0, x1, y1, t) {
  const a = Math.atan2(y1 - y0, x1 - x0), dx = Math.sin(a) * t / 2, dy = -Math.cos(a) * t / 2;
  D.poly(g, [[x0 + dx, y0 + dy], [x1 + dx, y1 + dy], [x1 - dx, y1 - dy], [x0 - dx, y0 - dy]]);
}

/** Marigolds in a clay pot. */
export const marigoldPot = () => piece(1.7, 2.0, 'marigold pot', (g, ink) => {
  g.fillStyle = ink(C.tulsi); D.ell(g, 0, 1.15, 0.62, 0.5); D.ell(g, -0.36, 0.95, 0.34, 0.3); D.ell(g, 0.38, 1.0, 0.36, 0.32);
  g.fillStyle = ink(C.terracotta); D.poly(g, [[-0.42, 0.62], [0.42, 0.62], [0.3, 0], [-0.3, 0]]);
  g.fillStyle = ink(shade(C.terracotta, 0.2)); D.rect(g, -0.47, 0.56, 0.94, 0.14, 0.04);
  for (const [x, y, s] of [[-0.3, 1.25, 0.2], [0.1, 1.52, 0.22], [0.42, 1.2, 0.18], [-0.02, 1.04, 0.17]]) {
    g.fillStyle = ink(C.marigold); D.ell(g, x, y, s, s * 0.92);
    g.fillStyle = ink(C.saffron, 'print'); D.ell(g, x, y, s * 0.5, s * 0.45);
  }
});

/** A leafy plant in a painted tin. */
export const tinPlant = () => piece(1.6, 2.4, 'tin plant', (g, ink) => {
  g.fillStyle = ink(C.neemDark);
  for (const [a, l] of [[-0.9, 1.0], [-0.4, 1.3], [0.1, 1.5], [0.55, 1.25], [1.0, 0.95]]) P2.fillLeaf(g, 0, 0.7, l, Math.PI / 2 - a, 0.26);
  g.fillStyle = ink(C.neemLight);
  for (const [a, l] of [[-0.65, 0.9], [0.3, 1.05]]) P2.fillLeaf(g, 0, 0.7, l, Math.PI / 2 - a, 0.2);
  g.fillStyle = ink(C.teal); D.rect(g, -0.36, 0, 0.72, 0.78, 0.04);
  g.fillStyle = ink(C.chest, 'print'); D.rect(g, -0.36, 0.3, 0.72, 0.16);
});

/** A cane stool. */
export const stool = () => piece(1.3, 1.1, 'stool', (g, ink) => {
  g.fillStyle = ink(C.woodLight); D.poly(g, [[-0.48, 0], [0.48, 0], [0.3, 0.45], [0.46, 0.9], [-0.46, 0.9], [-0.3, 0.45]]);
  g.fillStyle = ink(shade(C.woodLight, 0.2)); D.rect(g, -0.52, 0.84, 1.04, 0.14, 0.05);
  g.fillStyle = ink(C.wood, 'print'); for (const y of [0.12, 0.3, 0.45, 0.6, 0.74]) D.rect(g, -0.44, y, 0.88, 0.03);
});

/** The black roadster cycle with a carrier, on its stand. The wheels are card discs with printed spokes. */
export const cycle = () => onGround(piece(4.0, 2.5, 'cycle', (g, ink) => {
  const R = 0.72, ax = -1.05, bx = 1.05, y = R;
  for (const x of [ax, bx]) {
    g.fillStyle = ink(C.ink); D.ell(g, x, y, R, R);
    g.fillStyle = ink('#e8dec6'); D.ell(g, x, y, R - 0.12, R - 0.12);
    g.fillStyle = ink(C.inkSoft, 'print');
    for (let i = 0; i < 6; i++) { const a = i * Math.PI / 6; bar(g, x - Math.cos(a) * (R - 0.14), y - Math.sin(a) * (R - 0.14), x + Math.cos(a) * (R - 0.14), y + Math.sin(a) * (R - 0.14), 0.03); }
    D.ell(g, x, y, 0.1, 0.1);
  }
  g.fillStyle = ink(C.ink);
  bar(g, ax, y, -0.25, 1.55, 0.11); bar(g, -0.25, 1.55, 0.72, 1.6, 0.11); bar(g, 0.72, 1.6, bx, y, 0.11);   // seat stay, top tube, fork
  bar(g, -0.25, 1.55, 0.1, y - 0.05, 0.11); bar(g, 0.1, y - 0.05, 0.72, 1.6, 0.11); bar(g, ax, y, 0.1, y - 0.05, 0.1);
  bar(g, 0.72, 1.6, 0.62, 1.98, 0.1); bar(g, 0.3, 2.02, 0.86, 1.94, 0.1);                                   // handlebar
  bar(g, -0.25, 1.55, -0.32, 1.82, 0.1); D.rect(g, -0.66, 1.78, 0.62, 0.16, 0.07);                         // seat
  D.rect(g, -1.7, 1.42, 0.85, 0.08); bar(g, -1.6, 1.42, ax, y, 0.07);                                       // carrier
  g.fillStyle = ink(C.saffron); D.rect(g, -1.62, 1.5, 0.6, 0.3, 0.05);                                      // a parcel on the carrier
  g.fillStyle = ink(C.tin, 'print'); D.ell(g, 0.1, y - 0.05, 0.16, 0.16);
}));

/** A sheet of paper that lies on the ground or on a desk. */
export const paperRect = (w = 1.5, h = 1.1) => P2.shape.rect(w, h);
