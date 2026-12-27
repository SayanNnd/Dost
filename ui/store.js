// The large things of the chats: pictures and meetings. They stay in the storage of this window, on this computer.
let opened;
const store = () => opened ??= new Promise((done, fail) => {
  const ask = indexedDB.open('dost', 1);
  ask.onupgradeneeded = () => ask.result.createObjectStore('things');
  ask.onsuccess = () => done(ask.result);
  ask.onerror = () => { opened = null; fail(ask.error); };
});

async function use(mode, work) {
  const run = (await store()).transaction('things', mode);
  const ask = work(run.objectStore('things'));
  return new Promise((done, fail) => {
    run.oncomplete = () => done(ask.result);
    run.onerror = run.onabort = () => fail(run.error);
  });
}

export const keep = (id, thing) => use('readwrite', (s) => s.put(thing, id));
export const find = (id) => use('readonly', (s) => s.get(id));

/** Deletes everything that is not used any more. It asks again for each one, because a new message can come in the meantime. */
export async function sweep(used) {
  for (const id of await use('readonly', (s) => s.getAllKeys())) {
    if (!used(id)) await use('readwrite', (s) => s.delete(id));
  }
}
