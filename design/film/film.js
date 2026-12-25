// The launch film of Dost. Every picture is a function of the frame number, so a render gives the same film each time.
//
// Rebuild all files in out/:   design/film/build.sh
// Look at some frames:         node design/film/render.mjs --stills 0,300,900 --out shots/film
// (Node 22 with Playwright and Chromium, Python 3 with numpy and scipy, ffmpeg. The fonts and the music are in this folder.)
//
// The interface in the film is a reconstruction of the Dost window, made for the film. It is not a recording.
// The painter of the app (ui/bird.js) draws the bird, and the waves use the numbers of ui/glow.js.
// Time comes from the music: 27 frames are one beat and 108 frames are one bar. The first bar starts at frame 9.
import { BIRDS } from '/ui/birds.js';
import { branch } from '/ui/scene.js';

// The painter runs on a timer. The film keeps that timer and moves it by hand.
const timers = [];
window.setInterval = (run) => timers.push(run);
const { bird } = await import('/ui/bird.js');

export const FPS = 60;
export const FRAMES = 1740;
const at = (bar, beat = 1) => 9 + 108 * (bar - 1) + 27 * (beat - 1);

// ---------------------------------------------------------------- the plan, in frames

const DAYS = [at(2), at(2) + 14, at(2, 2), at(2, 2) + 14]; // The count goes 2, 3, 4, 5, and a card lands with each.
const KEY = at(3);
const PRESS = at(3, 3);
const TELL = PRESS + 12;
const LIVE = at(4);
const SAID = [['Asha', 0, 2], ['ko', 12, 1], ['mail', 27, 1], ['karo', 41, 2], ['ki', 59, 1], ['kal', 73, 1], ['5', 87, 1], ['baje', 99, 2], ['milte', 114, 2], ['hain', 128, 1]];
const HEARD = LIVE + 153;
const WORK = at(6);
const STEP2 = at(6, 3);
const STEP3 = at(7);
const ASK = at(8);
const QUESTION = at(8, 3);
const MIC = at(9) + 27;
const YES = at(9, 3);
const GO = at(10);
const SENT = at(10, 3);
const MANY = at(11, 3);
const RUN = [
  { from: at(12), to: at(13), bird: 'gyani', card: 1, lang: 'ta', text: 'நாளைக்கு காலை 9 மணிக்கு<br>மின் கட்டணம் கட்ட நினைவூட்டு' },
  { from: at(13), to: at(14), bird: 'gauri', card: 2, lang: 'en', text: 'Fill this form. My name is Ravi<br>and I live in Guwahati.' },
  { from: at(14), to: at(14, 4), bird: 'mithu', card: 3, lang: 'hi', text: 'सबसे सस्ती चाय कार्ट में डाल दो' },
  { from: at(14, 4), to: at(15, 3), bird: 'mayuri', card: 4, lang: 'bn', text: '৫ কেজি চালের দাম কত?' },
];
for (const r of RUN) Object.assign(r, { heard: r.to - 36, done: r.to - 24 });
const LAST = at(15, 3);
const DONE2 = at(16);
const ADDRESS = at(16, 2);
const STILL = ADDRESS + 24; // Nothing moves after this frame.

const TASKS = [
  { name: 'Mail<br>Asha', drop: 9, spot: [960, 866, -3], art: ['............', 'kkkkkkkkkkkk', 'kbwwwwwwwwbk', 'kwbwwwwwwbwk', 'kwwbwwwwbwwk', 'kwwwbwwbwwwk', 'kwwwwbbwwwwk', 'kwwwwwwwwwwk', 'kwwwwwwwwwwk', 'kkkkkkkkkkkk', '............', '............'] },
  { name: 'Electricity<br>bill', drop: DAYS[0], spot: [742, 800, -9], art: ['.......kkk..', '......kyyk..', '.....kyyk...', '....kyyk....', '...kyyykkk..', '..kyyyyyyk..', '..kkkyyyk...', '....kyyk....', '...kyyk.....', '..kyyk......', '..kkk.......', '............'] },
  { name: 'Fill<br>the form', drop: DAYS[1], spot: [1180, 792, 7], art: ['..kkkkkkkk..', '..kwwwwwwk..', '..kwbbbbwk..', '..kwwwwwwk..', '..kwbbbbwk..', '..kwwwwwwk..', '..kwbbbwwk..', '..kwwwwwwk..', '..kwsssswk..', '..kwwwwwwk..', '..kkkkkkkk..', '............'] },
  { name: 'Cheapest<br>tea', drop: DAYS[2], spot: [842, 930, 5], art: ['....s..s....', '...s..s.....', '....s..s....', '............', '.kkkkkkkkk..', '.kdddddddkkk', '.kwwwwwwwk.k', '.kwwwwwwwkkk', '.kkwwwwwkk..', '..kkkkkkk...', '.kkkkkkkkk..', '............'] },
  { name: 'Price<br>of rice', drop: DAYS[3], spot: [1092, 940, -6], art: ['...kkkk.....', '..kllllk....', '.kllwlllk...', '.klwllllk...', '.kllllllk...', '.kllllllk...', '..kllllk....', '...kkkkkk...', '.......kkk..', '........kkk.', '.........kk.', '............'] },
];
const CHECK = ['.........kk', '........kgk', '.......kggk', '.kk...kggk.', 'kggk.kggk..', 'kgggkggk...', '.kgggggk...', '..kgggk....', '...kgk.....', '....k......'];
const ROW = (i) => [280 + 340 * i, 866];
const MAILBOX = [1060, 250, 800, 700];
const SENTBOX = [1310, 430, 300, 260];

// ---------------------------------------------------------------- small tools

const clamp = (x, a = 0, b = 1) => Math.min(b, Math.max(a, x));
const span = (t, a, b) => clamp((t - a) / (b - a));
const mix = (a, b, p) => a + (b - a) * p;
const ease = {
  out: (p) => 1 - (1 - p) ** 3,
  in: (p) => p ** 3,
  both: (p) => (p < 0.5 ? 4 * p ** 3 : 1 - (-2 * p + 2) ** 3 / 2),
  back: (p) => 1 + 2.7 * (p - 1) ** 3 + 1.7 * (p - 1) ** 2,
};
/** From 0 to 1: half of the rest of the way every `half` frames. It ends, so the last picture of the film can stand still. */
const settle = (t, from, half = 2.2) => {
  const rest = t < from ? 1 : 0.5 ** ((t - from) / half);
  return rest < 0.004 ? 1 : 1 - rest;
};
/** A number between 0 and 1 that is always the same for the same n. */
const chance = (n) => { const x = Math.sin(n * 127.1) * 43758.5453; return x - Math.floor(x); };
const stage = document.getElementById('stage');
function make(tag, into = stage, className = '', html = '') {
  const e = document.createElement(tag);
  e.className = into === stage ? className : `abs ${className}`;
  e.innerHTML = html;
  into.append(e);
  return e;
}
const put = (e, x, y, more = '') => { e.style.transform = `translate(${x.toFixed(2)}px, ${y.toFixed(2)}px) ${more}`; };
const box = (e, [x, y, w, h]) => { e.style.transform = `translate(${x.toFixed(2)}px, ${y.toFixed(2)}px)`; e.style.width = `${w.toFixed(2)}px`; e.style.height = `${h.toFixed(2)}px`; };
// `inherit`, not `visible`: a part of a hidden thing stays hidden.
const see = (e, on, opacity = 1) => { e.style.visibility = on ? 'inherit' : 'hidden'; e.style.opacity = opacity; };
/** A new line comes in a little low and soft, and is in place a few frames later. */
const arrive = (e, t, from, x = 0, y = 0) => { put(e, x, y + 18 * (1 - settle(t, from))); e.style.opacity = span(t, from - 1, from + 2); };

const DOT = { k: '#1b1f3b', w: '#fffaf0', s: '#ff7a1a', b: '#2b62b8', g: '#2f9560', y: '#ffc53d', d: '#8a5230', l: '#bcd6f5' };
function art(rows, into, className = '') {
  const canvas = make('canvas', into, className);
  canvas.width = rows[0].length;
  canvas.height = rows.length;
  const pen = canvas.getContext('2d');
  rows.forEach((row, y) => [...row].forEach((letter, x) => {
    if (!DOT[letter]) return;
    pen.fillStyle = DOT[letter];
    pen.fillRect(x, y, 1, 1);
  }));
  return canvas;
}

/** What the sound needs to know: the frame, the kind of event, and where on the screen (0 left, 1 right). */
const events = [];
const sound = (f, kind, x = 0.5, n = 0) => events.push({ f, kind, x: Number(x.toFixed(2)), n });

/** The floating window moves to the left while Dost works, so the mail has room. */
const side = (t) => -460 * (ease.both(span(t, WORK, WORK + 18)) - ease.both(span(t, MANY, MANY + 18)));

// ---------------------------------------------------------------- the voices

// Each syllable is a short rise of the loudness. The bird, the waves and the sound all follow these lists.
const heard = []; // the user
const spoken = []; // Dost
SAID.forEach(([, wait, syllables], i) => { for (let s = 0; s < syllables; s++) heard.push([LIVE + wait + 5 * s, 0.6 + 0.4 * chance(i * 7 + s)]); });
heard.push([YES, 1]);
for (const r of RUN) for (let f = r.from + 2, i = 0; f < r.heard - 4; f += 6, i++) heard.push([f, 0.5 + 0.5 * chance(r.from + i)]);
const say = (from, waits) => waits.forEach((wait, i) => spoken.push([from + wait, 0.55 + 0.45 * chance(from + i * 3)]));
say(QUESTION, [2, 8, 14, 21, 27, 33, 40, 52, 58, 65]); // "मैं Send बटन दबाने वाला हूँ। आगे बढ़ूँ?"
say(SENT, [2, 8, 15, 22, 29, 37, 44, 50]); // "आशा को मेल भेज दिया।"
say(LAST, [8, 17]); // "बोल दो."
say(DONE2, [1, 8, 15, 22]); // "Ho jayega."
function loud(list, f) {
  let most = 0;
  for (const [from, size] of list) {
    const d = f - from;
    if (d >= 0 && d < 40) most = Math.max(most, size * (d < 2 ? (d + 1) / 3 : 0.5 ** ((d - 2) / 3.5)));
  }
  return Math.min(1, most);
}

// What the bird does, and when. These are the calls that the app makes on its painter.
const cues = new Map();
const cue = (f, what, value) => cues.set(f, [...(cues.get(f) ?? []), [what, value]]);
cue(PRESS, 'open', true);
cue(HEARD, 'open', false);
cue(HEARD + 8, 'state', 'thinking');
cue(QUESTION, 'state', 'speaking');
cue(QUESTION + 72, 'state', 'asking');
cue(MIC, 'open', true);
cue(YES + 26, 'open', false);
cue(GO, 'state', 'thinking');
cue(SENT, 'state', 'speaking');
cue(SENT + 62, 'state', 'idle');
for (const r of RUN) {
  cue(r.from - 2, 'wear', r.bird);
  cue(r.from, 'state', 'idle');
  cue(r.from, 'open', true);
  cue(r.heard, 'open', false);
  cue(r.heard + 3, 'state', 'thinking');
}
cue(LAST - 2, 'wear', 'neeli');
cue(LAST + 4, 'state', 'speaking');
cue(DONE2 + 34, 'state', 'idle');

// The light on the top edge, one step for each frame. The numbers are those of ui/glow.js for a step of 30 ms.
const WAVES = [[23, 520, 0.35], [18, 390, -0.5], [13, 300, 0.65], [8, 230, -0.8]];
const LATE = 29;
const light = [];
{
  const now = { open: false, speaking: false, id: 'neeli', shown: 0, walk: 0, past: new Array(LATE + 2).fill(0) };
  for (let f = 0; f < FRAMES; f++) {
    for (const [what, value] of cues.get(f) ?? []) {
      if (what === 'open') now.open = value;
      if (what === 'state') now.speaking = value === 'speaking';
      if (what === 'wear') now.id = value;
    }
    const on = now.open || now.speaking;
    const level = now.open ? loud(heard, f) : now.speaking ? loud(spoken, f) : 0;
    // After the last word the light goes out fast, so the last picture can stand still.
    now.shown += ((on ? 1 : 0) - now.shown) * (f > DONE2 ? 0.2 : 0.07);
    if (f >= STILL) now.shown = 0;
    now.past.unshift(now.past[0] + (level - now.past[0]) * (level > now.past[0] ? 0.4 : 0.12));
    now.past.pop();
    now.walk += 0.017 * (0.7 + 2.2 * now.past[0]);
    light.push({ open: now.open, id: now.id, shown: now.shown, walk: now.walk, past: [...now.past] });
  }
}

// ---------------------------------------------------------------- the pictures

await Promise.all([
  ['400 100px "Jersey 10"', 'A5'], ['500 62px "Anek Latin"', 'Asha'], ['500 62px "Anek Devanagari"', 'कल'],
  ['500 62px "Anek Tamil"', 'மின்'], ['500 62px "Anek Bangla"', 'চাল'],
].map(([font, text]) => document.fonts.load(font, text)));

const acts = [];

// The waves.
{
  const canvas = make('canvas', stage, '');
  canvas.id = 'waves';
  canvas.width = 1920;
  canvas.height = 300;
  const pen = canvas.getContext('2d');
  acts.push((t, f) => {
    const { open, id, shown, walk, past } = light[f];
    pen.clearRect(0, 0, 1920, 300);
    if (shown < 0.01) return;
    const { head, wing, chest } = BIRDS[id].colors;
    const colors = [wing, head, chest, open ? '#ff7a1a' : head];
    const middle = 960 + side(t);
    WAVES.forEach(([deep, long, speed], i) => {
      pen.beginPath();
      pen.moveTo(0, 0);
      for (let x = 0; x <= 1928; x += 8) {
        const turn = (2 * Math.PI * x) / (long * 2.1) + i * 1.9;
        const swell = 0.62 + 0.26 * Math.sin(turn - walk * speed * 2) + 0.12 * Math.sin(turn * 0.43 + walk * speed);
        const late = Math.min(1, Math.abs(x - middle) / 1100) * LATE;
        const first = Math.floor(late);
        const level = past[first] + (past[first + 1] - past[first]) * (late - first);
        const size = deep * 4.4 * shown * (0.35 + 1.25 * level);
        pen.lineTo(x, size * swell * Math.sin(Math.PI * Math.min(1, x / 1920)) ** 0.5);
      }
      pen.lineTo(1928, 0);
      pen.globalAlpha = 0.5 * shown;
      pen.fillStyle = colors[i];
      pen.fill();
    });
  });
}

// The bird on its branch.
{
  const wood = make('canvas');
  wood.id = 'branch';
  branch(wood);
  const shownBird = make('canvas');
  shownBird.id = 'bird';
  shownBird.width = 30;
  shownBird.height = 26;
  const pen = shownBird.getContext('2d');
  const EARLY = 30;
  // The painter shuts the eyes on every 34th step of 120 ms. The last picture of the film must not be one of them.
  console.assert(Math.floor(Math.floor((STILL + EARLY) / 3.6) / 2) % 34 > 0, 'The bird has shut eyes in the last picture.');
  let own = null;
  const picture = (canvas) => canvas.getContext('2d').getImageData(0, 0, 30, 26);
  /** Plays the calls of the app from the first frame, so every render worker sees the same bird. */
  function painted(f) {
    if (!own || f < own.f) {
      timers.length = 0;
      own = { f: -1, canvas: document.createElement('canvas'), voice: 0, open: false, ticks: 0, before: null, changed: -99 };
      own.mascot = bird(own.canvas, { branch: false, id: 'neeli', voice: () => own.voice });
    }
    while (own.f < f) {
      const g = ++own.f;
      for (const [what, value] of cues.get(g) ?? []) {
        if (what === 'wear') {
          own.before = picture(own.canvas);
          own.changed = g;
          own.mascot.wear({ id: value });
        } else own.mascot[what](value);
        if (what === 'open') own.open = value;
      }
      own.voice = loud(spoken, g) * 0.3;
      if (own.open) own.mascot.level(loud(heard, g));
      // The painter makes a step every 60 ms. It starts some frames early, because its first step has shut eyes.
      for (const due = Math.floor((Math.min(g, STILL) + EARLY) / 3.6); own.ticks < due; own.ticks++) timers[0]();
    }
    return own;
  }
  const hops = [PRESS + 1, GO + 50, ...RUN.map((r) => r.done + 1)];
  acts.push((t, f) => {
    const { canvas, before, changed } = painted(f);
    const share = (f - changed + 1) / 8;
    if (before && share < 1) {
      // One bird becomes the next, pixel by pixel from the top.
      const next = picture(canvas);
      for (let i = 0; i < 30 * 26; i++) {
        const order = 0.7 * (Math.floor(i / 30) / 26) + 0.3 * chance(i);
        if (order > share) for (let c = 0; c < 4; c++) next.data[i * 4 + c] = before.data[i * 4 + c];
      }
      pen.putImageData(next, 0, 0);
    } else {
      pen.clearRect(0, 0, 30, 26);
      pen.drawImage(canvas, 0, 0);
    }
    const hop = hops.reduce((y, from) => y - 30 * Math.sin(Math.PI * span(t, from, from + 9)), 0);
    put(wood, side(t), 0);
    put(shownBird, side(t), hop);
  });
}

// The lines of the film.
{
  const LINES = [
    { from: -20, to: at(2), html: 'A <b>5</b>-minute task.' },
    { from: at(2), to: KEY, html: 'Avoided for <b class="n">5</b> days.' },
    { from: KEY, to: TELL, html: 'Press <kbd>Ctrl</kbd><i>+</i><kbd>Shift</kbd><i>+</i><kbd>Space</kbd>' },
    { from: TELL, to: LIVE, html: 'Tell Dost.' },
    { from: ASK + 3, to: YES - 5, html: 'It asks first.', x: -460 },
    { from: MANY + 4, to: RUN[0].from, html: 'It listens in <b>23</b> languages.' },
  ];
  for (const line of LINES) line.e = make('div', stage, 'line', line.html);
  const count = LINES[1].e.querySelector('.n');
  const keys = [...LINES[2].e.querySelectorAll('kbd')];
  acts.push((t, f) => {
    for (const { e, from, to, x = 0 } of LINES) {
      see(e, f >= from && f < to);
      if (f >= from && f < to) arrive(e, t, from, x);
    }
    count.textContent = 2 + DAYS.findLastIndex((day) => f >= day);
    for (const key of keys) {
      key.classList.toggle('down', f >= PRESS && f < PRESS + 8);
      key.style.transform = f >= PRESS && f < PRESS + 8 ? 'translateY(10px)' : '';
    }
  });
  DAYS.forEach((day, i) => sound(day, 'tick', 0.5, i));
  sound(PRESS, 'key');
  sound(PRESS + 4, 'open');
}

// The tasks that wait: first a pile, at the end a row.
const cards = TASKS.map((task, i) => {
  const e = make('div', stage, 'card', `<b>${task.name}</b>${i ? '' : '<em>5 min</em>'}`);
  art(task.art, e);
  const tick = art(CHECK, make('i', e));
  tick.style.cssText = 'width:110px;height:100px';
  sound(task.drop, 'drop', task.spot[0] / 1920, i);
  return { ...task, e, tick: tick.parentElement, tag: e.querySelector('em'), ticked: i ? RUN[i - 1].done : GO + 49 };
});
acts.push((t, f) => {
  cards.forEach((card, i) => {
    const { e, drop, spot: [x, y, turn], ticked } = card;
    let where = null;
    let size = 1;
    if (f >= LAST) {
      where = [ROW(i)[0], ROW(i)[1] + 700 * ease.in(span(t, LAST + 2 * i, LAST + 14 + 2 * i)), 0];
    } else if (f >= MANY) {
      const p = ease.out(span(t, MANY + 3 * i, MANY + 20 + 3 * i));
      const from = i ? [ROW(i)[0], 1300] : [SENTBOX[0] + 150, SENTBOX[1] + 130];
      where = [mix(from[0], ROW(i)[0], p), mix(from[1], ROW(i)[1], p), 0];
    } else if (i === 0 && f >= GO + 45) {
      where = [SENTBOX[0] + 150, SENTBOX[1] + 130, 0];
    } else if (f >= WORK && (i === 0 ? f < WORK + 12 : true)) {
      // The mail comes out of the pile. The other tasks go down and wait.
      where = i === 0 ? [x, y - 24 * ease.out(span(t, WORK, WORK + 10)), turn * (1 - span(t, WORK, WORK + 10))]
        : [x, y + 560 * ease.in(span(t, WORK + 2 * i, WORK + 16 + 2 * i)), turn];
    } else if (f >= drop - 6 && f < WORK) {
      // A card lands on the beat, and pushes the cards under it down for a moment.
      const far = 1 - span(t, drop - 6, drop) ** 2;
      const push = cards.reduce((sum, other) => sum + (other.drop > drop && t >= other.drop ? 10 * 0.5 ** ((t - other.drop) / 2.5) : 0), 0);
      where = [x, y - 130 * far + push, turn * (1 + far)];
      size = 1 + 0.14 * far;
    }
    see(e, Boolean(where), where && f < drop ? span(t, drop - 6, drop - 3) : 1);
    if (!where) return;
    const hop = 26 * Math.sin(Math.PI * span(t, ticked, ticked + 9));
    put(e, where[0], where[1] - hop, `rotate(${where[2].toFixed(2)}deg) scale(${size.toFixed(4)})`);
    e.classList.toggle('done', f >= ticked);
    see(card.tick, f >= ticked);
    card.tick.style.transform = `scale(${f < ticked + 2 ? 1.5 : f < ticked + 5 ? 1.2 : 1})`;
    if (card.tag) see(card.tag, f < WORK + 12);
  });
});
cards.forEach((card, i) => sound(card.ticked, i ? 'check' : 'done', i ? ROW(i)[0] / 1920 : 0.76, i));

// The one line of the floating window.
const pill = make('div');
pill.id = 'pill';
const chips = [];
{
  const PAD = 64;
  const TOP = 416;
  // A state that starts on the frame where the state before it ends takes its ground over.
  const states = [
    { from: LIVE, to: WORK + 6, live: true, html: SAID.map(([word]) => `<span class="w">${word}</span>`).join(' '), lang: 'hi-Latn' },
    { from: WORK + 6, to: STEP2, html: 'Clicked "Compose"' },
    { from: STEP2, to: STEP3, html: 'Typing "asha@example.in"' },
    { from: STEP3, to: ASK, html: 'Typing "<span lang="hi">कल 5 बजे मिलते हैं</span>"' },
    { from: YES, to: GO + 12, said: true, html: '<span lang="hi">हाँ</span>' },
    { from: GO + 12, to: SENT - 8, html: 'Clicked "Send"' },
    ...RUN.map((r) => ({ from: r.from, to: r.to, said: true, long: true, html: `<span lang="${r.lang}">${r.text}</span>` })),
  ];
  for (const state of states) {
    state.e = make('div', pill, state.long ? 'long' : '', state.html);
    if (state.lang) state.e.lang = state.lang;
    const { width, height } = state.e.getBoundingClientRect();
    Object.assign(state, { w: width, h: height });
    if (state !== states[0]) sound(state.from, state.said ? 'said' : 'step', 0.3);
  }
  // The words of the user come one at a time, and the line grows with them.
  const live = states[0];
  const words = [...live.e.querySelectorAll('.w')].map((e, i) => ({ e, from: LIVE + SAID[i][1], left: e.offsetLeft, right: e.offsetLeft + e.offsetWidth }));
  words.forEach((word, i) => {
    word.more = word.right - (words[i - 1]?.right ?? 0);
    sound(word.from, 'word', 0.5, i);
  });
  live.width = (t) => words.reduce((sum, word) => sum + word.more * settle(t, word.from - 4, 2.4), 0);
  const size = (state, t) => [state.live ? state.width(t) : state.w, state.h];

  // The words that become the work get an orange ground. Dost keeps them, and puts each one in its place.
  const cut = (a, b, from) => {
    const e = make('div', stage, 'chip', SAID.slice(a, b + 1).map(([word]) => word).join(' '));
    e.lang = 'hi-Latn';
    const chip = { e, from, a, b, home: [960 - live.w / 2 + words[a].left, TOP + 14], kept: (y) => [500 - e.offsetWidth / 2 + 12, y] };
    chips.push(chip);
    sound(from, 'chip', 0.5, chips.length);
    return chip;
  };
  const [task, person, message] = [cut(2, 2, HEARD + 6), cut(0, 0, HEARD + 16), cut(5, 9, HEARD + 26)];
  // Each way: the frame where it starts, the frame where it ends, and the place where it ends.
  task.ways = [[WORK, WORK + 12, [930, 760]]];
  person.ways = [[WORK, WORK + 17, person.kept(580)], [STEP2, STEP2 + 9, [MAILBOX[0] + 64, MAILBOX[1] + 168]]];
  message.ways = [[WORK + 2, WORK + 20, message.kept(690)], [STEP3, STEP3 + 10, [MAILBOX[0] + 64, MAILBOX[1] + 364]]];
  sound(STEP2 + 9, 'land', 0.6);
  sound(STEP3 + 10, 'land', 0.6);

  acts.push((t, f) => {
    const i = states.findLastIndex((state) => f >= state.from);
    const state = states[i];
    const shut = !state || f >= state.to + 5;
    see(pill, !shut);
    for (const other of states) see(other.e, !shut && other === state);
    for (const { e, from, home, ways } of chips) {
      const on = f >= from && f < ways.at(-1)[1] + 2;
      see(e, on);
      if (!on) continue;
      let [x, y] = home;
      for (const [start, stop, [x1, y1]] of ways) {
        if (t < start) break;
        const p = ease.both(span(t, start, stop));
        // The way goes up a little in the middle, like a throw.
        const high = 90 * Math.sin(Math.PI * p) * (Math.abs(x1 - x) > 300 ? 1 : 0.3);
        [x, y] = [mix(x, x1, p), mix(y, y1, p) - high];
      }
      put(e, x, y, `scale(${f < from + 2 ? 1.18 : f < from + 4 ? 1.07 : 1})`);
    }
    if (shut) return;
    const before = states[i - 1];
    const [own, high] = size(state, t);
    let [w, h] = [own, high];
    let opacity = 1;
    let grow = 1;
    if (before?.to === state.from) {
      const p = ease.out(span(t, state.from, state.from + 10));
      const [w0, h0] = size(before, state.from);
      w = mix(w0, w, p);
      h = mix(h0, h, p);
    } else {
      grow = 0.55 + 0.45 * ease.back(span(t, state.from, state.from + 10));
      opacity = span(t, state.from - 1, state.from + 2);
    }
    if (f >= state.to) opacity = 1 - span(t, state.to, state.to + 5);
    w = (w + 2 * PAD) * grow;
    box(pill, [960 + side(t) - w / 2, TOP, w, h + 28]);
    pill.style.opacity = opacity;
    if (state.live) {
      put(state.e, PAD * grow, 14);
      words.forEach((word, n) => {
        const taken = chips.some((chip) => f >= chip.from && n >= chip.a && n <= chip.b);
        word.e.style.opacity = taken ? 0 : span(t, word.from - 1, word.from + 2) * (1 - span(t, WORK - 6, WORK - 1));
        word.e.style.transform = `translateY(${(14 * (1 - settle(t, word.from, 2))).toFixed(2)}px)`;
      });
    } else {
      put(state.e, (w - own) / 2, 14 + 12 * (1 - settle(t, state.from, 2)));
      state.e.style.opacity = span(t, state.from, state.from + 3);
    }
  });
}

// The mail: it opens from the card, Dost fills it in, and it goes back into the card when it is sent.
{
  const mail = make('div');
  mail.id = 'mail';
  art(TASKS[0].art, make('header', mail, '', 'Mail'));
  const label = (text, top) => { make('label', mail, '', text).style.top = `${top}px`; };
  const field = (top, height, pad) => {
    const e = make('div', mail, 'field');
    e.style.cssText = `top:${top}px;height:${height}px;padding-top:${pad}px`;
    return e;
  };
  label('To', 112);
  const to = field(160, 92, 8);
  label('Message', 292);
  const message = field(340, 176, 24);
  message.lang = 'hi';
  const send = make('div', mail, '', 'Send');
  send.id = 'send';
  // The face of the card stays on the window for a few frames, so the card does not jump into a window.
  const face = make('div', mail, 'face', `<b>${TASKS[0].name}</b>`);
  art(TASKS[0].art, face);
  const frame = make('div');
  frame.id = 'frame';
  const ADDRESS_TEXT = 'asha@example.in';
  const LATIN = SAID.slice(5).map(([word]) => word);
  const HINDI = ['कल', '5', 'बजे', 'मिलते', 'हैं'];
  const typed = STEP2 + 11;
  const turned = STEP3 + 12;
  const OPEN = WORK + 12;
  const SHUT = GO + 27;
  const caret = (on) => (on ? '<u></u>' : '');
  acts.push((t, f) => {
    const on = f >= OPEN && f < SHUT + 18;
    see(mail, on);
    see(frame, f >= ASK && f < GO + 26 && !(f >= GO + 19 && f < GO + 22));
    if (!on) return;
    const card = [810, 712, 300, 260];
    const move = f < SHUT ? ease.out(span(t, OPEN, OPEN + 20)) : 1 - ease.both(span(t, SHUT, SHUT + 18));
    const open = f < SHUT ? ease.both(span(t, OPEN + 2, OPEN + 22)) : 1 - ease.both(span(t, SHUT, SHUT + 16));
    const small = f < SHUT ? card : SENTBOX;
    box(mail, [mix(small[0], MAILBOX[0], move), mix(small[1], MAILBOX[1], move), mix(small[2], MAILBOX[2], open), mix(small[3], MAILBOX[3], open)]);
    face.style.opacity = f < SHUT ? 1 - span(t, OPEN + 1, OPEN + 7) : span(t, SHUT + 9, SHUT + 16);
    const letters = f < typed ? 0 : Math.min(ADDRESS_TEXT.length, 4 + Math.floor((f - typed) / 2));
    to.innerHTML = ADDRESS_TEXT.slice(0, letters) + caret(f >= typed && f < typed + 34);
    // The words of the user become Hindi, one word at a time. The "5" goes with the first word.
    const turn = Math.floor((f - turned) / 5);
    message.innerHTML = f < turned ? '' : LATIN.map((word, i) => (Math.max(1, i) <= turn ? HINDI[i] : `<span lang="hi-Latn">${word}</span>`)).join(' ') + caret(f < turned + 44);
    send.classList.toggle('down', f >= GO + 19 && f < GO + 26);
    const wide = 16 + 40 * 0.5 ** ((t - ASK) / 2);
    box(frame, [MAILBOX[0] + 534 - wide, MAILBOX[1] + 568 - wide, 230 + 2 * wide, 96 + 2 * wide]);
  });
  sound(OPEN, 'unfold', 0.7);
  for (let i = 4; i < ADDRESS_TEXT.length; i++) sound(typed + 2 * (i - 4), 'type', 0.65, i);
  for (let n = 1; n < HINDI.length; n++) sound(turned + 5 * n, 'turn', 0.65, n);
  sound(ASK, 'frame', 0.85);
  sound(GO, 'yes', 0.25);
  sound(GO + 19, 'send', 0.85);
  sound(SHUT, 'fold', 0.75);
}

// The panel of the floating window: the question, then the answer.
{
  const bubble = make('div');
  bubble.id = 'bubble';
  const ask = make('div', bubble, '', '<p lang="hi">मैं "Send" बटन दबाने वाला हूँ।<br>आगे बढ़ूँ?</p><div class="two"><span class="yes">Yes, do it</span><span>No</span></div>');
  ask.id = 'ask';
  const reply = make('div', bubble, '', '<p lang="hi">आशा को मेल भेज दिया।</p>');
  const yes = ask.querySelector('.yes');
  const shows = [{ e: ask, from: QUESTION, to: GO + 10, h: 404 }, { e: reply, from: SENT, to: MANY - 6, h: 172 }];
  acts.push((t, f) => {
    const now = shows.find(({ from, to }) => f >= from && f < to + 5);
    see(bubble, Boolean(now));
    for (const { e } of shows) see(e, e === now?.e);
    if (!now) return;
    const grow = 0.86 + 0.14 * ease.back(span(t, now.from, now.from + 10));
    box(bubble, [50, 548, 900, now.h]);
    bubble.style.transform += ` scale(${grow.toFixed(4)})`;
    bubble.style.opacity = span(t, now.from - 1, now.from + 2) * (1 - span(t, now.to, now.to + 5));
    yes.classList.toggle('down', f >= GO && f < GO + 10);
  });
  sound(QUESTION, 'ask', 0.26);
  sound(SENT, 'answer', 0.26);
}

// The last picture: the line of Dost and where to get it.
{
  const brand = make('div', stage, '', '<span class="hi" lang="hi">बोल दो.</span><span>Ho jayega.</span>');
  brand.id = 'brand';
  const address = make('div', stage, '', 'github.com/SayanNnd/<b>Dost</b>');
  address.id = 'address';
  const [first, second] = brand.children;
  // The first half stands in the middle alone, then makes room for the second half.
  const room = (second.getBoundingClientRect().width + 44) / 2;
  acts.push((t, f) => {
    see(brand, f >= LAST + 6);
    see(address, f >= ADDRESS);
    const moved = settle(t, DONE2 - 4, 2.4);
    put(first, room * (1 - moved), 18 * (1 - settle(t, LAST + 6)));
    first.style.opacity = span(t, LAST + 5, LAST + 8);
    put(second, room * (1 - moved) * 0.4, 18 * (1 - settle(t, DONE2)));
    second.style.opacity = span(t, DONE2 - 1, DONE2 + 2);
    if (f >= ADDRESS) arrive(address, t, ADDRESS);
  });
  sound(LAST + 6, 'say', 0.5);
  sound(DONE2, 'final', 0.5);
  sound(ADDRESS, 'tick', 0.5, 4);
}

// The sounds of the voices, the birds and the moves of the window.
sound(HEARD, 'shut');
sound(MIC, 'open');
sound(WORK, 'move', 0.4);
sound(MANY, 'move', 0.6);
sound(LAST, 'move', 0.5);
for (const r of RUN) sound(r.from - 2, 'bird', 0.5, RUN.indexOf(r));
spoken.forEach(([f, size], i) => sound(f, 'chirp', 0.5, Math.round(size * 100) + 1000 * (i % 5)));
events.sort((a, b) => a.f - b.f);

/** Shows the film at a frame. `part` is a share of the next frame, for the blur of fast moves. */
function seek(frame, part = 0) {
  const f = clamp(Math.round(frame), 0, FRAMES - 1);
  for (const act of acts) act(f + part, f);
}
seek(0);
window.film = { seek, events, frames: FRAMES, fps: FPS };
