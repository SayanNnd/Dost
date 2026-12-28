// The first page: what Dost did, what it used, and what it will do later. The numbers come from this computer.
import { bill } from './bill.js';
import { ask, place, plain, send } from './bridge.js';
import { pair } from './pair.js';
import { recording } from './recording.js';
import { cookie } from './shape.js';
import { waiting } from './waiting.js';

const $ = (id) => document.getElementById(id);
const MODELS = {
  chat: ['Sarvam 105B', 'thinks and chats'],
  glm: ['GLM 5.3 Flash', 'thinks and chats'],
  gemma: ['Gemma 4', 'looks at pictures and writes notes'],
  prism: ['Sarvam Prism', 'checks the risk'],
  saaras: ['Saaras v4', 'hears you'],
  bulbul: ['Bulbul v4 Flash', 'speaks'],
  mayura: ['Mayura', 'translates questions'],
  documents: ['Document AI', 'reads bills'],
  meetings: ['Saaras v4', 'writes down meetings'],
  dictate: ['Dictate', 'turns recordings into notes'],
};
const EMPTY = { requests: 0, input: 0, cached: 0, output: 0, letters: 0, ms: 0, unknown: 0, pages: 0, rupees: 0 };

const make = (tag, props = {}, ...inside) => {
  const el = Object.assign(document.createElement(tag), props);
  el.append(...inside);
  return el;
};
const whole = (n) => Math.round(n).toLocaleString('en-IN');
/** 12,900 is shorter as 12.9K. */
const short = (n) => new Intl.NumberFormat('en', { notation: 'compact', maximumFractionDigits: 1 }).format(n);
const rupees = (n) => (n > 0 && n < 0.01 ? 'less than ₹0.01' : `₹${n.toLocaleString('en-IN', { minimumFractionDigits: 2, maximumFractionDigits: 2 })}`);
const minutes = (ms) => { const s = Math.round(ms / 1000); return s < 60 ? `${s} s` : `${Math.floor(s / 60)} min ${s % 60} s`; };
const name = (date, style = { day: 'numeric', month: 'short' }) => new Date(`${date}T12:00`).toLocaleDateString('en-IN', style);

const used = (key, c) => ({
  saaras: () => `${minutes(c.ms)} of sound`,
  meetings: () => `${minutes(c.ms)} of talk`,
  dictate: () => `${minutes(c.ms)} of talk`,
  bulbul: () => `${whole(c.letters)} letters`,
  mayura: () => `${whole(c.letters)} letters`,
  prism: () => `${short(c.input)} tokens`,
  documents: () => `${whole(c.pages)} ${c.pages === 1 ? 'page' : 'pages'}`,
}[key] ?? (() => `${short(c.input)} in, ${short(c.output)} out`))();

/** The last days up to today, also the empty ones. */
function lastDays(today, count) {
  const at = new Date(`${today}T12:00Z`);
  return Array.from({ length: count }, (_, i) => new Date(at - (count - 1 - i) * 86400000).toISOString().slice(0, 10));
}

const models = (day) => Object.values(day?.models ?? {});
const tokensOf = (day) => models(day).reduce((n, c) => n + c.input + c.output, 0);
const rupeesOf = (day) => models(day).reduce((n, c) => n + c.rupees, 0);

/** The next round number for the top of the chart. Its half is short to write too. */
function round(top) {
  if (!top) return 1;
  const ten = 10 ** Math.floor(Math.log10(top));
  return [1, 2, 3, 4, 5, 6, 8, 10].map((n) => n * ten).find((n) => n >= top);
}

/** Each day is one pill in two colours: the tokens grow up from the middle and the rupees grow down. Each half has its own scale. */
function draw(days, dates) {
  const tokens = dates.map((date) => tokensOf(days[date]));
  const costs = dates.map((date) => rupeesOf(days[date]));
  const [most, dearest] = [round(Math.max(...tokens)), round(Math.max(...costs))];
  const tip = make('div', { id: 'tip', hidden: true });
  tip.setAttribute('role', 'status');
  const bars = make('div', { className: 'bars' }, ...dates.map((date, i) => {
    const bar = make('button', { type: 'button', className: 'bar' }, make('i', { className: 'tokens' }), make('i', { className: 'rupees' }));
    bar.style.setProperty('--tokens', tokens[i] / most);
    bar.style.setProperty('--rupees', costs[i] / dearest);
    const words = [`${whole(tokens[i])} tokens`, rupees(costs[i])];
    bar.setAttribute('aria-label', `${name(date)}: ${words.join(', ')}`);
    const show = () => {
      tip.replaceChildren(make('b', { className: 'tokens', textContent: words[0] }), make('b', { className: 'rupees', textContent: words[1] }), name(date, { weekday: 'short', day: 'numeric', month: 'short' }));
      tip.hidden = false;
      const x = bar.offsetLeft + bar.offsetWidth / 2;
      tip.style.left = `${Math.min(Math.max(x, tip.offsetWidth / 2), bars.offsetWidth - tip.offsetWidth / 2)}px`;
    };
    bar.onpointerenter = bar.onfocus = show;
    bar.onpointerleave = bar.onblur = () => { tip.hidden = true; };
    return bar;
  }));
  const axis = make('div', { className: 'axis' }, ...[tokens.some(Boolean) && short(most), '0', costs.some(Boolean) && `₹${Number(dearest.toPrecision(3))}`].map((text) => make('span', { textContent: text || '' })));
  axis.setAttribute('aria-hidden', 'true');
  const every = dates.length > 7 ? Math.ceil(dates.length / 5) : 1;
  const feet = make('div', { className: 'feet' }, ...dates.map((date, i) => make('span', { textContent: (dates.length - 1 - i) % every ? '' : i === dates.length - 1 ? 'Today' : name(date) })));
  feet.setAttribute('aria-hidden', 'true');
  $('chart').replaceChildren(axis, make('div', { className: 'plot' }, bars, tip), feet);
}

export function home() {
  $('perch').prepend(cookie(8, 0.07));
  $('cost').prepend(cookie(12, 0.045));
  let data = null;

  function render() {
    const { days, today, tasks, pricesFrom, waiting: line = [] } = data;
    const count = Number(document.querySelector('[name=range]:checked').value);
    const dates = lastDays(today, count);
    const here = dates.map((date) => days[date]).filter(Boolean);
    const sum = (of) => here.reduce((n, day) => n + of(day), 0);

    $('total-value').textContent = short(sum(tokensOf));
    $('total-name').textContent = here.length ? `tokens in ${count} days` : 'tokens. Dost counts from now on.';
    draw(days, dates);
    $('cost').querySelector('strong').textContent = rupees(sum(rupeesOf));
    $('cost').querySelector('span').textContent = 'Estimated cost';
    const facts = [['Requests from you', sum((d) => d.asked)], ['Words from you', sum((d) => d.words)], ['Steps done', sum((d) => d.steps)]];
    $('facts').replaceChildren(...facts.map(([title, n]) => make('div', {}, make('dt', { textContent: title }), make('dd', { textContent: whole(n) }))));

    $('models').querySelector('tbody').replaceChildren(...Object.entries(MODELS).map(([key, [title, job]]) => {
      const c = here.reduce((all, day) => Object.fromEntries(Object.keys(EMPTY).map((k) => [k, all[k] + (day.models[key]?.[k] ?? 0)])), EMPTY);
      const head = make('th', { scope: 'row' }, title, make('small', { textContent: job }));
      return make('tr', { className: c.requests ? '' : 'none' }, head, make('td', { textContent: whole(c.requests) }), make('td', { textContent: c.requests ? used(key, c) : 'nothing' }, ...(c.unknown ? [make('small', { textContent: `Sarvam gave no numbers for ${whole(c.unknown)}` })] : [])), make('td', { textContent: key === 'documents' && c.requests ? 'not counted' : rupees(c.rupees) }));
    }));
    const unknown = sum((day) => models(day).reduce((n, c) => n + (c.unknown ?? 0), 0));
    const missing = unknown ? `For ${whole(unknown)} ${unknown === 1 ? 'request' : 'requests'} Sarvam gave no numbers, so the tokens and the rupees are too low. ` : '';
    $('basis').replaceChildren(`${missing}Rupees are an estimate: the counts on this ${place.device} times Sarvam's public prices of ${pricesFrom}, without tax or a plan. Your real bill is on `,
      make('a', { href: 'https://indus.sarvam.ai/billing', target: '_blank', rel: 'noreferrer', textContent: 'Indus' }), '.');

    const held = line.every((task) => task.held);
    $('waiting').hidden = !line.length;
    $('waiting').querySelector('h3').textContent = held ? 'They wait for you' : 'After what Dost does now';
    $('waiting').querySelector('ul').replaceChildren(...line.map((task, i) => waiting(task, i, change)));
    $('waiting-start').hidden = !held;
    $('tasks').replaceChildren(...(tasks.length ? tasks.sort((a, b) => a.at - b.at).map((task) => {
      const remove = make('button', { type: 'button', textContent: 'Remove' });
      remove.setAttribute('aria-label', `Remove: ${task.task}`);
      remove.onclick = () => { send('remove-later', task.id); data.tasks = data.tasks.filter((t) => t.id !== task.id); render(); };
      const when = new Date(task.at).toLocaleString('en-IN', { weekday: 'short', day: 'numeric', month: 'short', hour: 'numeric', minute: '2-digit' });
      return make('li', {}, make('time', { textContent: task.repeat === 'none' ? when : `${when}, ${task.repeat}` }), make('span', { textContent: task.task }, ...(task.on ? [make('small', { textContent: `Starts on ${task.on}` })] : [])), remove);
    }) : [make('li', { className: 'none', textContent: 'Say "Kal subah 9 baje bijli ka bill" and it waits here.' })]));
  }

  /** The list changes in the engine, so the page asks for the new one. */
  function change(what) {
    send('change-list', what);
    setTimeout(() => page.show(), 200);
  }
  $('waiting-start').onclick = () => change({ start: true });
  for (const input of document.querySelectorAll('#filters input')) input.onchange = render;
  bill(() => page.show());
  pair();
  recording();
  setInterval(() => { if (data && !$('home').hidden && !document.hidden) page.show(); }, 5000);
  const page = {
    async show() {
      try {
        const next = await ask('home');
        // A new picture would close the number under the mouse, so only new numbers make one.
        if (JSON.stringify(next) !== JSON.stringify(data)) { data = next; render(); }
      } catch (error) {
        $('total-name').textContent = plain(error);
      }
    },
  };
  return page;
}
