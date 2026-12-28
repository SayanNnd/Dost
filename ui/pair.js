// Two bills side by side: the user chooses both files, checks what Dost read, and gets a short text to copy. Nothing here goes to anybody.
import { ask, plain, upload } from './bridge.js';

const $ = (id) => document.getElementById(id);
const MOST = 10 * 1024 * 1024;
const FIELDS = [['issuer', 'From', 'text'], ['month', 'Month', 'month'], ['amount', 'Amount', 'text'], ['date', 'Last date', 'date']];

export function pair() {
  const [form, result] = [$('pair-form'), $('pair-result')];
  const note = (words) => { $('pair-note').textContent = words; };
  const make = (tag, props = {}, ...inside) => {
    const el = Object.assign(document.createElement(tag), props);
    el.append(...inside);
    return el;
  };

  /** The values of one bill. A value that Dost is not sure of says so, and the user can correct it. */
  const row = (file, paper) => {
    const sure = { issuer: paper.issuer.sure, month: paper.period.sure && paper.month, amount: paper.amount.sure, date: paper.dueDate.sure && paper.date };
    const value = { issuer: paper.issuer.value, month: paper.month ?? '', amount: paper.amount.value, date: paper.date ?? '' };
    return make('fieldset', {}, make('legend', { textContent: file.name }), ...FIELDS.map(([name, label, type]) => {
      const doubt = make('small', { textContent: sure[name] ? '' : 'Not sure, please check.' });
      const input = make('input', { className: 'field', name, type, value: value[name], maxLength: 80, autocomplete: 'off', oninput: () => { doubt.textContent = ''; } });
      return make('label', {}, make('span', {}, label, doubt), ' ', input);
    }));
  };

  const compare = async (anyway) => {
    const bills = [...$('pair-rows').children].map((part) => Object.fromEntries(FIELDS.map(([name]) => [name, part.querySelector(`[name=${name}]`).value])));
    result.hidden = $('pair-anyway').hidden = true;
    try {
      const { question, mayGoOn, draft } = await ask('compare_bills', { bills, anyway });
      note(question || 'Check the text and change it as you like. It stays here until you copy it.');
      $('pair-anyway').hidden = !mayGoOn;
      result.hidden = !draft;
      result.querySelector('textarea').value = draft;
    } catch (error) {
      note(plain(error));
    }
  };

  $('pair-choose').onclick = () => $('pair-file').click();

  // Nothing leaves this computer before the user has chosen the files.
  $('pair-file').onchange = async () => {
    const files = [...$('pair-file').files];
    $('pair-file').value = ''; // The same files can be chosen again.
    if (!files.length) return;
    form.hidden = result.hidden = $('pair-anyway').hidden = true;
    if (files.length !== 2) return note('Choose two files at once: the bill of this month and the one before.');
    if (files.some((file) => file.size > MOST)) return note('A file is larger than 10 MB. Choose a smaller one.');
    $('pair-choose').disabled = true;
    note('Sarvam is reading both bills. This takes about 10 seconds.');
    try {
      const papers = await Promise.all(files.map(async (file) => upload('bill_values', new Uint8Array(await file.arrayBuffer()))));
      const other = papers.findIndex((paper) => paper.kind !== 'bill');
      if (other >= 0) return note(`"${files[other].name}" does not look like a bill, or it is not readable. Choose both files again.`);
      $('pair-rows').replaceChildren(...papers.map((paper, i) => row(files[i], paper)));
      form.hidden = false;
      note(papers.some((paper) => paper.partial) ? 'Sarvam read only a part of a file. Check the values, then compare.' : 'Check the values, then compare.');
    } catch (error) {
      note(plain(error));
    } finally {
      $('pair-choose').disabled = false;
    }
  };

  form.onsubmit = (event) => {
    event.preventDefault();
    compare(false);
  };
  $('pair-anyway').onclick = () => compare(true);
  result.querySelector('button').onclick = async () => {
    await navigator.clipboard.writeText(result.querySelector('textarea').value);
    note('Copied.');
  };
}
