import { micState, micProblem } from '../../ui/audio/mic.js';
import { Speaker } from '../../ui/audio/speaker.js';
import { devices } from '../../ui/devices.js';
import { guards } from '../../ui/guards.js';
import { mascots } from '../../ui/mascots.js';
import { memory } from '../../ui/memory.js';
import { follow, share } from '../share.js';
import init, { remembered, sample, tables, voice } from '../wasm/dost.js';

const form = document.getElementById('form');
const say = (id, text) => { document.getElementById(id).textContent = text; };
const switches = [...form.querySelectorAll('input[type=checkbox]')];
const values = () => ({
  ...Object.fromEntries([...new FormData(form)].map(([k, v]) => [k, v.trim()])),
  ...Object.fromEntries(switches.map((box) => [box.name, box.checked])),
});

await init();
const { defaults, earlier, languages, voices } = tables();
form.elements.language.replaceChildren(...languages.map(([code, name]) => new Option(name, code)));

// Settings live in chrome.storage.local on this computer. They are never synced or sent anywhere
// except the API key, which goes only to Sarvam.
const stored = await chrome.storage.local.get(['apiKey', ...Object.keys(defaults)]);
// Who has a key used Dost before. A switch that is new for them stays off.
const settings = { ...defaults, ...(stored.apiKey ? earlier : {}), ...stored };
for (const [key, value] of Object.entries(settings)) {
  const field = form.elements[key];
  if (field?.type === 'checkbox') field.checked = value;
  else if (field) field.value = value;
}

guards(settings, (change) => chrome.storage.local.set(change));
memory(settings, (change) => chrome.storage.local.set(change), remembered);
// The user can also change one with words, in the panel. This page then shows the new value, so that Save does not bring the old one back.
chrome.storage.onChanged.addListener((changes) => {
  for (const [key, { newValue }] of Object.entries(changes)) {
    if (!(key in defaults) || newValue === undefined) continue;
    settings[key] = newValue;
    const field = key === 'memory' ? document.getElementById('memory-on') : form.elements[key];
    if (key === 'mascot') picker.wear(newValue);
    else if (field?.type === 'checkbox') field.checked = newValue;
    else if (field) field.value = newValue;
  }
  showHear();
});
let shown;
devices({
  ask: async (what) => {
    const news = await share(what);
    shown(news); // At once, and not with the next look.
    return news.code;
  },
  follow: (handler) => { shown = handler; follow(handler); },
  heard() {},
  things: 'reminders',
});

const showMic = async () => say('mic-state', { granted: 'Allowed.', denied: 'Blocked. Allow it in the site settings of this page.' }[await micState()] || '');
await showMic();

document.getElementById('mic').onclick = async () => {
  try {
    const stream = await navigator.mediaDevices.getUserMedia({ audio: true });
    stream.getTracks().forEach((track) => track.stop());
  } catch (error) {
    if (error.name !== 'NotAllowedError') return say('mic-state', micProblem(error));
  }
  await showMic();
};

const speaker = new Speaker();
let count = 0;
/** Ends when the voice does. */
async function hear(choice) {
  say('saved', '');
  try {
    speaker.stop();
    const id = ++count;
    const start = Date.now();
    let length = 0;
    await sample({ ...settings, ...values(), ...choice }, (block) => {
      length += block.length / 24;
      speaker.play({ id, block });
    });
    await new Promise((done) => { setTimeout(done, start + length - Date.now()); });
  } catch (error) {
    say('saved', error.message);
  }
}
const picker = mascots({ ...settings, voices }, { language: () => form.elements.language.value, resolve: async (choice) => voice({ ...settings, ...choice }), hear, voice: () => speaker.level });
// A sample of the voice is a request to Bulbul too.
const showHear = () => picker.update(form.elements.spokenReplies.checked);
form.elements.spokenReplies.addEventListener('change', showHear);
form.elements.language.addEventListener('change', showHear);
showHear();

form.onsubmit = async (event) => {
  event.preventDefault();
  await chrome.storage.local.set({ ...Object.fromEntries(Object.keys(defaults).map((key) => [key, settings[key]])), ...values(), ...picker.choice() });
  say('saved', 'Saved. Click the Dost icon in the toolbar, or press Ctrl+Shift+9.');
};
