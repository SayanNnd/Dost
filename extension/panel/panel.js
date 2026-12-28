// The side panel: it draws what the engine says and sends back what the user does.
import { micState, openMic, micProblem } from '../../ui/audio/mic.js';
import { Speaker } from '../../ui/audio/speaker.js';
import { bird, tint } from '../../ui/bird.js';
import { elsewhere } from '../../ui/devices.js';
import { waiting } from '../../ui/waiting.js';
import { inPage } from '../page/inject.js';
import { follow, share } from '../share.js';
import init, { Dost } from '../wasm/dost.js';

const $ = (id) => document.getElementById(id);
const [settings] = await Promise.all([chrome.storage.local.get(null), init()]);
const speaker = new Speaker();
const mascot = bird(document.querySelector('.bird'), { branch: false, voice: () => speaker.level });
const look = mascot.wear({ id: settings.mascot, custom: settings.custom });
tint(document.documentElement, look);
$('name').textContent = look.name;

const STATUS = { idle: 'Ready', listening: 'Listening', thinking: 'Working on it', speaking: 'Speaking', asking: 'Waiting for your answer' };
const STEP = {
  read_page: () => 'Reading the page',
  look_up: () => 'Looking it up',
  read_website: (a) => `Reading ${a.url.replace(/^https?:\/\/(www\.)?/, '').split('/')[0]}`,
  open_url: (a) => `Opening ${a.url}`,
  click: () => 'Clicking',
  type: (a) => `Typing "${a.text}"`,
  choose: (a) => `Choosing "${a.option}"`,
  scroll: (a) => `Scrolling ${a.direction}`,
  go_back: () => 'Going back',
  list_tabs: () => 'Looking at your tabs',
  switch_tab: () => 'Switching tab',
  wait_for_user: () => 'Continuing',
  note: () => 'Making a note',
  calculate: (a) => `Working out ${a.sum}`,
  checklist: () => 'Checking the list',
  plan: (a) => (a.again ? 'Planning another way' : 'Planning the steps'),
  fill_private_field: () => 'Filling a private field',
  do_later: (a) => `Saving for later: ${a.task}`,
  list_later: () => 'Looking at saved tasks',
  cancel_later: () => 'Removing a saved task',
  remember: () => 'Remembering it',
  forget: () => 'Forgetting it',
  change_setting: () => 'Looking at the settings of Dost',
};

let listening = false;
let busy = false;
let lastStep = null;
let mic = null;
let own = false; // The user changed a setting with words, and that task still runs.
let last = '';

function add(className, text) {
  $('welcome')?.remove();
  const el = document.createElement('div');
  el.className = className;
  el.textContent = text;
  $('log').append(el);
  el.scrollIntoView({ block: 'end' });
  return el;
}

function level(value) {
  mascot.level(Math.min(1, value * 8));
}

async function hear(on) {
  if (!on) {
    mic?.close();
    mic = null;
    return level(0);
  }
  try {
    const opened = await openMic((pcm, loud) => { engine.audio(new Uint8Array(pcm)); level(loud); });
    if (listening && !mic) mic = opened;
    else opened.close();
  } catch (error) {
    engine.stopListening();
    show.error(micProblem(error, 'the settings of Dost'));
  }
}

const show = {
  state(name) {
    busy = name !== 'idle';
    if (name !== 'thinking') closeSecret(); // A stop closes the field too.
    document.body.dataset.state = name;
    mascot.state(name);
    $('status').textContent = STATUS[name === 'idle' && listening ? 'listening' : name];
  },
  listening(on) {
    if (on === listening) return;
    listening = on;
    $('talk').setAttribute('aria-pressed', String(on));
    mascot.open(on);
    $('talk-label').textContent = on ? 'Stop' : 'Talk';
    show.state(document.body.dataset.state);
    hear(on);
  },
  live(text) { $('live').textContent = text; },
  user: (text) => add('said user', text),
  dost: (text) => add('said dost', last = text),
  own() { own = true; },
  error: (message) => add('error', message),
  step({ name, args, state, text }) {
    if (state === 'running' || state === 'refused') {
      const words = STEP[name]?.(args) || name;
      lastStep = add('step', state === 'refused' ? `Not done: ${words}` : words);
    }
    if (!lastStep) return;
    lastStep.dataset.state = state;
    if (state === 'done' && name === 'click') lastStep.textContent = text;
  },
  timing([name, ms]) { console.info(`Dost timing: ${name} ${ms} ms`); },
  buttons([yes, no]) {
    $('yes').textContent = yes;
    $('no').textContent = no;
  },
  ask(sentence) {
    $('ask').hidden = !sentence;
    if (!sentence) return;
    // Under the question stand the exact words that go out.
    const [question, ...exact] = sentence.split('\n');
    const [first, second] = $('ask').querySelectorAll('p');
    first.textContent = question;
    second.textContent = exact.join('\n');
    second.hidden = !exact.length;
  },
  /** The tasks that wait for their turn. After a stop they wait for the user. */
  list(tasks) {
    $('next').hidden = !tasks.length;
    const held = tasks.length > 0 && tasks.every((t) => t.held);
    $('next').querySelector('h2').textContent = held ? 'Waiting for you' : 'After this';
    $('next-start').hidden = !held;
    $('next').querySelector('ul').replaceChildren(...tasks.map((task, i) => waiting(task, i, (change) => engine.changeList(change))));
  },
  later(tasks) {
    $('later').hidden = !tasks.length;
    $('later').querySelector('ul').replaceChildren(...tasks.map((t) => {
      const li = document.createElement('li');
      const text = document.createElement('span');
      const when = new Date(t.at).toLocaleString('en-IN', { weekday: 'short', day: 'numeric', month: 'short', hour: 'numeric', minute: '2-digit' });
      text.textContent = `${when}${t.repeat === 'none' ? '' : ` (${t.repeat})`}: ${t.task}${t.on ? ` (starts on ${t.on})` : ''}`;
      const remove = document.createElement('button');
      remove.type = 'button';
      remove.className = 'quiet';
      remove.textContent = 'Remove';
      remove.onclick = () => engine.removeLater(t.id).catch((e) => show.error(e.message));
      li.append(text, remove);
      return li;
    }));
  },
  voice: (part) => speaker.play(part),
  /** How a task goes here, for the other devices. */
  task(change) { if (settings.linked) tell({ do: 'task', ...change }); },
};

/** The work goes on when the other devices hear nothing about it. */
const tell = (change) => share(change).catch((error) => console.warn('The other devices:', error.message));

// A private value goes from this form to the field on the page. The engine, the model and the history never get it.
let closeSecret = () => {};
function askSecret({ name, origin, title }) {
  const form = $('secret');
  form.querySelector('p').textContent = `Type the value for ${name || 'a private field'} on ${origin} (${title})`;
  form.hidden = false;
  form.elements.value.focus();
  return new Promise((resolve) => {
    closeSecret = (value = null) => {
      closeSecret = () => {};
      form.reset();
      form.hidden = true;
      resolve(value);
    };
    form.onsubmit = (event) => {
      event.preventDefault();
      if (form.elements.value.value) closeSecret(form.elements.value.value);
    };
    $('secret-no').onclick = () => closeSecret();
  });
}

async function hands(tabId, name, args) {
  if (name !== 'fillPrivate') return inPage(tabId, name, args);
  const field = await inPage(tabId, 'secret', args);
  if (!field) return { ok: false, text: 'This is not a private field. Use type.' };
  const value = await askSecret(field);
  if (value === null) return { ok: false, text: 'The user did not fill this field. Do not ask for it again.' };
  return inPage(tabId, 'fillSecret', [...args, value, field.origin]);
}

const engine = new Dost(settings, (type, payload) => show[type]?.(payload), hands);

const hears = settings.speechInput !== false;
const canTalk = async () => Boolean(settings.apiKey) && hears && (await micState()) === 'granted';
// While Dost works, the button is Stop, and that needs no microphone.
const talk = async () => (busy || (settings.apiKey && !hears) || (await canTalk()) ? engine.talk() : chrome.runtime.openOptionsPage());
const type = (text) => (settings.apiKey ? engine.submit(text) : chrome.runtime.openOptionsPage());

$('talk').onclick = talk;
$('yes').onclick = () => engine.press('yes');
$('no').onclick = () => engine.press('no');
$('next-start').onclick = () => engine.changeList({ start: true });
$('settings').onclick = () => chrome.runtime.openOptionsPage();
$('typed').onsubmit = (event) => {
  event.preventDefault();
  const text = event.target.text.value.trim();
  event.target.reset();
  if (text) type(text);
};
$('examples').onclick = ({ target }) => target.closest('button') && type(target.closest('button').textContent);

chrome.runtime.onMessage.addListener(({ type: kind }) => { if (kind === 'talk') talk(); });
/** The answer of the task that changed the setting comes first, and stays on the screen. What waits in the list goes on after it. */
async function startAgain() {
  const { tasks, goes } = await engine.windDown();
  sessionStorage.setItem('before', JSON.stringify({ tasks, goes, last }));
  location.reload();
}
// New settings need a fresh start. It also ends the work and the voice that still use the old ones. Only a new tone counts at once, in the same talk.
chrome.storage.onChanged.addListener((changes) => {
  if (changes.linked) settings.linked = changes.linked.newValue;
  if (changes.later) {
    // Another device can have answered a question that is open here.
    engine.lookLater();
    show.later([...changes.later.newValue ?? []].sort((a, b) => a.at - b.at));
  }
  const keys = Object.keys(changes).filter((key) => !['later', 'memories', 'devices', 'linked'].includes(key));
  if (!keys.length) return;
  if (keys.some((key) => !['profanity', 'funny'].includes(key))) return own ? startAgain() : location.reload();
  own = false;
  for (const key of keys) settings[key] = changes[key].newValue;
  engine.restyle(settings);
});

const others = elsewhere($('elsewhere'));
const heard = ({ state, tasks }) => others(state.me ? tasks : []);
if (settings.linked) tell({ do: 'open' });
follow(heard, () => settings.linked);

await engine.start();
const before = JSON.parse(sessionStorage.getItem('before') ?? 'null');
sessionStorage.removeItem('before');
if (before?.last) show.dost(before.last);
if (before?.tasks.length) engine.keepList(before.tasks);
if (await canTalk()) engine.listen();
if (before?.goes) engine.changeList({ start: true });
