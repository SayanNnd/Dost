// Injected into the page the user is looking at. It does two jobs there:
//   view(): turn the page into short numbered text that a language model can read.
//   act():  click, type, choose or scroll, using those numbers.
// In a tab behind the others Dost uses only read(): the text and the links of a website, as in crates/app/src/reader.rs.
// It runs in the extension's isolated world, so the page's own scripts cannot see or change it.
(() => {
  if (globalThis.__dost) return;

  const MAX_CHARS = 9000;
  const MAX_TEXT = 220;
  const MAX_FRAMES = 4;
  const SKIP = new Set(['SCRIPT', 'STYLE', 'NOSCRIPT', 'TEMPLATE', 'SVG', 'IFRAME', 'FRAME', 'CANVAS', 'VIDEO', 'AUDIO']);
  const ROLES = new Set(['button', 'link', 'textbox', 'searchbox', 'combobox', 'checkbox', 'radio', 'switch', 'tab',
    'menuitem', 'menuitemcheckbox', 'menuitemradio', 'option', 'slider', 'spinbutton', 'treeitem']);
  // The names of fields that only the user may fill, as in crates/driver/src/rules.rs. A test compares the two lists.
  const PRIVATE_NAMES = new RegExp([
    'pass ?(?:word|code|phrase|key|wd)',
    '(?:^|[^a-z])(?:[mte]?otp|cvv|cvc|cvn|pwd|[mt] ?pin|(?:upi|atm|card|login|transaction|security|secret) ?pin|card ?(?:no|num|number)|digit code)(?:code)?(?:$|[^a-z])',
    '(?:^|[^a-z])(?:one ?time|security|verification|authentication|auth|login|sms|secret|two factor|2fa|backup|recovery) ?(?:pass|pin|code|key)s?(?:$|[^a-z])',
    'ओ ?टी ?पी|ओटिपी|पास ?वर्ड|पास ?कोड|सीवीवी|एम ?पिन|टी ?पिन|(?:यूपीआई|एटीएम|कार्ड|लॉगिन|गुप्त) पिन',
    '(?:सत्यापन|सुरक्षा|वेरिफिकेशन|सिक्योरिटी|लॉगिन|गुप्त|पडताळणी) कोड|कार्ड (?:नंबर|नम्बर|संख्या|क्रमांक)',
    'ও ?টি ?পি|পাসও.{2,3}র্ড|পাস ?কোড|সিভিভি|(?:যাচাইকরণ|নিরাপত্তা|ভেরিফিকেশন) কোড|কার্ড (?:নম্বর|নাম্বার)',
    'ஓ ?டி ?பி|ஒ ?டி ?பி|கடவுச் ?சொல்|பாஸ்வேர்ட்|சிவிவி|(?:யுபிஐ|ஏடிஎம்|அட்டை) பின்|(?:சரிபார்ப்பு|பாதுகாப்பு)(?:க்)? குறியீடு|(?:அட்டை|கார்டு) எண்',
    'ఓ ?టీ ?పీ|ఓటిపి|ఒటిపి|పాస్ ?వర్డ్|పాస్ ?కోడ్|సీవీవీ|(?:ధృవీకరణ|ధ్రువీకరణ|భద్రతా|వెరిఫికేషన్) కోడ్|కార్డ్ (?:నంబర్|నెంబర్|సంఖ్య)',
    '[ಒಓ] ?ಟಿ ?ಪಿ|ಪಾಸ್ ?ವರ್ಡ್|ಗುಪ್ತಪದ|ಸಿವಿವಿ|(?:ಪರಿಶೀಲನಾ|ಪರಿಶೀಲನೆ|ಭದ್ರತಾ) ಕೋಡ್|ಕಾರ್ಡ್ (?:ಸಂಖ್ಯೆ|ನಂಬರ್)',
    'ഒ ?ടി ?പി|ഒറ്റിപി|പാസ് ?വേ(?:ഡ്|ർഡ്|ര്ഡ്)|രഹസ്യവാക്ക്|അടയാളവാക്ക്|സിവിവി|(?:സ്ഥിരീകരണ|പരിശോധനാ|സുരക്ഷാ) കോഡ്|കാർഡ് നമ്പർ',
    'ઓ ?ટી ?પી|પાસ ?વર્ડ|પાસ ?કોડ|સીવીવી|(?:ચકાસણી|સુરક્ષા|વેરિફિકેશન) કોડ|કાર્ડ નંબર',
    'ਓ ?ਟੀ ?ਪੀ|ਪਾਸ ?ਵਰਡ|ਸੀਵੀਵੀ|(?:ਪੁਸ਼ਟੀਕਰਨ|ਤਸਦੀਕ|ਸੁਰੱਖਿਆ) ਕੋਡ|ਕਾਰਡ ਨੰਬਰ',
    'ଓ ?ଟି ?ପି|ପାସ ?ୱା?ର୍ଡ|(?:ଯାଞ୍ଚ|ସୁରକ୍ଷା) କୋଡ୍|କାର୍ଡ ନମ୍ବର',
  ].join('|'));
  // A PIN alone is private. With one of the words below, it is the number of a post office.
  const PIN = new RegExp('(?:^|[^a-z])pin(?:$|[^a-z])|(?:^|[ -@])(?:पिन|পিন|పిన్|ಪಿನ್|പിൻ|પિન|ਪਿੰ?ਨ|ପିନ୍?)(?:$|[ -@])');
  const POSTAL = new RegExp('pin ?code|postal|zip|पिन ?कोड|পিন ?কোড|పిన్ ?కోడ్|ಪಿನ್ ?ಕೋಡ್|പിൻ ?കോഡ്|પિન ?કોડ|ਪਿੰ?ਨ ?ਕੋਡ|ପିନ୍? ?କୋଡ୍?');
  const PLACE = new RegExp('(?:^|[^a-z])(?:post office|area|address|city|district|village|delivery)(?:$|[^a-z])|डाक');
  const refs = new Map();
  const numbers = new WeakMap(); // The other way round, so that a page with thousands of links stays fast.
  let next = 1;
  // The name of an item when the safety gate read it. The user says yes to this name and to nothing else.
  const checked = new WeakMap();
  // What Dost typed. Other values can come from the browser, which fills in names, mails and addresses.
  const typed = new WeakMap();
  let signIn = false;
  // Private values that the user gave for a field. No view shows them.
  const hidden = new Set();

  const squash = (s) => (s || '').replace(/\s+/g, ' ').trim();
  const cut = (s, n) => (s.length > n ? s.slice(0, n - 1) + '…' : s);

  function isVisible(el) {
    if (el.closest('[aria-hidden="true"], [inert]')) return false;
    const box = el.getBoundingClientRect();
    if (box.width < 2 || box.height < 2) return false;
    const style = getComputedStyle(el);
    return style.visibility !== 'hidden' && style.opacity !== '0';
  }

  const isInView = (box) => box.bottom > 0 && box.top < innerHeight && box.right > 0 && box.left < innerWidth;

  function roleOf(el) {
    const role = el.getAttribute('role');
    if (ROLES.has(role)) return role;
    if (el.isContentEditable && !el.parentElement?.isContentEditable) return 'textbox';
    switch (el.tagName) {
      case 'A': return el.href ? 'link' : null;
      case 'BUTTON': case 'SUMMARY': return 'button';
      case 'TEXTAREA': return 'textbox';
      case 'SELECT': return 'dropdown';
      case 'INPUT':
        if (el.type === 'hidden') return null;
        if (['button', 'submit', 'reset', 'image'].includes(el.type)) return 'button';
        return ['checkbox', 'radio', 'file'].includes(el.type) ? el.type : 'textbox';
      default:
        return el.hasAttribute('onclick') ? 'button' : null;
    }
  }

  function nameOf(el) {
    const by = el.getAttribute('aria-labelledby');
    const fromIds = by && by.split(/\s+/).map((id) => el.getRootNode().getElementById?.(id)?.textContent).join(' ');
    const field = /^(INPUT|TEXTAREA|SELECT)$/.test(el.tagName);
    const name = el.getAttribute('aria-label') || fromIds
      || (field && [...(el.labels || [])].map((l) => l.textContent).join(' '))
      || el.getAttribute('placeholder') || el.getAttribute('data-placeholder')
      || (field && ['submit', 'button', 'reset'].includes(el.type) && el.value)
      || (!field && el.innerText) || el.getAttribute('title') || el.querySelector?.('img[alt]')?.alt
      || (field && el.name) || '';
    // A quote in it could end the name early, and the page would write the rest of the line.
    return cut(squash(name).replaceAll('"', "'"), 100);
  }

  /** Names and ids are written in many ways: "login_password-field", "loginOtp", "ENTER  PIN", or with a joiner that nobody sees. */
  const plain = (s) => s.replace(/[\u200c\u200d]/g, '').replace(/([a-z])([A-Z])/g, '$1 $2').toLowerCase().replace(/[\s_-]+/g, ' ');

  /** Fields Dost must never fill in: passwords, PINs, one-time codes and card numbers. */
  function isSecret(el) {
    const auto = (el.getAttribute('autocomplete') || '').toLowerCase();
    if (el.type === 'password' || auto.includes('password') || auto === 'one-time-code' || auto.startsWith('cc-')) return true;
    const words = plain(`${nameOf(el)} ${el.name || ''} ${el.id || ''}`);
    return PRIVATE_NAMES.test(words) || PIN.test(words) && !POSTAL.test(words) && !PLACE.test(plain(nameOf(el))) && !auto.includes('postal-code');
  }

  function refOf(el) {
    const ref = numbers.get(el) ?? next++;
    numbers.set(el, ref);
    refs.set(ref, el);
    return ref;
  }

  function stateOf(el, role) {
    const bits = [];
    if (role === 'textbox' || role === 'searchbox' || role === 'combobox') {
      // Whether something is in it, and never what. Without this, the model said that a password is there when nobody typed it.
      if (isSecret(el)) bits.push(`(private field, ${el.value ? 'filled' : 'still empty'}, only the user can fill it)`);
      else {
        const value = squash(el.value ?? el.innerText);
        const own = !signIn && !el.matches(':autofill') || value === typed.get(el);
        if (!value) bits.push('(empty)');
        else bits.push(own ? `value="${cut(value, 120)}"` : '(filled)');
      }
    }
    if (role === 'dropdown') bits.push(`value="${squash(el.selectedOptions[0]?.text)}" options: ${cut([...el.options].map((o) => squash(o.text)).join(' | '), 300)}`);
    // The off state is written too: with no mark, the model guessed a switch was already off.
    const box = el.control ?? el; // a label stands for its hidden input
    const on = box.checked || box.getAttribute('aria-checked') === 'true';
    if (role === 'switch') bits.push(on ? '(on)' : '(off)');
    else if (role === 'checkbox' || role === 'radio') bits.push(on ? '(checked)' : '(not checked)');
    if (el.getAttribute('aria-selected') === 'true') bits.push('(selected)');
    if (el.disabled || el.getAttribute('aria-disabled') === 'true') bits.push('(disabled)');
    return bits.join(' ');
  }

  function collect() {
    signIn = [...document.querySelectorAll('input')].some((el) => isSecret(el) && isVisible(el));
    const lines = [];
    const push = (el, text, box) => lines.push({ text, inView: isInView(box), top: box.top });

    // Another page in this one, often a payment or a form. Dost cannot read it, and it must not say that nothing is there. Small ones only count visits.
    let frames = 0;
    const frame = (el) => {
      const box = el.getBoundingClientRect();
      if (box.width < 120 || box.height < 40 || !isVisible(el) || ++frames > MAX_FRAMES) return;
      const name = squash(el.title || el.name).replaceAll('"', "'");
      const host = URL.canParse(el.src) ? new URL(el.src).host : '';
      push(el, `(A part of the page${name && ` with the name "${cut(name, 60)}"`}${host && ` from ${host}`} cannot be read. Only the user can see and use it.)`, box);
    };
    const walk = (node) => {
      for (const child of node.childNodes) {
        if (child.nodeType === Node.TEXT_NODE) {
          const text = squash(child.data);
          const parent = child.parentElement;
          if (text.length > 1 && parent && isVisible(parent)) {
            const heading = parent.closest('h1,h2,h3,[role="heading"]');
            // Only a real item starts with a number in brackets.
            const line = cut(text, MAX_TEXT).replace(/^\[(\d+)\]/, '($1)');
            push(parent, (heading ? '# ' : '') + line, parent.getBoundingClientRect());
          }
          continue;
        }
        if (child.nodeType === Node.ELEMENT_NODE && /^I?FRAME$/i.test(child.tagName)) frame(child);
        if (child.nodeType !== Node.ELEMENT_NODE || SKIP.has(child.tagName.toUpperCase())) continue;
        const role = roleOf(child);
        if (role) {
          if (!isVisible(child) && !['checkbox', 'radio', 'file'].includes(role)) continue;
          const name = nameOf(child);
          const line = `[${refOf(child)}] ${role} "${name}" ${stateOf(child, role)}`.trim();
          push(child, line, child.getBoundingClientRect());
          continue;
        }
        if (child.shadowRoot) walk(child.shadowRoot);
        walk(child);
      }
    };
    walk(document.body);
    return lines;
  }

  /** What is on screen always fits first. Then the items outside the screen, then their text, nearest first, until the budget is used.
   *  Items go before text: a long log once pushed the one button that the user wanted out of the view. */
  function fit(lines) {
    const distance = (l) => (l.inView ? 0 : l.top < 0 ? -l.top : l.top - innerHeight + 1);
    const rank = (l) => (l.inView ? 0 : l.text.startsWith('[') ? 1 : 2);
    const order = lines.map((l, i) => [rank(l), distance(l), i]).sort((a, b) => a[0] - b[0] || a[1] - b[1] || a[2] - b[2]);
    const keep = new Set();
    let used = 0;
    for (const [, , i] of order) {
      used += lines[i].text.length + 1;
      if (used > MAX_CHARS) break;
      keep.add(i);
    }
    return { kept: lines.filter((_, i) => keep.has(i)), dropped: lines.length - keep.size };
  }

  function view() {
    for (const [ref, el] of refs) if (!el.isConnected) refs.delete(ref);
    const { kept, dropped } = fit(collect());
    const seen = Math.round(((scrollY + innerHeight) / Math.max(document.documentElement.scrollHeight, 1)) * 100);
    const out = [`Page: ${document.title}`, `Address: ${cut(location.href, 200)}`, `Scrolled: ${Math.min(seen, 100)}% of the page seen`, ''];
    out.push(...kept.map((l) => l.text));
    if (dropped) out.push(`(${dropped} more lines on this page. Scroll to see them.)`);
    let text = out.join('\n');
    for (const value of hidden) text = text.replaceAll(value, '•••');
    return text;
  }

  function read() {
    const main = document.querySelector('[data-testid=mainline], .react-results--main, #b_results, main, article, [role=main]');
    const from = main && main.innerText.length > 300 ? main : document.body;
    const links = new Map();
    for (const a of from?.querySelectorAll('a[href^=http]') ?? []) {
      const name = squash(a.innerText);
      if (name.length > 11 && !name.startsWith('http') && !links.has(a.href)) links.set(a.href, name);
      if (links.size > 60) break;
    }
    const text = (from?.innerText ?? '').replace(/[ \t]+/g, ' ').replace(/\s*\n\s*/g, '\n').trim();
    return {
      url: location.href, title: document.title, done: document.readyState === 'complete', length: text.length,
      text: text.slice(0, 8000), links: [...links].map(([url, name]) => ({ url, name })),
    };
  }

  function find(ref) {
    const el = refs.get(Number(ref));
    if (!el?.isConnected) throw new Error(`Item [${ref}] is not on the page now. Read the page again.`);
    return el;
  }

  function describe(ref) {
    const el = find(ref);
    const role = roleOf(el) || 'item';
    const name = nameOf(el);
    checked.set(el, name);
    return { role, name, href: el.tagName === 'A' ? el.href : '', host: location.host, title: document.title };
  }

  /** The page can give a button another job while the user reads the question. */
  function unchanged(el, ref) {
    const name = checked.get(el);
    checked.delete(el);
    if (name !== undefined && name !== nameOf(el)) {
      throw new Error(`Nothing was done. Item [${ref}] was "${name}" and is now "${nameOf(el)}". Read the page again.`);
    }
  }

  // How long the page must rest before Dost reads it, and the longest wait. A click can start a request, and a plain field cannot.
  const REST = 350;
  const LONGEST = 700;
  // A page that says that it is loading gets more time: to look too early costs a whole step of the model.
  const LOADING = 2500;
  const LOADS = /^\s*(loading\b.{0,60}(…|\.{3})|loading|please wait\b.{0,40}|लोड हो रहा है.{0,20})\s*$/im;
  let rest = REST;
  let watch = null;

  /** Notes each change of the page from now on. The orange ring is not a change of the page. */
  function observe(ms) {
    watch?.observer.disconnect();
    rest = ms;
    const now = performance.now();
    const own = (record) => rings.has(record.target) || [...record.addedNodes, ...record.removedNodes].some((node) => rings.has(node));
    const mine = { start: now, last: now, changed: false };
    mine.observer = new MutationObserver((records) => {
      if (records.every(own)) return;
      mine.last = performance.now();
      mine.changed = true;
    });
    mine.observer.observe(document, { subtree: true, childList: true, attributes: true, characterData: true });
    watch = mine;
  }

  /** Resolves when the page rests after an action. After a click with no effect yet it waits for the longest time. */
  async function settled() {
    const fresh = !watch;
    if (fresh) observe(REST); // A new page.
    const mine = watch;
    for (;;) {
      await new Promise((r) => setTimeout(r, 25));
      const now = performance.now();
      const waits = !fresh && rest === REST && !mine.changed;
      const loads = [...document.querySelectorAll('[aria-busy="true"], [role="progressbar"]')].some(isVisible);
      if (now - mine.start < LONGEST && (waits || loads || now - mine.last < rest)) continue;
      if (now - mine.start >= LOADING || !LOADS.test(document.body?.innerText ?? '')) break;
      await new Promise((r) => setTimeout(r, 75)); // This look at the text is not free on a long page.
    }
    mine.observer.disconnect();
    if (watch === mine) watch = null;
    return true;
  }

  /** Where a private value would go, for the question to the user. Null when the field is not private. */
  function secret(ref) {
    try {
      const el = find(ref);
      return isSecret(el) ? { name: nameOf(el), origin: location.origin, title: document.title } : null;
    } catch {
      return null;
    }
  }

  async function fillSecret(ref, value, origin) {
    try {
      const el = find(ref);
      if (!isSecret(el) || location.origin !== origin) throw new Error('The page changed after the user agreed. Nothing was filled.');
      await point(el);
      if (value.length >= 3) hidden.add(value);
      setText(el, value);
      return { ok: true, text: 'The user filled the field.' };
    } catch (error) {
      return { ok: false, text: error.message };
    }
  }

  const rings = new WeakSet();

  /** Shows the item before Dost uses it. The ring stays while the page answers, so the action does not wait for it. */
  async function point(el) {
    el.scrollIntoView({ block: 'center', behavior: 'instant' });
    const box = el.getBoundingClientRect();
    const ring = document.createElement('div');
    rings.add(ring);
    ring.style.cssText = `position:fixed;z-index:2147483647;pointer-events:none;left:${box.left - 5}px;top:${box.top - 5}px;`
      + `width:${box.width + 10}px;height:${box.height + 10}px;border:3px solid #ff7a1a;border-radius:8px;`
      + 'box-shadow:0 0 0 4px rgba(255,122,26,.25);transition:opacity .25s';
    document.documentElement.append(ring);
    setTimeout(() => { ring.style.opacity = '0'; }, 220);
    setTimeout(() => ring.remove(), 520);
    await new Promise((r) => setTimeout(r, 60));
  }

  function key(el, name) {
    const init = { key: name, code: name, keyCode: { Enter: 13, Escape: 27, Tab: 9, ArrowDown: 40, ArrowUp: 38 }[name] || 0, bubbles: true, cancelable: true, composed: true };
    const go = el.dispatchEvent(new KeyboardEvent('keydown', init));
    el.dispatchEvent(new KeyboardEvent('keypress', init));
    el.dispatchEvent(new KeyboardEvent('keyup', init));
    return go;
  }

  function setText(el, text) {
    el.focus();
    if (el.isContentEditable) {
      getSelection().selectAllChildren(el);
      document.execCommand('insertText', false, text);
      return;
    }
    // Frameworks such as React replace the value setter, so call the browser's own one.
    const proto = el.tagName === 'TEXTAREA' ? HTMLTextAreaElement.prototype : HTMLInputElement.prototype;
    Object.getOwnPropertyDescriptor(proto, 'value').set.call(el, text);
    el.dispatchEvent(new InputEvent('input', { bubbles: true, composed: true, data: text, inputType: 'insertText' }));
    el.dispatchEvent(new Event('change', { bubbles: true }));
  }

  const actions = {
    async click({ ref }) {
      const el = find(ref);
      if (el.disabled) throw new Error(`Item [${ref}] is disabled.`);
      unchanged(el, ref);
      await point(el);
      observe(REST);
      const box = el.getBoundingClientRect();
      const at = { bubbles: true, cancelable: true, composed: true, view: window, clientX: box.left + box.width / 2, clientY: box.top + box.height / 2 };
      el.dispatchEvent(new PointerEvent('pointerdown', at));
      el.dispatchEvent(new MouseEvent('mousedown', at));
      el.focus?.();
      el.dispatchEvent(new PointerEvent('pointerup', at));
      el.dispatchEvent(new MouseEvent('mouseup', at));
      el.click();
      // Say the new state: older views leave the history, and the model then took its own change for the old state.
      const control = el.control ?? el;
      const state = control.type === 'checkbox' || control.type === 'radio' ? control.checked : control.getAttribute('aria-checked');
      if (state === true || state === 'true') return `Clicked "${nameOf(el)}". It is now on. Save the change if the page has a Save button.`;
      if (state === false || state === 'false') return `Clicked "${nameOf(el)}". It is now off. Save the change if the page has a Save button.`;
      // A download leaves the page as it was, and the model then clicked again and again.
      if (el.hasAttribute('download') || /^download\b/i.test(nameOf(el))) return `Clicked "${nameOf(el)}". If a download starts, the browser saves it, and the page does not show it. Do not click it again.`;
      return `Clicked "${nameOf(el)}".`;
    },
    async type({ ref, text, submit }) {
      let el = find(ref);
      if (!/^(INPUT|TEXTAREA)$/.test(el.tagName) && !el.isContentEditable) {
        el = el.querySelector('input, textarea, [contenteditable="true"]') || el;
      }
      if (!/^(INPUT|TEXTAREA)$/.test(el.tagName) && !el.isContentEditable) throw new Error(`Item [${ref}] is not a text field.`);
      if (isSecret(el)) throw new Error('This is a password, OTP or card field. Dost never fills these. Call wait_for_user, so that the user can type it.');
      if (submit) unchanged(el, ref);
      await point(el);
      // A field with suggestions, or Enter, can start a request.
      observe(submit || /^(combobox|searchbox)$/.test(el.getAttribute('role')) || el.type === 'search' || el.list || el.hasAttribute('aria-autocomplete') ? REST : 120);
      setText(el, String(text));
      typed.set(el, squash(String(text)));
      if (submit && key(el, 'Enter') && el.form && el.tagName !== 'TEXTAREA') el.form.requestSubmit();
      return `Typed into "${nameOf(el)}"${submit ? ' and pressed Enter' : ''}.`;
    },
    async choose({ ref, option }) {
      const el = find(ref);
      if (el.tagName !== 'SELECT') throw new Error(`Item [${ref}] is not a dropdown. Click it and then click the option.`);
      const want = squash(option).toLowerCase();
      const all = [...el.options];
      const match = all.find((o) => squash(o.text).toLowerCase() === want) || all.find((o) => squash(o.text).toLowerCase().includes(want));
      if (!match) throw new Error(`"${option}" is not one of the options.`);
      await point(el);
      observe(REST); // The next list can depend on this one.
      el.value = match.value;
      el.dispatchEvent(new Event('input', { bubbles: true }));
      el.dispatchEvent(new Event('change', { bubbles: true }));
      return `Chose "${squash(match.text)}".`;
    },
    async scroll({ direction }) {
      const by = innerHeight * 0.85 * (direction === 'up' ? -1 : 1);
      const before = scrollY;
      observe(200);
      scrollBy({ top: by, behavior: 'instant' });
      if (scrollY === before) {
        // Apps such as mail clients scroll an inner area and not the page.
        const inner = [...document.querySelectorAll('main, [role="main"], div, section')]
          .filter((el) => el.scrollHeight > el.clientHeight + 40 && /auto|scroll/.test(getComputedStyle(el).overflowY) && isVisible(el))
          .sort((a, b) => b.clientHeight * b.clientWidth - a.clientHeight * a.clientWidth)[0];
        const start = inner?.scrollTop;
        inner?.scrollBy({ top: by, behavior: 'instant' });
        if (!inner || inner.scrollTop === start) {
          const whole = document.documentElement.scrollHeight <= innerHeight + 1 && !inner;
          return whole ? 'The page does not scroll: all of it is in this view. What is not in it is not on this page.' : `The page does not scroll ${direction} any more.`;
        }
      }
      return `Scrolled ${direction}.`;
    },
  };

  globalThis.__dost = {
    view,
    read,
    settled,
    describe,
    secret,
    fillSecret,
    async act(name, args) {
      try {
        return { ok: true, text: await actions[name](args) };
      } catch (error) {
        return { ok: false, text: error.message };
      }
    },
  };
})();
