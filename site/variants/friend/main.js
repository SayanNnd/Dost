// Dost landing page, "friend" variant. Plain modules, no build step.
import { gsap } from 'gsap';
import { ScrollTrigger } from 'gsap/ScrollTrigger';
import { LANGUAGES } from '../_shared/languages.js';
import { paintedBird, readPixels, ALL, STEP_MS } from './painter.js';
import { measure, draw, ORDER } from './ascii.js';

// Every download button and status label comes from this list. Change a status here and the page follows.
const RELEASES = 'https://github.com/SayanNnd/Dost/releases/latest';
const PLATFORMS = [
  { id: 'windows', name: 'Windows 10 and 11', short: 'Windows', status: 'ready', link: RELEASES, action: 'Download for Windows' },
  { id: 'extension', name: 'Chrome extension', short: 'the Chrome extension', status: 'ready', link: RELEASES, action: 'Get the extension' },
  { id: 'android', name: 'Android', short: 'Android', status: 'preview', link: null },
  { id: 'linux', name: 'Linux desktop', short: 'Linux', status: 'soon', link: null },
  { id: 'iphone', name: 'iPhone and the web', short: 'iPhone', status: 'soon', link: null },
];
const STATUS = { ready: 'ready', preview: 'preview', soon: 'in work' };

gsap.registerPlugin(ScrollTrigger);
const still = matchMedia('(prefers-reduced-motion: reduce)').matches;
const $ = (css, root = document) => root.querySelector(css);
const $$ = (css, root = document) => [...root.querySelectorAll(css)];
const make = (tag, props = {}, ...inside) => {
  const element = Object.assign(document.createElement(tag), props);
  element.append(...inside);
  return element;
};

/* Platforms */
function platforms() {
  const ready = PLATFORMS.filter((p) => p.status === 'ready' && p.link);
  const pill = (p, i, small) => make('a', { className: `pill ${i ? 'light' : 'dark'}${small ? ' small' : ''}`, href: p.link }, p.action);
  const fill = (name, ...nodes) => $$(`[data-platforms="${name}"]`).forEach((slot) => slot.replaceChildren(...nodes));
  fill('hero', ...ready.map((p, i) => pill(p, i)));
  fill('bar', ...ready.slice(0, 1).map((p) => pill(p, 0, true)));
  const label = (p) => `${p.short}: ${STATUS[p.status]}`;
  const phones = PLATFORMS.filter((p) => ['android', 'iphone'].includes(p.id));
  fill('badge', phones.filter((p) => p.status !== 'soon').map(label).join('. ') || 'Phones: in work');
  fill('phone', `${phones.map(label).join('. ')}. No download yet.`);
  const by = (status) => PLATFORMS.filter((p) => p.status === status).map((p) => p.short);
  const join = (names) => (names.length > 1 ? `${names.slice(0, -1).join(', ')} and ${names.at(-1)}` : names[0]);
  const sentence = (text) => text[0].toUpperCase() + text.slice(1);
  fill('status', ['ready', 'preview', 'soon'].filter((s) => by(s).length).map((s) => sentence(`${join(by(s))}: ${STATUS[s]}.`)).join(' '));
}

/* Birds: one painter for each bird, copied into every canvas that shows it. */
const painters = Object.fromEntries(ALL.map(({ id }) => {
  const canvas = document.createElement('canvas');
  return [id, { canvas, bird: paintedBird(canvas, { branch: false, id }) }];
}));
for (let i = 0; i < 3; i += 1) Object.values(painters).forEach(({ bird }) => bird.step()); // past the first blink

function copyBird(canvas, id = canvas.dataset.bird) {
  const source = painters[id]?.canvas;
  if (!source) return;
  canvas.width = source.width;
  canvas.height = source.height;
  const pen = canvas.getContext('2d');
  pen.clearRect(0, 0, canvas.width, canvas.height);
  pen.drawImage(source, 0, 0);
}

function flock() {
  const list = $('[data-flock]');
  // shortcut: the window shows the first eight birds; with more mascots it needs a "more" row
  for (const look of ALL.slice(0, 8)) {
    const face = make('span', { className: 'face' }, make('canvas', { className: 'px' }));
    face.style.background = `color-mix(in srgb, ${look.colors.head} 14%, white)`;
    face.firstChild.dataset.bird = look.id;
    list.append(make('li', { className: look.id === 'neeli' ? 'on' : '' }, face, look.name));
  }
  list.append(make('li', { className: 'own' }, make('span', { className: 'face', ariaHidden: 'true' }, '+'), 'Your own'));
}

/** A loop that runs only while one of its parts is on screen, and never in a hidden tab. */
function loop(elements, tick) {
  let seen = 0;
  let frame = 0;
  const run = (time) => { tick(time); frame = requestAnimationFrame(run); };
  const observer = new IntersectionObserver((entries) => {
    for (const entry of entries) seen += entry.isIntersecting ? 1 : -1;
    seen = Math.max(0, seen);
    cancelAnimationFrame(frame);
    if (seen) frame = requestAnimationFrame(run);
  });
  elements.forEach((element) => observer.observe(element));
}

/** Moves the painters of these birds one step every 60 ms. Returns true when they changed. */
function stepper(ids) {
  let last = 0;
  return (time) => {
    if (still || time - last < STEP_MS) return false;
    last = time;
    ids.forEach((id) => painters[id]?.bird.step());
    return true;
  };
}

/* The app window plays the Asha mail, step by step. A new line opens at the bottom and pushes the older ones up. */
function demo() {
  const list = $('[data-demo]');
  const items = $$(':scope > li', list);
  const lines = $$('.steps [data-at]', list);
  const cursor = $('[data-cursor]');
  const yes = $('[data-yes]');
  const think = $('.think', list);
  const live = $$('[data-voice], .tasks .on canvas, [data-flock] .on canvas');
  const neeli = painters.neeli.bird;
  const say = (state) => () => neeli.state(state);
  if (still) {
    think.hidden = true;
    return;
  }
  // The birds of the window move with the task.
  const step = stepper(['neeli']);
  loop([list], (time) => { if (step(time)) live.forEach((canvas) => copyBird(canvas)); });

  const timeline = gsap.timeline({ repeat: -1, paused: true, defaults: { duration: 0.45, ease: 'power2.out' } });
  timeline.set([...items, ...lines], { autoAlpha: 0, height: 0 });
  timeline.set(lines, { marginTop: 0 });
  timeline.set(cursor, { autoAlpha: 0, x: 0, y: 0 });
  timeline.call(say('idle'), null, 0);
  for (const element of items) timeline.to(element, { autoAlpha: 1, height: 'auto' }, Number(element.dataset.at));
  for (const line of lines) timeline.to(line, { autoAlpha: 1, height: 'auto', marginTop: 6 }, Number(line.dataset.at));
  timeline.to(think, { autoAlpha: 0, height: 0, duration: 0.3 }, Number(think.dataset.until));
  timeline.call(say('thinking'), null, 1.2).call(say('idle'), null, 2.4);
  timeline.call(say('asking'), null, 5.8);
  // The cursor of the user comes to "हाँ" and presses it.
  timeline.call(() => {
    const box = list.parentElement.getBoundingClientRect();
    const target = yes.getBoundingClientRect();
    gsap.set(cursor, { x: box.width - 60, y: box.height - 40 });
    gsap.to(cursor, { autoAlpha: 1, duration: 0.3 });
    gsap.to(cursor, { x: target.left - box.left + target.width * 0.45, y: target.top - box.top + target.height * 0.4, duration: 1.1, ease: 'power3.inOut', delay: 0.2 });
  }, null, 6.9);
  timeline.to(yes, { scale: 0.92, duration: 0.12, yoyo: true, repeat: 1 }, 8.4);
  timeline.call(say('idle'), null, 8.6);
  timeline.to(cursor, { autoAlpha: 0, duration: 0.3 }, 8.7);
  timeline.call(say('speaking'), null, 9.6).call(say('idle'), null, 11.2);
  timeline.to(items, { autoAlpha: 0, duration: 0.5 }, 13.4); // the next loop closes them while they are not seen
  ScrollTrigger.create({ trigger: '.app', start: 'top bottom', end: 'bottom top', onToggle: (self) => (self.isActive ? timeline.play() : timeline.pause()) });
  $('[data-replay]').addEventListener('click', () => timeline.restart());
}

/* Small scenes in the six cards. Each plays while it is on screen. */
function scenes() {
  for (const bars of $$('[data-bars]')) bars.append(...Array.from({ length: 34 }, () => make('i')));
  $$('[data-type]').forEach((element) => { element.dataset.text = element.textContent; });
  if (still) return;
  for (const card of $$('[data-scene]')) {
    const timeline = gsap.timeline({ repeat: -1, repeatDelay: 1.6, paused: true });
    const parts = $$('[data-at]', card);
    if (parts.length) timeline.set(parts, { autoAlpha: 0, y: 6 }, 0);
    parts.forEach((part) => timeline.to(part, { autoAlpha: 1, y: 0, duration: 0.4, ease: 'power2.out' }, Number(part.dataset.at)));
    for (const element of $$('[data-type]', card)) {
      const text = element.dataset.text;
      const typing = { n: 0 };
      timeline.fromTo(typing, { n: 0 }, { n: text.length, duration: text.length * 0.06, ease: 'none', onUpdate: () => { element.textContent = text.slice(0, Math.round(typing.n)); } }, 0.3);
    }
    for (const clock of $$('[data-clock]', card)) {
      timeline.call(() => { clock.textContent = '8:59'; }, null, 0).call(() => { clock.textContent = '9:00'; }, null, 1.2);
    }
    for (const bars of $$('[data-bars]', card)) {
      const each = $$('i', bars);
      const speak = gsap.timeline();
      for (let k = 0; k < 9; k += 1) speak.to(each, { scaleY: () => 0.15 + Math.random() * 0.85, duration: 0.2, ease: 'sine.inOut' });
      timeline.add(speak, 0).to(each, { scaleY: 0.06, duration: 0.35, ease: 'power2.out' }, 2.0);
    }
    timeline.to({}, { duration: 1.4 }); // a moment on the finished scene
    ScrollTrigger.create({ trigger: card, start: 'top bottom', end: 'bottom top', onToggle: (self) => (self.isActive ? timeline.play() : timeline.pause()) });
  }
}

/* Birds on a wave of letters. The wave moves with the scroll, and every bird rides it at its own height. */
async function wave() {
  const box = $('[data-wave]');
  const sea = $('.sea', box);
  const riders = ALL.map(({ id }) => {
    const canvas = make('canvas', { className: 'px' });
    canvas.dataset.bird = id;
    $('.riders', box).append(canvas);
    copyBird(canvas);
    return canvas;
  });
  const table = await measure();
  const pen = sea.getContext('2d');
  let size = {};
  let phase = 0;
  let drift = 0;

  function layout() {
    const width = box.clientWidth;
    const height = box.clientHeight;
    const ratio = Math.min(2, devicePixelRatio || 1);
    sea.width = Math.round(width * ratio);
    sea.height = Math.round(height * ratio);
    const scale = Math.max(2, Math.min(5, Math.floor(width / (ALL.length * 30 * 1.3))));
    const cell = width < 560 ? 9 : 12;
    size = { width, height, ratio, scale, cell, base: height * 0.72, amp: Math.min(30, height * 0.1) };
    riders.forEach((canvas) => { canvas.style.width = `${30 * scale}px`; canvas.style.height = `${26 * scale}px`; });
    paint();
  }
  const crest = (x) => {
    const { width, base, amp } = size;
    const turn = (x / width) * Math.PI * 2;
    return base + amp * Math.sin(turn * 1.25 + phase) + amp * 0.35 * Math.sin(turn * 2.6 - phase * 1.7 + drift);
  };
  function paint() {
    const { width, height, ratio, scale, cell } = size;
    pen.setTransform(ratio, 0, 0, ratio, 0, 0);
    pen.clearRect(0, 0, width, height);
    const cols = Math.ceil(width / cell);
    const rows = Math.ceil(height / cell);
    const tops = Array.from({ length: cols }, (_, c) => crest((c + 0.5) * cell) / cell);
    draw(pen, table, {
      cols, rows, cell, size: 0.92, seed: Math.floor(drift * 3),
      cellAt(c, r) {
        const depth = r - tops[c];
        if (depth < 0) return null;
        const value = Math.exp(-depth / 3.2) * 0.95;
        const tone = Math.round(206 - value * 96);
        return { value, script: ORDER[Math.floor((c / cols) * ORDER.length)], color: `rgb(${tone} ${tone} ${tone - 3})` };
      },
    });
    const gap = width / ALL.length;
    riders.forEach((canvas, i) => {
      const x = gap * (i + 0.5);
      gsap.set(canvas, { x: x - 14 * scale, y: crest(x) - 26 * scale - cell * 0.25 });
    });
  }
  layout();
  new ResizeObserver(layout).observe(box);
  if (still) return;
  ScrollTrigger.create({
    trigger: box, start: 'top bottom', end: 'bottom top',
    onUpdate: (self) => { phase = self.progress * Math.PI * 1.6; },
  });
  const step = stepper(ALL.map(({ id }) => id));
  let last = 0;
  loop([box], (time) => {
    if (step(time)) riders.forEach((canvas) => copyBird(canvas));
    drift = time / 2600;
    if (time - last > 50) { last = time; paint(); }
  });
}

/* The film: plays muted while it is seen, and stops when it is not, or when the reader pauses it. */
function film() {
  const video = $('[data-film]');
  const button = $('[data-film-toggle]');
  const label = $('span', button);
  let paused = still; // with less motion the film waits on its poster
  let seen = false;
  const update = () => {
    button.setAttribute('aria-pressed', String(paused));
    label.textContent = paused ? 'Play the film' : 'Pause the film';
    if (!paused && seen && !document.hidden) video.play().catch(() => {});
    else video.pause();
  };
  button.addEventListener('click', () => { paused = !paused; update(); });
  new IntersectionObserver(([entry]) => { seen = entry.isIntersecting; update(); }, { threshold: 0.25 }).observe(video);
  document.addEventListener('visibilitychange', update);
  update();
}

/* The permission question in all 23 languages. */
function languages() {
  const chips = $('[data-langs]');
  const question = $('[data-question]');
  for (const language of LANGUAGES) {
    const base = language.code.split('-')[0];
    const input = make('input', { type: 'radio', name: 'lang', value: language.code, checked: base === 'hi' });
    const name = make('span', { lang: base }, language.native);
    const parts = [input, name, make('span', { className: 'sr-only' }, ` (${language.name}${language.speaks ? ', Dost also speaks it' : ''})`)];
    if (language.speaks) parts.push(make('span', { className: 'spk', ariaHidden: 'true' }));
    chips.append(make('label', {}, ...parts));
    input.addEventListener('change', () => {
      question.textContent = language.ask;
      question.lang = base;
      question.dir = /[؀-ۿ]/.test(language.ask) ? 'rtl' : 'ltr';
      gsap.fromTo(question, { autoAlpha: 0.2 }, { autoAlpha: 1, duration: still ? 0 : 0.35 });
    });
  }
}

/* The bar comes in once the hero has gone by. */
function bar() {
  const header = $('[data-bar]');
  ScrollTrigger.create({ trigger: '.app', start: 'top 8%', end: 'max', onToggle: (self) => header.classList.toggle('shown', self.isActive) });
}

/* Calm motion: things rise and settle, and layers move at their own speed. */
function motion() {
  document.documentElement.classList.add('ready');
  if (still) return;
  gsap.from('[data-rise]', { y: 26, autoAlpha: 0, duration: 0.9, ease: 'power3.out', stagger: 0.08 });
  gsap.from('.app', { y: 80, autoAlpha: 0, duration: 1.3, ease: 'power3.out', delay: 0.3 });
  gsap.to('.hero', { y: -70, ease: 'none', scrollTrigger: { trigger: '.hero', start: 'top top', end: 'bottom top', scrub: true } });
  gsap.to('.app', { yPercent: 5, ease: 'none', scrollTrigger: { trigger: '.app', start: 'top 60%', end: 'bottom top', scrub: true } });
  for (const element of $$('[data-drift]')) {
    const amount = Number(element.dataset.drift);
    gsap.fromTo(element, { y: amount }, { y: -amount / 2, ease: 'none', scrollTrigger: { trigger: element, start: 'top bottom', end: 'bottom top', scrub: true } });
  }
  for (const list of $$('.cards, .wide')) {
    const columns = getComputedStyle(list).gridTemplateColumns.split(' ').length;
    $$(':scope > li', list).forEach((card, i) => {
      gsap.fromTo(card, { y: 46 + (i % columns) * 26 }, { y: 0, ease: 'none', scrollTrigger: { trigger: card, start: 'top bottom', end: 'top 62%', scrub: true } });
    });
  }
  gsap.fromTo('[data-film-frame]', { scale: 0.94 }, { scale: 1, ease: 'none', scrollTrigger: { trigger: '[data-film-frame]', start: 'top bottom', end: 'top 40%', scrub: true } });
  for (const element of $$('[data-lift]')) {
    gsap.fromTo(element, { y: 36 }, { y: -12, ease: 'none', scrollTrigger: { trigger: element.closest('li'), start: 'top bottom', end: 'bottom 30%', scrub: true } });
  }
}

platforms();
flock();
$$('canvas[data-bird]').forEach((canvas) => copyBird(canvas));
languages();
film();
demo();
scenes();
bar();
motion();
wave();
document.fonts.ready.then(() => ScrollTrigger.refresh());
