// Microphone to 16 kHz PCM. Echo cancellation keeps Dost from hearing its own voice. With `ignoreSound` it also takes away
// what every other program plays. A web view that is too old for "all" reads it as true.
export async function openMic(onFrame, deviceId = '', ignoreSound = true) {
  const audio = { channelCount: 1, echoCancellation: ignoreSound ? 'all' : true, noiseSuppression: true, autoGainControl: true };
  const open = (more) => navigator.mediaDevices.getUserMedia({ audio: { ...audio, ...more } });
  // A device that is gone or busy must not make Dost deaf. A refused permission is the same for every device.
  const stream = await (deviceId ? open({ deviceId: { exact: deviceId } }).catch((error) => {
    if (error.name === 'NotAllowedError') throw error;
    return open();
  }) : open());
  const ctx = new AudioContext({ sampleRate: 16000 });
  await ctx.audioWorklet.addModule(new URL('./pcm-worklet.js', import.meta.url));
  const node = new AudioWorkletNode(ctx, 'pcm-worklet', { numberOfOutputs: 0 });
  node.port.onmessage = ({ data }) => onFrame(data.pcm, data.level);
  ctx.createMediaStreamSource(stream).connect(node);
  await ctx.resume();
  return {
    ignoresSound: stream.getAudioTracks()[0].getSettings().echoCancellation === 'all',
    close() {
      node.port.onmessage = null;
      stream.getTracks().forEach((track) => track.stop());
      ctx.close();
    },
  };
}

/** Says what is wrong with the microphone and what helps. `where` is the place in which the user can allow it. */
export function micProblem(error, where = navigator.userAgent.includes('Windows') ? 'the Windows privacy settings' : 'the sound settings of the system') {
  const helps = {
    NotFoundError: 'No microphone found. Connect one.',
    NotAllowedError: `Dost may not use the microphone. Allow it in ${where}.`,
    SecurityError: `Dost may not use the microphone. Allow it in ${where}.`,
    NotReadableError: 'The microphone does not answer. Another program may use it: close that program, or choose another microphone in the settings.',
    AbortError: 'The microphone does not answer. Another program may use it: close that program, or choose another microphone in the settings.',
  };
  return helps[error.name] ?? `The microphone did not start (${error.name}). Choose another one in the settings.`;
}

/** Only for the extension: a side panel cannot ask for the microphone, so its settings page does. */
export async function micState() {
  return (await navigator.permissions.query({ name: 'microphone' })).state;
}
