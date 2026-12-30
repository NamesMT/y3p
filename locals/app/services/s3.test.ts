import type { Service } from '@local/sync-lab/services'
import { randomBytes } from 'node:crypto'
import { services, start } from '@local/sync-lab/services'
import { afterAll, beforeAll, describe, expect, it } from 'vitest'
import { s3Storage, s3Vaults, testS3 } from '../src/sync/s3'
import { MAX_FILE } from '../src/sync/storage'

const [A, B] = ['a1a2a3a4a5a6a7a8', 'b1b2b3b4b5b6b7b8'] as const
const bytes = (length: number) => new Uint8Array(randomBytes(length))
const newVault = () => randomBytes(16).toString('hex')

/** Whether it obeys `If-Match` and `If-None-Match`. Garage writes all the same, and says nothing. */
const OBEYS = { garage: false, seaweedfs: true }

describe.each(services)('%s', (name) => {
  let service: Service
  beforeAll(async () => {
    service = await start(name)
  })
  afterAll(() => service?.stop())

  it.each(['', 'my/folder.x_y-z'])('keeps the files of a vault, in the folder "%s"', async (folder) => {
    const settings = { ...service, folder }
    const vault = newVault()
    const { conditions } = await testS3(settings, vault)
    expect(conditions).toBe(OBEYS[name])
    const storage = s3Storage(settings, vault, conditions)
    expect(await storage.list()).toMatchObject({ files: [] })
    expect(await storage.unknown()).toBe(0)
    expect(await storage.get(A)).toBe(null)

    const [small, large] = [
      bytes(100),
      bytes(MAX_FILE),
    ]
    await storage.put(A, small, 'none')
    await storage.put(B, large, 'none')
    if (conditions)
      await expect(storage.put(A, large, 'none')).rejects.toThrow('conflict')
    const list = await storage.list()
    expect(list.files.map(({ device, size }) => [device, size])).toEqual([
      [A, 100],
      [B, MAX_FILE],
    ])
    expect(Math.abs(list.timeMs! - Date.now())).toBeLessThan(5000)
    const found = (await storage.get(A))!
    expect(found.bytes).toEqual(small)
    // Otherwise every round would load every file.
    expect(found.tag).toBe(list.files[0]!.tag)
    expect((await storage.get(B))!.bytes).toEqual(large)

    await storage.put(A, bytes(50), { tag: found.tag })
    if (conditions)
      await expect(storage.put(A, small, { tag: found.tag })).rejects.toThrow('conflict')
    expect((await storage.list()).files[0]!.tag).not.toBe(found.tag)
    expect((await s3Vaults(settings)).vaults).toContain(vault)
    await storage.delete(A, '')
    await storage.delete(A, '')
    expect((await storage.list()).files.map(({ device }) => device)).toEqual([B])
    await storage.delete(B, '')
  })

  it('reads a list that has more than one page', async () => {
    const settings = { ...service, folder: 'many' }
    const vault = newVault()
    const storage = s3Storage(settings, vault, true)
    const devices = Array.from({ length: 1001 }, (_, number) => number.toString(16).padStart(16, '0'))
    for (let at = 0; at < 1000; at += 50)
      await Promise.all(devices.slice(at, Math.min(at + 50, 1000)).map(device => storage.put(device, bytes(1), 'any')))
    expect((await storage.list()).files).toHaveLength(1000)
    await storage.put(devices[1000]!, bytes(1), 'any')
    await expect(storage.list()).rejects.toThrow('notStorage')
  })

  it('names what is wrong', async () => {
    const settings = { ...service, folder: '' }
    const vault = newVault()
    const problemOf = async (change: Partial<typeof settings>): Promise<string> => {
      const error = await testS3({
        ...settings,
        ...change,
      }, vault).then(() => null, error => error as Error)
      return error?.message ?? 'worked'
    }
    expect(await problemOf({ secret: `${service.secret.slice(1)}0` })).toBe('refused')
    expect(await problemOf({ keyId: `GK${'0'.repeat(24)}` })).toBe('refused')
    expect(await problemOf({ bucket: 'other' })).toBe('gone')
  })
})
