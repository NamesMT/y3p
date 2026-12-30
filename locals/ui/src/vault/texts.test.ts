import { describe, expect, it } from 'vitest'
import { daysOf, expiryText, isoDay, optionOf, valueText } from './texts'

const now = new Date(2026, 11, 27, 12).getTime()

describe('days', () => {
  it('are the same in every time zone', () => {
    expect(daysOf('2027-03-01')).toBe(20878)
    expect(isoDay(20878)).toBe('2027-03-01')
    expect(isoDay(0)).toBe('1970-01-01')
  })

  it.each(['', '2027-02-30', 'soon', '1969-12-31'])('are not made of "%s"', (text) => {
    expect(daysOf(text)).toBeNull()
  })

  it('have passed only when they are over', () => {
    const day = (date: string) => daysOf(date)!
    expect(expiryText(day('2026-12-27'), now)).toBe('Expires 27 December 2026')
    expect(expiryText(day('2026-12-26'), now)).toBe('Expired 26 December 2026')
  })
})

it('offers only vaults that can be written to', () => {
  const vault = {
    number: 2,
    name: 'Work',
    open: true,
    readOnly: false,
    removed: false,
    backup: { state: 'none', kitSaved: false },
    trashDue: 0,
  } as const
  expect(optionOf(vault)).toEqual({ value: '2', label: 'Work · 02', disabled: false })
  expect(optionOf({ ...vault, readOnly: true })).toEqual({ value: '2', label: 'Work · 02 (read only)', disabled: true })
  expect(optionOf({ ...vault, open: false })).toEqual({ value: '2', label: 'Work · 02 (locked)', disabled: true })
  expect(optionOf({ ...vault, open: false, name: null })).toEqual({ value: '2', label: 'Vault 02 (locked)', disabled: true })
})

it('writes every value of a form', () => {
  expect(valueText('GitHub', 'name')).toBe('GitHub')
  expect(valueText('', 'account')).toBe('Empty')
  expect(valueText('sha256', 'algorithm')).toBe('SHA-256')
  expect(valueText(60, 'period')).toBe('60 seconds')
  expect(valueText(8, 'digits')).toBe('8 digits')
  expect(valueText(20878, 'expiresOn')).toBe('1 March 2027')
  expect(valueText(null, 'expiresOn')).toBe('No date')
  expect(valueText(null, 'hue')).toBe('Grey')
  expect(valueText(261, 'hue')).toBe('Blue')
  expect(valueText(200, 'hue')).toBe('Close to teal')
  expect(valueText(null, 'icon')).toBe('First letter of the name')
  expect(valueText('cloud', 'icon')).toBe('Cloud')
  expect(valueText('GH', 'icon')).toBe('GH')
  expect(valueText([], 'websites')).toBe('None')
  expect(valueText([
    { address: 'https://github.com', subdomains: false },
    { address: 'https://example.com', subdomains: true },
  ], 'websites'))
    .toBe('github.com, example.com and subdomains')
})
