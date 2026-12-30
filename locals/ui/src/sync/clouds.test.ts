import type { SyncFailure } from '../model'
import { expect, it } from 'vitest'
import { failureText, pauseText, whereText } from './texts'

const drive = { type: 'googleDrive', address: 'https://www.googleapis.com' } as const

it('names the account, never the address of the interface of Google', () => {
  expect(whereText({ ...drive, account: 'alex@example.com' })).toBe('Google Drive (alex@example.com)')
  expect(whereText({ ...drive, account: null })).toBe('Google Drive')
  expect(whereText({ type: 'server', address: 'https://y3p.example.org' })).toBe('https://y3p.example.org')
})

it('says nothing of keys, buckets and addresses, which nobody has there', () => {
  const problems: SyncFailure[] = [
    'offline',
    'slow',
    'refused',
    'gone',
    'conflict',
    'full',
    'tooLarge',
    'busy',
    'notStorage',
    'account',
    'signIn',
  ]
  const places = [
    [drive, /bucket|key|address|googleapis|server|microsoft|onedrive/i],
    [
      { type: 'oneDrive', address: 'https://graph.microsoft.com' },
      /bucket|key|address|graph|server|google/i,
    ],
  ] as const
  for (const why of problems) {
    for (const [place, foreign] of places) {
      for (const { title, text } of [
        failureText(why, place.type),
        pauseText(why, place),
      ])
        expect(`${title} ${text}`, why).not.toMatch(foreign)
    }
  }
})

it('lets the user sign in where that helps', () => {
  for (const why of ['signIn', 'account', 'refused'] as const)
    expect(pauseText(why, drive).action, why).toBe('signIn')
  expect(pauseText('permission', drive)).toMatchObject({ action: 'allow', title: 'Chrome does not let y3p sign in' })
})
