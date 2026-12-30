import type { Core, RemovedEntry, Vault } from '@y3p/core'
import type { Row } from '../store/second'
import type { Saving } from '../vault/operations'
import type { GivenAnswer } from './merge'
import type { Save, Synced } from './run'
import { rowOf } from '../store/testing'
import { unlock } from '../vault/unlock'
import { syncVault } from './run'

// Helpers for the tests: devices in one process, each with its own saved row.

let next = 0

export class Device {
  readonly number = ++next
  key: Uint8Array
  saves = 0
  constructor(private readonly core: Core, public row: Row, vault: Vault) {
    this.row.number = this.number
    this.key = vault.sessionKey()
  }

  /** Like `save` in `vault/serve.ts`, without a store. */
  readonly save: Save = async (change) => {
    const found = structuredClone(this.row)
    const vault = unlock(this.core, found, { type: 'sessionKey', key: this.key })
    try {
      const changes: Saving['changes'] = {}
      const given = change({
        core: this.core,
        vault,
        found,
        changes,
        store: {} as Saving['store'],
      })
      const sealed = changes.sealed ?? (vault.needsSaving()
        ? vault.seal(found)
        : changes.row?.state
          ? { file: found.file, state: changes.row.state }
          : null)
      if (sealed || changes.row) {
        this.saves++
        this.row = {
          ...found,
          ...sealed,
          ...changes.row,
          save: {
            count: this.saves,
            id: String(this.saves),
          },
        }
      }
      return given
    }
    finally {
      vault.lock()
    }
  }

  sync(wish: Partial<Parameters<typeof syncVault>[2]> = {}): Promise<Synced> {
    return syncVault(this.number, this.save, { upload: true, ...wish })
  }

  edit<T>(change: (vault: Vault) => T): Promise<T> {
    return this.save(({ vault }) => change(vault))
  }

  add(name: string): Promise<string> {
    return this.edit(vault => vault.addEntry('password', [
      { type: 'name', value: name },
    ]).toHex())
  }

  names(): Promise<string[]> {
    return this.edit(vault => vault.list().filter(({ inTrash }) => inTrash === null).map(({ name }) => name).sort())
  }

  copy(): Device {
    return new Device(this.core, structuredClone(this.row), unlock(this.core, this.row, { type: 'sessionKey', key: this.key }))
  }
}

export function keepAll(entries: RemovedEntry[]): GivenAnswer[] {
  return entries.map(({ id, removal }) => ({
    id: id.toHex(),
    removal,
    answer: 'keep',
  }))
}

/** With this new vault saved. */
export function saved(core: Core, vault: Vault): Device {
  const device = new Device(core, rowOf({
    ...vault.seal(null),
    vaultId: vault.id(),
    deviceId: vault.device(),
    secretKey: vault.secretKey(),
  }), vault)
  vault.lock()
  return device
}
