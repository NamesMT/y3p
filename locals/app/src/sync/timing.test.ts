import type { SyncResult } from './calls'
import type { SyncStatus, TimingOptions } from './timing'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { SyncTiming } from './timing'

function synced(isUploaded = true): SyncResult {
  return {
    type: 'synced',
    isUploaded,
    reports: [],
    unread: [],
    isLost: false,
  }
}
const offline: SyncResult = { type: 'failed', why: 'offline', waitMs: 0 }

let timing: SyncTiming
/** When each sync began, in seconds, and whether it was to upload. */
let syncs: [number, boolean][]
let status: Partial<SyncStatus>
let answer: () => SyncResult | Promise<SyncResult>
let start: number

const never = () => new Promise<never>(() => {})

function begin(options: Partial<TimingOptions> = {}) {
  timing = new SyncTiming({
    async sync({ upload }) {
      syncs.push([
        Math.round((Date.now() - start) / 1000),
        upload,
      ])
      return await answer()
    },
    changed: async () => null,
    stop() {},
    lead: async () => {},
    untilAnswered: never,
    tell: told => Object.assign(status, told),
    onBusy() {},
    hasPermission: async () => true,
    isOnline: () => true,
    onResult() {},
    editDelay: 2000,
    handsOver: false,
    ...options,
  })
  timing.start()
}
const seconds = (count: number) => vi.advanceTimersByTimeAsync(count * 1000)
const times = () => syncs.map(([at]) => at)

beforeEach(() => {
  vi.useFakeTimers()
  start = Date.now()
  syncs = []
  status = {}
  answer = () => synced()
})
afterEach(() => {
  timing.end()
  vi.useRealTimers()
  vi.restoreAllMocks()
})

it('goes on as soon as the user has answered in another page', async () => {
  const { promise, resolve } = Promise.withResolvers<void>()
  answer = () => ({ type: 'ask', entries: [], tooLarge: false })
  begin({
    untilAnswered: () => promise,
  })
  await seconds(100)
  expect(times()).toEqual([0, 60])
  expect(status.state).toEqual({ type: 'paused', why: 'ask' })
  answer = () => synced()
  resolve()
  await seconds(1)
  expect(times()).toEqual([0, 60, 100])
  expect(status.state).toEqual({ type: 'synced' })
})

it('looks every minute at storage that cannot say when something changed', async () => {
  begin()
  await seconds(1)
  syncs = []
  await seconds(180)
  expect(syncs).toHaveLength(3)
  expect(syncs.every(([, upload]) => !upload)).toBe(true)
  expect(status).toMatchObject({
    state: { type: 'synced' },
  })
})

it('does not look if another page does', async () => {
  begin({ lead: never })
  await seconds(3600)
  expect(times()).toEqual([0])
})

it('syncs when the server says that something changed, and otherwise not', async () => {
  let tell!: (cursor: string) => void
  begin({
    changed: cursor => cursor === null
      ? Promise.resolve('1')
      : new Promise(resolve => tell = resolve),
  })
  await seconds(10)
  syncs = []
  await seconds(3000)
  expect(syncs).toEqual([])
  tell('1')
  await seconds(5)
  expect(syncs).toEqual([])
  tell('2')
  await seconds(1)
  expect(syncs).toHaveLength(1)
})

it('is not driven by a server that always has something new', async () => {
  let count = 0
  begin({
    changed: async () => `${++count}`,
  })
  await seconds(60)
  expect(syncs.length).toBeLessThan(65)
})

it('looks again once the server does not say anything any more', async () => {
  let isGone = false
  begin({
    changed: async (cursor) => {
      if (isGone)
        return { type: 'failed', why: 'offline', waitMs: 0 }
      return cursor ?? '1'
    },
  })
  await seconds(10)
  isGone = true
  syncs = []
  await seconds(130)
  expect(syncs.length).toBeGreaterThanOrEqual(2)
})

it('looks soon when the server ends its access, and never without a pause', async () => {
  let isRemoved = false
  begin({
    changed: async cursor => isRemoved
      ? { type: 'failed', why: 'refused', waitMs: 0 }
      : cursor ?? '1',
  })
  await seconds(10)
  isRemoved = true
  syncs = []
  await seconds(8)
  expect(syncs.length).toBeGreaterThan(0)
  await seconds(52)
  expect(syncs.length).toBeLessThan(15)
})

it('uploads two seconds after the last wish for it, once', async () => {
  begin({ lead: never })
  await seconds(10)
  timing.edited()
  expect(status.state).toEqual({ type: 'waiting' })
  await seconds(1)
  timing.edited()
  await seconds(60)
  expect(syncs).toEqual([
    [0, false],
    [12, true],
  ])
  expect(status.state).toEqual({ type: 'synced' })
})

it('uploads an edit that is made during a sync with the next one', async () => {
  begin({ lead: never })
  await seconds(10)
  answer = () => new Promise(resolve => setTimeout(resolve, 5000, synced()))
  timing.edited()
  await seconds(3)
  timing.edited()
  await seconds(4.5)
  expect(status.state).toEqual({ type: 'waiting' })
  await seconds(60)
  expect(syncs.slice(1).map(([, upload]) => upload)).toEqual([true, true])
  expect(status.state).toEqual({ type: 'synced' })
})

it('waits longer after each failure, and does not forget the edit', async () => {
  begin({ lead: never })
  await seconds(1)
  answer = () => offline
  timing.edited()
  await seconds(3600)
  const [, first, ...later] = syncs
  expect(first).toEqual([3, true])
  expect(later.every(([, upload]) => upload)).toBe(true)
  expect(later.slice(0, 4).map(([at]) => at)).toEqual([8, 18, 38, 78])
  expect(later.at(-1)![0] - later.at(-2)![0]).toBe(900)
  expect(status.state).toMatchObject({ type: 'offline', why: 'unreachable' })
  // Nobody who edits asks more often.
  const before = syncs.length
  timing.edited()
  await seconds(5)
  expect(syncs).toHaveLength(before)
  answer = () => synced()
  expect(await timing.now()).toEqual(synced())
  expect(status.state).toEqual({ type: 'synced' })
})

it('says why the storage cannot be used, and when it tries again', async () => {
  let isOnline = false
  answer = () => offline
  begin({
    isOnline: () => isOnline,
  })
  await seconds(0)
  expect(status.state).toEqual({ type: 'offline', why: 'device', next: start + 5000 })
  isOnline = true
  await seconds(5)
  expect(status.state).toEqual({ type: 'offline', why: 'unreachable', next: start + 15_000 })
  answer = () => ({ type: 'failed', why: 'slow', waitMs: 0 })
  await seconds(10)
  expect(status.state).toEqual({ type: 'offline', why: 'slow', next: start + 35_000 })
})

it('says that the storage is busy only if that does not pass', async () => {
  answer = () => ({ type: 'failed', why: 'busy', waitMs: 60_000 })
  begin()
  await seconds(1)
  expect(status.state).toBe(undefined)
  await seconds(60)
  expect(status.state).toEqual({ type: 'offline', why: 'busy', next: start + 120_000 })
})

it('blames no storage for what failed here', async () => {
  answer = () => Promise.reject(new Error('locked'))
  begin()
  await seconds(60)
  expect(syncs.length).toBeGreaterThan(2)
  expect(status.state).toBe(undefined)
})

it('tries at once when the network is back, but only after a failure', async () => {
  answer = () => offline
  begin({ lead: never })
  await seconds(100)
  const before = syncs.length
  answer = () => synced()
  timing.reconnected()
  await seconds(1)
  expect(syncs).toHaveLength(before + 1)
  timing.reconnected()
  await seconds(1)
  expect(syncs).toHaveLength(before + 1)
})

it('goes on saying why it is stuck while the user edits', async () => {
  begin({ lead: never })
  await seconds(1)
  for (const [result, state] of [
    [
      offline,
      { type: 'offline', why: 'unreachable' },
    ],
    [
      { type: 'failed', why: 'refused', waitMs: 0 },
      { type: 'paused', why: 'refused' },
    ],
  ] as const) {
    answer = () => result
    await timing.now()
    timing.edited()
    expect(status.state).toMatchObject(state)
  }
  answer = () => synced()
  await timing.now()
  expect(status.state).toEqual({ type: 'synced' })
})

it('says at once that the storage is busy for long, and leaves it alone until then', async () => {
  answer = () => ({ type: 'failed', why: 'busy', waitMs: 600_000 })
  begin()
  await seconds(1)
  expect(status.state).toEqual({ type: 'offline', why: 'busy', next: start + 600_000 })
  timing.reconnected()
  await seconds(500)
  expect(syncs).toHaveLength(1)
})

it('waits as long as the storage asks', async () => {
  answer = () => ({ type: 'failed', why: 'busy', waitMs: 120_000 })
  begin()
  await seconds(119)
  expect(syncs).toHaveLength(1)
  await seconds(2)
  expect(syncs).toHaveLength(2)
})

it('uploads what only came from others within an hour', async () => {
  vi.spyOn(Math, 'random').mockReturnValue(0.5)
  answer = () => synced(syncs.at(-1)![1])
  begin({ lead: never })
  await seconds(1799)
  expect(syncs).toEqual([
    [0, false],
  ])
  await seconds(1801)
  expect(syncs).toEqual([
    [0, false],
    [1800, true],
  ])
})

it('says why it is paused, and gives answers on', async () => {
  answer = () => ({ type: 'ask', entries: [], tooLarge: false })
  const sync = vi.fn(async () => answer())
  begin({ lead: never, sync })
  await seconds(1)
  expect(status.state).toEqual({ type: 'paused', why: 'ask' })
  answer = () => synced()
  await timing.now([])
  expect(sync).toHaveBeenLastCalledWith({
    upload: true,
    onlyOthers: false,
    handsOver: false,
    answers: [],
  })
  expect(status.state).toEqual({ type: 'synced' })
})

it('says that Chrome has no permission for the storage', async () => {
  answer = () => offline
  begin({
    hasPermission: async () => false,
  })
  await seconds(1)
  expect(status.state).toEqual({ type: 'paused', why: 'permission' })
})

it('is paused while no data may leave the browser, and goes on by itself', async () => {
  answer = () => ({ type: 'failed', why: 'permission', waitMs: 0 })
  begin()
  await seconds(1)
  expect(status.state).toEqual({ type: 'paused', why: 'permission' })
  answer = () => synced()
  await seconds(5)
  expect(status.state).toEqual({ type: 'synced' })
})

it('ends', async () => {
  const stop = vi.fn()
  answer = never
  begin({ stop })
  await seconds(1)
  const asked = timing.now()
  timing.end()
  expect(await asked).toEqual({ type: 'ended' })
  expect(await timing.now()).toEqual({ type: 'ended' })
  expect(stop).toHaveBeenCalled()
  await seconds(3600)
  expect(syncs).toHaveLength(1)
})

it('lets the background worker upload, and then looks what came of it', async () => {
  const hands: boolean[] = []
  begin({
    lead: never,
    handsOver: true,
    async sync({ handsOver }) {
      hands.push(handsOver)
      return handsOver
        ? { type: 'handed', reports: [] }
        : synced()
    },
  })
  await seconds(5)
  expect(status.state).toEqual({ type: 'uploading' })
  timing.uploaded()
  await seconds(1)
  expect(status.state).toEqual({ type: 'synced' })
  timing.edited()
  await seconds(33)
  expect(hands).toEqual([true, false, true, false])
})

it('says which devices it could not read, and tries again', async () => {
  answer = () => ({
    type: 'synced',
    isUploaded: true,
    reports: [],
    unread: ['aa'],
    isLost: false,
  })
  begin({ lead: never })
  await seconds(1)
  expect(status).toEqual({
    state: {
      type: 'partly',
      unread: ['aa'],
    },
  })
  await seconds(300)
  expect(times()).toEqual([0, 300])
})
