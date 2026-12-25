// The voice waves of the app (ui/glow.js), for a canvas on a page: four soft waves that hang from the top edge, in the colours of the bird.
// The wave in front is orange only while the microphone is open. The numbers are the numbers of the app.
const HEARS = '#ff7a1a';
// From the back to the front: depth in pixels, length of a wave, and speed. A minus goes to the left.
const WAVES = [[23, 520, 0.35], [18, 390, -0.5], [13, 300, 0.65], [8, 230, -0.8]];
// The loudness of the last moments, the newest first. It runs from the bird in the middle to both sides.
const LATE = 16;

export function waves(canvas) {
  const pen = canvas.getContext('2d');
  const past = new Array(LATE + 2).fill(0);
  let shown = 0;
  let walk = 0;
  let last = 0;

  /** `on`: someone talks. `open`: the microphone is open. `level`: the loudness, 0 to 1. `colors`: head, wing, chest. `still`: one picture, no motion. */
  return function draw({ on, open, level, colors: [head, wing, chest] }, still = false) {
    const time = performance.now();
    if (!still && time - last < 30) return; // The pace of the app.
    last = time;
    const ratio = Math.min(2, devicePixelRatio);
    const width = canvas.clientWidth;
    const height = canvas.clientHeight;
    if (canvas.width !== Math.round(width * ratio)) {
      canvas.width = Math.round(width * ratio);
      canvas.height = Math.round(height * ratio);
    }
    if (still) {
      shown = Number(on);
      past.fill(0.3);
    } else {
      shown += (Number(on) - shown) * 0.12;
      // Up at once with a word, and down softly after it.
      past.unshift(past[0] + (level - past[0]) * (level > past[0] ? 0.6 : 0.2));
      past.pop();
      walk += 0.03 * (0.7 + 2.2 * past[0]); // A loud word also makes the waves faster.
    }
    pen.setTransform(ratio, 0, 0, ratio, 0, 0);
    pen.clearRect(0, 0, width, height);
    if (shown < 0.01) return;
    const narrow = Math.max(0.5, Math.min(1, width / 1200)); // A small place gets shorter waves.
    const colors = [wing, head, chest, open ? HEARS : head];
    WAVES.forEach(([deep, long, speed], i) => {
      pen.beginPath();
      pen.moveTo(0, 0);
      for (let x = 0; x <= width + 6; x += 6) {
        const turn = (2 * Math.PI * x) / (long * narrow) + i * 1.9;
        const swell = 0.62 + 0.26 * Math.sin(turn - walk * speed * 2) + 0.12 * Math.sin(turn * 0.43 + walk * speed);
        const late = Math.min(1, Math.abs(x / width - 0.5) * 2) * LATE;
        const at = Math.floor(late);
        const loud = past[at] + (past[at + 1] - past[at]) * (late - at);
        const size = deep * shown * (0.35 + 1.25 * loud);
        // The waves end softly at the two corners.
        pen.lineTo(x, size * swell * Math.sin(Math.PI * Math.min(1, x / width)) ** 0.5);
      }
      pen.lineTo(width + 6, 0);
      pen.globalAlpha = 0.5 * shown;
      pen.fillStyle = colors[i];
      pen.fill();
    });
    pen.globalAlpha = 1;
  };
}
