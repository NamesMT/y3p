import { expect, it, vi } from 'vitest'
import { kitText } from '../keys/texts'
import { joinText } from './texts'

vi.mock('@local/ui', () => ({}))

it('says that a newer version changed the password, and not that it is wrong', () => {
  const title = 'Update y3p'
  expect(joinText('NeedsNewerVersion', 'password')).toEqual({
    title,
    text: expect.stringMatching(/changed the master password.*try your recovery kit\.$/),
  })
  const strict = joinText('NeedsNewerVersion', 'strict')
  expect(strict.text).toContain('changed the master password')
  expect(strict.text).not.toContain('recovery kit')
  for (const by of ['kit', null] as const) {
    expect(joinText('NeedsNewerVersion', by)).toEqual({
      title,
      text: expect.not.stringContaining('password'),
    })
  }
  expect(kitText('NeedsNewerVersion')).toMatch(/^A strict kit works only with the master password/)
})
