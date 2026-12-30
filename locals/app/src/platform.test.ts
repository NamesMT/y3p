import { expect, it, vi } from 'vitest'
import { valuesInMemory } from './memory'
import { localValue, usePlatform } from './platform'

it('gives what is kept, or else the fallback, and tells of changes until it is ended', async () => {
  const local = valuesInMemory()
  usePlatform({
    local,
    session: valuesInMemory(),
  })
  const value = localValue<{ of: string }>('look', { of: 'nobody' })
  const changed = vi.fn()
  const end = value.watch(changed)
  expect(await value.getValue()).toEqual({ of: 'nobody' })
  await local.set({ other: 1 })
  await value.setValue({ of: 'ana' })
  expect(await value.getValue()).toEqual({ of: 'ana' })
  await local.remove('look')
  expect(changed.mock.calls).toEqual([
    [
      { of: 'ana' },
    ],
    [
      { of: 'nobody' },
    ],
  ])
  end()
  await value.setValue({ of: 'ben' })
  expect(changed).toHaveBeenCalledTimes(2)
})
