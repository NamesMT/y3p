import { valuesInMemory } from '@local/app/memory'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { clearing } from '../src/clipboard'

const page = new EventTarget()
const writeText = vi.fn<(text: string) => Promise<void>>()
beforeEach(() => {
  vi.useFakeTimers()
  writeText.mockReset().mockResolvedValue()
  vi.stubGlobal('navigator', {
    clipboard: { writeText },
  })
  vi.stubGlobal('addEventListener', page.addEventListener.bind(page))
})
afterEach(() => {
  vi.useRealTimers()
  vi.unstubAllGlobals()
})

it('empties the clipboard at its time, and says so', async () => {
  const session = valuesInMemory()
  const at = Date.now() + 30_000
  await clearing(session)(at)
  await vi.advanceTimersByTimeAsync(29_000)
  page.dispatchEvent(new Event('focus'))
  expect(writeText).not.toHaveBeenCalled()
  await vi.advanceTimersByTimeAsync(2000)
  expect(writeText).toHaveBeenCalledExactlyOnceWith('')
  expect(session.all).toEqual({ clipboardCleared: at })
  page.dispatchEvent(new Event('focus'))
  expect(writeText).toHaveBeenCalledOnce()
})

it('does it with the next click if the browser refuses, and never after another copy', async () => {
  const session = valuesInMemory()
  const clearAt = clearing(session)
  writeText.mockRejectedValue(new Error('No focus'))
  const at = Date.now() + 30_000
  await clearAt(at)
  await vi.advanceTimersByTimeAsync(31_000)
  expect(session.all).toEqual({})
  writeText.mockReset().mockResolvedValue()
  page.dispatchEvent(new Event('click'))
  await vi.advanceTimersByTimeAsync(0)
  expect(session.all).toEqual({ clipboardCleared: at })

  await clearAt(Date.now() + 30_000)
  await clearAt(null)
  await vi.advanceTimersByTimeAsync(31_000)
  page.dispatchEvent(new Event('click'))
  expect(writeText).toHaveBeenCalledOnce()
})

it('goes on after the page was loaded again', async () => {
  const values = new Map<string, string>()
  vi.stubGlobal('sessionStorage', {
    getItem: (name: string) => values.get(name) ?? null,
    setItem: (name: string, value: string) => values.set(name, value),
    removeItem: (name: string) => values.delete(name),
  })
  const at = Date.now() + 30_000
  await clearing(valuesInMemory())(at)
  page.dispatchEvent(new Event('pagehide'))
  vi.clearAllTimers()

  const session = valuesInMemory()
  clearing(session)
  expect(values.size).toBe(0)
  await vi.advanceTimersByTimeAsync(0)
  expect(session.all).toEqual({
    clipboard: { at },
  })
  await vi.advanceTimersByTimeAsync(31_000)
  expect(writeText).toHaveBeenCalledWith('')
  expect(session.all).toMatchObject({ clipboardCleared: at })
})
