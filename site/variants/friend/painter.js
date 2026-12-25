// The birds come from the painter of the app (../_shared/bird.js). That painter starts its own 60 ms timer,
// and a page cannot stop it. This module takes the timer over, so a page moves a bird only while it is seen,
// and a film can move it on its own clock.
import { bird } from '../_shared/bird.js';
import { BIRDS } from '../_shared/birds.js';

export const STEP_MS = 60;

/** All birds, in the order of birds.js. New mascots there show up here without a change. */
export const ALL = Object.entries(BIRDS).map(([id, look]) => ({ id, ...look }));

/** Like bird() of bird.js, plus `step()`: one tick of the painter. Call it every STEP_MS while the bird is seen. */
export function paintedBird(canvas, options) {
  let step = () => {};
  const real = globalThis.setInterval;
  // shortcut: relies on bird() starting exactly one setInterval; if bird.js changes its timer, birds still draw but cannot pause
  globalThis.setInterval = (tick) => { step = tick; return 0; };
  try {
    const api = bird(canvas, options);
    return { ...api, step: () => step() };
  } finally {
    globalThis.setInterval = real;
  }
}

/** The colours of a painted bird as `{ width, height, data }` (RGBA), the same read that ../_shared/pixels.js does. */
export function readPixels(canvas) {
  const { width, height } = canvas;
  return { width, height, data: canvas.getContext('2d').getImageData(0, 0, width, height).data };
}
