import { afterEach, expect, it, vi } from 'vitest'
import { activationGuard } from './safe'

afterEach(() => vi.restoreAllMocks())

it('allows the first click at 500 ms, starts over on focus and ignores second clicks and repeated Enter', () => {
  const now = vi.spyOn(performance, 'now').mockReturnValue(12)
  const guard = activationGuard()
  function blocked(props: Partial<MouseEvent | KeyboardEvent> = {}) {
    const event = Object.assign(new Event('click', { cancelable: true }), props)
    guard.capture(event as MouseEvent)
    return event.defaultPrevented
  }
  guard.focus()
  now.mockReturnValue(511)
  expect(blocked()).toBe(true)
  now.mockReturnValue(512)
  expect(blocked()).toBe(false)
  expect(blocked({ detail: 2 })).toBe(true)
  expect(blocked({ key: 'Enter', repeat: true })).toBe(true)
  expect(blocked({ key: 'Enter', repeat: false })).toBe(false)
  guard.focus()
  now.mockReturnValue(900)
  expect(blocked()).toBe(true)
  expect(blocked({ key: 'Tab' })).toBe(false)
})
