import type { Approval, Bytes, Vault } from '@y3p/core'
import type { Row } from './second'
import { toUtf8 } from '@y3p/core'

// Helpers for the tests. The store never looks into the file and its state, so both are invented.

const encode = (text: string): Bytes => new TextEncoder().encode(text)

/**
 * The vault as the tests see it: names, and filling so that it is as large as a real one. The filling cannot
 * be compressed, like everything that is encrypted: Chrome stores such large values in another way.
 */
export function fileOf(names: string[], size = 0): Bytes {
  const start = encode(`${names.join('\n')}\0`)
  const file = new Uint8Array(start.length + size)
  file.set(start)
  let random = names.length + 1
  for (let at = start.length; at < file.length; at++) {
    random = Math.imul(random ^ (random >>> 15), 0x2C1B3C6D) + 0x6D2B79F5 | 0
    file[at] = random >>> 24
  }
  return file
}

export function namesIn(file: Uint8Array): string[] {
  const text = new TextDecoder().decode(file.subarray(0, file.indexOf(0)))
  return text
    ? text.split('\n')
    : []
}

/** What the owner of a vault types for a sensitive change. */
export function ownerOf(vault: Vault, password = 'invented words'): Approval {
  return {
    credential: {
      type: 'password',
      password: toUtf8(password),
      secretKey: vault.secretKey(),
    },
  }
}

export function rowOf(changes: Partial<Row> = {}): Row {
  return {
    number: 1,
    vaultId: new Uint8Array(16).fill(1),
    deviceId: new Uint8Array(16).fill(2),
    secretKey: new Uint8Array(32).fill(3),
    file: fileOf(['first']),
    state: {
      file: new Uint8Array(32).fill(4),
      mark: 'none',
      removed: false,
      lastFinished: {
        contentDigest: new Uint8Array(32).fill(5),
        atMs: 1_798_761_600_000n,
        repeats: 0,
      },
    },
    save: { count: 1, id: '00' },
    savedAt: 1_798_761_600_000,
    removedAt: null,
    passwordSet: 1,
    passwordId: 'first',
    bothFrom: 0,
    exported: null,
    kitId: null,
    kitSaved: null,
    ...changes,
  }
}
