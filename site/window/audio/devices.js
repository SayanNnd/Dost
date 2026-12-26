// The microphone and the speaker that the user chose. The number of a device means something only to this
// web view, so the choice stays in its storage. The settings window writes it, and the floating window reads it.
const KEY = 'audio-devices';
const DEFAULT = { mic: null, speaker: null, ignoreSound: true };

/** { mic, speaker }, each { id, label } or null for the default of the system. `ignoreSound`: do not hear what the computer plays. */
export function chosen() {
  try {
    return { ...DEFAULT, ...JSON.parse(localStorage.getItem(KEY)) };
  } catch {
    return { ...DEFAULT };
  }
}

export function choose(devices) {
  localStorage.setItem(KEY, JSON.stringify(devices));
}

/** Calls back when another window saves a choice, or when a device comes or goes. */
export function onChange(callback) {
  addEventListener('storage', ({ key }) => { if (key === KEY) callback(); });
  navigator.mediaDevices?.addEventListener('devicechange', callback);
}

/** The devices of one kind. Without permission for the microphone they have no names, so the list is empty. */
export async function list(kind) {
  const all = await navigator.mediaDevices.enumerateDevices().catch(() => []);
  return all
    .filter((d) => d.kind === kind && d.label && !['', 'default', 'communications'].includes(d.deviceId))
    .map((d) => ({ id: d.deviceId, label: d.label }));
}

/** The number of a chosen device when it is there now, or '' for the default. A device can come back with a new number. */
export async function find(kind, device) {
  if (!device) return '';
  const all = await list(kind);
  return (all.find((d) => d.id === device.id) ?? all.find((d) => d.label === device.label))?.id ?? '';
}
