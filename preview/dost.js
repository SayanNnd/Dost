// Takes the place of extension/wasm/dost.js, which Rust makes.
const { start, answer, tables: real, tone, voice } = window.preview;
export { voice };
export const remembered = async (change) => window.preview.memory(change);
let known;
export default async function init() { known = await real(); }
export const tables = () => ({ ...known, defaults: window.preview.defaults, earlier: {} });
export const sample = async (_, play) => play(tone());

export class Dost {
  constructor(settings, emit, hands) {
    this.emit = emit;
    this.hands = hands;
  }
  async start() { start(this.emit, () => this.hands(1, 'fillPrivate', [1])); }
  listen() {}
  audio() {}
  talk() { answer('talk'); }
  submit(text) { answer('submit', text); }
  press(button) { answer('press', button); }
  stopListening() { answer('quiet'); }
  changeList(change) { answer('change-list', change); }
  lookLater() {}
  async removeLater(id) { answer('remove-later', id); }
}
