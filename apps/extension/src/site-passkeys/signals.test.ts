import type { SitePasskeyView } from '@local/ui'
import type { SiteSignal } from './signals'
import { expect, it } from 'vitest'
import { concerns, signalOf, withSignal } from './signals'

const origin = 'https://shop.example.com'
const rpId = 'example.com'
const credentialId = 'AQ'
const userId = 'Ag'
const key: SitePasskeyView = {
  rpId,
  credentialId,
  userHandle: userId,
  userName: 'alex',
  displayName: 'Alex',
  createdAt: 1,
}
const unknown = (options = {}) => signalOf(origin, 'signalUnknownCredential', { rpId, credentialId, ...options }, host => host === 'com')
const accepted = (ids: unknown, user = userId) => signalOf(origin, 'signalAllAcceptedCredentials', { rpId, userId: user, allAcceptedCredentialIds: ids }, () => false)
const details = (name: string, displayName = 'Alex') => signalOf(origin, 'signalCurrentUserDetails', { rpId, userId, name, displayName }, () => false)

it('limits reports to ordinary RP scope and exact passkey IDs', () => {
  for (const rpId of [
    'example.net',
    'com',
    'shop.example.com/path',
    '',
  ])
    expect(unknown({ rpId })).toBeNull()
  expect(signalOf(origin, 'signalUnknownCredential', { rpId, credentialId }, host => host === rpId)).toBeNull()
  expect(concerns(unknown()!, key)).toBe(true)
  expect(concerns(unknown()!, { ...key, rpId: 'shop.example.com' })).toBe(false)
  expect(concerns(unknown()!, { ...key, credentialId: 'Aw' })).toBe(false)
  expect(concerns(unknown()!, { ...key, isUnknown: true })).toBe(false)
  expect(concerns(unknown()!, { ...key, createdAt: Date.now() + 1000 })).toBe(false)
  expect(concerns({
    ...unknown()!,
    at: Date.now() - 900_000,
  }, key)).toBe(false)
})

it('rejects malformed and oversized reports in full', () => {
  for (const credentialId of [
    '',
    'AQ==',
    'AB',
    '+/',
    'a',
    2,
    'a'.repeat(1368),
  ]) {
    expect(unknown({ credentialId })).toBeNull()
    expect(accepted(['Ag', credentialId])).toBeNull()
  }
  expect(accepted(Array.from({ length: 201 }).fill('AQ'))).toBeNull()
  expect(accepted(['AQ'], 'a'.repeat(88))).toBeNull()
  expect(details('alex\u202E')).toBeNull()
  expect(details('alex', 'a'.repeat(257))).toBeNull()
})

it('compares account changes with the same user handle only', () => {
  expect(concerns(accepted([])!, key)).toBe(true)
  expect(concerns(accepted([], 'Aw')!, key)).toBe(false)
  expect(concerns(accepted([credentialId])!, key)).toBe(false)
  expect(concerns(details('alex')!, key)).toBe(false)
  expect(concerns(details('alex', 'Alex Q')!, key)).toBe(true)
  expect(concerns(details('new')!, { ...key, userHandle: 'Aw' })).toBe(false)
})

it('supersedes old reports, including a passkey accepted again, and bounds the queue', () => {
  const newest = accepted([credentialId])!
  expect(withSignal([
    unknown()!,
    accepted([])!,
  ], newest)).toEqual([newest])
  expect(withSignal([
    details('one')!,
  ], details('two')!)).toHaveLength(1)
  let reports: SiteSignal[] = []
  for (let i = 0; i < 30; i++) {
    reports = withSignal(reports, unknown({
      credentialId: Uint8Array.of(i).toBase64({ alphabet: 'base64url', omitPadding: true }),
    })!)
  }
  expect(reports).toHaveLength(16)
})
