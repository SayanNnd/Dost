// "Set up for Maa or Papa": a family member fills three short pages one time, and the fourth one has the step in the settings of Android.
// After that the user needs no key and no settings. Pages.kt adds this file after phone.js.
(() => {
  const $ = (id) => document.getElementById(id);
  const make = (html) => {
    const box = document.createElement('template');
    box.innerHTML = html;
    return box.content.firstElementChild;
  };
  const ask = (name, value = null) => window.__TAURI__.core.invoke(name, { value });

  const shot = (title, rows, words) => `<figure><span class="shot" aria-hidden="true"><b>${title}</b>${rows}</span><figcaption>${words}</figcaption></figure>`;
  const dialog = make(`<dialog id="family" aria-labelledby="family-title"><form novalidate>
    <section><h2 id="family-title">Set up for Maa or Papa</h2>
      <p>Four short pages, one time. After this, the phone shows one large button.</p>
      <label>What Dost calls them <input id="family-name" class="field" maxlength="40" autocomplete="off"></label>
      <label>Sarvam API key <input id="family-key" class="field" type="password" autocomplete="off"></label>
      <p id="family-key-note">Make one at <a href="https://indus.sarvam.ai/key-management" target="_blank" rel="noreferrer">Indus by Sarvam</a>. This phone keeps it encrypted and sends it only to Sarvam.</p></section>
    <section><h2>Language and letters</h2>
      <label>They speak <select id="family-language" class="field"></select></label>
      <fieldset aria-label="The letters on the buttons"><p>The letters on the buttons</p>
        <label><input type="radio" name="family-size" value="medium" checked> <span>Large</span></label>
        <label><input type="radio" name="family-size" value="large"> <span class="larger">Very large</span></label></fieldset></section>
    <section><h2>Someone they trust</h2>
      <p>Ask them who this should be. Dost shows a button to call this person before a risky step. It never calls or writes by itself. They can remove the person at any time. You can also leave this empty.</p>
      <label>Name <input id="family-person" class="field" maxlength="40" autocomplete="off"></label>
      <label>Phone number <input id="family-number" class="field" type="tel" maxlength="20" autocomplete="off"></label>
      <label class="check"><input id="family-missed" type="checkbox"> <span>Offer to call this person after a missed reminder</span></label></section>
    <section><h2>Let Dost use the apps</h2>
      <p>Only you can turn this on. Dost says these steps aloud while you do them.</p>
      ${shot('Accessibility', '<i>Vision</i><i class="here">Installed apps ›</i>', '1. Tap "Installed apps" or "Downloaded apps".')}
      ${shot('Installed apps', '<i class="here">Dost ›</i><i>Other app</i>', '2. Tap "Dost".')}
      ${shot('Dost', '<i class="here">Use Dost <u></u></i><i class="here">Allow</i>', '3. Turn on the switch, then tap "Allow". Then come back here.')}
      <p class="hands-state" role="status"></p>
      <button id="family-hands" class="key go" type="button">Open the settings</button>
      <button id="family-mic" class="key" type="button">Allow the microphone</button></section>
    <section><h2>Ready</h2>
      <p>Give the phone back, and try these together:</p>
      <ul><li>"Ravi ko phone lagao"</li><li>"Yeh sach hai kya?", over a message</li><li>"Phir se bolo", or "dheere bolo"</li><li>"Ghar wapas"</li></ul>
      <p>The link "Settings, for the family" on the first page brings you back to the settings.</p></section>
    <p id="family-note" role="alert"></p>
    <footer><button id="family-back" class="key" type="button">Back</button><button id="family-next" class="key go" type="submit">Next</button></footer>
    </form></dialog>`);
  document.body.append(dialog);

  $('family-hands').before(document.querySelector('#apps details').cloneNode(true)); // "Restricted setting": phone.js.
  dialog.oninput = () => say('');

  const pages = [...dialog.querySelectorAll('section')];
  const [KEY, , PERSON, , READY] = pages.keys();
  let at = 0;
  let hasKey = false;
  const say = (words) => { $('family-note').textContent = words; };
  const show = (page) => {
    at = page;
    pages.forEach((part, i) => { part.hidden = i !== at; });
    $('family-back').hidden = at === 0 || at === READY;
    $('family-next').textContent = at === READY ? 'Finish' : 'Next';
    dialog.scrollTop = 0;
    say('');
  };

  const open = async () => {
    const now = await ask('settings');
    hasKey = now.hasKey;
    $('family-name').value = now.userName ?? '';
    $('family-key').placeholder = hasKey ? 'There is a key already' : 'Paste the key';
    $('family-language').replaceChildren(...(now.languages ?? []).map(([code, name]) => new Option(name, code)));
    $('family-language').value = now.language;
    dialog.querySelector(`[name=family-size][value=${now.size === 'large' ? 'large' : 'medium'}]`).checked = true;
    [$('family-person').value, $('family-number').value, $('family-missed').checked] = [now.trusted?.name ?? '', now.trusted?.number ?? '', Boolean(now.trusted?.missed)];
    show(0);
    dialog.showModal();
  };

  /** What must be right before the next page. An error is a sentence for the family. */
  const leave = {
    [KEY]: async () => {
      const apiKey = $('family-key').value.trim();
      if (!apiKey && !hasKey) throw new Error('Dost needs a key from Sarvam. Paste it above.');
      if (apiKey) await ask('sample', { language: 'hi-IN', apiKey, spokenReplies: true }); // One real answer is the only proof.
    },
    [PERSON]: async () => {
      const [name, number] = [$('family-person').value.trim(), $('family-number').value.trim()];
      if (Boolean(name) !== Boolean(number) || number && number.replace(/\D/g, '').length < 3) throw new Error('Write the name and the phone number, or leave both empty.');
      // All of it in one go, so that the phone is never half ready.
      await ask('save_settings', {
        apiKey: $('family-key').value.trim(), userName: $('family-name').value.trim(), language: $('family-language').value, elder: true,
        size: dialog.querySelector('[name=family-size]:checked').value, trusted: { name, number, missed: Boolean(number) && $('family-missed').checked },
      });
      $('family-key').value = '';
      hasKey = true;
    },
    [READY]: () => {
      location.hash = 'home';
      location.reload(); // The other pages still have the old settings in their fields.
    },
  };
  dialog.querySelector('form').onsubmit = async (event) => {
    event.preventDefault();
    const next = $('family-next');
    next.disabled = true;
    try {
      await leave[at]?.();
      if (at < READY) show(at + 1);
    } catch (error) {
      say(error?.message ?? String(error));
    }
    next.disabled = false;
  };
  $('family-back').onclick = () => show(at - 1);
  $('family-hands').onclick = () => {
    ask('say_hands').catch(() => {}); // Without a voice, the pictures are enough.
    ask('open_hands').catch(() => {});
  };
  $('family-mic').onclick = async () => {
    try {
      const sound = await navigator.mediaDevices.getUserMedia({ audio: true });
      for (const track of sound.getTracks()) track.stop();
      say('Dost can hear now.');
    } catch {
      say('Dost cannot hear yet. Allow the microphone in the settings of the phone, under Apps, Dost, Permissions.');
    }
  };

  const door = () => make('<button class="key go family-open" type="button">Set up for Maa or Papa</button>');
  document.querySelector('#elder .rows').prepend(door());
  document.querySelector('[data-step=hello] .go-row').append(make('<button class="soft family-open" type="button">Set up for Maa or Papa</button>'));
  for (const button of document.querySelectorAll('.family-open')) button.onclick = open;
})();
