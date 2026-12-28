// "Read a paper" on the first page: the user chooses a file, checks what Dost read, and saves a reminder.
import { ask, plain, upload } from './bridge.js';

const $ = (id) => document.getElementById(id);
const MOST = 10 * 1024 * 1024;
const NOT_SURE = 'Not sure, please check.';
// Which fields each paper has, and how the page calls them. `detail` goes into the words of the reminder.
const FIELDS = {
  bill: { issuer: 'From', amount: 'To pay by the last date', amountAfter: 'After the last date', date: 'Last date', detail: 'amount' },
  visit: { issuer: 'Where', time: 'Time', date: 'Date', detail: 'time' },
  letter: { issuer: 'From', subject: 'About', date: 'The day in it', detail: 'subject' },
};

/** `saved` runs after a reminder is saved, so the list of the page follows. */
export function bill(saved) {
  const form = $('bill-form');
  const save = form.querySelector('button');
  let kind = 'bill';
  const note = (words) => { $('bill-note').textContent = words; };
  const mark = (input, words) => { input.parentElement.querySelector('small').textContent = words; };

  $('bill-choose').onclick = () => $('bill-file').click();

  // Nothing leaves this computer before the user has chosen a file.
  $('bill-file').onchange = async () => {
    const [file] = $('bill-file').files;
    $('bill-file').value = ''; // The same file can be chosen again.
    if (!file) return;
    form.hidden = true;
    if (file.size > MOST) return note('The file is larger than 10 MB. Choose a smaller one.');
    $('bill-choose').disabled = true;
    note('Sarvam is reading the paper. This takes about 10 seconds.');
    try {
      const { paper: read, form: shown, words } = await upload('read_bill', new Uint8Array(await file.arrayBuffer()));
      if (shown) {
        kind = read.kind;
        const names = FIELDS[kind];
        for (const input of form.querySelectorAll('input')) {
          const name = names[input.name];
          input.closest('label').hidden = !name;
          if (!name) continue;
          input.parentElement.querySelector('span').firstChild.data = name;
          if (input.name === 'date') continue;
          input.value = read[input.name].value;
          mark(input, read[input.name].sure ? '' : NOT_SURE);
        }
        const { date } = form.elements;
        date.value = read.date ?? '';
        const printed = read.dueDate.value && `On the paper: "${read.dueDate.value}". `;
        const unclear = read.dueDate.value && !read.date ? 'Which date is that? Please choose it. ' : '';
        mark(date, `${printed}${unclear}${read.dueDate.sure && read.date ? '' : NOT_SURE}`);
        save.disabled = false;
      }
      form.hidden = !shown;
      note(shown ? `${words} Check the values, then you can save a reminder.` : words);
    } catch (error) {
      note(plain(error));
    } finally {
      $('bill-choose').disabled = false;
    }
  };

  // What the user writes is theirs, so the doubt goes away.
  form.oninput = (event) => {
    mark(event.target, '');
    save.disabled = false;
  };

  form.onsubmit = async (event) => {
    event.preventDefault();
    const { issuer, date } = form.elements;
    save.disabled = true;
    try {
      const task = await ask('save_reminder', { kind, issuer: issuer.value, detail: form.elements[FIELDS[kind].detail].value, date: date.value });
      const when = new Date(task.at).toLocaleString('en-IN', { weekday: 'short', day: 'numeric', month: 'short', hour: 'numeric', minute: '2-digit' });
      note(`Saved. Dost reminds you on ${when}. It only reminds you, and pays nothing.`);
      saved();
    } catch (error) {
      save.disabled = false;
      note(plain(error));
    }
  };
}
