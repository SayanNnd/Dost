// Draws a picture as a grid of letters from Indian scripts, on one canvas.
// Each script gets a ramp: its letters ordered from light to dense by the ink that each one leaves,
// measured once on a canvas. A space and two light marks are the lightest steps.

export const SCRIPTS = {
  hi: { font: 'Noto Sans Devanagari', letters: 'अआइईउऊएऐओऔकखगघङचछजझञटठडढणतथदधनपफबभमयरलवशषसह' },
  bn: { font: 'Noto Sans Bengali', letters: 'অআইঈউঊএঐওঔকখগঘঙচছজঝঞটঠডঢণতথদধনপফবভমযরলশষসহ' },
  ta: { font: 'Noto Sans Tamil', letters: 'அஆஇஈஉஊஎஏஐஒஓஔகஙசஞடணதநபமயரலவழளறன' },
  te: { font: 'Noto Sans Telugu', letters: 'అఆఇఈఉఊఎఏఐఒఓఔకఖగఘఙచఛజఝఞటఠడఢణతథదధనపఫబభమయరలవశషసహళ' },
  kn: { font: 'Noto Sans Kannada', letters: 'ಅಆಇಈಉಊಎಏಐಒಓಔಕಖಗಘಙಚಛಜಝಞಟಠಡಢಣತಥದಧನಪಫಬಭಮಯರಲವಶಷಸಹಳ' },
  ml: { font: 'Noto Sans Malayalam', letters: 'അആഇഈഉഊഎഏഐഒഓഔകഖഗഘങചഛജഝഞടഠഡഢണതഥദധനപഫബഭമയരലവശഷസഹളഴറ' },
  gu: { font: 'Noto Sans Gujarati', letters: 'અઆઇઈઉઊએઐઓઔકખગઘઙચછજઝઞટઠડઢણતથદધનપફબભમયરલવશષસહળ' },
  pa: { font: 'Noto Sans Gurmukhi', letters: 'ਅਆਇਈਉਊਏਐਓਔਕਖਗਘਙਚਛਜਝਞਟਠਡਢਣਤਥਦਧਨਪਫਬਭਮਯਰਲਵੜਸਹ' },
  or: { font: 'Noto Sans Oriya', letters: 'ଅଆଇଈଉଊଏଐଓଔକଖଗଘଙଚଛଜଝଞଟଠଡଢଣତଥଦଧନପଫବଭମଯରଲଶଷସହ' },
};
export const ORDER = Object.keys(SCRIPTS);
const MARKS = ['·', '।']; // a middle dot and the danda: thin marks for the lightest steps
const LEVELS = 9; // steps of letters above the marks
const SIZE = 48; // px at which the ink is measured
const FIT = 1.08; // a letter may be this many cells wide before it is drawn smaller

/** Loads the fonts and measures the ramps. Resolves to `{ hi: [{ text, scale }, ...], bn: ... }`, lightest first. */
export async function measure() {
  const weights = [400, 500, 600];
  await Promise.all(ORDER.flatMap((key) => weights.map((weight) => document.fonts.load(`${weight} ${SIZE}px "${SCRIPTS[key].font}"`, SCRIPTS[key].letters + MARKS.join('')))));
  const canvas = document.createElement('canvas');
  canvas.width = canvas.height = SIZE * 2;
  const pen = canvas.getContext('2d', { willReadFrequently: true });
  const ink = (text, font) => {
    pen.clearRect(0, 0, SIZE * 2, SIZE * 2);
    pen.font = `400 ${SIZE * 0.8}px "${font}"`;
    const scale = Math.min(1, (SIZE * FIT) / pen.measureText(text).width);
    pen.font = `400 ${SIZE * 0.8 * scale}px "${font}"`;
    pen.textAlign = 'center';
    pen.textBaseline = 'middle';
    pen.fillText(text, SIZE, SIZE);
    const { data } = pen.getImageData(SIZE / 2, SIZE / 2, SIZE, SIZE);
    let sum = 0;
    for (let i = 3; i < data.length; i += 4) sum += data[i];
    return { text, scale, ink: sum / (255 * SIZE * SIZE) };
  };
  const table = {};
  for (const key of ORDER) {
    const { font, letters } = SCRIPTS[key];
    const sorted = [...letters].map((letter) => ink(letter, font)).sort((a, b) => a.ink - b.ink);
    const marks = MARKS.map((mark) => ink(mark, font)).sort((a, b) => a.ink - b.ink);
    // Letters that leave the same ink share a step, so neighbouring cells do not repeat one letter.
    const low = sorted[0].ink;
    const high = sorted.at(-1).ink;
    const steps = Array.from({ length: LEVELS }, () => []);
    for (const letter of sorted) steps[Math.min(LEVELS - 1, Math.floor(((letter.ink - low) / (high - low)) * LEVELS))].push(letter);
    table[key] = [[{ text: '', scale: 1, ink: 0 }], ...marks.map((mark) => [mark]), ...steps.filter((step) => step.length)];
  }
  return table;
}

const hash = (a, b) => {
  let h = (a * 374761393 + b * 668265263) | 0;
  h = Math.imul(h ^ (h >>> 13), 1274126177);
  return (h ^ (h >>> 16)) >>> 0;
};

/**
 * Draws `cols` x `rows` cells of `cell` px (in canvas pixels) into `pen`.
 * `cellAt(c, r)` returns null for an empty cell, or `{ value: 0..1, script: 'hi', color: '#rrggbb', weight? }`.
 * `size` is the height of a letter as a share of the cell.
 * `seed` changes which letter of a step a cell shows, so a field can shimmer without changing its shape.
 */
export function draw(pen, table, { cols, rows, cell, cellAt, seed = 0, x = 0, y = 0, size = 0.8, weight = 400 }) {
  // Cells are grouped by font first, because changing the font of a canvas is slow and letters change size.
  const groups = new Map();
  for (let r = 0; r < rows; r += 1) {
    for (let c = 0; c < cols; c += 1) {
      const it = cellAt(c, r);
      if (!it || it.value <= 0) continue;
      const script = table[it.script] ? it.script : 'hi';
      const ramp = table[script];
      const step = ramp[Math.min(ramp.length - 1, Math.floor(it.value * ramp.length))];
      const letter = step[hash(c + seed * 7, r + seed * 13) % step.length];
      if (!letter.text) continue;
      const font = `${it.weight ?? weight} ${(cell * size * letter.scale).toFixed(1)}px "${SCRIPTS[script].font}"`;
      if (!groups.has(font)) groups.set(font, []);
      groups.get(font).push(letter.text, x + (c + 0.5) * cell, y + (r + 0.55) * cell, it.color);
    }
  }
  pen.textAlign = 'center';
  pen.textBaseline = 'middle';
  for (const [font, list] of groups) {
    pen.font = font;
    for (let i = 0; i < list.length; i += 4) {
      pen.fillStyle = list[i + 3];
      pen.fillText(list[i], list[i + 1], list[i + 2]);
    }
  }
}
