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

  for (const id of ['private', 'tuned', 'open', 'commands']) $(id).dataset.group = 'none';
  for (const part of [$('size-row'), $('screens'), $('tour-start').closest('label'), $('ignore-sound').closest('label'), document.querySelector('#welcome .choices[aria-label="How the keys work"]'),
    ...['mic', 'speaker', 'holdToTalk', 'dictation'].map((name) => document.querySelector(`#form [name=${name}]`).closest('label'))]) part.hidden = true;

  // The same words for everything else, with "phone" for "computer".
  const words = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT);
  while (words.nextNode()) {
    const { data } = words.currentNode;
    const said = data.replace(/\bcomputer\b/g, 'phone').replace(/\bclick\b/g, 'tap');
    if (said !== data) words.currentNode.data = said;
  }

  $('start').querySelector('h2').textContent = 'How to talk';
  $('how-toggle').textContent = 'Tap the microphone below, talk, and go on with what you do. Dost hears you and works in your other apps, and its bird stays at the bottom of the screen. The cross next to the bird stops everything at once.';

  const HANDS = '<p>Dost reads the app in front, and taps and types in it, only while it does a task that you gave it. The text of that app goes to Sarvam. Android calls this an accessibility service, and you can turn it off there at any time.</p>';
  const RESTRICTED = '<details><summary>Android says "Restricted setting"?</summary><p>Open the settings of the phone, then Apps, Dost. Tap the three dots at the top, then "Allow restricted settings". Then come back here.</p></details>';
  $('sight').before(make(`<section id="apps" data-group="can"><h2>Your apps</h2><div class="rows">${HANDS}<p class="hands-state" role="status"></p><button class="key go open-hands" type="button">Open the accessibility settings</button>${RESTRICTED}</div></section>`));
  document.querySelector('#home .body').prepend(make('<section id="hands-off" hidden><h2>One more step</h2><p>Dost can talk to you, but it cannot use your apps yet.</p><button class="key go open-hands" type="button">Let Dost use my apps</button></section>'));

  // ---------------------------------------------------------------- the tour

  const talk = document.querySelector('[data-step=talk]');
  talk.querySelector('h1').textContent = 'Tap, talk, done';
  $('tour-keys').hidden = true;
  $('tour-keys').nextElementSibling.textContent = 'Tap the microphone in this app and say what you need. Then I open your apps and do it, and my bird stays at the bottom of the screen.';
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
  document.querySelector('#promises li:nth-child(2)').lastChild.data = 'No passwords, no OTPs and no card numbers. You type those yourself.';
  $('tour-skip').textContent = 'Skip';
  const stop = document.querySelector('#promises li:last-child');
  stop.lastChild.data = 'Tap the cross next to my bird, or Stop in the notification.';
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
  window.dostState = ({ hands, busy, listening }) => {
    $('hands-off').hidden = hands;
    for (const line of document.querySelectorAll('.hands-state')) line.textContent = hands ? 'It is on. Dost can use your apps.' : 'It is off now. Choose Dost in the list and turn it on.';
    $('tap').setAttribute('aria-pressed', String(listening));
    $('tap').setAttribute('aria-label', busy || listening ? 'Stop Dost' : 'Talk to Dost');
    $('tap').classList.toggle('busy', busy && !listening);
  };
  window.dostState(native ? JSON.parse(native.state()) : { hands: false, busy: false, listening: false });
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
