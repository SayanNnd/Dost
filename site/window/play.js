// This page is the floating window of Dost v0.1, with its own files. In the app, Rust talks to it. Here the site does, through `play`.
// Nothing here can listen, speak or send: the microphone is shut and every message stays in the page.
(() => {
  let channel;
  const waiting = [];
  const tell = (name, value) => parent.dostWindow?.(name, value);
  window.play = (type, payload) => (channel ? channel.onmessage({ type, payload }) : waiting.push([type, payload]));
  if (navigator.mediaDevices) navigator.mediaDevices.getUserMedia = () => Promise.reject(new DOMException('Not on this page', 'NotAllowedError'));
  window.__TAURI__ = {
    core: {
      Channel: class {},
      async invoke(name, args) {
        if (name !== 'connect') return tell(name, args?.value);
        channel = args.channel;
        waiting.splice(0).forEach(([type, payload]) => window.play(type, payload));
        tell('ready');
      },
    },
  };
})();
