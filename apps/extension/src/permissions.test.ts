import { GOOGLE } from '@local/app/sync/names'
import { afterEach, expect, it, vi } from 'vitest'
import { keepPermissions, permissionFor } from './permissions'

afterEach(() => vi.unstubAllGlobals())

it('asks for the host alone', () => {
  expect(permissionFor('https://example.org:8443/y3p')).toBe('https://example.org/*')
})

it('gives back what no vault uses any more', async () => {
  const origins = new Set(['https://a.example/*', 'https://b.example/*'])
  const others = new Set(['identity'])
  vi.stubGlobal('chrome', {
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
