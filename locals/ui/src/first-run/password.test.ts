import { expect, it } from 'vitest'
import { commonPasswords, isCommon } from './common'
import { passwordStrength, suggestPassword } from './password'

it.each([
  ['', 'refused'],
  ['sevench', 'refused'],
  ['a bc def', 'weak'],
  // One character each for the user, two in JavaScript
  ['🐙🐙🐙🐙🐙🐙🐙', 'refused'],
  ['🐙🐙🐙🐙🐙🐙🐙🐙', 'weak'],
  // Counted as the core does it, after NFKC: an e and its accent are one character, and the ligature is three.
  ['sevence\u0301', 'refused'],
  ['\uFB03abcde', 'weak'],
  ['12345678', 'weak'],
  ['ninechars', 'weak'],
  ['k7Wq2ZpR9x', 'fine'],
  // Common ones, however they are written
  ['qwertyuiop', 'weak'],
  ['QwertyUiop', 'weak'],
  ['ＱＷＥＲＴＹＵＩＯＰ', 'weak'],
  ['one two three four', 'fine'],
])('finds %j %s', (password, strength) => {
  expect(passwordStrength(password, isCommon)).toBe(strength)
})

it.each([
  ['correct horse battery staple', 'fine'],
  ['correct-horse.battery,staple', 'fine'],
  ['correct_horse_battery_staple', 'fine'],
  ['bốn từng chữ đứng', 'fine'],
  // Three words, words that are too short, and words of digits
  ['correct horse battery', 'weak'],
  ['co ho ba st', 'weak'],
  ['123 456 789 012', 'weak'],
])('takes %j for %s, even if it is common', (password, strength) => {
  expect(passwordStrength(password, () => true)).toBe(strength)
})

it('has a list that only holds what the rule needs', () => {
  const list = commonPasswords()
  expect(list.size).toBeGreaterThan(4000)
  expect(list.size).toBeLessThanOrEqual(5000)
  for (const password of list) {
    expect([...password].length, password).toBeGreaterThanOrEqual(10)
    expect(password).toBe(password.normalize('NFKC').toLowerCase().trim())
  }
})

it('suggests five random words that count as strong', () => {
  const made = new Set(Array.from({ length: 200 }, suggestPassword))
  expect(made.size).toBe(200)
  for (const password of made)
    expect(passwordStrength(password, isCommon), password).toBe('fine')
})
