import type { Instance } from './instance'
import { Y3pError } from './error'

interface Raw {
  free: () => void
}

let reach: (handle: Handle<Raw>) => Instance
let peek: <T extends Raw>(handle: Handle<T>) => T | undefined
let clear: (handle: Handle<Raw>) => void

/** Something that lives in the memory of the core. */
export abstract class Handle<T extends Raw> {
  readonly #instance: Instance
  /** None when it is used up. */
  #raw: T | undefined

  static {
    reach = handle => handle.#instance
    peek = handle => handle.#raw
    clear = handle => handle.#raw = undefined
  }

  /** @internal */
  constructor(instance: Instance, raw: T) {
    this.#instance = instance
    this.#raw = raw
  }
}

/** Where it lives. */
export function instanceOf(handle: Handle<Raw>): Instance {
  return reach(handle)
}

/** What a call uses, and leaves as it is. */
export function use<T extends Raw>(handle: Handle<T>): T {
  // If the core stopped, that is what the client has to know.
  instanceOf(handle).check()
  const raw = peek(handle)
  if (!raw)
    throw new Y3pError('HandleUsed')
  return raw
}

/** What a call uses up. */
export function take<T extends Raw>(handle: Handle<T>): T {
  const raw = use(handle)
  clear(handle)
  return raw
}

/** Wipes what is behind a handle, if it is still there. */
export function release(handle: Handle<Raw>): void {
  const raw = peek(handle)
  clear(handle)
  if (raw)
    instanceOf(handle).free(raw)
}
