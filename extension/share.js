// The door from a page of the extension to its service worker, which talks to the other devices of the user.
const PAUSE = 5000;

export async function share(change) {
  const { value, error } = await chrome.runtime.sendMessage({ ...change, type: 'devices' });
  if (error) throw new Error(error);
  return value;
}

/** Gives `handler` the state now and every five seconds, while the page is open. `on()` false: not this time. */
export async function follow(handler, on = () => true) {
  for (;;) {
    if (on()) await share({ do: 'look' }).then(handler, (error) => console.warn('The other devices:', error.message));
    await new Promise((done) => { setTimeout(done, PAUSE); });
  }
}
