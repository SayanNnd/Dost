// The service worker opens Dost, rings when a saved task is due, and shares the list with the other devices of the user. The conversation
// itself runs in the panel.
import init, { Shared } from './wasm/dost.js';

const PERIOD = { none: undefined, daily: 1440, weekly: 10080 };

const saved = async () => (await chrome.storage.local.get('later')).later || [];

chrome.runtime.onInstalled.addListener(({ reason }) => {
  chrome.sidePanel.setPanelBehavior({ openPanelOnActionClick: true });
  if (reason === 'install') chrome.runtime.openOptionsPage();
});

chrome.commands.onCommand.addListener((command, tab) => {
  if (command !== 'talk') return;
  // Chrome opens the panel only during the key press, so do not wait for anything before this call.
  chrome.sidePanel.open({ windowId: tab?.windowId ?? chrome.windows.WINDOW_ID_CURRENT })
    .catch((error) => console.warn('Could not open the panel:', error.message));
  // A panel that is already open starts or stops listening. A new one starts by itself.
  chrome.runtime.sendMessage({ type: 'talk' }).catch(() => {});
});

const ring = (task) => chrome.notifications.create(task.id, {
  type: 'basic',
  iconUrl: chrome.runtime.getURL('app/icons/128.png'),
  title: 'Dost: it is time',
  message: task.task,
  buttons: [{ title: 'Open Dost' }],
  requireInteraction: true,
});

// One alarm for each saved task. A task that Dost took or the user removed loses its alarm and its notification.
chrome.storage.onChanged.addListener(async ({ later: change }) => {
  if (!change) return;
  const now = new Map((change.newValue || []).map((t) => [t.id, t]));
  for (const { id, at } of change.oldValue || []) {
    if (now.get(id)?.at === at) continue;
    await chrome.alarms.clear(id);
    chrome.notifications.clear(id);
  }
  const before = new Map((change.oldValue || []).map((t) => [t.id, t.at]));
  for (const { id, at, repeat } of now.values()) {
    if (before.get(id) !== at) await chrome.alarms.create(id, { when: at, periodInMinutes: PERIOD[repeat] });
  }
});

chrome.alarms.onAlarm.addListener(async ({ name }) => {
  const task = (await saved()).find((t) => t.id === name && t.at <= Date.now() + 1000);
  if (task) ring(task);
});

// Alarms do not ring while Chrome is closed. Show what was missed.
chrome.runtime.onStartup.addListener(async () => {
  for (const task of await saved()) if (task.at <= Date.now()) ring(task);
});

// The panel reads a website in a tab behind the others and closes it by itself. When the panel closes first, this closes the tab.
chrome.runtime.onConnect.addListener((port) => {
  const [kind, tab] = port.name.split(' ');
  if (kind === 'reader') port.onDisconnect.addListener(() => chrome.tabs.remove(Number(tab)).catch(() => {}));
});

// ---------------------------------------------------------------- the other devices
// Only this worker talks to their server, so two open pages cannot send the same thing twice. Without a link, nothing of this loads.
const LOOK = 'devices';
const isLinked = async () => Boolean((await chrome.storage.local.get('linked')).linked);

let shared = null;
const devices = () => {
  shared ??= Promise.all([chrome.storage.local.get('devices'), init()]).then(([{ devices: saved }]) => new Shared(saved));
  shared.catch(() => { shared = null; });
  return shared;
};

async function act(change) {
  const answer = await (await devices()).act(change);
  // Reminders come also while no page of Dost is open.
  if (!answer.state.me) await chrome.alarms.clear(LOOK);
  else if (!(await chrome.alarms.get(LOOK))) await chrome.alarms.create(LOOK, { periodInMinutes: 1 });
  return answer;
}
const look = async () => { if (await isLinked()) await act({ do: 'look' }); };
const quietly = (work) => work.catch((error) => console.warn('The other devices:', error.message));

chrome.alarms.onAlarm.addListener(({ name }) => { if (name === LOOK) quietly(look()); });
chrome.runtime.onStartup.addListener(() => quietly(look()));

// The user, Dost or this worker changed the list. `Shared` knows its own changes.
chrome.storage.onChanged.addListener(({ later: change }) => {
  if (change) quietly((async () => { if (await isLinked()) await (await devices()).changed(change.oldValue ?? [], change.newValue ?? []); })());
});

// The settings page and the panel ask here: share.js.
chrome.runtime.onMessage.addListener((message, _, answer) => {
  if (message.type !== 'devices') return false;
  act(message).then((value) => answer({ value }), (error) => answer({ error: error.message }));
  return true; // The answer comes later.
});

/** A click on a notification may not open the side panel, so Dost gets its own small window. It offers what is due by itself. */
function open(id) {
  chrome.notifications.clear(id);
  chrome.windows.create({ url: 'extension/panel/panel.html', type: 'popup', width: 400, height: 680 });
}
chrome.notifications.onClicked.addListener(open);
chrome.notifications.onButtonClicked.addListener(open);
