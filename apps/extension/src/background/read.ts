import type { Place } from '@local/app/store/database'
import { readKept } from '@local/app/session/keys'
import { databaseState } from '@local/app/vault/marks'

// What the background worker needs to read the vaults.

/** `null` while nobody may try the database. */
export async function readPlace(): Promise<Place | null> {
  const { place, stopped } = await databaseState()
  return stopped
    ? null
    : place
}

/** The keys that every page may use now. */
export async function readKeys(): Promise<Map<number, Uint8Array>> {
  const keys = new Map<number, Uint8Array>()
  for (const { number, key, until } of await readKept()) {
    if (key && until > Date.now())
      keys.set(number, key)
    else
      key?.fill(0)
  }
  return keys
}
