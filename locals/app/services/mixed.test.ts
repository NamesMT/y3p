import type { Core } from '@y3p/core'
import type { Synced } from '../src/sync/run'
import type { Device } from '../src/sync/testing'
import { once } from 'node:events'
import { connect } from 'node:net'
import process from 'node:process'
import { createInterface } from 'node:readline'
import { loadCore, toUtf8 } from '@y3p/core'
import { it } from 'vitest'
import { ownerOf } from '../src/store/testing'
import { removeDevices } from '../src/sync/devices'
import { Joining } from '../src/sync/join'
import { isReadBack, setPlace, startSync } from '../src/sync/merge'
import { follow, move, updateCode, wayTo } from '../src/sync/move'
import { storageOf } from '../src/sync/place'
import { newSecret } from '../src/sync/server'
import { StorageError } from '../src/sync/storage'
import { saved } from '../src/sync/testing'
import { CLOCK } from '../src/vault/unlock'

// Devices of the extension for the test `mixed` of `crates/y3p-sync`, which starts this. It has devices of the apps,
// on the same storage, and says what these here do: one JSON array in each line, with the number of the device first.

const PASSWORD = {
  password: toUtf8('invented words for a test'),
}

class Devices {
  readonly #all: Device[] = []
  constructor(private readonly core: Core) {}

  #moving(device: Device) {
    const { signal } = new AbortController()
    const sync = () => device.sync({ signal })
    return {
      number: device.number,
      save: device.save,
      signal,
      sync,
      readOld: () => device.sync({ signal, old: true }),
      readBack: async (): Promise<Synced> => {
        for (let tries = 0; tries < 4; tries++) {
          const synced = await sync()
          if (synced.type !== 'synced' || isReadBack(device.row))
            return synced
        }
        throw new StorageError('busy')
      },
    }
  }

  async create(_: number, address: string, code: string) {
    const device = saved(this.core, this.core.createVault({
      ...PASSWORD,
      setting: 'lowMemory',
      vaultName: 'Home',
      deviceName: 'Extension',
      kit: null,
      clock: CLOCK,
    }).vault)
    await device.save(saving => setPlace(saving, {
      type: 'server',
      address,
      token: newSecret(),
      first: { type: 'invite', code },
    }))
    return this.#all.push(device) - 1
  }

  async join(_: number, code: string, password: string) {
    const joining = new Joining(this.core, {
      type: 'pairing',
      code: toUtf8(code),
      password: toUtf8(password),
    })
    const { vault, place } = await joining.join(PASSWORD, 'Another extension')
    const device = saved(this.core, vault)
    await device.save(saving => setPlace(saving, place))
    return this.#all.push(device) - 1
  }

  id = (at: number) => this.#all[at]!.row.deviceId.toHex()
  add = (at: number, name: string) => this.#all[at]!.add(name)
  names = (at: number) => this.#all[at]!.names()

  edit(at: number, name: string, password: string) {
    return this.#all[at]!.edit((vault) => {
      const { id } = vault.list().find(entry => entry.name === name)!
      vault.edit(id, [
        {
          type: 'password',
          value: toUtf8(password),
        },
      ])
    })
  }

  password(at: number, name: string) {
    return this.#all[at]!.edit((vault) => {
      const { id } = vault.list().find(entry => entry.name === name)!
      return vault.reveal(id, 'password').find(({ current }) => current)!.value
    })
  }

  async sync(at: number) {
    const synced = await this.#all[at]!.sync().catch((error: Error) => error)
    return synced instanceof StorageError
      ? synced.code
      : synced instanceof Error
        ? String(synced)
        : synced.type === 'stopped'
          ? synced.why
          : synced.type
  }

  async pairing(at: number) {
    const device = this.#all[at]!
    const { place, vault, device: id } = (await device.save(startSync))!
    const own = (await storageOf(place, vault).get(id))!
    const { storage } = await wayTo(place, vault, null, new AbortController().signal)
    return await device.edit(vault => vault.pairing(ownerOf(vault, 'invented words for a test'), own.bytes, storage))
  }

  async move(at: number, address: string, invite: string) {
    const moved = await move(this.#moving(this.#all[at]!), { type: 'server', address, invite })
    return moved.type
  }

  updateCode = (at: number, device: string) => updateCode(this.#moving(this.#all[at]!), device, PASSWORD)

  async follow(at: number, code: string, password: string) {
    return (await follow(this.#moving(this.#all[at]!), toUtf8(code), toUtf8(password))).type
  }

  async remove(at: number, device: string) {
    const removed = await removeDevices(this.#moving(this.#all[at]!), [device])
    return removed.type
  }
}

it.runIf(process.env.Y3P_MIXED)('does what the test in Rust says', { timeout: 300_000 }, async () => {
  const devices = new Devices(await loadCore())
  const socket = connect(Number(process.env.Y3P_MIXED), '127.0.0.1')
  await once(socket, 'connect')
  for await (const line of createInterface(socket)) {
    const [what, at, ...rest] = JSON.parse(line) as [keyof Devices, number, string, string]
    const run = devices[what] as (at: number, ...rest: string[]) => unknown
    const answer = await Promise.resolve().then(() => run.call(devices, at, ...rest)).then(
      given => ({ given: given ?? null }),
      (error: Error) => ({ error: error.stack }),
    )
    socket.write(`${JSON.stringify(answer)}\n`)
  }
})
