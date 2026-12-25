import { ClothDrop } from "./cloth-drop";
import { Dither } from "./dither";

/**
 * card-stack-engine.js — a deck of cards, each one a sheet of fabric.
 *
 * Take hold of the top card and it lifts where your finger is: that point
 * comes up off the deck and the rest of the cloth drags along the table behind
 * it, trailing round to follow and rucking up where it bunches. Let go slowly
 * and it slides back flat. Flick it (or pull it far enough) and it's thrown:
 * the point you held leads, the cloth streams out behind it and flaps as it
 * goes, while the next card rises into its place and the thrown one tucks in
 * at the back. prev() throws the back card in again: it flies in over the
 * deck, flapping, and lands flat on top.
 *
 * Each card's cloth is a small position-based (Verlet) sheet drawn in WebGL,
 * textured with the browser's own rendering of the card (its real HTML and
 * CSS, through an SVG foreignObject, as ClothDrop does), so the text on the
 * cloth is the text on the page. Fold light is the library's Bayer dither.
 * At rest a sheet is exactly flat and hands back to the live card.
 *
 * Markup:
 *   root     .cst, focusable; its direct .cst__card children are the cards
 *   canvas   .cst__canvas inside root (positioned by the engine)
 * Options: onIndexChange(i), index (the card on top at the start).
 */

const clamp = (v, a, b) => (v < a ? a : v > b ? b : v);
const smooth = x => { x = clamp(x, 0, 1); return x * x * (3 - 2 * x); };
const NODRAG = "button, a, input, textarea, select, label, summary, [contenteditable], [data-no-drag]";

/** One card's cloth. Positions are in the deck's coordinates (px); z is height off the table. */
class Sheet {
  static NX = 17;
  static NY = 21;
  static ITERS = 10;

  constructor(card, box, tex) {
    const { NX, NY } = Sheet, n = NX * NY;
    Object.assign(this, { card, box, tex, n });
    this.p = new Float32Array(n * 3);
    this.o = new Float32Array(n * 3);
    this.r = new Float32Array(n * 2);
    this.w = new Float32Array(n).fill(1);
    for (let j = 0; j < NY; j++)
      for (let i = 0; i < NX; i++) {
        const k = j * NX + i, x = box.x + (i / (NX - 1)) * box.w, y = box.y + (j / (NY - 1)) * box.h;
        this.r[2 * k] = x; this.r[2 * k + 1] = y;
        this.p[3 * k] = x; this.p[3 * k + 1] = y;
      }
    this.o.set(this.p);
    // structural, shear, and a softer bend across two cells (it creases, but rounded)
    const A = [], B = [], K = [];
    const add = (a, b, k) => { A.push(a); B.push(b); K.push(k); };
    for (let j = 0; j < NY; j++)
      for (let i = 0; i < NX; i++) {
        const k = j * NX + i;
        if (i < NX - 1) add(k, k + 1, 1);
        if (j < NY - 1) add(k, k + NX, 1);
        if (i < NX - 1 && j < NY - 1) { add(k, k + NX + 1, 0.8); add(k + 1, k + NX, 0.8); }
        if (i < NX - 2) add(k, k + 2, 0.32);
        if (j < NY - 2) add(k, k + 2 * NX, 0.32);
      }
    this.ca = Uint16Array.from(A); this.cb = Uint16Array.from(B); this.ck = Float32Array.from(K);
    this.cl = new Float32Array(A.length);
    for (let c = 0; c < A.length; c++) {
      const a = A[c], b = B[c];
      this.cl[c] = Math.hypot(this.r[2 * a] - this.r[2 * b], this.r[2 * a + 1] - this.r[2 * b + 1]);
    }
    this.mode = "hold";   // hold | fly | home
    this.t = 0;           // seconds in this mode
    this.alpha = 1;
    this.grip = null;
    this.diag = Math.hypot(box.w, box.h);
  }

  /** Take hold at (x, y): the nearest particle, and a soft ring round it. */
  hold(x, y) {
    const { NX, NY } = Sheet, { r, p } = this;
    let core = 0, best = Infinity;
    for (let k = 0; k < this.n; k++) {
      const d = (p[3 * k] - x) ** 2 + (p[3 * k + 1] - y) ** 2;
      if (d < best) { best = d; core = k; }
    }
    const ci = core % NX, cj = (core / NX) | 0, ring = [];
    for (let dj = -2; dj <= 2; dj++)
      for (let di = -2; di <= 2; di++) {
        const i = ci + di, j = cj + dj, d = Math.hypot(di, dj);
        if ((!di && !dj) || i < 0 || j < 0 || i >= NX || j >= NY || d > 2.3) continue;
        const k = j * NX + i;
        ring.push([k, r[2 * k] - r[2 * core], r[2 * k + 1] - r[2 * core + 1], 0.55 * (1 - d / 2.8), d]);
      }
    this.w[core] = 0;
    this.mode = "hold"; this.t = 0; this.lead = null;
    // the finger's offset from the particle it took, kept, so the cloth doesn't jump to it
    this.grip = { core, ring, dx: p[3 * core] - x, dy: p[3 * core + 1] - y, x: p[3 * core], y: p[3 * core + 1], z: p[3 * core + 2], lift: 0, vx: 0, vy: 0 };
  }

  release() {
    if (this.grip) this.w[this.grip.core] = 1;
    this.grip = null;
  }

  #pins() {
    const g = this.grip;
    if (!g) return;
    const { p } = this, c3 = 3 * g.core;
    p[c3] = g.x; p[c3 + 1] = g.y; p[c3 + 2] = g.z;
    for (const [k, dx, dy, wt, d] of g.ring) {
      const k3 = 3 * k;
      p[k3] += (g.x + dx - p[k3]) * wt;
      p[k3 + 1] += (g.y + dy - p[k3 + 1]) * wt;
      p[k3 + 2] += (g.z * (1 - 0.16 * d) - p[k3 + 2]) * wt;
    }
  }

  step(h, opt) {
    const { p, o, r, w, n } = this;
    const fly = this.mode === "fly", home = this.mode === "home", hold = this.mode === "hold";
    const G = fly ? 0 : 2400;
    const damp = fly ? 0.997 : 0.99;
    const drag = fly ? 1 - 2.6 * h : 1;
    // home: a spring back to the card's flat place
    const hw = opt.homeW, hz = opt.homeZ;
    // the flap: a wave run back from the leading edge, bigger toward the tail
    const fa = opt.flap, g = this.grip, lead = opt.lead;
    for (let k = 0; k < n; k++) {
      const k3 = 3 * k;
      if (w[k] === 0) { o[k3] = p[k3]; o[k3 + 1] = p[k3 + 1]; o[k3 + 2] = p[k3 + 2]; continue; }
      let vx = (p[k3] - o[k3]) * damp * drag, vy = (p[k3 + 1] - o[k3 + 1]) * damp * drag, vz = (p[k3 + 2] - o[k3 + 2]) * damp;
      let ax = 0, ay = 0, az = -G;
      if (home) {
        ax += hw * hw * (r[2 * k] - p[k3]) - 2 * hz * hw * (vx / h);
        ay += hw * hw * (r[2 * k + 1] - p[k3 + 1]) - 2 * hz * hw * (vy / h);
        az += hw * hw * -p[k3 + 2] - 2 * hz * hw * (vz / h);
      }
      if (fa) {
        let s;
        if (g) s = Math.hypot(p[k3] - g.x, p[k3 + 1] - g.y) / this.diag;
        else s = clamp(0.5 - ((r[2 * k] - opt.cx) * lead[0] + (r[2 * k + 1] - opt.cy) * lead[1]) / this.diag, 0, 1);
        az += fa * s * Math.sin(s * 7.5 - this.t * 24);
      }
      o[k3] = p[k3]; o[k3 + 1] = p[k3 + 1]; o[k3 + 2] = p[k3 + 2];
      p[k3] += vx + ax * h * h;
      p[k3 + 1] += vy + ay * h * h;
      p[k3 + 2] += vz + az * h * h;
      // the table: it can't go through, and cloth lying on it drags
      if (!fly && p[k3 + 2] < 0) {
        p[k3 + 2] = 0;
        if (hold) {
          o[k3] = p[k3] - (p[k3] - o[k3]) * 0.82;
          o[k3 + 1] = p[k3 + 1] - (p[k3 + 1] - o[k3 + 1]) * 0.82;
        }
      }
    }
    this.#pins();
    const { ca, cb, cl, ck } = this, m = ca.length;
    for (let it = 0; it < Sheet.ITERS; it++) {
      for (let c = 0; c < m; c++) {
        const a = 3 * ca[c], b = 3 * cb[c], wa = w[ca[c]], wb = w[cb[c]], ws = wa + wb;
        if (!ws) continue;
        const dx = p[b] - p[a], dy = p[b + 1] - p[a + 1], dz = p[b + 2] - p[a + 2];
        const d = Math.sqrt(dx * dx + dy * dy + dz * dz) || 1e-6;
        let f = (d - cl[c]) / d;
        // the pairs two cells apart only push apart (they keep a fold round, not
        // sharp); pulled, they leave it to the weave
        if (ck[c] < 0.5 && f > 0) continue;
        f *= ck[c] / ws;
        p[a] += dx * f * wa; p[a + 1] += dy * f * wa; p[a + 2] += dz * f * wa;
        p[b] -= dx * f * wb; p[b + 1] -= dy * f * wb; p[b + 2] -= dz * f * wb;
      }
      this.#pins();
    }
    if (opt.shape) this.#shape(opt.shape);
    if (!fly) for (let k = 0; k < n; k++) if (p[3 * k + 2] < 0) p[3 * k + 2] = 0;
    this.t += h;
  }

  /** A gentle pull toward the card's own shape (moved and turned to fit), so it stays a card. */
  #shape(kk) {
    const { p, r, w, n } = this;
    let cx = 0, cy = 0, rx = 0, ry = 0;
    for (let k = 0; k < n; k++) { cx += p[3 * k]; cy += p[3 * k + 1]; rx += r[2 * k]; ry += r[2 * k + 1]; }
    cx /= n; cy /= n; rx /= n; ry /= n;
    let A = 0, B = 0;
    for (let k = 0; k < n; k++) {
      const qx = p[3 * k] - cx, qy = p[3 * k + 1] - cy, sx = r[2 * k] - rx, sy = r[2 * k + 1] - ry;
      A += sx * qx + sy * qy; B += sx * qy - sy * qx;
    }
    const a = Math.atan2(B, A), c = Math.cos(a), s = Math.sin(a);
    for (let k = 0; k < n; k++) {
      if (!w[k]) continue;
      const sx = r[2 * k] - rx, sy = r[2 * k + 1] - ry;
      p[3 * k] += (cx + c * sx - s * sy - p[3 * k]) * kk;
      p[3 * k + 1] += (cy + s * sx + c * sy - p[3 * k + 1]) * kk;
    }
  }

  /** How far from flat, and how fast it's still moving (px). */
  rest() {
    const { p, o, r, n } = this;
    let dev = 0, vel = 0;
    for (let k = 0; k < n; k++) {
      const k3 = 3 * k;
      dev = Math.max(dev, Math.abs(p[k3] - r[2 * k]), Math.abs(p[k3 + 1] - r[2 * k + 1]), p[k3 + 2]);
      vel = Math.max(vel, Math.abs(p[k3] - o[k3]) + Math.abs(p[k3 + 1] - o[k3 + 1]) + Math.abs(p[k3 + 2] - o[k3 + 2]));
    }
    return { dev, vel };
  }

  flatten() {
    for (let k = 0; k < this.n; k++) {
      this.p[3 * k] = this.r[2 * k]; this.p[3 * k + 1] = this.r[2 * k + 1]; this.p[3 * k + 2] = 0;
    }
    this.o.set(this.p);
  }
}

export class CardStack {
  static PEEK = 11;          // how far each card behind shows below the one in front, px
  static SHRINK = 0.045;     // and how much smaller it is
  static SHOW = 3;           // cards shown (the rest wait, hidden, at the back)
  static HZ = 120;
  static F = 900;            // perspective, px
  static PAD = 200;          // room round the deck for the cloth to move in, px
  static LIFT = 30;          // how high the held point comes up, px
  static FLING = 650;        // px/s: a flick faster than this throws it
  static FAR = 0.42;         // or dragged this share of its width
  static DITHER = 2;

  /**
   * @param {HTMLElement} root
   * @param {{ onIndexChange?: (index: number) => void, index?: number }} [options]
   */
  constructor(root, { onIndexChange, index = 0 } = {}) {
    this.root = root;
    this.onIndexChange = onIndexChange;
    this.cards = [...root.children].filter(c => c.classList.contains("cst__card"));
    this.canvas = root.querySelector(".cst__canvas");
    const n = this.cards.length;
    const i0 = n ? ((index % n) + n) % n : 0;
    this.order = this.cards.map((_, i) => (i0 + i) % n);
    this.sheets = [];
    this.domT = new Set();   // cards sliding off without cloth
    this.tex = new Map();       // card → { key, tex, uv } | { key, job }
    this.reduce = matchMedia("(prefers-reduced-motion: reduce)");
    this.raf = 0;
    this.frame = this.frame.bind(this);
    this.drag = null;

    this.#layout();
    root.addEventListener("pointerdown", e => this.#down(e));
    root.addEventListener("pointermove", e => this.#move(e));
    root.addEventListener("pointerup", e => this.#up(e));
    root.addEventListener("pointercancel", e => this.#up(e, true));
    root.addEventListener("lostpointercapture", e => { if (this.drag?.id === e.pointerId) this.#up(e, true); });
    // a drag isn't a click on what's under it
    root.addEventListener("click", e => { if (this.swallow) { e.preventDefault(); e.stopPropagation(); this.swallow = false; } }, true);
    root.addEventListener("keydown", e => this.#key(e));
    root.addEventListener("pointerenter", () => this.#warm(), { passive: true });
    root.addEventListener("focus", () => this.#warm());
    const ro = new ResizeObserver(() => this.#warm());
    ro.observe(root);
    const mo = new MutationObserver(() => this.#warm());
    mo.observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme", "class"] });
    // the top card's picture made once things have settled, so the first grab is ready
    this.warmT = setTimeout(() => this.#warm(true), 400);
  }

  get index() { return this.order[0] ?? 0; }

  /** Throw the top card off (to the left, or the way `dir` says) and bring the next one up. */
  next(dir = -1) {
    const card = this.#top();
    if (!card || this.cards.length < 2 || this.drag?.card === card) return;
    const tex = this.#texFor(card);
    // still landing (thrown in a moment ago): that same cloth is thrown on, from where it is
    let s = this.sheets.find(x => x.card === card);
    if (!s && (!tex || !this.#gl() || this.reduce.matches)) return this.#domThrow(card, dir, 0);
    const box = s ? s.box : this.#box(card);
    if (!s) { s = new Sheet(card, box, tex); this.sheets.push(s); }
    // held at the edge it leaves by, and thrown that way
    s.release();
    s.hold(dir < 0 ? box.x + box.w * 0.08 : box.x + box.w * 0.92, box.y + box.h * 0.42);
    card.setAttribute("data-lifted", "");
    this.#fly(s, dir * 1500, -160);
    this.#advance();
    this.#run();
  }

  /** The card at the back flies in over the deck and lands on top. */
  prev(dir = -1) {
    if (this.cards.length < 2) return;
    const i = this.order.pop();
    this.order.unshift(i);
    const card = this.cards[i];
    const tex = this.#texFor(card);
    // still flying off from a throw a moment ago: it comes back as a fresh throw in
    this.sheets = this.sheets.filter(x => x.card !== card);
    card.removeAttribute("data-lifted");
    this.#layout();
    this.onIndexChange?.(this.index);
    this.#warm();
    if (!tex || !this.#gl() || this.reduce.matches) return;
    card.setAttribute("data-lifted", "");
    this.#layout();   // lifted: it's put on top at once, no transition
    const box = this.#box(card);
    const s = new Sheet(card, box, tex);
    s.mode = "home";
    s.homeW = 10.5; s.homeZ = 0.62;
    s.lead = [-dir, 0];   // it travels against dir: toward the deck from that side
    // start off to the side, a little up and turned, as if thrown in
    const ox = dir * (box.w + 70), oy = -30, a = dir * 0.16, cx = box.x + box.w / 2, cy = box.y + box.h / 2;
    for (let k = 0; k < s.n; k++) {
      const x = s.r[2 * k] - cx, y = s.r[2 * k + 1] - cy;
      s.p[3 * k] = cx + ox + x * Math.cos(a) - y * Math.sin(a);
      s.p[3 * k + 1] = cy + oy + x * Math.sin(a) + y * Math.cos(a);
      s.p[3 * k + 2] = 70;
    }
    s.o.set(s.p);
    this.sheets.push(s);
    this.#run();
  }

  destroy() {
    this.dead = true;
    clearTimeout(this.warmT);
    for (const t of this.domT) clearTimeout(t);
    cancelAnimationFrame(this.raf);
    this.raf = 0;
    this.onIndexChange = null;
    const { gl, canvas } = this;
    if (gl) setTimeout(() => { if (!canvas.isConnected) gl.getExtension("WEBGL_lose_context")?.loseContext(); }, 0);
  }

  // ------------------------------------------------------------ the deck

  #top() { return this.cards[this.order[0]]; }

  /** Each card in its place in the deck; `shift` (0–1) eases the ones behind up toward the next place. */
  #layout(shift = 0) {
    const { PEEK, SHRINK, SHOW } = CardStack, n = this.order.length;
    this.order.forEach((ci, d) => {
      const c = this.cards[ci], dd = d === 0 ? 0 : d - shift;
      if (!c.hasAttribute("data-held")) c.style.transform = `translate3d(0, ${(dd * PEEK).toFixed(2)}px, 0) scale(${(1 - dd * SHRINK).toFixed(4)})`;
      c.style.zIndex = String(n - d);
      c.style.opacity = d < SHOW ? "" : "0";
      c.style.setProperty("--cst-dim", (Math.min(dd, SHOW) * 0.22).toFixed(3));
      c.setAttribute("data-depth", String(d));
      const top = d === 0;
      c.toggleAttribute("inert", !top);
      if (top) c.removeAttribute("aria-hidden"); else c.setAttribute("aria-hidden", "true");
    });
  }

  /** The top card's gone to the back: the rest move up. */
  #advance() {
    this.order.push(this.order.shift());
    this.#layout();
    this.onIndexChange?.(this.index);
    this.#warm();
  }

  /** The card's place on the deck when it's on top, in the deck's coordinates. */
  #box(card) {
    const R = this.root.getBoundingClientRect(), r = card.getBoundingClientRect();
    return { x: r.left - R.left, y: r.top - R.top, w: r.width, h: r.height };
  }

  /** A card that was cloth is a card again, in its place (fading in if that's at the back). */
  #settle(card) {
    const d = +card.getAttribute("data-depth");
    if (d === 0) { card.removeAttribute("data-lifted"); return; }
    card.style.transition = "none";
    card.style.opacity = "0";
    card.removeAttribute("data-lifted");
    void card.offsetWidth;
    card.style.transition = "";
    card.style.opacity = d < CardStack.SHOW ? "" : "0";
  }

  // ------------------------------------------------------------ pointer

  #down(e) {
    if (e.button !== 0 || this.drag) return;
    const card = this.#top();
    if (!card) return;
    const landing = this.sheets.find(s => s.card === card);
    if (landing) {
      // still landing (hidden, so not under the pointer): taken by where it's coming to lie
      const R = this.root.getBoundingClientRect(), b = landing.box, x = e.clientX - R.left, y = e.clientY - R.top;
      if (x < b.x || y < b.y || x > b.x + b.w || y > b.y + b.h) return;
    } else if (!card.contains(e.target) || e.target.closest(NODRAG)) return;
    this.drag = { id: e.pointerId, x0: e.clientX, y0: e.clientY, card, lifted: false, pts: [[e.clientX, e.clientY, e.timeStamp]] };
    this.#warm();
  }

  #move(e) {
    const d = this.drag;
    if (!d || e.pointerId !== d.id) return;
    d.pts.push([e.clientX, e.clientY, e.timeStamp]);
    if (d.pts.length > 8) d.pts.shift();
    const dx = e.clientX - d.x0, dy = e.clientY - d.y0;
    if (!d.lifted) {
      if (Math.hypot(dx, dy) < 5) return;
      d.lifted = true;
      this.root.setPointerCapture?.(e.pointerId);
      this.root.setAttribute("data-dragging", "");
      const tex = this.#texFor(d.card);
      const landing = this.sheets.find(s => s.card === d.card);
      if (landing || (tex && this.#gl() && !this.reduce.matches)) {
        const R = this.root.getBoundingClientRect();
        d.sheet = landing || new Sheet(d.card, this.#box(d.card), tex);
        d.sheet.release();
        d.sheet.hold(d.x0 - R.left, d.y0 - R.top);
        d.card.setAttribute("data-lifted", "");
        if (!landing) this.sheets.push(d.sheet);
        this.#run();
      } else {
        d.card.setAttribute("data-held", "");
      }
    }
    // the cards behind lean up toward their next place as it goes
    const far = clamp(Math.hypot(dx, dy) / (d.card.offsetWidth * 0.9), 0, 1);
    this.#layout(far * 0.35);
    if (d.sheet) this.#aim(d.sheet, e.clientX, e.clientY);
    else d.card.style.transform = `translate3d(${dx}px, ${dy}px, 0) rotate(${(dx * 0.05).toFixed(2)}deg)`;
    e.preventDefault();
  }

  /** The held point goes under the finger (allowing for its height, seen in perspective). */
  #aim(s, X, Y) {
    const R = this.root.getBoundingClientRect(), g = s.grip;
    const cx = R.width / 2, cy = R.height / 2, F = CardStack.F;
    const k = (F - g.z) / F;
    g.tx = cx + (X - R.left + g.dx - cx) * k;
    g.ty = cy + (Y - R.top + g.dy - cy) * k;
  }

  #up(e, cancel = false) {
    const d = this.drag;
    if (!d || e.pointerId !== d.id) return;
    this.drag = null;
    this.root.removeAttribute("data-dragging");
    if (!d.lifted) return;
    this.swallow = !cancel;
    setTimeout(() => { this.swallow = false; }, 0);
    // release speed, over the last few samples
    const a = d.pts[0], b = d.pts[d.pts.length - 1], dt = Math.max(1, b[2] - a[2]) / 1000;
    let vx = (b[0] - a[0]) / dt, vy = (b[1] - a[1]) / dt;
    if (b[2] - a[2] > 160 || performance.now() - b[2] > 90) vx = vy = 0;   // held still before letting go
    const dx = (e.clientX || b[0]) - d.x0, dy = (e.clientY || b[1]) - d.y0;
    const speed = Math.hypot(vx, vy), far = Math.hypot(dx, dy) / d.card.offsetWidth;
    // thrown if flicked, or pulled most of the way off; and flicked the way it's been pulled
    const toss = !cancel && (speed > CardStack.FLING ? (vx * dx + vy * dy) > -0.2 * speed * Math.hypot(dx, dy) : far > CardStack.FAR);
    if (d.sheet) {
      if (toss) {
        const s0 = Math.max(speed, 1);
        const ux = speed > CardStack.FLING ? vx / s0 : dx / (Math.hypot(dx, dy) || 1);
        const uy = speed > CardStack.FLING ? vy / s0 : dy / (Math.hypot(dx, dy) || 1);
        const v = clamp(speed, 1300, 3200);
        this.#fly(d.sheet, ux * v, uy * v);
        this.#advance();
      } else {
        d.sheet.release();
        d.sheet.mode = "home"; d.sheet.t = 0;
        d.sheet.homeW = 17; d.sheet.homeZ = 0.7;
        this.#layout();
      }
    } else if (toss) {
      this.#domThrow(d.card, Math.sign(dx) || -1, dy);
    } else {
      d.card.removeAttribute("data-held");
      this.#layout();
    }
  }

  #fly(s, vx, vy) {
    s.mode = "fly"; s.t = 0;
    const g = s.grip;
    g.vx = vx; g.vy = vy;
    g.tx = g.ty = undefined;
  }

  /** Without the cloth (no WebGL, reduced motion, or its picture not ready): the card itself slides off. */
  #domThrow(card, dir, dy) {
    card.setAttribute("data-held", "");
    card.style.transition = "transform 320ms cubic-bezier(.4,0,1,1), opacity 320ms";
    card.style.transform = `translate3d(${dir * 140}%, ${dy * 0.5}px, 0) rotate(${dir * 10}deg)`;
    card.style.opacity = "0";
    this.#advance();
    const t = setTimeout(() => {
      this.domT.delete(t);
      card.style.transition = "none";
      card.removeAttribute("data-held");
      this.#layout();
      card.style.opacity = "0";
      void card.offsetWidth;
      card.style.transition = "";
      this.#layout();
    }, 330);
    this.domT.add(t);
  }

  #key(e) {
    if (e.target !== this.root) return;
    if (e.key === "ArrowRight" || e.key === "ArrowDown") { e.preventDefault(); this.next(-1); }
    else if (e.key === "ArrowLeft" || e.key === "ArrowUp") { e.preventDefault(); this.prev(-1); }
  }

  // ------------------------------------------------------------ motion

  #run() {
    if (this.raf) return;
    this.#prep();
    this.last = performance.now();
    this.acc = 0;
    this.raf = requestAnimationFrame(this.frame);
  }

  frame(now) {
    const dt = Math.min(1 / 30, Math.max(0, (now - this.last) / 1000));
    this.last = now;
    const h = 1 / CardStack.HZ;
    this.acc += dt;
    let steps = 0;
    while (this.acc >= h && steps < 6) {
      this.acc -= h; steps++;
      for (const s of this.sheets) this.#step(s, h);
    }
    if (steps === 6) this.acc = 0;
    // done: landed flat, or thrown out of sight
    for (const s of [...this.sheets]) {
      let done = false;
      if (s.mode === "fly") done = s.alpha <= 0;
      else if (s.mode === "home" && s.t > 0.12) {
        const { dev, vel } = s.rest();
        if (dev < 0.7 && vel < 0.12) { s.flatten(); done = true; }
      }
      if (done) {
        this.sheets.splice(this.sheets.indexOf(s), 1);
        this.#settle(s.card);
      }
    }
    this.#draw();
    if (this.sheets.length) { this.raf = requestAnimationFrame(this.frame); return; }
    this.raf = 0;
    this.#clear();
  }

  #step(s, h) {
    const g = s.grip, R = this.rect;
    const opt = { homeW: s.homeW || 17, homeZ: s.homeZ || 0.7, flap: 0, shape: 0, lead: s.lead, cx: s.box.x + s.box.w / 2, cy: s.box.y + s.box.h / 2 };
    if (s.mode === "hold") {
      // the held point comes up off the deck, then follows the finger
      g.lift = Math.min(1, g.lift + h / 0.14);
      const z = CardStack.LIFT * smooth(g.lift);
      if (g.tx !== undefined) {
        // follows closely but can't teleport: a fast flick still pulls the cloth, not snaps it
        const k = 1 - Math.exp(-h / 0.012), m = 5000 * h;
        g.x += clamp((g.tx - g.x) * k, -m, m);
        g.y += clamp((g.ty - g.y) * k, -m, m);
      }
      g.z = z;
      opt.shape = 0.035;
    } else if (s.mode === "fly") {
      // the hand carries on the way it was going, and up, and lets the cloth stream out behind
      g.x += g.vx * h; g.y += g.vy * h;
      g.vx *= 1 + 0.6 * h; g.vy *= 1 + 0.6 * h;
      g.z += (140 - g.z) * (1 - Math.exp(-h / 0.25));
      opt.flap = 5200 * smooth(s.t / 0.08);
      opt.shape = 0.01;
      s.alpha = 1 - smooth((s.t - 0.16) / 0.3);
      // or it's left the canvas
      const { PAD } = CardStack;
      if (R && (g.x < -PAD - s.diag || g.x > R.width + PAD + s.diag || g.y < -PAD - s.diag || g.y > R.height + PAD + s.diag)) s.alpha = 0;
    } else if (s.lead) {
      // flying in: it flaps as it comes and calms as it lands
      opt.flap = 4200 * Math.exp(-s.t * 4.5);
    }
    s.step(h, opt);
  }

  // ------------------------------------------------------------ drawing

  #gl() {
    if (this.gl !== undefined) return this.gl;
    this.gl = this.canvas.getContext("webgl", { alpha: true, premultipliedAlpha: true, antialias: true, depth: true }) || null;
    if (this.gl) {
      try { this.#initGL(); } catch { this.gl = null; }
    }
    return this.gl;
  }

  #initGL() {
    const gl = this.gl;
    const vs = `
      attribute vec3 aP; attribute vec3 aN; attribute vec2 aUV;
      uniform vec2 uCanvas; uniform vec2 uPad; uniform vec2 uUV;
      varying vec3 vN; varying vec2 vUV;
      void main() {
        vec2 p = aP.xy + uPad;
        gl_Position = vec4(p.x / uCanvas.x * 2.0 - 1.0, 1.0 - p.y / uCanvas.y * 2.0, clamp(-aP.z / 700.0, -1.0, 1.0), 1.0);
        vN = aN; vUV = aUV * uUV;
      }`;
    const fs = `
      precision highp float;
      uniform sampler2D uTex; uniform float uCell; uniform float uAlpha; uniform float uFold;
      varying vec3 vN; varying vec2 vUV;
      ${Dither.GLSL}
      void main() {
        vec4 c = texture2D(uTex, vUV);
        if (c.a < 0.003) discard;
        vec3 n = normalize(vN);
        if (!gl_FrontFacing) n = -n;
        vec3 L = normalize(vec3(-0.4, -0.55, 1.0));
        float lit = dot(n, L) / L.z;   // exactly 1 when flat
        float dark = clamp((1.0 - lit) * 1.7 - 0.06, 0.0, 1.0);
        float lite = clamp((lit - 1.0) * 1.5 - 0.05, 0.0, 1.0);
        float b = bayer4(gl_FragCoord.xy / uCell) + 1.0 / 32.0;
        float qd = (floor(dark * 4.0) + step(b, fract(dark * 4.0))) / 4.0;
        float ql = (floor(lite * 3.0) + step(b, fract(lite * 3.0))) / 3.0;
        vec3 rgb = c.rgb * (1.0 - qd * uFold) + vec3(ql * 0.11) * c.a;
        gl_FragColor = vec4(rgb, c.a) * uAlpha;
      }`;
    const sh = (type, src) => {
      const s = gl.createShader(type);
      gl.shaderSource(s, src); gl.compileShader(s);
      if (!gl.getShaderParameter(s, gl.COMPILE_STATUS)) throw new Error(gl.getShaderInfoLog(s));
      return s;
    };
    const prog = gl.createProgram();
    gl.attachShader(prog, sh(gl.VERTEX_SHADER, vs));
    gl.attachShader(prog, sh(gl.FRAGMENT_SHADER, fs));
    gl.linkProgram(prog);
    gl.useProgram(prog);
    this.prog = prog;
    const L = n => gl.getUniformLocation(prog, n);
    this.loc = {
      aP: gl.getAttribLocation(prog, "aP"), aN: gl.getAttribLocation(prog, "aN"), aUV: gl.getAttribLocation(prog, "aUV"),
      uCanvas: L("uCanvas"), uPad: L("uPad"), uUV: L("uUV"), uCell: L("uCell"), uTex: L("uTex"), uAlpha: L("uAlpha"), uFold: L("uFold"),
    };
    const { NX, NY } = Sheet, n = NX * NY, idx = [], uv = new Float32Array(n * 2);
    for (let j = 0; j < NY - 1; j++)
      for (let i = 0; i < NX - 1; i++) {
        const a = j * NX + i, b = a + 1, c = a + NX, d = c + 1;
        idx.push(a, c, b, b, c, d);
      }
    for (let j = 0; j < NY; j++) for (let i = 0; i < NX; i++) uv.set([i / (NX - 1), j / (NY - 1)], (j * NX + i) * 2);
    this.count = idx.length;
    this.idxBuf = gl.createBuffer();
    gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, this.idxBuf);
    gl.bufferData(gl.ELEMENT_ARRAY_BUFFER, new Uint16Array(idx), gl.STATIC_DRAW);
    this.uvBuf = gl.createBuffer();
    gl.bindBuffer(gl.ARRAY_BUFFER, this.uvBuf);
    gl.bufferData(gl.ARRAY_BUFFER, uv, gl.STATIC_DRAW);
    this.bP = new Float32Array(n * 3); this.bN = new Float32Array(n * 3);
    this.pBuf = gl.createBuffer(); this.nBuf = gl.createBuffer();
    gl.bindBuffer(gl.ARRAY_BUFFER, this.pBuf); gl.bufferData(gl.ARRAY_BUFFER, this.bP.byteLength, gl.DYNAMIC_DRAW);
    gl.bindBuffer(gl.ARRAY_BUFFER, this.nBuf); gl.bufferData(gl.ARRAY_BUFFER, this.bN.byteLength, gl.DYNAMIC_DRAW);
    gl.pixelStorei(gl.UNPACK_PREMULTIPLY_ALPHA_WEBGL, true);
    gl.enable(gl.BLEND);
    gl.blendFunc(gl.ONE, gl.ONE_MINUS_SRC_ALPHA);
    gl.enable(gl.DEPTH_TEST);
    gl.depthFunc(gl.LEQUAL);
  }

  /** The canvas over the deck, with room round it, on whole device pixels. */
  #prep() {
    const { PAD } = CardStack, R = this.root.getBoundingClientRect();
    this.rect = R;
    const dpr = ClothDrop.density(R.width + 2 * PAD, R.height + 2 * PAD);
    const pw = Math.ceil((R.width + 2 * PAD) * dpr), ph = Math.ceil((R.height + 2 * PAD) * dpr);
    if (this.canvas.width !== pw || this.canvas.height !== ph) { this.canvas.width = pw; this.canvas.height = ph; }
    Object.assign(this.canvas.style, { width: pw / dpr + "px", height: ph / dpr + "px", display: "block" });
    this.CW = pw / dpr; this.CH = ph / dpr; this.dpr = dpr;
    this.fold = parseFloat(getComputedStyle(this.root).getPropertyValue("--fabric-fold-shade")) || 0.62;
    this.snapX = this.snapY = null;
  }

  #clear() {
    const gl = this.gl;
    if (gl) { gl.clearColor(0, 0, 0, 0); gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT); }
    this.canvas.style.display = "none";
  }

  #draw() {
    const gl = this.gl;
    if (!gl) return;
    const { PAD, F } = CardStack, { NX, NY } = Sheet, { bP, bN } = this;
    const R = this.root.getBoundingClientRect();
    this.rect = R;
    // on the device pixel grid, so the hand-off to the live card doesn't shift it
    const dpr = Math.max(1, devicePixelRatio || 1);
    const fx = ((R.left * dpr) % 1 + 1) % 1 / dpr, fy = ((R.top * dpr) % 1 + 1) % 1 / dpr;
    if (fx !== this.snapX || fy !== this.snapY) {
      this.snapX = fx; this.snapY = fy;
      this.canvas.style.left = -PAD - fx + "px";
      this.canvas.style.top = -PAD - fy + "px";
    }
    gl.viewport(0, 0, this.canvas.width, this.canvas.height);
    gl.clearColor(0, 0, 0, 0);
    gl.clear(gl.COLOR_BUFFER_BIT | gl.DEPTH_BUFFER_BIT);
    gl.useProgram(this.prog);
    gl.uniform2f(this.loc.uCanvas, this.CW, this.CH);
    gl.uniform2f(this.loc.uPad, PAD + fx, PAD + fy);
    gl.uniform1f(this.loc.uCell, CardStack.DITHER * this.dpr);
    gl.uniform1f(this.loc.uFold, this.fold);
    gl.uniform1i(this.loc.uTex, 0);
    gl.activeTexture(gl.TEXTURE0);
    const cx = R.width / 2, cy = R.height / 2;
    for (const s of this.sheets) {
      const { p } = s;
      for (let k = 0; k < s.n; k++) {
        const k3 = 3 * k, z = p[k3 + 2], q = F / (F - Math.min(z, F * 0.8));
        bP[k3] = cx + (p[k3] - cx) * q;
        bP[k3 + 1] = cy + (p[k3 + 1] - cy) * q;
        bP[k3 + 2] = z + 0.001 * this.sheets.indexOf(s);
      }
      for (let j = 0; j < NY; j++)
        for (let i = 0; i < NX; i++) {
          const a = 3 * (j * NX + Math.max(0, i - 1)), b = 3 * (j * NX + Math.min(NX - 1, i + 1));
          const c = 3 * (Math.max(0, j - 1) * NX + i), d = 3 * (Math.min(NY - 1, j + 1) * NX + i);
          const ux = p[b] - p[a], uy = p[b + 1] - p[a + 1], uz = p[b + 2] - p[a + 2];
          const vx = p[d] - p[c], vy = p[d + 1] - p[c + 1], vz = p[d + 2] - p[c + 2];
          const nx = uy * vz - uz * vy, ny = uz * vx - ux * vz, nz = ux * vy - uy * vx;
          const l = Math.hypot(nx, ny, nz) || 1, o = 3 * (j * NX + i);
          bN[o] = nx / l; bN[o + 1] = ny / l; bN[o + 2] = nz / l;
        }
      const attr = (buf, loc, size, data) => {
        gl.bindBuffer(gl.ARRAY_BUFFER, buf);
        if (data) gl.bufferSubData(gl.ARRAY_BUFFER, 0, data);
        gl.enableVertexAttribArray(loc);
        gl.vertexAttribPointer(loc, size, gl.FLOAT, false, 0, 0);
      };
      attr(this.pBuf, this.loc.aP, 3, bP);
      attr(this.nBuf, this.loc.aN, 3, bN);
      attr(this.uvBuf, this.loc.aUV, 2);
      gl.uniform2f(this.loc.uUV, ...s.tex.uv);
      gl.uniform1f(this.loc.uAlpha, s.alpha);
      gl.bindTexture(gl.TEXTURE_2D, s.tex.tex);
      gl.bindBuffer(gl.ELEMENT_ARRAY_BUFFER, this.idxBuf);
      gl.drawElements(gl.TRIANGLES, this.count, gl.UNSIGNED_SHORT, 0);
    }
  }

  // ------------------------------------------------------------ pictures

  /**
   * Make the pictures the next moves will need: the top card, the one after it,
   * and the one at the back. (At the start, only the top one: a page can have
   * several decks, and the rest are made as the pointer or focus comes.)
   */
  #warm(first = false) {
    clearTimeout(this.warmT);
    this.warmT = setTimeout(async () => {
      if (this.dead || !this.#gl() || this.reduce.matches) return;
      const o = this.order, want = (first ? [o[0]] : [o[0], o[1], o[o.length - 1]]).filter((v, i, a) => v !== undefined && a.indexOf(v) === i);
      try { await document.fonts?.ready; } catch { /* fine */ }
      for (const i of want) {
        if (this.dead) return;
        const t = this.#texture(this.cards[i]);
        if (t instanceof Promise) await t.catch(() => {});
      }
    }, 60);
  }

  #key4(card) {
    const theme = this.root.closest("[data-theme]")?.getAttribute("data-theme") || "";
    // measured flat on top (its place in the deck scales it, so not its rect now)
    const w = card.offsetWidth, h = card.offsetHeight;
    return theme + ":" + getComputedStyle(card).backgroundColor + ":" + ClothDrop.density(w, h).toFixed(2) + ":" + w + "x" + h + ":" + card.innerHTML;
  }

  /** The card's picture if it's ready and current, else null (and it's started). */
  #texFor(card) {
    const r = this.#texture(card);
    return r instanceof Promise ? null : r;
  }

  #texture(card) {
    const key = this.#key4(card), have = this.tex.get(card);
    if (have?.key === key && have.tex) return have;
    if (have?.job && have.jobKey === key) return have.job;
    const job = this.#rasterize(card).then(cv => {
      const cur = this.tex.get(card);
      if (cur?.jobKey !== key || !this.gl) return;
      const gl = this.gl, tex = cur.tex || gl.createTexture();
      gl.bindTexture(gl.TEXTURE_2D, tex);
      gl.texImage2D(gl.TEXTURE_2D, 0, gl.RGBA, gl.RGBA, gl.UNSIGNED_BYTE, cv);
      gl.generateMipmap(gl.TEXTURE_2D);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MIN_FILTER, gl.LINEAR_MIPMAP_LINEAR);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_MAG_FILTER, gl.LINEAR);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_S, gl.CLAMP_TO_EDGE);
      gl.texParameteri(gl.TEXTURE_2D, gl.TEXTURE_WRAP_T, gl.CLAMP_TO_EDGE);
      const aniso = gl.getExtension("EXT_texture_filter_anisotropic");
      if (aniso) gl.texParameterf(gl.TEXTURE_2D, aniso.TEXTURE_MAX_ANISOTROPY_EXT, Math.min(8, gl.getParameter(aniso.MAX_TEXTURE_MAX_ANISOTROPY_EXT)));
      this.tex.set(card, { key, tex, uv: [cv.cw / cv.width, cv.ch / cv.height] });
    }).catch(() => {
      const cur = this.tex.get(card);
      if (cur?.jobKey === key) this.tex.set(card, { ...cur, job: null, jobKey: null });
    });
    this.tex.set(card, { ...(have || {}), key: have?.key, job, jobKey: key });
    return job;
  }

  /** The card's real HTML and CSS drawn into a canvas (see ClothDrop's picture, which this follows). */
  async #rasterize(card) {
    const fontCss = await ClothDrop.fontCss();
    const W = card.offsetWidth, H = card.offsetHeight, dpr = ClothDrop.density(W, H);
    const css = [...document.styleSheets].map(sh => {
      try { return [...sh.cssRules].map(r => r.cssText).join("\n"); } catch { return ""; }
    }).join("\n");
    const clone = card.cloneNode(true);
    for (const a of ["id", "inert", "aria-hidden", "data-lifted", "data-held", "data-depth"]) clone.removeAttribute(a);
    clone.setAttribute("style", `margin:0;visibility:visible;opacity:1;position:relative;inset:auto;transform:none;` +
      `width:${W}px;height:${H}px;min-width:0;min-height:0;max-width:none;max-height:none;--cst-dim:0;`);
    const html = new XMLSerializer().serializeToString(clone);
    const rs = getComputedStyle(this.root);
    const inherit = ["font-family", "font-size", "font-weight", "line-height", "letter-spacing", "color",
      "-webkit-font-smoothing", "text-rendering", "font-feature-settings"]
      .map(p => `${p}:${rs.getPropertyValue(p)}`).join(";").replace(/"/g, "'");
    // the font variables as the page resolves them (next/font sets them on <html>, which
    // the picture doesn't have), so text set in a variable's font (font-mono) keeps its face
    const fontVars = [...rs].filter(p => p.startsWith("--font")).map(p => `${p}:${rs.getPropertyValue(p).trim()}`).join(";").replace(/"/g, "'");
    const xml = t => t.replace(/&/g, "&amp;").replace(/</g, "&lt;");
    const attr = t => xml(t).replace(/"/g, "&quot;");
    const scope = [...(this.root.closest(".fui")?.classList ?? ["fui"])].filter(c => c === "fui" || c.startsWith("fui-")).join(" ");
    const around = [];
    for (let a = this.root.parentElement; a && a !== document.body && a !== document.documentElement; a = a.parentElement) around.unshift(a);
    const aroundOpen = around.map(a => `<div class="${attr(a.getAttribute("class") || "")}" ` +
      [...a.attributes].filter(at => at.name.startsWith("data-")).map(at => `${at.name}="${attr(at.value)}"`).join(" ") +
      ` style="display:contents">`).join("");
    const theme = this.root.closest("[data-theme]")?.getAttribute("data-theme");
    const svg =
      `<svg xmlns="http://www.w3.org/2000/svg" width="${W * dpr}" height="${H * dpr}">` +
      `<foreignObject width="100%" height="100%">` +
      `<div xmlns="http://www.w3.org/1999/xhtml" class="${scope}" ${theme ? `data-theme="${attr(theme)}" ` : ""}style="display:block;margin:0;padding:0;width:${W}px;height:${H}px">` + aroundOpen +
      `<div class="${attr(this.root.className)}" style="display:block;position:relative;left:0;top:0;margin:0;padding:0;transform:none;width:${W}px;height:${H}px;zoom:${dpr};${inherit};${fontVars}">` +
      `<style>${xml(fontCss + "\n" + css)}\n* { animation: none !important; transition: none !important; }</style>` +
      html.replace(/^<div xmlns="http:\/\/www.w3.org\/1999\/xhtml"/, "<div") +
      `</div>` + "</div>".repeat(around.length) + `</div></foreignObject></svg>`;
    const img = new Image();
    await new Promise((res, rej) => {
      img.onload = res;
      img.onerror = () => rej(new Error("card picture failed"));
      img.src = "data:image/svg+xml;charset=utf-8," + encodeURIComponent(svg);
    });
    const cw = Math.ceil(W * dpr), ch = Math.ceil(H * dpr), pow2 = v => 2 ** Math.ceil(Math.log2(Math.max(1, v)));
    const cv = document.createElement("canvas");
    cv.width = pow2(cw); cv.height = pow2(ch);
    cv.scale = dpr; cv.cw = W * dpr; cv.ch = H * dpr;
    const g = cv.getContext("2d", { willReadFrequently: true });
    // the embedded font can land after the image: redraw until two draws match
    const sig = () => {
      const d = g.getImageData(0, 0, cw, ch).data;
      let a = 0, b = 0;
      for (let i = 0; i < d.length; i += 16) { a = (a + d[i]) % 65521; b = (b + a) % 65521; }
      return a * 65536 + b;
    };
    let last = -1;
    for (let i = 0; i < 12; i++) {
      g.clearRect(0, 0, cv.width, cv.height);
      g.drawImage(img, 0, 0);
      const now = sig();
      if (i > 0 && now === last) break;
      last = now;
      await new Promise(r => setTimeout(r, 50));
    }
    return cv;
  }
}
