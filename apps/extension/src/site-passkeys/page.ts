import type { SiteAnswer, SiteCredentialJSON } from '@local/app/site-passkeys/types'

// Runs in the world of the web page, before its own scripts, and stands in front of `navigator.credentials`. What y3p does not take goes
// to the function that was there before, with the same `this` and arguments, and once. That can be another extension.
//
// The page can replace whatever this uses, so all of it is saved at the start. It could only harm itself: nothing here is
// secret, and the origin comes from the browser. It asks `bridge.ts`, which nobody but the browser can answer for.

/** The first event, with the name of all others: so an earlier copy of this script never reaches a new bridge. */
export const HELLO = 'y3p-passkey'

/** In milliseconds: for the first reply, for the page to get the focus back, and between two looks whether y3p is still there. */
const REPLY_LIMIT = 1500
const FOCUS_LIMIT = 2000
const BEAT = 1000

/** What the page asked for. Bytes are base64url, everything else is as the page gave it. */
export interface Asked { type: 'get' | 'create', mediation?: unknown, publicKey: unknown }
/** `over`: nobody waits for an answer any more. */
export type FromPage = Asked | { type: 'exists' } | { type: 'taken' } | { type: 'signal', method: string, options: unknown } | 'over'
export type ToPage = 'browser' | 'wait' | SiteAnswer | boolean

/** What is read of the options. `true`: as it is, `bytes`: a buffer or a view, a list: each of its elements, `any`: by any name. */
type Shape = true | 'present' | 'bytes' | [Shape] | { [name: string]: Shape }

const PRF: Shape = { first: 'bytes', second: 'bytes' }
const IDS: Shape = [
  { type: true, id: 'bytes' },
]
const OPTIONS: Shape = {
  challenge: 'bytes',
  rpId: true,
  allowCredentials: IDS,
  userVerification: true,
  timeout: true,
  hints: [true],
  attestation: true,
  rp: { id: true, name: true },
  user: { id: 'bytes', name: true, displayName: true },
  pubKeyCredParams: [
    { type: true, alg: true },
  ],
  excludeCredentials: IDS,
  authenticatorSelection: { authenticatorAttachment: true, userVerification: true },
  extensions: {
    payment: true,
    appid: true,
    remoteDesktopClientOverride: true,
    enforceCredentialProtectionPolicy: true,
    largeBlob: { support: true, read: true, write: 'present' },
    credProps: true,
    prf: {
      eval: PRF,
      evalByCredential: { any: PRF },
    },
  },
}

const MESSAGES = {
  NotAllowedError: 'The operation either timed out or was not allowed. See: https://www.w3.org/TR/webauthn-2/#sctn-privacy-considerations-client.',
  InvalidStateError: 'The user attempted to register an authenticator that contains one of the credentials already registered with the relying party.',
}

type Run = (...args: any[]) => any

export function page(): void {
  const container = navigator.credentials
  // Only secure pages have them.
  if (!container || typeof PublicKeyCredential !== 'function')
    return

  const { apply, defineProperty, getOwnPropertyDescriptor } = Reflect
  const { create, keys } = Object
  const { isArray } = Array
  const { isView } = ArrayBuffer
  const { AbortController, DOMException, MessageChannel, MessageEvent, Proxy, Uint8Array, clearInterval, clearTimeout, document, setInterval, setTimeout, structuredClone } = window
  const prototypes = [
    AuthenticatorAttestationResponse.prototype,
    AuthenticatorAssertionResponse.prototype,
    PublicKeyCredential.prototype,
  ] as const
  const method = (owner: object, name: string) => {
    const run = (owner as Record<string, Run>)[name]!
    return (self: unknown, ...args: unknown[]) => apply(run, self, args)
  }
  const getter = (owner: object, name: string) => {
    const get = getOwnPropertyDescriptor(owner, name)!.get!
    return (self: unknown) => apply(get, self, [])
  }
  const listen = method(EventTarget.prototype, 'addEventListener')
  const dispatch = method(EventTarget.prototype, 'dispatchEvent')
  const send = method(MessagePort.prototype, 'postMessage')
  const start = method(MessagePort.prototype, 'start')
  const dataOf = getter(MessageEvent.prototype, 'data')
  const isAborted = getter(AbortSignal.prototype, 'aborted')
  const reasonOf = getter(AbortSignal.prototype, 'reason')
  const abort = method(AbortController.prototype, 'abort')
  const signalOf = getter(AbortController.prototype, 'signal')
  const hasFocus = method(Document.prototype, 'hasFocus')
  const lengthOf = getter(ArrayBuffer.prototype, 'byteLength')
  const encode = method(Uint8Array.prototype, 'toBase64')
  const decode = method(Uint8Array, 'fromBase64')

  const call = async (run: Run) => run()
  /** That of the browser, also if the page has replaced its own already */
  const NativePromise = call(() => {}).constructor as PromiseConstructor

  const address = `${HELLO}-${crypto.randomUUID()}`
  /** Whether the bridge took the event. It does so before this returns. */
  const say = (name: string, more: MessageEventInit) =>
    !dispatch(window, new MessageEvent(name, { __proto__: null, cancelable: true, ...more } as MessageEventInit))
  if (!say(HELLO, { data: address }))
    return

  function textOf(value: any): string {
    const buffer = isView(value)
      ? value.buffer
      : value
    // Throws for everything that the browser would refuse too.
    const length = lengthOf(buffer)
    return encode(isView(value)
      ? new Uint8Array(buffer, value.byteOffset, value.byteLength)
      : new Uint8Array(buffer, 0, length), { alphabet: 'base64url', omitPadding: true })
  }

  /** Reads each value once, by its name: an option can also be a getter, or come from a prototype. */
  function copyOf(value: any, shape: Shape): unknown {
    if (value === undefined || value === null || shape === true)
      return value
    if (shape === 'present')
      return true
    if (shape === 'bytes')
      return textOf(value)
    if (isArray(shape)) {
      if (!isArray(value))
        throw new TypeError('Not a list')
      const list: unknown[] = []
      for (let i = 0; i < value.length; i++)
        list[i] = copyOf(value[i], shape[0])
      return list
    }
    const copy = { __proto__: null } as unknown as Record<string, unknown>
    const names = keys(shape.any
      ? value
      : shape)
    for (let i = 0; i < names.length; i++)
      copy[names[i]!] = copyOf(value[names[i]!], shape.any ?? shape[names[i]!]!)
    return copy
  }

  /** Sends something to the bridge, and hears its answers. `null`: it is not there. */
  function open(message: FromPage, hear?: (answer: ToPage) => void): MessagePort | null {
    const { port1, port2 } = new MessageChannel()
    if (hear) {
      listen(port1, 'message', (event: unknown) => hear(dataOf(event)))
      start(port1)
    }
    send(port1, message)
    return say(address, {
      ports: [port2],
    })
      ? port1
      : null
  }

  // The answer. The browser's own objects have getters on their prototypes, so these are found by the same name.

  const bytesOf = (text: string): ArrayBuffer => decode(Uint8Array, text, { alphabet: 'base64url' }).buffer
  function made(prototype: object, values: Record<string, unknown>): any {
    const object = create(prototype)
    const names = keys(values)
    for (let i = 0; i < names.length; i++) {
      defineProperty(object, names[i]!, {
        __proto__: null,
        value: values[names[i]!],
        enumerable: true,
        configurable: true,
      } as PropertyDescriptor)
    }
    return object
  }
  function resultsOf({ clientExtensionResults }: SiteCredentialJSON): object {
    const results = structuredClone(clientExtensionResults) as any
    const values = results.prf?.results
    if (values) {
      values.first = bytesOf(values.first)
      if (values.second)
        values.second = bytesOf(values.second)
    }
    return results
  }
  function credentialOf(json: SiteCredentialJSON): Credential {
    const { response } = json as { response: any }
    const values: Record<string, unknown> = {
      clientDataJSON: bytesOf(response.clientDataJSON),
    }
    const isNew = !!response.attestationObject
    if (isNew) {
      values.attestationObject = bytesOf(response.attestationObject)
      values.getAuthenticatorData = () => bytesOf(response.authenticatorData)
      values.getPublicKey = () => bytesOf(response.publicKey)
      values.getPublicKeyAlgorithm = () => response.publicKeyAlgorithm
      values.getTransports = () => structuredClone(response.transports)
    }
    else {
      values.authenticatorData = bytesOf(response.authenticatorData)
      values.signature = bytesOf(response.signature)
      values.userHandle = response.userHandle
        ? bytesOf(response.userHandle)
        : null
    }
    // Now, so that nothing is wrong with it later.
    resultsOf(json)
    return made(prototypes[2], {
      id: json.id,
      rawId: bytesOf(json.rawId),
      type: json.type,
      authenticatorAttachment: json.authenticatorAttachment ?? 'platform',
      response: made(prototypes[isNew ? 0 : 1], values),
      getClientExtensionResults: () => resultsOf(json),
      toJSON: () => structuredClone(json),
    })
  }

  // The request.

  interface Begun {
    port: MessagePort
    hears: { hear: (answer: ToPage) => void }
    options: { publicKey: unknown, mediation: unknown, signal: unknown }
  }

  /** `null`: for the browser. So is everything that throws. */
  function begin(type: Asked['type'], given: any): Begun | null {
    for (const name in given) {
      if (name !== 'publicKey' && name !== 'mediation' && name !== 'signal' && given[name] !== undefined)
        return null
    }
    const { publicKey, mediation, signal } = given
    if (!publicKey || (signal !== undefined && isAborted(signal)))
      return null
    const hears: Begun['hears'] = {
      hear() {},
    }
    const port = open({
      type,
      mediation,
      publicKey: copyOf(publicKey, OPTIONS),
    }, answer => hears.hear(answer))
    return port && {
      port,
      hears,
      options: { publicKey, mediation, signal },
    }
  }

  /** `browser` is called at most once, and `autofill` too: its own dialog has to go on beside y3p. */
  function finish({ port, hears, options: { publicKey, mediation, signal } }: Begun, original: Run, autofill: (options: object) => unknown): Promise<unknown> {
    return new NativePromise((resolve, reject) => {
      let isOver = false
      let own: AbortController | undefined
      let beat: number | undefined
      let timer: number | undefined

      /** Whether this is the one end that counts. */
      function end(): boolean {
        if (isOver)
          return false
        isOver = true
        clearTimeout(timer)
        clearInterval(beat)
        send(port, 'over')
        return true
      }
      function goOn(): void {
        if (end())
          resolve(call(original))
      }
      timer = setTimeout(goOn, REPLY_LIMIT) as unknown as number

      if (signal !== undefined) {
        listen(signal, 'abort', () => {
          const reason = reasonOf(signal)
          if (end()) {
            reject(reason)
            if (own)
              abort(own, reason)
          }
        }, { once: true })
      }

      async function besideAutofill(): Promise<void> {
        own = new AbortController()
        const options = {
          publicKey,
          mediation,
          signal: signalOf(own),
        }
        try {
          const credential = await call(() => autofill(options))
          if (end())
            resolve(credential)
        }
        catch (error) {
          if (end())
            reject(error)
        }
      }

      function wait(): void {
        clearTimeout(timer)
        // The browser goes on by itself then, whatever becomes of y3p.
        if (mediation === 'conditional') {
          void besideAutofill()
          return
        }
        // An update of y3p, or its end, leaves nobody who could answer.
        beat = setInterval(() => {
          if (!say(address, {}))
            goOn()
        }, BEAT) as unknown as number
      }

      hears.hear = (answer) => {
        if (isOver)
          return
        if (answer === 'wait')
          return wait()
        if (answer === 'browser')
          return goOn()
        const { type, name, json } = answer as { type?: string, name?: keyof typeof MESSAGES, json: SiteCredentialJSON }
        if (type === 'credential') {
          let credential
          try {
            credential = credentialOf(json)
          }
          catch {}
          if (credential && end()) {
            resolve(credential)
            if (own)
              abort(own)
            return
          }
        }
        // The browser's own is still there.
        if (own)
          return
        if (type === 'browser') {
          // Firefox ends its dialog when the page has not the focus, and the window of y3p closes only now.
          if (hasFocus(document))
            return goOn()
          listen(window, 'focus', goOn, { once: true })
          setTimeout(goOn, FOCUS_LIMIT)
          return
        }
        if (end()) {
          const error = name === 'InvalidStateError'
            ? name
            : 'NotAllowedError'
          reject(new DOMException(MESSAGES[error], error))
        }
      }
    })
  }

  /** `true`: there is a vault. `null`: no bridge. */
  function hasVault(): Promise<boolean> | null {
    let hear = (_isThere: boolean) => {}
    if (!open({ type: 'exists' }, answer => hear(answer === true)))
      return null
    return new NativePromise((resolve) => {
      hear = resolve
      setTimeout(resolve, REPLY_LIMIT, false)
    })
  }

  // The functions of the page. A proxy keeps the name, the length and `toString` of what was there.

  function stand(owner: object, name: string, run: (original: Run, self: unknown, args: unknown[], native: Run) => unknown): unknown {
    const descriptor = getOwnPropertyDescriptor(owner, name)
    const native = descriptor?.value
    if (typeof native !== 'function')
      return undefined
    const value = new Proxy(native, {
      __proto__: null,
      apply: (_native: Run, self: unknown, args: unknown[]) => run(() => apply(native, self, args), self, args, native),
    } as ProxyHandler<Run>)
    defineProperty(owner, name, { __proto__: null, ...descriptor, value } as PropertyDescriptor)
    return value
  }

  const prototype = CredentialsContainer.prototype
  const ours = (['get', 'create'] as const).map(type => [
    type,
    // Another script can have put its own into the object itself.
    stand(getOwnPropertyDescriptor(container, type)
      ? container
      : prototype, type, (original, self, args, native) => {
      let begun: Begun | null = null
      try {
        if (self === container)
          begun = begin(type, args[0])
      }
      catch {}
      return begun
        ? finish(begun, original, options => apply(native, self, [options]))
        : original()
    }),
  ] as const)

  stand(PublicKeyCredential, 'isUserVerifyingPlatformAuthenticatorAvailable', (original) => {
    const found = hasVault()
    return found
      ? call(async () => await found || original())
      : original()
  })
  stand(PublicKeyCredential, 'getClientCapabilities', (original) => {
    const found = hasVault()
    return found
      ? call(async () => {
          const capabilities = await original()
          return await found
            ? { ...capabilities, passkeyPlatformAuthenticator: true, userVerifyingPlatformAuthenticator: true }
            : capabilities
        })
      : original()
  })

  // Let the browser validate and handle signals first. Leave unsupported methods absent.
  const signals: Record<string, Shape> = {
    signalUnknownCredential: { rpId: true, credentialId: true },
    signalAllAcceptedCredentials: {
      rpId: true,
      userId: true,
      allAcceptedCredentialIds: [true],
    },
    signalCurrentUserDetails: {
      rpId: true,
      userId: true,
      name: true,
      displayName: true,
    },
  }
  for (const method of keys(signals)) {
    stand(PublicKeyCredential, method, (original, _, args) => {
      const result = original()
      let options
      try {
        options = copyOf(args[0], signals[method]!)
      }
      catch {
        return result
      }
      return call(async () => {
        const value = await result
        try {
          open({ type: 'signal', method, options })
        }
        catch {}
        return value
      })
    })
  }

  /** Another extension can have fixed its own function there. Then the popup says so. */
  function look(): void {
    const isTaken = ours.some(([type, value]) => container[type] !== value
      && [container, prototype].some(owner => getOwnPropertyDescriptor(owner, type)?.configurable === false))
    if (isTaken)
      open({ type: 'taken' })
  }
  look()
  listen(window, 'load', look, { once: true })
}
