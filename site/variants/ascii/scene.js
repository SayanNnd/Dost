// The scene at the top: the bird of Dost in cubes, shown as characters. Three.js draws a small picture of the bird,
// and one shader turns each cell of a grid into a character, a dot, a block or a tile. Nothing is read back
// to the processor, and the page gets no extra elements.
import * as THREE from 'three';
import { pixels } from '../_shared/pixels.js';
import { glyphs, scripts, LEVELS, VARIANTS } from './glyphs.js';

// The colours of the bird are numbers for the screen. Nothing converts them on the way.
THREE.ColorManagement.enabled = false;

// CSS pixels for one sample of the scene. A character cell is 2 samples wide and 4 high.
const PITCH = 4.5;
const FPS = 30;
const TURN = 24000; // ms for one full turn
// The size of a cell of each look, in samples. The order is the number of the look in the shader.
export const LOOKS = { classic: [2, 4], braille: [2, 4], dots: [3, 3], dither: [2, 2], tiles: [6, 6] };
const NAMES = Object.keys(LOOKS);
// The angle that shows the most of the bird. A still picture uses it, and the turn starts from it.
const BEST = -0.5;
const AROUND = [[1, 0], [-1, 0], [0, 1], [0, -1]];

const VERTEX = 'void main() { gl_Position = vec4(position.xy, 0., 1.); }';
const FRAGMENT = /* glsl */ `
uniform sampler2D tScene, tAtlas;
uniform vec2 uSize, uSamples, uAtlas; // canvas in device pixels, scene in samples, atlas in levels and variants
uniform float uPitch, uTime, uMix;   // uPitch: device pixels for one sample
uniform int uLook, uFrom;
uniform vec3 uPointer;               // the place in samples, and how strong it is
uniform vec3 uGhost;                 // the colour that the pointer wakes on empty ground

const vec3 LUMA = vec3(.299, .587, .114);

float hash(vec2 p) { return fract(sin(dot(p, vec2(127.1, 311.7))) * 43758.5453); }
float wake(vec2 at) { return uPointer.z * smoothstep(24., 3., distance(at, uPointer.xy)); }

// The 4 by 4 pattern of ordered dither, between 0 and 1.
float bayer(vec2 p) {
  vec2 a = mod(p, 2.), b = mod(floor(p / 2.), 2.);
  return ((a.x * 2. + a.y * 3. - a.x * a.y * 4.) * 4. + b.x * 2. + b.y * 3. - b.x * b.y * 4. + .5) / 16.;
}

// The scene at a place in samples. Near the pointer the bird is brighter and the empty ground shows marks.
vec4 scene(vec2 at) {
  vec4 s = texture2D(tScene, vec2(at.x, uSamples.y - at.y) / uSamples);
  float w = wake(at);
  s.rgb = s.rgb * (1. + .7 * w) + uGhost * w * (1. - s.a);
  s.a = max(s.a, w);
  return s;
}

// The mean of the samples of one cell: four taps, each one between samples.
vec4 mean(vec2 cell, vec2 n) {
  vec2 c = (cell + .5) * n, o = n * .25;
  return (scene(c - o) + scene(c + vec2(o.x, -o.y)) + scene(c + vec2(-o.x, o.y)) + scene(c + o)) * .25;
}

// A dark colour is lifted, so that it can be read on the dark ground.
vec3 tint(vec4 s) {
  vec3 c = s.rgb / max(s.a, .001);
  float top = max(c.r, max(c.g, c.b));
  return c * mix(.58, 1., min(top, 1.)) / max(top, .001);
}

float tone(vec4 s) { return pow(clamp(dot(s.rgb, LUMA) * 1.2, 0., 1.), .8); }

float glyph(float level, float variant, vec2 f) {
  vec2 uv = (vec2(level, variant) + clamp(f, 0., 1.)) / uAtlas;
  return texture2D(tAtlas, vec2(uv.x, 1. - uv.y)).r;
}

// Characters near the pointer change a few times a second.
float pick(vec2 cell, vec2 n) {
  float awake = step(.25, wake((cell + .5) * n));
  return floor(hash(cell + awake * floor(uTime * 9.)) * uAtlas.y);
}

vec4 classic(vec2 t) {
  vec2 n = vec2(2., 4.), cell = floor(t / n);
  vec4 s = mean(cell, n);
  float level = floor(tone(s) * (uAtlas.x - 1.) + .5);
  if (s.a > .3) level = max(level, 1.);
  float ink = glyph(level, pick(cell, n), fract(t / n));
  return vec4(tint(s) * ink, ink);
}

vec4 braille(vec2 t) {
  vec2 spot = floor(t);
  vec4 s = scene(spot + .5);
  float on = step(mix(.06, .78, bayer(spot)), tone(s)) * smoothstep(.42, .3, length(fract(t) - .5));
  return vec4(tint(s), 1.) * on;
}

vec4 dots(vec2 t) {
  vec2 n = vec2(3.), cell = floor(t / n);
  vec4 s = mean(cell, n);
  float r = .52 * sqrt(tone(s)), soft = .5 / (n.x * uPitch);
  return vec4(tint(s), 1.) * smoothstep(r + soft, r - soft, length(fract(t / n) - .5));
}

vec4 dither(vec2 t) {
  vec2 block = floor(t / 2.);
  vec4 s = scene(block * 2. + 1.);
  return vec4(tint(s), 1.) * step(mix(.08, .92, bayer(block)), tone(s));
}

vec4 tiles(vec2 t) {
  vec2 n = vec2(6.), cell = floor(t / n), f = fract(t / n);
  vec4 s = mean(cell, n);
  vec3 face = tint(s) * .92;
  // A character cell of 2 by 4 samples sits in the middle of the tile.
  vec2 g = (f * n - vec2(2., 1.)) / vec2(2., 4.);
  float inside = step(0., g.x) * step(g.x, 1.) * step(0., g.y) * step(g.y, 1.);
  float level = uAtlas.x - 1. - floor(hash(cell + 7.) * 4.);
  float ink = inside * glyph(level, pick(cell, n), g);
  vec3 letter = dot(face, LUMA) > .5 ? face * .28 : mix(face, vec3(1.), .72);
  // One pixel of ground stays between two tiles.
  float gap = step(1., f.x * n.x * uPitch) * step(1., f.y * n.y * uPitch);
  return vec4(mix(face, letter, ink), 1.) * smoothstep(.3, .5, s.a) * gap;
}

void main() {
  vec2 t = vec2(gl_FragCoord.x, uSize.y - gl_FragCoord.y) / uPitch;
  // A change of look goes block by block.
  int look = hash(floor(t / 12.)) < uMix ? uLook : uFrom;
  gl_FragColor = look == 0 ? classic(t) : look == 1 ? braille(t) : look == 2 ? dots(t) : look == 3 ? dither(t) : tiles(t);
}`;

/** How thick the bird is at each pixel: one cube at its edge, round in the middle. */
function thickness(list) {
  const at = new Map(list.map((p) => [`${p.x},${p.y}`, p]));
  const around = ({ x, y }) => AROUND.map(([i, j]) => at.get(`${x + i},${y + j}`));
  const far = new Map();
  let ring = list.filter((p) => around(p).some((q) => !q));
  for (let step = 1; ring.length; step += 1) {
    ring.forEach((p) => far.set(p, step));
    ring = [...new Set(ring.flatMap(around))].filter((p) => p && !far.has(p));
  }
  return (p) => 1 + 2.3 * Math.sqrt(far.get(p) - 1);
}

/** One box for each pixel of the bird on its branch. */
function cubes(id) {
  const { width, height, pixels: list } = pixels(id, { branch: true });
  const deep = thickness(list);
  const mesh = new THREE.InstancedMesh(new THREE.BoxGeometry(1, 1, 1), new THREE.MeshLambertMaterial(), list.length);
  const box = new THREE.Object3D();
  const color = new THREE.Color();
  list.forEach((p, i) => {
    box.position.set(p.x - width / 2 + 0.5, height / 2 - p.y - 0.5, 0);
    box.scale.set(1, 1, deep(p));
    box.updateMatrix();
    mesh.setMatrixAt(i, box.matrix);
    mesh.setColorAt(i, color.set(p.color));
  });
  return { mesh, width, height };
}

/** The bird in cubes with its light, and a camera that can see all of it. render.html uses this without the characters. */
export function stage(id = 'neeli') {
  const bird = cubes(id);
  const turn = new THREE.Group().add(bird.mesh);
  turn.rotation.x = 0.12;
  const sun = new THREE.DirectionalLight(0xffffff, 2.5);
  sun.position.set(-0.5, 0.8, 0.9);
  const world = new THREE.Scene().add(turn, sun, new THREE.HemisphereLight(0xffffff, 0x9aa0d8, 1.6));
  const camera = new THREE.PerspectiveCamera(26, 1, 1, 400);
  return {
    world, camera, width: bird.width, height: bird.height,
    /** `share` is the part of a full turn that is done, from 0 to 1. The turn is slow where the bird shows its side. */
    pose(share) {
      const a = share * 2 * Math.PI;
      turn.rotation.y = BEST + a - 0.36 * Math.sin(2 * a);
      turn.position.y = Math.sin(6 * a) * 0.3;
    },
    /** Moves the camera back until the whole bird is in a picture of this shape. */
    frame(aspect) {
      const half = Math.tan(THREE.MathUtils.degToRad(camera.fov / 2));
      camera.aspect = aspect;
      camera.position.z = Math.max((bird.height + 5) / (2 * half), (bird.width + 5) / (2 * half * aspect));
      camera.updateProjectionMatrix();
    },
  };
}

/**
 * Starts the scene in a canvas. It throws when the browser has no WebGL, and the caller keeps the still picture.
 * `still` draws one picture and no more. `onGrid` hears the size of the bird and of the grid.
 */
export function scene(canvas, { id = 'neeli', still = false, onGrid = () => {} } = {}) {
  const renderer = new THREE.WebGLRenderer({ canvas, alpha: true, antialias: false });
  renderer.outputColorSpace = THREE.LinearSRGBColorSpace;
  renderer.setClearColor(0x000000, 0);
  const ratio = Math.min(devicePixelRatio || 1, 2);
  renderer.setPixelRatio(ratio);
  // A whole number of device pixels for each character cell keeps the type sharp.
  const pitch = Math.max(2, Math.round(PITCH * ratio * 2) / 2);
  const cell = [pitch * 2, pitch * 4];
  const { world, camera, pose, frame, width, height } = stage(id);

  const small = new THREE.WebGLRenderTarget(2, 2, { minFilter: THREE.LinearFilter, magFilter: THREE.LinearFilter });
  const atlas = new THREE.CanvasTexture(glyphs(cell).canvas);
  atlas.minFilter = atlas.magFilter = THREE.LinearFilter;
  atlas.generateMipmaps = false;
  const uniforms = {
    tScene: { value: small.texture }, tAtlas: { value: atlas },
    uSize: { value: new THREE.Vector2() }, uSamples: { value: new THREE.Vector2() }, uAtlas: { value: new THREE.Vector2(LEVELS, VARIANTS) },
    uPitch: { value: pitch }, uTime: { value: 0 }, uMix: { value: 1 }, uLook: { value: 0 }, uFrom: { value: 0 },
    uPointer: { value: new THREE.Vector3() }, uGhost: { value: new THREE.Color(0x4a4f8c) },
  };
  const filter = new THREE.Mesh(new THREE.PlaneGeometry(2, 2), new THREE.ShaderMaterial({ uniforms, vertexShader: VERTEX, fragmentShader: FRAGMENT, transparent: true, depthTest: false }));
  filter.frustumCulled = false;
  const flat = new THREE.Camera();

  const pointer = { x: 0, y: 0, on: 0 };
  let look = 'classic';
  let last = 0;
  let running = false;

  function draw(time = last) {
    const spot = uniforms.uPointer.value;
    pose(still ? 0 : (time % TURN) / TURN);
    uniforms.uTime.value = time / 1000;
    uniforms.uMix.value = Math.min(1, uniforms.uMix.value + 0.09);
    spot.set(spot.x + (pointer.x - spot.x) * 0.2, spot.y + (pointer.y - spot.y) * 0.2, spot.z + (pointer.on - spot.z) * 0.12);
    renderer.setRenderTarget(small);
    renderer.clear();
    renderer.render(world, camera);
    renderer.setRenderTarget(null);
    renderer.render(filter, flat);
  }

  function step(time) {
    if (time - last < 1000 / FPS - 2) return;
    last = time;
    draw(time);
  }

  function tell() {
    const [w, h] = LOOKS[look];
    const { x, y } = uniforms.uSamples.value;
    onGrid({ look, cols: Math.floor(x / w), rows: Math.floor(y / h), width, height });
  }

  function fit() {
    const wide = canvas.clientWidth;
    const high = canvas.clientHeight;
    if (!wide || !high) return;
    renderer.setSize(wide, high, false);
    const samples = uniforms.uSamples.value.set(Math.ceil((wide * ratio) / pitch), Math.ceil((high * ratio) / pitch));
    uniforms.uSize.value.set(wide * ratio, high * ratio);
    small.setSize(samples.x, samples.y);
    frame(samples.x / samples.y);
    tell();
    if (!running) draw();
  }

  new ResizeObserver(fit).observe(canvas);
  fit();

  // The first picture is plain ASCII. The letters of Indian scripts join it when their fonts are here.
  scripts().then((here) => {
    atlas.image = glyphs(cell, here).canvas;
    atlas.needsUpdate = true;
    if (!running) draw();
  });

  if (!still) {
    canvas.addEventListener('pointermove', (event) => {
      const box = canvas.getBoundingClientRect();
      pointer.x = ((event.clientX - box.left) * ratio) / pitch;
      pointer.y = ((event.clientY - box.top) * ratio) / pitch;
      pointer.on = 1;
    });
    canvas.addEventListener('pointerleave', () => { pointer.on = 0; });
  }

  return {
    /** Starts and stops the turn. A stopped scene uses no power. */
    run(on) {
      running = on && !still;
      renderer.setAnimationLoop(running ? step : null);
    },
    look(name) {
      if (!(name in LOOKS) || name === look) return;
      uniforms.uFrom.value = NAMES.indexOf(look);
      uniforms.uLook.value = NAMES.indexOf(name);
      uniforms.uMix.value = running ? 0 : 1;
      look = name;
      tell();
      if (!running) draw();
    },
  };
}
