import { afterEach, expect, it, vi } from 'vitest'
import { waits } from '../lib/waits'
import { activationGuard } from './safe'

afterEach(() => {
  waits.buttons = 500
  vi.restoreAllMocks()
})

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

it('waits as long as the user chose, and without that still ignores second clicks', () => {
  const now = vi.spyOn(performance, 'now').mockReturnValue(0)
  const guard = activationGuard()
  function blocked(props: Partial<MouseEvent> = {}) {
    const event = Object.assign(new Event('click', { cancelable: true }), props)
    guard.capture(event as MouseEvent)
    return event.defaultPrevented
  }
  waits.buttons = 2000
  guard.focus()
  now.mockReturnValue(1999)
  expect(blocked()).toBe(true)
  now.mockReturnValue(2000)
  expect(blocked()).toBe(false)
  waits.buttons = 0
  guard.focus()
  expect(blocked()).toBe(false)
  expect(blocked({ detail: 2 })).toBe(true)
})
