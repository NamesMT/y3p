import { expect, it, vi } from 'vitest'
import { usePlatform } from '../platform'
import { readSettings, writeSettings } from '../settings'
import { keepHasSitePasskeys, withSitePasskeys } from './known'

it('knows which locked vaults have passkeys, and writes only what is new', async () => {
  const kept: Record<string, unknown> = { 'mark-1': {}, 'mark-2': {}, 'mark-3': {} }
  const set = vi.fn(async (values: object) => void Object.assign(kept, values))
  const area = {
    get: async (names: unknown) => names === null
      ? kept
      : { [names as string]: kept[names as string] },
    set,
  } as any
  usePlatform({ local: area, session: area })
  vi.stubGlobal('navigator', {
    locks: {
      request: async (_name: string, _options: object, run: () => unknown) => await run(),
    },
  })
  expect(await withSitePasskeys()).toEqual([])
  await keepHasSitePasskeys(2, true)
  await keepHasSitePasskeys(2, true)
  await keepHasSitePasskeys(3, true)
  await keepHasSitePasskeys(3, false)
  expect(set).toHaveBeenCalledTimes(3)
  await writeSettings(2, now => ({ ...now, showName: true, name: 'Home' }))
  expect(await withSitePasskeys()).toEqual([2])
  expect((await readSettings(2)).name).toBe('Home')
  vi.unstubAllGlobals()
})
