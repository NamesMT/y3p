import type { Platform } from '../platform'
import { expect, it } from 'vitest'
import { valuesInMemory } from '../memory'
import { usePlatform } from '../platform'
import { PLACES } from '../store/database'
import { databaseOpened, databaseState, stopDatabase } from './marks'

const [place, other] = PLACES as [typeof PLACES[0], typeof PLACES[0]]

/** The values that all pages share, and a way to be another page. */
function device() {
  const local = valuesInMemory()
  return (session: Platform['session']) => usePlatform({ local, session })
}

it('replaces a database that failed in two runs of the browser', async () => {
  const use = device()
  const run = valuesInMemory()
  use(run)
  expect(await stopDatabase(other)).toBe(false)
  expect(await databaseState()).toMatchObject({ stopped: null, hasFailed: false })
  expect(await stopDatabase(place)).toBe(true)
  // For another page of the same run too
  expect(await stopDatabase(place)).toBe(true)
  expect(await databaseState()).toMatchObject({ stopped: 'restart', hasFailed: true })
  use(valuesInMemory())
  expect(await databaseState()).toMatchObject({ stopped: null, hasFailed: true })
  await stopDatabase(place)
  expect(await databaseState()).toMatchObject({ stopped: 'replace' })
})

it('where each page has a session of its own, tries again after a reload', async () => {
  const use = device()
  use(valuesInMemory())
  await stopDatabase(place)
  expect(await databaseState()).toMatchObject({ stopped: 'restart' })
  // It works, so the next failure is a first one again.
  use(valuesInMemory())
  await databaseOpened()
  await stopDatabase(place)
  expect(await databaseState()).toMatchObject({ stopped: 'restart' })
})
