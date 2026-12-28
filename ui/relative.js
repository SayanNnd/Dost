// The voice of a family member in the settings. It comes only from the microphone here: there is no way to give a file.
import { chosen, find } from './audio/devices.js';
import { micProblem, openMic } from './audio/mic.js';
import { ask, place, plain, upload } from './bridge.js';

/** Sarvam checks at most half a minute. 16,000 samples each second, with two bytes for each. */
const MOST = 28 * 32_000;

/** `hear` plays a sample and ends with it. `hush` stops that. */
export async function relative(language, { hear, hush }) {
  const $ = (id) => document.getElementById(id);
  const section = $('relative');
  const [tongue, meter, tag] = ['select', 'meter', 'mark'].map((name) => section.querySelector(name));
  const say = (text) => { $('relative-note').textContent = text; };
  section.addEventListener('change', (event) => event.stopPropagation()); // Nothing here is a setting that the page saves.
  tongue.value = language.startsWith('hi') || language === 'auto' ? 'hi-IN' : 'en-IN';

  let mic = null;
  let pieces = [];

  function show({ there, on, otherKey, leaving }) {
    $('relative-make').hidden = there;
    $('relative-have').hidden = !there;
    $('relative-on').checked = on;
    $('relative-on').disabled = $('relative-hear').disabled = otherKey;
    tag.hidden = !on;
    if (otherKey) say('This voice belongs to another Sarvam key. Dost can use it or delete it only with that key.');
    $('relative-left').hidden = !leaving;
    $('relative-left').textContent = `Sarvam has not deleted ${leaving === 1 ? 'one voice' : `${leaving} voices`} yet. Dost does not use it any more and tries again at each start, with the key that made it.`;
    return leaving;
  }

  function close() {
    mic?.close();
    mic = null;
    meter.hidden = true;
    $('relative-record').textContent = 'Record';
    $('relative-read').hidden = true;
    $('relative-ask').hidden = false;
  }

  /** One request at a time. */
  async function work(wait, job) {
    const buttons = [...section.querySelectorAll('button, input')].filter((one) => !one.disabled);
    for (const one of buttons) one.disabled = true;
    say(wait);
    try {
      await job();
    } catch (error) {
      say(plain(error));
    }
    for (const one of buttons) one.disabled = false;
  }

  $('relative-ask').onclick = () => work('', async () => {
    const { sentence } = await ask('family', { do: 'ask', language: tongue.value });
    section.querySelector('blockquote').textContent = sentence;
    section.querySelector('blockquote').lang = tongue.value;
    $('relative-read').hidden = false;
    $('relative-ask').hidden = true;
  });
  tongue.onchange = $('relative-cancel').onclick = () => { close(); say(''); };

  async function finish() {
    const read = pieces;
    close(); // First the microphone: the next piece of sound must not end it a second time.
    pieces = [];
    const sound = new Uint8Array(await new Blob(read).arrayBuffer());
    await work('Sarvam checks the sentence and makes the voice…', async () => {
      show(await upload('family_sound', sound));
      say('The voice is ready, and it is off. Listen to it first, and then turn it on.');
    });
  }

  $('relative-record').onclick = async () => {
    if (mic) return finish();
    pieces = [];
    let size = 0;
    await work('', async () => {
      try {
        mic = await openMic((pcm, loud) => {
          pieces.push(pcm);
          size += pcm.byteLength;
          meter.value = Math.min(1, loud * 8);
          if (size >= MOST && mic) finish();
        }, await find('audioinput', chosen().mic), chosen().ignoreSound);
      } catch (error) {
        throw new Error(micProblem(error, place.microphone));
      }
      meter.hidden = false;
      $('relative-record').textContent = 'I have read it';
      say('Dost listens. Read the whole sentence.');
    });
  };
  addEventListener('pagehide', close);

  $('relative-on').onchange = ({ target }) => {
    const on = target.checked;
    work('', async () => {
      hush();
      show(await ask('family', { do: on ? 'on' : 'off' }));
      say(on ? 'On. From now on, Dost says its answers in this AI voice.' : 'Off. Dost talks in its own voice again.');
    });
  };
  $('relative-hear').onclick = () => work('This voice is made by AI.', () => hear({ family: true }));
  $('relative-away').onclick = () => work('The voice is off. Asking Sarvam to delete it…', async () => {
    hush();
    const left = show(await ask('family', { do: 'away' }));
    say(left ? '' : 'Sarvam confirmed that this voice is deleted. It can take a minute until it is gone everywhere there.');
  });

  show(await ask('family', {}));
  section.hidden = false;
}
