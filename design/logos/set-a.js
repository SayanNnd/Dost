// Set A, logos 01 to 10: bird and voice. Sketch round: marks only.
const s = (id, file, name, tile = '#ffeccb') => ({ id, name, idea: 'sketch', logo: file, mark: file, tile });
export default [
  s('01b', '01-pixel-head/s-b.svg', 'Pixel head, beak 2'),
  s('01d', '01-pixel-head/s-d.svg', 'Pixel head, crest up'),
  s('02c', '02-beak-bubble/s-c.svg', 'Bubble'),
  s('03c', '03-sound-bird/s-c.svg', 'Quote pair', '#ff7a1a'),
  s('03d', '03-sound-bird/s-d.svg', 'Quote pair, two'),
  s('04a', '04-d-bird/mark.svg', 'd bird', '#ff7a1a'),
  s('05c', '05-two-eyes/s-c.svg', 'Two eyes, tile', '#ff7a1a'),
  s('06b', '06-space-key/s-b.svg', 'On space'),
  s('07d', '07-mic-bird/s-d.svg', 'Mic bird', '#ff7a1a'),
  s('08b', '08-key-cut/s-b.svg', 'Tick bird'),
  s('08c', '08-key-cut/s-c.svg', 'Bar beak'),
  s('08d', '08-key-cut/s-d.svg', 'Da bird', '#ff7a1a'),
  s('09b', '09-feather/s-b.svg', 'Nicked pointer', '#ff7a1a'),
  s('09c', '09-feather/s-c.svg', 'Leaf feather', '#ff7a1a'),
  s('10d', '10-stamp/s-d.svg', 'Stamp 5x5', '#ff7a1a'),
  s('10e', '10-stamp/s-e.svg', 'Stamp lean', '#ff7a1a'),
];
