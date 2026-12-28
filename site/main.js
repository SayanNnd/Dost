// The site of Dost. The birds, their colours and the window come from the files of the app in window/.
import { bird, looks, tint } from './window/bird.js';
import { BIRDS } from './window/birds.js';
import { cookie } from './window/shape.js';
import { LANGUAGES } from './languages.js';

const $ = (id) => document.getElementById(id);
const make = (tag, props = {}, ...inside) => {
  const el = Object.assign(document.createElement(tag), props);
  el.append(...inside);
  return el;
};
const still = matchMedia('(prefers-reduced-motion: reduce)').matches;
const root = document.documentElement;
/** New words that pop in. */
function pop(el, words, lang) {
  el.textContent = words;
  if (lang) el.lang = lang;
  el.classList.remove('new');
  void el.offsetWidth;
  el.classList.add('new');
}
// The hello of the app in each language that has one. The setup goes through the same ones.
const HELLO = { hi: 'नमस्ते!', en: 'Hello!', bn: 'নমস্কার!', ta: 'வணக்கம்!', te: 'నమస్కారం!', mr: 'नमस्कार!', gu: 'નમસ્તે!', kn: 'ನಮಸ್ಕಾರ!', ml: 'നമസ്കാരം!', pa: 'ਸਤ ਸ੍ਰੀ ਅਕਾਲ!', or: 'ନମସ୍କାର!', ur: 'آداب!' };
const short = (language) => language.code.split('-')[0];

// ---------------------------------------------------------------- dark and light

function theme(name) {
  root.dataset.theme = name;
  $('theme').textContent = name === 'dark' ? 'Light' : 'Dark';
  if ($('inbox').contentDocument) $('inbox').contentDocument.documentElement.dataset.theme = name;
  $('theme').setAttribute('aria-label', name === 'dark' ? 'Use light colours' : 'Use dark colours');
}
$('theme').removeAttribute('aria-pressed');
theme(root.dataset.theme);
$('theme').onclick = () => {
  theme(root.dataset.theme === 'dark' ? 'light' : 'dark');
  try { localStorage.setItem('dost-theme', root.dataset.theme); } catch { /* A private window can refuse. */ }
};

// ---------------------------------------------------------------- the birds

const wavy = (i) => cookie(6 + i, 0.09 - i * 0.007);
const mark = bird(document.querySelector('.mark canvas'), { branch: false });
const hosts = [...document.querySelectorAll('.host')].map((host) => {
  host.prepend(cookie(12, 0.06));
  return bird(host.querySelector('canvas'), { branch: false });
});
const pats = Object.keys(BIRDS).map((id, i) => {
  const canvas = make('canvas');
  const nest = make('div', { className: 'nest' }, wavy(i), canvas);
  nest.style.setProperty('--at', i);
  nest.style.setProperty('--own', (BIRDS[id].pages ?? [BIRDS[id].colors.head])[0]);
  $('flock').append(nest);
  const live = bird(canvas, { id, branch: false });
  nest.onpointerenter = () => live.touch('pat');
  return live;
});

function wear(id) {
  [mark, ...hosts].forEach((live) => live.wear({ id }));
  tint(root, looks({ id }));
  say('mascot', { id });
}
Object.entries(BIRDS).forEach(([id, { name, about }], i) => {
  const canvas = make('canvas');
  const input = make('input', { type: 'radio', name: 'bird', value: id, checked: i === 0 });
  const live = bird(canvas, { id, branch: false });
  $('picks').append(make('label', { className: 'pick' }, make('span', { className: 'face' }, wavy(i), canvas), input, make('b', { textContent: name }), make('small', { textContent: about })));
  input.onchange = () => {
    wear(id);
    pop($('name'), `I am ${name}!`);
    live.touch('pat');
    hosts.forEach((host) => host.touch('pat'));
  };
});

// The hello goes through the languages, and one bird after the other hops.
const words = Object.entries(HELLO).filter(([code]) => code !== 'en');
let turn = 0;
function fit() {
  $('hello').style.fontSize = '';
  const share = $('hello').parentElement.clientWidth / $('hello').scrollWidth;
  if (share < 1) $('hello').style.fontSize = `${Math.floor(share * 96)}%`;
}
// All letters are here before the first change, so no word shows in a wrong font.
const letters = Promise.all(words.map(([, word]) => document.fonts.load('80px Rozha, Titles', word))).catch(() => {});
if (!still) letters.then(() => {
  setInterval(() => {
    if (document.hidden || scrollY > innerHeight) return;
    turn += 1;
    const [code, word] = words[turn % words.length];
    pop($('hello'), word, code);
    fit();
    pats[turn % pats.length].touch('pat');
  }, 1700);
});
addEventListener('resize', fit);
document.fonts?.ready.then(fit);

// ---------------------------------------------------------------- the download

function deviceDownload() {
  const ua = navigator.userAgent;
  const platform = navigator.userAgentData?.platform || ua;
  if (/Android/i.test(platform)) return 'Android';
  if (/iPhone|iPad|iPod|Mobile/i.test(ua) || (/Macintosh/.test(ua) && navigator.maxTouchPoints > 1)) return;
  if (/Windows/i.test(platform)) return 'Windows';
  if (/Linux/i.test(platform) && /x86_64|amd64/i.test(ua)) return 'Linux';
  if (/Chrome\//.test(ua)) return 'Chrome';
}

const download = deviceDownload();
if (download) {
  const id = download.toLowerCase();
  const label = `Download for ${download}`;
  $('download-label').textContent = label;
  $('download-icon').setAttribute('href', `#icon-${id}`);
  $('get-dost').setAttribute('aria-label', `Get Dost — ${label}`);
  for (const link of [$('download'), $('get-dost')]) {
    link.href = $(id).href;
    link.dataset.file = $(id).dataset.file;
  }
}

// Keep the bundled release if GitHub is unavailable or the new release is incomplete.
fetch('https://api.github.com/repos/SayanNnd/Dost/releases/latest').then((r) => r.json()).then(({ assets = [], tag_name, html_url }) => {
  const links = [...document.querySelectorAll('[data-file]')];
  const files = links.map((link) => {
    const [prefix, suffix] = link.dataset.file.split('*');
    return assets.find(({ name }) => suffix ? name.startsWith(prefix) && name.endsWith(suffix) : name === prefix);
  });
  if (!files.every(Boolean)) return;
  links.forEach((link, i) => { link.href = files[i].browser_download_url; });
  $('release').textContent = tag_name;
  $('release').href = html_url;
}).catch(() => {});

// ---------------------------------------------------------------- the languages

let language = LANGUAGES[0];
const chips = LANGUAGES.map((l) => {
  const input = make('input', { type: 'radio', name: 'language', value: l.code, checked: l === language });
  input.setAttribute('aria-label', l.name);
  input.onchange = () => choose(l);
  $('languages').append(make('label', { title: l.name }, input, make('span', { textContent: l.native, lang: short(l) })));
  $('ask-in').append(make('option', { value: l.code, textContent: l.native }));
  return input;
});
function choose(l) {
  language = l;
  chips.forEach((chip) => { chip.checked = chip.value === l.code; });
  $('ask-in').value = l.code;
  pop($('says'), HELLO[short(l)] ?? l.native, short(l));
  hosts[0].touch('pat');
  $('speaks').textContent = l.speaks ? `${l.name}: I understand it, and I speak it.` : `${l.name}: I understand it, and I answer in writing.`;
  if (asked) say('ask', l.ask);
}
$('ask-in').onchange = () => {
  choose(LANGUAGES.find((l) => l.code === $('ask-in').value));
  if (!asked) play(true);
};

// ---------------------------------------------------------------- the window of the app, with one example

const REQUEST = 'Asha ko mail karo, asha@example.in, ki kal 5 baje milte hain';
const LETTER = 'Kal 5 baje milte hain';
let asked = false;
let run = 0;
function say(type, payload) { $('window').contentWindow?.play?.(type, payload); }
const now = (words) => { $('now').textContent = words; };
const wait = (ms) => new Promise((done) => { setTimeout(done, ms); });
const mail = () => {
  const page = $('inbox').contentDocument;
  return { page, form: page.getElementById('new'), body: page.getElementById('body'), send: page.querySelector('#new [type=submit]') };
};
function clean() {
  const { page, form, body, send } = mail();
  form.reset();
  form.hidden = true;
  for (const id of ['body', 'note', 'sent', 'drafts']) page.getElementById(id).textContent = '';
  send.style.outline = '';
}

/** Plays the example until the question. `fast` goes to the question at once. */
async function play(fast = still) {
  const mine = ++run;
  const step = async (ms, act) => {
    if (!fast) await wait(ms);
    if (mine !== run) throw new Error('A newer run');
    act();
  };
  asked = false;
  clean();
  say('ask', null);
  say('listening', false);
  say('live', '');
  say('state', 'idle');
  try {
    await step(500, () => { say('listening', true); now('I listen. Your words come as you say them.'); });
    const heard = REQUEST.split(' ');
    for (let i = 1; i <= heard.length; i++) await step(210, () => say('live', heard.slice(0, i).join(' ')));
    await step(600, () => { say('listening', false); say('live', ''); say('user', REQUEST); say('state', 'thinking'); now('I read the page and open a new mail.'); });
    const act = (name, args, state = 'running') => say('step', { name, args, state, text: '' });
    await step(900, () => { act('click', {}); mail().form.hidden = false; });
    await step(1000, () => { act('type', { text: 'asha@example.in' }); mail().form.to.value = 'asha@example.in'; now('I write the mail. You can watch it.'); });
    await step(1300, () => { act('type', { text: LETTER }); mail().body.textContent = LETTER; });
    await step(1300, () => {
      say('buttons', ['Yes, do it', 'No']);
      say('ask', language.ask);
      say('state', 'asking');
      mail().send.style.outline = '4px solid #ff7a1a';
      asked = true;
      now('I do not send it before you say yes. Press a button in my window.');
    });
  } catch { /* Somebody started it again. */ }
}

async function answer(yes) {
  if (!asked) return;
  const mine = ++run;
  asked = false;
  say('ask', null);
  mail().send.style.outline = '';
  if (yes) {
    say('state', 'thinking');
    say('step', { name: 'click', args: {}, state: 'running', text: '' });
    await wait(still ? 0 : 700);
    if (mine !== run) return;
    mail().form.requestSubmit();
    now('You said yes, so I clicked Send. In the app I also tell you with my voice.');
  } else mail().page.getElementById('drafts').textContent = '1';
  if (!yes) now('You said no. The mail stays a draft, and nothing went out.');
  say('state', 'idle');
}

// What the window sends to the app. window/play.js calls this.
let started = false;
window.dostWindow = (name, value) => {
  if (name === 'size') {
    const scale = Math.min(1.4, $('frame').parentElement.clientWidth / 276);
    $('window').style.setProperty('--big', scale);
    $('window').style.height = `${value[1] + 8}px`;
    $('frame').style.height = `${(value[1] + 8) * scale}px`;
  }
  if (name === 'press') answer(value === 'yes');
  if (name === 'talk' || name === 'submit') play();
  if (name === 'open_settings') now('The settings are in the app.');
};
$('again').onclick = () => play();

const loaded = (frame) => new Promise((done) => {
  const look = () => (frame.contentWindow?.location.href !== 'about:blank' && frame.contentDocument?.readyState === 'complete' ? done() : setTimeout(look, 60));
  look();
});
Promise.all([loaded($('window')), loaded($('inbox'))]).then(() => {
  theme(root.dataset.theme);
  new IntersectionObserver((entries, watcher) => {
    if (started || !entries.some((e) => e.isIntersecting)) return;
    started = true;
    watcher.disconnect();
    play();
  }, { threshold: 0.4 }).observe($('frame'));
});
choose(language);
