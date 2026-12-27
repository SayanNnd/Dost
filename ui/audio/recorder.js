// Records a meeting as plain sound of 16 kHz: the only form that the batch service of Sarvam reads right (see meetings.rs).
// The pieces go to the app at once, so nothing is lost when this page goes away.
const RATE = 16000;
const FRAMES = 30; // One piece is 30 frames of 100 ms.
const QUIET = 0.0015; // Even a silent room is louder than a microphone that is off.

/** `sound(number, bytes)` sends one piece and resolves when the app has it. `ended(pieces, why)` comes once, after the last piece.
 *  `level(value)` gets how loud it is, for each frame. */
export async function record(deviceId, sound, ended, level = () => {}) {
  // Echo cancellation is off: it would take away the people who speak through the speakers of this computer.
  const audio = { channelCount: 1, echoCancellation: false, noiseSuppression: true, autoGainControl: true };
  const open = (more) => navigator.mediaDevices.getUserMedia({ audio: { ...audio, ...more } });
  const stream = await (deviceId ? open({ deviceId: { exact: deviceId } }).catch((error) => {
    if (error.name === 'NotAllowedError') throw error;
    return open();
  }) : open());
  const ctx = new AudioContext({ sampleRate: RATE });
  await ctx.audioWorklet.addModule(new URL('./pcm-worklet.js', import.meta.url));
  const node = new AudioWorkletNode(ctx, 'pcm-worklet', { numberOfOutputs: 0 });
  let frames = [];
  let pieces = 0;
  let sent = Promise.resolve();
  let over = false;
  const flush = () => {
    if (!frames.length) return;
    const bytes = new Uint8Array(frames.reduce((n, f) => n + f.byteLength, 0));
    let at = 0;
    for (const frame of frames) { bytes.set(new Uint8Array(frame), at); at += frame.byteLength; }
    frames = [];
    const number = pieces++;
    sent = sent.then(() => sound(number, bytes)).catch(() => {});
  };
  node.port.onmessage = ({ data }) => {
    if (over) return;
    frames.push(data.pcm);
    level(data.level);
    if (frames.length === FRAMES) flush();
  };
  const end = async (why = '') => {
    if (over) return;
    over = true;
    flush();
    stream.getTracks().forEach((track) => track.stop());
    ctx.close();
    await sent;
    ended(pieces, why);
  };
  stream.getAudioTracks()[0].onended = () => end('The microphone went away. Dost kept the part before that.');
  ctx.createMediaStreamSource(stream).connect(node);
  await ctx.resume();
  return { stop: () => end() };
}

export const isQuiet = (level) => level < QUIET;

/** Makes the same plain sound of a file that the user chose. The web view reads MP3, M4A, MP4, WAV, WebM, OGG and FLAC. */
export async function toWav(file) {
  const ctx = new OfflineAudioContext(1, 1, RATE);
  let sound;
  try {
    sound = await ctx.decodeAudioData(await file.arrayBuffer());
  } catch {
    throw new Error('This file cannot be read as a recording. Choose an MP3, M4A, MP4, WAV, WebM, OGG or FLAC file.');
  }
  const bytes = new Uint8Array(44 + sound.length * 2);
  const view = new DataView(bytes.buffer);
  const word = (at, text) => { for (let i = 0; i < 4; i++) view.setUint8(at + i, text.charCodeAt(i)); };
  word(0, 'RIFF'); view.setUint32(4, 36 + sound.length * 2, true); word(8, 'WAVE'); word(12, 'fmt ');
  view.setUint32(16, 16, true); view.setUint16(20, 1, true); view.setUint16(22, 1, true); view.setUint32(24, RATE, true);
  view.setUint32(28, RATE * 2, true); view.setUint16(32, 2, true); view.setUint16(34, 16, true);
  word(36, 'data'); view.setUint32(40, sound.length * 2, true);
  const samples = new Int16Array(bytes.buffer, 44);
  const channels = Array.from({ length: sound.numberOfChannels }, (_, i) => sound.getChannelData(i));
  for (let i = 0; i < samples.length; i++) {
    let sum = 0;
    for (const channel of channels) sum += channel[i];
    samples[i] = Math.max(-1, Math.min(1, sum / channels.length)) * 0x7fff;
  }
  return bytes;
}

/** How long a file is, without reading all of it. 0 when it does not say so. */
export const lengthOf = (file) => new Promise((done) => {
  const url = URL.createObjectURL(file);
  const media = document.createElement('video');
  const end = (seconds) => { URL.revokeObjectURL(url); done(Number.isFinite(seconds) ? seconds : 0); };
  media.preload = 'metadata';
  media.onloadedmetadata = () => end(media.duration);
  media.onerror = () => end(0);
  media.src = url;
});

/** 754 seconds are 12:34. */
export const time = (seconds) => {
  const all = Math.max(0, Math.floor(seconds));
  const two = (n) => String(n).padStart(2, '0');
  return all >= 3600 ? `${Math.floor(all / 3600)}:${two(Math.floor(all / 60) % 60)}:${two(all % 60)}` : `${Math.floor(all / 60)}:${two(all % 60)}`;
};
