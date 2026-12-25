import { ClothDrop } from "./cloth-drop";
import { Dither } from "./dither";

// text that goes into HTML (the title and places can come from data)
const esc = s => String(s).replace(/[&<>"]/g, c => ({ "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;" })[c]);

/*
 * map-engine.js — a folded map (see map.css). Needs cloth-drop.js.
 *
 *   const map = new FoldMap(el, { onChange: open => … });
 *   map.open(); map.close();          // unfold / fold back up
 *
 * One sheet of cloth folded like a walking map: rolled in thirds, then in
 * half, with a cover printed on the back. Click the packet and it opens a
 * fold at a time (ClothDrop fold), lies flat and hands off to the live map.
 * On the map, the pin is a drop you drag (goo): it chases your finger with a
 * little give, stretches along its speed, leans into the turn, and lands
 * with a squash and a wobble. Drop it near a place and it hops onto it, and
 * the place's card pops out above it as cloth. Arrow keys hop it place to
 * place. Dost: the sheet is a made-up town of errands, printed in one ink like
 * a block print. The sheet has a size of its own (wide, or tall for a phone),
 * each place has a sign, and its card holds a sentence with its language.
 */
export class FoldMap {
  static METRE = 0.26;                  // px per metre: the 52 px scale bar is 200 m
  // The signs of the places, one letter for one pixel: # is printed, o is the colour of the trail. The key is the place's id.
  static SIGNS = {
    home: [".....#.....", "....###....", "...#####...", "..#######..", ".#########.", "###########", ".#.......#.", ".#..ooo..#.", ".#..ooo..#.", ".#########."],
    post: ["###########", "##.......##", "#.#.....#.#", "#..#...#..#", "#...#.#...#", "#....o....#", "#.........#", "###########"],
    kirana: ["###########", "#o#o#o#o#o#", "###########", ".#.......#.", ".#.##.##.#.", ".#.##.##.#.", ".#.......#.", ".#########."],
    chai: ["...o..o....", "..o..o.....", "...o..o....", ".#######...", ".#######.#.", ".#######.#.", ".#######.#.", "..#####....", "#########.."],
    bazaar: [".....#.....", ".#########.", ".#...#...#.", ".#...#...#.", "###..#..ooo", "###..#..ooo", ".....#.....", "...#####..."],
    bijli: [".....oooo..", "....oooo...", "...oooo....", "..ooooooo..", ".....oooo..", "....oooo...", "...oooo....", "..ooo......", ".oo........"],
    clock: ["....###....", "...#####...", "..##...##..", "..#..o..#..", "..#.oo..#..", "..#.....#..", "..##...##..", "...#####...", "...#####...", "..#######.."],
    office: [".######....", ".#....##...", ".#.oo.#.#..", ".#....####.", ".#.#####.#.", ".#.......#.", ".#.#####.#.", ".#.......#.", ".#########."],
    music: ["....#######", "....#.....#", "....#######", "....#.....#", "....#.....#", "..###...###", ".####..####", ".###...###."],
  };
  static PIN = { drag: { w: 34, z: 0.78 }, glide: { w: 17, z: 0.85 }, lift: 12, g: 1900,
                 squash: { w: 23, z: 0.28 }, lean: { w: 17, z: 0.42 } };

  /**
   * @param {HTMLElement} root
   * @param {{ places?: { id: string, name: string, kind: string, x: number, y: number, note: string, lang?: string, side?: string }[],
   *   trail?: string[], title?: string, width?: number, height?: number, onChange?: (open: boolean) => void,
   *   onPlace?: (id: string) => void }} [options]
   */
  constructor(root, { places = [], trail = [], title = "Errand town", width = 600, height = 400, onChange, onPlace } = {}) {
    this.root = root;
    this.places = places;
    this.trail = trail.map(id => places.find(p => p.id === id)).filter(Boolean);
    this.title = title;
    this.W = width;
    this.H = height;
    root.style.setProperty("--map-w", width + "px");
    root.style.setProperty("--map-h", height + "px");
    this.onChange = onChange;
    this.onPlace = onPlace;
    this.reduce = matchMedia("(prefers-reduced-motion: reduce)");
    this.#build();
    this.#pinInit();
    this.#cardInit();

    const { W, H } = this;
    this.veil = new ClothDrop({ root, body: this.body, inner: this.inner, stage: this.stage, canvas: this.stage.firstChild,
                                tuck: 0, mesh: ClothDrop.foldMesh(W, H), shade: "smooth", pad: 260 });
    this.veil.onFoldShape = b => this.#shape(b);
    this.veil.onUnfolded = () => this.#opened();
    this.veil.onFolded = () => { this.root.setAttribute("data-folded", ""); this.#packetAt(this.box); };

    this.packet.addEventListener("click", () => this.open(true));
    this.#grabbing();
    this.packet.addEventListener("pointerenter", e => { if (e.pointerType === "mouse") this.veil.peek(true); });
    this.packet.addEventListener("pointerleave", () => this.veil.peek(false));
    this.ready = this.#start();
  }

  get isOpen() { return this.wantOpen === true; }

  /** Dost: send the pin to a place, for a list of places beside the map. */
  go(id) {
    const p = this.places.find(q => q.id === id);
    if (!p) return;
    if (this.root.hasAttribute("data-open")) this.#hop(p);
    else { this.pending = p; this.open(); }                  // folded: it opens first, then the pin goes
  }

  #opened() {
    this.root.setAttribute("data-open", "");
    if (this.pending) this.#hop(this.pending);
    this.pending = null;
  }

  /** The map's inks, from its CSS (--map-* and the theme's text): dark paper by default, light paper in light mode. */
  #pal() {
    const cs = getComputedStyle(this.root), v = n => cs.getPropertyValue(n).trim();
    const rgb = (v("--map-ink-rgb") || "232 232 232").split(/\s+/).join(",");
    return {
      ink: v("--map-ink") || "#e8e8e8", inkRgb: rgb, relief: v("--map-relief") || v("--map-ink") || "#e6e6e6", accent: v("--map-accent") || "#ff7a1a",
      back: v("--map-back") || "#272727", cover: v("--map-cover") || "#2e2e2e", coverInk: v("--map-cover-ink") || "#d8d8d8",
      threadA: v("--map-thread-a") || "rgba(255,255,255,0.022)", threadB: v("--map-thread-b") || "rgba(0,0,0,0.05)",
      // Dost: the words printed on the back have their own colours, because the sheet is dark in both themes
      text: v("--map-text") || v("--fabric-text") || "#e0e0e0", mid: v("--map-text-mid") || v("--fabric-text-mid") || "rgba(224,224,224,0.6)",
    };
  }

  async #start() {
    await Promise.all([document.fonts.load("500 16px Geist"), document.fonts.load('26px "Jersey 10"')]).catch(() => {});
    await this.terrain.decode?.().catch(() => {});
    if (this.destroyed) return;                              // (taken down while it was getting ready)
    this.veil.setBack(this.#back());
    if (!this.veil.gl) {                                     // no WebGL: just the map
      this.root.setAttribute("data-ready", "");
      this.#shape([0, 0, this.W, this.H]);
      this.wantOpen = true;
      return;
    }
    await this.veil.folded();
    if (this.destroyed) return;
    this.root.setAttribute("data-folded", "");
    this.root.setAttribute("data-ready", "");
    this.#packetAt(this.box);
  }

  /**
   * Stop everything it has running (the pin, the cloth's frames and timers)
   * and let its two WebGL contexts go. The component calls it on unmount.
   */
  destroy() {
    this.destroyed = true;
    this.#pinStop();
    for (const c of [this.veil, this.card]) {
      c.token++;                                             // anything it was getting ready for: dropped
      cancelAnimationFrame(c.raf); cancelAnimationFrame(c.craf); cancelAnimationFrame(c.uraf);
      clearTimeout(c.fadeT); clearTimeout(c.preT);
      c.gl?.getExtension("WEBGL_lose_context")?.loseContext();
    }
  }

  /** Unfold it. Dost: the pin takes the focus only when a click on the packet opened it, not when the page did. */
  async open(focus = false) {
    await this.ready;
    if (this.destroyed || this.wantOpen) return;   // (taken down while it was getting ready)
    this.wantOpen = true;
    this.root.removeAttribute("data-folded");
    this.onChange?.(true);
    if (this.reduce.matches) { this.veil.cut(); this.#shape([0, 0, this.W, this.H]); this.#opened(); return; }
    this.veil.unfold();
    // focus goes onto the map: the pin is the thing to use
    if (focus) setTimeout(() => this.drop.focus({ preventScroll: true, focusVisible: false }), 30);
  }

  /** Fold it back up. */
  async close() {
    await this.ready;
    if (this.destroyed || !this.wantOpen) return;
    this.wantOpen = false;
    this.root.removeAttribute("data-open");
    this.onChange?.(false);
    this.card.unpop();
    this.#pinStop();
    if (this.reduce.matches) { await this.veil.folded(); this.root.setAttribute("data-folded", ""); this.#packetAt(this.box); return; }
    this.veil.fold();
  }

  /**
   * Once open, the map is cloth to grab and pull: press anywhere on it (not
   * the pin) and that point of the sheet follows your hand, lifting as you
   * pull; fold a corner over, bunch it up; on release it relaxes and lies flat.
   */
  #grabbing() {
    this.root.addEventListener("pointerdown", async e => {
      if (e.button !== 0 || !this.root.hasAttribute("data-open")) return;
      if (e.target.closest(".fmap__drop, .fmap-card, .fmap__packet")) return;
      e.preventDefault();
      const id = e.pointerId, at = ev => { const r = this.root.getBoundingClientRect(); return [ev.clientX - r.left, ev.clientY - r.top]; };
      let last = at(e), up = false;
      const move = ev => { if (ev.pointerId === id) { last = at(ev); this.veil.drag(...last); } };
      const end = ev => {
        if (ev.pointerId !== id) return;
        up = true;
        removeEventListener("pointermove", move, true);
        removeEventListener("pointerup", end, true);
        removeEventListener("pointercancel", end, true);
        this.root.removeAttribute("data-held");
        this.veil.release();
      };
      addEventListener("pointermove", move, true);
      addEventListener("pointerup", end, true);
      addEventListener("pointercancel", end, true);
      this.root.setAttribute("data-held", "");
      this.card.unpop();
      const ok = await this.veil.grab(...last);
      if (!ok) { this.root.removeAttribute("data-held"); return; }
      this.veil.drag(...last);
      if (up) this.veil.release();                   // let go while it was getting ready
    });
  }

  // ---------------------------------------------------------------- the sheet's footprint

  /** Where the sheet lies on the table right now (the folded packet is what you click). */
  #shape(b) { this.box = b; }

  #packetAt(b) {
    if (!b) return;
    Object.assign(this.packet.style, {
      left: b[0] + "px", top: b[1] + "px", width: b[2] - b[0] + "px", height: b[3] - b[1] + "px",
    });
  }

  // ---------------------------------------------------------------- markup

  #build() {
    const { W, H } = this, r = this.root, el = (tag, cls, html = "") => {
      const e = document.createElement(tag); if (cls) e.className = cls; e.innerHTML = html; return e;
    };
    r.setAttribute("role", "region");
    r.setAttribute("aria-label", `${this.title}, a folded map`);
    this.body = el("div", "fmap__body");
    this.inner = el("div", "fmap__inner");
    this.terrain = el("img", "fmap__terrain"); this.terrain.alt = "";
    const pal = this.#pal();
    this.terrain.src = FoldMap.town(W, H, this.places, pal.relief, pal.accent);
    const trail = `<svg class="fmap__trail" viewBox="0 0 ${W} ${H}" aria-hidden="true"><path class="halo" d="${FoldMap.#trail(this.trail)}"/><path class="line" d="${FoldMap.#trail(this.trail)}"/></svg>`;
    this.inner.append(this.terrain);
    this.inner.insertAdjacentHTML("beforeend", trail +
      `<div class="fmap__title"><span class="fmap__name">${esc(this.title)}</span><span class="fmap__kind">The walk you never take</span></div>` +
      `<div class="fmap__north" aria-hidden="true"><svg viewBox="0 0 12 18"><path d="M6 1 L10.5 16 L6 12.5 L1.5 16 Z" fill="none" stroke="currentColor" stroke-width="1.2" stroke-linejoin="round"/><path d="M6 1 L6 12.5 L1.5 16 Z" fill="currentColor"/></svg>N</div>` +
      `<div class="fmap__scale" aria-hidden="true"><i></i><span><b>0</b><b>200 m</b></span></div>`);
    for (const p of this.places) {
      const s = el("span", "fmap__place", p.name);
      s.style.left = p.x + "px"; s.style.top = p.y + "px";
      if (p.side) s.dataset.side = p.side;
      this.inner.append(s);
    }
    this.body.append(this.inner);
    this.stage = el("div", "cloth fmap__cloth", "<canvas></canvas>"); this.stage.setAttribute("aria-hidden", "true");
    this.packet = el("button", "fmap__packet"); this.packet.type = "button";
    this.packet.setAttribute("aria-label", `Unfold the map of ${this.title}`);
    r.append(this.body, this.stage, this.packet);
  }

  /** A smooth path through the places, in order (Catmull-Rom as cubic Béziers). */
  static #trail(ps) {
    const P = ps.map(p => [p.x, p.y]);
    if (P.length < 1) return "";
    let d = `M${P[0][0]} ${P[0][1]}`;
    for (let i = 0; i < P.length - 1; i++) {
      const a = P[i - 1] || P[i], b = P[i], c = P[i + 1], e = P[i + 2] || c;
      d += ` C${(b[0] + (c[0] - a[0]) / 6).toFixed(1)} ${(b[1] + (c[1] - a[1]) / 6).toFixed(1)} ` +
           `${(c[0] - (e[0] - b[0]) / 6).toFixed(1)} ${(c[1] - (e[1] - b[1]) / 6).toFixed(1)} ${c[0]} ${c[1]}`;
    }
    return d;
  }

  // ---------------------------------------------------------------- the city (dither)

  /**
   * The cloth's weave: very faint threads both ways, so it reads as fabric
   * up close and as a plain surface from a step back. (The live map has the
   * same weave in CSS, so the cloth and the live map match at the hand-off.)
   */
  /** The weave's two thread colours (the theme's: set from the map's CSS before it's drawn). */
  static threads = ["rgba(255,255,255,0.022)", "rgba(0,0,0,0.05)"];

  static weave(g, W, H, x = 0, y = 0, w = W, h = H) {
    g.save();
    g.beginPath(); g.rect(x, y, w, h); g.clip();
    g.fillStyle = FoldMap.threads[0];
    for (let k = Math.ceil(y / 3) * 3; k < y + h; k += 3) g.fillRect(x, k, w, 1);
    g.fillStyle = FoldMap.threads[1];
    for (let k = Math.ceil(x / 3) * 3 + 1; k < x + w; k += 3) g.fillRect(k, y, 1, h);
    g.restore();
  }

  /**
   * Dost: the made-up town, printed in one ink like a block print. Crooked lanes, blocks of small houses that
   * thin out toward the edge, a tank, a maidan and trees. Each place gets a clear patch and its sign. Deterministic.
   */
  static town(W, H, places, ink = "#e6e6e6", accent = "#ff7a1a") {
    const dpr = Math.max(1, Math.min(2, devicePixelRatio || 1)), cell = 2;
    const cv = document.createElement("canvas");
    cv.width = Math.round(W * dpr); cv.height = Math.round(H * dpr);
    const g = cv.getContext("2d");
    g.scale(dpr, dpr);
    g.fillStyle = ink;
    const BAYER = Dither.T4;
    const hash = (i, j) => { let n = Math.imul(i, 374761393) + Math.imul(j, 668265263); n = Math.imul(n ^ (n >>> 13), 1274126177); return ((n ^ (n >>> 16)) >>> 0) / 4294967296; };
    const cx = places.reduce((t, p) => t + p.x, 0) / (places.length || 1), cy = places.reduce((t, p) => t + p.y, 0) / (places.length || 1);
    // the tank and the maidan go where no place is: of a few spots, the one farthest from every place (and from each other)
    const far = (taken) => [[0.74, 0.7], [0.26, 0.3], [0.72, 0.36], [0.3, 0.66], [0.5, 0.5], [0.5, 0.86], [0.14, 0.5]].map(([fx, fy]) => [fx * W, fy * H])
      .map(q => [q, Math.min(...[...places, ...taken.map(([x, y]) => ({ x, y }))].map(p => Math.hypot(p.x - q[0], p.y - q[1])))]).sort((m, n) => n[1] - m[1])[0][0];
    const tank = far([]), maidan = far([tank]);
    // the patch that stays clear for a place: its dot, its name, and its sign on the other side of the dot
    const clear = (p, x, y) => {
      const left = p.side === "left", w = p.name.length * 6.4 + 14;
      const n0 = left ? p.x - w : p.x - 6, s0 = left ? p.x + 8 : p.x - 36;
      return (x > n0 && x < n0 + w + 6 && Math.abs(y - p.y) < 10) || (x > s0 && x < s0 + 28 && y > p.y - 14 && y < p.y + 14) || Math.hypot(x - p.x, y - p.y) < 12;
    };
    for (let j = 0; j * cell < H; j++) for (let i = 0; i * cell < W; i++) {
      const x = i * cell + 1, y = j * cell + 1;
      let f = 0;                                                  // how much ink: 0 none, 1 solid, between: a dither
      const dt = Math.hypot((x - tank[0]) / 34, (y - tank[1]) / 20);
      const dm = Math.max(Math.abs(x - maidan[0]) / 38, Math.abs(y - maidan[1]) / 24);
      if (dt < 1.2) f = dt > 0.9 && dt < 1.06 ? 1 : dt < 0.78 && j % 4 === 0 && (i + j * 2) % 8 < 4 ? 0.9 : 0;   // the tank: its bank, and ripples
      else if (dm < 1.14) f = dm < 1 && i % 3 === 0 && j % 3 === 0 ? 0.9 : 0;                                    // the maidan: short grass
      else {
        // crooked lanes: a grid, bent by a few sines
        const u = x + 9 * Math.sin(y / 31) + 5 * Math.sin(y / 11 + 1.3), v = y + 8 * Math.sin(x / 37 + 0.6) + 4 * Math.sin(x / 13);
        const a = ((u % 54) + 54) % 54, b = ((v % 46) + 46) % 46;
        if (a >= 6 && b >= 6) {
          // a block of lots, 12 by 10 px: each a house, a tree or nothing; fewer houses far from the middle
          const fu = (a - 6) % 12, fv = (b - 6) % 10;
          const h = hash(Math.floor(u / 54) * 4 + Math.floor((a - 6) / 12), Math.floor(v / 46) * 4 + Math.floor((b - 6) / 10));
          const t = Math.hypot((x - cx) / (W * 0.56), (y - cy) / (H * 0.6));
          if (h < 1.05 - t * 0.95) f = fu >= 1 && fu < 9 + h * 2 && fv >= 1 && fv < 8 ? ((h * 10) % 1 < 0.55 ? 1 : 0.45) : 0;
          else if (h > 0.62) f = Math.hypot(fu - 5, fv - 5) < 2.6 ? 0.7 : 0;
        }
      }
      if (f && places.some(p => clear(p, x, y))) f = 0;
      if (f > BAYER[(j % 4) * 4 + (i % 4)]) g.fillRect(i * cell + 0.3, j * cell + 0.3, cell - 0.6, cell - 0.6);
    }
    // the signs: whole pixels, like the birds
    for (const p of places) {
      const rows = FoldMap.SIGNS[p.id];
      if (!rows) continue;
      const x0 = p.side === "left" ? p.x + 11 : p.x - 33, y0 = Math.round(p.y - rows.length);
      rows.forEach((row, r) => [...row].forEach((c, k) => {
        if (c === ".") return;
        g.fillStyle = c === "o" ? accent : ink;
        g.fillRect(x0 + k * 2, y0 + r * 2, 2, 2);
      }));
    }
    return cv.toDataURL();
  }

  /**
   * The sheet's back, printed like a real walking map's: the cover, a key and
   * some notes, each on the panel that shows while it unfolds. A panel's back
   * is seen after it has turned over, so each one is drawn the way it will be
   * seen: the thirds turn side to side (mirrored), the cover end over end
   * (upside down).
   */
  #back() {
    const { W, H } = this, F = ClothDrop.FOLD, dpr = Math.max(1, devicePixelRatio || 1);
    const cv = document.createElement("canvas");
    cv.width = Math.ceil(W * dpr); cv.height = Math.ceil(H * dpr);
    const g = cv.getContext("2d");
    g.scale(dpr, dpr);
    const P = this.#pal();
    FoldMap.threads = [P.threadA, P.threadB];
    g.beginPath(); g.rect(0, 0, W, H); g.clip();
    g.fillStyle = P.back; g.fillRect(0, 0, W, H);
    FoldMap.weave(g, W, H);
    const font = (w, px) => `${w} ${px}px Geist, system-ui, sans-serif`;
    const TEXT = P.text, MID = P.mid;
    // words that fit the panel: a third of a tall sheet is narrow
    const lines = (text, x, y, max, lh = 16) => {
      let line = "";
      for (const word of text.split(" ")) {
        if (line && g.measureText(line + " " + word).width > max) { g.fillText(line, x, y); y += lh; line = word; }
        else line = line ? line + " " + word : word;
      }
      g.fillText(line, x, y);
      return y + lh;
    };
    const part = (x, w, y, head, text) => {
      g.textBaseline = "alphabetic";
      g.fillStyle = TEXT; g.font = font(500, 13); g.fillText(head, x, y);
      g.fillStyle = MID; g.font = font(400, 11.5);
      return lines(text, x, y + 21, w);
    };
    // a third, seen after turning side to side: drawn mirrored about its middle
    const mirrored = (x0, x1, draw) => { g.save(); g.translate(x0 + x1, 0); g.scale(-1, 1); draw(x0, x1 - x0); g.restore(); };
    // (the half fold runs across the 58 px under the middle, and the top 58 shows on the folded packet: nothing printed there)

    // ---- the right third's back (shows first, once the half is open): the key
    mirrored((2 * W) / 3 + F.wr, W, (x, w) => {
      const L = x + 16, max = w - 28;
      const y = part(L, max, 80, "The walk", "You never take it. You say it to Dost.");
      g.fillStyle = P.accent; for (let k = 0; k * 13 < max - 8; k++) g.fillRect(L + k * 13, y - 4, 8, 2.4);
      part(L, max, H / 2 + 84, "The places", "Each one has an errand that waits.");
    });

    // ---- the left third's back (shows next): notes
    mirrored(0, W / 3 - F.wl, (x, w) => {
      const L = x + 16, max = w - 28;
      part(L, max, 80, "Good to know", "This town is made up. The errands are real.");
      part(L, max, H / 2 + 84, "The pin", "Drag it to a place. Its card shows what you say.");
    });

    // ---- the cover: the bottom-middle panel's back, seen end over end (upside down)
    const x0 = W / 3, y0 = H / 2 + F.wy, cw = W / 3, ch = H - y0;
    g.save();
    g.translate(0, y0 + H); g.scale(1, -1);
    g.fillStyle = P.cover; g.fillRect(x0, y0, cw, ch);
    FoldMap.weave(g, W, H, x0, y0, cw, ch);
    // three signs in a row, large, as on the lid of a box of blocks
    ["post", "clock", "chai"].forEach((id, n) => {
      const rows = FoldMap.SIGNS[id], px = cw < 150 ? 2 : 3, sx = x0 + 16 + n * (11 * px + 9), sy = y0 + 18;
      rows.forEach((row, r) => [...row].forEach((c, k) => {
        if (c === ".") return;
        g.fillStyle = c === "o" ? P.accent : P.coverInk;
        g.fillRect(sx + k * px, sy + r * px, px, px);
      }));
    });
    g.textBaseline = "alphabetic";
    g.fillStyle = TEXT; g.font = `${cw < 150 ? 24 : 30}px "Jersey 10", Geist, sans-serif`;
    const under = lines(this.title, x0 + 16, y0 + ch - (cw < 150 ? 58 : 36), cw - 28, 22);
    g.fillStyle = MID; g.font = font(400, 11);
    g.fillText("Unfold it", x0 + 16, Math.min(under - 6, y0 + ch - 14));
    g.restore();
    return cv;
  }

  // ---------------------------------------------------------------- the pin (goo)

  #pinInit() {
    const home = this.places[0];
    this.pin = { x: home.x, y: home.y, vx: 0, vy: 0, tx: home.x, ty: home.y, lift: 0, vl: 0, s: 0, vs: 0,
                 lean: 0, vlean: 0, held: false, at: home, raf: 0 };
    this.pinEl = document.createElement("div");
    this.pinEl.className = "fmap__pin";
    this.pinEl.innerHTML =
      `<span class="fmap__pin-shadow"></span>` +
      `<button class="fmap__drop" type="button" aria-label="Pin, at ${esc(home.name)}. Drag it, or use the arrow keys to move between places.">` +
      `<svg viewBox="0 0 24 32" aria-hidden="true"><path d="M12 31.2C12 31.2 2 19.6 2 12A10 10 0 0 1 22 12C22 19.6 12 31.2 12 31.2Z" style="fill: var(--map-accent); stroke: var(--map-pin-edge); stroke-width: 2"/>` +
      `<circle cx="12" cy="12" r="3.6" style="fill: var(--map-pin-edge)"/></svg></button>`;
    this.inner.append(this.pinEl);
    this.drop = this.pinEl.querySelector(".fmap__drop");
    this.pinShadow = this.pinEl.querySelector(".fmap__pin-shadow");
    this.pinTick = this.#pinFrame.bind(this);
    this.#pinDraw();

    this.drop.addEventListener("pointerdown", e => {
      if (e.button !== 0 || !this.root.hasAttribute("data-open")) return;
      e.preventDefault();
      this.drop.focus({ preventScroll: true, focusVisible: false });
      const P = this.pin, id = e.pointerId, o = this.root.getBoundingClientRect();
      const gx = e.clientX - o.left - P.x, gy = e.clientY - o.top - P.y;   // where on the pin it was grabbed
      P.held = true; P.landed = 0;
      this.root.setAttribute("data-dragging", "");
      this.card.unpop();
      const move = ev => {
        if (ev.pointerId !== id) return;
        const r = this.root.getBoundingClientRect();
        P.tx = Math.min(this.W - 14, Math.max(14, ev.clientX - r.left - gx));
        P.ty = Math.min(this.H - 8, Math.max(36, ev.clientY - r.top - gy));
        this.#pinGo();
      };
      const up = ev => {
        if (ev.pointerId !== id) return;
        removeEventListener("pointermove", move, true);
        removeEventListener("pointerup", up, true);
        removeEventListener("pointercancel", up, true);
        this.root.removeAttribute("data-dragging");
        this.#pinLand();
      };
      addEventListener("pointermove", move, true);
      addEventListener("pointerup", up, true);
      addEventListener("pointercancel", up, true);
      this.#pinGo();
    });
    this.drop.addEventListener("keydown", e => {
      const i = this.places.indexOf(this.pin.at);
      if (e.key === "ArrowRight" || e.key === "ArrowDown") { e.preventDefault(); this.#hop(this.places[(Math.max(0, i) + 1) % this.places.length]); }
      else if (e.key === "ArrowLeft" || e.key === "ArrowUp") { e.preventDefault(); this.#hop(this.places[(i - 1 + this.places.length) % this.places.length]); }
      else if (e.key === "Escape" && this.cardRoot.hasAttribute("data-visible")) { e.stopPropagation(); this.card.unpop(); }
    });
    // Enter / Space on the pin (a pointer press lands it instead): show where it is
    this.drop.addEventListener("click", e => { if (e.detail === 0 && this.pin.at && !this.cardRoot.hasAttribute("data-visible")) this.#showCard(this.pin.at); });
  }

  /** Let go: it hops onto a place if one is close, else drops where it is. */
  #pinLand() {
    const P = this.pin;
    P.held = false;
    let best = null, bd = 34;
    for (const p of this.places) { const d = Math.hypot(p.x - P.x, p.y - P.y); if (d < bd) { bd = d; best = p; } }
    P.at = best;
    if (best) { P.tx = best.x; P.ty = best.y; P.vl = Math.max(P.vl, 150); }   // a little hop over to it
    else { P.tx = P.x; P.ty = P.y; }
    this.#pinLabel();
    this.#pinGo();
  }

  #hop(p) {
    const P = this.pin;
    this.card.unpop();
    P.at = p; P.tx = p.x; P.ty = p.y;
    P.vl = Math.max(P.vl, 260 + Math.min(160, Math.hypot(p.x - P.x, p.y - P.y) * 0.9));
    this.#pinLabel();
    this.#pinGo();
  }

  #pinLabel() {
    const at = this.pin.at ? `at ${this.pin.at.name}` : "between places";
    this.drop.setAttribute("aria-label", `Pin, ${at}. Drag it, or use the arrow keys to move between places.`);
  }

  #pinGo() { if (!this.pin.raf) { this.pin.last = performance.now(); this.pin.raf = requestAnimationFrame(this.pinTick); } }
  #pinStop() { cancelAnimationFrame(this.pin.raf); this.pin.raf = 0; }

  #pinFrame(now) {
    const P = this.pin, C = FoldMap.PIN;
    const dt = Math.min(1 / 30, Math.max(0, (now - P.last) / 1000));
    P.last = now;
    const sub = Math.max(1, Math.ceil(dt * 480)), h = dt / sub;
    const sp = P.held ? C.drag : C.glide;
    for (let k = 0; k < sub; k++) {
      // where it is: chases its target, a touch behind (it's a drop, not a cursor)
      P.vx += (-(sp.w * sp.w) * (P.x - P.tx) - 2 * sp.z * sp.w * P.vx) * h;
      P.vy += (-(sp.w * sp.w) * (P.y - P.ty) - 2 * sp.z * sp.w * P.vy) * h;
      P.x += P.vx * h; P.y += P.vy * h;
      // how high: lifted while held; let go, it falls, and lands
      if (P.held) {
        P.vl += (-(26 * 26) * (P.lift - C.lift) - 2 * 0.8 * 26 * P.vl) * h;
        P.lift += P.vl * h;
      } else if (P.lift > 0 || P.vl > 0) {
        P.vl -= C.g * h;
        P.lift += P.vl * h;
        if (P.lift <= 0) {
          P.vs += Math.min(6, -P.vl * 0.012);               // the landing squashes it
          P.lift = 0; P.vl = 0;
          P.landed = now;                                   // its card comes out as it lands, not after the wobble
        }
      }
      // the squash and the lean wobble back on their own springs
      P.vs += (-(C.squash.w * C.squash.w) * P.s - 2 * C.squash.z * C.squash.w * P.vs) * h;
      P.s += P.vs * h;
      const leanTo = Math.max(-22, Math.min(22, P.vx * 0.014));
      P.vlean += (-(C.lean.w * C.lean.w) * (P.lean - leanTo) - 2 * C.lean.z * C.lean.w * P.vlean) * h;
      P.lean += P.vlean * h;
    }
    const speed = Math.hypot(P.vx, P.vy);
    const rest = !P.held && P.lift === 0 && Math.abs(P.s) < 0.002 && Math.abs(P.vs) < 0.03 && speed < 1.5 &&
      Math.abs(P.lean) < 0.05 && Math.abs(P.vlean) < 0.2 && Math.hypot(P.x - P.tx, P.y - P.ty) < 0.15;
    if (P.landed && !P.held && now - P.landed > 110 && Math.hypot(P.x - P.tx, P.y - P.ty) < 1.5) {
      P.landed = 0;
      if (P.at) this.#showCard(P.at);
    }
    if (rest) {
      P.x = P.tx; P.y = P.ty; P.vx = P.vy = P.s = P.vs = P.lean = P.vlean = 0;
      P.raf = 0;
      this.#pinDraw();
      this.veil.prerender();                                // the cloth's picture of the map, with the pin where it is now
      if (P.landed && P.at) { P.landed = 0; this.#showCard(P.at); }
      return;
    }
    this.#pinDraw();
    P.raf = requestAnimationFrame(this.pinTick);
  }

  #pinDraw() {
    const P = this.pin, speed = Math.hypot(P.vx, P.vy);
    const st = Math.min(0.3, speed / 2600), dir = Math.atan2(P.vy, P.vx);
    const sq = Math.max(-0.35, Math.min(0.35, P.s));
    this.pinEl.style.transform = `translate(${P.x.toFixed(2)}px, ${P.y.toFixed(2)}px)`;
    const moving = st > 0.0005 || Math.abs(sq) > 0.0005 || Math.abs(P.lean) > 0.01 || P.lift > 0.01;
    this.drop.style.transform = moving
      ? `translateY(${(-P.lift).toFixed(2)}px) rotate(${P.lean.toFixed(2)}deg) rotate(${dir.toFixed(3)}rad) ` +
        `scale(${(1 + st).toFixed(4)}, ${(1 / (1 + st)).toFixed(4)}) rotate(${(-dir).toFixed(3)}rad) ` +
        `scale(${(1 + sq * 0.8).toFixed(4)}, ${(1 - sq).toFixed(4)})`
      : "";
    const k = Math.min(1, P.lift / 24);
    this.pinShadow.style.transform = k ? `scale(${(1 - 0.35 * k).toFixed(3)})` : "";
    this.pinShadow.style.opacity = k ? (1 - 0.6 * k).toFixed(3) : "";
  }

  // ---------------------------------------------------------------- a place's card (fabric)

  #cardInit() {
    const r = this.cardRoot = document.createElement("div");
    r.className = "fmap-card";
    r.innerHTML = `<div class="cloth" aria-hidden="true"><canvas></canvas></div>` +
      `<div class="fmap-card__body" role="status"><div class="fmap-card__inner"></div></div>`;
    this.root.append(r);
    this.cardBody = r.querySelector(".fmap-card__body");
    this.cardInner = r.querySelector(".fmap-card__inner");
    this.card = new ClothDrop({ root: r, body: this.cardBody, inner: this.cardInner, stage: r.querySelector(".cloth"),
                                canvas: r.querySelector("canvas"), tuck: 0 });
    this.card.popAmount = 0.8;
  }

  #showCard(p) {
    if (!this.root.hasAttribute("data-open")) return;
    const home = this.places[0];
    // Dost: the card says what waits there, how far the walk is, and the sentence that you say to Dost in its own language
    const walk = Math.max(1, Math.round(Math.hypot(p.x - home.x, p.y - home.y) / FoldMap.METRE / 80));
    const meta = p === home ? esc(p.kind) : `${esc(p.kind)}. ${walk} min on foot.`;
    this.cardInner.innerHTML = `<div class="fmap-card__name">${esc(p.name)}</div><div class="fmap-card__meta">${meta}</div>` +
      `<p class="fmap-card__note"${p.lang ? ` lang="${esc(p.lang)}"` : ""}>${esc(p.note)}</p>`;
    this.onPlace?.(p.id);
    const w = this.cardRoot.offsetWidth || 232, h = this.cardBody.offsetHeight || 96;
    const left = Math.min(this.W - w - 10, Math.max(10, p.x - w / 2));
    let top = p.y - 32 - 12 - h;                            // above the pin's head
    if (top < 10) top = p.y + 14;                           // no room: below it
    this.cardRoot.style.left = left + "px";
    this.cardRoot.style.top = top + "px";
    this.card.pop();
  }
}
