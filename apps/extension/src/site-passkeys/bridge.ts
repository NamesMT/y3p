import type { AskReply, ToBridge } from '@local/app/site-passkeys/types'
import type { FromPage, ToPage } from './page'
import type { ToBackground, ToOpenBridge } from './waiting'
import { callOf, limitOf } from './asked'
import { HELLO } from './page'

// Between `page.ts` and the background worker, in a world that the page cannot reach. What it hears is from the page, so only the
// form of it counts. What it says about the page itself comes from the browser.

declare global {
  /** Whether the bridge that is here already still reaches y3p. */
  // eslint-disable-next-line vars-on-top
  var y3pPasskeys: (() => boolean) | undefined
}

const FEATURES = { get: 'publickey-credentials-get', create: 'publickey-credentials-create' }

export function bridge(): void {
  // Firefox does not tell what a frame may do.
  if (globalThis.y3pPasskeys?.() || (import.meta.env.FIREFOX && window !== window.top))
    return

  /** After an update of y3p, this stays in the page and reaches nobody. */
  const isAlive = () => {
    try {
      return !!chrome.runtime?.id
    }
    catch {
      return false
    }
  }
  globalThis.y3pPasskeys = isAlive
  const ask = async <T>(message: ToBackground): Promise<T> => chrome.runtime.sendMessage(message)
  const tell = (message: ToBackground): void => void ask(message).catch(() => {})

  /** By id */
  const waiting = new Map<string, MessagePort>()
  chrome.runtime.onMessage.addListener((message: ToBridge | ToOpenBridge, _sender, reply: (isWaiting: boolean) => void) => {
    if (message?.sitePasskeys !== 'answer' && message?.sitePasskeys !== 'still')
      return
    const port = waiting.get(message.id)
    if (port && message.sitePasskeys === 'answer') {
      waiting.delete(message.id)
      port.postMessage(message.answer satisfies ToPage)
    }
    reply(!!port)
  })

  // A cached page can come back with its promises still pending.
  addEventListener('pagehide', () => {
    for (const [id, port] of waiting) {
      port.postMessage({ type: 'refused', name: 'NotAllowedError' } satisfies ToPage)
      tell({ sitePasskeys: 'abort', id })
    }
    waiting.clear()
  })

  function isAllowed(type: 'get' | 'create'): boolean {
    const { featurePolicy } = document as { featurePolicy?: { allowsFeature: (name: string) => boolean } }
    return import.meta.env.FIREFOX || featurePolicy?.allowsFeature(FEATURES[type]) === true
  }

  async function receive(port: MessagePort, asked: Exclude<FromPage, 'over'>, hasGesture: boolean): Promise<void> {
    const say = (what: ToPage) => port.postMessage(what)
    if (asked?.type === 'exists')
      return say(await ask<boolean>({ sitePasskeys: 'exists' }).catch(() => false) === true)
    if (asked?.type === 'taken')
      return tell({ sitePasskeys: 'taken' })
    const found = (asked?.type === 'get' || asked?.type === 'create') && isAllowed(asked.type)
      ? callOf(asked)
      : null
    if (!found)
      return say('browser')
    const id = crypto.randomUUID()
    waiting.set(id, port)
    const reply = await ask<AskReply>({
      sitePasskeys: 'ask',
      id,
      ...found,
      hasGesture,
      isAllowed: true,
      isCrossOrigin: Array.from(location.ancestorOrigins ?? []).some(origin => origin !== globalThis.origin),
    }).catch(() => 'browser')
    if (!waiting.has(id))
      return
    if (reply !== 'wait') {
      waiting.delete(id)
      return say('browser')
    }
    say('wait')
    const limit = limitOf(found.call)
    // A longer time does not fit into a timer.
    if (limit < 2 ** 31) {
      setTimeout(() => {
        if (waiting.delete(id)) {
          say({ type: 'refused', name: 'NotAllowedError' })
          tell({ sitePasskeys: 'abort', id })
        }
      }, limit)
    }
  }

  function open(port: MessagePort): void {
    const hasGesture = navigator.userActivation?.isActive === true
    let isFirst = true
    port.onmessage = ({ data }: MessageEvent<FromPage>) => {
      if (data === 'over') {
        for (const [id, other] of waiting) {
          if (other === port) {
            waiting.delete(id)
            tell({ sitePasskeys: 'abort', id })
          }
        }
      }
      else if (isFirst) {
        isFirst = false
        receive(port, data, hasGesture).catch(() => port.postMessage('browser' satisfies ToPage))
      }
    }
  }

  let hasPage = false
  // `preventDefault` is the answer that somebody is here: the page has it at once.
  addEventListener(HELLO, (hello) => {
    const address: unknown = (hello as MessageEvent).data
    if (hasPage || !isAlive() || typeof address !== 'string')
      return
    hasPage = true
    hello.preventDefault()
    addEventListener(address, (event) => {
      if (!isAlive())
        return
      event.preventDefault()
      const [port] = (event as MessageEvent).ports ?? []
      if (port)
        open(port)
    })
  })
}
