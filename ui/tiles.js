// The settings open as a grid of shapes. The one that the user chooses grows into the top of its page, and the others go below that page.
import { cookie } from './shape.js';

const TIME = 620;
const CURVE = 'cubic-bezier(.3, 1.1, .3, 1)';
const still = matchMedia('(prefers-reduced-motion: reduce)');
const $ = (id) => document.getElementById(id);

const picture = (inside) => `<svg viewBox="0 0 100 100" aria-hidden="true">${inside}</svg>`;
const ART = {
  talk: picture('<path class="stroke" d="M10 42v16M30 24v52M50 6v88M70 30v40M90 44v12"/>'),
  can: picture('<path class="stroke" d="M12 22l30 28-30 28M54 80h36"/>'),
  safe: picture('<path d="M50 4a28 28 0 0 1 15 51.6l9 40.4H26l9-40.4A28 28 0 0 1 50 4z"/>'),
};

function tile(id, title) {
  const link = Object.assign(document.createElement('a'), { className: 'tile', id: `tile-${id}` });
  const parts = [...document.querySelectorAll(`#settings [data-group="${id}"] h2`)].map((h) => h.textContent).join(', ');
  link.innerHTML = '<span class="skin"><span class="art"></span><span class="name"><b></b><small></small></span></span>';
  link.querySelector('b').textContent = title;
  link.querySelector('small').textContent = parts;
  const art = link.querySelector('.art');
  if (id === 'you') art.append(cookie(8, 0.07), Object.assign(document.createElement('canvas'), { className: 'bird' }));
  else if (id === 'sarvam') art.append(cookie(6, 0.17));
  else if (id === 'more') art.append(cookie(10, 0.08));
  else art.innerHTML = ART[id];
  return link;
}

/** Makes the tiles. The answer shows the page of one group, or the grid when there is no group. `change` puts the right sections on the page. */
export function tiles(groups) {
  const all = Object.entries(groups).map(([id, title]) => ({ id, title, link: tile(id, title) }));
  const skin = ({ link }) => link.firstElementChild;
  $('tiles').append(...all.map(({ link }) => link));
  let now = null; // Nothing is shown yet.

  return (group, change) => {
    if (group === now) return change();
    const first = now === null;
    now = group;
    // From where they are at this moment, also in the middle of a move.
    const before = all.map((one) => ({ box: skin(one).getBoundingClientRect(), corners: getComputedStyle(skin(one)).borderRadius }));
    const focus = document.activeElement;
    change();
    for (const { id, title, link } of all) {
      const open = id === group;
      link.href = open ? '#settings' : `#settings/${id}`;
      if (open) link.setAttribute('aria-label', `${title}. Back to all settings`);
      else link.removeAttribute('aria-label');
      for (const old of link.firstElementChild.getAnimations()) old.cancel();
      $(open ? 'hero' : 'tiles').append(link); // The order in the page is the order on the screen, for the Tab key too.
    }
    $('settings').scrollTop = 0;
    if (focus?.classList.contains('tile')) focus.focus({ preventScroll: true });
    if (first || still.matches) return;

    // A long way would be too fast to see, so a tile comes from the lower edge of the window or goes there.
    const edge = $('settings').getBoundingClientRect().bottom + 24;
    all.forEach((one, i) => {
      const { box, corners } = before[i];
      const place = one.link.getBoundingClientRect();
      if (!box.width || !place.width) return; // The settings were not open.
      // Parts of the new size, because the page has a zoom.
      const x = (length) => `${(100 * length) / place.width}%`;
      const y = (length) => `${(100 * length) / place.height}%`;
      const zIndex = one.id === group ? 2 : 1;
      skin(one).animate(
        [
          { left: x(box.left - place.left), top: y(Math.min(box.top, edge) - place.top), width: x(box.width), height: y(box.height), borderRadius: corners, zIndex },
          { left: 0, top: y(Math.min(place.top, edge) - place.top), width: '100%', height: '100%', borderRadius: getComputedStyle(skin(one)).borderRadius, zIndex },
        ],
        { duration: TIME, easing: one.id === group ? CURVE : 'cubic-bezier(.45, 0, .2, 1)', delay: one.id === group ? 0 : 22 * i, fill: 'backwards' },
      );
    });
    if (!before.some(({ box }) => box.width)) return;
    [...document.querySelectorAll('#settings section:not([data-away])')].forEach((part, i) => {
      part.animate([{ opacity: 0, translate: '0 48px' }, { opacity: 1, translate: '0 0' }], { duration: 460, easing: 'cubic-bezier(.2, .8, .2, 1)', delay: 150 + 70 * i, fill: 'backwards' });
    });
  };
}
