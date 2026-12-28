// "Turn a recording into a note": the user chooses a file, says that it may go to Sarvam, checks the note, and copies it.
// The text stays on this page. It never goes to the part of Dost that does tasks, so nothing in it can start one.
import { lengthOf, time } from './audio/recorder.js';
import { place, plain, upload } from './bridge.js';

const $ = (id) => document.getElementById(id);
const MOST = (place.touch ? 20 : 50) * 1024 * 1024; // The phone passes a file on as text, which needs more memory.
const LONGEST = 60 * 60; // Sarvam takes no longer recording.
const RUPEES = 0.5; // For one minute.

export function recording() {
  const [choose, may, result] = [$('recording-choose'), $('recording-ask'), $('recording-result')];
  const [send, cancel] = may.querySelectorAll('button');
  const text = result.querySelector('textarea');
  const note = (words) => { $('recording-note').textContent = words; };
  let file;

  choose.onclick = () => $('recording-file').click();

  $('recording-file').onchange = async () => {
    [file] = $('recording-file').files;
    $('recording-file').value = ''; // The same file can be chosen again.
    if (!file) return;
    may.hidden = true;
    if (file.size > MOST) return note(`The recording is larger than ${MOST / 1024 / 1024} MB. Choose it as MP3 or M4A, or a shorter one.`);
    const seconds = await lengthOf(file);
    if (seconds > LONGEST) return note('This recording is longer than one hour. Sarvam takes no longer one. Split it first.');
    const price = seconds ? `${time(seconds)} long, about ₹${Math.max(0.01, (seconds / 60) * RUPEES).toFixed(2)}` : 'I do not know its length';
    note(`"${file.name}": ${price}. The sound goes to Sarvam, which writes it down. Dost keeps no copy and deletes it at Sarvam when the note is here. Did everyone in it agree?`);
    may.hidden = false;
    send.focus();
  };

  cancel.onclick = () => {
    file = null;
    may.hidden = true;
    note('');
  };

  send.onclick = async () => {
    may.hidden = result.hidden = true;
    choose.disabled = true;
    note('Sarvam writes the note. An hour of talk needs some minutes. Keep this window open.');
    try {
      show(await upload('read_recording', new Uint8Array(await file.arrayBuffer())));
    } catch (error) {
      note(plain(error));
    } finally {
      choose.disabled = false;
    }
  };

  /** Selects these words in the note, as the user has it now. */
  const find = (words) => {
    const at = text.value.indexOf(words);
    text.focus();
    if (at < 0) return note(`"${words}" is not in the note any more.`);
    text.setSelectionRange(at, at + words.length);
  };

  const show = ({ text: words, heard, finished, check, leftOut }) => {
    text.value = words;
    result.querySelector('details p').textContent = heard;
    result.querySelector('details').hidden = !finished;
    $('recording-check').hidden = !check.length && !leftOut.length;
    $('recording-check').querySelector('ul').replaceChildren(...check.map((one) => {
      const chip = Object.assign(document.createElement('button'), { type: 'button', className: 'key', textContent: one.words, onclick: () => find(one.words) });
      if (!one.heard) chip.append(Object.assign(document.createElement('small'), { textContent: 'listen again' }));
      const item = document.createElement('li');
      item.append(chip);
      return item;
    }));
    $('recording-check').querySelector('.left').textContent = leftOut.length ? `Said, but not in the note: ${leftOut.join(', ')}. The speaker may have corrected it.` : '';
    note(finished ? 'The note is here. You can change it.' : 'Sarvam could not clean this one up. These are the words as it heard them.');
    result.hidden = false;
  };

  result.querySelector('.go').onclick = async () => {
    await navigator.clipboard.writeText(text.value);
    note('Copied.');
  };
}
