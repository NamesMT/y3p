import type { Importer } from './types'
import * as raw from '../pkg/import.js'
import { loadInstance } from './instance'

/**
 * Gives the readers. The first call loads the module: from its file, or the one that the client has
 * compiled already.
 *
 * **The client does this in a worker of its own, for one file, text or picture, or for one scan with the
 * camera, and then ends the worker.** It also ends it if it takes too long. There are two reasons:
 *
 * - What is read can be hostile. The worker has no vault, no key and no password of one.
 * - Copies of secrets stay in the memory of the module. The parts that read JSON and QR codes make some
 *   that cannot be wiped, and only the end of the worker removes them.
 */
export async function loadImport(module?: WebAssembly.Module): Promise<Importer> {
  const call = await loadInstance(module)
  return {
    readText(text) {
      check(text, 'Uint8Array')
      return call(() => raw.readText(text))
    },
    readFile(bytes, password) {
      check(bytes, 'Uint8Array')
      if (password !== null)
        check(password, 'Uint8Array')
      return call(() => raw.readFile(bytes, password))
    },
    readPicture(rgba, width, height, kind) {
      check(rgba, 'Uint8ClampedArray')
      checkSizes(width, height)
      if (kind !== 'page' && kind !== 'camera')
        throw new TypeError('kind')
      return call(() => raw.readPicture(rgba, width, height, kind === 'page'))
    },
    readFrame(grey, width, height, stride) {
      check(grey, 'Uint8Array')
      checkSizes(width, height, stride)
      return call(() => raw.readFrame(grey, width, height, stride))
    },
  }
}

// WebAssembly takes other values without a word, and changes them. The messages never have the value.

function check(value: unknown, type: 'Uint8Array' | 'Uint8ClampedArray'): void {
  // Also one from another window.
  if (Object.prototype.toString.call(value) !== `[object ${type}]`)
    throw new TypeError(`not a ${type}`)
}

function checkSizes(...sizes: number[]): void {
  if (!sizes.every(size => Number.isInteger(size) && size >= 0 && size < 2 ** 32))
    throw new TypeError('not the size of a picture')
}
