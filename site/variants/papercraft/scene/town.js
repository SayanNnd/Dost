// The town: one road and the stops along it. Each stop has a patch of printed ground (court),
// pieces that fold up (build), the point that the camera frames (focus) and the place of the bird (perch).
import * as P2 from '../lib/paperkit-2d.js';
import { boxFold, platform } from '../lib/paperkit-3d.js';
import { C } from './palette.js';
import * as PR from './prints.js';
import * as props from './props.js';

export const STEP = 26;   // from one stop to the next, along the road
// Two sines of different length: one sine alone reads as a ruler with a wobble.
export const roadZ = (x) => 2.0 * Math.sin(x * 0.07 + 0.4) + 1.2 * Math.sin(x * 0.16 + 1.9);

const { shade, rgba } = P2;
const SHEETS = [[-42, 39], [39, 91], [91, 143], [143, 195], [195, 250]];   // the ground is printed in sheets, cut between two stops
const span = (a, b, step) => Array.from({ length: Math.floor((b - a) / step) + 1 }, (_, i) => a + i * step);

/** A patch of floor in front of a stop: torn paper in a pale tone of `col`, x and z are offsets from the stop. */
function patch({ torn }, X, [x0, x1], [z0, z1], col, alpha = 0.5) {
  const pts = [...span(x0, x1, 1).map((x) => [X + x, roadZ(X + x) + z0]), ...span(x0, x1, 1).reverse().map((x) => [X + x, roadZ(X + x) + z1])];
  torn(pts, rgba(col, alpha));
}

/** A sheet of paper printed on the ground, with a short shadow: it reads as paper that lies there. */
function looseSheet({ g, X, Z, k }, x, z, turn, head) {
  g.save(); g.translate(X(x), Z(z)); g.rotate(turn);
  g.fillStyle = rgba(C.umber, 0.22); g.fillRect(-0.72 * k, -0.5 * k, 1.5 * k, 1.1 * k);
  g.fillStyle = C.paperWhite; g.fillRect(-0.78 * k, -0.56 * k, 1.5 * k, 1.1 * k);
  g.fillStyle = head; g.fillRect(-0.78 * k, -0.56 * k, 1.5 * k, 0.22 * k);
  g.fillStyle = rgba(C.inkSoft, 0.45); for (let i = 0; i < 3; i++) g.fillRect(-0.62 * k, (-0.18 + i * 0.22) * k, (1.1 - i * 0.25) * k, 0.05 * k);
  g.restore();
}

// ---- stop 0: home. A desk with a pile of small tasks. ----------------------------------------------------------
const home = (X) => {
  const z = roadZ(X), desk = { x: X + 3.2, z: z - 6.6, yaw: 0.5, w: 4.2, d: 2.3, h: 1.45 };
  // A point on the desk's top, from offsets across (u) and to the back (v) of the desk.
  const onDesk = (u, v, y = 0) => [desk.x + u * Math.cos(desk.yaw) - v * Math.sin(desk.yaw), desk.h + y, desk.z - u * Math.sin(desk.yaw) - v * Math.cos(desk.yaw)];
  return {
    name: 'home', x: X, focus: [X + 2.4, 1.4, z - 7], perch: onDesk(-0.5, 1.1, 0.5),
    court(t) {
      patch(t, X, [-9, 10], [-13.5, -3.2], C.oxide, 0.38);
      for (const [x, dz, a, head] of [[7.4, -4.2, 0.5, C.saffron], [9.2, -5.6, -0.3, C.neeli], [6.2, -2.9, 1.2, C.leaf], [0.2, -3.8, -0.7, C.marigold], [-2.4, -4.6, 0.2, C.saffron]]) looseSheet(t, X + x, z + dz, a, head);
    },
    build({ put, stage }) {
      const s = stage.stock(), wallCol = C.wallWhite;
      const house = boxFold({
        w: 7.6, d: 4.6, wallH: 3.7, roofH: 2.3, overhang: 0.32, paper: s.paper, seed: s.seed, print: { pxPerUnit: s.pxPerUnit },
        paints: {
          front: PR.wall(wallCol, [PR.door(-1.6, 1.5, 2.6, C.teal), PR.windowAt(1.7, 1.5, 1.3, 1.3, { shutter: C.saffron })], { dado: C.marigold }),
          gable: PR.wall(wallCol, [], { dado: C.marigold }),
          roof: PR.tiles(C.terracotta, 5),
        },
      });
      put(house, { x: X - 2.2, z: z - 12.4, yaw: 0.22, height: 6 });

      const legs = P2.fromDrawing((g) => { PR.D.rect(g, -desk.w / 2, desk.h - 0.42, desk.w, 0.42); PR.D.rect(g, -desk.w / 2, 0, 0.26, desk.h); PR.D.rect(g, desk.w / 2 - 0.26, 0, 0.26, desk.h); }, { w: desk.w + 0.2, h: desk.h + 0.1, name: 'desk front' });
      const table = platform({
        w: desk.w, d: desk.d, h: desk.h, paper: s.paper, seed: s.seed + 40, print: { pxPerUnit: s.pxPerUnit },
        facePts: legs, supportPts: legs.map(([x, y]) => [x * 0.92, y - desk.h]),
        paints: { face: PR.wood(C.wood, { planks: 1 }), deck: PR.wood(C.woodLight, { planks: 5, vertical: true }), support: PR.wood(C.woodDark, { planks: 1 }) },
      });
      put(table, { x: desk.x, z: desk.z, yaw: desk.yaw, height: desk.h, level: true });
      pile(stage, table.userData.deck, desk);

      put(stage.card(...props.stool()), { x: X + 1.2, z: z - 4.6, height: 1 });
      put(stage.card(...props.marigoldPot()), { x: X - 5.2, z: z - 8.2, height: 2 });
      put(stage.card(...props.tinPlant()), { x: X + 7.6, z: z - 9.4, height: 2.4 });
      put(stage.card(...props.marigoldPot()), { x: X + 1.4, z: z - 9.6, height: 2, scale: 0.8 });
      put(stage.card(...props.cycle()), { x: X - 6.4, z: z - 5.2, height: 2.4, yaw: 0.35 });
    },
  };
};

/** The pile of small tasks on the desk: sheets that lie flat, each one turned a little. */
function pile(stage, deck, desk) {
  const r = P2.rng(5), kinds = ['form', 'list', 'bill', 'note', 'form', 'bill'];
  kinds.forEach((kind, i) => {
    const page = stage.card(P2.shape.rect(1.5, 1.1), PR.sheet(kind), { thickness: 0.07, folds: [], contact: { amount: 0 } });
    page.rotation.set(-Math.PI / 2, 0, (r() - 0.5) * 0.7);
    page.position.set(-0.5 + (r() - 0.5) * 0.25, 0.04 + i * 0.075, -desk.d / 2 + 0.5 + (r() - 0.5) * 0.2);
    deck.add(page);
  });
  const letter = stage.card(P2.shape.rect(1.3, 0.8), PR.envelope(), { thickness: 0.06, folds: [], contact: { amount: 0 } });
  letter.rotation.set(-Math.PI / 2, 0, -0.5);
  letter.position.set(1.15, 0.04, -desk.d / 2 + 0.3);
  deck.add(letter);
}

/** The washes and the road, the same on every sheet: they come from the town, not from the sheet. */
function paintGround(t, stops) {
  const { g, k, X, Z, blot, torn, line, x0, x1 } = t;
  const r = P2.rng(77), cols = [C.dust, C.dust, C.dustWarm, C.dustCool];
  for (const [n, r0, r1, a] of [[60, 7, 17, 0.3], [240, 2, 6, 0.2], [800, 0.4, 1.4, 0.12]]) for (let i = 0; i < n; i++) {
    const x = -50 + r() * 310, z = t.z0 + r() * (t.z1 - t.z0), rad = r0 + r() * (r1 - r0), col = cols[Math.floor(r() * cols.length)];
    if (x + rad > x0 && x - rad < x1) blot(x, z, rad, col, a);
  }
  for (const s of stops) if (s.x > x0 - 20 && s.x < x1 + 20) s.court?.(t);
  const xs = span(x0 - 2, x1 + 2, 0.5), edge = (off) => xs.map((x) => [x, roadZ(x) + off]);
  torn([...edge(-3.2), ...edge(3.2).reverse()], rgba(C.roadEdge, 0.45), 'rgba(0,0,0,0)');
  torn([...edge(-2.6), ...edge(2.6).reverse()], C.road);
  for (const off of [-0.9, 0.8]) line(edge(off).map(([x, z]) => [x, z + Math.sin(x * 0.9) * 0.08]), 0.16, rgba(C.roadEdge, 0.28));   // tyre tracks
  for (let x = Math.ceil(x0 / 0.25) * 0.25; x < x1; x += 0.25) {   // grit on the road: a bare strip reads as a gap in the print
    const z = roadZ(x) + (r() - 0.5) * 4.6, rad = (0.04 + r() * 0.05) * k;
    g.fillStyle = r() < 0.6 ? rgba(shade(C.road, -0.3), 0.5) : rgba('#fff6e2', 0.7);
    g.beginPath(); g.ellipse(X(x), Z(z), rad * 1.3, rad, r() * 3, 0, 7); g.fill();
  }
}

export function createTown(stage) {
  const stops = [home].map((make, i) => ({ ...make(i * STEP), hinges: [], built: false }));
  const printed = SHEETS.map(() => false);

  /** Prints the sheets of ground that the camera can see from x on the road. */
  function ground(x) {
    SHEETS.forEach(([a, b], i) => {
      if (printed[i] || x < a - 45 || x > b + 45) return;
      printed[i] = true;
      stage.ground(a, b, (t) => paintGround(t, stops));
    });
  }

  /** Builds the pieces of one stop. They lie flat until the stop rises. */
  function build(stop) {
    if (stop.built) return;
    stop.built = true;
    const put = (node, opts) => { const h = stage.popup(node, opts); stop.hinges.push(h); return h; };
    stop.build({ put, stage });
    stop.hinges.sort((a, b) => a.order - b.order);
  }

  return { stops, ground, build };
}
