// The only door between the pages and the app. capabilities/*.json says which page may call what.
const { Channel, invoke } = window.__TAURI__.core;

/** The words for the place where Dost runs. The phone brings its own: mobile/page/phone.js. */
export const place = {
  device: 'computer', bird: 'at the top of the screen', example: 'Notepad kholo aur shopping list likho', microphone: 'the Windows privacy settings', touch: false,
  ...window.DOST_PLACE,
};

/** Problems arrive as text. */
export const plain = (error) => error?.message ?? String(error);

export const ask = (name, value) => invoke(name, { value });

/** A file goes as bytes, and the app answers. */
export const upload = (name, bytes) => invoke(name, bytes);

/** A file with a name. The bytes are the body, so the name goes in a header. */
export const attach = (name, file, bytes) => invoke(name, bytes, { headers: { 'x-name': encodeURIComponent(file) } });

/** Asks for the bytes of a file. */
export const bytes = (name) => invoke(name);

/** The present state at once, and then each change. */
export function follow(name, handler) {
  const channel = new Channel();
  channel.onmessage = handler;
  invoke(name, { channel }).catch((error) => console.warn(name, plain(error)));
}

/** Sound goes as bytes and everything else as JSON. */
export function send(name, value = null) {
  invoke(name.replaceAll('-', '_'), value instanceof Uint8Array ? value : { value }).catch((error) => console.warn(name, plain(error)));
}

/** A conversation with Sarvam 105B. `show` gets each piece of the answer. Ends when the answer does. */
export function converse(lines, show) {
  const channel = new Channel();
  channel.onmessage = show;
  return invoke('chat', { value: lines, channel });
}

/** Calls the handler for everything that the engine shows. The app starts the engine after this. */
export function connect(handler) {
  const channel = new Channel();
  channel.onmessage = (message) => {
    if (!(message instanceof ArrayBuffer)) return handler(message.type, message.payload);
    // A block of the voice: four bytes for the number of the sentence, then 16-bit samples.
    handler('voice', { id: new DataView(message).getUint32(0, true), block: new Int16Array(message, 4) });
  };
  invoke('connect', { channel });
}
