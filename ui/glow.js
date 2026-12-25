// Soft waves on the top edge of the screen while the user or Dost talks, in the colours of the bird.
// The floating window says what to show.
const canvas = document.querySelector('canvas');
const pen = canvas.getContext('2d');
const still = matchMedia('(prefers-reduced-motion: reduce)');
// The front wave is orange only while the microphone is open. See docs/PRIVACY.md.
const HEARS = '#ff7a1a';
// From the back to the front: depth in pixels, length of a wave, and speed. A minus goes to the left.
const WAVES = [[23, 520, 0.35], [18, 390, -0.5], [13, 300, 0.65], [8, 230, -0.8]];

let now = { on: false, open: false, level: 0, colors: ['#2b62b8', '#2f9560', '#ffc53d'] };
let shown = 0;
// The loudness of the last moments, the newest first. It runs from the bird in the middle to both sides.
const LATE = 16;
const past = new Array(LATE + 2).fill(0);
let walk = 0;
let frame = 0;
let last = 0;

function fit() {
  canvas.width = innerWidth;
  canvas.height = innerHeight;
}

function draw(time) {
  frame = requestAnimationFrame(draw);
  if (time - last < 30) return;
  last = time;
  const { width, height } = canvas;
  shown += ((now.on ? 1 : 0) - shown) * 0.12;
  // Up at once with a word, and down softly after it.
  const level = still.matches ? 0.3 : now.level;
  past.unshift(past[0] + (level - past[0]) * (level > past[0] ? 0.6 : 0.2));
  past.pop();
  if (!still.matches) walk += 0.03 * (0.7 + 2.2 * past[0]); // A loud word also makes the waves faster.
  pen.clearRect(0, 0, width, height);
  if (!now.on && shown < 0.01) {
    shown = 0;
    cancelAnimationFrame(frame);
    frame = 0;
    return;
  }
  const [head, wing, chest] = now.colors;
  const colors = [wing, head, chest, now.open ? HEARS : head];
  WAVES.forEach(([deep, long, speed], i) => {
    pen.beginPath();
    pen.moveTo(0, 0);
    for (let x = 0; x <= width + 8; x += 8) {
      const turn = (2 * Math.PI * x) / long + i * 1.9;
      const swell = 0.62 + 0.26 * Math.sin(turn - walk * speed * 2) + 0.12 * Math.sin(turn * 0.43 + walk * speed);
      const late = Math.min(1, Math.abs(x / width - 0.5) * 2) * LATE;
      const at = Math.floor(late);
      const loud = past[at] + (past[at + 1] - past[at]) * (late - at);
      const size = deep * shown * (0.35 + 1.25 * loud);
      // The waves end softly at the two corners.
      pen.lineTo(x, size * swell * Math.sin(Math.PI * Math.min(1, x / width)) ** 0.5);
    }
    pen.lineTo(width + 8, 0);
    pen.globalAlpha = 0.5 * shown;
    pen.fillStyle = colors[i];
    pen.fill();
  });
}

fit();
addEventListener('resize', fit);
const line = new BroadcastChannel('glow');
line.onmessage = ({ data }) => {
  if (data === 'hello') return;
  now = { ...now, ...data };
  if (now.on && !frame) frame = requestAnimationFrame(draw);
};
line.postMessage('hello'); // This page can start later than the first word.
