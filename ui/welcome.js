// The welcome tour: the first thing that a new user sees. Each step saves what it asked, so nothing is lost when the user leaves.
import { chosen, find } from './audio/devices.js';
import { micProblem, openMic } from './audio/mic.js';
import { Speaker } from './audio/speaker.js';
import { bird, looks, tint } from './bird.js';
import { BIRDS } from './birds.js';
import { ask, place, plain } from './bridge.js';
import { HELLO } from './greetings.js';
import { cookie } from './shape.js';

const $ = (id) => document.getElementById(id);
const make = (tag, props = {}, ...inside) => {
  const el = Object.assign(document.createElement(tag), props);
  el.append(...inside);
  return el;
};
// The colour of the page in each step. The bird that the user picks gives the colours. Only the phone has the step `hands`.
const WASH = { hello: 'accent', name: 'second', language: 'chest', key: 'accent', bird: 'second', talk: 'chest', hands: 'second', boss: 'accent', done: 'second' };
const HELLOS = ['Namaste!', 'नमस्ते!', ...Object.entries(HELLO).filter(([code]) => code !== 'ur').map(([, word]) => word)];

export function welcome(settings) {
  const page = $('welcome');
  const steps = [...page.querySelectorAll('[data-step]')];
  const speaker = new Speaker();
  const wish = { ...settings }; // What the user chose until now.
  let at = 0;
  let sample = 0;
  let ready = false;

  const host = bird($('host').querySelector('canvas'), { id: 'bulbul', branch: false, voice: () => speaker.level });
  const pats = [];
  const firstName = () => $('tour-name').value.trim().split(/\s+/)[0];
  function say(words) {
    $('says').textContent = words;
    $('says').hidden = !words;
  }
  function wear(id) {
    wish.mascot = id;
    tint(document.documentElement, host.wear({ id, custom: settings.custom }));
  }

  // ---------------------------------------------------------------- the parts, made at the first visit

  function build() {
    ready = true;
    $('host').prepend(cookie(12, 0.06));
    Object.keys(BIRDS).forEach((id, i) => {
      const canvas = make('canvas', { className: 'bird' });
      const nest = make('div', { className: 'nest' }, cookie(6 + i, 0.09 - i * 0.007), canvas);
      nest.style.setProperty('--at', i);
      nest.style.setProperty('--own', (BIRDS[id].pages ?? [BIRDS[id].colors.head])[0]);
      $('flock').append(nest);
      pats.push(bird(canvas, { id, branch: false }));

      const face = make('canvas', { className: 'bird' });
      const pick = make('input', { type: 'radio', name: 'tour-bird', value: id, checked: id === wish.mascot });
      const card = make('label', { className: 'pick' }, cookie(6 + i, 0.09 - i * 0.007), pick, face, make('b', { textContent: BIRDS[id].name }), make('small', { textContent: BIRDS[id].about }));
      const live = bird(face, { id, branch: false });
      pick.onchange = () => { wear(id); live.touch('pat'); host.touch('pat'); say(`I am ${BIRDS[id].name}!`); };
      $('tour-birds').append(card);
    });
    for (const [code, name] of settings.languages) {
      const pick = make('input', { type: 'radio', name: 'tour-language', value: code, checked: code === wish.language });
      pick.onchange = () => {
        wish.language = code;
        const hello = HELLO[code.split('-')[0]] ?? (code.startsWith('en') ? 'Hello!' : 'नमस्ते!');
        say(code === 'auto' ? 'I listen to all of them' : hello);
        host.touch('pat');
      };
      $('tour-languages').append(make('label', {}, pick, make('span', { textContent: name })));
    }
    const keys = settings.hotkey.replace('Control', 'Ctrl').split('+');
    $('tour-keys').append(...keys.flatMap((key, i) => [...(i ? [' + '] : []), make('kbd', { textContent: key })]));
    $('tour-dots').append(...steps.map(() => make('li')));
    $('tour-name').value = settings.userName ?? '';
    $('tour-start').checked = settings.startWithComputer;
    $('tour-memory').checked = settings.memory;
    $('tour-ask').checked = !settings.trustRequests;
    page.querySelector(`[name=tour-hold][value="${settings.holdToTalk ? 'yes' : ''}"]`).checked = true;
    if (BIRDS[settings.mascot]) wear(settings.mascot);
    // The hello goes through the languages of India.
    let word = 0;
    setInterval(() => {
      if (at || page.hidden) return;
      word = (word + 1) % HELLOS.length;
      const title = steps[0].querySelector('h1');
      title.textContent = HELLOS[word];
      pats[word % pats.length].touch('pat');
    }, 1700);
  }

  function show(next) {
    endMic();
    speaker.stop();
    at = Math.min(Math.max(next, 0), steps.length - 1);
    const { step } = steps[at].dataset;
    page.dataset.at = step;
    page.style.setProperty('--wash', `var(--${WASH[step]})`);
    page.style.setProperty('--on-wash', `var(--on-${WASH[step]})`);
    steps.forEach((form, i) => { form.hidden = i !== at; });
    [...$('tour-dots').children].forEach((dot, i) => { dot.dataset.is = i < at ? 'past' : i === at ? 'now' : ''; });
    $('tour-count').textContent = `Step ${at + 1} of ${steps.length}`;
    $('tour-back').hidden = at === 0;
    $('tour-skip').hidden = step === 'done';
    host.state('idle');
    const name = firstName();
    if (step === 'boss') host.state('asking');
    if (step === 'done') steps[at].querySelector('h1').textContent = name ? `Ho gaya, ${name}!` : 'Ho gaya!';
    if (step === 'done') pats.forEach((live, i) => setTimeout(() => live.touch('pet'), i * 140));
    say({ name: name && `Hello, ${name}!`, language: name && `Nice to meet you, ${name}!`, key: 'Bas ek chaabi…', bird: `I am ${looks({ id: wish.mascot, custom: settings.custom }).name}!`, talk: 'I am listening', boss: 'Pakka promise' }[step] || '');
    page.scrollTop = 0;
    (steps[at].querySelector('.line') ?? steps[at].querySelector('h1')).focus({ preventScroll: true });
  }

  // ---------------------------------------------------------------- what each step does before the next one

  const save = (change) => ask('save_settings', change);
  async function hear(language) {
    host.state('speaking');
    try {
      const pcm = await ask('sample', { mascot: wish.mascot, sounds: settings.sounds, custom: settings.custom, language, apiKey: $('tour-key').value.trim(), spokenReplies: true });
      await speaker.route(await find('audiooutput', chosen().speaker));
      speaker.play({ id: ++sample, block: new Int16Array(pcm) });
      await new Promise((done) => { setTimeout(done, pcm.byteLength / 48); });
    } finally {
      host.state('idle');
    }
  }

  const leave = {
    name: () => save({ userName: $('tour-name').value.trim() }),
    language: () => save({ language: wish.language }),
    async key() {
      const apiKey = $('tour-key').value.trim();
      const note = $('tour-key-note');
      if (!apiKey) {
        if (settings.hasKey) return true;
        note.textContent = 'Paste your key first. Without it I cannot hear, think or speak.';
        return false;
      }
      note.textContent = 'Checking…';
      say('Ek second…');
      try {
        await hear('auto'); // A short sentence of Bulbul. A wrong key gives an error here.
      } catch (error) {
        note.textContent = plain(error);
        say('Hmm, not this one');
        return false;
      }
      await save({ apiKey });
      settings.hasKey = true;
      $('tour-key').value = '';
      note.textContent = 'Your key works, and it is saved.';
      return true;
    },
    bird: () => save({ mascot: wish.mascot }),
    talk: () => save({ holdToTalk: Boolean(page.querySelector('[name=tour-hold]:checked').value) }),
    boss: () => save({ startWithComputer: $('tour-start').checked, memory: $('tour-memory').checked, trustRequests: !$('tour-ask').checked }),
    done() { end('home'); return false; },
  };
  /** The other pages read the settings when they load, so they load again. */
  function end(where) {
    location.hash = where;
    location.reload();
  }

  steps.forEach((form, i) => {
    form.onsubmit = async (event) => {
      event.preventDefault();
      const go = form.querySelector('.big');
      if (go.disabled) return;
      go.disabled = true;
      try {
        if ((await leave[form.dataset.step]?.()) !== false && at === i) show(i + 1);
      } catch (error) {
        say(plain(error));
      } finally {
        go.disabled = false;
      }
    };
  });
  $('tour-back').onclick = () => show(at - 1);
  $('tour-skip').onclick = () => end(settings.hasKey ? 'home' : 'settings');
  $('tour-name').oninput = () => {
    const name = firstName();
    say(name ? `Hello, ${name}!` : '');
    if (name) host.touch('pat');
  };
  $('tour-key').oninput = () => { host.touch('pat'); };
  $('tour-hear').onclick = async () => {
    const button = $('tour-hear');
    button.disabled = true;
    try {
      await hear(wish.language);
    } catch (error) {
      $('tour-bird-note').textContent = settings.hasKey ? plain(error) : 'I get my voice when you give me a key.';
    } finally {
      button.disabled = false;
    }
  };

  // ---------------------------------------------------------------- the microphone

  let mic = null;
  let turn = 0;
  function endMic() {
    turn += 1;
    mic?.close();
    mic = null;
    host.open(false);
    host.level(0);
    $('tour-mic').textContent = 'Test my microphone';
    $('tour-mic').setAttribute('aria-pressed', 'false');
  }
  $('tour-mic').onclick = async () => {
    if ($('tour-mic').getAttribute('aria-pressed') === 'true') return endMic();
    const mine = ++turn;
    $('tour-mic').textContent = 'End the test';
    $('tour-mic').setAttribute('aria-pressed', 'true');
    host.open(true);
    let heard = false;
    try {
      const opened = await openMic((_, loud) => {
        host.level(Math.min(1, loud * 8));
        if (!heard && loud > 0.03) { heard = true; say('Sunai de raha hai!'); }
      }, await find('audioinput', chosen().mic), chosen().ignoreSound);
      if (mine === turn) mic = opened;
      else opened.close();
    } catch (error) {
      if (mine !== turn) return;
      endMic();
      $('tour-mic-note').textContent = micProblem(error, place.microphone);
    }
  };
  addEventListener('pagehide', endMic);
  // Another page of the window ends the test too.
  addEventListener('hashchange', () => { if (location.hash !== '#welcome') endMic(); });

  return {
    show() {
      if (ready) return; // The window got the focus again.
      build();
      show(0);
    },
  };
}
