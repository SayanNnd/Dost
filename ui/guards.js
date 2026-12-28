// The switches that make Dost less careful. Each one shows its warning when the user turns it on, and is saved only after the user confirms.
// The welcome tour tells a new user about the ones that are on from the start. The words are the same as in docs/PRIVACY.md.
const WARNING = {
  fillPrivate: 'A fake form or the wrong field can expose your credentials or payment details. Check the site or app and the field before you approve.',
  useTerminals: 'Commands and changes of the system can expose files, cause data loss or make the computer unusable. Check the exact command or change and its destination.',
  screens: 'Dost can then work on your other displays too. It can send more pictures, which can cost more, and they can show other things from your screens to Sarvam. Each picture is of one display.',
  trustRequests: 'A message, charge, deletion or submission can happen without another prompt and may be impossible to undo.',
};

export function confirm(title, warning, yes = 'Turn it on') {
  const dialog = document.createElement('dialog');
  const add = (tag, text, parent = dialog) => {
    const el = document.createElement(tag);
    el.textContent = text;
    parent.append(el);
    return el;
  };
  dialog.setAttribute('aria-label', title);
  add('h2', title);
  add('p', `Warning: ${warning}`);
  const buttons = add('div', '');
  const cancel = add('button', 'Cancel', buttons);
  const accept = add('button', yes, buttons);
  cancel.className = 'key';
  accept.className = 'key go';
  document.body.append(dialog);
  dialog.showModal();
  cancel.focus();
  return new Promise((resolve) => {
    cancel.onclick = () => dialog.close();
    accept.onclick = () => dialog.close('yes');
    dialog.onclose = () => { dialog.remove(); resolve(dialog.returnValue === 'yes'); };
  });
}

/** True for the name of a switch that has a warning. */
export const isGuard = (name) => name in WARNING;

/** `save({ name: on })` must save at once. */
export function guards(settings, save) {
  for (const box of document.querySelectorAll('input[type=checkbox]')) {
    if (!isGuard(box.name)) continue;
    // Each part of the settings can have its own line for the answer.
    const note = box.closest('section')?.querySelector('.guards-note') ?? document.getElementById('guards-note');
    const say = (text) => { note.textContent = text; };
    box.checked = settings[box.name] === true;
    box.onchange = async () => {
      const on = box.checked;
      box.checked = !on;
      if (on && !(await confirm(box.closest('label').querySelector('b').textContent, WARNING[box.name]))) return;
      try {
        await save({ [box.name]: on });
        box.checked = on;
        say(on ? 'Turned on.' : 'Turned off.');
      } catch (error) {
        say(error?.message ?? String(error));
      }
    };
  }
}
