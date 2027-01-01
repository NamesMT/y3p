import type { RevealedVersion, SiteRecoveryCode, Vault } from '@y3p/core'
import type { Unsealed } from '../keys/lock'
import type { Saving } from './operations'
import { toUtf8 } from '@y3p/core'
import { sealAfter } from '../keys/lock'
import { editEntry, reveal } from './locks'
import { VaultError, wipe } from './protocol'

// The recovery codes of a website in an entry. In a form, they are a text with one code per line.

const newId = () => crypto.getRandomValues(new Uint8Array(16))

/** Without empty lines, the spaces around a code, and codes that are there twice. */
function linesOf(text: string): string[] {
  return [
    ...new Set(text.split(/[\r\n]+/).map(line => line.trim()).filter(Boolean)),
  ]
}

/** As the vault has them after they were saved */
export const tidyCodes = (text: string): string => linesOf(text).join('\n')

/** A code whose text was there before keeps its id, and so its mark. */
export function recoveryCodesOf(text: string, before: RevealedVersion['recoveryCodes']): SiteRecoveryCode[] {
  return linesOf(text).map((line) => {
    const same = before?.find(code => code.text === line)
    return {
      id: same?.id ?? newId(),
      text: toUtf8(line),
      used: same?.used ?? false,
    }
  })
}

/** `null` if there are none. `Locked` without the key that they need. */
export function currentCodes(vault: Vault, id: string): RevealedVersion['recoveryCodes'] {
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
  const codes = currentCodes(vault, id)?.map(({ id, text, used }) => id.toHex() === code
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
  // Another page or device has written other ones.
  if (!codes?.length)
    throw new VaultError('Changed')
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
