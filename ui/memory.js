// What Dost remembers: a switch, and a list that the user can read, change and delete. The list stays on this computer.
import { confirm } from './guards.js';

const KIND = { preference: 'Preference', correction: 'Correction', workflow: 'A way that worked', lesson: 'A lesson' };

/** `change(null)` gives the list, and `change({ edit | remove | clear })` changes it. `save({ memory: on })` must save at once. */
export async function memory(settings, save, change) {
  const $ = (id) => document.getElementById(id);
  const box = $('memory-on');
  const say = (text) => { $('memory-note').textContent = text; };
  const attempt = async (work, done) => {
    try {
      await work();
      say(done);
    } catch (error) {
      say(error?.message ?? String(error));
    }
  };

  function row(memo) {
    const line = document.createElement('div');
    const about = document.createElement('small');
    const text = document.createElement('textarea');
    const remove = document.createElement('button');
    line.className = 'memo';
    about.textContent = [KIND[memo.kind], memo.scope && `for: ${memo.scope}`, memo.times && `done ${memo.times === 1 ? 'one time' : `${memo.times} times`}`, memo.source && `you said: “${memo.source}”`, memo.fails >= 2 && 'stopped working, so Dost does not use it']
      .filter(Boolean).join(' · ');
    text.className = 'field';
    text.rows = 2;
    text.value = memo.text;
    text.setAttribute('aria-label', about.textContent);
    text.onkeydown = (event) => {
      if (event.key === 'Enter' && !event.isComposing) {
        event.preventDefault();
        text.blur();
      }
    };
    text.onchange = () => attempt(async () => show(await change({ edit: memo.id, text: text.value })), 'Changed.');
    remove.type = 'button';
    remove.className = 'key';
    remove.textContent = 'Delete';
    remove.onclick = () => attempt(async () => show(await change({ remove: memo.id })), 'Deleted.');
    line.append(about, text, remove);
    return line;
  }

  function show(list) {
    $('memory-list').replaceChildren(...list.map(row));
    $('memory-clear').hidden = !list.length;
  }

  box.checked = settings.memory !== false;
  box.onchange = () => attempt(() => save({ memory: box.checked }), box.checked ? 'Turned on.' : 'Turned off. The list stays until you delete it.');
  $('memory-clear').onclick = async () => {
    if (await confirm('Delete everything that Dost remembers?', 'This cannot be undone.', 'Delete')) await attempt(async () => show(await change({ clear: true })), 'Deleted.');
  };
  const load = async () => {
    // A change that the user writes now must not disappear.
    if (!$('memory-list').contains(document.activeElement)) show(await change(null));
  };
  addEventListener('focus', () => load().catch(() => {}));
  await load().catch((error) => say(error?.message ?? String(error)));
}
