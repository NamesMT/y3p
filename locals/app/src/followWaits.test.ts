import { waits } from '@local/ui'
import { expect, it, vi } from 'vitest'
import { followWaits } from './followWaits'
import { valuesInMemory } from './memory'
import { usePlatform } from './platform'
import { deviceSettings } from './settings'

vi.mock('@local/ui', () => ({ waits: {} }))

it('gives the pages the times that were chosen, also those that an earlier version did not save', async () => {
  const local = valuesInMemory()
  usePlatform({
    local,
    session: valuesInMemory(),
  })
  await local.set({
    settings: {
      showCodes: true,
      rememberWebsites: true,
      fillFromMenu: false,
      clearAfter: 60,
    },
  })
  await followWaits()
  expect(waits).toEqual({ buttons: 500, shown: 30_000 })
  expect(await deviceSettings.getValue()).toMatchObject({
    showCodes: true,
    clearAfter: 60,
    buttonDelay: 500,
    hideAfter: 30,
  })
  await deviceSettings.setValue({
    ...await deviceSettings.getValue(),
    buttonDelay: 0,
    hideAfter: 120,
  })
  await expect.poll(() => waits).toEqual({ buttons: 0, shown: 120_000 })
})
