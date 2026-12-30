import type { ImportErrorCode } from './error'
import init, { __wbg_reset_state, initSync } from '../pkg/import.js'
import { ImportError } from './error'

/** Calls the module. Everything that can throw for another reason happens before. */
export type Call = <T>(run: () => T) => T

let loading: Promise<unknown> | undefined
/** Calls the instance that is there. Missing at first, and after the last one stopped. */
let current: Call | undefined
let hasStopped = false

/**
 * The code that `wasm-bindgen` generates has one WebAssembly instance at a time. This gives a new one
 * after it stopped.
 */
export async function loadInstance(module?: WebAssembly.Module): Promise<Call> {
  loading ??= init({ module_or_path: module ?? readModule() })
  try {
    await loading
  }
  catch (error) {
    loading = undefined
    throw error
  }
  if (hasStopped) {
    __wbg_reset_state()
    hasStopped = false
  }
  return current ??= newCall()
}

function newCall(): Call {
  const call: Call = (run) => {
    if (call !== current)
      throw new ImportError('ImportStopped')
    try {
      return run()
    }
    catch (error) {
      if (typeof error === 'string')
        throw new ImportError(error as ImportErrorCode)
      // Anything else came from the middle of a function, which did not clean up.
      stop()
      // Only this one never says what a value was.
      const cause = error instanceof WebAssembly.RuntimeError
        ? error
        : undefined
      throw new ImportError('ImportStopped', { cause })
    }
  }
  return call
}

function stop(): void {
  current = undefined
  hasStopped = true
  // Gives the exports of the instance that is there.
  new Uint8Array(initSync({
    module: new Uint8Array(),
  }).memory.buffer).fill(0)
}

async function readModule(): Promise<Response | BufferSource> {
  // The same place from `src` and from `dist`.
  const url = new URL('../pkg/import_bg.wasm', import.meta.url)
  if (url.protocol !== 'file:')
    return fetch(url)
  // Node cannot fetch files. An `import` here would be a problem for bundlers.
  // eslint-disable-next-line node/prefer-global/process
  const { readFile } = globalThis.process.getBuiltinModule('node:fs/promises')
  return readFile(url)
}
