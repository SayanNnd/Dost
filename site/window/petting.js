// A pat is a click on the bird. Petting is a stroke: the pointer goes to and fro over it. A pointer that only passes does nothing.
const WINDOW = 1200; // All of the stroke is in this time, in ms.
const PART = 10; // One way of the stroke is at least this long, in pixels.
const WAYS = 3;

/** Tells `touch('pat')` or `touch('pet')`. Nothing here talks to the app. */
export function petting(button, touch) {
  let ways = []; // When each way began.
  let edge = null; // Where the pointer turned.
  let way = 0;
  let stroked = 0;

  const forget = () => { ways = []; edge = null; way = 0; };
  button.addEventListener('pointerleave', forget);
  button.addEventListener('pointermove', ({ clientX: x, timeStamp: now }) => {
    edge ??= x;
    const gone = x - edge;
    if (Math.sign(gone) === way) edge = x; // Farther the same way.
    else if (Math.abs(gone) >= PART) {
      way = Math.sign(gone);
      edge = x;
      ways = [...ways.filter((at) => now - at < WINDOW), now];
    }
    if (ways.length < WAYS) return;
    forget();
    stroked = now;
    touch('pet');
  });
  // The program in front keeps the cursor, and so does the line for typing.
  button.addEventListener('mousedown', (event) => event.preventDefault());
  // The end of a stroke with the button down is not a pat too.
  button.addEventListener('click', ({ timeStamp }) => { if (!stroked || timeStamp - stroked > 500) touch('pat'); });
}
