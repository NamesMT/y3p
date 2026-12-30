import type { SyncState } from '@local/app/store/second'
import type { UploadJob } from '@local/app/sync/handover'
import { rowOf } from '@local/app/store/testing'
import { expect, it } from 'vitest'
import { isStillRight } from './upload'

const vaultId = new Uint8Array(16).fill(0xAB)
const deviceId = new Uint8Array(8).fill(0xCD)
const [vault, device] = [
  vaultId.toHex(),
  deviceId.toHex(),
]

const sync: SyncState = {
  id: 'one',
  type: 'server',
  address: 'https://sync.example.com/y3p',
  place: new Uint8Array(),
  known: {},
}
const { state } = rowOf()
const row = rowOf({
  vaultId,
  deviceId,
  sync,
  state: { ...state, mark: 'started' },
})
const job: UploadJob = {
  number: 1,
  fingerprint: state.file.toHex(),
  sync: 'one',
  put: { url: `${sync.address}/v1/vaults/${vault}/files/${device}`, headers: {} },
  until: 0,
}
function to(url: string): UploadJob {
  return {
    ...job,
    put: { url, headers: {} },
  }
}

it('sends only what is still the saved file, to where it belongs', () => {
  expect(isStillRight(job, row)).toBe(true)
  for (const changed of [
    { sync: undefined },
    {
      sync: { ...sync, id: 'two' },
    },
    { removedAt: 5 },
    {
      state: { ...row.state, removed: true },
    },
    {
      state: { ...row.state, mark: 'finished' as const },
    },
    {
      state: {
        ...row.state,
        file: new Uint8Array(32),
      },
    },
  ]) {
    expect(isStillRight(job, {
      ...row,
      ...changed,
    })).toBe(false)
  }
  for (const url of [
    `https://other.example.com/y3p/v1/vaults/${vault}/files/${device}`,
    `${sync.address}/v1/vaults/${vault}/files/${'0'.repeat(16)}`,
    `${job.put.url}?more`,
  ])
    expect(isStillRight(to(url), row)).toBe(false)
})

it('knows the own file in an S3 folder', () => {
  const inS3 = {
    ...row,
    sync: { ...sync, type: 's3' as const, address: 'https://s3.example.com/bucket' },
  }
  const file = `${vault}/devices/${device}.y3p`
  expect(isStillRight(to(`https://s3.example.com/bucket/${file}`), inS3)).toBe(true)
  expect(isStillRight(to(`https://s3.example.com/bucket/my/folder/${file}`), inS3)).toBe(true)
  for (const url of [
    `https://s3.example.com/buckets/${file}`,
    `https://s3.example.com/bucket/../other/${file}`,
    `https://s3.example.com/bucket/a?b/${file}`,
    `https://s3.example.com/bucket/x${file}`,
  ])
    expect(isStillRight(to(url), inS3)).toBe(false)
})
