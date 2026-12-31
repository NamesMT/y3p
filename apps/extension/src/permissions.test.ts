import { GOOGLE } from '@local/app/sync/names'
import { afterEach, expect, it, vi } from 'vitest'
import { askPermission, EVERYWHERE, hasPermission, keepPermissions, maySend, permissionFor } from './permissions'

const kept: Record<string, unknown> = {}
const storage = {
  local: {
    get: async () => kept,
  },
}

afterEach(() => {
  delete kept.passkeysEverywhere
  vi.unstubAllGlobals()
  vi.unstubAllEnvs()
})

it('asks for the host alone', () => {
  expect(permissionFor('https://example.org:8443/y3p')).toBe('https://example.org/*')
})

it('gives back what no vault uses any more', async () => {
  const origins = new Set(['https://a.example/*', 'https://b.example/*'])
  const others = new Set(['identity'])
  vi.stubGlobal('chrome', {
    storage,
    permissions: {
      contains: async ({ permissions }: { permissions: string[] }) => permissions.every(name => others.has(name)),
      getAll: async () => ({
        origins: [...origins],
      }),
      remove: async ({ origins: hosts = [], permissions = [] }: { origins?: string[], permissions?: string[] }) => {
        hosts.forEach(host => origins.delete(host))
        permissions.forEach(name => others.delete(name))
      },
    },
  })
  await keepPermissions(['https://a.example:8443/y3p', GOOGLE])
  expect([
    [...origins],
    [...others],
  ]).toEqual([
    ['https://a.example/*'],
    ['identity'],
  ])
  await keepPermissions([])
  expect([origins.size, others.size]).toEqual([0, 0])
})

it('keeps the access to all websites while the user wants it', async () => {
  const origins = new Set([...EVERYWHERE, 'https://a.example/*'])
  vi.stubGlobal('chrome', {
    storage,
    permissions: {
      contains: async () => false,
      getAll: async () => ({
        origins: [...origins],
      }),
      remove: async (given: { origins: string[] }) => given.origins.forEach(host => origins.delete(host)),
    },
  })
  kept.passkeysEverywhere = true
  await keepPermissions(['https://a.example/y3p'])
  expect(origins.size).toBe(3)
  await keepPermissions([])
  expect([...origins]).toEqual(EVERYWHERE)
  kept.passkeysEverywhere = false
  await keepPermissions(['http://localhost:8080'])
  expect([...origins]).toEqual(['http://localhost/*'])
})

it('asks in Firefox whether data may leave the browser, for every storage', async () => {
  vi.stubEnv('FIREFOX', 'yes')
  const sending = ['authenticationInfo', 'personallyIdentifyingInfo']
  const origins = new Set<string>()
  const data = new Set<string>()
  interface Asked { origins?: string[], data_collection?: string[] }
  vi.stubGlobal('chrome', {
    storage,
    permissions: {
      contains: async (asked: Asked) => (asked.origins ?? []).every(host => origins.has(host))
        && (asked.data_collection ?? []).every(name => data.has(name)),
      request: async (asked: Asked) => {
        asked.origins?.forEach(host => origins.add(host))
        asked.data_collection?.forEach(name => data.add(name))
        return true
      },
      getAll: async () => ({
        origins: [...origins],
        data_collection: [...data],
      }),
      remove: async (given: Asked) => {
        given.origins?.forEach(host => origins.delete(host))
        given.data_collection?.forEach(name => data.delete(name))
      },
    },
  })
  const given = () => [
    [...origins],
    [...data],
  ]
  expect(await hasPermission(GOOGLE)).toBe(false)
  await askPermission(GOOGLE)
  expect(given()).toEqual([[], sending])
  expect(await hasPermission('https://a.example/y3p')).toBe(false)
  await askPermission('https://a.example/y3p')
  expect(given()).toEqual([
    ['https://a.example/*'],
    sending,
  ])
  await keepPermissions([GOOGLE])
  expect(given()).toEqual([[], sending])
  expect(await maySend()).toBe(true)
  await keepPermissions([])
  expect(given()).toEqual([[], []])

  // The user took back one of them.
  data.add('authenticationInfo')
  expect(await maySend()).toBe(false)
  await keepPermissions([GOOGLE])
  expect(given()).toEqual([
    [],
    ['authenticationInfo'],
  ])
  await keepPermissions([])
  expect(given()).toEqual([[], []])
})
