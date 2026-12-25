// Dost, the "ascii" page. This file holds the data of the page and connects its parts.
// The words of the page are in index.html. Only lists that come from data are made here.
import { bird } from '../_shared/bird.js';
import { BIRDS } from '../_shared/birds.js';
import { LANGUAGES, QUESTION } from '../_shared/languages.js';
import { glyphs, scripts, put, LEVELS, VARIANTS } from './glyphs.js';

// Every download button and every platform label comes from this list. Change a status here and the page follows.
// status: ready | preview | soon. Only a platform that is ready gets a button.
const RELEASES = 'https://github.com/SayanNnd/Dost/releases/latest';
const PLATFORMS = [
  { id: 'windows', name: 'Windows 10 and 11', what: 'The desktop app. It works in all your programs.', status: 'ready', link: RELEASES, action: 'Download for Windows' },
  { id: 'extension', name: 'Chrome extension', what: 'For Mac, Linux and Chromebook. Websites only.', status: 'ready', link: RELEASES, action: 'Get the extension' },
  { id: 'android', name: 'Android', what: '', status: 'preview', link: null },
  { id: 'linux', name: 'Linux desktop', what: 'Ubuntu and Arch.', status: 'soon', link: null },
  { id: 'ios', name: 'iPhone and the web', what: '', status: 'soon', link: null },
];
const STATUS = { ready: 'ready', preview: 'preview', soon: 'in work' };

const STILL = matchMedia('(prefers-reduced-motion: reduce)');
const COUNT = ['No', 'One', 'Two', 'Three', 'Four', 'Five', 'Six', 'Seven', 'Eight', 'Nine', 'Ten'];
const UNITS = { classic: 'characters', braille: 'braille cells', dots: 'dots', dither: 'blocks', tiles: 'letter tiles' };
const $ = (css, root = document) => root.querySelector(css);
const $$ = (css, root = document) => [...root.querySelectorAll(css)];
const make = (tag, props = {}, ...inside) => {
  const element = Object.assign(document.createElement(tag), props);
  element.append(...inside);
  return element;
};

/** A button or a link for a platform that is ready. A plain label for the others. */
function get(platform, as) {
  if (platform.status !== 'ready') return make('span', { textContent: `${platform.name}: ${STATUS[platform.status]}` });
  return make('a', { className: as === 'link' ? '' : 'button', href: platform.link, textContent: platform.action });
}

function platforms() {
  for (const spot of $$('[data-get]')) {
    const platform = PLATFORMS.find((p) => p.id === spot.dataset.get);
    if (platform) spot.replaceWith(get(platform, spot.dataset.as));
  }
  $('[data-platforms]').append(...PLATFORMS.map((p) => make('li', {},
    make('b', { textContent: p.name }),
    make('span', { textContent: p.what }),
    make('span', { className: `status ${p.status}`, textContent: STATUS[p.status] }),
    p.status === 'ready' ? get(p) : '',
  )));
}

/** The scene needs WebGL and three.js. Without one of them the still picture stays, and the rest of the page works. */
async function hero() {
  const canvas = $('[data-scene]');
  const looks = $('[data-looks]');
  try {
    const { scene } = await import('./scene.js');
    const live = scene(canvas, {
      still: STILL.matches,
      onGrid: ({ look, cols, rows, width, height }) => {
        $('[data-readout]').textContent = `Neeli · ${width} × ${height} pixels as ${cols} × ${rows} ${UNITS[look]}`;
      },
    });
    looks.hidden = false;
    looks.addEventListener('change', (event) => live.look(event.target.value));
    // The scene turns only while somebody can see it.
    let seen = false;
    const run = () => live.run(seen && !document.hidden);
    new IntersectionObserver(([entry]) => { seen = entry.isIntersecting; run(); }).observe(canvas);
    document.addEventListener('visibilitychange', run);
    canvas.closest('.scene').classList.add('live');
  } catch (error) {
    canvas.hidden = true;
    // Only a missing WebGL is expected here.
    if (!/webgl/i.test(String(error))) throw error;
  }
}

function languages() {
  const card = $('[data-asked]');
  const rows = LANGUAGES.map((language) => {
    const pick = make('button', { type: 'button', textContent: language.name });
    pick.setAttribute('aria-pressed', 'false');
    const row = make('tr', {},
      make('td', { textContent: language.code }),
      make('th', { scope: 'row' }, pick),
      make('td', { lang: language.code, textContent: language.native }),
      make('td', { textContent: language.speaks ? 'listen and speak' : 'listen' }),
    );
    pick.addEventListener('click', () => choose(language, row));
    return row;
  });

  function choose(language, row) {
    for (const other of rows) {
      other.classList.toggle('chosen', other === row);
      $('button', other).setAttribute('aria-pressed', String(other === row));
    }
    $('[data-asked-name]', card).textContent = language.name;
    Object.assign($('[data-asked-line]', card), { lang: language.code, textContent: language.ask });
    Object.assign($('[data-asked-english]', card), { hidden: !language.by, textContent: `“${QUESTION}”` });
    $('[data-asked-by]', card).textContent = language.by
      ? `Sarvam translated this sentence (${language.by}). It is machine translation, the same that the app shows.`
      : 'The code writes this sentence in English. Sarvam translates it into the other languages.';
  }

  $('[data-languages]').append(...rows);
  choose(LANGUAGES[0], rows[0]);
  card.hidden = false;
}

/** Draws a small picture as characters: two for each pixel, because a character is half as wide as it is high. */
function typeset(pen, { width, height, data }, levels, [wide, high]) {
  pen.clearRect(0, 0, width * 2 * wide, height * high);
  for (let i = 0; i < width * height; i += 1) {
    if (data[i * 4 + 3] < 128) continue;
    const [r, g, b] = data.subarray(i * 4, i * 4 + 3);
    const top = Math.max(r, g, b, 1) / 255;
    // The same rules as in the scene at the top: the tone picks the character, and a dark colour is lifted.
    const level = Math.max(1, Math.round((Math.min(1, (0.299 * r + 0.587 * g + 0.114 * b) / 212)) ** 0.8 * (LEVELS - 1)));
    const lift = (0.58 + 0.42 * top) / top;
    const x = i % width;
    const y = Math.floor(i / width);
    pen.fillStyle = `rgb(${r * lift} ${g * lift} ${b * lift})`;
    for (const half of [0, 1]) put(pen, levels[level][(x * 2 + half + y * 3) % VARIANTS], (x * 2 + half) * wide, y * high, wide, high);
  }
}

function aviary() {
  const root = $('[data-birds]');
  const ids = Object.keys(BIRDS);
  const big = $('[data-pixels]', root);
  const letters = $('[data-letters]', root);
  const stage = bird(big, { id: ids[0] });
  const pen = letters.getContext('2d');
  const reader = big.getContext('2d', { willReadFrequently: true });
  let levels = glyphs([8, 16]).levels;
  let before = [];
  let voice = 0;

  $('[data-count]').textContent = COUNT[ids.length] ?? ids.length;

  /** Draws the characters again when the pixels changed, or when `anyway` is set. */
  function copy(anyway) {
    const picture = reader.getImageData(0, 0, big.width, big.height);
    if (!anyway && picture.data.every((value, i) => value === before[i])) return;
    before = picture.data;
    const ratio = Math.min(devicePixelRatio || 1, 2);
    const high = Math.round((letters.clientHeight * ratio) / big.height);
    if (!high) return;
    const cell = [high / 2, high];
    if (letters.height !== big.height * high) Object.assign(letters, { width: big.width * high, height: big.height * high });
    pen.textAlign = 'center';
    typeset(pen, picture, levels, cell);
  }

  const perches = ids.map((id) => {
    const look = BIRDS[id];
    const small = make('canvas');
    bird(small, { id, branch: false });
    const perch = make('button', { type: 'button' }, small, make('b', { textContent: look.name }), make('span', { textContent: look.about }));
    perch.style.setProperty('--bird', look.colors.head);
    perch.addEventListener('click', () => choose(id));
    return perch;
  });

  function choose(id) {
    const look = stage.wear({ id });
    perches.forEach((perch, i) => perch.setAttribute('aria-pressed', String(ids[i] === id)));
    big.setAttribute('aria-label', `${look.name}, a pixel bird. ${look.about}.`);
    copy(true);
  }

  function mood(name) {
    clearInterval(voice);
    stage.open(name === 'listening');
    stage.state(name === 'listening' ? 'idle' : name);
    stage.level(0.6);
    // The crest follows the voice of the user. Here a slow wave stands in for the voice.
    if (name === 'listening' && !STILL.matches) voice = setInterval(() => stage.level(0.5 + 0.5 * Math.sin(Date.now() / 260)), 140);
    for (const chip of $$('[data-mood]', root)) chip.setAttribute('aria-pressed', String(chip.dataset.mood === name));
    copy(true);
  }

  $('[data-perches]', root).append(...perches);
  $('[data-moods]', root).addEventListener('click', (event) => event.target.dataset.mood && mood(event.target.dataset.mood));
  root.hidden = false;
  choose(ids[0]);
  scripts().then((here) => { levels = glyphs([8, 16], here).levels; copy(true); });
  new ResizeObserver(() => copy(true)).observe(letters);
  // The pixel bird moves on its own clock. The characters follow it while they are on the screen.
  let watch = 0;
  new IntersectionObserver(([entry]) => {
    clearInterval(watch);
    if (entry.isIntersecting) watch = setInterval(copy, 120);
  }).observe(root);
}

/** The mail to Asha, step by step. The steps and their order are in the HTML: data-from, data-until, data-if, data-mark. */
function demo({ gsap, ScrollTrigger }) {
  const root = $('[data-demo]');
  const parts = $$('[data-from]', root);
  const buttons = $$('[data-answer]', root);
  const again = $('[data-again]', root);
  const ask = Number($('.asks', root).dataset.from);
  // The last step of the story that follows the answer.
  const end = () => Math.max(...parts.filter((part) => part.dataset.if === answer).map((part) => Number(part.dataset.from)));
  let answer = '';
  let play;

  function show(at) {
    for (const part of parts) {
      const { from, until = Infinity, if: only } = part.dataset;
      part.classList.toggle('off', at < from || at >= until || (only !== undefined && only !== answer));
    }
    const now = $$('.log > li:not(.off)', root).at(-1);
    for (const item of $$('[data-ref]', root)) item.classList.toggle('marked', item.dataset.ref === now?.dataset.mark);
    root.toggleAttribute('data-sent', answer === 'yes' && at >= Number(root.dataset.sends));
    for (const button of buttons) button.disabled = at !== ask;
    if (!STILL.matches && now && at > 0) gsap.from(now, { opacity: 0, duration: 0.4, ease: 'power1.out' });
  }

  /** Plays from step `first` to step `last`, one step in 0.95 s. */
  function run(first, last) {
    play?.kill();
    play = gsap.timeline();
    for (let at = first; at <= last; at += 1) play.call(show, [at], (at - first) * 0.95);
  }

  for (const button of buttons) {
    button.addEventListener('click', () => {
      answer = button.dataset.answer;
      if (STILL.matches) show(end());
      else run(ask + 1, end());
    });
  }
  again.addEventListener('click', () => {
    answer = '';
    run(0, ask);
  });
  again.hidden = false;

  // Without motion the task stands at the question, and an answer shows the rest at once.
  if (STILL.matches) return show(ask);
  show(0);
  ScrollTrigger.create({ trigger: root, start: 'top 62%', once: true, onEnter: () => run(0, ask) });
}

/** The number at the side lights up while its part is in the middle of the screen. */
function reading({ ScrollTrigger }) {
  for (const part of $$('.part')) ScrollTrigger.create({ trigger: part, start: 'top 55%', end: 'bottom 55%', toggleClass: 'reading' });
}

platforms();
languages();
aviary();
hero();
// The motion library comes from the network. Without it the task shows all its steps, as in the HTML.
Promise.all([import('gsap'), import('gsap/ScrollTrigger')]).then(([{ gsap }, { ScrollTrigger }]) => {
  gsap.registerPlugin(ScrollTrigger);
  demo({ gsap, ScrollTrigger });
  reading({ ScrollTrigger });
}).catch(() => {});
