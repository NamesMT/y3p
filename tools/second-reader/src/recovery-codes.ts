// format.md, section 8, "Recovery codes of websites": the form of field 18. Empty text there means no codes.

import type { Value } from './cbor.ts'
import type { Shape } from './shapes.ts'
import { hex } from './bytes.ts'
import { bytes, must, tuple } from './shapes.ts'

export type RecoveryCode = [id: Uint8Array, text: string]

const codeText: Shape = value => must(typeof value === 'string' && value !== '')

export const recoveryCodes: Shape = (value) => {
  must(Array.isArray(value) && value.length > 0)
  value.forEach(tuple(bytes(16), codeText))
  must(new Set((value as RecoveryCode[]).map(([id]) => hex(id))).size === value.length)
}

export const recoveryCodesOrNone: Shape = (value: Value) => {
  if (value !== '')
    recoveryCodes(value)
}
