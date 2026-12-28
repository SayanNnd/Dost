// Tells a written answer in short phrases, one after the other. All the words are in the page from the start, so a screen reader reads them one time.
const WORD = 95; // ms for each word
const REST = 220; // after a sentence
const LONGEST = 6000;

/** Short phrases with their spaces. Together they are the whole text. */
export function phrases(text) {
  const all = [];
  let words = 0;
  for (const word of text.match(/\s*\S+\s*/g) ?? []) {
    if (!words) all.push('');
    all[all.length - 1] += word;
    words = ++words >= 4 || /[.!?।,;:…]["')\]]?\s*$/.test(word) ? 0 : words;
  }
  return all;
}

/** `busy(on)` hears when the telling begins and ends. */
export function telling(element, busy) {
  const still = matchMedia('(prefers-reduced-motion: reduce)');
  let length = 0;
  let timer = 0;

  /** Shows all of it now. */
  function finish() {
    if (!timer) return;
    clearTimeout(timer);
    timer = 0;
    element.classList.remove('telling');
    busy(false);
  }
  element.addEventListener('click', finish);
  return {
    finish,
    write(text) {
      finish();
      const parts = phrases(text);
      let at = 0;
      const starts = parts.map((part) => {
        const start = at;
        at += part.trim().split(/\s+/).length * WORD + (/[.!?।]\s*$/.test(part) ? REST : 0);
        return start;
      });
      const pace = Math.min(1, LONGEST / at);
      length = at * pace;
      element.replaceChildren(...parts.map((part, i) => {
        const span = document.createElement('span');
        span.textContent = part;
        span.style.animationDelay = `${Math.round(starts[i] * pace)}ms`;
        return span;
      }));
    },
    begin() {
      if (timer || still.matches || !element.textContent) return;
      element.classList.add('telling');
      busy(true);
      timer = setTimeout(finish, length + 400);
    },
  };
}
