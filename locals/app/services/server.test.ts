import type { OwnServer } from '@local/sync-lab/services'
import type { NewAccess, ServerLogin } from '../src/sync/server'
import { randomBytes } from 'node:crypto'
import { startServer } from '@local/sync-lab/services'
import { afterAll, beforeAll, expect, it } from 'vitest'
import { addCode, addDevice, addVault, deleteVault, endAccess, findServer, join, newSecret, serverStorage } from '../src/sync/server'
import { MAX_FILE } from '../src/sync/storage'

// The adapter against our real server.

interface Member extends NewAccess {
  vault: string
  login: ServerLogin
}

let server: OwnServer
let owner: Member
beforeAll(async () => {
  server = await startServer()
  const access = newDevice()
  const vault = randomBytes(16).toString('hex')
  expect(await join(server.address, await server.invite(), access, vault)).toBe(vault)
  owner = {
    ...access,
    vault,
    login: { address: server.address, token: access.token },
  }
}, 600_000)
afterAll(() => server?.stop())

function newDevice(): NewAccess {
  return {
    device: randomBytes(8).toString('hex'),
    token: newSecret(),
  }
}

/** As much of a vault file as the server looks at. */
function fileOf(vault: string, device: string, length = 200): Uint8Array<ArrayBuffer> {
  const file = new Uint8Array(randomBytes(length))
  file.set(new TextEncoder().encode('Y3PV'))
  file.set([0xFF, 0x01, 1], 4)
  file.set(Uint8Array.fromHex(vault), 7)
  file.set(Uint8Array.fromHex(device), 23)
  return file
}

/** Each test has a vault of its own. Only a few times a minute, the server lets somebody in with a code. */
async function newVault(): Promise<Member> {
  const access = newDevice()
  const vault = randomBytes(16).toString('hex')
  await addVault(owner.login, vault, access)
  return {
    ...access,
    vault,
    login: { address: server.address, token: access.token },
  }
}

async function added({ login, vault }: Member): Promise<Member> {
  const access = newDevice()
  await addDevice(login, vault, access)
  return {
    ...access,
    vault,
    login: { address: server.address, token: access.token },
  }
}

const storageOf = ({ login, vault }: Member) => serverStorage(login, vault)

it('is a y3p server', async () => {
  await findServer(server.address)
})

it('keeps the files of two devices', async () => {
  const a = await newVault()
  const b = await added(a)
  const [first, second, large] = [
    fileOf(a.vault, a.device),
    fileOf(a.vault, a.device),
    fileOf(a.vault, b.device, MAX_FILE),
  ]
  const storage = storageOf(a)
  expect(await storage.get(a.device)).toBe(null)
  await storage.put(a.device, first, 'none')
  await storageOf(b).put(b.device, large, 'none')
  const list = await storage.list()
  expect(await storage.unknown()).toBe(0)
  expect(list).toMatchObject({
    files: expect.arrayContaining([
      expect.objectContaining({ device: b.device, size: MAX_FILE }),
    ]),
    devices: expect.arrayContaining([
      expect.objectContaining({ device: b.device, addedBy: a.device }),
    ]),
  })
  expect(Math.abs(list.timeMs! - Date.now())).toBeLessThan(5000)
  const found = (await storageOf(b).get(a.device))!
  expect(found.bytes).toEqual(first)
  expect(list.files.find(({ device }) => device === a.device)!.tag).toBe(found.tag)
  expect((await storage.get(b.device))!.bytes).toEqual(large)

  await expect(storage.put(a.device, second, 'none')).rejects.toThrow('conflict')
  await storage.put(a.device, second, { tag: found.tag })
  await expect(storage.put(a.device, first, { tag: found.tag })).rejects.toThrow('conflict')
  // Only a device itself writes its file.
  await expect(storage.put(b.device, large, 'none')).rejects.toThrow('notStorage')
})

it('lets a device in with a code, also if the answer got lost', async () => {
  const a = await newVault()
  const code = newSecret()
  expect(await addCode(a.login, a.vault, code, null)).toBeGreaterThan(Date.now() + 9 * 60_000)
  const access = newDevice()
  expect(await join(server.address, code, access, null)).toBe(a.vault)
  expect(await join(server.address, code, access, null)).toBe(a.vault)
  await expect(join(server.address, code, newDevice(), null)).rejects.toThrow('code')
  expect((await storageOf(a).list()).devices).toHaveLength(2)
})

it('says at once when something changed', async () => {
  const a = await newVault()
  const b = await added(a)
  const { cursor } = await storageOf(b).list()
  const waiting = storageOf(b).wait(cursor, AbortSignal.timeout(20_000))
  await new Promise(resolve => setTimeout(resolve, 200))
  const start = Date.now()
  await storageOf(a).put(a.device, fileOf(a.vault, a.device), 'none')
  expect(await waiting).not.toBe(cursor)
  expect(Date.now() - start).toBeLessThan(2000)
  const { cursor: latest } = await storageOf(b).list()
  await expect(storageOf(b).wait(latest, AbortSignal.timeout(300))).rejects.toMatchObject({ name: 'TimeoutError' })
})

it('ends the access of a device, and of those that it added', async () => {
  const a = await newVault()
  const b = await added(a)
  const c = await added(b)
  await storageOf(b).put(b.device, fileOf(a.vault, b.device), 'none')
  await expect(storageOf(a).delete(b.device, (await storageOf(a).get(b.device))!.tag)).rejects.toThrow('notStorage')
  for (const { device } of [b, c])
    expect(await endAccess(a.login, a.vault, device)).toEqual([device])
  for (const gone of [b, c])
    await expect(storageOf(gone).list()).rejects.toThrow('refused')
  const { tag } = (await storageOf(a).get(b.device))!
  await storageOf(a).delete(b.device, tag)
  // Again, as after a lost answer
  await storageOf(a).delete(b.device, tag)
  expect((await storageOf(a).list()).files).toEqual([])
  const d = await added(a)
  expect(await endAccess(a.login, a.vault, null)).toEqual([d.device])
})

it('gives a copied device a new id, and the person another vault', async () => {
  const a = await newVault()
  const next = newDevice()
  await addDevice(a.login, a.vault, next)
  await addDevice(a.login, a.vault, next)
  expect((await storageOf({
    ...a,
    login: { ...a.login, token: next.token },
  }).list()).devices).toHaveLength(2)
  await expect(addDevice(a.login, a.vault, {
    ...newDevice(),
    device: next.device,
  })).rejects.toThrow('taken')

  const { vault, login: other } = await newVault()
  expect((await serverStorage(other, vault).list()).files).toEqual([])
  // Each token is for one vault.
  await expect(serverStorage(a.login, vault).list()).rejects.toThrow('gone')
  await deleteVault(other, vault)
  await expect(serverStorage(other, vault).list()).rejects.toThrow('refused')
})

it('names what is wrong', async () => {
  await expect(join(server.address, newSecret(), newDevice(), null)).rejects.toThrow('code')
  await expect(serverStorage({
    address: server.address,
    token: newSecret(),
  }, '00'.repeat(16)).list()).rejects.toThrow('refused')
  await expect(findServer(`${server.address}/other`)).rejects.toThrow('notStorage')
})

it('still has everything after it was killed', async () => {
  const a = await newVault()
  const file = fileOf(a.vault, a.device)
  await storageOf(a).put(a.device, file, 'none')
  await server.kill()
  await expect(storageOf(a).list()).rejects.toThrow('offline')
  await server.start()
  expect((await storageOf(a).get(a.device))!.bytes).toEqual(file)
})
