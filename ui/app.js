// The app window: its title bar, the list on the left, its three pages, and the bird. Each page has a file of its own.
import { bird, looks, tint } from './bird.js';
import { chat } from './chat.js';
import { home } from './home.js';
import { settings, onSaved } from './settings.js';
import { welcome } from './welcome.js';

const PAGES = ['welcome', 'home', 'chat', 'settings'];
const win = window.__TAURI__.window.getCurrentWindow();
const $ = (id) => document.getElementById(id);

$('minimize').onclick = () => win.minimize();
$('maximize').onclick = () => win.toggleMaximize();
$('close').onclick = () => win.close();

const choice = () => ({ id: settings.mascot, custom: settings.custom });
const birds = [...document.querySelectorAll('#brand .bird, #perch .bird, #empty .bird')].map((canvas) => bird(canvas, { ...choice(), branch: false }));
const pages = { home: home(), chat: chat(birds), welcome: welcome(settings) };
if (settings.userName) document.querySelector('#home h1').textContent = `Namaste, ${settings.userName}`;
$('tour-again').onclick = () => { location.hash = 'welcome'; };

// While the settings are open, the list on the left has their parts, and marks the one that you read.
const spy = [];
$('sections').append(...[...document.querySelectorAll('#settings section')].map((part) => {
  const link = document.createElement('button');
  link.type = 'button';
  link.textContent = part.querySelector('h2').textContent;
  spy.push([part, link]);
  link.onclick = () => part.scrollIntoView({ behavior: matchMedia('(prefers-reduced-motion: reduce)').matches ? 'auto' : 'smooth' });
  return link;
}));

$('settings').onscroll = () => {
  const page = $('settings');
  const end = page.scrollTop + page.clientHeight >= page.scrollHeight - 4;
  const now = end ? spy.at(-1) : spy.filter(([part]) => part.offsetTop <= page.scrollTop + 160).sort(([a], [b]) => b.offsetTop - a.offsetTop)[0] ?? spy[0];
  for (const one of spy) one[1].toggleAttribute('data-now', one === now);
};

function show() {
  const wanted = location.hash.slice(1);
  const page = PAGES.includes(wanted) ? wanted : settings.hasKey ? 'home' : 'welcome';
  document.body.dataset.page = page;
  for (const id of PAGES) $(id).hidden = id !== page;
  for (const link of document.querySelectorAll('#nav a')) {
    if (link.hash === `#${page}`) link.setAttribute('aria-current', 'page');
    else link.removeAttribute('aria-current');
  }
  $('past').hidden = page === 'settings';
  $('sections').hidden = page !== 'settings';
  if (page === 'settings') $('settings').onscroll();
  pages[page]?.show();
}

onSaved(() => {
  const look = birds.map((b) => b.wear(choice()))[0];
  tint(document.documentElement, look);
});
tint(document.documentElement, looks(choice()));
addEventListener('hashchange', show);
// The numbers change while the user works elsewhere.
addEventListener('focus', () => pages[document.body.dataset.page]?.show());
show();
