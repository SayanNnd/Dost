// The pixels of a bird, for a page that builds it from cubes, dots or letters instead of a flat picture.
// It lets the painter of the app draw the bird, then reads the picture back, so the colours are always the real ones.
import { bird } from './bird.js';

/** `{ width, height, pixels: [{ x, y, color: '#rrggbb' }] }`, with y counted from the top. `state` is a state of bird.js. */
export function pixels(id = 'neeli', { state = 'idle', branch = false } = {}) {
  const canvas = document.createElement('canvas');
  bird(canvas, { id, branch }).state(state);
  const { width, height } = canvas;
  const { data } = canvas.getContext('2d').getImageData(0, 0, width, height);
  const list = [];
  for (let i = 0; i < data.length; i += 4) {
    if (data[i + 3] < 128) continue;
    const hex = [data[i], data[i + 1], data[i + 2]].map((v) => v.toString(16).padStart(2, '0')).join('');
    list.push({ x: (i / 4) % width, y: Math.floor(i / 4 / width), color: `#${hex}` });
  }
  return { width, height, pixels: list };
}
