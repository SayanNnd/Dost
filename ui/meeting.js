// A meeting in the chat: the buttons to record it or to choose a file, and the card with its notes and its transcript.
import { lengthOf, time, toWav } from './audio/recorder.js';
import { ask, follow, plain, upload } from './bridge.js';
import { find, keep } from './store.js';

const LARGEST = 500 * 1024 * 1024; // A video of a call is mostly picture.
const LONGEST = 2 * 60 * 60; // Sarvam takes no longer recording.
const make = (tag, props = {}, ...inside) => {
  const el = Object.assign(document.createElement(tag), props);
  el.append(...inside);
  return el;
};
const button = (text, onclick, className = 'key') => make('button', { type: 'button', textContent: text, className, onclick });
const day = (at) => new Date(at).toLocaleString('en-IN', { day: 'numeric', month: 'short', hour: 'numeric', minute: '2-digit' });
export const nameOf = (at) => `Meeting, ${day(at)}`;

// ---------------------------------------------------------------- one meeting that the app has

/** `arrived(state)` puts a finished meeting in a chat and resolves when it is safe there. */
export function recording(panel, arrived) {
  let now = { state: 'idle', problem: '' };
  let open = false;
  let error = '';
  let clock;

  const act = async (what, more = {}) => {
    error = '';
    try {
      return await ask('meeting', { do: what, ...more });
    } catch (problem) {
      error = plain(problem);
      draw();
    }
  };

  const file = make('input', { type: 'file', accept: 'audio/*,video/mp4,video/webm,.m4a,.mp3,.wav,.ogg,.opus,.flac,.aac,.amr,.wma,.webm', hidden: true });
  file.onchange = async () => {
    const [chosen] = file.files;
    file.value = ''; // The same file can be chosen again.
    if (!chosen) return;
    now = { state: 'reading' };
    draw();
    try {
      if (chosen.size > LARGEST) throw new Error('This file is larger than 500 MB. Choose only its sound, for example as MP3.');
      if (await lengthOf(chosen) > LONGEST) throw new Error('This recording is longer than two hours. Sarvam takes no longer one. Split it first.');
      await upload('meeting_file', await toWav(chosen));
    } catch (problem) {
      now = { state: 'idle' };
      error = plain(problem);
      draw();
    }
  };

  const views = {
    idle: () => [
      make('p', {}, make('strong', { textContent: 'Write down a meeting' })),
      make('p', { textContent: 'Tell everyone first that you record. The sound goes to Sarvam, which writes it down with a label for each voice. Then Dost deletes the recording. With headphones, only your own voice is in it.' }),
      make('div', {}, button('Start recording', () => act('start'), 'key go'), button('Choose a recording', () => file.click()), button('Close', () => show(false), 'plain')),
    ],
    opening: () => [make('p', { textContent: 'The microphone opens…' }), make('div', {}, button('Cancel', () => act('delete')))],
    recording: () => [
      make('p', { className: 'on' }, 'Recording ', make('time', { textContent: time((Date.now() - now.at) / 1000) })),
      make('p', { textContent: 'You can close this window. The recording goes on until you stop it here or in the small window at the top of the screen.' }),
      make('div', {}, button('Stop and write it down', () => act('stop'), 'key go'), sure('Delete', () => act('delete'))),
    ],
    reading: () => [make('p', { textContent: 'Dost reads the file. A long one needs a moment.' })],
    writing: () => [make('p', { textContent: 'Sarvam writes down the meeting. An hour of talk needs some minutes. You can go on here.' }), make('div', {}, button('Cancel and delete', () => act('delete')))],
    failed: () => [
      make('p', {}, make('strong', { textContent: now.at ? `${nameOf(now.at)}: no transcript yet` : 'No transcript yet' })),
      make('p', { className: 'problem', textContent: now.problem }),
      make('p', { textContent: 'The recording is still on this computer.' }),
      make('div', {}, button('Try again', () => act('again'), 'key go'), sure('Delete the recording', () => act('delete'))),
    ],
    ready: () => [make('p', { textContent: 'The transcript is here.' })],
  };

  /** Nobody deletes an hour of talk with one wrong click. */
  function sure(text, then) {
    const el = button(text, () => {
      if (el.dataset.sure) return then();
      el.dataset.sure = 'yes';
      el.textContent = 'Click again to delete';
      setTimeout(() => { delete el.dataset.sure; el.textContent = text; }, 4000);
    });
    return el;
  }

  function draw() {
    clearInterval(clock);
    const busy = now.state !== 'idle';
    panel.hidden = !open && !busy;
    panel.dataset.state = now.state;
    const problem = error || (now.state === 'idle' ? now.problem : '');
    panel.replaceChildren(file, ...views[now.state](), ...(problem ? [make('p', { className: 'problem', textContent: problem })] : []));
    const shown = panel.querySelector('time');
    if (shown) clock = setInterval(() => { shown.textContent = time((Date.now() - now.at) / 1000); }, 500);
  }

  function show(on) {
    open = on;
    error = '';
    if (!on) now.problem = '';
    draw();
  }

  let taking = '';
  follow('meeting_watch', async (state) => {
    now = state;
    if (state.problem && state.state === 'idle') open = true;
    draw();
    if (state.state !== 'ready' || taking === state.id) return;
    taking = state.id;
    try {
      await arrived(state);
      open = false;
      await act('taken', { id: state.id });
    } catch (problem) {
      taking = '';
      error = plain(problem);
      draw();
    }
  });
  draw();
  return { toggle: () => show(panel.hidden) };
}

// ---------------------------------------------------------------- the card in the chat

const loaded = new Map(); // What is on the page now, so that a new drawing does not blink.
const writing = new Set();

const voice = (thing, speaker) => thing.transcript.names?.[speaker]?.trim() || (speaker ? `Speaker ${speaker}` : 'Somebody');
/** The notes say "Speaker 2". The user sees the name that they gave to this voice. */
const named = (thing, text) => text.replace(/\bSpeaker (\d+)\b/g, (_, speaker) => voice(thing, Number(speaker)));

/** Gets the notes once. The transcript stays when they do not work. */
async function write(id, thing, changed) {
  if (writing.has(id)) return;
  writing.add(id);
  thing.problem = '';
  changed();
  try {
    thing.notes = await ask('meeting_notes', thing.transcript);
  } catch (error) {
    thing.problem = plain(error);
  }
  writing.delete(id);
  // The user can delete the chat while Gemma writes. Then nothing of the meeting comes back.
  if (await find(id).catch(() => null)) await keep(id, thing).catch(() => {});
  changed();
}

function notesText(thing) {
  const { notes, transcript } = thing;
  const at = (note) => note.lines.map((n) => time(transcript.entries[n - 1].from)).join(', ');
  const list = (title, notes, line) => (notes.length ? [`\n${title}`, ...notes.map((n) => `- ${line(n)} [${at(n)}]`)] : []);
  return named(thing, [
    notes.title, notes.summary,
    ...list('Decisions', notes.decisions, (n) => n.text),
    ...list('To do', notes.actions, (n) => `${n.text} (${n.who || 'nobody named'}${n.due ? `, ${n.due}` : ''})`),
    ...list('Open', notes.open, (n) => n.text),
  ].join('\n'));
}
const wordsText = (thing) => thing.transcript.entries.map((e) => `[${time(e.from)}] ${voice(thing, e.speaker)}: ${e.text}`).join('\n');

function copy(text) {
  const el = button('Copy', async () => {
    await navigator.clipboard.writeText(text());
    el.textContent = 'Copied';
    setTimeout(() => { el.textContent = 'Copy'; }, 1500);
  }, '');
  return el;
}

/** The meeting of one line of the chat: { id, at, seconds }. */
export function card(meeting) {
  const el = make('article', { className: 'meeting' });
  let page = 'notes';
  const jump = (n) => {
    page = 'words';
    draw();
    const line = el.querySelector(`[data-line="${n}"]`);
    line?.scrollIntoView({ block: 'center' });
    line?.classList.add('found');
  };

  function rename(thing, speaker, at) {
    const field = make('input', { className: 'field', value: thing.transcript.names?.[speaker] ?? '', maxLength: 40, placeholder: `Speaker ${speaker}` });
    field.setAttribute('aria-label', `Name of speaker ${speaker}`);
    let over = false;
    const end = (save) => {
      if (over) return;
      over = true;
      if (save) {
        thing.transcript.names = { ...thing.transcript.names, [speaker]: field.value.trim() };
        find(meeting.id).then((there) => there && keep(meeting.id, thing)).catch(() => {});
      }
      draw();
    };
    field.onkeydown = (event) => { if (event.key === 'Enter' || event.key === 'Escape') { event.preventDefault(); end(event.key === 'Enter'); } };
    field.onblur = () => end(true);
    at.replaceWith(field);
    field.focus();
  }

  const times = (thing, note) => note.lines.map((n) => {
    const go = button(time(thing.transcript.entries[n - 1].from), () => jump(n), 'time');
    go.title = 'Show this in the transcript';
    return go;
  });
  const item = (thing, note, ...more) => make('li', {}, make('span', { textContent: named(thing, note.text) }), ...more, ...(note.check ? [make('small', { textContent: 'Check this number' })] : []), ...times(thing, note));
  const part = (thing, title, notes, none, line) => [make('h4', { textContent: title }), notes.length ? make('ul', {}, ...notes.map(line)) : make('p', { className: 'none', textContent: none })];

  const pages = {
    notes(thing) {
      const { notes } = thing;
      if (!notes) {
        const again = button('Write the notes', () => write(meeting.id, thing, draw), 'key');
        return writing.has(meeting.id) ? [make('p', { className: 'none', textContent: 'Gemma writes the notes…' })] : [make('p', { className: 'problem', textContent: thing.problem || 'There are no notes yet.' }), again];
      }
      const who = (note) => make('b', { textContent: note.who ? named(thing, note.who) : 'Nobody named', className: note.who ? '' : 'none' });
      return [
        make('p', { textContent: named(thing, notes.summary) }),
        ...part(thing, 'Decisions', notes.decisions, 'Nobody decided anything.', (n) => item(thing, n)),
        ...part(thing, 'To do', notes.actions, 'Nobody has to do anything.', (n) => item(thing, n, who(n), ...(n.due ? [make('em', { textContent: n.due })] : []))),
        ...(notes.open.length ? part(thing, 'Still open', notes.open, '', (n) => item(thing, n)) : []),
      ];
    },
    words: (thing) => [make('ol', {}, ...thing.transcript.entries.map((e, i) => {
      const who = button(voice(thing, e.speaker), () => rename(thing, e.speaker, who), 'voice');
      who.disabled = !e.speaker;
      who.title = 'Give this voice a name';
      const line = make('li', {}, make('time', { textContent: time(e.from) }), who, make('span', { textContent: e.text }));
      line.dataset.line = i + 1;
      return line;
    }))],
  };

  function draw() {
    const thing = loaded.get(meeting.id);
    if (!thing) return el.replaceChildren(make('p', { className: 'none', textContent: 'This meeting is not on this computer any more.' }));
    const voices = new Set(thing.transcript.entries.map((e) => e.speaker).filter(Boolean)).size;
    const about = [meeting.seconds >= 60 ? `${Math.round(meeting.seconds / 60)} min` : `${Math.round(meeting.seconds)} s`, voices ? `${voices} ${voices === 1 ? 'voice' : 'voices'}` : '', day(meeting.at)].filter(Boolean).join(' · ');
    const tab = (key, text) => {
      const go = button(text, () => { page = key; draw(); }, '');
      go.setAttribute('aria-pressed', String(page === key));
      return go;
    };
    el.replaceChildren(
      make('header', {}, make('h3', { textContent: thing.notes?.title ? named(thing, thing.notes.title) : nameOf(meeting.at) }), make('p', { textContent: about })),
      ...(meeting.note ? [make('p', { className: 'problem', textContent: meeting.note })] : []),
      make('nav', {}, tab('notes', 'Notes'), tab('words', 'Transcript'), copy(() => (page === 'notes' && thing.notes ? notesText(thing) : wordsText(thing)))),
      make('section', { className: page }, ...pages[page](thing)),
      make('p', { className: 'none', textContent: 'Written by a model. Check names, amounts and dates before you send them to others.' }),
    );
  }

  if (loaded.has(meeting.id)) draw();
  else {
    find(meeting.id).then((thing) => {
      if (thing) loaded.set(meeting.id, thing);
      draw();
      if (thing && !thing.notes && !thing.problem) write(meeting.id, thing, draw);
    }, draw);
  }
  if (writing.has(meeting.id)) waitFor(meeting.id, () => el.isConnected && draw());
  return el;
}

/** A new drawing of the chat can come while the notes are on their way. */
function waitFor(id, then) {
  const look = setInterval(() => {
    if (writing.has(id)) return;
    clearInterval(look);
    then();
  }, 300);
}

/** For the model: the transcript with the names from the user. */
export const transcript = async (id) => (loaded.get(id) ?? await find(id))?.transcript;
