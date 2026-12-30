import { expect, it } from 'vitest'
import { vaultName } from './texts'

it('calls a locked vault by its number', () => {
  expect(vaultName({ number: 2, name: null })).toBe('Vault 02')
  expect(vaultName({ number: 12, name: null })).toBe('Vault 12')
  expect(vaultName({ number: 2, name: 'Work' })).toBe('Work')
})
