// Checks the data of every bird against what the painter (ui/bird.js) can draw.
//   node design/mascots/check.mjs            the app's birds and every group that is there
//   node design/mascots/check.mjs group-a    one group
import fs from 'node:fs';
import { BIRDS } from '../../ui/birds.js';

const WIDTH = 30;
const HEIGHT = 32; // A tail may hang under the branch. Without the branch the canvas ends at line 25.
const LETTERS = /^[HhiWwvCclBbFTkmj.]*$/;
const COLOR = /^#[0-9a-f]{6}$/i;
const faults = [];

function check(id, look, from) {
  const fault = (text) => faults.push(`${from} ${id}: ${text}`);
  if (!/^[a-z]+$/.test(id)) fault('the id is small letters only');
  if (!look.name || !look.about) fault('name and about are needed');
  for (const part of ['head', 'wing', 'chest', 'beak', 'face', 'extra']) if (!COLOR.test(look.colors?.[part])) fault(`colors.${part} is not #rrggbb`);
  const blocks = { body: look.body, head: look.head, ...(look.back && { back: look.back }) };
  for (const [part, block] of Object.entries(blocks)) {
    if (!Number.isInteger(block?.y) || !block.rows?.length) { fault(`${part} needs y and rows`); continue; }
    if (block.y < 0 || block.y + block.rows.length > HEIGHT) fault(`${part} leaves the canvas (${HEIGHT} lines)`);
    block.rows.forEach((row, i) => {
      if (row.length > WIDTH) fault(`${part} row ${i} is ${row.length} wide (${WIDTH} at most)`);
      if (!LETTERS.test(row)) fault(`${part} row ${i} has a letter that the painter does not know`);
    });
  }
  if (![2, 3].includes(look.eye) || !look.eyes?.length) fault('eye is 2 or 3, and eyes has one place or more');
  const { beak, crest } = look;
  if (!beak?.shut?.length || !beak?.open?.length) fault('beak needs shut and open');
  // The painter doubles the last mouth line for a wide beak, and stops without one.
  else if (!beak.open.some((row) => row.includes('m'))) fault('beak.open needs a line with m');
  if (!(crest == null || crest === 'crown' || (Array.isArray(crest) && crest.length === 2))) fault('crest is [x, y], "crown" or null');
}

const asked = process.argv.slice(2);
if (!asked.length) for (const [id, look] of Object.entries(BIRDS)) check(id, look, 'app');
for (const group of asked.length ? asked : ['group-a', 'group-b', 'group-c', 'group-d']) {
  const file = new URL(`./sprites/${group}.js`, import.meta.url);
  if (!fs.existsSync(file)) { if (asked.length) faults.push(`${group}: no such file`); continue; }
  const birds = (await import(file)).default;
  for (const [id, look] of Object.entries(birds)) {
    if (BIRDS[id]) faults.push(`${group} ${id}: the app has a bird with this id`);
    check(id, look, group);
  }
  console.log(`${group}: ${Object.keys(birds).join(', ')}`);
}
console.log(faults.length ? faults.join('\n') : 'ok');
process.exit(faults.length ? 1 : 0);
