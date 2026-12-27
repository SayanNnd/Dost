// One task that waits for its turn, with its buttons. The floating window, the first page and the extension show the same line.
const make = (tag, props = {}, ...inside) => {
  const el = Object.assign(document.createElement(tag), props);
  el.append(...inside);
  return el;
};

/** `change` gets what the button does, such as { now: 3 }. */
export function waiting({ id, task, held, begun }, place, change) {
  const button = (words, name, title) => {
    const el = make('button', { type: 'button', textContent: words, title });
    el.setAttribute('aria-label', `${title}: ${task}`);
    el.onclick = () => change({ [name]: id });
    return el;
  };
  const words = make('span', { textContent: task });
  if (begun) words.append(make('small', { textContent: held ? 'Stopped in the middle' : 'Goes on after this' }));
  const buttons = [button('Now', 'now', 'Do this now')];
  if (place > 0) buttons.push(button('Next', 'next', 'Do this next'));
  buttons.push(button('Remove', 'remove', 'Take it off the list'));
  return make('li', {}, words, ...buttons);
}
