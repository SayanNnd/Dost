// The branch that the bird sits on, and the light on the top edge of the screen.

const WIDTH = 130;

/** A long branch with leaves. One pixel of it is two of the page, like the bird. Its length never changes. */
export function branch(canvas) {
  canvas.width = WIDTH;
  canvas.height = 14;
  const pen = canvas.getContext('2d');
  const dot = (color, x, y, w = 1, h = 1) => { pen.fillStyle = color; pen.fillRect(x, y, w, h); };
  for (let x = 3; x < WIDTH - 3; x++) {
    const end = Math.min(x - 3, WIDTH - 4 - x);
    const thick = Math.min(4, 1 + Math.floor(end / 6));
    const y = 4 + Math.round(Math.sin(x / 17) * 0.6);
    dot('#9a6238', x, y);
    dot('#7a4a2b', x, y + 1, 1, thick - 1);
    dot('#56311c', x, y + thick);
    if (x % 13 === 5) dot('#56311c', x, y + 2, 3, 1); // Bark.
  }
  const leaf = (x, y, way) => {
    dot('#4fae5a', x, y, 3, 1);
    dot('#4fae5a', x + way, y - 1, 3, 1);
    dot('#2f7f44', x + way, y + 1, 2, 1);
    dot('#2f7f44', x + 2 * way + 1, y - 2, 1, 1);
  };
  for (const [x, y, way] of [[2, 4, -1], [WIDTH - 18, 3, -1], [WIDTH - 7, 4, 1], [WIDTH - 12, 9, 1]]) leaf(x, y, way);
  // Twigs with a leaf hang under the rest of it.
  for (let x = 14, way = -1; x < WIDTH - 24; x += 46, way = -way) {
    dot('#7a4a2b', x, 8, 2, 2);
    leaf(x + 2 * way, 10, way);
  }
}

/** The light on the top edge of the screen: glow.js draws it in a window of its own. `window(on)` shows or hides that window, and `voice()` is the
 * loudness of what Dost says now. */
export function glow(window, voice) {
  const line = new BroadcastChannel('glow');
  const now = { on: false, open: false, level: 0 };
  let speaking = false;
  let loudest = 0.05;
  let listen;
  // Each voice and microphone has its own loudness, so the waves follow the share of the loudest moment.
  function hear(loud) {
    loudest = Math.max(0.05, loud, loudest * 0.995);
    now.level = loud < 0.008 ? 0 : loud / loudest;
    if (now.on) tell();
  }
  let off;
  const tell = () => line.postMessage(now);
  line.onmessage = ({ data }) => { if (data === 'hello') tell(); };

  function set() {
    const on = now.open || speaking;
    if (on !== now.on) {
      now.on = on;
      clearTimeout(off);
      if (on) window(true);
      else off = setTimeout(() => window(false), 700); // The light goes out softly first.
    }
    tell();
  }
  return {
    state(name) {
      speaking = name === 'speaking';
      clearInterval(listen);
      if (speaking) listen = setInterval(() => hear(voice()), 30);
      else now.level = 0;
      set();
    },
    open(on) { now.open = on; set(); },
    /** The loudness of the user. While Dost speaks, the waves follow Dost. */
    level(value) { if (!speaking) hear(value); },
    colors({ head, wing, chest }) { now.colors = [head, wing, chest]; tell(); },
  };
}
