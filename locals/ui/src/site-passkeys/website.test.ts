import { expect, it } from 'vitest'
import { websiteParts } from './website'

it('keeps the complete address and emphasizes the domain supplied by the app', () => {
  expect(websiteParts({ host: 'https://login.accounts.example.co.uk:444', domain: 'example.co.uk' })).toEqual({
    prefix: 'login.accounts.',
    domain: 'example.co.uk',
    suffix: ':444',
  })
  expect(websiteParts('http://localhost:3000')).toEqual({ prefix: '', domain: 'http://localhost', suffix: ':3000' })
})

it('never emphasizes part of a label or a name in front of another domain', () => {
  for (const host of ['anotherexample.com', 'example.com.other.test', 'xn--example.com']) {
    expect(websiteParts({ host, domain: 'example.com' }).domain).toBe(host)
  }
})
