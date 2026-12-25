// Plays a small scene from the marks in its HTML, so the words of a scene stay in the page and not in a script.
//   data-length="17"          on the scene: the seconds of one round. data-still is the second of the finished picture.
//   data-at="2" data-off="5"  a part has the class "on" from second 2 to second 5. data-class gives it another class.
//   data-type                 the text of the part is typed while it is on. "words" types word by word, like live speech.
//   data-go="0:rest 9:yes"    on the cursor: at each of these seconds it goes to the part with that data-spot.
// The picture depends only on the time, so a scene can jump, repeat and stand still.
const still = matchMedia('(prefers-reduced-motion: reduce)');
// ?at=9 in the address shows every scene at second 9 and holds it there. It is for pictures of one moment.
const fixed = new URLSearchParams(location.search).get('at');
const letters = new Intl.Segmenter(undefined, { granularity: 'grapheme' });
const running = new Set();
let ticking = false;
let before = 0;

/** True when the scenes stand still: the person asked for less motion, or the address asks for one moment. */
export const frozen = () => fixed !== null || still.matches;

function tick(now) {
  if (!running.size) { ticking = false; return; }
  const step = Math.min(0.1, (now - before) / 1000); // A tab that was away does not jump ahead.
  before = now;
  for (const advance of running) advance(step);
  requestAnimationFrame(tick);
}

function run(advance, on) {
  if (!on) { running.delete(advance); return; }
  running.add(advance);
  if (ticking) return;
  ticking = true;
  before = performance.now();
  requestAnimationFrame(tick);
}

function part(el) {
  const p = { el, at: Number(el.dataset.at), off: Number(el.dataset.off ?? Infinity), name: el.dataset.class ?? 'on' };
  if (el.dataset.type === undefined) return p;
  const text = el.textContent;
  p.words = el.dataset.type === 'words';
  p.units = p.words ? text.match(/\S+\s*/g) : [...letters.segment(text)].map((s) => s.segment);
  p.pace = p.words ? 0.26 : 0.06;
  // The part of the text that is not typed yet keeps its place, so nothing moves while the words come.
  p.typed = document.createElement('span');
  p.ahead = Object.assign(document.createElement('span'), { className: 'ahead' });
  el.replaceChildren(p.typed, p.ahead);
  return p;
}

function type(p, time) {
  const count = Math.max(0, Math.min(p.units.length, Math.floor((time - p.at) / p.pace)));
  if (count === p.count) return;
  p.count = count;
  p.typed.textContent = p.units.slice(0, count).join('');
  p.ahead.textContent = p.units.slice(count).join('');
  p.el.classList.toggle('typing', !p.words && count > 0 && count < p.units.length);
}

/** `loops` rounds each time the scene comes into view, then the finished picture. `onTime(seconds)` runs with every new picture. */
export function scene(root, { loops = Infinity, onTime } = {}) {
  const length = Number(root.dataset.length);
  const rest = Number(root.dataset.still ?? length - 0.1);
  const parts = [...root.querySelectorAll('[data-at]')].map(part);
  const cursor = root.querySelector('[data-go]');
  const stops = (cursor?.dataset.go ?? '').split(' ').filter(Boolean).map((stop) => stop.split(':')).map(([at, spot]) => [Number(at), spot]);
  let time = 0;
  let left = loops;
  let over = false;
  let seen = false;
  let held = false;
  let spot;

  /** Puts the tip of the cursor on the middle of a part. Places in the layout, so a scaled scene gives the same answer. */
  function go(name) {
    const to = root.querySelector(`[data-spot="${name}"]`);
    let x = to.offsetWidth / 2;
    let y = to.offsetHeight / 2;
    for (let el = to; el && el !== root; el = el.offsetParent) { x += el.offsetLeft; y += el.offsetTop; }
    cursor.style.transform = `translate(${Math.round(x)}px, ${Math.round(y)}px)`;
  }

  function show(seconds) {
    time = seconds;
    for (const p of parts) {
      p.el.classList.toggle(p.name, time >= p.at && time < p.off);
      if (p.units) type(p, time);
    }
    const stop = stops.findLast(([at]) => at <= time);
    if (stop && stop[1] !== spot) go(spot = stop[1]);
    onTime?.(time);
  }

  function advance(step) {
    if (time + step < length) return show(time + step);
    left -= 1;
    if (left > 0) return show(0);
    over = true;
    run(advance, false);
    show(rest);
  }

  const first = () => (fixed !== null ? Math.min(Number(fixed), rest) : still.matches ? rest : 0);
  const play = () => run(advance, seen && !held && !over && !frozen());
  const start = () => { over = false; left = loops; show(first()); play(); };

  root.classList.add('live');
  show(first());
  new IntersectionObserver(([entry]) => {
    seen = entry.isIntersecting;
    if (seen && over) start();
    else play();
  }, { threshold: 0.25 }).observe(root);
  // The cursor keeps its place when the scene gets another size, and when the fonts arrive.
  if (cursor) new ResizeObserver(() => spot && go(spot)).observe(root);
  if (cursor) document.fonts.ready.then(() => spot && go(spot));
  still.addEventListener('change', start);

  return {
    /** From the start. */
    again: start,
    /** Stops the scene where it is, or lets it go on. */
    hold(on) { held = on; play(); },
  };
}
