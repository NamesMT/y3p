import type { Row } from '@local/app/store/second'
import type { Credential, Vault } from '@y3p/core'
import { openStore } from '@local/app/store/save'
import { readFiles } from '@local/app/store/second'
import { loadCore, toUtf8 } from '@y3p/core'

// What of a real vault is left on this device, whatever the app says.

const store = () => openStore({ type: 'default', name: 'y3p' })
const clock = { storageMs: null, jumpedMs: 0n }

async function filesOf(number: number): Promise<{ row: Row, files: Uint8Array[] }> {
  const opened = await store()
  const { row } = await opened.read(number)
  const second = await readFiles(number)
  const copies = await opened.copies(number)
  return {
    row: row!,
    files: [
      row!.file,
      ...second.flatMap(({ row }) => row?.file ?? []),
      ...copies.flatMap(({ file }) => file ?? []),
    ],
  }
}

export const keys = {
  /** The same vault under another number, as after a restore. */
  async twin(number: number): Promise<number> {
    const opened = await store()
    const { row } = await opened.read(number)
    const made = await opened.create(async () => number, async number => ({
      row: { ...row!, number, removedAt: null },
    }))
    return made.number
  },

  /** How many of the files on this device open with it, and how many there are. */
  async opening(number: number, typed: { password: string } | { kit: string }): Promise<{ opens: number, all: number }> {
    const core = await loadCore()
    const { row, files } = await filesOf(number)
    const credential: Credential = 'kit' in typed
      ? {
          type: 'kit',
          code: toUtf8(typed.kit),
        }
      : {
          type: 'password',
          password: toUtf8(typed.password),
          secretKey: row.secretKey,
        }
    let opens = 0
    for (const file of files) {
      try {
        core.restoreBackup({
          file,
          credential,
          deviceName: '',
          clock,
        }).vault.lock()
        opens++
      }
      catch (error) {
        if ((error as { code?: string }).code !== 'WrongCredential')
          throw error
      }
    }
    return { opens, all: files.length }
  },

  /** All secrets in all of these files and in the drafts, as one text. */
  async secrets(number: number, password: string): Promise<string> {
    const core = await loadCore()
    const { row, files } = await filesOf(number)
    const found: string[] = []
    const read = (vault: Vault) => {
      for (const { id } of vault.list()) {
        for (const field of ['otp', 'password', 'token', 'notes'] as const) {
          try {
            found.push(...vault.reveal(id, field).map(({ value }) => value))
          }
          catch {
            // Not a field of this type
          }
        }
      }
    }
    const { vault } = core.restoreBackup({
      file: row.file,
      credential: {
        type: 'password',
        password: toUtf8(password),
        secretKey: row.secretKey,
      },
      deviceName: '',
      clock,
    })
    read(vault)
    const key = vault.sessionKey()
    for (const file of files.slice(1)) {
      const other = core.restoreBackup({
        file,
        credential: { type: 'sessionKey', key },
        deviceName: '',
        clock,
      }).vault
      read(other)
      other.lock()
    }
    for (const { device, sealed } of await (await store()).drafts(number))
      found.push(new TextDecoder().decode(vault.openLocal(device, 'draft', sealed)))
    vault.lock()
    return found.join('\n')
  },
}
