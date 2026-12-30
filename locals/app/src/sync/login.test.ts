import { expect, it } from 'vitest'
import { askForLogins, loginOf } from './login'

const ACCOUNT = { type: 'oneDrive', id: '1', name: '' } as const

it('takes a page that does not answer for something that passes', async () => {
  askForLogins(async () => {
    throw new Error('Unknown')
  })
  await expect(loginOf(ACCOUNT)(null)).rejects.toThrow('busy')
  askForLogins(async () => ({ why: 'signIn' }))
  await expect(loginOf(ACCOUNT)(null)).rejects.toThrow('signIn')
  askForLogins(async () => ({ token: 'token' }))
  expect(await loginOf(ACCOUNT)(null)).toBe('token')
})
