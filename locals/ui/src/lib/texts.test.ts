import { expect, it } from 'vitest'
import { dateText, dayText, momentText } from './texts'

const now = new Date(2026, 11, 27, 12).getTime()

it('writes dates, with the year only if it is another one', () => {
  expect(dateText(new Date(2026, 10, 26, 23, 59).getTime(), now)).toBe('26\u00A0November')
  expect(dateText(new Date(2025, 10, 26).getTime(), now)).toBe('26\u00A0November 2025')
})

it('writes a time of a day', () => {
  expect(momentText(new Date(2026, 11, 25, 9, 5).getTime(), now)).toBe('25\u00A0December, 09:05')
})

it('writes a day that is the same in every time zone, always with the year', () => {
  expect(dayText(20878)).toBe('1 March 2027')
})
