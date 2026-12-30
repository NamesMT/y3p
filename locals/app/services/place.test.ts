import type { OwnServer } from '@local/sync-lab/services'
import type { Core } from '@y3p/core'
import type { AddressInfo } from 'node:net'
import type { Device } from '../src/sync/testing'
import { createServer } from 'node:http'
import { FakeS3 } from '@local/sync-lab/fake-s3'
import { startServer } from '@local/sync-lab/services'
import { loadCore, toUtf8 } from '@y3p/core'
import { afterAll, beforeAll, expect, it, vi } from 'vitest'
import { ownerOf } from '../src/store/testing'
import { devicesOf, removeDevices, stopEverywhere } from '../src/sync/devices'
import { Joining } from '../src/sync/join'
import { isReadBack, setPlace, startSync } from '../src/sync/merge'
import { changeLogin, follow, leaveOld, move, updateCode } from '../src/sync/move'
import { storageOf } from '../src/sync/place'
import { addCode, endAccess, endAccessOfRemoved, join, newSecret, serverStorage } from '../src/sync/server'
import { StorageError } from '../src/sync/storage'
import { saved } from '../src/sync/testing'
import { CLOCK } from '../src/vault/unlock'

// Vaults on our real server: who has access, and what a thief can do.

const PASSWORD = 'invented words'

let core: Core
let server: OwnServer
beforeAll(async () => {
  core = await loadCore()
  server = await startServer({ joins: 1000 })
}, 600_000)
afterAll(() => server?.stop())

async function first(): Promise<Device> {
  const device = saved(core, core.createVault({
    password: toUtf8(PASSWORD),
    setting: 'lowMemory',
    vaultName: 'Home',
    deviceName: 'First',
    kit: null,
    clock: CLOCK,
  }).vault)
  const code = await server.invite()
  await device.save(saving => setPlace(saving, {
    type: 'server',
    address: server.address,
    token: newSecret(),
    first: { type: 'invite', code },
  }))
  await device.sync()
  return device
}

async function joined(from: Device): Promise<Device> {
  await from.sync()
  const { place, vault, device } = (await from.save(startSync))!
  if (place.type !== 'server')
    throw new Error(place.type)
  const own = await storageOf(place, vault).get(device)
  const deviceCode = newSecret()
  await addCode(place, vault, deviceCode, null)
  const { code, password } = await from.edit(vault => vault.pairing(ownerOf(vault, PASSWORD), own!.bytes, { type: 'server', address: place.address, deviceCode }))
  const joining = new Joining(core, {
    type: 'pairing',
    code: toUtf8(code),
    password: toUtf8(password),
  })
  const made = await joining.join({
    password: toUtf8(PASSWORD),
  }, 'Next')
  const next = saved(core, made.vault)
  await next.save(saving => setPlace(saving, made.place))
  await next.sync()
  return next
}

async function loginOf(device: Device) {
  const { place, vault, device: id } = (await device.save(startSync))!
  if (place.type !== 'server')
    throw new Error(place.type)
  return { place, vault, id }
}

it('ends what a stolen device added after the user saw the list', async () => {
  const a = await first()
  const stolen = await joined(a)
  const other = await joined(a)
  const { place, vault, id } = await loginOf(a)
  const { place: thief, id: stolenId } = await loginOf(stolen)
  const { id: otherId } = await loginOf(other)
  const shown = [id, stolenId, otherId]

  /** Registers one more device through another one. */
  async function add(token: string, device: string) {
    const code = newSecret()
    const access = {
      device,
      token: newSecret(),
    }
    await addCode({ address: server.address, token }, vault, code, null)
    await join(server.address, code, access, null)
    return access.token
  }
  const between = await add(thief.token, 'b0b0b0b0b0b0b0b0')
  const last = await add(between, 'c0c0c0c0c0c0c0c0')
  // It leaves, so that nothing on the list leads to the last one.
  await endAccess({ address: server.address, token: between }, vault, 'b0b0b0b0b0b0b0b0')
  // The user adds one of their own in the same moment.
  const mine = await add(place.token, 'd0d0d0d0d0d0d0d0')

  await a.sync()
  expect(await removeDevices({
    number: a.number,
    save: a.save,
    signal: new AbortController().signal,
    sync: () => a.sync(),
  }, [stolenId], shown)).toMatchObject({ type: 'removed' })
  const has = (token: string) => serverStorage({ address: server.address, token }, vault).list().then(() => true, error => error.code)
  expect(await has(thief.token)).toBe('refused')
  expect(await has(last)).toBe('refused')
  expect(await has(mine)).toBe(true)
  expect((await other.sync()).type).toBe('synced')
})

function moving(device: Device) {
  const signal = new AbortController().signal
  return {
    number: device.number,
    save: device.save,
    signal,
    sync: () => device.sync({ signal }),
    readOld: () => device.sync({ signal, old: true }),
    async readBack() {
      let synced = await device.sync({ signal })
      while (synced.type === 'synced' && !isReadBack(device.row))
        synced = await device.sync({ signal })
      return synced
    },
  }
}
async function followed(device: Device, by: Device) {
  const made = await updateCode(moving(by), device.row.deviceId.toHex(), {
    password: toUtf8(PASSWORD),
  })
  if (made.type !== 'code')
    throw new Error(made.type)
  return await follow(moving(device), toUtf8(made.code), toUtf8(made.password))
}

it('moves to another server, and the others follow with a code each', async () => {
  const other = await startServer()
  try {
    const a = await first()
    const b = await joined(a)
    const { place: before, vault } = await loginOf(a)
    // An invite that does not work changes nothing, and another one can be typed.
    await expect(move(moving(a), { type: 'server', address: other.address, invite: 'invented' })).rejects.toThrow('code')
    expect(a.row.sync).toMatchObject({ address: server.address })
    expect(a.row.sync!.next).toBeUndefined()
    expect(await move(moving(a), { type: 'server', address: other.address, invite: await other.invite() })).toMatchObject({ type: 'synced', reports: [] })
    await b.add('from b')
    expect(await b.sync()).toMatchObject({ type: 'stopped', why: 'moved' })
    // The code is for one device only.
    const made = await updateCode(moving(a), 'b0b0b0b0b0b0b0b0', {
      password: toUtf8(PASSWORD),
    })
    if (made.type !== 'code')
      throw new Error(made.type)
    await expect(follow(moving(b), toUtf8(made.code), toUtf8(made.password))).rejects.toThrow('code')
    expect(b.row.sync).toMatchObject({ address: server.address })
    expect(await followed(b, a)).toMatchObject({ type: 'synced', reports: [] })
    await a.sync()
    expect(await a.names()).toEqual(['from b'])

    expect(await leaveOld(moving(a), true)).toEqual({ type: 'left', left: 0 })
    await expect(serverStorage(before, vault).list()).rejects.toThrow('refused')
    expect((await b.sync()).type).toBe('synced')
  }
  finally {
    await other.stop()
  }
})

it('goes on with a server that let the vault in, but its answer got lost', async () => {
  const other = await startServer()
  try {
    const a = await first()
    const invite = await other.invite()
    let isCut = false
    const save = (async (change: any) => {
      const given = await a.save(change)
      // It is asked for now, and the page is closed after that.
      if (a.row.sync?.next && !isCut) {
        isCut = true
        const next = a.row.sync.next
        const { token } = await a.save(({ vault }) => JSON.parse(new TextDecoder().decode(vault.openLocal(vault.device(), 'storage', next.place))))
        await join(other.address, invite, {
          device: a.row.deviceId.toHex(),
          token,
        }, a.row.vaultId.toHex())
        throw new Error('closed')
      }
      return given
    }) as Device['save']
    await expect(move({
      ...moving(a),
      save,
    }, { type: 'server', address: other.address, invite })).rejects.toThrow('closed')
    expect(a.row.sync).toMatchObject({ address: server.address })
    // With whatever the user types now
    expect(await move(moving(a), { type: 'server', address: other.address, invite: 'invented' })).toMatchObject({ type: 'synced' })
    expect(a.row.sync).toMatchObject({ address: other.address })
  }
  finally {
    await other.stop()
  }
})

it('moves from a server to S3 and back, and to another address of the same server', async () => {
  const s3 = await FakeS3.start()
  try {
    const a = await first()
    const b = await joined(a)
    await a.add('kept')
    expect(await move(moving(a), {
      type: 's3',
      settings: {
        address: s3.address,
        region: 'garage',
        bucket: 'vaults',
        folder: 'y3p',
        keyId: 'key',
        secret: 'invented',
        pathStyle: true,
      },
    })).toMatchObject({ type: 'synced' })
    expect(await followed(b, a)).toMatchObject({ type: 'synced' })
    await a.sync()
    expect(await leaveOld(moving(a), true)).toEqual({ type: 'left', left: 0 })
    // The server has forgotten the vault, but not that it was there.
    const back = await move(moving(a), { type: 'server', address: server.address, invite: await server.invite() }).catch(error => error.message)
    expect(back).toMatchObject({ type: 'synced' })
    const port = new URL(server.address).port
    expect(await changeLogin(moving(a), { type: 'server', address: `http://localhost:${port}` })).toMatchObject({ type: 'synced', reports: [] })
    expect(await a.names()).toEqual(['kept'])
  }
  finally {
    await s3.stop()
  }
})

it('removes a device that has not followed, also from the server before', async () => {
  const a = await first()
  const stolen = await joined(a)
  const { place: thief, vault, id } = await loginOf(stolen)
  await a.sync()
  const other = await startServer({ joins: 1000 })
  try {
    await move(moving(a), { type: 'server', address: other.address, invite: await other.invite() })
    const { id: own } = await loginOf(a)
    // It adds another one there, after the user saw the list.
    const code = newSecret()
    const access = {
      device: 'b0b0b0b0b0b0b0b0',
      token: newSecret(),
    }
    await addCode({ address: server.address, token: thief.token }, vault, code, null)
    await join(server.address, code, access, null)
    expect(await removeDevices(moving(a), [id], [own, id])).toMatchObject({ type: 'removed', unread: [] })
    for (const token of [thief.token, access.token])
      await expect(serverStorage({ address: server.address, token }, vault).list()).rejects.toMatchObject({ code: 'refused' })
    expect(await leaveOld(moving(a), true)).toEqual({ type: 'left', left: 0 })
    expect(await a.sync()).toMatchObject({ type: 'synced' })
  }
  finally {
    await other.stop()
  }
})

/** What a changed client can do that has the vault and a token for the server: it saves as a new device. */
async function thiefAdds(stolen: Device, entry: string) {
  const { place, vault, id } = await loginOf(stolen)
  const own = await storageOf(place, vault).get(id)
  const deviceCode = newSecret()
  await addCode(place, vault, deviceCode, null)
  const { code, password } = await stolen.edit(vault => vault.pairing(ownerOf(vault, PASSWORD), own!.bytes, { type: 'server', address: place.address, deviceCode }))
  const made = await new Joining(core, {
    type: 'pairing',
    code: toUtf8(code),
    password: toUtf8(password),
  }).join({
    password: toUtf8(PASSWORD),
  }, 'Thief')
  const thief = saved(core, made.vault)
  await thief.save(saving => setPlace(saving, made.place))
  await thief.add(entry)
  const { place: its, device } = (await thief.save(startSync))!
  const own2 = await storageOf(its, vault).get(device)
  await storageOf(its, vault).put(device, thief.row.file, own2
    ? { tag: own2.tag }
    : 'none')
  return { ...its, device }
}
function toS3(s3: FakeS3) {
  return {
    type: 's3' as const,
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
}

it('ends the access to the old server also if another device removed the stolen one', async () => {
  const s3 = await FakeS3.start()
  try {
    const a = await first()
    const stolen = await joined(a)
    const c = await joined(a)
    await a.sync()
    await move(moving(a), toS3(s3))
    await followed(c, a)
    await a.sync()
    const { place, vault, id } = await loginOf(stolen)
    expect(await removeDevices(moving(c), [id])).toMatchObject({ type: 'removed' })
    // In time to add another one. The device that moved the vault has not heard of the removal yet.
    const thief = await thiefAdds(stolen, 'from the thief')
    await a.sync()
    if (thief.type !== 'server')
      throw new Error(thief.type)
    for (const { token } of [place, thief])
      await expect(serverStorage({ address: server.address, token }, vault).list()).rejects.toMatchObject({ code: 'refused' })
    // Also when it looks there again
    expect(await leaveOld(moving(a), false)).toMatchObject({ type: 'left' })
    expect(await a.names()).toEqual([])
    expect(await c.names()).toEqual([])
  }
  finally {
    await s3.stop()
  }
})

it('takes nothing from a device that a removed one let in, whenever that went', async () => {
  const s3 = await FakeS3.start()
  try {
    const a = await first()
    const stolen = await joined(a)
    const c = await joined(a)
    await a.sync()
    await move(moving(a), toS3(s3))
    await followed(c, a)
    await a.sync()
    const { vault, id } = await loginOf(stolen)
    await removeDevices(moving(c), [id])
    // The first one ends its own access. Its file stays.
    const gone = await thiefAdds(stolen, 'from the first')
    const second = await thiefAdds(stolen, 'from the second')
    if (gone.type !== 'server' || second.type !== 'server')
      throw new Error('Not on the server')
    await endAccess(gone, vault, gone.device)
    await a.sync()
    await expect(serverStorage(second, vault).list()).rejects.toMatchObject({ code: 'refused' })
    expect(await leaveOld(moving(a), false)).toMatchObject({ type: 'left' })
    expect(await a.names()).toEqual([])
  }
  finally {
    await s3.stop()
  }
})

it('ends also the access of one that was let in meanwhile', async () => {
  const a = await first()
  const stolen = await joined(a)
  const { place, vault, id } = await loginOf(stolen)
  await a.sync()
  const { place: login } = await loginOf(a)
  let late: Awaited<ReturnType<typeof thiefAdds>> | undefined
  const strangers: string[] = []
  await thiefAdds(stolen, 'from the first')
  const { id: own } = await loginOf(a)
  const left = await endAccessOfRemoved(login, vault, [
    { id: own, removed: false },
    { id, removed: true },
  ], async (found) => {
    strangers.push(...found)
    // After the list, and before anything has ended
    late ??= await thiefAdds(stolen, 'from the second')
  })
  expect(left).toEqual([own])
  expect(strangers).toHaveLength(2)
  for (const { address, token } of [place, late as typeof place])
    await expect(serverStorage({ address, token }, vault).list()).rejects.toMatchObject({ code: 'refused' })
})

it('says that it could not look, and ends the access once the old server is back', async () => {
  const s3 = await FakeS3.start()
  const before = server
  server = await startServer({ joins: 1000 })
  try {
    const a = await first()
    const stolen = await joined(a)
    await a.sync()
    await move(moving(a), toS3(s3))
    const { place, vault, id } = await loginOf(stolen)
    await server.kill()
    expect(await removeDevices(moving(a), [id])).toMatchObject({
      type: 'removed',
      unread: [id],
    })
    expect(await leaveOld(moving(a), false)).toEqual({ type: 'unread' })
    await server.start()
    await thiefAdds(stolen, 'from the thief')
    // It has tried in vain meanwhile, and tries again an hour later.
    expect(a.row.sync!.old!.endDue).toBeGreaterThan(Date.now())
    a.row.sync!.old!.endDue = 1
    await a.sync()
    await expect(serverStorage(place, vault).list()).rejects.toMatchObject({ code: 'refused' })
    expect(await leaveOld(moving(a), false)).toEqual({ type: 'left', left: null })
    expect(await a.names()).toEqual([])
  }
  finally {
    await server.stop()
    server = before
    await s3.stop()
  }
})

/** A server that says something else about a vault. */
function lying(change: (list: any) => void): Disposable {
  const real = globalThis.fetch
  vi.stubGlobal('fetch', async (url: string, init: RequestInit) => {
    const answer = await real(url, init)
    if (init.method !== 'GET' || !/\/v1\/vaults\/[\da-f]{32}$/.test(url) || !answer.ok)
      return answer
    const list = await answer.json()
    change(list)
    return Response.json(list)
  })
  return {
    [Symbol.dispose]: () => void vi.unstubAllGlobals(),
  }
}
/** Ours has none yet. */
const withObjects = (list: any) => list.objects = 1
const NEWER = { type: 'stopped', why: 'newerVersion' }

it('deletes nothing on the server that only a later version knows', async () => {
  const other = await startServer()
  try {
    const a = await first()
    const b = await joined(a)
    {
      using _ = lying(withObjects)
      expect(await stopEverywhere(moving(a), true)).toMatchObject(NEWER)
      // Nobody has lost anything by that.
      expect((await b.sync()).type).toBe('synced')
    }
    const { place, vault } = await loginOf(a)
    await move(moving(a), { type: 'server', address: other.address, invite: await other.invite() })
    await followed(b, a)
    await a.sync()
    {
      using _ = lying(withObjects)
      expect(await leaveOld(moving(a), true)).toMatchObject(NEWER)
    }
    expect((await serverStorage(place, vault).list()).files).toHaveLength(2)
    expect(await leaveOld(moving(a), true)).toEqual({ type: 'left', left: 0 })
    expect(await stopEverywhere(moving(a), true)).toEqual({ type: 'stoppedAll', left: 0 })
  }
  finally {
    await other.stop()
  }
})

async function enteredBy(token: string, vault: string, device: string) {
  const code = newSecret()
  const access = {
    device,
    token: newSecret(),
  }
  await addCode({ address: server.address, token }, vault, code, device)
  await join(server.address, code, access, null)
  return access.token
}
/** With only a token, and as much of a file as the server looks at */
async function strangerBy(token: string, vault: string, device: string) {
  const access = {
    device,
    token: await enteredBy(token, vault, device),
  }
  const file = new Uint8Array(100)
  file.set(new TextEncoder().encode('Y3PV'))
  file.set([0xFF, 0x01, 1], 4)
  file.set(Uint8Array.fromHex(vault), 7)
  file.set(Uint8Array.fromHex(device), 23)
  await serverStorage({ address: server.address, token: access.token }, vault).put(device, file, 'none')
  return access.token
}
const hasAccess = (token: string, vault: string) => serverStorage({ address: server.address, token }, vault).list().then(() => true, () => false)
async function shownTo(device: Device) {
  const found = await devicesOf(moving(device))
  if (found.type !== 'devices')
    throw new Error(found.type)
  return found.devices
}

it('ends what came in through a stolen device by way of one that is gone', async () => {
  const a = await first()
  const stolen = await joined(a)
  const { place, vault, id } = await loginOf(stolen)
  const helper = await strangerBy(place.token, vault, 'b0b0b0b0b0b0b0b0')
  const last = await strangerBy(helper, vault, 'c0c0c0c0c0c0c0c0')
  await endAccess({ address: server.address, token: helper }, vault, 'b0b0b0b0b0b0b0b0')
  const shown = await shownTo(a)
  expect(shown.find(one => one.id === 'c0c0c0c0c0c0c0c0')).toMatchObject({ lostAdder: 'unknown' })
  expect(shown.find(one => one.id === id)).toMatchObject({ lostAdder: null })
  expect(await removeDevices(moving(a), [id, 'c0c0c0c0c0c0c0c0'], shown.map(({ id }) => id))).toMatchObject({ type: 'removed' })
  expect(await hasAccess(place.token, vault)).toBe(false)
  expect(await hasAccess(last, vault)).toBe(false)
})

it('keeps the devices that the user kept, whoever added them', async () => {
  const a = await first()
  const sold = await joined(a)
  const between = await joined(sold)
  const phone = await joined(sold)
  const tablet = await joined(between)
  await a.sync()
  const { place, vault, id } = await loginOf(sold)
  // The user removed that one before, and kept the tablet.
  const { id: gone } = await loginOf(between)
  expect(await removeDevices(moving(a), [gone], (await shownTo(a)).map(({ id }) => id))).toMatchObject({ type: 'removed' })
  const shown = await shownTo(a)
  expect(shown.find(({ id }) => id === tablet.row.deviceId.toHex())).toMatchObject({ lostAdder: 'known' })
  const late = await strangerBy(place.token, vault, 'b0b0b0b0b0b0b0b0')
  expect(await removeDevices(moving(a), [id], shown.map(({ id }) => id))).toMatchObject({ type: 'removed' })
  expect(await hasAccess(place.token, vault)).toBe(false)
  // Nobody had seen this one.
  expect(await hasAccess(late, vault)).toBe(false)
  for (const device of [phone, tablet])
    expect((await device.sync()).type).toBe('synced')
})

it('keeps devices of the vault on the old server too', async () => {
  const other = await startServer({ joins: 1000 })
  try {
    const a = await first()
    const stolen = await joined(a)
    const phone = await joined(stolen)
    await a.sync()
    await move(moving(a), { type: 'server', address: other.address, invite: await other.invite() })
    const { place, vault, id } = await loginOf(stolen)
    expect(await removeDevices(moving(a), [id], (await shownTo(a)).map(({ id }) => id))).toMatchObject({ type: 'removed' })
    expect(await hasAccess(place.token, vault)).toBe(false)
    // It still hears there where the vault is now.
    expect(await phone.sync()).toMatchObject({ type: 'stopped', why: 'moved' })
  }
  finally {
    await other.stop()
  }
})

it('keeps who came in through a device that is back by way of another one', async () => {
  const a = await first()
  const stolen = await joined(a)
  const { place, vault, id } = await loginOf(stolen)
  const { place: own } = await loginOf(a)
  const [back, phone] = ['b0b0b0b0b0b0b0b0', 'c0c0c0c0c0c0c0c0']
  const before = await strangerBy(place.token, vault, back)
  const kept = await strangerBy(before, vault, phone)
  await endAccess({ address: server.address, token: before }, vault, back)
  const again = await enteredBy(own.token, vault, back)
  const shown = await shownTo(a)
  expect(await removeDevices(moving(a), [id], shown.map(({ id }) => id))).toMatchObject({ type: 'removed' })
  expect(await hasAccess(place.token, vault)).toBe(false)
  expect(await hasAccess(again, vault)).toBe(true)
  expect(await hasAccess(kept, vault)).toBe(true)
})

/** A vault that has moved, and a device that can still add others on the server before */
async function movedTo(other: OwnServer) {
  const a = await first()
  const b = await joined(a)
  await a.sync()
  const before = b.copy()
  await move(moving(a), { type: 'server', address: other.address, invite: await other.invite() })
  await followed(b, a)
  await a.sync()
  return { a, before }
}

it('ends nobody on the old server before all is taken over that is there', async () => {
  const other = await startServer({ joins: 1000 })
  try {
    const { a, before } = await movedTo(other)
    const late = await thiefAdds(before, 'late')
    const { vault } = await loginOf(a)
    if (late.type !== 'server')
      throw new Error(late.type)
    await expect(leaveOld({
      ...moving(a),
      readOld: () => Promise.reject(new StorageError('slow')),
    }, true)).rejects.toThrow('slow')
    expect(await hasAccess(late.token, vault)).toBe(true)
    expect(await leaveOld(moving(a), true)).toEqual({ type: 'waiting' })
    expect(await a.names()).toEqual(['late'])
  }
  finally {
    await other.stop()
  }
})

it('takes over what somebody saved on the old server just before the access ended', async () => {
  const other = await startServer({ joins: 1000 })
  try {
    const { a, before } = await movedTo(other)
    let isLate = false
    expect(await leaveOld({
      ...moving(a),
      async readOld() {
        const read = await moving(a).readOld()
        if (!isLate)
          await thiefAdds(before, 'late')
        isLate = true
        return read
      },
    }, true)).toEqual({ type: 'waiting' })
    expect(await a.names()).toEqual(['late'])
  }
  finally {
    await other.stop()
  }
})

it('does not delete a file of this device on the old server that only a later version can read', async () => {
  const other = await startServer({ joins: 1000 })
  try {
    const a = await first()
    const { place, vault, id } = await loginOf(a)
    await move(moving(a), { type: 'server', address: other.address, invite: await other.invite() })
    const storage = storageOf(place, vault)
    const { bytes, tag } = (await storage.get(id))!
    const newer = new Uint8Array(bytes)
    newer.set([0xFF, 0x01], 4)
    await storage.put(id, newer, { tag })
    await expect(leaveOld(moving(a), true)).rejects.toThrow('conflict')
    expect((await storage.get(id))!.bytes).toEqual(newer)
    // That holds nothing up in the new place.
    await a.add('one more')
    expect(await moving(a).readOld()).toMatchObject({ type: 'synced', isUploaded: true })
  }
  finally {
    await other.stop()
  }
})

it('sends no code to an address that is no y3p server', async () => {
  const asked: string[] = []
  const web = createServer((request, response) => {
    asked.push(`${request.method} ${request.url} ${request.headers.authorization}`)
    request.resume().on('end', () => response.writeHead(404).end('<html>'))
  })
  await new Promise<void>(resolve => web.listen(0, '127.0.0.1', resolve))
  const address = `http://127.0.0.1:${(web.address() as AddressInfo).port}`
  try {
    const a = await first()
    await expect(move(moving(a), {
      type: 'server',
      address,
      invite: newSecret(),
    })).rejects.toThrow('notStorage')
    await expect(changeLogin(moving(a), { type: 'server', address })).rejects.toThrow('notStorage')
    await expect(new Joining(core, {
      type: 'server',
      address,
      code: newSecret(),
    }).join({
      kit: toUtf8('any'),
    }, 'Next')).rejects.toThrow('notStorage')
    expect(new Set(asked)).toEqual(new Set(['GET /v1/info undefined']))
  }
  finally {
    web.close()
  }
})

it('leaves no notice under a new id, which the old server does not know', async () => {
  const s3 = await FakeS3.start()
  try {
    const a = await first()
    await move(moving(a), toS3(s3))
    a.row.sync!.old!.noticeDue = 1
    const copy = a.copy()
    const { deviceId } = a.row
    await copy.add('from the copy')
    await copy.sync()
    await a.add('from a')
    await a.sync()
    expect(a.row.deviceId).not.toEqual(deviceId)
    expect(a.row.sync!.old!.noticeDue).toBe(null)
  }
  finally {
    await s3.stop()
  }
})

it('does not go on for ever if the server always has one more device', async () => {
  const a = await first()
  const stolen = await joined(a)
  const { id } = await loginOf(stolen)
  const shown = (await shownTo(a)).map(({ id }) => id)
  let asked = 0
  using _ = lying(list => list.devices.push({
    device: (++asked).toString(16).padStart(16, '0'),
    addedBy: id,
    added: 1,
    seen: 1,
  }))
  await expect(removeDevices(moving(a), [id], shown)).rejects.toThrow('busy')
  expect(asked).toBeLessThan(50)
})
