import { ClothSheet } from "./cloth-sheet";

const clamp = (v, a, b) => Math.min(b, Math.max(a, v));
const lerp = (a, b, t) => a + (b - a) * t;
const easeInOut = t => (t < 0.5 ? 4 * t * t * t : 1 - Math.pow(-2 * t + 2, 3) / 2);

/** A little synthesized sound: a tick per tooth (a fast run of them is the zip), a clack at the end. */
class ZipSound {
  constructor() { this.ctx = null; this.last = 0; }
  #ready() {
    if (this.ctx) return this.ctx.state !== "closed";
    const AC = window.AudioContext || window.webkitAudioContext;
    if (!AC) return false;
    const ctx = (this.ctx = new AC());
    this.out = ctx.createGain();
    this.out.gain.value = 0.9;
    this.out.connect(ctx.destination);
    const n = Math.round(ctx.sampleRate * 0.05);
    this.noise = ctx.createBuffer(1, n, ctx.sampleRate);
    const d = this.noise.getChannelData(0);
    for (let i = 0; i < n; i++) d[i] = Math.random() * 2 - 1;
    return true;
  }
  /** Called from a pointer or key press: browsers only let sound start from one. */
  wake() { if (this.#ready() && this.ctx.state === "suspended") this.ctx.resume(); }
  #burst(t, freq, q, gain, len) {
    const { ctx } = this;
    const src = ctx.createBufferSource();
    src.buffer = this.noise;
    src.playbackRate.value = 0.8 + Math.random() * 0.4;
    const bp = ctx.createBiquadFilter();
    bp.type = "bandpass"; bp.frequency.value = freq; bp.Q.value = q;
    const g = ctx.createGain();
    g.gain.setValueAtTime(0, t);
    g.gain.linearRampToValueAtTime(gain, t + 0.0015);
    g.gain.exponentialRampToValueAtTime(0.0005, t + len);
    src.connect(bp).connect(g).connect(this.out);
    src.start(t, Math.random() * 0.02);
    src.stop(t + len + 0.01);
  }
  /** `n` teeth parted over the last `span` seconds, at `speed` (px/s): spread over that time, so a fast pull buzzes. */
  ticks(n, span, speed) {
    if (!n || !this.#ready() || this.ctx.state !== "running") return;
    const now = this.ctx.currentTime;
    const fast = clamp(speed / 1600, 0, 1);
    const m = Math.min(n, 12);
    for (let i = 0; i < m; i++) {
      const t = Math.max(now, this.last + 0.004, now + (span * i) / m);
      this.last = t;
      this.#burst(t, 2600 + Math.random() * 1400 + fast * 900, 5, 0.09 - fast * 0.035, 0.014 + Math.random() * 0.006);
    }
  }
  /** The end stop: a low knock and a bright click. */
  clack(strength = 1) {
    if (!this.#ready() || this.ctx.state !== "running") return;
    const { ctx } = this, t = ctx.currentTime + 0.002;
    const o = ctx.createOscillator(), g = ctx.createGain();
    o.type = "sine";
    o.frequency.setValueAtTime(190, t);
    o.frequency.exponentialRampToValueAtTime(70, t + 0.09);
    g.gain.setValueAtTime(0, t);
    g.gain.linearRampToValueAtTime(0.32 * strength, t + 0.003);
    g.gain.exponentialRampToValueAtTime(0.0005, t + 0.12);
    o.connect(g).connect(this.out);
    o.start(t); o.stop(t + 0.14);
    this.#burst(t, 1900, 3, 0.22 * strength, 0.03);
    this.#burst(t + 0.012, 3800, 6, 0.08 * strength, 0.02);
  }
  close() { this.ctx?.close?.(); this.ctx = null; }
}

export class Zipper {
  static PAD = 12;        // the cloth runs this far past the box (its edges never show)
  static END = 22;        // the stops' distance from the top and bottom
  static PITCH = 3.4;     // tooth to tooth along the seam (sides alternate)
  static TAB = 34;        // the pull's length
  static HINGE = 2;       // the pull's hinge, below the slider's middle

  /**
   * @param {HTMLElement} root  the .zip element (holds .zip__content, the canvases and .zip__pull)
   * @param {{ onOpenChange?: (open: boolean) => void, sound?: boolean, haptics?: boolean, open?: boolean }} [options]
   */
  constructor(root, { onOpenChange, sound = true, haptics = true, open = false } = {}) {
    this.root = root;
    this.onOpenChange = onOpenChange;
    this.sound = sound;
    this.haptics = haptics;
    this.content = root.querySelector(".zip__content");
    this.pull = root.querySelector(".zip__pull");
    const [cl, cr, ov] = root.querySelectorAll(".zip__canvas");
    this.ov = ov;
    this.g2 = ov.getContext("2d");
    this.sheets = [new ClothSheet(cl, { opacity: [1, 0.985], hem: true }), new ClothSheet(cr, { opacity: [1, 0.985], hem: true })];
    this.gl = this.sheets.every(s => s.ok);
    this.reduce = matchMedia("(prefers-reduced-motion: reduce)");
    this.audio = new ZipSound();

    this.state = open ? "open" : "closed";   // closed | revealing | open | closing
    this.s = 0;          // the slider, 0 (top) – 1 (bottom)
    this.vs = 0;         // its speed, per second
    this.anim = null;    // where it's running to on its own: { to, mode }
    this.drag = null;
    this.th = 0; this.om = 0;   // the pull's angle (0: hanging down) and its spin
    this.press = 0;      // 0–1, the pull lifted in the hand
    this.out = open ? 1 : 0;    // 0–1, how far the flaps have slid away
    this.outT = 0;
    this.teeth = 0;      // teeth parted so far (for the ticks)
    this.quiet = 0;
    this.raf = 0;
    this.frame = this.frame.bind(this);
    this.pinDt = 1 / 60;

    this.#measure();
    this.#build();
    root.toggleAttribute("data-open", open);
    if (this.gl) root.setAttribute("data-ready", "");
    this.#setInert();

    this.pull.addEventListener("pointerdown", e => this.#down(e));
    this.pull.addEventListener("keydown", e => this.#key(e));
    root.addEventListener("pointermove", e => this.#move(e));
    root.addEventListener("pointerup", e => this.#up(e));
    root.addEventListener("pointercancel", e => this.#up(e));
    root.addEventListener("lostpointercapture", e => this.#up(e));
    this.ro = new ResizeObserver(() => {
      const { W, H } = this;
      this.#measure();
      if (Math.abs(W - this.W) > 0.5 || Math.abs(H - this.H) > 0.5) { this.#build(); this.#wake(); }
    });
    this.ro.observe(root);
    // a theme switch: the cloth's colour and the metal's, read again
    this.mo = new MutationObserver(() => { this.#theme(); this.#wake(); });
    this.mo.observe(document.documentElement, { attributes: true, attributeFilter: ["data-theme", "class"] });
    this.#theme();
    this.#draw(0);
  }

  // ------------------------------------------------------------ public

  /** Zip it open (runs the slider to the bottom, then the flaps slide away). */
  open() {
    if (this.state === "open" || this.state === "revealing") return;
    if (this.state === "closing") { this.state = "closed"; this.out = 0; }
    this.drag = null;
    this.anim = { to: 1, mode: "run", v: Math.max(this.vs, 0.6) };
    this.#wake();
  }

  /** Zip it shut: the flaps come back and the slider runs up to the top. */
  close() {
    if (this.state === "closed" && this.s <= 0.001 && !this.anim) return;
    if (this.state === "closed") { this.anim = Zipper.#zipUp(this.s); this.#wake(); return; }
    this.state = "closing";
    this.outT = 0;
    this.out0 = this.out;
    this.s = 1;
    this.root.removeAttribute("data-open");
    this.#setInert();
    this.#wake();
  }

  set({ sound, haptics } = {}) {
    if (sound !== undefined) this.sound = sound;
    if (haptics !== undefined) this.haptics = haptics;
  }

  destroy() {
    cancelAnimationFrame(this.raf);
    this.raf = 0;
    this.ro?.disconnect();
    this.mo?.disconnect();
    this.audio.close();
  }

  // ------------------------------------------------------------ layout

  #measure() {
    const r = this.root.getBoundingClientRect();
    this.W = r.width; this.H = r.height;
    this.cx = this.W / 2;
    this.y0 = Zipper.END; this.y1 = this.H - Zipper.END;
  }

  get #sy() { return lerp(this.y0, this.y1, this.s); }

  #build() {
    const { W, H, cx } = this, P = Zipper.PAD;
    const dpr = Math.min(2, devicePixelRatio || 1);
    this.dpr = dpr;
    this.ov.width = Math.round(W * dpr); this.ov.height = Math.round(H * dpr);
    this.ov.style.width = W + "px"; this.ov.style.height = H + "px";
    if (!this.gl) return;
    const [L, R] = this.sheets;
    L.resize(W, H); R.resize(W, H);
    L.build({ x: -P, y: -P, w: cx + P, h: H + 2 * P });
    R.build({ x: cx, y: -P, w: W - cx + P, h: H + 2 * P });
    // the flaps start where they are now (zipped, parted, or away)
    this.pinSnap = true;
    for (let k = 0; k < 60; k++) this.sheets.forEach((sh, i) => { sh.cur = k ? sh.cur : null; sh.step(1 / ClothSheet.HZ, this.#pins(i)); });
    this.pinSnap = false;
  }

  #theme() {
    const cs = getComputedStyle(this.root);
    const v = n => cs.getPropertyValue(n).trim();
    this.col = {
      tooth: v("--zip-tooth") || "#cfcfcf",
      toothLo: v("--zip-tooth-lo") || "#7d7d7d",
      tape: v("--zip-tape") || "rgb(0 0 0 / 0.28)",
      stitch: v("--zip-stitch") || "rgb(255 255 255 / 0.16)",
      metalHi: v("--zip-metal-hi") || "#f2f2f2",
      metalLo: v("--zip-metal-lo") || "#8a8a8a",
      metalEdge: v("--zip-metal-edge") || "rgb(0 0 0 / 0.45)",
      shade: v("--zip-shade") || "rgb(0 0 0 / 0.6)",
    };
    const t = v("--fabric-cloth").split(/\s+/).map(Number);
    const f = parseFloat(v("--fabric-fold-shade"));
    for (const sh of this.sheets) {
      if (t.length === 3 && t.every(Number.isFinite)) sh.tint = t.map(x => x / 255);
      if (Number.isFinite(f)) sh.fold = f;
    }
  }

  // ------------------------------------------------------------ the cloth's pins

  /** How far apart an edge has been pulled `o` px above the slider, and how far it lifts. */
  #part(o) {
    if (o <= 0) return [0, 0];
    const wide = Math.min(this.cx * 0.34, 64);
    const d = 3 + wide * (1 - Math.exp(-o / 95));
    const z = 15 * (1 - Math.exp(-o / 60));
    return [d, z];
  }

  #pins(side, outK = this.out) {
    const sh = this.sheets[side], S = sh.S;
    if (!S) return [];
    const { nx, ny, r } = S, pins = [];
    const dir = side ? 1 : -1;               // outward
    const out = easeInOut(clamp(outK, 0, 1));
    const away = out * (this.cx + Zipper.PAD * 2 + 30);
    // parted down to the slider; once the halves are apart, all the way (the bottom eases apart, and back together)
    const sy = this.state === "closed" ? this.#sy : this.y1 + 500 * Math.min(1, clamp(outK, 0, 1) * 3);
    const iOut = side ? nx - 1 : 0, iIn = side ? 0 : nx - 1;
    if (!sh.cur || sh.cur.length !== 2 * ny) sh.cur = new Float32Array(2 * ny).fill(NaN);
    const cur = sh.cur, snap = this.pinSnap;
    for (let j = 0; j < ny; j++) {
      // the outer edge: sewn in place (it slides away when the halves part)
      const ko = j * nx + iOut;
      pins.push([ko, r[2 * ko] + dir * away, r[2 * ko + 1], 0, 1]);
      // the zipped edge: held to the seam; the parted edge, pulled apart and lifted
      const ki = j * nx + iIn, y = r[2 * ki + 1];
      const [d, z] = this.#part(sy - y);
      const wx = d === 0 ? this.cx : this.cx + dir * (d + away * 1.04), wz = d === 0 ? 0 : z * (1 - out * 0.6);
      // the edge follows where it should be on a short lag, never in one jump: a slider
      // flung up and down would otherwise yank rows across in a single step, and the
      // cloth would whip and tangle
      let x = cur[2 * j], zz = cur[2 * j + 1];
      if (snap || !Number.isFinite(x)) { x = wx; zz = wz; } else {
        const k = 1 - Math.exp(-this.pinDt / 0.04), m = 1500 * this.pinDt;
        x += clamp((wx - x) * k, -m, m); zz += clamp((wz - zz) * k, -m, m);
      }
      cur[2 * j] = x; cur[2 * j + 1] = zz;
      pins.push([ki, x, y, zz, d === 0 ? 1 : out > 0 ? 0.14 : 0.3]);
    }
    // zipped cloth lies flat again: a fold the slider zips back over smooths out as it passes
    // (and once it's zipped all the way and let go, all of it does), so no crumple gets trapped
    if (this.state === "closed") {
      const all = !this.drag && this.s < 0.03 ? 0.04 * (1 - this.s / 0.03) : 0;
      for (let k = 0; k < S.n; k++) {
        const below = r[2 * k + 1] - sy - 14;
        const w = Math.max(all, below > 0 ? 0.035 * Math.min(1, below / 40) : 0);
        if (w > 0) pins.push([k, r[2 * k], r[2 * k + 1], 0, w]);
      }
    }
    return pins;
  }

  // ------------------------------------------------------------ input

  #pivot() { return [this.cx, this.#sy + Zipper.HINGE]; }

  #local(e) {
    const r = this.root.getBoundingClientRect();
    return [e.clientX - r.left, e.clientY - r.top];
  }

  #down(e) {
    if (this.state !== "closed" || e.button > 0) return;
    e.preventDefault();
    this.pull.focus({ preventScroll: true, focusVisible: false });
    if (this.sound) this.audio.wake();
    const [x, y] = this.#local(e), [, py] = this.#pivot();
    // held where it was grabbed: the slider tracks the finger 1:1 along the seam, at that distance
    this.drag = { id: e.pointerId, off: y - py, x, y };
    this.anim = null;
    this.root.setPointerCapture?.(e.pointerId);
    this.root.setAttribute("data-dragging", "");
    this.#wake();
  }

  #move(e) {
    const d = this.drag;
    if (!d || e.pointerId !== d.id) return;
    [d.x, d.y] = this.#local(e);
  }

  #up(e) {
    const d = this.drag;
    if (!d || (e.pointerId !== undefined && e.pointerId !== d.id)) return;
    this.drag = null;
    this.root.removeAttribute("data-dragging");
    if (this.state !== "closed") return;
    // where it was headed: past halfway (or flung there) it runs on to the bottom, otherwise back up
    const ahead = this.s + this.vs * 0.22;
    this.anim = { ...(ahead > 0.5 || (this.vs > 1.1 && this.s > 0.12) ? { to: 1, mode: "run" } : { to: 0, mode: "back" }), v: this.vs };
    this.#wake();
  }

  #key(e) {
    if (this.state !== "closed") return;
    const step = 0.1;
    const to = { ArrowDown: this.s + step, ArrowRight: this.s + step, ArrowUp: this.s - step, ArrowLeft: this.s - step, Home: 0, End: 1, PageDown: 1, PageUp: 0 }[e.key];
    const all = e.key === "Enter" || e.key === " ";
    if (to === undefined && !all) return;
    e.preventDefault();
    if (this.sound) this.audio.wake();
    if (all || to >= 1) this.anim = { to: 1, mode: "run", v: this.vs };
    else this.anim = { to: clamp(to, 0, 1), mode: "key", v: this.vs };
    this.#wake();
  }

  // ------------------------------------------------------------ the loop

  #wake() {
    this.quiet = 0;
    if (!this.raf) { this.last = performance.now(); this.raf = requestAnimationFrame(this.frame); }
  }

  frame(now) {
    const dt = Math.min(0.05, Math.max(0.001, (now - this.last) / 1000));
    this.last = now;
    const s0 = this.s, v0 = this.vs;
    const track = this.y1 - this.y0;

    if (this.state === "closed") {
      if (this.drag) this.#follow();
      else if (this.anim) this.#run(dt);
      else this.vs *= Math.exp(-12 * dt);
      if (this.drag) this.vs = lerp(this.vs, (this.s - s0) / dt, 0.35);
      else if (this.anim) this.vs = this.anim.v;
    }
    const acc = ((this.vs - v0) / dt) * track;
    this.pinDt = dt;

    // the teeth parted (or closed) since the last frame: a tick each
    const tooth = Math.floor((this.s * track) / Zipper.PITCH);
    const n = Math.abs(tooth - this.teeth);
    if (n && this.state === "closed") {
      if (this.sound) this.audio.ticks(n, dt, Math.abs(this.vs) * track);
      if (this.haptics && this.drag && tooth % 4 === 0) navigator.vibrate?.(2);
    }
    this.teeth = tooth;

    // reached the bottom: the halves part
    if (this.state === "closed" && this.s >= 1 && (this.drag || this.anim?.to === 1)) this.#separate(Math.abs(this.vs));

    // the flaps sliding away, or back
    if (this.state === "revealing") {
      this.outT += dt;
      this.out = clamp(this.outT / (this.reduce.matches ? 0.25 : 0.95), 0, 1);
      if (this.out >= 1) this.#opened();
    } else if (this.state === "closing") {
      this.outT += dt;
      const k = clamp(this.outT / (this.reduce.matches ? 0.25 : 0.8), 0, 1);
      this.out = this.out0 * (1 - k);
      if (k >= 1) {
        this.state = "closed";
        this.out = 0;
        this.anim = Zipper.#zipUp(1);
        this.root.removeAttribute("data-away");
      }
    }
    this.root.style.setProperty("--zip-open", (this.state === "open" ? 1 : easeInOut(this.out)).toFixed(3));

    this.#swing(dt, acc);

    // the cloth
    let moving = 0;
    if (this.gl && this.state !== "open") {
      this.sheets.forEach((sh, i) => {
        sh.step(dt, this.#pins(i));
        const { p, pp } = sh.S;
        for (let k = 0; k < p.length; k += 9) moving = Math.max(moving, Math.abs(p[k] - pp[k]) + Math.abs(p[k + 1] - pp[k + 1]) + Math.abs(p[k + 2] - pp[k + 2]));
      });
    }
    this.#draw(dt);

    // asleep once nothing moves
    const busy = this.drag || this.anim || this.state === "revealing" || this.state === "closing" || this.press > 0.01 ||
      Math.abs(this.th) > 0.002 || Math.abs(this.om) > 0.01 || moving > 0.004;
    this.quiet = busy ? 0 : this.quiet + 1;
    if (this.quiet > 20) { this.raf = 0; return; }
    this.raf = requestAnimationFrame(this.frame);
  }

  /** Dragging: the slider follows the finger 1:1 along the seam (up or down, no slack to take up first). */
  #follow() {
    const d = this.drag;
    const y = d.y - d.off - Zipper.HINGE;
    this.s = clamp((y - this.y0) / (this.y1 - this.y0), 0, 1);
    this.press = Math.min(1, this.press + 0.25);
  }

  /** On its own: run to the bottom (picking up speed, like a zip let go of), back to the top, or to a key's step. */
  #run(dt) {
    const a = this.anim;
    this.press = Math.max(0, this.press - dt * 6);
    if (a.mode === "zip") {
      // zipped up by hand: easing in, a steady pull, easing onto the top stop
      a.t += dt;
      const k = clamp(a.t / a.dur, 0, 1), e = k * k * k * (k * (k * 6 - 15) + 10), was = this.s;
      this.s = a.from + (a.to - a.from) * e;
      a.v = (this.s - was) / dt;
      if (k >= 1) {
        if (this.sound) this.audio.clack(0.25);
        this.om += (Math.random() < 0.5 ? -1 : 1) * 1.5;
        this.s = a.to; this.anim = null; this.vs = 0;
      }
      return;
    }
    if (a.mode === "run") {
      a.v = Math.max(a.v, 0.35) + dt * 5.5;
      this.s = Math.min(1, this.s + a.v * dt);
      return;
    }
    // a spring there, a touch under-damped: it seats with the smallest settle
    const w = a.mode === "back" ? 15 : 20;
    a.v += (-w * w * (this.s - a.to) - 2 * 0.86 * w * a.v) * dt;
    this.s += a.v * dt;
    if (this.s <= 0) {
      // the top stop: a soft knock, and the pull jumps on its hinge
      if (a.v < -0.25) {
        if (this.sound) this.audio.clack(0.3);
        this.om += (Math.random() < 0.5 ? -1 : 1) * 3.5;
      }
      this.s = 0; a.v = 0;
    }
    this.s = Math.min(1, this.s);
    if (Math.abs(this.s - a.to) < 0.0008 && Math.abs(a.v) < 0.01) { this.s = a.to; this.anim = null; this.vs = 0; }
  }

  /** Zipping it up from s on its own, at a hand's pace (the cloth keeps up with the slider). */
  static #zipUp(s) { return { to: 0, mode: "zip", from: s, t: 0, dur: 0.45 + 0.95 * s, v: 0 }; }

  #separate(speed) {
    this.s = 1;
    this.anim = null;
    this.drag = null;
    this.root.removeAttribute("data-dragging");
    this.state = "revealing";
    this.outT = 0;
    if (this.sound) this.audio.clack(clamp(0.6 + speed * 0.3, 0.6, 1));
    if (this.haptics) navigator.vibrate?.(14);
    // the pull is flung by the stop
    this.om += (Math.random() < 0.5 ? -1 : 1) * (6 + speed * 3);
    this.root.setAttribute("data-away", "");
    this.onOpenChange?.(true);
  }

  #opened() {
    this.state = "open";
    this.out = 1;
    this.root.setAttribute("data-open", "");
    this.#setInert();
  }

  #setInert() {
    if (this.content) this.content.inert = this.state !== "open";
    this.pull.tabIndex = this.state === "closed" ? 0 : -1;
    this.pull.setAttribute("aria-valuenow", String(Math.round(this.s * 100)));
  }

  /** The pull: aimed at the finger while held (on a stiff spring), a damped pendulum when let go. */
  #swing(dt, acc) {
    const d = this.drag;
    const n = Math.max(1, Math.ceil(dt / 0.004)), h = dt / n;
    let target = null;
    if (d) {
      const [px, py] = this.#pivot();
      const dx = d.x - px, dy = Math.max(12, d.y - py);
      target = clamp(Math.atan2(-dx, dy), -1.25, 1.25);
    }
    for (let i = 0; i < n; i++) {
      let a;
      if (target !== null) {
        let e = target - this.th;
        e = Math.atan2(Math.sin(e), Math.cos(e));
        a = 700 * e - 2 * 0.7 * Math.sqrt(700) * this.om;
      } else {
        // gravity (plus the slider's own acceleration) pulls it back to hanging; air and the hinge damp it
        const g = clamp(2600 - acc * 0.6, 400, 6000);
        a = -(g / 22) * Math.sin(this.th) - 3.4 * this.om;
      }
      this.om += a * h;
      this.th += this.om * h;
    }
    this.th = Math.atan2(Math.sin(this.th), Math.cos(this.th));
    if (!d) this.press = Math.max(0, this.press - dt * 5);
  }

  // ------------------------------------------------------------ drawing

  /** The parted edges as drawn: for each side, a point and its inward normal for any rest y. */
  #edges() {
    const out = [];
    for (let side = 0; side < 2; side++) {
      const pts = [];
      if (this.gl) {
        const sh = this.sheets[side], S = sh.S, { nx, ny, box } = S, rp = S.rp;
        const i = side ? 0 : nx - 1, F = ClothSheet.F, cx = box.x + box.w / 2, cy = box.y + box.h / 2;
        for (let j = 0; j < ny; j++) {
          const k = 3 * (j * nx + i), z = rp[k + 2], f = F / (F - z);
          pts.push([cx + (rp[k] - cx) * f, cy + (rp[k + 1] - cy) * f, z]);
        }
        out.push({ pts, y0: box.y, dy: S.sy });
      } else {
        // no cloth to ride: the edges are worked out from the same parting
        const dir = side ? 1 : -1, away = easeInOut(this.out) * (this.cx + 40), sy = this.state === "closed" ? this.#sy : this.y1 + 400;
        const y0 = -Zipper.PAD, dy = 6;
        for (let y = y0; y <= this.H + Zipper.PAD; y += dy) {
          const [d] = this.#part(sy - y);
          pts.push([this.cx + dir * (d + away), y, 0]);
        }
        out.push({ pts, y0, dy });
      }
    }
    return out;
  }

  static #at(e, y) {
    const { pts, y0, dy } = e;
    const u = clamp((y - y0) / dy, 0, pts.length - 1.001), j = Math.floor(u), t = u - j;
    const a = pts[j], b = pts[j + 1];
    const x = lerp(a[0], b[0], t), yy = lerp(a[1], b[1], t);
    const tx = b[0] - a[0], ty = b[1] - a[1], l = Math.hypot(tx, ty) || 1;
    return [x, yy, tx / l, ty / l];
  }

  #draw() {
    if (this.gl && this.state !== "open") for (const sh of this.sheets) sh.draw();
    const g = this.g2, { dpr, W, H, cx, col } = this;
    g.setTransform(dpr, 0, 0, dpr, 0, 0);
    g.clearRect(0, 0, W, H);
    if (this.state === "open") return;
    const E = this.#edges();
    if (!this.gl) this.#flaps(E);
    const sy = this.#sy;
    const away = this.state !== "closed";
    const top = this.y0, bot = this.y1;

    // the shadow the parted cloth casts into the opening
    if (sy > top + 1 || away) {
      g.save();
      g.beginPath();
      const step = 3, yTop = -Zipper.PAD, yBot = away ? H + Zipper.PAD : sy;
      for (let y = yTop; y <= yBot; y += step) { const [x, yy] = Zipper.#at(E[0], y); if (y === yTop) g.moveTo(x, yy); else g.lineTo(x, yy); }
      for (let y = yBot; y >= yTop; y -= step) { const [x, yy] = Zipper.#at(E[1], y); g.lineTo(x, yy); }
      g.closePath();
      g.clip();
      g.shadowColor = col.shade;
      g.shadowBlur = 16;
      g.lineWidth = 14;
      g.strokeStyle = "#000";
      for (let side = 0; side < 2; side++) {
        g.beginPath();
        for (let y = yTop; y <= yBot + step; y += step) {
          const [x, yy, tx, ty] = Zipper.#at(E[side], y);
          const nx = side ? -ty : ty, ny = side ? tx : -tx;
          const X = x - nx * 9, Y = yy - ny * 9;
          if (y === yTop) g.moveTo(X, Y); else g.lineTo(X, Y);
        }
        g.stroke();
      }
      g.restore();
    }

    // the tape along each edge, and its stitching
    for (let side = 0; side < 2; side++) {
      const yA = top - 8, yB = bot + 8;
      g.beginPath();
      for (let y = yA; y <= yB; y += 4) {
        const [x, yy, tx, ty] = Zipper.#at(E[side], y);
        const nx = side ? -ty : ty, ny = side ? tx : -tx;
        if (y === yA) g.moveTo(x - nx * 8, yy - ny * 8); else g.lineTo(x - nx * 8, yy - ny * 8);
      }
      for (let y = yB; y >= yA; y -= 4) { const [x, yy] = Zipper.#at(E[side], y); g.lineTo(x, yy); }
      g.closePath();
      g.fillStyle = col.tape;
      g.fill();
      g.beginPath();
      for (let y = yA + 2; y <= yB - 2; y += 4) {
        const [x, yy, tx, ty] = Zipper.#at(E[side], y);
        const nx = side ? -ty : ty, ny = side ? tx : -tx;
        g.moveTo(x - nx * 6.5 - tx * 1.1, yy - ny * 6.5 - ty * 1.1);
        g.lineTo(x - nx * 6.5 + tx * 1.1, yy - ny * 6.5 + ty * 1.1);
      }
      g.strokeStyle = col.stitch;
      g.lineWidth = 0.9;
      g.stroke();
    }

    // the teeth: sides alternate; zipped they interlock across the seam, parted they ride their edge
    const P = Zipper.PITCH;
    for (let y = top, k = 0; y <= bot; y += P, k++) {
      const side = k % 2;
      const [x, yy, tx, ty] = Zipper.#at(E[side], y);
      const nx = side ? -ty : ty, ny = side ? tx : -tx;
      // just leaving the slider, a tooth tips outward as it parts
      const o = sy - y;
      const tip = !away && o > 0 ? Math.exp(-o / 10) * 0.5 : 0;
      this.#tooth(g, x, yy, nx, ny, tx, ty, side, tip);
    }
    // the stops: two small bars at the top, a box at the bottom
    if (!away) {
      for (let side = 0; side < 2; side++) {
        const [x, yy, tx, ty] = Zipper.#at(E[side], top - 5);
        const nx = side ? -ty : ty, ny = side ? tx : -tx;
        this.#bar(g, x - nx * 2, yy - ny * 2, nx, ny, 7, 3.2);
      }
      this.#bar(g, cx, bot + 6, 1, 0, 14, 7);
    }

    // the slider and its pull
    let sx = cx, syy = sy, ang = 0;
    if (away) {
      const [x, yy, tx, ty] = Zipper.#at(E[0], bot);
      sx = x; syy = yy; ang = Math.atan2(-tx, ty);
    }
    this.#slider(g, sx, syy, ang);
  }

  /** No cloth (no WebGL 2): the flaps are the plain fallback panels, cut along the edges. */
  #flaps(E) {
    const flaps = this.root.querySelectorAll(".zip__flap");
    for (let side = 0; side < 2; side++) {
      const pts = [];
      for (let y = -Zipper.PAD; y <= this.H + Zipper.PAD; y += 6) { const [x, yy] = Zipper.#at(E[side], y); pts.push(`${x.toFixed(1)}px ${yy.toFixed(1)}px`); }
      const edge = side ? `${this.W + 40}px` : "-40px";
      flaps[side].style.clipPath = `polygon(${edge} -40px, ${pts.join(", ")}, ${edge} ${this.H + 40}px)`;
    }
  }

  #metal(g, x0, y0, x1, y1) {
    const gr = g.createLinearGradient(x0, y0, x1, y1);
    gr.addColorStop(0, this.col.metalHi);
    gr.addColorStop(0.55, this.col.metalLo);
    gr.addColorStop(1, this.col.metalHi);
    return gr;
  }

  #tooth(g, x, y, nx, ny, tx, ty, side, tip) {
    // from the tape (back) to past the edge (front), a little rounded block
    const back = 5.2, front = 2.6, half = 1.45;
    const c = Math.cos(tip * (side ? -1 : 1)), s = Math.sin(tip * (side ? -1 : 1));
    const ax = nx * c - ny * s, ay = nx * s + ny * c;
    const bx = -ay, by = ax;
    g.save();
    g.setTransform(this.dpr * ax, this.dpr * ay, this.dpr * bx, this.dpr * by, this.dpr * x, this.dpr * y);
    const gr = g.createLinearGradient(0, -half, 0, half);
    gr.addColorStop(0, this.col.tooth);
    gr.addColorStop(1, this.col.toothLo);
    g.fillStyle = gr;
    g.beginPath();
    g.roundRect(-back, -half, back + front, half * 2, [0.6, 1.3, 1.3, 0.6]);
    g.fill();
    g.fillStyle = "rgb(0 0 0 / 0.25)";
    g.fillRect(-back, half - 0.5, back + front - 0.6, 0.5);
    g.restore();
    void tx; void ty;
  }

  #bar(g, x, y, nx, ny, len, thick) {
    g.save();
    g.setTransform(this.dpr * nx, this.dpr * ny, -this.dpr * ny, this.dpr * nx, this.dpr * x, this.dpr * y);
    g.fillStyle = this.#metal(g, 0, -thick / 2, 0, thick / 2);
    g.beginPath();
    g.roundRect(-len / 2, -thick / 2, len, thick, 1.2);
    g.fill();
    g.restore();
  }

  #slider(g, x, y, ang) {
    const { dpr, col } = this;
    const lift = this.press;
    g.save();
    g.setTransform(dpr, 0, 0, dpr, dpr * x, dpr * y);
    g.rotate(ang);
    // the body: wide where the teeth come in parted (above), narrow where they leave zipped
    g.shadowColor = "rgb(0 0 0 / 0.45)";
    g.shadowBlur = 5; g.shadowOffsetY = 1.5;
    g.beginPath();
    g.moveTo(-11, -15);
    g.quadraticCurveTo(-11.5, -17.5, -8.5, -17.5);
    g.lineTo(8.5, -17.5);
    g.quadraticCurveTo(11.5, -17.5, 11, -15);
    g.lineTo(7.5, 9);
    g.quadraticCurveTo(7, 12, 4, 12);
    g.lineTo(-4, 12);
    g.quadraticCurveTo(-7, 12, -7.5, 9);
    g.closePath();
    g.fillStyle = this.#metal(g, -11, 0, 11, 0);
    g.fill();
    g.shadowColor = "transparent";
    g.strokeStyle = col.metalEdge;
    g.lineWidth = 0.8;
    g.stroke();
    // a ridge down its face, and the lug the pull hangs from
    g.fillStyle = "rgb(255 255 255 / 0.35)";
    g.fillRect(-0.5, -15, 1, 10);
    g.beginPath();
    g.arc(0, Zipper.HINGE, 3.6, 0, Math.PI * 2);
    g.fillStyle = this.#metal(g, -3.6, 0, 3.6, 0);
    g.fill();
    g.stroke();

    // the pull: hinged on the lug, swinging; lifted (bigger shadow, a touch larger) while held
    g.translate(0, Zipper.HINGE);
    g.rotate(this.th - ang);
    const L = Zipper.TAB, sc = 1 + 0.06 * lift;
    g.scale(sc, sc);
    g.shadowColor = `rgb(0 0 0 / ${0.4 + 0.15 * lift})`;
    g.shadowBlur = 4 + 8 * lift;
    g.shadowOffsetY = 1.5 + 4 * lift;
    g.beginPath();
    // outline (a rounded paddle) and its slot, cut out (even-odd)
    g.moveTo(-5, -3);
    g.quadraticCurveTo(0, -6.5, 5, -3);
    g.lineTo(8, L - 8);
    g.quadraticCurveTo(8.5, L, 0, L);
    g.quadraticCurveTo(-8.5, L, -8, L - 8);
    g.closePath();
    g.roundRect(-3.2, L - 17, 6.4, 10, 3.2);
    g.fillStyle = this.#metal(g, -8, 0, 8, 0);
    g.fill("evenodd");
    g.shadowColor = "transparent";
    g.strokeStyle = col.metalEdge;
    g.lineWidth = 0.8;
    g.stroke();
    // a highlight along its length
    g.beginPath();
    g.moveTo(-3.5, 2); g.lineTo(-5.2, L - 19);
    g.strokeStyle = "rgb(255 255 255 / 0.45)";
    g.lineWidth = 1;
    g.stroke();
    g.restore();

    // the grab area follows the pull (for the pointer, and focus for the keyboard)
    const px = x - Math.sin(this.th) * (L / 2), py = y + Zipper.HINGE + Math.cos(this.th) * (L / 2);
    this.pull.style.transform = `translate(${(px - 24).toFixed(1)}px, ${(py - 30).toFixed(1)}px)`;
    this.pull.setAttribute("aria-valuenow", String(Math.round(this.s * 100)));
  }
}
