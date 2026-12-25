/** Runs one function of page.js in a tab. Chrome takes the function itself, so this part stays JavaScript. */
export async function inPage(tabId, name, args) {
  await chrome.scripting.executeScript({ target: { tabId }, files: ['extension/page/page.js'] });
  const [{ result }] = await chrome.scripting.executeScript({
    target: { tabId },
    func: (n, a) => {
      if (n !== 'describe') return globalThis.__dost[n](...a);
      try { return globalThis.__dost.describe(...a); } catch { return null; } // The item is gone.
    },
    args: [name, args],
  });
  return result;
}
