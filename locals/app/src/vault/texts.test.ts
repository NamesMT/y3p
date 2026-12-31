import { expect, it } from 'vitest'
import { entryGone, errorText, moveText, secretText, unlockText } from './texts'

it('says that codes can still be read on a full disk', () => {
  expect(errorText('DiskFull')).toBe('No space left on this device. You can read your codes, but not change anything.')
})

it('says that nothing was saved only when that is sure', () => {
  expect(errorText('NotSaved')).toContain('not saved')
  expect(errorText('NotKnown')).toContain('to see whether it was saved')
})

it('says how to go on when a vault did not open', () => {
  expect(unlockText('NotOpen', null)).toContain('Try again.')
  expect(unlockText('Busy', null)).toBe(errorText('Busy'))
  expect(unlockText('TypingMistake', 'normal')).toContain('typing mistake')
  expect(unlockText('WrongCredential', 'normal')).not.toContain('password')
  expect(unlockText('WrongCredential', 'strict')).toContain('password')
})

it('never calls the password wrong if a newer version changed it', () => {
  expect(unlockText('NeedsNewerVersion', null)).toMatch(/^A newer version of y3p changed the master password.* Update y3p, or use your recovery kit\.$/)
  expect(unlockText('NeedsNewerVersion', 'strict')).toMatch(/changed the master password.* Update y3p/)
  expect(unlockText('NeedsNewerVersion', 'normal')).not.toContain('password')
  expect(errorText('NeedsNewerVersion')).toContain('Update y3p')
})

it('names the secret that is missing', () => {
  expect(secretText('password', 'missing')).toBe('Enter the password.')
  expect(secretText('code', 'missing')).toBe('Enter the setup key.')
  expect(secretText('code', 'notSetupKey')).toMatch(/^This is not a setup key/)
})

it('says which vaults are meant when an entry was not moved', () => {
  expect(moveText('NotOpen')).toContain('One of the two vaults')
  expect(moveText('TooLarge')).toContain('other vault')
  expect(moveText('NotAllowedForType')).toBe(entryGone())
  expect(moveText('DiskFull')).toBe(errorText('DiskFull'))
})
