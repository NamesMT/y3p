import type { RecoveryCodeView } from '@local/ui'
import type { RevealedVersion, SiteRecoveryCode, Vault } from '@y3p/core'
import type { Unsealed } from '../keys/lock'
import type { Saving } from './operations'
import { toUtf8 } from '@y3p/core'
import { sealAfter } from '../keys/lock'
import { editEntry, reveal } from './locks'
import { VaultError, wipe } from './protocol'

// The recovery codes of a website in an entry. In a form, they are a text with one code per line.

type Codes = RevealedVersion['recoveryCodes']

const newId = () => crypto.getRandomValues(new Uint8Array(16))

/** For a page */
export function codeViews(codes: NonNullable<Codes>): RecoveryCodeView[] {
  return codes.map(code => ({
    ...code,
    id: code.id.toHex(),
  }))
}

/** Without empty lines */
export const linesOf = (text: string): string[] => text.split(/[\r\n]+/).filter(line => line.trim())

/**
 * A code whose text was there before keeps its id, and so its mark. Two with the same text are two codes. A new one is
 * without the spaces around it.
 */
export function recoveryCodesOf(text: string, before: Codes): SiteRecoveryCode[] {
  const left = [
    ...before ?? [],
  ]
  return linesOf(text).map((line) => {
    const at = left.findIndex(code => code.text === line)
    const same = at === -1
      ? undefined
      : left.splice(at, 1)[0]
    return {
      id: same?.id ?? newId(),
      text: toUtf8(same?.text ?? line.trim()),
      used: same?.used ?? false,
    }
  })
}

/** Whether one of the codes from before is still there. */
export function keepsCodes(text: string, before: Codes): boolean {
  const now = new Set(linesOf(text).map(line => line.trim()))
  return !!before?.some(code => now.has(code.text.trim()))
}

/** `null` if there are none. `Locked` without the key that they need. */
export function currentCodes(vault: Vault, id: string): Codes {
  return reveal(vault, id, 'siteRecoveryCodes').find(({ current }) => current)?.recoveryCodes ?? null
}

export function markRecoveryCode(saving: Saving, id: string, code: string, used: boolean): Promise<Unsealed> | undefined {
  const { vault } = saving
  if (used) {
    editEntry(vault, id, [
      {
        type: 'siteRecoveryCodeUsed',
        id: Uint8Array.fromHex(code),
      },
    ])
    return
  }
  const before = vault.list()
  const held = currentCodes(vault, id)
  // Another page or device has written other ones, or has taken this mark back.
  if (!held?.some(({ id, used }) => used && id.toHex() === code))
    throw new VaultError('Changed')
  const codes = held.map(({ id, text, used }) => id.toHex() === code
    ? {
        id: newId(),
        text: toUtf8(text),
        used: false,
      }
    : {
        id,
        text: toUtf8(text),
        used,
      })
  try {
    editEntry(vault, id, [
      { type: 'siteRecoveryCodes', codes },
    ])
  }
  finally {
    wipe(codes)
  }
  return sealAfter(saving, before, [id])
}
