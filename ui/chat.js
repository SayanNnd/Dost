// The chat page. The chats stay in the storage of this window, on this computer.
import { ask, converse, place, plain, send } from './bridge.js';
import { greeting } from './greetings.js';
import { markdown } from './markdown.js';
import { card, nameOf, recording, transcript } from './meeting.js';
import { TYPES, dataUrl, prepare } from './pictures.js';
import { settings } from './settings.js';
import { cookie } from './shape.js';
import { find, keep, sweep } from './store.js';

const KEY = 'chats';
const KEEP = 50;
const IDEAS = ['Aaj raat dinner mein kya banau?', 'Write a leave mail to my professor', 'Explain UPI AutoPay simply', 'बारिश पर एक छोटी कविता'];
const $ = (id) => document.getElementById(id);
const make = (tag, props = {}, ...inside) => {
  const el = Object.assign(document.createElement(tag), props);
  el.append(...inside);
  return el;
};

function load() {
  try {
    return JSON.parse(localStorage.getItem(KEY)) ?? [];
  } catch {
    return [];
  }
}

/** A chat is { id, title, lines, dropped }. A line is { id, at, role, content }, and `task` when it was for the computer and not for the chat.
 *  `image` is { id, name } and `meeting` is { id, at, seconds }: the picture and the transcript themselves are in store.js.
 *  `left` is 'picture' or 'meeting' when that stayed on another device. `dropped` has the lines that the user took away. */
export function chat(birds, draft) {
  const mascot = { state: (name) => birds.forEach((b) => b.state(name)) };
  let chats = load();
  const fresh = () => ({ id: crypto.randomUUID(), title: '', lines: [], dropped: [] });
  // The chats from before the sync have no numbers.
  for (const c of chats) {
    c.dropped ??= [];
    c.lines.forEach((l, i) => { l.id ??= crypto.randomUUID(); l.at ??= Date.now() - 1000 * (c.lines.length - i); });
  }
  let now = fresh();
  let greeted = 0;
  let busy = null; // The answer that arrives now.
  let attached = null; // The picture that goes with the next message.
  let coming = ''; // The meeting that goes into a chat now.
  const shown = new Map(); // The address of each picture on this page.
  const box = $('message');
  const area = $('talk-area');

  function save() {
    const last = now.lines.length ? [now] : [];
    chats = [...last, ...chats.filter((c) => c.id !== now.id)].slice(0, KEEP);
    localStorage.setItem(KEY, JSON.stringify(chats));
    clean();
    share();
  }

  /** The clocks of two devices differ. A new line still comes after the last one. */
  const add = (to, line) => {
    const made = { id: crypto.randomUUID(), at: Math.max(Date.now(), (to.lines.at(-1)?.at ?? 0) + 1), ...line };
    to.lines.push(made);
    return made;
  };

  // ---------------------------------------------------------------- the other devices

  let linked = false;
  const sent = new Map(); // What the other devices have of each chat.
  /** The words of a chat, without its pictures and meetings, and without errors and an answer that still comes. */
  const body = (c) => ({
    title: c.title,
    dropped: c.dropped,
    lines: c.lines.filter((l) => !l.error && l !== busy).map(({ id, at, role, content, task, image, meeting: talk, left }) => {
      const stays = left ?? (image ? 'picture' : talk ? 'meeting' : undefined);
      return { id, at, role, content, ...(task && { task }), ...(stays && { left: stays }) };
    }),
  });

  function share() {
    if (!linked) return;
    const news = chats.map((c) => ({ id: c.id, body: body(c) })).filter((c) => c.body.lines.length && sent.get(c.id) !== JSON.stringify(c.body));
    if (!news.length) return;
    for (const c of news) sent.set(c.id, JSON.stringify(c.body));
    // Without an answer the next change tries it again.
    ask('sync', { do: 'chats', chats: news }).catch((error) => { sent.clear(); console.warn('sync', plain(error)); });
  }

  function forget(what) {
    if (linked) ask('sync', what).catch((error) => note(plain(error)));
  }

  /** The answer that still comes ends, and nothing saves its chat again. For a chat that goes away. */
  function cut() {
    if (!busy) return;
    send('chat-stop');
    busy = null;
    mascot.state('idle');
  }

  /** Chats that changed on another device. They are the whole truth, but for lines that did not go out yet. */
  function heard(on, news) {
    if (on !== linked) sent.clear();
    linked = on;
    const open = now;
    let changed = false;
    for (const { id, gone, body: theirs } of news) {
      let mine = [now, ...chats].find((c) => c.id === id);
      if (gone) {
        chats = chats.filter((c) => c.id !== id);
        sent.delete(id);
        if (mine && mine === now) { cut(); now = fresh(); changed = 'gone'; }
        continue;
      }
      if (!mine) chats.push(mine = { id, title: '', lines: [], dropped: [] });
      const own = new Map(mine.lines.map((l) => [l.id, l]));
      const theirIds = new Set(theirs.lines.map((l) => l.id));
      const dropped = new Set([...theirs.dropped, ...mine.dropped]);
      const lines = [...theirs.lines.map((l) => {
        const old = own.get(l.id);
        if (!old) return l;
        // The picture is still here, so nothing is missing.
        return old === busy ? old : Object.assign(old, { ...l, ...((old.image || old.meeting) && { left: undefined }) });
      }), ...mine.lines.filter((l) => !theirIds.has(l.id))].filter((l) => !dropped.has(l.id));
      lines.sort((a, b) => a.at - b.at || (a.id < b.id ? -1 : 1));
      Object.assign(mine, { title: theirs.title, lines, dropped: [...dropped] });
      sent.set(id, JSON.stringify(theirs));
      changed ||= mine === now;
    }
    if (news.length) {
      const last = (c) => c.lines.at(-1)?.at ?? 0;
      chats = chats.sort((a, b) => last(b) - last(a)).slice(0, KEEP);
      localStorage.setItem(KEY, JSON.stringify(chats));
      clean();
      const cleared = news.filter((c) => c.gone).map((c) => c.id);
      if (cleared.length) ask('sync', { do: 'cleared', ids: cleared }).catch((error) => console.warn('sync', plain(error)));
      if (changed === 'gone') {
        go();
        note(on ? 'You deleted this chat on another device.' : 'This chat was from another device, and it is not linked any more.');
      } else {
        const follow = changed && open === now && atEnd();
        render();
        if (follow) toEnd();
      }
    }
    share();
  }

  /** A picture goes away with the last chat that has it. */
  function clean() {
    const used = (id) => id === attached?.id || id === coming || [now, ...chats].some((c) => c.lines.some((l) => l.image?.id === id || l.meeting?.id === id));
    for (const [id, url] of shown) if (!used(id)) { URL.revokeObjectURL(url); shown.delete(id); }
    sweep(used).catch(() => {});
  }

  // ---------------------------------------------------------------- pictures

  const address = (id, blob) => {
    if (!shown.has(id)) shown.set(id, URL.createObjectURL(blob));
    return shown.get(id);
  };

  function picture({ id, name }) {
    const open = make('button', { type: 'button', className: 'picture', title: name });
    open.setAttribute('aria-label', `Picture: ${name}`);
    const show = (url) => open.replaceChildren(make('img', { src: url, alt: '' }));
    if (shown.has(id)) show(shown.get(id));
    else find(id).then((blob) => { if (blob) show(address(id, blob)); else open.textContent = 'This picture is not here any more.'; }, () => { open.textContent = 'This picture cannot be opened.'; });
    open.onclick = () => open.classList.toggle('large');
    return open;
  }

  function attach(image) {
    attached = image;
    $('attached').hidden = !image;
    $('picture').value = '';
    if (!image) return clean();
    $('attached').querySelector('img').src = address(image.id, image.blob);
    $('attached').querySelector('span').textContent = image.name;
  }

  const does = () => document.querySelector('[name=way]:checked').value === 'do';
  const note = (text = '') => { $('way-note').textContent = text || (does() ? `Dost does this on your ${place.device} and asks before it sends or buys.` : ''); };

  async function take(file) {
    if (does()) return note('A task cannot take a picture. Choose Chat to ask about one.');
    if (settings.pictures === false) return note('Pictures are off. Turn on “Seeing the screen” in Settings.');
    note();
    try {
      attach(await prepare(file));
      box.focus();
    } catch (error) {
      note(plain(error));
    }
  }

  /** What goes to the model: the words, and the picture or the meeting of each message that has one. */
  async function outgoing({ role, content, image, meeting, left }) {
    if (meeting) {
      const words = await transcript(meeting.id).catch(() => null);
      return words ? { role, content, meeting: words } : { role, content: '(A meeting was here. It is not on this computer any more, so nobody can read it.)' };
    }
    if (left) return { role, content: `(A ${left} was here. It is on another device of the user, so nobody can see it here.)\n${content}`.trim() };
    if (!image) return { role, content };
    const blob = await find(image.id).catch(() => null);
    if (!blob) return { role, content: `(The picture of this message is not on this computer any more, so nobody can see it.)\n${content}` };
    return { role, content, image: await dataUrl(blob) };
  }

  // ---------------------------------------------------------------- drawing

  /** For another try. The line goes away on all devices. */
  function drop(line) {
    now.lines = now.lines.filter((l) => l !== line);
    if (!line.error) now.dropped.push(line.id);
  }

  function actions(line) {
    const copy = make('button', { type: 'button', textContent: 'Copy' });
    copy.onclick = async () => {
      await navigator.clipboard.writeText(line.content);
      copy.textContent = 'Copied';
      setTimeout(() => { copy.textContent = 'Copy'; }, 1500);
    };
    const row = make('div', { className: 'actions' }, copy);
    // The chat cannot post. Its words can become a draft on the Work page, and there the user decides.
    if (!place.touch && now.lines.some((l) => l.role === 'user' && /linked\s?-?in|लिंक्ड/i.test(l.content))) row.append(make('button', { type: 'button', textContent: 'Use as LinkedIn draft', onclick: () => draft(line.content.replaceAll('**', '')) }));
    if (line === now.lines.at(-1)) {
      const again = make('button', { type: 'button', textContent: 'Try again' });
      again.onclick = () => { drop(line); answer(); };
      row.append(again);
    }
    return row;
  }

  /** Three dots until the first word, and then one dot that runs after the text. */
  function wait(el, line) {
    if (!line.content) {
      const dots = make('span', { className: 'dots' }, make('i'), make('i'), make('i'));
      dots.setAttribute('role', 'status');
      dots.setAttribute('aria-label', 'Thinking');
      return el.append(dots);
    }
    let last = el.lastElementChild;
    while (last?.lastElementChild && ['UL', 'OL', 'LI', 'PRE'].includes(last.tagName) && !last.lastElementChild.matches('strong, em, a, br')) last = last.lastElementChild;
    last?.append(make('i', { className: 'tail' }));
  }

  function draw(line) {
    if (line.meeting) return card(line.meeting);
    const el = make('div', { className: line.error ? 'problem' : line.role });
    if (line.role === 'user' || line.error || line.task) el.textContent = line.content;
    else el.append(...markdown(line.content));
    if (line.image) el.prepend(picture(line.image));
    if (line.left) el.prepend(make('small', { className: 'left', textContent: `The ${line.left} is on your other device.` }));
    if (line === busy) wait(el, line);
    if (line.error && now.lines.at(-1) === line) {
      const again = make('button', { type: 'button', textContent: 'Try again' });
      again.onclick = () => { drop(line); answer(); };
      el.append(again);
    } else if (line.role === 'assistant' && !line.task && line !== busy) {
      el.append(actions(line));
    }
    return el;
  }

  function render() {
    document.body.classList.toggle('talking', now.lines.length > 0);
    $('lines').replaceChildren(...now.lines.map(draw));
    $('lines').setAttribute('aria-busy', String(Boolean(busy)));
    $('send').setAttribute('aria-label', busy ? 'Stop' : 'Send');
    $('composer').classList.toggle('busy', Boolean(busy));
    $('chats').replaceChildren(...chats.map((c) => {
      const open = make('button', { type: 'button', className: 'open', textContent: c.title });
      if (c.id === now.id) open.setAttribute('aria-current', 'true');
      open.onclick = () => { go(c); location.hash = 'chat'; };
      const remove = make('button', { type: 'button', className: 'remove', textContent: '×' });
      remove.setAttribute('aria-label', `Delete: ${c.title}`);
      remove.onclick = () => {
        const open = c.id === now.id;
        if (open) { cut(); now = fresh(); }
        chats = chats.filter((x) => x.id !== c.id);
        forget({ do: 'forget', ids: [c.id] });
        if (open) go(); else { save(); render(); }
      };
      return make('li', {}, open, remove);
    }));
    $('forget').hidden = !chats.length;
  }

  const atEnd = () => area.scrollHeight - area.scrollTop - area.clientHeight < 60;
  const toEnd = () => { area.scrollTop = area.scrollHeight; };

  function greet() {
    greeted = Date.now();
    const { lines, idea } = greeting(new Date(), settings.language);
    const title = document.querySelector('#empty h1');
    // The space is for a screen reader and for a search: each line is a block.
    title.replaceChildren(...lines.flatMap((line, i) => [i ? ' ' : '', make('span', { textContent: line })]));
    title.style.setProperty('--letters', Math.max(...lines.map((line) => line.length)) + lines.length - 1);
    $('ideas').replaceChildren(...[idea, ...IDEAS].filter(Boolean).slice(0, 4).map((text) => {
      const button = make('button', { type: 'button', textContent: text });
      button.onclick = () => { box.value = text; submit(); };
      return button;
    }));
  }

  /** On a phone the cursor would open the keyboard, so the user taps the field. */
  function ready() {
    if (!place.touch) box.focus();
  }

  function go(to = fresh()) {
    stop();
    attach(null); // It was for the other chat.
    now = to;
    save();
    render();
    if (!now.lines.length) greet();
    toEnd();
    ready();
  }

  // ---------------------------------------------------------------- talking

  function stop() {
    if (!busy) return;
    send('chat-stop');
    end(busy);
  }

  function end(line) {
    if (busy !== line) return;
    busy = null;
    mascot.state('idle');
    if (!line.content) now.lines = now.lines.filter((l) => l !== line);
    save();
    render();
  }

  // ---------------------------------------------------------------- meetings

  /** A finished meeting goes to the chat in which the user is, when that has a place for it, and otherwise to a new one. */
  async function arrived({ id, at, seconds, problem, transcript: words }) {
    coming = id;
    await keep(id, { transcript: words, notes: null });
    const line = { role: 'user', content: '', meeting: { id, at, seconds, ...(problem && { note: problem }) } };
    if (busy || now.lines.length) {
      const other = { ...fresh(), title: nameOf(at) };
      add(other, line);
      chats = [other, ...chats];
      coming = ''; // The line has it now. When the user deletes this chat, the transcript goes too.
      save();
      render();
      note(`“${nameOf(at)}” is in the list of chats.`);
      return;
    }
    now.title = nameOf(at);
    add(now, line);
    coming = '';
    save();
    render();
    toEnd();
    note('Ask about the meeting, or read its notes.');
  }
  const meeting = recording($('meeting'), arrived);
  $('record').onclick = meeting.toggle;

  async function answer() {
    const mine = now;
    const said = mine.lines.filter((l) => !l.error && !l.task);
    const line = busy = add(mine, { role: 'assistant', content: '' });
    mascot.state('thinking');
    render();
    toEnd();
    try {
      const lines = await Promise.all(said.map(outgoing));
      if (busy !== line) return; // The user stopped it before it began.
      await converse(lines, (words) => {
        // The last pieces can come after the end of the call.
        if (now !== mine || !mine.lines.includes(line)) return;
        const follow = atEnd();
        if (!line.content) mascot.state('speaking');
        line.content += words;
        $('lines').children[mine.lines.indexOf(line)]?.replaceWith(draw(line));
        if (follow) toEnd();
        if (busy !== line) save();
      });
    } catch (error) {
      if (busy !== line) return;
      add(mine, { role: 'assistant', content: plain(error), error: true });
    }
    end(line);
  }

  async function submit() {
    if (busy) return stop();
    const text = box.value.trim();
    const image = does() ? null : attached;
    if (!text && !image) return;
    if (image) {
      try {
        await keep(image.id, image.blob);
      } catch {
        return note('This picture cannot be saved, so Dost did not send it. The disk may be full.');
      }
      if (attached !== image) return; // Removed in that moment.
    }
    box.value = '';
    fit();
    now.title ||= (text || image.name).slice(0, 60);
    if (does()) {
      add(now, { role: 'user', content: text, task: true });
      add(now, { role: 'assistant', content: `On it. Watch the bird ${place.bird}.`, task: true });
      save();
      render();
      toEnd();
      try {
        await ask('do_task', text);
      } catch (error) {
        add(now, { role: 'assistant', content: plain(error), error: true });
        render();
      }
      return;
    }
    now.lines = now.lines.filter((l) => !l.error);
    add(now, { role: 'user', content: text, ...(image && { image: { id: image.id, name: image.name } }) });
    save();
    if (image) attach(null);
    answer();
  }

  function fit() {
    box.style.height = 'auto';
    box.style.height = `${Math.min(box.scrollHeight, 180)}px`;
  }
  box.oninput = fit;
  box.onkeydown = (event) => {
    if (event.key !== 'Enter' || event.shiftKey || event.isComposing) return;
    event.preventDefault();
    if (!busy) submit();
  };
  // A copied table has a text and a picture of it. The text is what the user wants then.
  box.onpaste = (event) => {
    const file = [...event.clipboardData.files].find((f) => TYPES.includes(f.type));
    if (!file || event.clipboardData.getData('text/plain')) return;
    event.preventDefault();
    take(file);
  };
  $('attach').onclick = () => (settings.pictures === false ? take() : $('picture').click());
  $('picture').onchange = () => { if ($('picture').files[0]) take($('picture').files[0]); };
  $('attached').querySelector('button').onclick = () => { attach(null); note(); box.focus(); };
  $('composer').onsubmit = (event) => { event.preventDefault(); submit(); };
  $('new-chat').onclick = () => { go(); location.hash = 'chat'; };
  $('forget').onclick = () => {
    if ($('forget').dataset.sure) {
      cut();
      chats = [];
      now = fresh();
      forget({ do: 'forget-all' });
      go();
    }
    $('forget').dataset.sure = $('forget').dataset.sure ? '' : 'yes';
    $('forget').textContent = $('forget').dataset.sure ? 'Click again to delete all' : 'Delete all chats';
  };
  for (const way of document.querySelectorAll('[name=way]')) {
    way.onchange = () => {
      note();
      $('composer').classList.toggle('does', does());
      box.placeholder = does() ? place.example : 'Ask anything, in any language';
    };
  }
  $('seat').prepend(cookie(10, 0.06));
  render();
  greet();
  return {
    heard,
    show() {
      // The hour and the day go on while the window is open.
      if (!now.lines.length && Date.now() - greeted > 30 * 60_000) greet();
      ready();
    },
  };
}
