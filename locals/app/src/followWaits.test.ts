import { expect, it, vi } from 'vitest'
import { followWaits } from './followWaits'
import { valuesInMemory } from './memory'
import { usePlatform } from './platform'
import { deviceSettings } from './settings'

const { waits } = vi.hoisted(() => ({ waits: {} }))
vi.mock('@local/ui', () => ({ waits }))

const WEEK = 7 * 24 * 3_600_000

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
  expect(waits).toEqual({ buttons: 500, shown: 30_000, password: WEEK })
  const settings = await deviceSettings.getValue()
  expect(settings).toMatchObject({
    showCodes: true,
    clearAfter: 60,
    buttonDelay: 500,
    hideAfter: 30,
    passwordReminder: 7,
  })
  await deviceSettings.setValue({
    ...settings,
    buttonDelay: 0,
    hideAfter: 120,
    passwordReminder: null,
  })
  await expect.poll(() => waits).toEqual({ buttons: 0, shown: 120_000, password: Infinity })
})
