// The bot page: the platforms, the chosen bird, the scenes, the things to say and the languages.
import { bird } from '../_shared/bird.js';
import { BIRDS } from '../_shared/birds.js';
import { LANGUAGES, QUESTION } from '../_shared/languages.js';
import { frozen, scene } from './play.js';
import { waves } from './waves.js';

// The platforms. Every download button and every label on the page comes from this list, so a new status or link is one edit here.
// status: ready | preview | soon. Only a platform that is ready gets a button. `system` finds the visitor's own computer.
const RELEASES = 'https://github.com/SayanNnd/Dost/releases/latest';
const PLATFORMS = [
  { id: 'windows', name: 'Windows 10 and 11', short: 'Windows', status: 'ready', link: RELEASES, action: 'Download for Windows', system: /Windows/ },
  { id: 'extension', name: 'Chrome extension', short: 'Extension', status: 'ready', link: RELEASES, action: 'Get the extension', system: /^(?!.*Android).*(Macintosh|Linux|CrOS)/ },
  { id: 'android', name: 'Android', short: 'Android', status: 'preview', link: null },
  { id: 'linux', name: 'Linux desktop', short: 'Linux', status: 'soon', link: null },
  { id: 'iphone', name: 'iPhone and the web', short: 'iPhone', status: 'soon', link: null },
];
const STATUS = { preview: 'preview', soon: 'in work' };

const $ = (css, root = document) => root.querySelector(css);
const $$ = (css, root = document) => [...root.querySelectorAll(css)];
const make = (tag, props = {}, ...inside) => {
  const el = Object.assign(document.createElement(tag), props);
  el.append(...inside);
  return el;
};
const still = matchMedia('(prefers-reduced-motion: reduce)');

// ---------------------------------------------------------------- the platforms

const isReady = (platform) => platform.status === 'ready' && Boolean(platform.link);

/** A download button for a platform that is ready, and a plain label for one that is not. */
function way(platform, look = '') {
  if (!isReady(platform)) return make('span', { className: `status ${platform.status}` }, `${platform.short}: ${STATUS[platform.status] ?? 'in work'}`);
  return make('a', { className: `key ${look}`, href: platform.link }, platform.action ?? `Download for ${platform.short}`);
}

const ready = PLATFORMS.filter(isReady);
const here = (platform) => platform.system?.test(navigator.userAgent);
// The visitor's own computer comes first, and a desktop app before the extension.
const first = ready.find((p) => here(p) && p.id !== 'extension') ?? ready.find(here) ?? ready[0];
if (first) {
  $('[data-cta="main"]').replaceChildren(way(first, 'go big'), ...ready.filter((p) => p !== first).slice(0, 1).map((p) => way(p, 'big')));
  $('[data-cta="small"]').replaceChildren(way(first, 'go'));
}
// A platform with install steps in the page fills its card. Every other one goes into the short list below the cards.
for (const platform of PLATFORMS) {
  const card = $(`.way[data-platform="${platform.id}"]`);
  if (!card) {
    $('#others').append(make('li', {}, way(platform, 'go')));
    continue;
  }
  $('h3', card).textContent = platform.name;
  $('[data-cta]', card).replaceChildren(way(platform, 'go big'));
  $('.how', card).hidden = !isReady(platform);
}

// ---------------------------------------------------------------- the birds

let chosen = BIRDS.neeli ? 'neeli' : Object.keys(BIRDS)[0];
const wearers = []; // Every bird on the page that changes with the choice.
const wear = (canvas, options) => {
  const one = bird(canvas, { id: chosen, branch: false, ...options });
  wearers.push(one);
  return one;
};

/** Each pixel of a bird gets a whole number of screen pixels, so the bird stays sharp. The style sheet says how wide it wants to be. */
function sharp() {
  for (const canvas of $$('.bird')) {
    canvas.style.width = '';
    const dots = (parseFloat(getComputedStyle(canvas).width) * devicePixelRatio) / canvas.width;
    canvas.style.width = `${(Math.max(1, Math.floor(dots)) * canvas.width) / devicePixelRatio}px`;
  }
}

function choose(id) {
  chosen = id;
  const { name, colors } = BIRDS[id];
  for (const one of wearers) one.wear({ id });
  for (const part of ['head', 'wing', 'chest']) document.documentElement.style.setProperty(`--${part}`, colors[part]);
  for (const place of $$('.who-line .name')) place.textContent = name;
}

// The list in the page follows the birds in the data: a new bird gets a row, and a bird that left loses its row.
const flock = $('#flock');
const rows = Object.fromEntries($$('.mate', flock).map((row) => [$('input', row).value, row]));
for (const [id, row] of Object.entries(rows)) if (!BIRDS[id]) row.remove();
for (const [id, look] of Object.entries(BIRDS)) {
  const row = rows[id] ?? $('.flock-note', flock).insertAdjacentElement('beforebegin', Object.values(rows)[0].cloneNode(true));
  const pick = $('input', row);
  Object.assign(pick, { value: id, checked: id === chosen });
  pick.onchange = () => choose(id);
  row.style.setProperty('--c', look.colors.head);
  $('b', row).textContent = look.name;
  $('small', row).textContent = look.about;
  bird($('canvas', row), { id, branch: false });
}

wear($('.logo .bird'));
wear($('.giant .flat'));
wear($('.foot .bird'), { branch: true });

// The bird in the headline looks around now and then. It lifts its crest when the pointer comes near, as it does for a voice.
const hero = wear($('#hero-bird'));
if (!still.matches) setInterval(() => { hero.state('thinking'); setTimeout(() => hero.state('idle'), 2900); }, 9000);
$('#hero-bird').onpointerenter = () => { hero.open(true); hero.level(0.9); };
$('#hero-bird').onpointerleave = () => hero.open(false);

// ---------------------------------------------------------------- the scenes

/** A scene with a bird and voice waves. Its data-acts says, from each second on, what the bird does and who talks: "3:thinking 7.8:speaking:dost". */
function voiced(root) {
  const acts = root.dataset.acts.split(' ').map((act) => act.split(':')).map(([at, state, talks]) => ({ at: Number(at), state, talks }));
  const draw = waves($('.voice', root));
  let loud = 0;
  let act;
  const talker = wear($('.talker', root), { branch: true, voice: () => loud });
  return (time) => {
    const now = acts.findLast(({ at }) => at <= time) ?? acts[0];
    // A voice goes up and down with its words.
    loud = now.talks ? Math.max(0, Math.min(1, 0.5 + 0.45 * Math.sin(time * 11) * Math.sin(time * 3.1 + 1) + 0.2 * Math.sin(time * 23))) : 0;
    if (now !== act) {
      act = now;
      talker.state(now.state);
      talker.open(now.talks === 'you');
    }
    if (now.talks === 'you') talker.level(loud);
    const { head, wing, chest } = BIRDS[chosen].colors;
    draw({ on: Boolean(now.talks), open: now.talks === 'you', level: loud, colors: [head, wing, chest] }, frozen());
  };
}

// The large window goes round and round. A small scene plays twice each time it comes into view, then it rests.
const scenes = new Map($$('.scene').map((root) => [root, scene(root, { loops: root.id === 'task' ? Infinity : 2, onTime: root.dataset.acts && voiced(root) })]));
const task = scenes.get($('#task'));
const hold = $('#demo-hold');
const setHold = (on) => {
  hold.textContent = on ? 'Play' : 'Pause';
  task.hold(on);
};
hold.onclick = () => setHold(hold.textContent === 'Pause');
$('#demo-again').onclick = () => { setHold(false); task.again(); };

// ---------------------------------------------------------------- things to say

const tabs = $$('[role="tab"]');
function open(tab) {
  for (const one of tabs) {
    const on = one === tab;
    const panel = document.getElementById(one.getAttribute('aria-controls'));
    one.setAttribute('aria-selected', String(on));
    one.tabIndex = on ? 0 : -1;
    panel.hidden = !on;
    if (on) scenes.get($('.scene', panel))?.again();
  }
}
for (const [i, tab] of tabs.entries()) {
  tab.onclick = () => open(tab);
  // Left and right go from tab to tab, as in every row of tabs.
  tab.onkeydown = ({ key }) => {
    const step = { ArrowRight: 1, ArrowLeft: -1 }[key];
    if (!step) return;
    const next = tabs.at((i + step) % tabs.length);
    open(next);
    next.focus();
  };
}
open(tabs[0]);

// ---------------------------------------------------------------- the languages

console.assert(LANGUAGES.length === 23 && LANGUAGES.filter((l) => l.speaks).length === 11, 'The page says 23 languages and 11 voices. The data says something else.');
const MODELS = { mayura: 'Mayura', 'sarvam-translate': 'Sarvam Translate' };
const night = waves($('.night .voice'));
let said = 0;
let until = 0; // The bird of this panel talks until this moment.
const asker = wear($('.heard .bird'), { branch: true, voice: () => said });
asker.state('asking');

/** The bird says the question: its beak and the waves move for a moment. There is no sound. */
function say() {
  const busy = performance.now() < until + 900;
  until = performance.now() + 1800;
  asker.state('speaking');
  if (busy) return; // The frames below still run.
  const frame = (now) => {
    const on = now < until;
    if (!on && said) asker.state('asking');
    said = on ? Math.max(0.05, 0.5 + 0.5 * Math.sin(now / 90) * Math.sin(now / 310)) : 0;
    const { head, wing, chest } = BIRDS[chosen].colors;
    night({ on, open: false, level: said, colors: [head, wing, chest] });
    if (now < until + 900) requestAnimationFrame(frame);
  };
  requestAnimationFrame(frame);
}

function pick(language, button) {
  const model = MODELS[language.by?.split(':')[0]];
  Object.assign($('#ask-big'), { textContent: language.ask, lang: language.code.split('-')[0], dir: 'auto' });
  $('#ask-note').textContent = model ? `${language.name}, translated by ${model}.` : `${language.name}. The code writes this line.`;
  $('#ask-english').hidden = !model;
  for (const one of $$('#langs button')) one.setAttribute('aria-pressed', String(one === button));
}

$('#ask-english q').textContent = QUESTION;
$('#langs').replaceChildren(...LANGUAGES.map((language) => {
  const name = make('span', { lang: language.code.split('-')[0], dir: 'auto' }, language.native);
  const button = make('button', { type: 'button', className: language.speaks ? 'speaks' : '' }, name, make('small', {}, language.name));
  if (language.speaks) button.append(make('span', { className: 'sr' }, ', Dost speaks it too'));
  button.onclick = () => {
    pick(language, button);
    if (language.speaks && !still.matches) say();
  };
  return make('li', {}, button);
}));
pick(LANGUAGES[0], $('#langs button'));

// ---------------------------------------------------------------- the page

choose(chosen);
sharp();
addEventListener('resize', sharp);
const top = $('.top');
addEventListener('scroll', () => top.classList.toggle('scrolled', scrollY > 8), { passive: true });
