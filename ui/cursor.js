// Draws the beak of the bird as Dost's own cursor. The tip is at 0,0. The floating window saves the choice (see overlay.js).
import { looks, paint } from './bird.js';

const beak = document.getElementById('beak');

function draw() {
  let choice = {};
  try {
    choice = JSON.parse(localStorage.getItem('mascot')) ?? {};
  } catch { /* An old or broken value: the first bird. */ }
  const look = looks(choice);
  const colors = paint(look.colors);
  const pixels = look.cursor.flatMap((line, y) => [...line].map((letter, x) => ({ letter, x, y }))).filter(({ letter }) => letter !== '.');
  const shape = (color, places) => {
    const path = document.createElementNS('http://www.w3.org/2000/svg', 'path');
    path.setAttribute('fill', color);
    path.setAttribute('d', places.map(([x, y]) => `M${x} ${y}h1v1h-1z`).join(''));
    return path;
  };
  const letters = [...new Set(pixels.map(({ letter }) => letter))];
  beak.replaceChildren(...letters.map((letter) => shape(colors[letter], pixels.filter((p) => p.letter === letter).map(({ x, y }) => [x, y]))));
}
draw();
addEventListener('storage', ({ key }) => { if (key === 'mascot') draw(); });
