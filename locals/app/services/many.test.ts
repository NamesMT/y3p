import type { OwnServer } from '@local/sync-lab/services'
import type { Core } from '@y3p/core'
import type { IncomingMessage, ServerResponse } from 'node:http'
import type { AddressInfo } from 'node:net'
import type { GivenAnswer } from '../src/sync/merge'
import type { Place } from '../src/sync/place'
import type { Synced } from '../src/sync/run'
import type { Device } from '../src/sync/testing'
import { Buffer } from 'node:buffer'
import { createServer } from 'node:http'
import process from 'node:process'
import { setTimeout as sleep } from 'node:timers/promises'
import { FakeS3 } from '@local/sync-lab/fake-s3'
import { startServer } from '@local/sync-lab/services'
import { loadCore, toUtf8, Y3pError } from '@y3p/core'
import { expect, it } from 'vitest'
import { Dice } from '../../../apps/extension/test/long/dice'
import { ownerOf } from '../src/store/testing'
import { removeDevices } from '../src/sync/devices'
import { Joining, UnreadFile } from '../src/sync/join'
import { isReadBack, setPlace, startSync } from '../src/sync/merge'
import { follow, leaveOld, move, updateCode } from '../src/sync/move'
import { storageOf } from '../src/sync/place'
import { addCode, newSecret, ServerRefusal } from '../src/sync/server'
import { StorageError } from '../src/sync/storage'
import { saved } from '../src/sync/testing'
import { CLOCK } from '../src/vault/unlock'

// Many devices with one vault, at random: they edit, sync, join and are removed, while the network fails and the server
// is killed. No value that somebody saved may go, unless somebody who saw it erased or cleared it, or it was only on a
// device that was removed. After a rest, all have the same. `MANY_SECONDS` and `MANY_SEED` in the environment.

const seconds = Number(process.env.MANY_SECONDS ?? 15)
const seed = Number(process.env.MANY_SEED ?? Date.now() % 1e6)
const PASSWORD = 'invented words'
/** An entry keeps 10 replaced versions. Choosing one makes a new one too. */
const MOST_EDITS = 8

/** Between the devices and the storage. Only `isRough` does it any harm. */
class Network {
  isRough = false
  /** How many of 100 requests go wrong. */
  faults = 20
  address = ''
  /** Those on their way that nobody waits for any more. */
  late = 0
  readonly counts = new Map<string, number>()
  /** The last answers to each question, for a storage that gives old ones. */
  readonly #before = new Map<string, { status: number, headers: Record<string, string>, body: Buffer }>()
  readonly #server = createServer((request, response) => {
    this.#pass(request, response).catch(() => response.destroy())
  })

  constructor(private readonly dice: Dice, private readonly to: () => string, private readonly givesOld: boolean) {}

  async start(): Promise<void> {
    await new Promise<void>(resolve => this.#server.listen(0, '127.0.0.1', resolve))
    this.address = `http://127.0.0.1:${(this.#server.address() as AddressInfo).port}`
  }

  stop(): void {
    this.#server.closeAllConnections()
    this.#server.close()
  }

  #fault(): string {
    const roll = this.dice.roll()
    const share = this.faults / 100
    if (!this.isRough || roll >= share)
      return 'none'
    const fault = [
      'busy',
      'cut before',
      'cut after',
      'late',
      'old',
    ][Math.floor(roll / share * 5)]!
    this.counts.set(fault, (this.counts.get(fault) ?? 0) + 1)
    return fault
  }

  async #pass(request: IncomingMessage, response: ServerResponse): Promise<void> {
    const chunks: Buffer[] = []
    for await (const chunk of request)
      chunks.push(chunk as Buffer)
    const body = Buffer.concat(chunks)
    const fault = this.#fault()
    if (fault === 'busy')
      return void response.writeHead(503).end()
    if (fault === 'cut before')
      return void response.destroy()
    const question = `${request.method} ${request.url}`
    const old = this.#before.get(question)
    if (fault === 'old' && this.givesOld && old && request.method === 'GET')
      return void response.writeHead(old.status, old.headers).end(old.body)
    if (fault === 'late') {
      // The device has given up, and it arrives all the same.
      response.destroy()
      this.late++
      await sleep(this.dice.below(100))
    }
    const { host, connection, 'content-length': _, ...headers } = request.headers
    const given = await fetch(this.to() + request.url, {
      method: request.method,
      headers: headers as Record<string, string>,
      body: body.length
        ? body
        : undefined,
    })
    const answered = {
      status: given.status,
      headers: Object.fromEntries([...given.headers].filter(([name]) => ![
        'connection',
        'transfer-encoding',
        'keep-alive',
        'content-length',
      ].includes(name))),
      body: Buffer.from(await given.arrayBuffer()),
    }
    this.#before.set(question, answered)
    if (fault === 'late')
      this.late--
    if (fault === 'cut after')
      return void response.destroy()
    if (!response.destroyed)
      response.writeHead(answered.status, answered.headers).end(answered.body)
  }
}

/** The values that a vault can still show, with the entry of each, and what everybody has to agree about. */
interface Seen {
  values: Set<string>
  text: string
}

class World {
  readonly log: string[] = []
  readonly done = new Map<string, number>()
  readonly devices: Device[] = []
  /** Those that were removed and have not noticed it. */
  readonly #removed = new Set<Device>()
  /** Values that may go. */
  readonly #gone = new Set<string>()
  readonly #all = new Set<string>()
  readonly #edits = new Map<string, number>()
  /** What each device has in the storage. */
  readonly #uploaded = new Map<Device, { values: Set<string>, file: Buffer }>()
  /** What was typed on each. */
  readonly #own = new Map<Device, string[]>()
  #count = 0
  /** Where the vault is on S3 */
  #folder = 'y3p'
  #isMoving = false
  /** Places before, where the files stayed. */
  #left: string | null = null
  #wereRemoved = false
  /** Then an old place can have a file of one. */
  #hadRemoved = false

  constructor(
    readonly core: Core,
    readonly dice: Dice,
    readonly network: Network,
    readonly s3: FakeS3 | null,
    readonly server: OwnServer | null,
  ) {}

  nameOf = (device: Device) => device.row.deviceId.toHex().slice(0, 4)

  look(device: Device): Promise<Seen> {
    return device.edit((vault) => {
      const values = new Set<string>()
      const lines = vault.list().map(({ id, name, inTrash }) => {
        const versions = vault.reveal(id, 'password')
        versions.forEach(({ value }) => values.add(value))
        return `${id.toHex()} ${name} ${inTrash !== null} ${versions.map(({ value, current, conflicting }) => `${value}${current
          ? '*'
          : conflicting
            ? '!'
            : ''}`).sort()}`
      })
      return {
        values,
        text: lines.sort().join('\n'),
      }
    })
  }

  /** What was there before and is not any more, although nobody wanted that. */
  #lost(before: Set<string>, after: Set<string>): string[] {
    return [...before].filter(value => !after.has(value) && !this.#gone.has(value))
  }

  async begin(place: Place): Promise<void> {
    const device = saved(this.core, this.core.createVault({
      password: toUtf8(PASSWORD),
      setting: 'lowMemory',
      vaultName: 'Home',
      deviceName: 'First',
      kit: null,
      clock: CLOCK,
    }).vault)
    await device.save(saving => setPlace(saving, place))
    this.devices.push(device)
  }

  #newValue(device: Device): string {
    const value = `value-${++this.#count}`
    this.#all.add(value)
    if (this.#removed.has(device))
      this.#gone.add(value)
    this.#own.set(device, [
      ...this.#own.get(device) ?? [],
      value,
    ])
    return value
  }

  // What a user does.

  async add(device = this.dice.pick([
    ...this.devices,
    ...this.#removed,
  ])): Promise<string> {
    const value = this.#newValue(device)
    await device.edit(vault => vault.addEntry('password', [
      { type: 'name', value: `entry-${this.#count}` },
      {
        type: 'password',
        value: toUtf8(value),
      },
    ]))
    return `${this.nameOf(device)} adds ${value}`
  }

  /** Something with an entry, after which only `mayGo` may be gone from this vault. */
  async #change(what: 'edit' | 'trash' | 'restore' | 'erase' | 'clear' | 'choose'): Promise<string | null> {
    const device = this.dice.pick([
      ...this.devices,
      ...this.#removed,
    ])
    const entries = await device.edit(vault => vault.list())
    const fitting = entries.filter(({ inTrash, name }) => what === 'restore' || what === 'erase'
      ? inTrash !== null
      : what === 'edit' || what === 'choose'
        ? inTrash === null && (this.#edits.get(name) ?? 0) < MOST_EDITS
        : inTrash === null)
    if (!fitting.length)
      return null
    const { id, name } = this.dice.pick(fitting)
    const before = await this.look(device)
    const versions = await device.edit(vault => vault.reveal(id, 'password'))
    // Only what the user wanted gone, whatever else goes with it.
    const mayGo = new Set(versions
      .filter(({ current, conflicting }) => what === 'erase' || (what === 'clear' && !current && !conflicting))
      .map(({ value }) => value))
    let said = `${this.nameOf(device)}: ${what} ${name}`
    if (what === 'edit') {
      this.#edits.set(name, (this.#edits.get(name) ?? 0) + 1)
      const value = this.#newValue(device)
      said += ` to ${value}`
      await device.edit(vault => vault.edit(id, [
        {
          type: 'password',
          value: toUtf8(value),
        },
      ]))
    }
    else if (what === 'choose') {
      const stamps = await device.edit(vault => vault.reveal(id, 'password').map(({ stamp }) => stamp))
      this.#edits.set(name, (this.#edits.get(name) ?? 0) + 1)
      await device.edit(vault => vault.chooseVersion(id, 'password', this.dice.pick(stamps)))
    }
    else {
      await device.edit(vault => what === 'clear'
        ? vault.clearHistory(id, 'password')
        : vault[what](id))
    }
    const after = await this.look(device)
    const missing = this.#lost(before.values, after.values)
    if (missing.some(value => !mayGo.has(value)))
      throw new Error(`${said} took away ${missing}`)
    missing.forEach(value => this.#gone.add(value))
    return said
  }

  edit = () => this.#change('edit')
  trash = () => this.#change('trash')
  restore = () => this.#change('restore')
  erase = () => this.#change('erase')
  clear = () => this.#change('clear')
  choose = () => this.#change('choose')

  /** One sync, which can be cut off. Whatever comes of it, nothing may be gone. */
  async #syncOne(device: Device): Promise<string> {
    const before = await this.look(device)
    const stop = new AbortController()
    const timer = this.network.isRough && this.dice.chance(0.1)
      ? setTimeout(() => stop.abort(), this.dice.below(60))
      : undefined
    let result: Synced | undefined
    let said: string
    // Somebody types while it runs.
    const isTyping = this.network.isRough && this.dice.chance(0.15)
    const typed = isTyping
      ? sleep(this.dice.below(30)).then(() => this.add(device)).catch((error) => {
          // This sync may have just told the device that it was removed: then it takes no more edits.
          if (!(this.#removed.has(device) && error instanceof Y3pError && error.code === 'ReadOnly'))
            throw error
        })
      : null
    try {
      result = await this.#answered(device, stop.signal)
      said = result.type
    }
    catch (error) {
      const isRefused = error instanceof StorageError && error.code === 'refused' && this.#removed.has(device)
      if (!isRefused && (!this.network.isRough || !(error instanceof StorageError || stop.signal.aborted)))
        throw error
      said = error instanceof StorageError
        ? error.code
        : 'cut off'
    }
    clearTimeout(timer)
    await typed
    const after = await this.look(device)
    const missing = this.#lost(new Set([
      ...before.values,
      ...this.#own.get(device) ?? [],
    ]), after.values)
    if (missing.length)
      throw new Error(`A sync of ${this.nameOf(device)} took away ${missing}`)
    if (result?.type === 'stopped' && !(result.why === 'moved' && (this.#isMoving || (this.s3 && this.network.isRough)))) {
      if (result.why !== 'removed' || !this.#removed.delete(device))
        throw new Error(`${this.nameOf(device)} stopped: ${result.why}`)
    }
    if (result?.type === 'synced' && result.isUploaded && !isTyping) {
      this.#uploaded.set(device, {
        values: after.values,
        file: Buffer.from(device.row.file),
      })
    }
    return said
  }

  async #answered(device: Device, signal: AbortSignal, old = false): Promise<Synced> {
    let given: GivenAnswer[] | undefined
    for (;;) {
      const result = await device.sync({
        signal,
        old,
        given,
      })
      if (result.type !== 'ask')
        return result
      this.done.set('answered', (this.done.get('answered') ?? 0) + 1)
      given = [
        ...given ?? [],
        ...result.entries.map(({ id, removal }) => ({
          id: id.toHex(),
          removal,
          answer: this.dice.pick(['accept', 'keep'] as const),
        })),
      ]
    }
  }

  async sync(): Promise<string> {
    const device = this.dice.pick([
      ...this.devices,
      ...this.#removed,
    ])
    if (this.#removed.has(device) && this.server) {
      const said = await this.#syncOne(device)
      if (said === 'synced' || said === 'stopped')
        throw new Error(`${this.nameOf(device)} still has access`)
      if (said === 'refused')
        this.#removed.delete(device)
      return `${this.nameOf(device)}, which was removed: ${said}`
    }
    return `${this.nameOf(device)} syncs: ${await this.#syncOne(device)}`
  }

  async syncTogether(): Promise<string | null> {
    if (this.devices.length < 2)
      return null
    const said = await Promise.all(this.devices.map(async device => `${this.nameOf(device)} ${await this.#syncOne(device)}`))
    return `together: ${said.join(', ')}`
  }

  async join(): Promise<string | null> {
    if (this.devices.length >= 5)
      return null
    const from = this.dice.pick(this.devices)
    // It asks many questions, and stops at the first that fails.
    this.network.faults = 4
    try {
      const { code, password } = await this.#pairing(from)
      const joining = new Joining(this.core, {
        type: 'pairing',
        code: toUtf8(code),
        password: toUtf8(password),
      })
      const before = this.#uploaded.get(from)?.values ?? new Set<string>()
      const { vault, place } = await joining.join({
        password: toUtf8(PASSWORD),
      }, 'Next')
      const device = saved(this.core, vault)
      await device.save(saving => setPlace(saving, place))
      const { values } = await this.look(device)
      const missing = this.#lost(before, values)
      // A storage that gives old answers can hide something, until the next sync.
      if (missing.length && !this.s3)
        throw new Error(`${this.nameOf(device)} joined without ${missing}`)
      this.devices.push(device)
      return `${this.nameOf(device)} joins through ${this.nameOf(from)}`
    }
    catch (error) {
      if (this.network.isRough && (error instanceof StorageError || error instanceof ServerRefusal || error instanceof UnreadFile
        // `InvalidValue`: somebody typed after the upload.
        || ['StorageChanged', 'InvalidValue'].includes((error as Error).message))) {
        return `joining fails: ${(error as Error).message}`
      }
      throw error
    }
    finally {
      this.network.faults = 20
    }
  }

  /** Like `pairing` in `calls.ts`. */
  async #pairing(from: Device): Promise<{ code: string, password: string }> {
    const said = await this.#syncOne(from)
    if (said !== 'synced')
      throw new StorageError('busy')
    const { place, vault, device } = (await from.save(startSync))!
    const own = await storageOf(place, vault).get(device)
    if (!own)
      throw new StorageError('conflict')
    if (place.type === 's3')
      return await from.edit(vault => vault.pairing(ownerOf(vault, PASSWORD), own.bytes, { type: 's3', ...place.settings }))
    if (place.type !== 'server')
      throw new Error('Not in this test')
    const deviceCode = newSecret()
    await addCode(place, vault, deviceCode, null)
    return await from.edit(vault => vault.pairing(ownerOf(vault, PASSWORD), own.bytes, { type: 'server', address: place.address, deviceCode }))
  }

  async remove(): Promise<string | null> {
    if (this.devices.length < 4)
      return null
    const other = this.dice.pick(this.devices)
    const by = this.dice.pick(this.devices.filter(device => device !== other))
    const id = other.row.deviceId.toHex()
    const isKnown = await by.edit(vault => vault.devices().some(one => one.id.toHex() === id))
    // On S3 nobody sees a device that never saved there, so nobody can remove it.
    if (!isKnown && this.s3)
      return null
    // It uploads something at the same time.
    const isRacing = this.dice.chance(0.6)
    if (isRacing)
      await this.add(other)
    const own = (await this.look(other)).values
    this.devices.splice(this.devices.indexOf(other), 1)
    this.#removed.add(other)
    this.#wereRemoved = true
    this.#hadRemoved = true
    // Whatever reached one of these is not only there.
    const spread = new Set<string>()
    for (const device of this.devices)
      (await this.look(device)).values.forEach(value => spread.add(value))
    // An old answer would hide what is there now. That is not what this is about.
    const wasRough = this.network.isRough
    this.network.isRough = wasRough && !this.s3
    // Without conditions, an upload from before could still take the place of a later one.
    while (this.s3 && this.network.late)
      await sleep(5)
    const racing = isRacing
      ? sleep(this.dice.below(60)).then(() => this.#syncOne(other))
      : null
    let isChanged = false
    try {
      for (let tries = 0; ; tries++) {
        if (tries === 10)
          this.network.isRough = false
        try {
          const result = await removeDevices({
            number: by.number,
            save: by.save,
            signal: new AbortController().signal,
            sync: () => this.#answered(by, new AbortController().signal),
          }, [id])
          if (result.type !== 'removed')
            throw new Error(`Removing came to ${result.type}`)
          if (result.unread.length || (result.changed.length && (!isRacing || this.server)))
            throw new Error(`Removing left ${JSON.stringify(result)}`)
          isChanged = result.changed.length > 0
          break
        }
        catch (error) {
          if (!(error instanceof StorageError) || tries > 12)
            throw error
        }
      }
    }
    finally {
      await racing?.catch(() => {})
      this.network.isRough = wasRough
    }
    await racing
    if (isRacing && !this.server) {
      // It can have come after all. Then the next sync says so.
      this.network.isRough = false
      const result = await this.#answered(by, new AbortController().signal)
      this.network.isRough = wasRough
      isChanged ||= 'reports' in result && result.reports.some(({ type }) => type === 'removedDeviceChanged')
    }
    const inVault = await by.edit(vault => vault.devices().find(one => one.id.toHex() === id))
    // On our server its access has ended, whether the vault knows it or not.
    if (inVault
      ? !inVault.removed
      : isKnown) {
      throw new Error(`${this.nameOf(other)} is still in the vault`)
    }
    const { values } = await this.look(by)
    const there = this.#uploaded.get(other)
    // A storage without conditions can have taken a late upload over it.
    const uploaded = there && (!this.s3 || this.s3.objects.get(this.#fileOf(other))?.equals(there.file))
      ? there.values
      : new Set<string>()
    const missing = this.#lost(uploaded, values)
    // The user is told about it, and decides.
    if (isChanged)
      this.done.set('changed', (this.done.get('changed') ?? 0) + 1)
    else if (missing.length)
      throw new Error(`${this.nameOf(by)} removed ${this.nameOf(other)} without its ${missing}`)
    // What it had not uploaded is only there.
    const known = new Set<string>()
    for (const device of this.devices)
      (await this.look(device)).values.forEach(value => known.add(value))
    const lost = this.#lost(spread, known)
    if (lost.length)
      throw new Error(`Removing ${this.nameOf(other)} took away ${lost}`)
    own.forEach(value => known.has(value) || this.#gone.add(value))
    return `${this.nameOf(by)} removes ${this.nameOf(other)}`
  }

  #fileOf(device: Device): string {
    return `${this.#folder}/${device.row.vaultId.toHex()}/devices/${device.row.deviceId.toHex()}.y3p`
  }

  /** The storage loses a file. Its device notices it. */
  async loseFile(): Promise<string | null> {
    if (!this.s3)
      return null
    const device = this.dice.pick(this.devices)
    if (!this.s3.objects.delete(this.#fileOf(device)))
      return null
    this.#uploaded.delete(device)
    return `the storage loses the file of ${this.nameOf(device)}`
  }

  /** To another folder, while the others go on. Then they follow, and the old files go. */
  async move(): Promise<string | null> {
    if (!this.s3)
      return null
    const mover = this.dice.pick(this.devices)
    const others = this.devices.filter(device => device !== mover)
    const { place } = (await mover.save(startSync))!
    if (place.type !== 's3')
      throw new Error(place.type)
    const settings = {
      ...place.settings,
      folder: `folder-${this.#count++}`,
    }
    // Not to where old files still are
    if (this.#left && this.dice.chance(0.3)) {
      const folder = this.#left
      const { type } = await this.#untilDone(() => move(this.#moving(mover), {
        type: 's3',
        settings: { ...settings, folder },
      }))
      if (type !== 'notEmpty' && type !== 'here')
        throw new Error(`Moved into ${folder}: ${type}`)
    }
    const before = this.#folder
    const wereRemoved = this.#wereRemoved
    // They would only hear that the vault has moved.
    this.#removed.clear()
    this.#isMoving = true
    try {
      const going = this.#untilDone(async () => {
        if (!mover.row.sync!.old) {
          const { type } = await move(this.#moving(mover), { type: 's3', settings })
          if (type === 'here' || type === 'same' || type === 'notEmpty')
            throw new StorageError('busy')
        }
      })
      for (const device of this.dice.chance(0.7)
        ? others
        : []) {
        await this.add(device)
        await this.#syncOne(device)
      }
      await going
      for (const device of others) {
        if (this.dice.chance(0.5))
          await this.add(device)
        const made = await this.#untilDone(async () => {
          const made = await updateCode(this.#moving(mover), null, {
            password: toUtf8(PASSWORD),
          })
          if (made.type !== 'code')
            throw new Error(`No code: ${JSON.stringify(made)}`)
          return made
        })
        await this.#untilDone(async () => {
          if (await this.#folderOf(device) !== settings.folder)
            await follow(this.#moving(device), toUtf8(made.code), toUtf8(made.password))
        })
      }
      this.#folder = settings.folder
      this.#wereRemoved = false
      this.#uploaded.clear()
      const wasRough = this.network.isRough
      this.network.isRough = false
      // What was late has arrived.
      await sleep(150)
      for (const device of [...others, mover])
        await this.#syncOne(device)
      const isEmptied = this.dice.chance(0.5)
      const result = await leaveOld(this.#moving(mover), isEmptied)
      if (!isEmptied)
        this.#left = before
      // What a removed device still wrote stays.
      const isLeft = result.type === 'left' && result.left === [
        ...this.s3.objects.keys(),
      ].filter(name => name.startsWith(`${before}/`)).length
      if (isEmptied
        ? !isLeft || (result.left && !wereRemoved && !this.#hadRemoved)
        : result.type !== 'left') {
        throw new Error(`The old place: ${JSON.stringify(result)} ${JSON.stringify([
          mover.row.deviceId.toHex(),
          mover.row.sync!.waiting,
          others.map(({ row }) => [
            row.deviceId.toHex(),
            row.sync!.address,
            row.sync!.sent,
          ]),
        ])} ${[
          ...this.s3.objects.keys(),
        ].filter(name => name.startsWith(before))}`)
      }
      this.network.isRough = wasRough
    }
    finally {
      this.#isMoving = false
    }
    return `${this.nameOf(mover)} moves the vault to ${settings.folder}`
  }

  #folderOf(device: Device): Promise<string | null> {
    return device.save(startSync).then(start => start?.place.type === 's3'
      ? start.place.settings.folder
      : null)
  }

  #moving(device: Device) {
    const { signal } = new AbortController()
    const sync = () => this.#answered(device, signal)
    return {
      number: device.number,
      save: device.save,
      signal,
      sync,
      readOld: () => this.#answered(device, signal, true),
      readBack: async () => {
        for (let tries = 0; tries < 4; tries++) {
          const synced = await sync()
          if (synced.type !== 'synced' || isReadBack(device.row))
            return synced
        }
        throw new StorageError('busy')
      },
    }
  }

  /** Again after everything that a bad network does, and in the end without one. */
  async #untilDone<T>(run: () => Promise<T>): Promise<T> {
    const wasRough = this.network.isRough
    try {
      for (let tries = 0; ; tries++) {
        if (tries === 10)
          this.network.isRough = false
        try {
          return await run()
        }
        catch (error) {
          if (!(error instanceof StorageError) || tries > 12)
            throw error
        }
      }
    }
    finally {
      this.network.isRough = wasRough
    }
  }

  async kill(): Promise<string | null> {
    if (!this.server)
      return null
    const syncing = this.devices.map(device => this.#syncOne(device))
    await sleep(this.dice.below(40))
    await this.server.kill()
    const said = await Promise.all(syncing)
    await this.server.start()
    return `the server is killed: ${said}`
  }

  /** Nothing fails any more: all devices must agree soon, and have everything. */
  async rest(): Promise<string> {
    this.network.isRough = false
    // What was late has arrived.
    await sleep(150)
    this.#removed.clear()
    let looks: Seen[] = []
    for (let round = 1; ; round++) {
      for (const device of this.devices)
        await this.#syncOne(device)
      looks = await Promise.all(this.devices.map(device => this.look(device)))
      if (looks.every(({ text }) => text === looks[0]!.text))
        break
      if (round === 10)
        throw new Error(`They do not agree:\n${looks.map(({ text }) => text).join('\n\n')}`)
    }
    const missing = this.#lost(this.#all, looks[0]!.values)
    if (missing.length)
      throw new Error(`Nobody has ${missing} any more`)
    this.network.isRough = true
    return `they rest: ${this.devices.length} devices, ${looks[0]!.values.size} of ${this.#all.size} values`
  }
}

const STEPS: [Exclude<keyof World, 'log' | 'done' | 'devices' | 'core' | 'dice' | 'network' | 's3' | 'server' | 'nameOf' | 'look' | 'begin'>, number][] = [
  ['add', 10],
  ['edit', 25],
  ['choose', 4],
  ['trash', 6],
  ['restore', 3],
  ['erase', 5],
  ['clear', 3],
  ['sync', 40],
  ['syncTogether', 8],
  ['join', 6],
  ['remove', 4],
  ['loseFile', 1],
  ['kill', 1],
  ['move', 2],
  ['rest', 2],
]

it.for(['s3', 's3 without conditions', 'server'] as const)('no value is lost with many devices on %s', { timeout: (seconds + 120) * 1000 }, async (kind) => {
  const dice = new Dice(seed)
  const server = kind === 'server'
    ? await startServer({
        'requests': 1_000_000,
        'joins': 100_000,
        'used-ids': 100_000,
        'codes': 1000,
        'transfers': 1000,
        'transfers-person': 1000,
      })
    : null
  const s3 = server
    ? null
    : await FakeS3.start()
  const network = new Network(dice, () => (server ?? s3!).address, !!s3)
  await network.start()
  const world = new World(await loadCore(), dice, network, s3, server)
  const all = STEPS.reduce((sum, [, weight]) => sum + weight, 0)
  const start = Date.now()
  let count = 0
  try {
    if (s3)
      s3.conditions = kind === 's3'
    await world.begin(server
      ? {
          type: 'server',
          address: network.address,
          token: newSecret(),
          first: { type: 'invite', code: await server.invite() },
        }
      : {
          type: 's3',
          conditions: kind === 's3',
          settings: {
            address: network.address,
            region: 'garage',
            bucket: 'vaults',
            folder: 'y3p',
            keyId: 'key',
            secret: 'invented',
            pathStyle: true,
          },
        })
    await world.join()
    await world.join()
    network.isRough = true
    while (Date.now() - start < seconds * 1000) {
      let at = dice.below(all)
      const [name] = STEPS.find(([, weight]) => (at -= weight) < 0)!
      const said = await world[name]()
      if (said === null)
        continue
      count++
      world.log.push(`${count}. ${said}`)
      world.done.set(name, (world.done.get(name) ?? 0) + 1)
    }
    world.log.push(await world.rest())
  }
  catch (error) {
    throw new Error(`${(error as Error).stack}\n\nSeed ${seed}, ${kind}, after ${count} steps. The last ones:\n${world.log.slice(-40).join('\n')}`, { cause: error })
  }
  finally {
    network.stop()
    await s3?.stop()
    await server?.stop()
  }
  console.warn(`Seed ${seed}, ${kind}: ${count} steps ${JSON.stringify(Object.fromEntries(world.done))}, network ${JSON.stringify(Object.fromEntries(network.counts))}. ${world.log.at(-1)}`)
  expect(count).toBeGreaterThan(0)
})
