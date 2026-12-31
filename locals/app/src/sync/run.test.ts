import type { Core } from '@y3p/core'
import type { Place } from './place'
import type { Save } from './run'
import type { Device } from './testing'
import { Buffer } from 'node:buffer'
import { fail, FakeS3 } from '@local/sync-lab/fake-s3'
import { loadCore, toUtf8 } from '@y3p/core'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { copyThere } from '../backup/status'
import { addPasskey, keyFrom } from '../keys/passkey'
import { ownerOf } from '../store/testing'
import { CLOCK } from '../vault/unlock'
import { syncCalls } from './calls'
import { devicesOf, removeDevices, stopEverywhere } from './devices'
import { setPlace } from './merge'
import { placeOf } from './place'
import { takeQuestion, untilAnswered } from './question'
import { syncVault } from './run'
import { StorageError } from './storage'
import { keepAll, saved } from './testing'

// Several devices in one process, each with its own saved row, and a storage that can lie.

// Each has several real password hashes, and other checks can use all cores at the same time.
vi.setConfig({ testTimeout: 30_000 })

let core: Core
let s3: FakeS3
let place: Place
beforeEach(async () => {
  core = await loadCore()
  s3 = await FakeS3.start()
  place = {
    type: 's3',
    conditions: true,
    settings: {
      address: s3.address,
      region: 'garage',
      bucket: 'vaults',
      folder: 'y3p',
      keyId: 'key',
      secret: 'invented',
      pathStyle: true,
    },
  }
})
afterEach(async () => {
  vi.useRealTimers()
  await s3.stop()
})

async function first(): Promise<Device> {
  const device = saved(core, core.createVault({
    password: toUtf8('invented words'),
    setting: 'lowMemory',
    vaultName: 'Home',
    deviceName: 'First',
    kit: null,
    clock: CLOCK,
  }).vault)
  await device.save(saving => setPlace(saving, place))
  return device
}

/** What the functions of `devices.ts` get */
function syncing(device: Device) {
  return {
    number: device.number,
    save: device.save,
    signal: new AbortController().signal,
    sync: () => device.sync(),
  }
}
const idOf = (device: Device) => device.row.deviceId.toHex()
function nameOf(device: Device) {
  return [
    ...s3.objects.keys(),
  ].find(name => name.includes(idOf(device)))!
}

function files(): string[] {
  return [
    ...s3.objects.keys(),
  ].map(name => name.split('/').at(-1)!.slice(0, 16)).sort()
}

async function joined(other: Device): Promise<Device> {
  const { vault } = core.join({
    vaultId: other.row.vaultId,
    deviceId: null,
    files: [...s3.objects].map(([name, bytes]) => ({
      device: Uint8Array.fromHex(name.split('/').at(-1)!.slice(0, 16)),
      bytes: new Uint8Array(bytes),
    })),
    listed: null,
    credential: { type: 'sessionKey', key: other.key },
    deviceName: 'Next',
    pairing: null,
    clock: CLOCK,
  })
  const device = saved(core, vault)
  await device.save(saving => setPlace(saving, place))
  return device
}

const synced = {
  type: 'synced',
  isUploaded: true,
  reports: [],
  unread: [],
  isLost: false,
}

it('does nothing for a vault without a storage', async () => {
  const device = await first()
  await device.save(saving => setPlace(saving, null))
  expect(await device.sync()).toEqual({ type: 'off' })
  expect(s3.requests).toEqual([])
})

it('brings two devices together, and is then quiet', async () => {
  const a = await first()
  await a.add('from a')
  expect(await a.sync()).toEqual(synced)
  const b = await joined(a)
  expect(await b.names()).toEqual(['from a'])
  await b.add('from b')
  expect(await b.sync()).toEqual(synced)
  // What is only from others can wait, until something is asked for.
  expect(await a.sync({ upload: false })).toEqual({ ...synced, isUploaded: false })
  expect(await a.names()).toEqual(['from a', 'from b'])
  for (const device of [a, b, a, b, a, b])
    await device.sync()
  const saves = [a.saves, b.saves]
  s3.requests.length = 0
  expect(await a.sync()).toEqual(synced)
  expect(await b.sync()).toEqual(synced)
  expect([a.saves, b.saves]).toEqual(saves)
  // One list each, and no file.
  expect(s3.requests.map(({ method, name }) => method + name)).toEqual(['GET', 'GET'])
  expect(files()).toHaveLength(2)
})

it('asks the storage whether the clock is right, and remembers if it is not', async () => {
  const day = 24 * 3_600_000
  let ahead = 0
  s3.lie = (_, response) => {
    response.setHeader('date', new Date(Date.now() + ahead).toUTCString())
    return false
  }
  const a = await first()
  await a.sync()
  await a.sync()
  const { saves } = a
  ahead = day - 60_000
  await a.sync()
  expect(a.saves).toBe(saves)
  expect(await a.edit(vault => vault.clock())).toBe('fine')
  for (const days of [10, -10]) {
    ahead = days * day
    expect(await a.sync()).toEqual(synced)
    expect(Math.abs(a.row.sync!.ahead! - ahead)).toBeLessThan(5000)
    // Each edit opens the vault again.
    expect(await a.edit(vault => vault.clock())).toBe('wrong')
    const { saves } = a
    ahead += 60_000
    await a.sync()
    expect(a.saves).toBe(saves)
  }
  ahead = 0
  await a.sync()
  expect(a.row.sync!.ahead).toBeUndefined()
  expect(await a.edit(vault => vault.clock())).toBe('fine')
})

it('reads every file again a day later', async () => {
  const a = await first()
  await a.sync()
  await a.sync()
  s3.requests.length = 0
  vi.useFakeTimers({
    toFake: ['Date'],
    now: Date.now() + 25 * 3_600_000,
  })
  await a.sync()
  expect(s3.requests.filter(({ method, name }) => method === 'GET' && name)).toHaveLength(1)
})

it('uploads again if the storage lost the file, or gives an old one', async () => {
  const a = await first()
  await a.sync()
  const old = new Map(s3.objects)
  await a.add('later')
  await a.sync()
  await a.sync()
  const [name] = [
    ...s3.objects.keys(),
  ] as [string]
  s3.objects.clear()
  expect(await a.sync()).toMatchObject({
    reports: [
      { type: 'missing' },
    ],
    isUploaded: true,
  })
  expect(s3.objects.has(name)).toBe(true)
  await a.sync()
  s3.objects.set(name, old.get(name)!)
  expect(await a.sync()).toMatchObject({
    reports: [
      { type: 'storageWentBack' },
    ],
    isUploaded: true,
  })
  expect(s3.objects.get(name)!.equals(old.get(name)!)).toBe(false)
})

it('knows which upload it has read back', async () => {
  const there = (device: Device) => device.edit(vault => copyThere(vault, device.row))
  const laptop = await first()
  await laptop.add('Bank')
  await laptop.sync()
  // Sent, and nobody has looked yet.
  expect(laptop.row.sync).toMatchObject({
    sent: { kitId: null, passwordSet: 1 },
  })
  expect(await there(laptop)).toBe(null)
  await laptop.sync()
  expect(await there(laptop)).toEqual({
    isRead: true,
    isAll: true,
    changed: { important: [], others: 0 },
  })
  const { copy } = laptop.row.sync!

  await laptop.add('Shop')
  expect(await there(laptop)).toMatchObject({
    isAll: false,
    changed: {
      important: [
        expect.anything(),
      ],
    },
  })
  await laptop.sync()
  expect(laptop.row.sync!.copy).toEqual(copy)
  expect(await there(laptop)).toMatchObject({ isRead: false, isAll: false })
  await laptop.sync()
  expect(await there(laptop)).toMatchObject({ isAll: true })

  // What only others added is in their files.
  const phone = await joined(laptop)
  await phone.add('From the phone')
  await phone.sync()
  await laptop.sync({ upload: false })
  expect(await laptop.names()).toContain('From the phone')
  expect(await there(laptop)).toMatchObject({ isRead: true, isAll: false })
})

it('does not count a file that is gone, or is another one', async () => {
  const laptop = await first()
  await laptop.add('Bank')
  await laptop.sync()
  const old = new Map(s3.objects)
  await laptop.add('Shop')
  await laptop.sync()
  await laptop.sync()
  expect(laptop.row.sync!.copy).toBeDefined()
  s3.objects.clear()
  old.forEach((bytes, name) => s3.objects.set(name, bytes))
  await laptop.sync()
  expect(laptop.row.sync!.copy).toBeUndefined()
  await laptop.sync()
  expect(laptop.row.sync!.copy).toBeDefined()
  s3.objects.clear()
  await laptop.sync({ upload: false }).catch(() => {})
  expect(laptop.row.sync!.copy).toBeUndefined()
})

it('forgets the copy that is gone also while a question is open', async () => {
  const a = await first()
  const ids: string[] = []
  for (let i = 0; i < 30; i++)
    ids.push(await a.add(`entry ${i}`))
  await a.sync()
  const b = await joined(a)
  await b.sync()
  await b.sync()
  expect(b.row.sync!.copy).toBeDefined()
  await a.sync()
  await a.edit(vault => ids.forEach(id => vault.trash(Uint8Array.fromHex(id))))
  await a.sync()
  s3.objects.delete([
    ...s3.objects.keys(),
  ].find(name => name.includes(b.row.deviceId.toHex()))!)
  expect(await b.sync()).toMatchObject({ type: 'ask' })
  expect(b.row.sync!.copy).toBeUndefined()
})

it('uploads at once what only a lost file of another device had', async () => {
  const a = await first()
  await a.sync()
  const b = await joined(a)
  await b.sync()
  await a.sync()
  await b.add('From the phone')
  await b.sync()
  expect(await a.sync({ upload: false })).toMatchObject({ isUploaded: false })
  // Nothing hurries as long as the other file is there.
  expect(await a.sync({ upload: false, onlyOthers: true })).toMatchObject({ isUploaded: false })
  s3.objects.delete([
    ...s3.objects.keys(),
  ].find(name => name.includes(b.row.deviceId.toHex()))!)
  expect(await a.sync({ upload: false, onlyOthers: true })).toMatchObject({
    isUploaded: true,
    reports: [
      { type: 'missing' },
    ],
  })
})

it('gives what it merged also if the upload fails', async () => {
  const a = await first()
  await a.sync()
  const b = await joined(a)
  await b.sync()
  await a.sync()
  await a.edit(vault => vault.changePassword(ownerOf(vault), toUtf8('other words'), 'lowMemory'))
  await a.sync()
  await b.add('Shop')
  s3.lie = ({ method }, response) => {
    if (method === 'PUT')
      fail(response, 503, 'SlowDown')
    return method === 'PUT'
  }
  await expect(b.sync()).rejects.toMatchObject({
    reports: [
      { type: 'passwordChanged' },
    ],
  })
})

it('goes on after an upload whose answer got lost', async () => {
  const a = await first()
  s3.lie = ({ method, name, body }, response) => {
    if (method !== 'PUT')
      return false
    s3.objects.set(name, body)
    response.destroy()
    return true
  }
  await expect(a.sync()).rejects.toMatchObject({ code: 'offline' })
  expect(a.row.state.mark).toBe('started')
  s3.lie = () => false
  const id = a.row.deviceId.toHex()
  s3.requests.length = 0
  expect(await a.sync()).toEqual(synced)
  // It knows that file, so it is no copy, and need not send it again.
  expect(a.row.deviceId.toHex()).toBe(id)
  expect(s3.requests.filter(({ method }) => method === 'PUT')).toEqual([])
})

it('says that it is not uploaded if the storage refuses the file', async () => {
  const a = await first()
  s3.lie = ({ method }, response) => {
    if (method === 'PUT')
      response.writeHead(403).end()
    return method === 'PUT'
  }
  await expect(a.sync()).rejects.toMatchObject({ code: 'refused' })
  expect(a.row.state.mark).toBe('started')
  expect(s3.objects.size).toBe(0)
})

it('gives a copied device a new id, and nothing of either is lost', async () => {
  const a = await first()
  await a.sync()
  const copy = a.copy()
  await a.add('from a')
  await a.sync()
  await copy.add('from the copy')
  const old = copy.row.deviceId.toHex()
  expect(await copy.sync()).toMatchObject({ type: 'synced', isUploaded: true })
  expect(copy.row.deviceId.toHex()).not.toBe(old)
  expect(copy.row.exported).toBe(null)
  expect(await copy.names()).toEqual(['from a', 'from the copy'])
  // The login can be opened with the new id.
  expect(await copy.save(({ vault, found }) => placeOf(vault, found.sync!))).toEqual(place)
  await a.sync()
  expect(await a.names()).toEqual(['from a', 'from the copy'])
  expect(files()).toHaveLength(2)
})

it('lets the second of two copies that upload at the same moment run a round first', async () => {
  const a = await first()
  await a.sync()
  const copy = a.copy()
  await a.add('from a')
  await copy.add('from the copy')
  let isFirst = true
  s3.lie = async ({ method }) => {
    if (method === 'PUT' && isFirst) {
      isFirst = false
      // Between the reading of the own file and the upload
      await copy.sync()
    }
    return false
  }
  await a.sync()
  await copy.sync()
  await a.sync()
  expect(await a.names()).toEqual(['from a', 'from the copy'])
  expect(await copy.names()).toEqual(['from a', 'from the copy'])
})

it('does not write over what a copy uploaded after the round', async () => {
  const a = await first()
  await a.sync()
  // Reads what it uploaded.
  await a.sync()
  const copy = a.copy()
  await a.add('from a')
  await copy.add('from the copy')
  let isFirst = true
  s3.lie = async ({ method, name }) => {
    // The round knows the own file already, so this is just before the upload.
    if (method === 'GET' && name === nameOf(a) && isFirst) {
      isFirst = false
      await copy.sync()
    }
    return false
  }
  await a.sync()
  expect(isFirst).toBe(false)
  s3.lie = () => false
  expect(await a.names()).toEqual(['from a', 'from the copy'])
})

it('stops when this device was removed', async () => {
  const a = await first()
  await a.sync()
  const b = await joined(a)
  await b.sync()
  await a.sync()
  const own = s3.objects.get([
    ...s3.objects.keys(),
  ].find(name => name.includes(b.row.deviceId.toHex()))!)!
  await a.edit(vault => vault.removeDevice(b.row.deviceId, new Uint8Array(own)))
  await a.sync()
  await b.add('too late')
  expect(await b.sync()).toMatchObject({ type: 'stopped', why: 'removed' })
  expect(b.row.state.removed).toBe(true)
  s3.requests.length = 0
  expect(await b.sync()).toMatchObject({ type: 'stopped', why: 'removed' })
  expect(s3.requests).toEqual([])
})

it('asks before many entries go, also after a new start, and takes the answer', async () => {
  const a = await first()
  const ids: string[] = []
  for (let i = 0; i < 30; i++)
    ids.push(await a.add(`entry ${i}`))
  await a.sync()
  const b = await joined(a)
  await b.sync()
  await a.sync()
  await a.edit(vault => ids.forEach(id => vault.trash(Uint8Array.fromHex(id))))
  await a.sync()
  const before = b.saves
  let answers = null as Parameters<NonNullable<Parameters<typeof syncVault>[2]['keepAnswers']>>[0]
  const keepAnswers = (kept: typeof answers): void => void (answers = kept)
  const asked = await b.sync({ keepAnswers })
  if (asked.type !== 'ask')
    throw new Error(asked.type)
  expect(asked.entries).toHaveLength(30)
  expect(b.saves).toBe(before)
  // Without the user, it stays the same question.
  expect(await b.sync({ answers, keepAnswers })).toMatchObject({ type: 'ask' })
  expect(await b.sync({
    answers,
    keepAnswers,
    given: keepAll(asked.entries),
  })).toMatchObject({ type: 'synced' })
  expect(answers).toBe(null)
  expect(await b.names()).toHaveLength(30)
  await a.sync()
  expect(await a.names()).toHaveLength(30)
})

it('ends no other round while a page asks, also if there are fewer to ask about by then', async () => {
  const a = await first()
  const ids: string[] = []
  for (let i = 0; i < 39; i++)
    ids.push(await a.add(`entry ${i}`))
  await a.sync()
  const b = await joined(a)
  await b.sync()
  await a.sync()
  await a.edit(vault => ids.slice(0, 10).forEach(id => vault.trash(Uint8Array.fromHex(id))))
  await a.sync()

  const end = (await takeQuestion(b.number))!
  const asked = await b.sync({ given: [] })
  if (asked.type !== 'ask')
    throw new Error(asked.type)
  expect(asked.entries).toHaveLength(10)
  // Now they are exactly one quarter.
  await b.add('one more')
  s3.requests.length = 0
  expect(await b.sync()).toEqual({ type: 'ask', entries: [], tooLarge: false })
  // Nor does it hold up others at the storage.
  expect(s3.requests).toEqual([])
  expect(await b.names()).toHaveLength(40)
  expect(await b.sync({
    given: keepAll(asked.entries),
  })).toMatchObject({ type: 'synced' })
  expect(await b.names()).toHaveLength(40)

  // Nobody else can ask before that is over.
  expect(await takeQuestion(b.number)).toBe(null)
  const over = untilAnswered(b.number, new AbortController().signal)
  expect(await b.sync()).toMatchObject({ type: 'ask' })
  end()
  await over
  expect(await b.sync()).toMatchObject({ type: 'synced' })
  await a.sync()
  expect(await a.names()).toHaveLength(40)
})

it('keeps what the user kept also if a new worker takes the answers', async () => {
  const a = await first()
  const ids: string[] = []
  for (let i = 0; i < 39; i++)
    ids.push(await a.add(`entry ${i}`))
  await a.sync()
  const b = await joined(a)
  await b.sync()
  await a.sync()
  await a.edit(vault => ids.slice(0, 10).forEach(id => vault.trash(Uint8Array.fromHex(id))))
  await a.sync()

  const end = (await takeQuestion(b.number))!
  const worker = () => syncCalls(() => b.save, async () => false)
  const asked = await worker().sync(b.number, { upload: true, answers: [] })
  if (asked.type !== 'ask')
    throw new Error(asked.type)
  expect(asked.entries).toHaveLength(10)
  // Now they are few enough for no question.
  await b.add('one more')
  expect(await worker().sync(b.number, {
    upload: true,
    answers: keepAll(asked.entries),
  })).toMatchObject({ type: 'synced' })
  end()
  expect(await b.names()).toHaveLength(40)
})

it('looks again if somebody was faster while the background worker took the file', async () => {
  const a = await first()
  let tries = 0
  expect(await a.sync({
    async handOver() {
      if (!tries++)
        throw new StorageError('conflict')
      return false
    },
  })).toEqual(synced)
  expect(tries).toBe(2)
})

it('keeps the earlier copy that opens with the old password', async () => {
  const a = await first()
  await a.sync()
  const b = await joined(a)
  await b.sync()
  await a.sync()
  const { save, passwordSet } = b.row
  await a.edit(vault => vault.changePassword(ownerOf(vault), toUtf8('other words'), 'lowMemory'))
  await a.sync()
  expect(await b.sync()).toMatchObject({
    reports: [
      { type: 'passwordChanged' },
    ],
  })
  const copy = `${String(save.count).padStart(10, '0')}-${save.id}`
  expect(b.row).toMatchObject({
    oldAccess: { password: copy },
    passwordSet: passwordSet + 1,
  })
  await a.edit(vault => vault.changePassword(ownerOf(vault, 'other words'), toUtf8('third words'), 'lowMemory'))
  await a.sync()
  await b.sync()
  expect(b.row.oldAccess!.password).toBe(copy)
})

it('ends a passkey with a new password from another device, and takes no old password for the next one', async () => {
  const a = await first()
  await a.sync()
  const b = await joined(a)
  await b.sync()
  await a.sync()
  const secret = new Uint8Array(32).fill(5)
  const add = (password: string) => b.save(saving => addPasskey(saving, {
    password: toUtf8(password),
  }, { id: 'aa', salt: 'bb', lockSalt: 'cc' }, {
    key: secret,
    lock: new Uint8Array(32).fill(6),
  }))
  await add('invented words')
  expect(keyFrom(core, b.row, secret)).toEqual(b.key)

  await a.edit(vault => vault.changePassword(ownerOf(vault), toUtf8('other words'), 'lowMemory'))
  await a.sync()
  await b.sync()
  expect(b.row.passkey).toBeUndefined()
  expect(() => keyFrom(core, b.row, secret)).toThrow('WrongCredential')
  // It still unlocks the vault here.
  expect(b.row.oldAccess?.password).toBeDefined()
  await expect(add('invented words')).rejects.toThrow('WrongCredential')
  await add('other words')
  expect(keyFrom(core, b.row, secret)).toEqual(b.key)
})

it('names a file that it cannot read, and goes on without it', async () => {
  const a = await first()
  await a.sync()
  const folder = [
    ...s3.objects.keys(),
  ][0]!.slice(0, -20)
  s3.objects.set(`${folder}00000000000000aa.y3p`, s3.objects.get([
    ...s3.objects.keys(),
  ][0]!)!.subarray(0, 50))
  expect(await a.sync()).toMatchObject({
    type: 'synced',
    reports: [
      { type: 'unreadable' },
    ],
  })
  expect(Object.keys(a.row.sync!.known)).toEqual([
    a.row.deviceId.toHex(),
  ])
})

it('takes a file over 4 MiB for one of a later version, and writes over none', async () => {
  const a = await first()
  await a.sync()
  const b = await joined(a)
  await b.sync()
  await a.sync()
  const large = Buffer.concat([
    Buffer.from('Y3PV'),
    Buffer.alloc(5 * 1024 * 1024),
  ])
  s3.objects.set(nameOf(b), large)
  expect(await a.sync()).toMatchObject({
    type: 'synced',
    reports: [
      { type: 'notRecognised', device: b.row.deviceId },
    ],
  })
  await b.add('later')
  expect(await b.sync()).toMatchObject({ type: 'stopped', why: 'newerVersion' })
  expect(s3.objects.get(nameOf(b))!.length).toBe(large.length)
})

it('changes nothing if the list cannot be trusted', async () => {
  const a = await first()
  await a.sync()
  await a.sync()
  const before = structuredClone(a.row)
  for (const status of [200, 404, 500]) {
    s3.lie = ({ name }, response) => {
      if (!name)
        response.writeHead(status).end('<ListBucketResult><IsTruncated>false</IsTruncated>')
      return !name
    }
    await expect(a.sync(), String(status)).rejects.toThrow()
    expect(a.row).toEqual(before)
  }
})

it('ends at once when it is stopped', async () => {
  const a = await first()
  const stop = new AbortController()
  s3.lie = () => {
    stop.abort()
    return true
  }
  await expect(a.sync({ signal: stop.signal })).rejects.toThrow()
  s3.lie = () => false
  expect(await a.sync()).toEqual(synced)
})

it('syncs one at a time', async () => {
  const a = await first()
  let running = 0
  let most = 0
  const slow: Save = async (change) => {
    most = Math.max(most, ++running)
    await new Promise(resolve => setTimeout(resolve, 5))
    running--
    return await a.save(change)
  }
  await Promise.all([1, 2, 3].map(() => syncVault(a.number, slow, { upload: true })))
  expect(most).toBe(1)
  expect(a.row.state.mark).toBe('finished')
})

it('reads everything also if the storage has no tags and one round is not enough', async () => {
  const a = await first()
  await a.sync()
  const others = [await joined(a), await joined(a)]
  for (const [i, device] of others.entries()) {
    await device.add(`from ${i}`)
    await device.sync()
  }
  s3.tags = false
  await a.add('from a')
  expect(await a.sync({ atOnce: 1 })).toMatchObject({ type: 'synced', isUploaded: true })
  expect(await a.names()).toEqual(['from 0', 'from 1', 'from a'])
})

it('says that its own file is gone also if one round is not enough', async () => {
  const a = await first()
  await a.sync()
  const others = [await joined(a), await joined(a)]
  for (const [i, device] of others.entries()) {
    await device.add(`from ${i}`)
    await device.sync()
  }
  s3.objects.delete([
    ...s3.objects.keys(),
  ].find(name => name.includes(a.row.deviceId.toHex()))!)
  expect(await a.sync({ atOnce: 1 })).toMatchObject({
    isUploaded: true,
    reports: [
      { type: 'missing', device: a.row.deviceId },
    ],
  })
})

it('does not say that a file is missing while another one could not be read', async () => {
  const a = await first()
  await a.sync()
  const [b, c] = [await joined(a), await joined(a)]
  await b.sync()
  await a.sync()
  await c.add('from c')
  await c.sync()
  const fileOf = ({ row }: Device) => [
    ...s3.objects.keys(),
  ].find(name => name.includes(row.deviceId.toHex()))!
  s3.objects.delete(fileOf(b))
  const unread = fileOf(c)
  s3.lie = ({ method, name }, response) => {
    if (method !== 'GET' || name !== unread)
      return false
    fail(response, 503, 'SlowDown')
    return true
  }
  expect(await a.sync()).toMatchObject({
    reports: [],
    unread: [
      c.row.deviceId.toHex(),
    ],
  })
  s3.lie = () => false
  expect(await a.sync()).toMatchObject({
    reports: [
      { type: 'missing', device: b.row.deviceId },
    ],
  })
})

it('goes on without a file that cannot be downloaded', async () => {
  const a = await first()
  await a.sync()
  const [b, c] = [await joined(a), await joined(a)]
  await b.sync()
  await c.add('from c')
  await c.sync()
  const broken = b.row.deviceId.toHex()
  s3.lie = ({ method, name }, response) => {
    if (method !== 'GET' || !name.includes(broken))
      return false
    fail(response, 403, 'InvalidObjectState')
    return true
  }
  await a.add('from a')
  expect(await a.sync()).toMatchObject({
    type: 'synced',
    isUploaded: true,
    unread: [broken],
  })
  expect(await a.names()).toEqual(['from a', 'from c'])
  await c.sync()
  expect(await c.names()).toEqual(['from a', 'from c'])
  s3.lie = () => false
  expect(await a.sync()).toMatchObject({ type: 'synced', unread: [] })
})

it('uploads a lost file by itself, but not again and again', async () => {
  const a = await first()
  await a.sync()
  await a.sync()
  s3.objects.clear()
  expect(await a.sync({ upload: false })).toMatchObject({ isUploaded: false, isLost: true })
  vi.useFakeTimers({
    toFake: ['Date'],
    now: Date.now() + 25 * 3_600_000,
  })
  expect(await a.sync({ upload: false })).toMatchObject({ isUploaded: true, isLost: false })
  expect(files()).toEqual([
    a.row.deviceId.toHex(),
  ])
})

it('uploads also if the storage never gives tags, or lists a file that is not there', async () => {
  const a = await first()
  await a.sync()
  const b = await joined(a)
  await b.add('from b')
  await b.sync()
  const listed = '00000000000000aa'
  const [name] = [
    ...s3.objects.keys(),
  ] as [string]
  s3.objects.set(name.replace(/[\da-f]{16}\.y3p$/, `${listed}.y3p`), s3.objects.get(name)!)
  s3.lie = async ({ method, name }, response) => {
    if (method !== 'GET' || !name)
      return false
    const held = s3.objects.get(name)
    if (!held || name.includes(listed))
      fail(response, 404, 'NoSuchKey')
    else
      response.writeHead(200).end(held)
    return true
  }
  await a.add('from a')
  expect(await a.sync({ atOnce: 1 })).toMatchObject({
    isUploaded: true,
    unread: [listed],
  })
  expect(await a.names()).toEqual(['from a', 'from b'])
})

async function pair(): Promise<[Device, Device]> {
  const a = await first()
  await a.sync()
  const b = await joined(a)
  await b.sync()
  await a.sync()
  return [a, b]
}

it('lists who has the vault, and whose file opens with an old password', async () => {
  const [a, b] = await pair()
  await a.edit(vault => vault.changePassword(ownerOf(vault), toUtf8('other words'), 'lowMemory'))
  const found = await devicesOf(syncing(a))
  if (found.type !== 'devices')
    throw new Error(found.type)
  expect(found.devices).toHaveLength(2)
  expect(found.devices.find(({ id }) => id === idOf(a))).toMatchObject({
    name: 'First',
    isThis: true,
    old: { password: false, kit: false },
  })
  expect(found.devices.find(({ id }) => id === idOf(b))).toMatchObject({
    isThis: false,
    hasFile: true,
    seenAt: expect.any(Number),
    old: { password: true },
  })
})

it('removes a device only with everything that it had uploaded, also in the last moment', async () => {
  const [a, b] = await pair()
  await b.add('before')
  await b.sync()
  let reads = 0
  s3.lie = async ({ method, name }) => {
    // The first one is the round. The next one is just before the removal.
    if (method === 'GET' && name === nameOf(b) && ++reads === 2) {
      await b.add('in the last moment')
      await b.sync()
    }
    return false
  }
  expect(await removeDevices(syncing(a), [
    idOf(b),
  ])).toEqual({ type: 'removed', changed: [], unread: [] })
  s3.lie = () => false
  expect(await a.names()).toEqual(['before', 'in the last moment'])
  expect(await b.sync()).toMatchObject({ type: 'stopped', why: 'removed' })
  // Again, after an answer that got lost.
  expect(await removeDevices(syncing(a), [
    idOf(b),
  ])).toMatchObject({ type: 'removed' })
})

it('says what a removed device saved since, and takes it over only if asked', async () => {
  const [a, b] = await pair()
  let isFirst = true
  s3.lie = async ({ method, name }) => {
    // It has not heard of the removal, and saves something after that.
    if (method === 'PUT' && name === nameOf(a) && isFirst) {
      isFirst = false
      await b.add('too late')
      await b.sync()
    }
    return false
  }
  expect(await removeDevices(syncing(a), [
    idOf(b),
  ])).toMatchObject({
    changed: [
      idOf(b),
    ],
  })
  s3.lie = () => false
  expect(await a.names()).toEqual([])
  const answers = await a.save(({ core }) => core.newAnswers())
  answers.mergeRemoved(b.row.deviceId)
  expect(await a.sync({ answers })).toMatchObject({ type: 'synced' })
  expect(await a.names()).toEqual(['too late'])
  expect((await a.sync()) as unknown).toMatchObject({ reports: [] })
})

it('does not remove a device whose file cannot be downloaded now', async () => {
  const [a, b] = await pair()
  await b.add('new')
  await b.sync()
  s3.lie = ({ method, name }, response) => {
    const isHit = method === 'GET' && name === nameOf(b)
    if (isHit)
      fail(response, 503, 'SlowDown')
    return isHit
  }
  await expect(removeDevices(syncing(a), [
    idOf(b),
  ])).rejects.toMatchObject({ code: 'busy' })
  expect(await a.edit(vault => vault.devices().some(({ removed }) => removed))).toBe(false)
})

it('deletes what is stored only once this device has all of it', async () => {
  const [a, b] = await pair()
  await b.add('new')
  await b.sync()
  const whole = s3.objects.get(nameOf(b))!
  s3.objects.set(nameOf(b), whole.subarray(0, 50))
  await expect(stopEverywhere(syncing(a), true)).rejects.toMatchObject({ code: 'conflict' })
  expect(files()).toHaveLength(2)
  s3.objects.set(nameOf(b), whole)
  expect(await stopEverywhere(syncing(a), true)).toEqual({ type: 'stoppedAll', left: 0 })
  expect(files()).toEqual([])
  expect(a.row.sync).toBeUndefined()
  expect(await a.names()).toEqual(['new'])
})

it.each(['another device', 'a copy of this one'])('does not delete what %s saved in the last moment, also without tags', async (who) => {
  const [a, b] = await pair()
  s3.lie = ({ method, name }, response) => {
    const held = s3.objects.get(name)
    if (method !== 'GET' || !held)
      return false
    response.writeHead(200).end(held)
    return true
  }
  s3.tags = false
  await a.sync()
  await a.sync()
  const other = who === 'another device'
    ? b
    : a.copy()
  const { sync, ...rest } = syncing(a)
  const stopping = stopEverywhere({
    ...rest,
    async sync() {
      const result = await sync()
      await other.add('late')
      await other.sync()
      return result
    },
  }, true)
  await expect(stopping).rejects.toMatchObject({ code: 'conflict' })
  expect(s3.objects.has(nameOf(other))).toBe(true)
  await stopEverywhere(syncing(a), true).catch(() => stopEverywhere(syncing(a), true))
  expect(files()).toEqual([])
  expect(await a.names()).toEqual(['late'])
})

it('leaves what a later version stored, and says so', async () => {
  const [a] = await pair()
  s3.objects.set(nameOf(a).replace(/devices.*/, 'objects/1'), Buffer.from('later'))
  expect(await stopEverywhere(syncing(a), true)).toEqual({ type: 'stoppedAll', left: 1 })
  expect(files()).toEqual(['1'])
})

it('says that nobody could read what a removed device saved in the last moment', async () => {
  const [a, b] = await pair()
  let isLate = false
  s3.lie = async ({ method, name }, response) => {
    if (method === 'PUT' && name === nameOf(a) && !isLate) {
      isLate = true
      await b.add('too late')
      const file = await b.save(({ found }) => found.file)
      s3.objects.set(nameOf(b), file as Buffer)
    }
    else if (isLate && method === 'GET' && name === nameOf(b)) {
      fail(response, 503, 'SlowDown')
      return true
    }
    return false
  }
  expect(await removeDevices(syncing(a), [
    idOf(b),
  ])).toEqual({
    type: 'removed',
    changed: [],
    unread: [
      idOf(b),
    ],
  })
})

it('does not delete what another device saved after the last round', async () => {
  const [a, b] = await pair()
  let rounds = 0
  const { sync, ...rest } = syncing(a)
  const stopping = stopEverywhere({
    ...rest,
    async sync() {
      const result = await sync()
      rounds++
      await b.add('late')
      await b.sync()
      return result
    },
  }, true)
  await expect(stopping).rejects.toMatchObject({ code: 'conflict' })
  expect(rounds).toBe(1)
  expect(files()).toHaveLength(2)
  expect(a.row.sync).toBeDefined()
  expect(await stopEverywhere(syncing(a), true)).toEqual({ type: 'stoppedAll', left: 0 })
  expect(await a.names()).toEqual(['late'])
})
