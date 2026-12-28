// The choice of a bird, the bird that the user makes, and how it sounds. The settings pages of the app and of the extension use it.
import { bird, looks, tint } from './bird.js';
import { BIRDS } from './birds.js';

// The voice of every version before the birds. See Settings::sound.
const OLD_DEFAULT = 'simran_enhi_customer';
const WORDS = ['Calm', 'Warm', 'Cheerful', 'Deep', 'Fast'];
const COLORS = { head: 'Head', wing: 'Wing', chest: 'Chest', beak: 'Beak' };

const make = (tag, props = {}, ...inside) => {
  const el = Object.assign(document.createElement(tag), props);
  el.append(...inside);
  return el;
};

/**
 * Fills #mascots and #voice.
 * `resolve(choice)` gives the voice for a choice, `hear(choice)` plays it, `voice()` is its loudness, and `language()` is the language of the user.
 */
export function mascots(settings, { resolve, hear, language, voice }) {
  const sounds = structuredClone(settings.sounds);
  if (!sounds.bulbul && settings.voice !== OLD_DEFAULT) sounds.bulbul = { wish: '', speaker: settings.voice };
  const custom = { ...settings.custom };
  let id = [...Object.keys(BIRDS), 'custom'].includes(settings.mascot) ? settings.mascot : 'bulbul';
  const choice = () => ({ mascot: id, sounds, custom });
  const birds = {};

  // ---------------------------------------------------------------- the birds

  const cards = make('div', { className: 'birds' });
  for (const key of [...Object.keys(BIRDS), 'custom']) {
    const canvas = make('canvas', { className: 'bird' });
    canvas.setAttribute('aria-hidden', 'true');
    const pick = make('input', { type: 'radio', name: 'mascot', value: key, checked: key === id });
    pick.onchange = () => { id = key; show(); };
    birds[key] = { live: bird(canvas, { id: key, custom, voice }), name: make('b'), about: make('small') };
    cards.append(make('label', { className: 'pick' }, pick, canvas, birds[key].name, birds[key].about));
  }

  const name = make('input', { className: 'field', maxLength: 16, value: custom.name });
  name.oninput = () => { custom.name = name.value; show(); };
  const base = make('select', { className: 'field' }, ...Object.entries(BIRDS).map(([key, b]) => new Option(b.name, key)));
  base.value = custom.bird;
  base.onchange = () => { custom.bird = base.value; show(); };
  const colors = Object.entries(COLORS).map(([key, title]) => {
    const input = make('input', { type: 'color', value: custom[key] });
    input.oninput = () => { custom[key] = input.value; show(); };
    return make('label', { className: 'color' }, input, title);
  });
  const manner = make('textarea', { id: 'manner', className: 'field', rows: 3, maxLength: 400, value: custom.manner ?? '', placeholder: 'For example: talks like a cricket commentator, cheers me on, never sounds bored' });
  const clear = make('button', { id: 'manner-clear', type: 'button', className: 'key', textContent: 'Use the normal one' });
  manner.oninput = () => { custom.manner = manner.value; clear.disabled = !manner.value; };
  clear.onclick = () => { manner.value = ''; manner.oninput(); };
  clear.disabled = !manner.value;
  const own = make('div', { id: 'own' }, make('label', {}, 'Name', name), make('label', {}, 'Shape and voice of', base), make('div', { className: 'colors' }, ...colors),
    make('label', { className: 'wide' }, 'How should it talk and behave?', manner, make('small', { textContent: 'This changes only its words. Dost still asks before it sends, buys or deletes.' })), clear);
  (document.querySelector('#mascots .rows') ?? document.getElementById('mascots')).append(cards, own);

  // ---------------------------------------------------------------- the voice

  const asks = make('span');
  const wish = make('input', { id: 'wish', className: 'field', maxLength: 120, placeholder: 'calm, warm, and clear' });
  const change = (part) => { sounds[id] = { wish: '', speaker: '', ...sounds[id], ...part }; show(); };
  wish.oninput = () => change({ wish: wish.value });
  const chips = make('div', { className: 'chips' }, ...WORDS.map((word) => {
    const chip = make('button', { type: 'button', className: 'key', textContent: word });
    chip.onclick = () => {
      const words = wish.value.split(',').map((w) => w.trim()).filter(Boolean);
      const at = words.findIndex((w) => w.toLowerCase() === word.toLowerCase());
      if (at < 0) words.push(word.toLowerCase());
      else words.splice(at, 1);
      change({ wish: words.join(', ') });
    };
    return chip;
  }));
  const speaker = make('select', { id: 'fixed-voice', className: 'field' }, new Option('The right one for each language', ''), ...settings.voices.map(([key, title]) => new Option(title, key)));
  speaker.onchange = () => change({ speaker: speaker.value });
  const shown = make('p', { id: 'voice-shown' });
  shown.setAttribute('role', 'status');
  const play = make('button', { id: 'hear', type: 'button', className: 'key go', textContent: 'Hear it' });
  const reset = make('button', { id: 'voice-reset', type: 'button', className: 'key', textContent: 'Reset' });
  reset.onclick = () => change({ wish: '', speaker: '' });
  document.getElementById('voice').append(make('label', {}, asks, wish), chips, make('label', {}, 'Sarvam voice', speaker), shown, make('div', { className: 'row' }, play, reset));

  play.onclick = async () => {
    const { live } = birds[id];
    live.state('speaking');
    try {
      await hear(choice());
    } finally {
      live.state('idle');
    }
  };

  let speaks = true;
  let spoken = true;
  let turn = 0;
  const ready = () => { play.disabled = !speaks || !spoken; };

  async function showVoice() {
    const mine = ++turn;
    const voice = await resolve({ ...choice(), language: language() });
    if (mine !== turn) return; // The user typed more.
    speaks = voice.speaks;
    const { name: who } = looks({ id, custom });
    const where = language() === 'auto' ? ' in Hindi and English. Other languages get their own voice' : '';
    shown.textContent = [speaks && `${who} speaks with the voice of ${voice.name}${where}.`, spoken ? '' : 'Spoken replies are off, so you only read what Dost says.', voice.note].filter(Boolean).join(' ');
    ready();
  }

  function show() {
    for (const [key, card] of Object.entries(birds)) {
      const look = card.live.wear({ id: key, custom });
      card.name.textContent = look.name;
      card.about.textContent = look.about;
    }
    const look = looks({ id, custom });
    tint(document.documentElement, look);
    own.hidden = id !== 'custom';
    asks.textContent = `How should ${look.name} sound?`;
    const sound = sounds[id] ?? { wish: '', speaker: '' };
    if (wish.value !== sound.wish) wish.value = sound.wish;
    speaker.value = sound.speaker;
    const words = sound.wish.toLowerCase().split(/[\s,]+/);
    for (const chip of chips.children) chip.setAttribute('aria-pressed', String(words.includes(chip.textContent.toLowerCase())));
    showVoice();
  }
  show();

  return {
    choice,
    /** The user asked Dost itself for another bird. */
    wear(key) {
      if (!birds[key] || key === id) return;
      id = key;
      cards.querySelector(`[value=${key}]`).checked = true;
      show();
    },
    /** After a change of the language, or of the switch for spoken replies. */
    update(on = spoken) { spoken = on; ready(); showVoice(); },
  };
}
