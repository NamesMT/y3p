import type { ErrorCode } from './error'
import init, { __wbg_reset_state, initSync } from '../pkg/core.js'
import { Y3pError } from './error'

/**
 * The code that `wasm-bindgen` generates has one WebAssembly instance at a time. This is that
 * instance until it stops. Then `loadInstance` gives a new one.
 */
export class Instance {
  #stopped = false

  /** Calls the core. Everything that can throw for another reason happens before. */
  call<T>(run: () => T): T {
    this.check()
    try {
      return run()
    }
    catch (error) {
      if (typeof error === 'string')
        throw new Y3pError(error as ErrorCode)
      // Anything else came from the middle of a function, which did not clean up.
      this.#stopped = true
      stop()
      // Only this one never says what a value was.
      const cause = error instanceof WebAssembly.RuntimeError
        ? error
        : undefined
      throw new Y3pError('CoreStopped', { cause })
    }
  }

  /**
   * Frees an object of the core, and wipes what is in it. When the core has stopped, all of its
   * memory is wiped already: then this does nothing, so a `finally` block does not hide the error.
   */
  free(object: { free: () => void }): void {
    if (!this.#stopped)
      this.call(() => object.free())
  }

  get hasStopped(): boolean {
    return this.#stopped
  }

  check(): void {
    if (this.#stopped)
      throw new Y3pError('CoreStopped')
  }
}

let loading: Promise<unknown> | undefined
let current: Instance | undefined
/** Whether the last instance stopped, and there was no memory for a new one. */
let isMissing = false

export async function loadInstance(): Promise<Instance> {
  loading ??= init({
    module_or_path: readModule(),
  })
  try {
    await loading
  }
  catch (error) {
    loading = undefined
    throw error
  }
  if (isMissing)
    replace()
  return current ??= new Instance()
}

function stop(): void {
  current = undefined
  isMissing = true
  // Gives the exports of the instance that is there.
  new Uint8Array(initSync({
    module: new Uint8Array(),
  }).memory.buffer).fill(0)
  try {
    // Now, because otherwise the garbage collector would still free objects in the wiped memory.
    replace()
  }
  catch {
    // The next `loadInstance` tries it again.
  }
}

function replace(): void {
  __wbg_reset_state()
  isMissing = false
}

async function readModule(): Promise<Response | BufferSource> {
  // The same place from `src` and from `dist`.
  const url = new URL('../pkg/core_bg.wasm', import.meta.url)
  if (url.protocol !== 'file:')
    return fetch(url)
  // Node cannot fetch files. An `import` here would be a problem for bundlers.
  // eslint-disable-next-line node/prefer-global/process
  const { readFile } = globalThis.process.getBuiltinModule('node:fs/promises')
  return readFile(url)
}
