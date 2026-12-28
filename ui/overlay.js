// Draws what the engine says and sends back what the user does. It also owns the microphone and the speaker.
import { chosen, find, onChange } from './audio/devices.js';
import { openMic, micProblem } from './audio/mic.js';
import { isQuiet, record, time } from './audio/recorder.js';
import { Speaker } from './audio/speaker.js';
import { bird, tint } from './bird.js';
import { connect, send, upload } from './bridge.js';
import { petting } from './petting.js';
import { branch, glow } from './scene.js';
import { telling } from './telling.js';
import { waiting } from './waiting.js';

const $ = (id) => document.getElementById(id);
const speaker = new Speaker();
// The beak follows the voice. A written answer has none, so the beak moves as if it had.
let writing = false;
const mascot = bird(document.querySelector('.bird'), { branch: false, voice: () => (writing ? 0.5 + 0.5 * Math.sin(performance.now() / 70) : speaker.level) });
petting($('pat'), mascot.touch);
const answer = telling($('reply'), (on) => {
  writing = on;
  mascot.state(on ? 'speaking' : look(now.state));
});
branch($('branch'));
const light = glow((on) => send('glow', on), () => speaker.level);
const route = async () => speaker.route(await find('audiooutput', chosen().speaker));
onChange(route);
route();

const STATUS = { idle: 'Ready', listening: 'Listening', thinking: 'Working on it', speaking: 'Speaking', asking: 'Waiting for your answer', paused: 'Paused', guiding: 'Teaching you' };
// In a lesson the bird waits for the user, as it does with a question.
function look(state) {
  return state === 'guiding' ? 'asking' : state;
}
const siteOf = (url) => url.replace(/^https?:\/\/(www\.)?/i, '').split('/')[0];
const STEP = {
  read_screen: () => 'Reading the screen',
  open_app: (a) => `Opening ${a.name}`,
  look_up: () => 'Looking it up',
  read_website: (a) => `Reading ${siteOf(a.url)}`,
  open_website: (a) => `Opening ${a.url}`,
  open_folder: (a) => `Opening ${a.name}`,
  click: (a) => (a.button === 'right' ? 'Right-clicking' : 'Clicking'),
  mouse: (a) => (a.button ? `Pressing the ${a.button} mouse button` : 'Moving the mouse'),
  type: (a) => `Typing "${a.text}"`,
  press_key: (a) => `Pressing ${a.keys}`,
  scroll: (a) => `Scrolling ${a.direction}`,
  list_windows: () => 'Looking at your windows',
  switch_window: () => 'Switching window',
  look_at_screen: () => 'Looking at a picture of the screen',
  click_picture: (a) => `Clicking ${a.target}`,
  drag: () => 'Dragging',
  moves: () => 'Making some moves',
  paint: () => 'Drawing',
  draw: (a) => (a.clear ? 'Removing the drawing' : 'Drawing on your screen'),
  media: (a) => `Sound: ${a.action.replace('_', ' ')}`,
  wait_for_user: () => 'Continuing',
  guide: (a) => `Step ${a.step} of ${a.steps} done`,
  note: () => 'Making a note',
  calculate: (a) => `Working out ${a.sum}`,
  checklist: () => 'Checking the list',
  plan: (a) => (a.again ? 'Planning another way' : 'Planning the steps'),
  fill_private_field: () => 'Filling a private field',
  enter_command: () => 'Entering the command',
  run_command: (a) => `Running ${a.command}`,
  read_github_issue: (a) => `Reading issue ${a.number} on GitHub`,
  list_github_issues: () => 'Reading the issues on GitHub',
  linkedin_draft: () => 'Writing the LinkedIn draft',
  linkedin_post: () => 'Posting on LinkedIn',
  background_report: () => 'Starting the job',
  do_later: (a) => `Saving for later: ${a.task}`,
  list_later: () => 'Looking at saved tasks',
  cancel_later: () => 'Removing a saved task',
  remember: () => 'Remembering it',
  forget: () => 'Forgetting it',
  change_setting: () => 'Looking at the settings of Dost',
};

let listening = false;
let ended = null; // The job of the card.
let mic = null;
// What the one line shows: the words of the user, an error, the present action, or the state.
const now = { state: 'idle', step: '', live: '', error: '', paused: '' };

function draw() {
  const state = (now.state === 'paused' && now.paused) || STATUS[now.state === 'idle' && listening ? 'listening' : now.state];
  const kind = ['live', 'error', 'step'].find((k) => now[k]) || 'state';
  $('status').dataset.kind = kind;
  document.body.classList.toggle('words', kind === 'live'); // They take the place of the line for typing.
  // The bird and the light show the plain states. Only news needs words.
  $('caption').classList.toggle('quiet', kind === 'state' && now.state !== 'paused');
  $('status').textContent = kind === 'state' ? state : now[kind];
  $('status').scrollTop = kind === 'live' ? $('status').scrollHeight : 0;
  // A screen reader hears the big changes and not every click.
  const phase = now.error || state;
  if ($('phase').textContent !== phase) $('phase').textContent = phase;
}

// The website behind the answer, for the button that opens it in the browser of the user.
let source = null;
function sourceOf(name, args, text) {
  // The first line of these is the address on GitHub.
  if (name.endsWith('_github_issue') || name.endsWith('_github_issues')) return { url: text, label: 'Open on GitHub' };
  if (name === 'read_website') return { url: /^https?:/i.test(args.url) ? args.url : `https://${args.url}`, label: `Open ${siteOf(args.url)}` };
  // A website that Dost read says more than the search that found it.
  return name === 'look_up' && !source ? { url: `https://duckduckgo.com/?${new URLSearchParams({ q: args.query })}`, label: 'Open the search' } : source;
}
function showSource(on) {
  $('source').hidden = !(on && source);
  if (source) $('source').textContent = source.label;
}

// The user hears the answer, so its words stay out of sight. They come when there is no voice: it is off, the language
// has none, or it failed. A screen reader always has them.
let silent = false;
function reply(text) {
  $('reply').hidden = !text;
  answer.write(text);
  $('reply').classList.add('heard');
  silent = Boolean(text);
}

function read() {
  silent = false;
  $('reply').classList.remove('heard');
  answer.begin();
}

function level(value) {
  mascot.level(Math.min(1, value * 8));
  light.level(value);
}

async function hear(on) {
  if (!on) {
    mic?.close();
    mic = null;
    return level(0);
  }
  try {
    const opened = await openMic((pcm, loud) => { send('audio', new Uint8Array(pcm)); level(loud); }, await find('audioinput', chosen().mic), chosen().ignoreSound);
    if (listening && !mic) mic = opened;
    else opened.close();
  } catch (error) {
    send('mic-failed', micProblem(error));
  }
}

// The recorder of a meeting. It has its own microphone, and Dost can listen and talk at the same time.
let recording = null; // The recorder, or the promise of one.
let clock;
/** `id` is the meeting that begins. Without one, the recorder stops. */
async function recorder(id) {
  if (!id) {
    const old = recording;
    recording = null;
    clearInterval(clock);
    $('recording').hidden = true;
    return (await old?.catch(() => null))?.stop();
  }
  if (recording) return;
  // The end of an old meeting can come when a new one is on already. It must not get into the new one.
  const old = () => recording && recording !== mine;
  const sound = async (number, bytes) => {
    if (old()) return;
    const piece = new Uint8Array(bytes.length + 4);
    new DataView(piece.buffer).setUint32(0, number, true);
    piece.set(bytes, 4);
    return upload('meeting_sound', piece);
  };
  const mine = recording = find('audioinput', chosen().mic).then((device) => record(device, sound, (pieces, why) => {
    if (recording === mine) recorder(''); // It ended by itself.
    if (!old()) send('meeting', { do: 'ended', id, pieces, why });
  }, heard));
  const words = $('recording').querySelector('p');
  let quiet = 0;
  /** Ten seconds without any sound: the microphone is off or muted, and the user should know it now and not after the meeting. */
  function heard(loud) {
    quiet = isQuiet(loud) ? quiet + 1 : 0;
    const says = quiet >= 100 ? 'The microphone hears nothing' : 'Recording the meeting';
    if (words.textContent !== says) words.textContent = says;
  }
  words.textContent = 'Recording the meeting';
  $('recording').querySelector('time').textContent = '';
  $('recording').hidden = false;
  try {
    await mine;
    if (recording !== mine) return; // Stopped while the microphone opened.
    const from = performance.now();
    clearInterval(clock);
    clock = setInterval(() => { $('recording').querySelector('time').textContent = time((performance.now() - from) / 1000); }, 500);
    send('meeting', { do: 'began', id });
  } catch (error) {
    if (recording !== mine) return;
    recording = null;
    $('recording').hidden = true;
    send('meeting', { do: 'failed', id, why: micProblem(error) });
  }
}

let folding;
const show = {
  recorder,
  mascot(choice) {
    const look = mascot.wear(choice);
    tint(document.documentElement, look);
    localStorage.setItem('plumage', document.documentElement.style.getPropertyValue('--accent')); // For plumage.js.
    localStorage.setItem('mascot', JSON.stringify(choice)); // For cursor.js.
    light.colors(look.colors);
    $('made').hidden = !choice.family;
    $('talk').setAttribute('aria-label', `Talk to ${look.name}`);
    $('pat').setAttribute('aria-label', `Pat ${look.name}`);
  },
  state(name) {
    document.body.dataset.state = now.state = name;
    answer.finish();
    mascot.state(look(name));
    light.state(look(name));
    if (name === 'thinking' || name === 'guiding') now.error = '';
    else now.step = '';
    if (name === 'idle' && silent) read(); // Dost finished without a voice.
    $('paused').hidden = name !== 'paused';
    draw();
  },
  listening(on) {
    if (on === listening) return;
    listening = on;
    if (on) now.error = '';
    if (on) answer.finish();
    $('talk').setAttribute('aria-pressed', String(on));
    mascot.open(on);
    light.open(on);
    draw();
    hear(on);
  },
  live(text) {
    now.live = text;
    draw();
  },
  user() {
    $('dictated').hidden = true;
    if (!$('ask').hidden) return; // A spoken yes or no is not a new request.
    now.error = '';
    reply('');
    source = null;
    showSource(false);
    draw();
  },
  dost(text) {
    reply(text);
    showSource(Boolean(text));
  },
  error(message) {
    now.error = message;
    draw();
  },
  step({ name, args, state, text }) {
    if (state === 'done') source = sourceOf(name, args, text);
    const words = STEP[name]?.(args) || name;
    now.step = { refused: `Not done: ${words}`, failed: `Did not work: ${words}`, done: name === 'click' ? text : words }[state] || words;
    draw();
  },
  /** A field for a private value. The value goes to the app and never comes back here. */
  secret(place) {
    $('secret').reset();
    $('secret').hidden = !place;
    if (place) $('secret').querySelector('p').textContent = `Type the value for ${place}`;
    else send('typing', false);
  },
  paused(why) { now.paused = why; },
  /** The user chose to type and has no mouse. */
  type() { input.focus(); },
  timing([name, ms]) {
    console.info(`Dost timing: ${name} ${ms} ms`);
  },
  buttons([yes, no]) {
    $('yes').textContent = yes;
    $('no').textContent = no;
  },
  ask(sentence) {
    $('ask').hidden = !sentence;
    if (sentence) answer.finish();
    if (!sentence) return;
    // Under the question stand the exact words that go out, or the exact command.
    const [question, ...exact] = sentence.split('\n');
    const [first, second] = $('ask').querySelectorAll('p');
    first.textContent = question;
    second.textContent = exact.join('\n');
    second.hidden = !exact.length;
  },
  /** The present step of a lesson. */
  guide(card) {
    $('guide').hidden = !card;
    if (!card) return;
    $('guide').querySelector('h2').textContent = `Step ${card.step} of ${card.steps}`;
    $('guide').querySelector('p').textContent = card.say;
  },
  /** A job in the background ended. It stays until the user closes it, also behind a question. */
  job(news) {
    $('job').hidden = !news;
    if (!news) return;
    ended = news;
    $('job').querySelector('h2').textContent = news.good ? 'Your PDF is ready' : 'This job did not work';
    $('job').querySelector('p').textContent = [news.title, news.text].filter(Boolean).join(news.good ? '. ' : ': ');
    $('job-open').textContent = news.good ? 'Open the PDF' : 'Look at it';
  },
  /** Dictated words that Dost did not type. */
  dictated(card) {
    $('dictated').hidden = !card;
    if (!card) return;
    $('dictated').querySelector('p').textContent = card.why;
    words.value = card.text;
    $('copy').textContent = 'Copy';
  },
  /** The tasks that wait for their turn. After a stop they wait for the user. */
  list(tasks) {
    $('next').hidden = !tasks.length;
    const held = tasks.length > 0 && tasks.every((t) => t.held);
    $('next').querySelector('h2').textContent = held ? 'Waiting for you' : tasks.length > 1 ? `${tasks.length} after this` : 'After this';
    $('next-start').hidden = !held;
    // The user sees what changed. After that one line is enough, until the mouse is here.
    clearTimeout(folding);
    $('next').classList.remove('brief');
    if (!held) folding = setTimeout(() => $('next').classList.add('brief'), 8000);
    $('next').querySelector('ul').replaceChildren(...tasks.map((task, i) => waiting(task, i, (change) => send('change-list', change))));
  },
  later(tasks) {
    $('later').hidden = !tasks.length;
    $('later').querySelector('ul').replaceChildren(...tasks.map((t) => {
      const li = document.createElement('li');
      const text = document.createElement('span');
      const when = new Date(t.at).toLocaleString('en-IN', { weekday: 'short', day: 'numeric', month: 'short', hour: 'numeric', minute: '2-digit' });
      text.textContent = `${when}${t.repeat === 'none' ? '' : ` (${t.repeat})`}: ${t.task}`;
      const remove = document.createElement('button');
      remove.type = 'button';
      remove.textContent = 'Remove';
      remove.onclick = () => send('remove-later', t.id);
      li.append(text, remove);
      return li;
    }));
  },
  voice(part) {
    // Only sound that plays stands for the words. After a dropped block, or an error here, they still come.
    if (!speaker.play(part)) return;
    silent = false;
    $('reply').classList.add('heard');
  },
};
connect((type, payload) => show[type]?.(payload));

$('talk').onclick = () => send('talk');
// During a lesson Dost is at work, so "talk" stops everything.
$('guide-end').onclick = () => send('talk');
$('yes').onclick = () => send('press', 'yes');
$('no').onclick = () => send('press', 'no');
const secret = $('secret').elements.value;
secret.onpointerdown = () => send('typing', true);
$('secret').onsubmit = (event) => {
  event.preventDefault();
  const { value } = secret;
  if (value) send('secret', value);
};
$('secret-no').onclick = () => send('secret', null);
$('recording-stop').onclick = () => send('meeting', { do: 'stop' });
$('next-start').onclick = () => send('change-list', { start: true });
$('job-open').onclick = () => {
  show.job(null);
  send('job', ended.good ? { do: 'open', id: ended.id } : { do: 'show' });
};
$('job-close').onclick = () => {
  show.job(null);
  send('job', { do: 'seen' });
};
$('continue').onclick = () => send('press', 'yes');
$('end').onclick = () => send('press', 'no');
$('source').onclick = () => send('open-source', source.url);
$('settings').onclick = () => send('open-settings');
// The app stops all work. The voice stops here already, and the next time starts with a clean branch.
$('hide').onclick = () => {
  speaker.stop();
  now.error = now.live = '';
  reply('');
  showSource(false);
  draw();
  leave();
  send('hide');
};

// To copy, the window has to take the cursor for a moment.
const words = $('dictated').querySelector('textarea');
words.onpointerdown = $('copy').onpointerdown = () => send('typing', true);
$('copy').onclick = () => {
  words.select();
  // The new way to copy asks for a permission, and Dost gives its pages only the microphone.
  const copied = document.execCommand('copy');
  $('copy').textContent = copied ? 'Copied' : 'Press Ctrl+C';
  if (copied) send('typing', false);
};
$('dictated-done').onclick = () => {
  $('dictated').hidden = true;
  send('dictation-done');
};

// The window normally cannot take the cursor. It may do so only while the user types a request here.
const input = $('typed').elements.text;
input.onpointerdown = () => send('typing', true);
input.onblur = () => send('typing', false);
$('typed').onsubmit = (event) => {
  event.preventDefault();
  const text = input.value.trim();
  event.target.reset();
  input.blur();
  if (text) send('submit', text);
};

input.onkeydown = ({ key }) => { if (key === 'Escape') input.blur(); };

// The line for typing shows while the mouse is on Dost. The saved tasks show when it rests there, not when it only passes.
let near;
$('card').onmouseenter = () => {
  document.body.classList.add('over');
  near = setTimeout(() => document.body.classList.add('near'), 350);
};
function leave() {
  clearTimeout(near);
  document.body.classList.remove('over', 'near');
}
$('card').onmouseleave = leave;

// The window is only as big as what it shows, so it does not cover the programs behind it.
new ResizeObserver(() => send('size', [$('card').offsetWidth + 16, $('card').offsetHeight + 6])).observe($('card'));
