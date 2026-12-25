// PAPER SPEC
// BRIEF    A pop-up paper town of errands for Dost, seen from above through a macro lens. One road, nine stops.
// SUBJECT  The Dost bird (the app's pixel bird, cut from card in layers) hops from stop to stop.
// STOCK    Warm cream card, 0.08 thick, quiet fibre. Every piece is a flat sheet on a hinge or a folded box.
// PALETTE  palette.js: pale warm ground, saffron and marigold lead, lime-washed walls, ink, the birds' colours.
// LIGHT    One warm key from the upper left, a soft fill from the front, shadows that leak amber.
// LENS     26 degrees, 47 degrees down, one sharp band in the middle, blur above and below.
// FORMAT   One fixed canvas behind a scrolling page. A narrow screen gets a wider lens and comes closer.
// GROUND   Printed sheets along the road, past every edge of the frame. The ground stays flat.
// MOTION   Pieces rise on their base creases when the camera comes near. The scroll position moves the camera.
// LIFE     Neem leaves, steam at the tea stall, butterflies at the marigolds. Small and slow.
// BANNED   Gloss, gradients as decoration, grey shadows, flags, religious buildings, maps, text that carries a fact.
//
// The stage: the renderer, the light and the lens of the papercraft kit (lib/, MIT, copied without changes).
import * as THREE from 'three';
import { paperTextures, paperMaterial, PAPER_LIGHT, paperLights, fitShadow, enableSoftShadows, PaperPost, hinge, makeCard } from '../lib/paperkit-3d.js';
import * as P2 from '../lib/paperkit-2d.js';
import { C } from './palette.js';

// The road runs along x in the town. The town is turned, so on the screen the road goes down and to the right.
export const ROAD_TURN = 40 * Math.PI / 180;
const PITCH = 47 * Math.PI / 180;
const TAN_V = Math.tan(13 * Math.PI / 180);
const TAN_H_MIN = 0.165;            // a narrow screen keeps this much of the town across
const GROUND = { z0: -42, z1: 36 }; // the printed ground, across the road

const LENS = {
  haze: '#e2d2ae', hazeStart: 26, hazeEnd: 70, hazeAmount: 0.3, focusBand: 0.3, ramp: 0.3, maxBlur: 16,
  tint: [1.03, 0.985, 0.98], saturation: 0.96, greenDesat: 0.3, exposure: 0.82, contrast: 1.18, vignette: 0.03, aoRadius: 1.2,
};

export function createStage(canvas, { phone = false } = {}) {
  const renderer = new THREE.WebGLRenderer({ canvas, antialias: false, powerPreference: 'high-performance' });
  renderer.shadowMap.enabled = true;
  renderer.shadowMap.type = THREE.BasicShadowMap;   // the kit's soft shadows read the raw depth
  renderer.shadowMap.autoUpdate = false;
  const scene = new THREE.Scene();
  scene.background = new THREE.Color(C.ground);
  const world = new THREE.Group();
  world.rotation.y = -ROAD_TURN;
  scene.add(world);
  world.updateMatrixWorld();

  const camera = new THREE.PerspectiveCamera(26, 1, 5, 400);
  const paper = paperTextures(renderer, { color: '#f7f0e2', seed: 4, unitsPerTile: 5, fibres: 1.5, mottle: 0.08, normalStrength: 3 });
  const lights = paperLights(scene, { fillIntensity: 0.8, ground: '#b8a07c', shadowExtent: 36, mapSize: phone ? 1024 : 2048, distance: 90 });
  PAPER_LIGHT.leak.value.set('#a0602c');
  enableSoftShadows(lights.key, { softness: 0.26, maxPenumbra: 1.4 });
  const post = new PaperPost(renderer, scene, camera, { ...LENS, taps: phone ? 24 : 40 });

  const ppu = phone ? 36 : 48;      // print pixels for one unit of card, close to what the screen shows
  const lean = P2.rng(7), turn = P2.rng(11);
  let seed = 1;

  /** Settings for a card, so that every card is the same stock. `soft` is for pieces that the lens always blurs. */
  const stock = ({ scale = 1, soft = false } = {}) => ({
    paper, thickness: 0.08, edgeWidth: 0.08 / scale, pxPerUnit: (soft ? ppu * 0.7 : ppu) / scale, effects: soft ? 0 : 1, seed: seed++,
  });
  const card = (pts, paint, opts = {}) => makeCard(pts, { ...stock(opts), paint, ...opts });

  /** A single card faces the camera, a little off, the way a hand puts it down. */
  const facing = () => ROAD_TURN + (turn() - 0.5) * 0.48;

  /**
   * Puts a card or a folded piece on a hinge on the page. It starts flat.
   * A nearer piece lies on top of the flat stack, so its fold line sits a hair higher and it rises first.
   */
  function popup(node, { x = 0, z = 0, y = 0, yaw = facing(), height = 3, scale = 1, level = false, parent = world, flat } = {}) {
    node.scale.setScalar(scale);
    const near = x * Math.sin(ROAD_TURN) + z * Math.cos(ROAD_TURN);
    const at = new THREE.Vector3(x, y + (parent === world ? 0.02 + ((near % 60) + 60) % 60 * 0.0006 : 0.01), z);
    const h = hinge(node, { at, yaw, open: 0, size: Math.min(1, height * scale / 12), rest: level ? 0 : (lean() - 0.5) * 0.07, ...(flat === undefined ? {} : { flat }) });
    h.order = -near / 5 + lean() * 0.4;
    h.x = x; h.z = z;
    parent.add(h.group);
    return h;
  }

  /**
   * Prints one sheet of ground between x0 and x1 on the road. `draw` gets the 2D tools:
   * blot (a blotch of colour), torn (a torn paper patch), line, and the maps X and Z from the town to the sheet.
   */
  function ground(x0, x1, draw) {
    const k = phone ? 16 : 26, w = x1 - x0, d = GROUND.z1 - GROUND.z0;
    const c = document.createElement('canvas');
    c.width = Math.round(w * k); c.height = Math.round(d * k);
    const g = c.getContext('2d'), rnd = P2.rng(20 + Math.round(x0));
    const X = (x) => (x - x0) * k, Z = (z) => (z - GROUND.z0) * k;
    g.fillStyle = C.ground; g.fillRect(0, 0, c.width, c.height);
    const trace = (pts) => { g.beginPath(); pts.forEach(([x, z], i) => (i ? g.lineTo(X(x), Z(z)) : g.moveTo(X(x), Z(z)))); };
    const blot = (x, z, r, col, a) => {
      const gr = g.createRadialGradient(X(x), Z(z), 0, X(x), Z(z), r * k);
      gr.addColorStop(0, P2.rgba(col, a * 0.6)); gr.addColorStop(0.78, P2.rgba(col, a)); gr.addColorStop(0.9, P2.rgba(P2.shade(col, -0.15), a * 1.2)); gr.addColorStop(1, P2.rgba(col, 0));
      g.fillStyle = gr; g.fillRect(X(x - r), Z(z - r), 2 * r * k, 2 * r * k);
    };
    // Torn paper has a jittered edge and a pale fibrous fringe. A smooth edge reads as a vector stroke.
    const torn = (pts, fill, fringe = 'rgba(255,248,230,0.7)') => {
      const out = [];
      pts.forEach(([ax, az], i) => {
        const [bx, bz] = pts[(i + 1) % pts.length], n = Math.max(1, Math.ceil(Math.hypot(bx - ax, bz - az) / 0.18));
        for (let j = 0; j < n; j++) { const t = j / n, e = (rnd() - 0.5) * 0.12 + Math.sin((ax + az + t * n * 0.18) * 1.7) * 0.05; out.push([ax + (bx - ax) * t + e, az + (bz - az) * t + e]); }
      });
      trace(out); g.closePath();
      g.fillStyle = fill; g.fill(); g.strokeStyle = fringe; g.lineWidth = 0.15 * k; g.stroke();
    };
    const line = (pts, width, col) => { g.strokeStyle = col; g.lineWidth = width * k; g.lineCap = g.lineJoin = 'round'; trace(pts); g.stroke(); };
    draw({ g, k, X, Z, rnd, blot, torn, line, x0, x1, ...GROUND });
    g.globalCompositeOperation = 'multiply'; g.fillStyle = g.createPattern(paper.sheet, 'repeat'); g.fillRect(0, 0, c.width, c.height);
    const map = new THREE.CanvasTexture(c);
    map.colorSpace = THREE.SRGBColorSpace; map.anisotropy = renderer.capabilities.getMaxAnisotropy();
    const mat = paperMaterial({ map, normalMap: paper.normalMap.clone(), normalScale: 0.9 });
    mat.normalMap.repeat.set(w / 5, d / 5); mat.normalMap.needsUpdate = true;
    const sheet = new THREE.Mesh(new THREE.PlaneGeometry(w, d), mat);
    sheet.rotation.x = -Math.PI / 2; sheet.position.set((x0 + x1) / 2, 0, (GROUND.z0 + GROUND.z1) / 2); sheet.receiveShadow = true;
    world.add(sheet);
  }

  /** Plain card under and past the printed sheets, so no frame shows an edge of the world. */
  function tabletop() {
    const map = paper.map.clone(); map.repeat.set(160, 160); map.needsUpdate = true;
    const far = new THREE.Mesh(new THREE.PlaneGeometry(800, 800), paperMaterial({ color: C.ground, map }));
    far.rotation.x = -Math.PI / 2; far.position.y = -0.03; far.receiveShadow = true;
    scene.add(far);
  }
  tabletop();

  const lens = { tall: 1, w: 1, h: 1 };
  let budget = phone ? 1.2e6 : 2.6e6;   // device pixels for the drawing: the lens blurs most of the frame anyway

  function resize(w = lens.w, h = lens.h) {
    lens.w = w; lens.h = h;
    const t = Math.max(TAN_V, TAN_H_MIN / (w / h));
    lens.tall = t / TAN_V;
    renderer.setPixelRatio(Math.min(devicePixelRatio, 2, Math.sqrt(budget / (w * h))));
    renderer.setSize(w, h, false);
    camera.fov = THREE.MathUtils.radToDeg(2 * Math.atan(t)); camera.aspect = w / h; camera.updateProjectionMatrix();
    post.setSize(w, h); post.bandScale = 1 / lens.tall;
  }

  /** A slow machine gets fewer pixels. Returns false when there is nothing left to take away. */
  function lighter() {
    if (budget < 0.6e6) return false;
    budget *= 0.7; resize();
    return true;
  }

  const toWorld = (x, z, y = 0) => world.localToWorld(new THREE.Vector3(x, y, z));
  const aim = new THREE.Vector3(), shadowAt = new THREE.Vector3(1e9, 0, 0), shadowMid = new THREE.Vector3();

  /** Puts the camera `dist` away from a point of the town (in the world's frame), looking down at it. */
  function look(target, dist) {
    aim.copy(target);
    camera.position.set(aim.x, aim.y + Math.sin(PITCH) * dist, aim.z + Math.cos(PITCH) * dist);
    camera.lookAt(aim); camera.updateMatrixWorld();
    // The shadow box follows in steps. A box that moves every frame makes the soft edges crawl.
    // The frame shows more ground behind the target than in front of it, so the box sits a little further back.
    if (shadowAt.distanceTo(aim) > 4) { shadowAt.copy(aim); fitShadow(lights, shadowMid.copy(aim).setZ(aim.z - 4)); }
  }

  /** Where on the ground the frame shows the screen point (sx, sy), from -1 to 1, as an offset from the camera's target. */
  const ray = new THREE.Raycaster(), floor = new THREE.Plane(new THREE.Vector3(0, 1, 0), 0);
  function offsetAt(sx, sy) {
    ray.setFromCamera({ x: sx, y: sy }, camera);
    const p = ray.ray.intersectPlane(floor, new THREE.Vector3());
    return p ? p.sub(aim).setY(0) : new THREE.Vector3();
  }

  function render(time) {
    renderer.shadowMap.needsUpdate = true;
    post.render(time);
  }

  return { renderer, scene, world, camera, paper, post, lens, card, stock, popup, ground, facing, toWorld, look, offsetAt, resize, lighter, render };
}
