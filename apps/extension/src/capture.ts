import type { Problem, Read } from '@local/app/import/reader'
import { PICTURE_LIMIT, readOnce } from '@local/app/import/reader'
import { wipe } from '@local/app/vault/protocol'
import { handOver } from './import/picture'

export type Captured
  /** The page was looked at. With one entry comes the form, with several the user picks one. */
  = | {
    state: 'read'
    codes: Read[]
    /** For `handOver`, if the user wants to draw a box. */
    picture: Uint8Array<ArrayBuffer>
  }
  /** Chrome gives no picture of this page, or was asked more than twice in a second. */
  | { state: 'notAllowed' }
  /** There was an export of Google Authenticator, and the full page has it. The popup is closing. */
  | { state: 'handedOver' }
  /** The same, but no full page took it. */
  | { state: 'noPage' }
  /** It was not read. A box can still help. */
  | { state: 'failed', problem: Problem, picture: Uint8Array<ArrayBuffer> }

/** For the popup: takes a picture of what is visible in the tab, and reads the codes in it. `vault`: for `handOver`. */
export async function capture(signal?: AbortSignal, vault?: number): Promise<Captured> {
  let address: string
  try {
    address = await chrome.tabs.captureVisibleTab({ format: 'png' })
  }
  catch {
    return { state: 'notAllowed' }
  }
  // The policy refuses `fetch` for such an address.
  const picture = Uint8Array.fromBase64(address.slice(address.indexOf(',') + 1))
  let captured: Captured | undefined
  try {
    captured = await readCodes(picture, signal, vault)
    return captured
  }
  finally {
    if (!captured || !('picture' in captured))
      picture.fill(0)
  }
}

async function readCodes(picture: Uint8Array<ArrayBuffer>, signal?: AbortSignal, vault?: number): Promise<Captured> {
  const read = await readOnce({
    type: 'picture',
    want: 'login',
    from: 'page',
    picture,
  }, PICTURE_LIMIT, signal)
  if ('problem' in read)
    return { state: 'failed', problem: read.problem, picture }

  const found = read.codes.flatMap(code => 'found' in code
    ? code.found
    : [])
  if (found.some(({ part }) => part)) {
    // The full page reads it again: only the picture leaves this page.
    wipe(found)
    return {
      state: await handOver(picture, 'export', signal, vault)
        ? 'handedOver'
        : 'noPage',
    }
  }
  return { state: 'read', codes: read.codes, picture }
}
