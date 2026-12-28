// The pages of ui/ on a phone. This runs before their scripts: it is the door to the Kotlin app in place of Tauri, and it
// changes the few parts of ui/app.html that are only for a computer. Pages.kt adds this file and phone.css to the page.
(() => {
  const native = window.DostPhone; // Missing in the preview, which has its own imitation of the engine.
  window.DOST_PLACE = {
    device: 'phone', bird: 'at the bottom of the screen', example: 'WhatsApp par Asha ko likho ki main aa raha hoon', microphone: 'the settings of the phone, under Apps, Dost, Permissions', touch: true,
  };

  // ---------------------------------------------------------------- the door

  const waiting = new Map();
  let next = Date.now() * 1000; // The page can load again, and an old answer must not fit a new question.
  const toText = (bytes) => {
    let text = '';
    for (let i = 0; i < bytes.length; i += 32768) text += String.fromCharCode(...bytes.subarray(i, i + 32768));
    return btoa(text);
  };
  const toBytes = (text) => Uint8Array.from(atob(text), (letter) => letter.charCodeAt(0)).buffer;

  // Drafts for LinkedIn, research jobs and meetings run only on a computer, so there is nothing to follow.
  const ABSENT = ['post_watch', 'job_watch', 'meeting_watch'];

  function invoke(name, args) {
    if (ABSENT.includes(name)) return Promise.resolve(null);
    const id = ++next;
    const value = args instanceof Uint8Array ? toText(args) : args?.value ?? null;
    return new Promise((resolve, reject) => {
      waiting.set(id, { resolve: name === 'sample' ? (text) => resolve(toBytes(text)) : resolve, reject, channel: args?.channel });
      native.post(JSON.stringify({ id, name, value }));
    });
  }

  /** Kotlin calls this with each answer. */
  window.dostReply = ({ type, payload }) => {
    if (type === 'settings') return dispatchEvent(new Event('settings')); // The user changed one with words.
    const question = waiting.get(payload.id);
    if (type === 'words') return question?.channel?.onmessage(payload.text);
    waiting.delete(payload.id);
    if (payload.error === undefined) question?.resolve(payload.value ?? null);
    else question?.reject(payload.error);
  };

  if (native) {
    const nothing = () => {};
    window.__TAURI__ = { core: { Channel: class { onmessage = nothing; }, invoke }, window: { getCurrentWindow: () => ({ minimize: nothing, toggleMaximize: nothing, close: nothing }) } };
    // A web view does not let a page write to the clipboard.
    Object.defineProperty(navigator, 'clipboard', { value: { writeText: (text) => invoke('copy', { value: text }) } });
  }
  const call = (name) => () => window.__TAURI__.core.invoke(name, { value: null }).catch(nothing);
  function nothing() {}

  // ---------------------------------------------------------------- the parts that a phone does not have

  const $ = (id) => document.getElementById(id);
  const make = (html) => {
    const box = document.createElement('template');
    box.innerHTML = html;
    return box.content.firstElementChild;
  };
  document.documentElement.dataset.device = 'phone';
  // The viewport of a phone must not zoom when a field gets the cursor.
  document.querySelector('meta[name=viewport]').content = 'width=device-width, initial-scale=1, maximum-scale=1';

  // Research jobs, LinkedIn drafts and recordings of meetings need a computer.
  for (const id of ['private', 'open', 'commands', 'background', 'linkedin']) $(id).dataset.group = 'none';
  for (const part of [document.querySelector('#nav a[href="#work"]'), $('record'), $('size-row'), $('screens'), $('tour-start').closest('label'), $('ignore-sound').closest('label'), document.querySelector('#welcome .choices[aria-label="How the keys work"]'),
    ...['mic', 'speaker', 'holdToTalk', 'dictation'].map((name) => document.querySelector(`#form [name=${name}]`).closest('label'))]) part.hidden = true;

  // The same words for everything else, with "phone" for "computer".
  const words = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  while (words.nextNode()) {
    const { data } = words.currentNode;
    const said = data.replace(/\bcomputer\b/g, 'phone').replace(/\bclick\b/g, 'tap');
    if (said !== data) words.currentNode.data = said;
  }
  const pair = $('devices').querySelector('p').firstChild;
  pair.data = pair.data.replace('your phone or another phone', 'your computer or another phone');

  $('freefall').querySelector('small').textContent = 'Dost reads the app in front before its first request, and goes on as soon as the screen is still. The risk check, every question to you and the cross that stops Dost stay the same. With this on, the text of the app in front goes to Sarvam with every request, also when you only want to talk.';

  const brain = document.querySelector('#form [name=chatModel]');
  for (const choice of brain.options) choice.textContent = choice.value.startsWith('glm') ? 'GLM 5.3 Flash: sees your screen' : `${choice.textContent}: reads only text`;
  brain.closest('label').after(make('<p>With GLM, a picture of the screen goes to Sarvam with each step of a task, so Dost understands games, pictures and apps that give no text. It sends no picture while a password, OTP or card field is on the screen, or when "Seeing the screen" is off.</p>'));

  // The trained reader runs on the phone itself. The other ones need a server on a computer.
  const reader = document.querySelector('#form [name=replyReader]');
  for (const choice of [...reader.options]) if (!['prism', 'muril-v2'].includes(choice.value)) choice.remove();
  reader.options[0].textContent = 'Off: Sarvam Prism alone';
  reader.options[1].textContent = 'On: Prism and MuRIL, version 2';
  $('tuned').querySelector('p').textContent = 'When Dost asks "Should I go ahead?", Sarvam Prism reads your answer. The model that we trained for this can read it too. Then a yes counts only when both say yes.';
  $('reader-note').nextElementSibling.textContent = 'It runs on this phone and sends nothing. It needs its file, reply-reader.gguf (250 MB), the risk check, and about 400 MB of memory while it is on. When it cannot run, Prism goes on alone.';
  $('reader-note').after(make('<div class="chips"><button id="add-reader" class="key" type="button">Add the file</button><button id="remove-reader" class="key" type="button">Remove the file</button></div>'));
  const said = (words) => { $('reader-note').textContent = words; };
  $('add-reader').onclick = async () => {
    $('add-reader').disabled = true;
    try {
      await window.__TAURI__.core.invoke('add_reader', { value: null });
      reader.value = 'muril-v2';
      reader.dispatchEvent(new Event('change', { bubbles: true })); // Tries it and saves the choice.
    } catch (error) {
      said(error?.message ?? String(error));
    }
    $('add-reader').disabled = false;
  };
  $('remove-reader').onclick = async () => {
    await window.__TAURI__.core.invoke('remove_reader', { value: null });
    reader.value = 'prism';
    reader.dispatchEvent(new Event('change', { bubbles: true }));
    said('The file is gone. Prism reads your answer alone.');
  };
  /** Kotlin copies the file. */
  window.dostModel = (share) => said(`Copying the file: ${share}%`);

  $('start').querySelector('h2').textContent = 'How to talk';
  $('how-toggle').textContent = 'Tap the microphone below one time and talk. It stays open, also in your other apps, so you can talk back and forth, and talk into an answer. Tap it again to close it. While it is quiet, no sound leaves the phone. The cross next to the bird stops everything at once.';

  const HANDS = '<p>Dost reads the app in front, and taps and types in it, only while it does a task that you gave it. The text of that app goes to Sarvam. Android calls this an accessibility service, and you can turn it off there at any time.</p>';
  const RESTRICTED = '<details><summary>Android says "Restricted setting"?</summary><p>Open the settings of the phone, then Apps, Dost. Tap the three dots at the top, then "Allow restricted settings". Then come back here.</p></details>';
  $('sight').before(make(`<section id="apps" data-group="can"><h2>Your apps</h2><div class="rows">${HANDS}<p class="hands-state" role="status"></p><button class="key go open-hands" type="button">Open the accessibility settings</button>${RESTRICTED}</div></section>`));
  $('apps').before(make(`<section id="assistant" data-group="can"><h2>Assistant</h2><div class="rows">
    <p>Call Dost over any app, without opening it: hold the power button, or swipe up from a lower corner. Dost then takes the place of Google Assistant or Gemini, and you can change that back at any time.</p>
    <p id="assistant-state" role="status"></p><button id="open-assistant" class="key go" type="button">Set Dost as default assistant</button>
    <details><summary>How to do it</summary><ol><li>Tap the button. The settings of the phone open.</li><li>Tap "Default digital assistant app", then choose Dost. On some phones this is under "Assist and voice input".</li><li>If the power button still opens something else, look for "Press and hold power button" or "Gesture shortcuts" in the settings of the phone, and choose the digital assistant.</li></ol></details>
    <p>In a call, tap the microphone and say one sentence. If the call keeps the microphone, Dost shows a field, and you type. Hold the bird and pull it to put it somewhere else.</p>
    </div></section>`));
  $('assistant').after(make(`<section id="calls" data-group="can"><h2>Calls</h2><div class="rows">
    <label class="check"><input name="callGuard" type="checkbox"> <span>Check calls for fraud<small>When a call begins, Dost asks if it should listen. After your yes it listens until the call ends, and warns you on the screen when somebody asks for an OTP or money, or threatens you.</small></span></label>
    <p>Android gives no app the sound of a call. Dost hears it only through the microphone, so put the call on the loudspeaker. The voices of both sides go to Sarvam as sound. Dost saves nothing of the call. Tell the other person that an assistant listens: in many places you must.</p>
    <p>It can miss a fraud and it can be wrong. No warning does not mean that a call is safe.</p>
    </div></section>`));
  document.querySelector('#home .body').prepend(make('<section id="hands-off" hidden><h2>One more step</h2><p>Dost can talk to you, but it cannot use your apps yet.</p><button class="key go open-hands" type="button">Let Dost use my apps</button></section>'));

  // ---------------------------------------------------------------- elder mode: one switch, and a first page with large buttons

  $('speech').after(make(`<section id="elder" data-group="you"><h2>Elder mode</h2><div class="rows">
    <label class="check"><input name="elder" type="checkbox"> <span>A simple Dost with large buttons<small>For a parent or a grandparent. One large button to talk, large letters, labels in the language that you chose above, and more time to finish a sentence. "Phir se bolo" and "dheere bolo" repeat the last answer at once.</small></span></label>
    <label id="larger-row" class="check" hidden><input id="larger" type="checkbox"> <span>Very large letters</span></label>
    <div id="trusted" hidden><h3>Someone you trust</h3><p>One person, such as a daughter or a neighbour. Dost shows a button to call them after "Is this a fraud?" and before a risky step. You start the call. Dost never calls or writes to them by itself, and never tells them what you do. The name and the number stay on this phone.</p>
    <label>Name <input id="trusted-name" class="field" maxlength="40" autocomplete="off"></label>
    <label>Phone number <input id="trusted-number" class="field" type="tel" maxlength="20" autocomplete="off"></label>
    <div class="pair"><button id="trusted-save" class="key go" type="button">Save this person</button><button id="trusted-remove" class="key" type="button">Remove</button></div>
    <p id="trusted-state" role="status"></p>
    <label class="check"><input id="trusted-missed" type="checkbox"> <span>Offer to call this person after a missed reminder<small>When you do not answer a reminder five times, Dost shows a button to call this person. It never calls by itself. A reminder of Dost is not a medical device: it can come late, or not at all when the phone is off. For a medicine, somebody must also look.</small></span></label></div>
    </div></section>`));
  const chosen = $('form').elements;
  // The PC has three sizes of letters for its pages. Here the largest one is for elder mode.
  const larger = $('larger');
  larger.addEventListener('change', () => { chosen.size.value = larger.checked ? 'large' : 'medium'; }); // The form saves it after this.
  const person = { name: $('trusted-name'), number: $('trusted-number'), missed: $('trusted-missed') };
  const trust = async (name, number, done) => {
    try {
      await window.__TAURI__.core.invoke('save_settings', { value: { trusted: { name, number, missed: Boolean(number) && person.missed.checked } } });
      [person.name.value, person.number.value] = [name, number];
      $('trusted-state').textContent = done;
    } catch (error) {
      $('trusted-state').textContent = error?.message ?? String(error);
    }
  };
  // Only the button saves this person. The other fields of the page save themselves.
  for (const field of Object.values(person)) field.addEventListener('change', (event) => event.stopPropagation());
  $('trusted-save').onclick = () => {
    const [name, number] = [person.name.value.trim(), person.number.value.trim()];
    if (!name || number.replace(/\D/g, '').length < 3) $('trusted-state').textContent = 'Write the name and the phone number first.';
    else trust(name, number, `Saved. The button says "${label('Call {name}').replace('{name}', name)}".`);
  };
  person.missed.addEventListener('change', () => $('trusted-save').click());
  $('trusted-remove').onclick = () => {
    person.missed.checked = false;
    trust('', '', 'Removed. Dost offers nobody now.');
  };
  document.querySelector('#home .body').prepend(make(`<section id="elder-home">
    <button id="elder-talk" class="wide" type="button"><svg viewBox="0 0 20 20" aria-hidden="true"><rect x="7.5" y="2.5" width="5" height="9" rx="2.5"/><path d="M4.5 9.5a5.5 5.5 0 0 0 11 0M10 15v3"/></svg><span data-label="Tap and talk"></span></button>
    <button id="elder-paper" class="wide" type="button"><svg viewBox="0 0 20 20" aria-hidden="true"><path d="M3 7.5h3l1.4-2.2h5.2L14 7.5h3v8.7H3zM10 9a2.6 2.6 0 1 1 0 5.2A2.6 2.6 0 0 1 10 9z"/></svg><span data-label="Show a paper"></span></button>
    <a id="elder-settings" href="#settings" data-label="Settings, for the family"></a>
    </section>`));
  $('elder-talk').onclick = call('talk');
  // The camera opens at once. Dost then says what is on the paper, and asks before it saves a reminder.
  $('elder-paper').onclick = () => {
    $('bill-file').setAttribute('capture', 'environment');
    $('bill-file').click();
    $('bill-file').removeAttribute('capture');
  };
  new MutationObserver(() => {
    const reads = $('bill-choose').disabled;
    $('elder-paper').disabled = reads;
    $('elder-paper').lastElementChild.dataset.label = reads ? 'Reading the paper' : 'Show a paper';
    $('elder-paper').lastElementChild.textContent = label($('elder-paper').lastElementChild.dataset.label);
    fitWords();
  }).observe($('bill-choose'), { attributes: true, attributeFilter: ['disabled'] });
  const labels = window.DOST_WORDS ?? {};
  let speaks = 'auto';
  /** The label in the language of the user: Words.kt has the same rules. */
  const label = (name) => {
    const chosen = (speaks || 'auto').split('-')[0];
    const code = chosen === 'auto' ? navigator.language.split('-')[0] : chosen;
    return labels[labels.near?.[code] ?? code]?.[name] ?? name;
  };
  const showElder = (on, language, size, listening) => {
    speaks = language;
    document.body.dataset.letters = size ?? '';
    $('trusted').hidden = $('larger-row').hidden = !on;
    larger.checked = size === 'large';
    document.body.toggleAttribute('data-elder', Boolean(on));
    $('elder-talk').lastElementChild.dataset.label = listening ? 'Listening' : 'Tap and talk';
    $('elder-talk').classList.toggle('hears', Boolean(listening));
    for (const part of document.querySelectorAll('[data-label]')) part.textContent = label(part.dataset.label);
    fitWords();
  };
  /** At the largest letters of Android, one long word can be wider than the phone. It gets smaller and never breaks in the middle. */
  const fitWords = () => {
    for (const words of document.querySelectorAll('.wide span')) {
      words.style.fontSize = '';
      if (words.scrollWidth > words.clientWidth) words.style.fontSize = `${(0.98 * words.clientWidth) / words.scrollWidth}em`;
    }
  };
  addEventListener('resize', fitWords);
  addEventListener('hashchange', () => requestAnimationFrame(fitWords));
  window.__TAURI__.core.invoke('settings', { value: null }).then(({ trusted }) => { [person.name.value, person.number.value, person.missed.checked] = [trusted?.name ?? '', trusted?.number ?? '', Boolean(trusted?.missed)]; }, nothing);
  // The preview has no Kotlin that tells this.
  if (!native) {
    window.__TAURI__.core.invoke('settings', { value: null }).then(({ elder, language, size }) => showElder(elder, language, size));
    $('form').addEventListener('change', () => showElder(chosen.elder.checked, chosen.language.value, chosen.size.value));
  }

  // ---------------------------------------------------------------- the tour

  const talk = document.querySelector('[data-step=talk]');
  talk.querySelector('h1').textContent = 'Tap, talk, done';
  $('tour-keys').hidden = true;
  $('tour-keys').nextElementSibling.textContent = 'Tap the microphone one time and say what you need. Then I open your apps and do it. The microphone stays open next to my bird, until you tap it again.';
  talk.after(make(`<form data-step="hands" hidden><h1 tabindex="-1">Lend me your hands</h1>${HANDS}<p class="hands-state" role="status"></p>${RESTRICTED}<div class="go-row"><button class="big" type="submit">Next</button><button class="soft open-hands" type="button">Open the settings</button></div></form>`));
  // A greeting is one word in many scripts, and some are wider than a phone.
  const hello = document.querySelector('[data-step=hello] h1');
  const fit = () => {
    hello.style.fontSize = '';
    const [room, wide] = [hello.clientWidth, hello.scrollWidth];
    if (wide > room && room) hello.style.fontSize = `${Math.floor((parseFloat(getComputedStyle(hello).fontSize) * room) / wide) - 1}px`;
  };
  new MutationObserver(fit).observe(hello, { childList: true, characterData: true, subtree: true });
  new ResizeObserver(fit).observe(hello.parentElement);
  document.fonts.ready.then(fit);
  // The phone has no field of its own for a private value.
  const promise = (name) => document.querySelector(`#promises [data-promise=${name}]`);
  promise('secret').lastChild.data = 'I type no passwords, OTPs or card numbers. You type those yourself.';
  promise('see').lastChild.data = 'The app in front. Its text goes to Sarvam each time we talk, also when we only chat.';
  promise('exact').remove(); // No terminal here.
  $('tour-skip').textContent = 'Skip';
  promise('stop').lastChild.data = 'Tap the cross next to my bird, or say “chhod do”.';
  document.querySelector('[data-step=done] h1 + p').textContent = 'Tap the microphone and say one of these:';
  document.querySelector('#tour-ideas li:last-child').textContent = '“Yahan se photo kaise bhejun? Sikhao”';

  // ---------------------------------------------------------------- the bar at the bottom, and the list of chats

  $('nav').append(make('<button id="tap" type="button" aria-label="Talk to Dost" aria-pressed="false"><svg viewBox="0 0 20 20" aria-hidden="true"><rect x="7.5" y="2.5" width="5" height="9" rx="2.5"/><path d="M4.5 9.5a5.5 5.5 0 0 0 11 0M10 15v3"/></svg></button>'));
  $('tap').onclick = call('talk');
  const chat = $('chat');
  const open = make('<button id="open-past" type="button" aria-label="Chats" aria-expanded="false"><svg class="icon" viewBox="0 0 16 16" aria-hidden="true"><path d="M2.5 4h11M2.5 8h11M2.5 12h7"/></svg></button>');
  const fresh = make('<button id="fresh" type="button" aria-label="New chat"><svg class="icon" viewBox="0 0 16 16" aria-hidden="true"><path d="M8 3v10M3 8h10"/></svg></button>');
  const shade = make('<div id="shade"></div>');
  document.body.append(shade);
  chat.prepend(open, fresh);
  const drawer = (on) => {
    document.body.classList.toggle('drawer', on);
    open.setAttribute('aria-expanded', String(on));
  };
  open.onclick = () => drawer(true);
  shade.onclick = () => drawer(false);
  fresh.onclick = () => $('new-chat').click();
  $('past').addEventListener('click', ({ target }) => { if (target.closest('.open, #new-chat')) drawer(false); });
  addEventListener('hashchange', () => drawer(false));
  /** The back button of the phone. True when there was something to close. */
  window.dostBack = () => {
    const dialog = document.querySelector('dialog[open]');
    if (dialog) dialog.close();
    else if (document.body.classList.contains('drawer')) drawer(false);
    else if (document.body.dataset.page === 'welcome' && !$('tour-back').hidden) $('tour-back').click();
    else if (location.hash.startsWith('#settings/')) location.hash = 'settings';
    else if (['chat', 'settings'].includes(document.body.dataset.page)) location.hash = 'home';
    else return false;
    return true;
  };

  // ---------------------------------------------------------------- what Kotlin tells

  /** `hands`: the accessibility service runs. `busy` and `listening`: what Dost does now. */
  window.dostState = ({ hands, busy, listening, muted, assistant, elder, language, size }) => {
    if (native) showElder(elder, language, size, listening);
    $('assistant-state').textContent = assistant ? 'Dost is your assistant.' : 'Dost is not your assistant yet.';
    $('open-assistant').textContent = assistant ? 'Change the default assistant' : 'Set Dost as default assistant';
    $('hands-off').hidden = hands;
    for (const line of document.querySelectorAll('.hands-state')) line.textContent = hands ? 'It is on. Dost can use your apps.' : 'It is off now. Choose Dost in the list and turn it on.';
    $('tap').setAttribute('aria-pressed', String(listening));
    $('tap').setAttribute('aria-label', listening ? 'Close the microphone' : muted ? 'Open the microphone' : 'Talk to Dost');
    $('tap').classList.toggle('busy', busy && !listening);
  };
  window.dostState(native ? JSON.parse(native.state()) : { hands: false, busy: false, listening: false });
  $('open-assistant').onclick = call('open_assistant');
  for (const button of document.querySelectorAll('.open-hands')) button.onclick = call('open_hands');

  // ---------------------------------------------------------------- movement, and what the hand feels

  const still = matchMedia('(prefers-reduced-motion: reduce)');
  const CURVE = 'cubic-bezier(.2, .9, .2, 1)';
  const rise = (el, i = 0, far = 28) => { if (!still.matches) el.animate([{ opacity: 0, translate: `0 ${far}px` }, { opacity: 1, translate: '0 0' }], { duration: 460, easing: CURVE, delay: 45 * i, fill: 'backwards' }); };

  // A page comes from the side of its button. This runs before ui/app.js shows it.
  const ORDER = ['home', 'chat', 'settings'];
  let grow = true; // The chart grows for a new page or a new time, and not each time that the numbers come again.
  addEventListener('hashchange', () => {
    const [from, to] = [document.body.dataset.page, location.hash.slice(1).split('/')[0]].map((page) => ORDER.indexOf(page));
    document.body.style.setProperty('--way', to < from ? -1 : 1);
    if (to === 0 && from !== 0) {
      grow = true;
      [...document.querySelectorAll('#home .body > :not([hidden])')].slice(0, 6).forEach((part, i) => rise(part, i));
    }
  });
  $('filters').addEventListener('change', () => { grow = true; });
  new MutationObserver(() => {
    const bars = document.querySelectorAll('#chart .bar');
    if (!grow || !bars.length) return;
    grow = false;
    if (still.matches) return;
    bars.forEach((bar, i) => {
      for (const [part, edge] of [['.tokens', 'bottom'], ['.rupees', 'top']]) bar.querySelector(part)?.animate([{ transform: 'scaleY(.05)', transformOrigin: edge }, { transform: 'none', transformOrigin: edge }], { duration: 620, easing: CURVE, delay: Math.min(28 * i, 400), fill: 'backwards' });
    });
  }).observe($('chart'), { childList: true });

  /** Kotlin plays it: Feel.kt. The phone's own setting for touch feedback turns it off. */
  const feel = (what) => native?.feel?.(what);
  let lines = $('lines').childElementCount;
  new MutationObserver(() => {
    const all = [...$('lines').children];
    // Only new lines move. An answer that is still coming draws its line again and again.
    if (all.length > lines && lines > 0 || all.length <= 2) all.slice(lines).forEach((line, i) => rise(line, i, 16));
    if (all.length > lines && all.at(-1).matches('.problem')) feel('no');
    lines = all.length;
  }).observe($('lines'), { childList: true });
  document.addEventListener('click', ({ target }) => { if (target.closest('button, a, summary')) feel('tap'); }, true);
  document.addEventListener('change', ({ target }) => {
    if (target.type === 'checkbox') feel(target.checked ? 'on' : 'off');
    else if (target.type === 'radio' || target.tagName === 'SELECT') feel('tick');
  }, true);
  // Most changes save themselves. Only the button Save answers the hand.
  let pressed = false;
  $('form').addEventListener('submit', ({ submitter }) => { pressed = Boolean(submitter); }, true);
  new MutationObserver(() => {
    if (!pressed || !$('save').classList.contains('done')) return;
    pressed = false;
    feel('done');
  }).observe($('save'), { attributes: true, attributeFilter: ['class'] });

  // The bars of the phone get the colour of the page under them.
  if (native) {
    const bars = () => {
      const welcome = document.body.dataset.page === 'welcome';
      const color = (el) => getComputedStyle(el).backgroundColor;
      native.bars(color(welcome ? $('welcome') : document.querySelector('.page:not([hidden])')), color(welcome ? $('welcome') : document.body));
    };
    new MutationObserver(bars).observe(document.body, { attributes: true, attributeFilter: ['data-page'] });
    $('welcome').addEventListener('transitionend', ({ target }) => { if (target === $('welcome')) bars(); });
    matchMedia('(prefers-color-scheme: dark)').addEventListener('change', bars);
  }
})();
