// The characters that the page draws with, from light to heavy. The order comes from a count of the ink in each
// character, not from a guess, so a letter of an Indian script sits next to a sign that is just as dark.
// Signs, digits and Latin letters fill one cell. A letter of an Indian script fills two, as in a terminal.

const MONO = '"Geist Mono", ui-monospace, monospace';
// Signs and digits are what Dost itself writes: [6], {ref: 6}.
const SIGNS = [...' .:-=+*#%@[]{}'].map((char) => ({ char, family: MONO }));
const DIGITS = [...'0123456789'].map((char) => ({ char, family: MONO }));
const LATIN = [...'abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ'].map((char) => ({ char, family: MONO }));
// Letters that stay clear when they are small. The first group is दोस्त without its marks.
const SCRIPTS = [
  { family: '"Anek Devanagari"', letters: 'दसतअकमहगनर' },
  { family: '"Anek Tamil"', letters: 'தமகபநடஅவ' },
  { family: '"Anek Bangla"', letters: 'বকদমঅতসহ' },
  { family: '"Anek Gurmukhi"', letters: 'ਕਸਮਦਅਹਗਤ' },
];

export const LEVELS = 10;
export const VARIANTS = 6;
export const WIDES = 4;
// How far the ink of a character may be from the ink of its level, as a share of the darkest sign.
const FIT = 0.14;

/** The scripts whose fonts arrived. With none of them the page draws in plain ASCII. */
export async function scripts() {
  await document.fonts.load(`500 16px ${MONO}`).catch(() => []);
  const here = await Promise.all(SCRIPTS.map(async ({ family, letters }) => {
    const faces = await document.fonts.load(`500 16px ${family}`, letters).catch(() => []);
    return faces.length ? [...letters].map((char) => ({ char, family, wide: true })) : null;
  }));
  return here.filter(Boolean);
}

const fitted = new Map();

/** The font that keeps a character inside its cells. A wide letter starts larger, because it has two cells. */
function fit(pen, { char, family, wide }, width, height) {
  const key = `${char} ${width} ${height}`;
  if (!fitted.has(key)) {
    const size = height * (wide ? 0.98 : 0.8);
    pen.font = `500 ${size}px ${family}`;
    const is = pen.measureText(char);
    const room = (wide ? 2 : 1) * width * 0.96;
    const scale = Math.min(1, room / is.width, (height * 0.74) / is.actualBoundingBoxAscent, (height * 0.21) / Math.max(is.actualBoundingBoxDescent, 0.01));
    fitted.set(key, `500 ${size * scale}px ${family}`);
  }
  return fitted.get(key);
}

/** One character in the middle of its cell, or of its two cells, on the line that all characters share. */
export function put(pen, glyph, x, y, width, height) {
  pen.font = fit(pen, glyph, width, height);
  pen.fillText(glyph.char, x + (glyph.wide ? width : width / 2), y + height * 0.77);
}

/** The share of its cells that each character of a group fills. */
function weigh(pen, group, width, height) {
  return group.map((glyph) => {
    const wide = glyph.wide ? 2 * width : width;
    pen.clearRect(0, 0, 2 * width, height);
    put(pen, glyph, 0, 0, width, height);
    const { data } = pen.getImageData(0, 0, wide, height);
    let ink = 0;
    for (let i = 3; i < data.length; i += 4) ink += data[i];
    return { ...glyph, ink: ink / (255 * wide * height) };
  });
}

/** The characters of a group whose ink is within `reach` of a level, the best first. */
function near(group, want, reach, count) {
  return group.filter((c) => Math.abs(c.ink - want) <= reach)
    .sort((a, b) => Math.abs(a.ink - want) - Math.abs(b.ink - want)).slice(0, count);
}

const fill = (some, count) => Array.from({ length: count }, (_, i) => some[i % some.length]);

/**
 * The ramp, and two pictures of it for the shader: a column for each level, a row for each variant.
 * `cell` is the size of a character cell in device pixels. `scriptsHere` comes from scripts().
 * `levels[i]` are the characters of one cell, `wides[i]` the letters of two cells: an empty list where none fits.
 */
export function glyphs([width, height], scriptsHere = []) {
  const narrow = Object.assign(document.createElement('canvas'), { width: LEVELS * width, height: VARIANTS * height });
  const wide = Object.assign(document.createElement('canvas'), { width: LEVELS * 2 * width, height: WIDES * height });
  const pen = narrow.getContext('2d', { willReadFrequently: true });
  pen.textAlign = 'center';
  pen.fillStyle = '#fff';
  const [signs, digits, latin] = [SIGNS, DIGITS, LATIN].map((group) => weigh(pen, group, width, height));
  const letters = scriptsHere.map((group) => weigh(pen, group, width, height));
  const most = Math.max(...signs.map((c) => c.ink));
  const reach = FIT * most;
  const wants = Array.from({ length: LEVELS }, (_, level) => (most * level) / (LEVELS - 1));
  // A level always has its nearest sign. A digit and Latin letters join it where their ink fits.
  const levels = wants.map((want) => fill([...near(signs, want, Infinity, 1), ...near(digits, want, reach, 1), ...near(latin, want, reach, VARIANTS - 2)], VARIANTS));
  // One letter from each script, where a script has a letter with this much ink.
  const wides = wants.map((want) => letters.flatMap((group) => near(group, want, reach, 1))).map((some) => (some.length ? fill(some, WIDES) : []));

  pen.clearRect(0, 0, narrow.width, narrow.height);
  levels.forEach((level, i) => level.forEach((glyph, j) => put(pen, glyph, i * width, j * height, width, height)));
  const pen2 = wide.getContext('2d');
  pen2.textAlign = 'center';
  pen2.fillStyle = '#fff';
  wides.forEach((level, i) => level.forEach((glyph, j) => put(pen2, glyph, i * 2 * width, j * height, width, height)));
  return { narrow, wide, levels, wides };
}
