import type { Purpose, ReceivePictures } from '@local/app/useImport'
import { onLock } from '@local/app/vault/locked'
import { fullPages, openFullPage } from '../open'

/**
 * Hands a picture of a web page from the popup to the full page, in memory only. Only one page gets it: each
 * attempt has a channel of its own, and its random id is the only thing that all pages hear.
 */

interface Handed {
  purpose: Purpose
  /** The number of the vault that the popup showed */
  vault: number | null
  picture: Uint8Array<ArrayBuffer>
  /** A page that slept in the meantime must not come to the front when the popup has given up. */
  until: number
}

interface Hello {
  id: string
  tab: number
}

/** In milliseconds: how long an open page has to answer, and how long a new one. */
const OPEN_LIMIT = 1500
const NEW_LIMIT = 5000
/** Until the page has the picture. */
const GOT_LIMIT = 3000
/** How long a new page waits for its picture, and how long a picture waits for its user. */
const WAIT_LIMIT = 10_000
const KEEP_LIMIT = 3 * 60_000

const allPages = () => new BroadcastChannel('pictures')
const onePage = (id: string) => new BroadcastChannel(`picture-${id}`)

/** The next message of the other side, or `null` if none comes in time or the signal comes first. */
async function next<T>(channel: BroadcastChannel, limitMs: number, signal?: AbortSignal): Promise<T | null> {
  const { promise, resolve } = Promise.withResolvers<T | null>()
  const stop = () => resolve(null)
  const timer = setTimeout(stop, limitMs)
  signal?.addEventListener('abort', stop)
  channel.onmessage = ({ data }) => resolve(data)
  try {
    return await promise
  }
  finally {
    clearTimeout(timer)
    signal?.removeEventListener('abort', stop)
    channel.onmessage = null
  }
}

/**
 * For the popup, which closes itself when a full page has the picture. `false` if none took it, and the
 * signal rejects. The page brings itself to the front, and Chrome closes the popup at that moment, so nothing
 * may be left to do.
 */
export async function handOver(
  picture: Uint8Array<ArrayBuffer>,
  purpose: Purpose,
  signal?: AbortSignal,
  vault: number | null = null,
): Promise<boolean> {
  async function give(limitMs: number, call: (id: string) => unknown): Promise<boolean> {
    signal?.throwIfAborted()
    const id = crypto.randomUUID()
    const channel = onePage(id)
    try {
      const ready = next(channel, limitMs, signal)
      await call(id)
      const isReady = await ready
      signal?.throwIfAborted()
      if (!isReady)
        return false
      channel.postMessage({
        purpose,
        vault,
        picture,
        until: Date.now() + GOT_LIMIT,
      } satisfies Handed)
      return await next(channel, GOT_LIMIT, signal) !== null
    }
    finally {
      channel.close()
    }
  }

  async function giveToAny(): Promise<boolean> {
    const pages = allPages()
    try {
      for (const tab of await fullPages()) {
        if (await give(OPEN_LIMIT, id => pages.postMessage({ id, tab } satisfies Hello)))
          return true
      }
    }
    finally {
      pages.close()
    }
    return await give(NEW_LIMIT, id => openFullPage(`picture=${id}`, false))
  }

  const isGiven = await giveToAny()
  if (isGiven)
    close() // Chrome leaves the popup open if the page is in another window.
  else
    signal?.throwIfAborted()
  return isGiven
}

/**
 * For the full page, from its start on, also while the vaults are locked: then a picture waits for its user.
 * One that is there when any vault locks is dropped, because it belongs to none yet. The signal ends all of it.
 */
export const receivePictures: ReceivePictures = (vaults, show, signal) => {
  let dropLast: (() => void) | undefined
  let hasCome = false

  function hold({ purpose, vault, picture }: Handed): void {
    hasCome = true
    dropLast?.()
    const timer = setTimeout(giveUp, KEEP_LIMIT)
    const drop = () => {
      clearTimeout(timer)
      picture.fill(0)
      if (dropLast === drop)
        dropLast = undefined
    }
    dropLast = drop
    show({
      state: 'here',
      purpose,
      vault,
      picture,
      drop,
    })
  }

  /** Not if the page has read it already. */
  function giveUp(): void {
    if (!dropLast)
      return
    dropLast()
    show({ state: 'dropped' })
  }
  onLock(vaults, giveUp, signal)

  async function receive(id: string): Promise<void> {
    const channel = onePage(id)
    try {
      const handed = next<Handed>(channel, WAIT_LIMIT, signal)
      channel.postMessage('ready')
      const picture = await handed
      if (!picture || signal.aborted || Date.now() > picture.until) {
        picture?.picture.fill(0)
        return
      }
      channel.postMessage('got')
      hold(picture)
    }
    finally {
      channel.close()
    }
    await comeToFront()
  }

  const pages = allPages()
  pages.onmessage = async ({ data: { id, tab } }: MessageEvent<Hello>) => {
    if (tab === (await chrome.tabs.getCurrent())?.id)
      await receive(id)
  }
  signal.addEventListener('abort', () => {
    pages.close()
    dropLast?.()
  })

  const id = new URLSearchParams(location.hash.slice(1)).get('picture')
  if (!id)
    return
  history.replaceState(null, '', location.pathname)
  show({ state: 'waiting' })
  receive(id).then(() => {
    // Another attempt can have brought one while the page waited for this.
    if (!hasCome && !signal.aborted)
      show({ state: 'missing' })
  })
}

async function comeToFront(): Promise<void> {
  const { id, windowId } = (await chrome.tabs.getCurrent())!
  await chrome.tabs.update(id!, { active: true })
  await chrome.windows.update(windowId, { focused: true })
}
