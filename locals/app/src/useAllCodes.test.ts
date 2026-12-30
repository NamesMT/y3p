import type { EntryView, Shown, VaultView } from '@local/ui'
import { beforeEach, expect, it, vi } from 'vitest'
import { effectScope, ref, shallowRef } from 'vue'
import { useAllCodes } from './useAllCodes'

const settings = vi.hoisted(() => ({
  value: { showCodes: true },
}))
vi.mock('./useDeviceSettings', () => ({
  useDeviceSettings: () => settings,
}))
vi.stubGlobal('document', {
  hidden: false,
  addEventListener() {},
  removeEventListener() {},
})

beforeEach(() => {
  vi.useFakeTimers({ now: 0 })
  return () => vi.useRealTimers()
})

function entry(id: string, changes: Partial<EntryView> = {}) {
  return ({
    id,
    kind: 'code',
    inTrashSince: null,
    ...changes,
  }) as EntryView
}

function setUp(...given: EntryView[]) {
  const current = ref({ number: 1, open: true } as VaultView)
  const entries = shallowRef(given)
  /** The code of `slow` is valid for 60 seconds, that of the others for 30. */
  const run = vi.fn(async (_number: number, _name: string, ids: string[]) => Object.fromEntries(ids.map((id): [string, Shown] => {
    const period = id === 'slow'
      ? 60_000
      : 30_000
    const turn = Math.floor(Date.now() / period)
    return [
      id,
      { code: `${id} ${turn}`, until: (turn + 1) * period },
    ]
  })))
  const scope = effectScope(true)
  const codes = scope.run(() => useAllCodes({ run: run as never }, current, entries))!
  const texts = () => Object.values(codes.value).map(shown => 'code' in shown && shown.code)
  return { current, entries, run, scope, texts }
}

it('asks once for all codes of the list, however many there are', async () => {
  const { run, scope, texts } = setUp(...Array.from({ length: 1000 }, (_, i) => entry(`e${i}`)), entry('p', { kind: 'password' }), entry('t', { inTrashSince: 1 }))
  await vi.advanceTimersByTimeAsync(0)
  expect(texts()).toHaveLength(1000)
  expect(run).toHaveBeenCalledOnce()
  scope.stop()
})

it('asks again only for the codes that have ended', async () => {
  const { run, scope, texts } = setUp(entry('a'), entry('slow'))
  await vi.advanceTimersByTimeAsync(0)
  expect(texts()).toEqual(['a 0', 'slow 0'])
  await vi.advanceTimersByTimeAsync(30_000)
  expect(texts().sort()).toEqual(['a 1', 'slow 0'])
  expect(run.mock.calls.map(([, name, ids]) => [name, ids])).toEqual([
    [
      'codes',
      ['a', 'slow'],
    ],
    [
      'codes',
      ['a'],
    ],
  ])
  scope.stop()
})

it('drops what comes after a lock', async () => {
  const { current, run, scope, texts } = setUp(entry('a'))
  current.value = { ...current.value, open: false }
  await vi.advanceTimersByTimeAsync(0)
  expect(run).toHaveBeenCalledOnce()
  expect(texts()).toEqual([])
  scope.stop()
})
