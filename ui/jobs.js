// The jobs in the background, on the Work page. A job gets only what the user writes here.
import { ask, follow, plain } from './bridge.js';
import { onSaved, settings } from './settings.js';

const $ = (id) => document.getElementById(id);
const make = (tag, props = {}, ...inside) => {
  const el = Object.assign(document.createElement(tag), props);
  el.append(...inside);
  return el;
};
const time = (ms) => (ms < 60000 ? `${Math.max(1, Math.round(ms / 1000))} s` : `${Math.floor(ms / 60000)} min ${Math.round((ms % 60000) / 1000)} s`);
const rupees = (n) => (n < 0.01 ? 'less than ₹0.01' : `₹${n.toFixed(2)}`);

export function jobs() {
  const form = $('job-form');
  const { request, facts } = form.elements;
  let all = [];

  const say = (text = '') => { $('job-note').textContent = text; };
  const act = async (what, more) => {
    say();
    try {
      return await ask('job', { do: what, ...more });
    } catch (error) {
      say(plain(error));
    }
  };

  form.onsubmit = async (event) => {
    event.preventDefault();
    if (!request.value.trim()) return request.focus();
    if (await act('start', { request: request.value, facts: facts.value })) form.reset();
  };
  $('job-turn-on').onclick = async () => {
    try {
      await ask('save_settings', { backgroundJobs: true });
      settings.backgroundJobs = document.querySelector('[name=backgroundJobs]').checked = true;
      choices();
      request.focus();
    } catch (error) {
      say(plain(error));
    }
  };

  function choices() {
    const on = settings.backgroundJobs === true;
    form.hidden = !on;
    $('job-off').hidden = on;
    const most = `₹${settings.jobLimit ?? 10}`;
    $('job-price').textContent = `A job stops at ${most}.`;
    $('job-off').querySelector('span').textContent = `A job costs more than a question, but never more than ${most}. You can change that in the settings.`;
  }

  /** The line under the title: what happens now, or how it ended. */
  function how(job) {
    const took = job.began ? time((job.ended || Date.now()) - job.began) : '';
    const cost = job.spent > 0 ? `${rupees(job.spent)} by the price list` : '';
    const facts = [took, cost].filter(Boolean).join(', ');
    if (job.stage === 'waiting') return job.step || 'It starts after the job before it.';
    if (job.stage === 'working') return [job.step || 'It starts', facts].filter(Boolean).join(' · ');
    if (job.stage === 'stopped') return 'You stopped it.';
    if (job.stage === 'failed') return job.problem;
    const doubt = job.unproven ? `${job.unproven} price${job.unproven === 1 ? '' : 's'} not verified, with a mark in the PDF` : '';
    return [job.file, doubt, facts].filter(Boolean).join(' · ');
  }

  function row(job) {
    const button = (text, what, go = false) => make('button', { type: 'button', className: go ? 'key go' : 'key', textContent: text, onclick: () => act(what, { id: job.id }) });
    const buttons = {
      waiting: () => [button('Cancel', 'cancel')],
      working: () => [button('Cancel', 'cancel')],
      done: () => [button('Open the PDF', 'open', true), button('Remove from the list', 'remove')],
      failed: () => [button(job.written ? 'Try the PDF again' : 'Start again', 'again'), button('Remove from the list', 'remove')],
      stopped: () => [button('Start again', 'again'), button('Remove from the list', 'remove')],
    }[job.stage]();
    const line = make('li', {}, make('b', { textContent: job.title }));
    Object.assign(line.dataset, { id: job.id, stage: job.stage });
    if (job.title !== job.request) line.append(make('small', { textContent: job.request }));
    line.append(make('p', { textContent: how(job) }), make('div', { className: 'knobs' }, ...buttons));
    return line;
  }

  function draw() {
    // A new list would take the focus from a button that the user is on.
    const at = document.activeElement?.closest('#job-list li');
    const place = at && [[...at.parentNode.children].indexOf(at), [...at.querySelectorAll('button')].indexOf(document.activeElement)];
    $('job-list').replaceChildren(...all.map(row));
    if (place) $('job-list').children[place[0]]?.querySelectorAll('button')[place[1]]?.focus();
    // A screen reader hears a new step, and not every second.
    const step = all.find((job) => job.stage === 'working')?.step ?? '';
    if ($('job-step').textContent !== step) $('job-step').textContent = step;
  }

  follow('job_watch', (state) => {
    all = state;
    draw();
  });
  setInterval(() => {
    const now = all.findIndex((job) => job.stage === 'working');
    const line = now >= 0 && $('job-list').children[now]?.querySelector('p');
    if (line) line.textContent = how(all[now]);
  }, 1000);
  onSaved(choices);
  choices();
  return { show: choices };
}
