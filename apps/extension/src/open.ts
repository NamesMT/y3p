// The only file that opens an address: Chrome lets a page send data out in one.

/** The full page, in a new tab beside the current one. `place` stands after `#`: never a secret or a name. */
export async function openFullPage(place = '', active = true): Promise<void> {
  const [tab] = await chrome.tabs.query({ active: true, currentWindow: true })
  await chrome.tabs.create({
    url: `vault.html${place && `#${place}`}`,
    active,
    index: tab && tab.index + 1,
  })
}

/** Goes to a full page that is open, or to a new one. */
export async function goToFullPage(): Promise<void> {
  const [id] = await fullPages()
  if (id === undefined)
    return await openFullPage()
  const { windowId } = (await chrome.tabs.update(id, { active: true }))!
  await chrome.windows.update(windowId, { focused: true })
}

/** The tabs of the full pages that can answer, first those in this window. */
export async function fullPages(): Promise<number[]> {
  const { id: here } = await chrome.windows.getCurrent()
  const contexts = await chrome.runtime.getContexts({
    contextTypes: ['TAB'],
  })
  const pages = contexts
    .filter(({ documentUrl }) => documentUrl && new URL(documentUrl).pathname === '/vault.html')
    .sort((a, b) => Number(b.windowId === here) - Number(a.windowId === here))
  // Chrome also lists those that it has frozen or thrown out of memory. They would not answer, or only half.
  const tabs = await Promise.all(pages.map(({ tabId }) => chrome.tabs.get(tabId).catch(() => null)))
  return tabs.flatMap(tab => tab && !tab.frozen && !tab.discarded
    ? tab.id!
    : [])
}

/** Only what the user clicked: the address is in one of their entries. */
export async function openWebsite(address: string): Promise<void> {
  if (/^https?:\/\//.test(address))
    await chrome.tabs.create({ url: address })
}

/** The notices of everything in the extension, which the build writes. */
export async function openLicenses(): Promise<void> {
  await chrome.tabs.create({ url: 'licenses.txt' })
}
