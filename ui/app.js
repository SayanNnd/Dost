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

// The settings have some pages. The list on the left shows them while the settings are open, and `#settings/safe` opens one.
const GROUPS = { you: 'Bird and voice', talk: 'Talking', can: 'What Dost can do', safe: 'Privacy', sarvam: 'Sarvam', more: 'General' };
$('sections').append(...Object.entries(GROUPS).map(([id, title]) => Object.assign(document.createElement('a'), { href: `#settings/${id}`, textContent: title })));

function showGroup(wanted) {
  // Without a key, the first page has only what Dost needs to start.
  const setup = !settings.hasKey && !(wanted in GROUPS);
  const group = wanted in GROUPS ? wanted : 'you';
  for (const part of document.querySelectorAll('#settings section')) part.toggleAttribute('data-away', setup ? !['key', 'speech'].includes(part.id) : part.dataset.group !== group);
  for (const link of document.querySelectorAll('#sections a')) {
    if (!setup && link.hash === `#settings/${group}`) link.setAttribute('aria-current', 'true');
    else link.removeAttribute('aria-current');
  }
  $('group-title').textContent = setup ? '' : GROUPS[group];
}

let last = '';
function show() {
  const [wanted, group] = location.hash.slice(1).split('/');
  const page = PAGES.includes(wanted) ? wanted : settings.hasKey ? 'home' : 'welcome';
  document.body.dataset.page = page;
  for (const id of PAGES) $(id).hidden = id !== page;
  for (const link of document.querySelectorAll('#nav a')) {
    if (link.hash === `#${page}`) link.setAttribute('aria-current', 'page');
    else link.removeAttribute('aria-current');
  }
  $('past').hidden = page === 'settings';
  $('sections').hidden = page !== 'settings';
  if (page === 'settings') {
    showGroup(group);
    if (last !== location.hash) $('settings').scrollTop = 0;
  }
  last = location.hash;
  pages[page]?.show();
}

onSaved(() => {
  if (document.body.dataset.page === 'settings') showGroup(location.hash.split('/')[1]); // After the first key, all pages are there.
  const look = birds.map((b) => b.wear(choice()))[0];
  tint(document.documentElement, look);
});
tint(document.documentElement, looks(choice()));
addEventListener('hashchange', show);
// The numbers change while the user works elsewhere.
addEventListener('focus', () => pages[document.body.dataset.page]?.show());
show();
