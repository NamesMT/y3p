import type { Core } from '@y3p/core'
import type { NewPlace } from './calls'
import type { Place } from './place'
import type { Synced } from './run'
import type { Device } from './testing'
import { Buffer } from 'node:buffer'
import { fail, FakeS3 } from '@local/sync-lab/fake-s3'
import { loadCore, toUtf8 } from '@y3p/core'
import { afterEach, beforeAll, beforeEach, expect, it, vi } from 'vitest'
import { ownerOf } from '../store/testing'
import { CLOCK } from '../vault/unlock'
import { syncCalls } from './calls'
import { removeDevices } from './devices'
import { Joining } from './join'
import { isReadBack, setPlace, startSync } from './merge'
import { changeLogin, follow, leaveOld, move, previewOf, updateCode } from './move'
import { storageOf } from './place'
import { takeQuestion } from './question'
import { StorageError } from './storage'
import { keepAll, saved } from './testing'

// They hash passwords, and other checks can run beside them.
vi.setConfig({ testTimeout: 60_000 })

const PASSWORD = 'invented words'

let core: Core
/** Two services */
let old: FakeS3
let next: FakeS3
beforeAll(async () => {
  core = await loadCore()
})
beforeEach(async () => {
  [old, next] = await Promise.all([
    FakeS3.start(),
    FakeS3.start(),
  ])
})
afterEach(() => Promise.all([
  old.stop(),
  next.stop(),
]))

function placeIn(s3: FakeS3, keyId = 'key'): Extract<Place, { type: 's3' }> {
  return {
    type: 's3',
    conditions: true,
    settings: {
      address: s3.address,
      region: 'garage',
      bucket: 'vaults',
      folder: 'y3p',
      keyId,
      secret: 'invented',
      pathStyle: true,
    },
  }
}
const toNext = (): NewPlace => ({ type: 's3', settings: placeIn(next).settings })

function moving(device: Device) {
  const signal = new AbortController().signal
  const sync = () => device.sync({ signal })
  return {
    number: device.number,
    save: device.save,
    signal,
    sync,
    readOld: () => device.sync({ signal, old: true }),
    async readBack(): Promise<Synced> {
      for (let tries = 0; tries < 4; tries++) {
        const synced = await device.sync({ signal })
        if (synced.type !== 'synced' || isReadBack(device.row))
          return synced
      }
      throw new StorageError('busy')
    },
  }
}

async function first(): Promise<Device> {
  const device = saved(core, core.createVault({
    password: toUtf8(PASSWORD),
    setting: 'lowMemory',
    vaultName: 'Home',
    deviceName: 'First',
    kit: null,
    clock: CLOCK,
  }).vault)
  await device.save(saving => setPlace(saving, placeIn(old)))
  await device.sync()
  return device
}
async function joined(from: Device): Promise<Device> {
  await from.sync()
  const { place, vault, device } = (await from.save(startSync))!
  const own = await storageOf(place, vault).get(device)
  const { code, password } = await from.edit(vault => vault.pairing(ownerOf(vault), own!.bytes, {
    type: 's3',
    ...placeIn(old).settings,
  }))
  const made = await new Joining(core, {
    type: 'pairing',
    code: toUtf8(code),
    password: toUtf8(password),
  }).join({
    password: toUtf8(PASSWORD),
  }, 'Next')
  const device2 = saved(core, made.vault)
  await device2.save(saving => setPlace(saving, made.place))
  await device2.sync()
  await from.sync()
  return device2
}
async function followed(device: Device, by: Device): Promise<Synced> {
  const made = await updateCode(moving(by), null, {
    password: toUtf8(PASSWORD),
  })
  if (made.type !== 'code')
    throw new Error(made.type)
  return await follow(moving(device), toUtf8(made.code), toUtf8(made.password))
}
function fileOf(s3: FakeS3, device: Device) {
  return [
    ...s3.objects.keys(),
  ].find(name => name.includes(device.row.deviceId.toHex()))
}

it('moves a vault, and the other device follows with a code', async () => {
  const a = await first()
  const b = await joined(a)
  await a.add('from a')
  expect(await move(moving(a), toNext())).toMatchObject({ type: 'synced', isUploaded: true, reports: [] })
  expect(a.row.sync).toMatchObject({
    address: `${next.address}/vaults`,
    old: { address: `${old.address}/vaults`, noticeDue: null },
    waiting: [
      b.row.deviceId.toHex(),
    ],
  })
  expect(fileOf(next, a)).toBeDefined()

  // The other one still had something, and hears that the vault has moved.
  await b.add('from b')
  expect(await b.sync()).toMatchObject({ type: 'stopped', why: 'moved' })
  expect(await b.names()).toEqual(['from a', 'from b'])
  // It never says that it is synced again, before it is.
  await a.add('later')
  for (let tries = 0; tries < 3; tries++) {
    await a.sync()
    expect(await b.sync()).toMatchObject({ type: 'stopped', why: 'moved' })
  }
  const result = await followed(b, a)
  expect(result).toMatchObject({ type: 'synced', isUploaded: true })
  // Nothing is said to be missing or lost only because the place is new.
  expect(result).toHaveProperty('reports', [])
  expect(b.row.sync!.old).toBeUndefined()
  expect(await a.sync()).toMatchObject({ type: 'synced', reports: [] })
  expect(await a.names()).toEqual(['from a', 'from b', 'later'])
  expect(a.row.sync!.waiting).toBeUndefined()
  // Nobody was taken for a copy.
  expect((await a.edit(vault => vault.devices())).length).toBe(2)
})

it('takes over what others save in the old place while the vault moves', async () => {
  const a = await first()
  const b = await joined(a)
  const late = await joined(a)
  await b.add('in the last moment')
  let isFirst = true
  next.lie = async ({ method, name }) => {
    if (method === 'PUT' && name?.includes(a.row.deviceId.toHex()) && isFirst) {
      isFirst = false
      await b.sync()
    }
    return false
  }
  await move(moving(a), toNext())
  expect(isFirst).toBe(false)
  next.lie = () => false
  expect(await a.names()).toEqual(['in the last moment'])
  expect(a.row.sync!.old!.noticeDue).toBeNull()
  // From now on, nobody looks there without a reason.
  let count = 0
  old.lie = () => {
    count++
    return false
  }
  await a.add('later')
  expect(await a.sync()).toMatchObject({ type: 'synced', isUploaded: true })
  expect(count).toBe(0)
  old.lie = () => false
  // It is in the new place too, for those who only read that.
  await followed(late, a)
  expect(await late.names()).toEqual(['in the last moment', 'later'])
})

it.each([
  [
    'the request to the old',
    () => old,
    false,
  ],
  [
    'the answer of the old',
    () => old,
    true,
  ],
  [
    'the request to the new',
    () => next,
    false,
  ],
  [
    'the answer of the new',
    () => next,
    true,
  ],
] as const)('goes on after %s place got lost, whichever it was', async (_, placeOf, isDone) => {
  const a = await first()
  const b = await joined(a)
  await a.add('kept')
  const [before, s3] = [
    new Map(old.objects),
    placeOf(),
  ]
  let hasLost = true
  for (let lost = 1; hasLost; lost++) {
    const device = a.copy()
    let count = 0
    s3.lie = (_, response) => {
      if (++count !== lost)
        return false
      if (isDone)
        response.writeHead = () => response.destroy()
      else
        response.destroy()
      return !isDone
    }
    await move(moving(device), toNext()).catch((error) => {
      if (!(error instanceof StorageError))
        throw error
    })
    hasLost = count >= lost
    s3.lie = () => false
    if (!device.row.sync!.old)
      await move(moving(device), toNext())
    for (let i = 0; i < 3; i++) {
      if (device.row.sync!.old!.noticeDue)
        device.row.sync!.old!.noticeDue = 0
      expect((await device.sync()).type, `${lost}`).toBe('synced')
    }
    expect(device.row.sync!.old!.noticeDue, `${lost}`).toBe(null)
    expect(await device.names()).toEqual(['kept'])
    const other = b.copy()
    expect(await other.sync(), `${lost}`).toMatchObject({ type: 'stopped', why: 'moved' })
    expect(await other.names()).toEqual(['kept'])
    // The next try begins anew, or it would be a copy of this device.
    old.objects.clear()
    next.objects.clear()
    before.forEach((file, name) => old.objects.set(name, file))
  }
}, 60_000)

it('stays where it is if the new place does not work', async () => {
  const a = await first()
  const before = a.row.sync!.id
  next.lie = (_, response) => {
    response.writeHead(403).end()
    return true
  }
  await expect(move(moving(a), toNext())).rejects.toThrow(StorageError)
  expect(a.row.sync).toMatchObject({ id: before, address: `${old.address}/vaults` })
  expect(await move(moving(a), { type: 's3', settings: placeIn(old).settings })).toEqual({ type: 'same' })
  // Another folder is another place.
  expect(await move(moving(a), {
    type: 's3',
    settings: {
      ...placeIn(old).settings,
      folder: 'other',
    },
  })).toMatchObject({ type: 'synced' })
  expect(a.row.sync!.old).toBeDefined()
  await expect(move(moving(a), toNext())).rejects.toThrow('Changed')
})

it('does not wait for an old place that is gone', async () => {
  const a = await first()
  // Gone once the vault is in the new place, and before the notice
  next.lie = ({ method }) => {
    if (method === 'PUT' && a.row.sync!.old) {
      old.lie = (_, response) => {
        response.writeHead(503).end()
        return true
      }
    }
    return false
  }
  expect(await move(moving(a), toNext())).toMatchObject({ type: 'synced' })
  expect(a.row.sync!.old!.noticeDue).toBeGreaterThan(Date.now())
  await a.add('later')
  expect(await a.sync()).toMatchObject({ type: 'synced', isUploaded: true })
  next.lie = () => false
  old.lie = () => false
  a.row.sync!.old!.noticeDue = 1
  // One reads the upload back, and the next one looks at the old place.
  await a.sync()
  await a.sync()
  expect(a.row.sync!.old!.noticeDue).toBeNull()
})

it('gives up the notice once the old place is gone', async () => {
  const a = await first()
  next.lie = ({ method }) => {
    if (method === 'PUT' && a.row.sync!.old) {
      old.lie = (_, response) => {
        fail(response, 404, 'NoSuchBucket')
        return true
      }
    }
    return false
  }
  expect(await move(moving(a), toNext())).toMatchObject({ type: 'synced' })
  expect(a.row.sync!.old!.noticeDue).toBeNull()
})

it('does not follow before the old place has said what it still has to say', async () => {
  const a = await first()
  const b = await joined(a)
  const c = await joined(a)
  const ids: string[] = []
  for (let i = 0; i < 12; i++)
    ids.push(await a.add(`entry ${i}`))
  for (const device of [a, b, c, a])
    await device.sync()
  await a.edit(vault => ids.forEach(id => vault.trash(Uint8Array.fromHex(id))))
  await a.edit(vault => vault.removeDevice(c.row.deviceId, new Uint8Array(old.objects.get(fileOf(old, c)!)!)))
  await move(moving(a), toNext())
  const { id } = b.row.sync!
  expect(await followed(b, a)).toMatchObject({ type: 'ask' })
  expect(b.row.sync!.id).toBe(id)
  expect(await followed(c, a)).toMatchObject({ type: 'stopped', why: 'removed' })
  expect(c.row.sync).toMatchObject({ address: `${old.address}/vaults` })
})

it('leaves the notice only when it has read everything there', async () => {
  const a = await first()
  const b = await joined(a)
  await b.add('from b')
  // It uploads after the last round there, and then its file can't be read once.
  let isBroken = false
  next.lie = async ({ method, name }) => {
    if (method === 'PUT' && name?.includes(a.row.deviceId.toHex()) && !isBroken) {
      isBroken = true
      await b.sync()
      old.lie = ({ method, name }, response) => {
        if (method !== 'GET' || name !== fileOf(old, b))
          return false
        response.writeHead(503).end()
        return true
      }
    }
    return false
  }
  expect(await move(moving(a), toNext())).toMatchObject({ type: 'synced' })
  expect(isBroken).toBe(true)
  expect(a.row.sync!.old!.noticeDue).toBeGreaterThan(Date.now())
  old.lie = () => false
  a.row.sync!.old!.noticeDue = 1
  for (let i = 0; i < 4; i++)
    await a.sync()
  expect(await a.names()).toEqual(['from b'])
  expect(a.row.sync!.old!.noticeDue).toBeNull()
})

it('deletes the old files only when everybody is in the new place', async () => {
  const a = await first()
  const b = await joined(a)
  await move(moving(a), toNext())
  expect(await leaveOld(moving(a), true)).toEqual({ type: 'waiting' })
  await b.add('from b')
  await followed(b, a)
  await a.sync()
  // A test of the storage was cut off, and somebody wrote what nobody can read.
  const name = fileOf(old, b)!
  old.objects.set(name.replace(/devices.*/, `test-${'0'.repeat(32)}`), Buffer.from('trial'))
  old.objects.set(name, old.objects.get(name)!.subarray(0, 100))
  expect(await leaveOld(moving(a), true)).toEqual({ type: 'left', left: 1 })
  expect([
    ...old.objects.keys(),
  ]).toEqual([name])
  expect(a.row.sync!.old).toBeUndefined()
  expect(await a.names()).toEqual(['from b'])
  expect(await b.sync()).toMatchObject({ type: 'synced', reports: [] })
  // Without deleting, there is nothing to wait for.
  await move(moving(a), {
    type: 's3',
    settings: {
      ...placeIn(old).settings,
      folder: 'other',
    },
  })
  expect(await leaveOld(moving(a), false)).toEqual({ type: 'left', left: null })
  expect(next.objects.size).toBe(2)
})

it('takes a new key, and gives it to the others', async () => {
  const a = await first()
  const b = await joined(a)
  const keys = new Set(['key', 'new-key'])
  old.lie = ({ headers }, response) => {
    if ([...keys].some(key => headers.authorization!.includes(`Credential=${key}/`)))
      return false
    response.writeHead(403).end()
    return true
  }
  await a.sync()
  const known = Object.keys(a.row.sync!.known)
  expect(await changeLogin(moving(a), { type: 's3', keyId: 'new-key', secret: 'other' })).toMatchObject({ type: 'synced', reports: [] })
  expect(Object.keys(a.row.sync!.known)).toEqual(known)
  keys.delete('key')
  await expect(b.sync()).rejects.toThrow('refused')
  await b.add('from b')
  const made = await updateCode(moving(a), null, {
    password: toUtf8(PASSWORD),
  })
  if (made.type !== 'code')
    throw new Error(made.type)
  const code = [
    toUtf8(made.code),
    toUtf8(made.password),
  ] as const
  expect(await b.save(saving => previewOf(saving, ...code))).toEqual({
    type: 's3',
    address: `${old.address}/vaults`,
    account: null,
    isSame: true,
  })
  expect(await follow(moving(b), ...code)).toMatchObject({ type: 'synced', isUploaded: true, reports: [] })
  await a.sync()
  expect(await a.names()).toEqual(['from b'])
  // A code of another vault
  keys.add('key')
  const other = await first()
  await expect(other.save(saving => previewOf(saving, ...code))).rejects.toThrow('WrongCredential')
})

it('keeps what a copy of this device saved in the old place', async () => {
  const a = await first()
  const copy = a.copy()
  await move(moving(a), toNext())
  // It knows nothing of the move, and its upload was on the way.
  await copy.add('from the copy')
  old.objects.set(fileOf(old, a)!, Buffer.from(copy.row.file))
  // This device has another id now, so the user has to press the button again.
  await expect(leaveOld(moving(a), true)).rejects.toThrow('conflict')
  expect(await leaveOld(moving(a), true)).toMatchObject({ type: 'left' })
  expect(await a.names()).toEqual(['from the copy'])
  expect(a.row.sync).toMatchObject({ address: `${next.address}/vaults` })
})

it('does not move to where files of the vault still are', async () => {
  const a = await first()
  await joined(a)
  await move(moving(a), toNext())
  await leaveOld(moving(a), false)
  const { id } = a.row.sync!
  const before = new Map(old.objects)
  expect(await move(moving(a), { type: 's3', settings: placeIn(old).settings })).toEqual({ type: 'notEmpty' })
  expect(a.row.sync!.id).toBe(id)
  expect(old.objects).toEqual(before)
  expect(await a.sync()).toMatchObject({ type: 'synced' })
  // Once somebody has deleted them
  old.objects.clear()
  expect(await move(moving(a), { type: 's3', settings: placeIn(old).settings })).toMatchObject({ type: 'synced' })
})

it('has the last entry of a device that is removed before it followed', async () => {
  const a = await first()
  const b = await joined(a)
  await move(moving(a), toNext())
  // As if this had come just before the notice, and after this device looked there.
  const notice = old.objects.get(fileOf(old, a)!)!
  old.objects.delete(fileOf(old, a)!)
  await b.add('the last one')
  expect(await b.sync()).toMatchObject({ type: 'synced', isUploaded: true })
  old.objects.set(fileOf(next, a)!, notice)
  expect(await removeDevices(moving(a), [
    b.row.deviceId.toHex(),
  ])).toEqual({ type: 'removed', changed: [], unread: [] })
  expect(await a.names()).toEqual(['the last one'])
  expect(await leaveOld(moving(a), true)).toEqual({ type: 'left', left: 0 })
})

it('removes a device whose file in the old place nobody reads', async () => {
  const a = await first()
  const b = await joined(a)
  await move(moving(a), toNext())
  // A removed one had let it in, and later the vault learned of it from somebody else.
  const id = b.row.deviceId.toHex()
  a.row.sync!.old!.strangers = [id]
  old.objects.delete(fileOf(old, a)!)
  await b.add('newer')
  await b.sync()
  expect(await removeDevices(moving(a), [id])).toMatchObject({
    type: 'removed',
    unread: [id],
  })
  expect(await a.names()).toEqual([])
})

it('looks once more before it leaves the old files where they are', async () => {
  const a = await first()
  const b = await joined(a)
  await b.add('from b')
  await move(moving(a), toNext())
  // Without the notice, as if this had come just before it.
  old.objects.delete(fileOf(old, a)!)
  await b.sync()
  expect(await leaveOld(moving(a), false)).toEqual({ type: 'left', left: null })
  expect(await a.names()).toEqual(['from b'])
})

it('waits for a device that joined in the old place after the move', async () => {
  const a = await first()
  const b = await joined(a)
  const c = await joined(b)
  // As if it had come only later.
  const file = old.objects.get(fileOf(old, c)!)!
  const name = fileOf(old, c)!
  old.objects.delete(name)
  const alone = await first()
  expect(alone.row.sync!.waiting).toBeUndefined()
  await move(moving(b), toNext())
  old.objects.set(name, file)
  expect(await leaveOld(moving(b), true)).toEqual({ type: 'waiting' })
  expect(b.row.sync!.waiting).toContain(c.row.deviceId.toHex())
})

it('knows the same bucket at another address', async () => {
  const a = await first()
  await joined(a)
  const settings = {
    ...placeIn(old).settings,
    address: old.address.replace('127.0.0.1', 'localhost'),
  }
  expect(await move(moving(a), { type: 's3', settings })).toMatchObject({ type: 'synced' })
  expect(a.row.sync).toMatchObject({ address: `${settings.address}/vaults` })
  expect(a.row.sync!.old).toBeUndefined()
  expect(old.objects.size).toBe(2)
})

it('tells also a copy of this device that the vault has moved', async () => {
  const a = await first()
  const copy = a.copy()
  await a.add('from a')
  await move(moving(a), toNext())
  await copy.add('from the copy')
  expect(await copy.sync()).toMatchObject({ type: 'stopped', why: 'moved' })
  expect(await copy.sync()).toMatchObject({ type: 'stopped', why: 'moved' })
  expect(copy.row.deviceId).not.toEqual(a.row.deviceId)
})

it('asks again before it leaves a place that it could not read', async () => {
  const a = await first()
  await joined(a)
  await move(moving(a), toNext())
  old.lie = (_, response) => {
    response.writeHead(503).end()
    return true
  }
  expect(await leaveOld(moving(a), false)).toEqual({ type: 'unread' })
  expect(a.row.sync!.old).toBeDefined()
  expect(await leaveOld(moving(a), false, true)).toEqual({ type: 'left', left: null })
})

it('has no old place any more once it is back there', async () => {
  const a = await first()
  const b = await joined(a)
  const made = await updateCode(moving(a), null, {
    password: toUtf8(PASSWORD),
  })
  if (made.type !== 'code')
    throw new Error(made.type)
  await move(moving(b), toNext())
  expect(await follow(moving(b), toUtf8(made.code), toUtf8(made.password))).toMatchObject({ type: 'synced', isUploaded: true })
  expect(b.row.sync).toMatchObject({ address: `${old.address}/vaults` })
  expect(b.row.sync!.old).toBeUndefined()
})

/** It was sending its file when the notice came. */
async function lateInOld(device: Device) {
  const { place, vault, device: id } = (await device.save(startSync))!
  const storage = storageOf(place, vault)
  await storage.put(id, device.row.file, { tag: (await storage.get(id))!.tag })
}

it('asks about what is in the place before, and can then leave it', async () => {
  const a = await first()
  const ids: string[] = []
  for (let i = 0; i < 12; i++)
    ids.push(await a.add(`entry ${i}`))
  const b = await joined(a)
  await move(moving(a), toNext())
  expect(a.row.sync!.old!.noticeDue).toBe(null)
  await b.edit(vault => ids.forEach(id => vault.trash(Uint8Array.fromHex(id))))
  await lateInOld(b)
  expect(await leaveOld(moving(a), false)).toMatchObject({ type: 'ask' })

  const end = (await takeQuestion(a.number))!
  const calls = syncCalls(() => a.save, async () => false)
  const asked = await calls.sync(a.number, { upload: true, answers: [] })
  if (asked.type !== 'ask')
    throw new Error(asked.type)
  expect(asked.entries).toHaveLength(12)
  expect(await calls.sync(a.number, {
    upload: true,
    answers: keepAll(asked.entries),
  })).toMatchObject({ type: 'synced' })
  end()
  expect(await leaveOld(moving(a), false)).toMatchObject({ type: 'left' })
  expect(await a.names()).toHaveLength(12)
})

it('keeps what the user kept in the new place also if the one before is read first', async () => {
  const a = await first()
  const ids: string[] = []
  for (let i = 0; i < 12; i++)
    ids.push(await a.add(`entry ${i}`))
  const b = await joined(a)
  const late = await joined(a)
  await move(moving(a), toNext())
  await followed(b, a)
  await a.sync()
  await b.edit(vault => ids.forEach(id => vault.trash(Uint8Array.fromHex(id))))
  await b.sync()

  const asked = await a.sync({ given: [] })
  if (asked.type !== 'ask')
    throw new Error(asked.type)
  await late.add('late')
  await lateInOld(late)
  expect(await a.sync({
    given: keepAll(asked.entries),
  })).toMatchObject({ type: 'synced' })
  expect(await a.names()).toHaveLength(13)
})
