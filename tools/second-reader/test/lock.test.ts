import { expect, it } from 'vitest'
import { hex, unhex } from '../src/bytes.ts'
import { mapFromJson, readCases } from '../src/json.ts'
import { entryLock, openValue, sealValue } from '../src/lock.ts'
import { sealPasskeyPair } from '../src/passkey.ts'
import { codeOfEntry } from '../src/totp.ts'

const vaultId = unhex('000102030405060708090a0b0c0d0e0f')
const lockKey = unhex('404142434445464748494a4b4c4d4e4f505152535455565758595a5b5c5d5e5f')

it('lock.md 10: seals and opens the password of the example entry', () => {
  const key = entryLock(lockKey, vaultId, unhex('f0f1f2f3f4f5f6f7f8f9fafbfcfdfeff'))
  expect(hex(key)).toBe('f4930d601cd125aeecf6345410f150880113dc06a7a784679387aaff7391aa86')
  const nonce = unhex('101112131415161718191a1b1c1d1e1f2021222324252627')
  const sealed = sealValue(key, 7n, 'hunter22', nonce)
  expect(hex(sealed)).toBe(
    '101112131415161718191a1b1c1d1e1f2021222324252627ec593dc281c63e38'
    + '08362ea2cb0a0b6d0aedd85d0d4de8187ef1415d701d3e1dfcb52085efaec739'
    + 'bd7df823191de0d41910dc7e541506af6e4ce8ac5376cfbbdf19b95d9162ea3b'
    + '9585102a8b75fd67',
  )
  expect(openValue(key, 7n, sealed)).toBe('hunter22')
  expect(() => openValue(key, 5n, sealed)).toThrow('Damaged')
})

it('calculates the same one-time code after locking', () => {
  const { input, expect: after } = readCases('lock').find(one => one.name === 'lock a one-time code')!
  const id = unhex(input.do.lock)
  const shared = mapFromJson(after.shared)
  const before = codeOfEntry(mapFromJson(input.vault.shared), id, 59_000n)
  expect(() => codeOfEntry(shared, id, 59_000n)).toThrow('Locked')
  expect(codeOfEntry(shared, id, 59_000n, entryLock(lockKey, vaultId, id))).toEqual(before)
})

it('seals both keys only with different passkey secrets', () => {
  const examples = readCases('passkey')
  const first = examples.find(one => one.name === 'codes.md 7')!
  const second = examples.find(one => one.name === 'lock.md 10')!
  const vault = {
    plain: unhex(first.input.vault_key),
    secret: unhex(first.input.secret),
    nonce: unhex(first.input.nonce),
  }
  const lock = {
    plain: lockKey,
    secret: unhex(second.input.secret),
    nonce: unhex(second.input.nonce),
  }
  const { sealedKey, sealedLockKey } = sealPasskeyPair(vaultId, vault, lock)
  expect(hex(sealedKey)).toBe(first.expect.sealed_key)
  expect(hex(sealedLockKey)).toBe(second.expect.sealed_lock_key)
  expect(() => sealPasskeyPair(vaultId, vault, {
    ...lock,
    secret: vault.secret.slice(),
  })).toThrow('InvalidValue')
})
