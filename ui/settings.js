// The settings page of the app window.
import { choose, chosen, find, list, onChange } from './audio/devices.js';
import { openMic, micProblem } from './audio/mic.js';
import { Speaker } from './audio/speaker.js';
import { ask, place, plain } from './bridge.js';
import { connections } from './connections.js';
import { guards, isGuard } from './guards.js';
import { mascots } from './mascots.js';
import { memory } from './memory.js';
import { relative } from './relative.js';
import { cookie } from './shape.js';

const $ = (id) => document.getElementById(id);
const form = $('form');
const fields = form.elements;
const say = (text) => { document.getElementById('saved').textContent = text; };

export const settings = await ask('settings');
let saved = () => {};
/** Calls back after each save, when `settings` has the new choices. */
export const onSaved = (callback) => { saved = callback; };
document.body.classList.toggle('new', !settings.hasKey);

fields.language.replaceChildren(...settings.languages.map(([code, name]) => new Option(name, code)));
guards(settings, (change) => ask('save_settings', change));
memory(settings, (change) => ask('save_settings', change), (change) => ask('memory', change));
connections((change) => ask('connections', change));
for (const id of ['terminals', 'commands', 'screens']) document.getElementById(id).hidden = !['windows', 'linux'].includes(settings.system);
// Windows and Android lock the key for this user. The other systems do not.
for (const words of document.querySelectorAll('[data-windows]')) words.hidden = !['windows', 'android'].includes(settings.system);

// The switches with a warning save themselves.
const switches = [...form.querySelectorAll('input[type=checkbox][name]')].filter((box) => !isGuard(box.name));
const showKey = (saved) => {
  fields.apiKey.required = !saved;
  fields.apiKey.placeholder = saved ? 'Paste a new key to change it' : 'Paste your key';
  document.getElementById('key-state').textContent = saved ? `Saved on this ${place.device}` : 'Dost needs it to work';
};
showKey(settings.hasKey);
const hotkey = settings.hotkey.replace('Control', 'Ctrl');
for (const key of document.querySelectorAll('.hotkey')) key.textContent = hotkey;
/** Each list, and the choice that a value from another version counts as. */
const LISTS = { size: 'medium', chatModel: 'sarvam-105b', reasoning: 'low', replyReader: 'prism', mcpGate: 'ask', jobWorker: 'dost', jobLimit: '10' };
function fill() {
  fields.language.value = settings.language;
  fields.userName.value = settings.userName ?? '';
  fields.holdToTalk.value = settings.holdToTalk ? 'yes' : '';
  for (const box of switches) box.checked = settings[box.name];
  for (const [name, normal] of Object.entries(LISTS)) {
    fields[name].value = String(settings[name]);
    if (!fields[name].value) fields[name].value = normal;
  }
}
fill();
let again = 0;
const tryReader = async (first = true) => {
  clearTimeout(again);
  const note = document.getElementById('reader-note');
  const model = fields.replyReader.value;
  if (first) note.textContent = model === 'prism' ? '' : 'Trying this model…';
  if (model === 'prism') return;
  const { runs, riskCheck, file, problem, comes } = await ask('reply_reader', model);
  if (model !== fields.replyReader.value) return; // The user chose another one in the meantime.
  if (runs) note.textContent = 'This model runs. A yes needs Prism and this model.';
  else if (!riskCheck) note.textContent = 'This model does not run, because the risk check is off.';
  else if (Number.isFinite(comes)) {
    note.textContent = `Dost gets this model now: ${comes}%. Until it is there, Prism reads your answer alone.`;
    clearTimeout(again);
    again = setTimeout(() => tryReader(false), 2000);
  } else if (problem) note.textContent = `This model does not run, so Prism reads your answer alone. ${problem}`;
  else note.textContent = `This model does not run, so Prism reads your answer alone.${model === 'muril-v2' ? ` Dost gets its file (250 MB) by itself, but not when you pay for each MB. You can also put the file here: ${file}` : ''}`;
};
fields.replyReader.onchange = () => tryReader();
tryReader();
const showHow = () => {
  document.getElementById('how-toggle').hidden = Boolean(fields.holdToTalk.value);
  document.getElementById('how-hold').hidden = !fields.holdToTalk.value;
};
fields.holdToTalk.onchange = showHow;
showHow();

const speaker = new Speaker();
let sample = 0;

const picker = mascots(settings, { language: () => fields.language.value, resolve: (choice) => ask('voice', choice), hear, voice: () => speaker.level });
// More waves for each next bird.
document.querySelectorAll('#mascots .pick').forEach((pick, i) => pick.prepend(cookie(6 + i, 0.09 - i * 0.007)));
// A sample of the voice is a request to Bulbul too.
const showHear = () => picker.update(fields.spokenReplies.checked);
fields.spokenReplies.addEventListener('change', showHear);
fields.language.addEventListener('change', showHear);
showHear();

// ---------------------------------------------------------------- microphone and speaker

const note = (text) => { document.getElementById('audio-note').textContent = text; };

/** Fills a list and keeps the choice, also when the device is away now. */
async function offer(select, kind, device) {
  const all = await list(kind);
  const id = await find(kind, device);
  const away = device && !id ? [new Option(`${device.label} (not connected, using the default)`, device.id)] : [];
  select.replaceChildren(new Option('System default', ''), ...all.map((d) => new Option(d.label, d.id)), ...away);
  select.value = id || device?.id || '';
}

const picked = (select) => (select.value ? { id: select.value, label: select.selectedOptions[0].text.replace(/ \(not connected.*\)$/, '') } : null);

async function offerAll(devices) {
  await Promise.all([offer(fields.mic, 'audioinput', devices.mic), offer(fields.speaker, 'audiooutput', devices.speaker)]);
}
// The list can take a moment. The page does not wait for it, and Save before that keeps the old choice.
let offered = false;
offerAll(chosen()).then(() => {
  offered = true;
  onChange(() => offerAll({ mic: picked(fields.mic), speaker: picked(fields.speaker) }));
  if (place.touch) return; // The phone chooses its microphone and speaker.
  if (!Speaker.canRoute) {
    fields.speaker.disabled = true;
    note('This system plays Dost only on its default speaker.');
  } else if (fields.mic.options.length === 1) {
    note('Test the microphone one time to see the names of your devices.');
  }
});

// The test stays on this computer: it only moves the bar.
const test = document.getElementById('mic-test');
const meter = document.getElementById('mic-level');
const ignoreSound = document.getElementById('ignore-sound');
ignoreSound.checked = chosen().ignoreSound;
let testing = 0; // The number of the test that runs, or 0.
let tests = 0;
let closeTest = null;

function endTest() {
  testing = 0;
  closeTest?.();
  closeTest = null;
  meter.hidden = true;
  test.textContent = 'Test the microphone';
  test.setAttribute('aria-pressed', 'false');
}

async function startTest() {
  const mine = (testing = ++tests);
  test.textContent = 'End the test';
  test.setAttribute('aria-pressed', 'true');
  meter.value = 0;
  meter.hidden = false;
  note('');
  try {
    const mic = await openMic((_, loud) => { meter.value = Math.min(1, loud * 8); }, await find('audioinput', picked(fields.mic)), ignoreSound.checked);
    if (testing !== mine) return mic.close();
    closeTest = mic.close;
    if (ignoreSound.checked && !mic.ignoresSound && !place.touch) note('This computer cannot ignore the sound of other programs yet. Update Microsoft Edge WebView2, or use headphones.');
    await offerAll({ mic: picked(fields.mic), speaker: picked(fields.speaker) }); // Now the devices have names.
  } catch (error) {
    if (testing !== mine) return;
    endTest();
    note(micProblem(error, place.microphone));
  }
}

test.onclick = () => (testing ? endTest() : startTest());
// A change during the test shows its effect at once.
fields.mic.onchange = ignoreSound.onchange = () => { if (testing) { endTest(); startTest(); } };
addEventListener('pagehide', endTest);

const route = async () => speaker.route(await find('audiooutput', picked(fields.speaker)));

// Two soft notes, made here. No request to Sarvam.
document.getElementById('test-sound').onclick = async () => {
  await route();
  const block = Int16Array.from({ length: 16800 }, (_, i) => {
    const at = (i % 8400) / 8400;
    return Math.sin((2 * Math.PI * (i < 8400 ? 440 : 660) * i) / 24000) * Math.sin(Math.PI * at) * 9000;
  });
  speaker.stop();
  speaker.play({ id: ++sample, block });
};

/** Ends when the voice does. */
async function hear(choice) {
  say('');
  try {
    const pcm = await ask('sample', { ...choice, language: fields.language.value, apiKey: fields.apiKey.value.trim(), spokenReplies: fields.spokenReplies.checked });
    await route();
    speaker.stop();
    speaker.play({ id: ++sample, block: new Int16Array(pcm) });
    await new Promise((done) => { setTimeout(done, pcm.byteLength / 48); });
  } catch (error) {
    say(plain(error));
  }
}

if (settings.system !== 'android') relative(settings.language, { hear, hush: () => speaker.stop() });

const values = () => ({
  userName: fields.userName.value.trim(), language: fields.language.value, ...picker.choice(), holdToTalk: Boolean(fields.holdToTalk.value),
  ...Object.fromEntries(Object.keys(LISTS).map((name) => [name, fields[name].value])), jobLimit: Number(fields.jobLimit.value),
  ...Object.fromEntries(switches.map((box) => [box.name, box.checked])),
});
const copy = () => structuredClone(values());
/** What the page showed after the last look or save. Only what differs from it is a change of the user here. */
let known = copy();
const changes = () => Object.entries(values()).filter(([key, value]) => JSON.stringify(value) !== JSON.stringify(known[key]));

/** After the first key, each change is saved at once. */
let soon = 0;
function saveSoon() {
  if (!settings.hasKey) return;
  clearTimeout(soon);
  soon = setTimeout(() => form.requestSubmit(), 300);
}

/** "Dost, memory band karo": the user changed a setting with words, and the page shows it at once. A change on this page that is not saved yet stays. */
let seen = JSON.stringify(settings);
async function look() {
  if (!settings.hasKey) return;
  const now = await ask('settings');
  if (changes().length || JSON.stringify(now) === seen) return;
  seen = JSON.stringify(now);
  Object.assign(settings, now);
  const reader = fields.replyReader.value;
  fill();
  if (fields.replyReader.value !== reader) tryReader();
  showHow();
  picker.wear(settings.mascot);
  showHear();
  for (const box of document.querySelectorAll('input[type=checkbox]')) if (isGuard(box.name)) box.checked = settings[box.name] === true;
  $('memory-on').checked = settings.memory !== false;
  known = copy();
  saved();
}
for (const name of ['settings', 'focus']) addEventListener(name, () => look().catch(() => {}));
form.addEventListener('change', ({ target }) => { if (!isGuard(target.name)) saveSoon(); });
form.addEventListener('click', ({ target }) => { if (target.closest('.chips button, #voice-reset, #manner-clear')) saveSoon(); });

form.onsubmit = async (event) => {
  event.preventDefault();
  clearTimeout(soon);
  const first = !settings.hasKey;
  document.getElementById('save').classList.remove('done');
  const now = copy();
  try {
    // Only the changes go. The page can be older than what the user said to Dost in the meantime.
    await ask('save_settings', { apiKey: fields.apiKey.value.trim(), ...(first ? now : Object.fromEntries(changes())) });
    known = now;
    if (first || now.replyReader !== settings.replyReader) tryReader();
    choose({ ...chosen(), ...(offered && { mic: picked(fields.mic), speaker: picked(fields.speaker) }), ignoreSound: ignoreSound.checked });
    fields.apiKey.value = '';
    showKey(true); // The page can save again without the key.
    Object.assign(settings, now, { hasKey: true });
    document.body.classList.remove('new');
    saved();
    say(first ? `Saved. ${hotkey ? `${fields.holdToTalk.value ? 'Hold' : 'Press'} ${hotkey}` : 'Tap the microphone'} and talk.` : 'Saved');
    const box = document.getElementById('save');
    box.classList.remove('done');
    void box.offsetWidth; // Starts the animation again.
    box.classList.add('done');
  } catch (error) {
    say(plain(error));
  }
};

$('report-show').onclick = async () => {
  const box = $('report');
  box.value = await ask('report');
  box.hidden = false;
  box.select();
  // The new way to copy asks for a permission, and Dost gives its pages only the microphone.
  $('report-note').textContent = document.execCommand('copy') ? 'Copied. Read it before you send it.' : 'Press Ctrl+C to copy it.';
};
