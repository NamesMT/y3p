import { Y3pError } from './error'

const encoder = new TextEncoder()

/**
 * The bytes of a password, code or other secret text, as this package takes them.
 *
 * Do not use `TextEncoder` for that: it silently replaces an unpaired surrogate by another
 * character, also in a password. This refuses it with `InvalidValue`.
 *
 * The client can wipe the result when it is no longer needed: `bytes.fill(0)`. JavaScript cannot
 * wipe the text itself, so do not keep it.
 */
export function toUtf8(text: string): Uint8Array<ArrayBuffer> {
  if (typeof text !== 'string' || !text.isWellFormed())
    throw new Y3pError('InvalidValue')
  return encoder.encode(text)
}
