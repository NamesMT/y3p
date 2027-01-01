import type { Already, Assertion, Attestation, Ceremony, ChangedSince, Copied, Core, Credential, Difference, DifferentField, Edit, EntryLock, EntryPick, EntrySummary, ErrorCode, ExportedSitePasskey, Grid, LocalPurpose, Lock, Locks, NewEntry, OneTimeCode, OtherCopy, PackageErrorCode, PrfResults, ReadyUpload, Report, Restored, RevealedVersion, Round, RoundOutcome, Saved, SealedForPasskey, SitePasskeyUser, StartedUpload, Storage, ToSave, UploadCheck, UploadNeed, UploadStart, Vault, Y3pError } from './index'
import { readFileSync } from 'node:fs'
import { describe, expect, expectTypeOf, it } from 'vitest'

type Returned<T> = { [K in keyof T]: T[K] extends (...args: never) => infer R ? R : T[K] }

describe('types', () => {
  it('let a switch check that nothing is missing', () => {
    // It does not compile if a variant is left out.
    const handled = (toSave: ToSave): string => {
      switch (toSave.type) {
        case 'nothing':
          return ''
        case 'state':
          return toSave.state.mark
        case 'file':
          return 'file'
        case 'asNewDevice':
          return toSave.new.toHex()
      }
    }
    expect(handled({ type: 'file' })).toBe('file')

    type Types<T extends { type: string }> = T['type']
    expectTypeOf<Types<ToSave>>().toEqualTypeOf<'nothing' | 'state' | 'file' | 'asNewDevice'>()
    expectTypeOf<Types<UploadCheck>>().toEqualTypeOf<'continue' | 'roundFirst' | 'notRecognised' | 'needsNewerVersion'>()
    expectTypeOf<Types<UploadStart>>().toEqualTypeOf<'upload' | 'otherFile' | 'removed'>()
    expectTypeOf<Types<UploadNeed>>().toEqualTypeOf<'no' | 'now' | 'after' | 'saveFirst' | 'tooLarge' | 'removed'>()
    expectTypeOf<Types<RoundOutcome>>().toEqualTypeOf<'complete' | 'removed' | 'ask' | 'tooLargeToKeep' | 'refused'>()
    expectTypeOf<Saved['state']['removed']>().toEqualTypeOf<boolean>()
    expectTypeOf<Types<Restored>>().toEqualTypeOf<'new' | 'readOnly'>()
    expectTypeOf<Types<Storage>>().toEqualTypeOf<'server' | 's3' | 'googleDrive' | 'oneDrive'>()
    expectTypeOf<Extract<Report, { type: 'moved' }>>().toEqualTypeOf<{ type: 'moved', device: Uint8Array<ArrayBuffer>, kind: bigint, dateMs: bigint }>()
    expectTypeOf<Extract<Report, { type: 'missing' }>['device']>().toEqualTypeOf<Uint8Array<ArrayBuffer>>()
    expectTypeOf<Extract<Report, { type: 'passwordChanged' }>>().toEqualTypeOf<{ type: 'passwordChanged', device: Uint8Array<ArrayBuffer>, dateMs: bigint }>()
    expectTypeOf<Extract<Report, { type: 'kitChanged' }>>().toEqualTypeOf<{ type: 'kitChanged', device: Uint8Array<ArrayBuffer>, dateMs: bigint }>()
    expectTypeOf<Extract<Report, { type: 'removedDeviceChanged' }>['device']>().toEqualTypeOf<Uint8Array<ArrayBuffer>>()
    expectTypeOf<Extract<Report, { type: 'entryCameBack' }>['id']>().toEqualTypeOf<Uint8Array<ArrayBuffer>>()
    expectTypeOf<EntrySummary['lastChange']>().toEqualTypeOf<{ atMs: bigint, device: Uint8Array<ArrayBuffer> } | null>()
    expectTypeOf<EntrySummary['size']>().toEqualTypeOf<number>()
    expectTypeOf<OneTimeCode>().toEqualTypeOf<{ code: string, validSeconds: number, period: number }>()
    expectTypeOf<Vault['edit']>().parameter(1).toEqualTypeOf<readonly Edit[]>()
    expectTypeOf<Difference['here']>().toEqualTypeOf<'live' | 'inTrash' | 'erased' | 'missing'>()
    expectTypeOf<Types<DifferentField['field']>>().toEqualTypeOf<'name' | 'account' | 'icon' | 'iconHue' | 'tokenExpiry' | 'usedRecoveryCodes' | 'website' | 'secret'>()
    // The fields of the comparison can be picked as they are.
    expectTypeOf<Pick<Difference, 'id' | 'fields'>>().toExtend<EntryPick>()
    expectTypeOf<Core['openBackup']>().toEqualTypeOf<(options: { file: Uint8Array, credential: Credential }) => OtherCopy>()
    expectTypeOf<Vault['hasUnknownOutsideEntries']>().toEqualTypeOf<() => boolean>()
    expectTypeOf<OtherCopy['hasUnknownOutsideEntries']>().toEqualTypeOf<() => boolean>()
    expectTypeOf<OtherCopy['list']>().toEqualTypeOf<Vault['list']>()
    expectTypeOf<OtherCopy['copyTo']>().toEqualTypeOf<Vault['copyTo']>()
    expectTypeOf<Vault['bringBack']>().toEqualTypeOf<(copy: OtherCopy, picks: readonly EntryPick[], locks?: Locks) => void>()
    expectTypeOf<Vault['copyTo']>().toEqualTypeOf<(target: Vault, ids: readonly Uint8Array[] | null, trash: boolean, keepIds: boolean, locks?: Locks) => Copied>()
    expectTypeOf<Vault['compare']>().toEqualTypeOf<(copy: OtherCopy, locks?: Locks) => Difference[]>()
    expectTypeOf<Locks>().toEqualTypeOf<{ here?: Lock | null, there?: Lock | null }>()
    expectTypeOf<Vault['sealForPasskey']>().returns.toEqualTypeOf<SealedForPasskey>()
    expectTypeOf<SealedForPasskey>().toEqualTypeOf<{ key: Uint8Array<ArrayBuffer>, lock: Uint8Array<ArrayBuffer> }>()
    expectTypeOf<Vault['createSitePasskey']>().toEqualTypeOf<(edits: readonly Edit[], ceremony: Ceremony, user: SitePasskeyUser, lock?: Lock | null) => { entry: Uint8Array<ArrayBuffer>, attestation: Attestation }>()
    expectTypeOf<Vault['signIn']>().toEqualTypeOf<(entry: Uint8Array, ceremony: Ceremony, lock?: Lock | null) => Assertion>()
    expectTypeOf<Assertion['prf']>().toEqualTypeOf<PrfResults | null>()
    expectTypeOf<Types<ExportedSitePasskey>>().toEqualTypeOf<'passkey' | 'failed'>()
    expectTypeOf<Core['openLock']>().returns.toEqualTypeOf<Lock>()
    expectTypeOf<Vault['sealCopy']>().toEqualTypeOf<(keys: readonly EntryLock[], file: Uint8Array) => Uint8Array<ArrayBuffer> | null>()
    expectTypeOf<OtherCopy['revealLocked']>().toEqualTypeOf<Vault['revealLocked']>()
    expectTypeOf<EntryLock['sealDraft' | 'openDraft']>().returns.toEqualTypeOf<Uint8Array<ArrayBuffer>>()
    expectTypeOf<EntrySummary['locked' | 'partlyLocked']>().toEqualTypeOf<boolean>()
    expectTypeOf<EntrySummary['sealed']>().toEqualTypeOf<EntrySummary['conflicts']>()
    expectTypeOf<RevealedVersion['unreadable']>().toEqualTypeOf<boolean>()
    expectTypeOf<Types<Already>>().toEqualTypeOf<'no' | 'same' | 'sameName' | 'repeated' | 'invalid'>()
    expectTypeOf<Extract<Already, { type: 'same' | 'sameName' }>['id']>().toEqualTypeOf<Uint8Array<ArrayBuffer>>()
    expectTypeOf<Extract<Already, { type: 'invalid' }>['error']>().toEqualTypeOf<ErrorCode>()
    expectTypeOf<Vault['lookFor']>().toEqualTypeOf<(entries: readonly NewEntry[]) => Already[]>()
    expectTypeOf<Vault['addEntries']>().toEqualTypeOf<(entries: readonly NewEntry[]) => Uint8Array<ArrayBuffer>[]>()
    expectTypeOf<Copied['entries'][number]>().toEqualTypeOf<{ from: Uint8Array<ArrayBuffer>, to: Uint8Array<ArrayBuffer> }>()
    expectTypeOf<Copied['refused' | 'conflicts']>().toEqualTypeOf<Uint8Array<ArrayBuffer>[]>()
    expectTypeOf<LocalPurpose>().toEqualTypeOf<'storage' | 'draft'>()
    expectTypeOf<Vault['sealLocal']>().toEqualTypeOf<(device: Uint8Array, purpose: LocalPurpose, plain: Uint8Array) => Uint8Array<ArrayBuffer>>()
    expectTypeOf<Vault['openLocal']>().toEqualTypeOf<(device: Uint8Array, purpose: LocalPurpose, sealed: Uint8Array) => Uint8Array<ArrayBuffer>>()
    expectTypeOf<Vault['rewriteCopy' | 'markOf']>().toEqualTypeOf<(file: Uint8Array) => Uint8Array<ArrayBuffer>>()
    expectTypeOf<Vault['changedSince']>().toEqualTypeOf<(mark: Uint8Array) => ChangedSince>()
    expectTypeOf<ChangedSince>().toEqualTypeOf<{ important: Uint8Array<ArrayBuffer>[], others: number }>()
    expectTypeOf<Core['drawKit']>().toEqualTypeOf<(code: Uint8Array) => Grid>()
    expectTypeOf<Grid>().toEqualTypeOf<{ size: number, dark: Uint8Array<ArrayBuffer> }>()
    expectTypeOf<Core['readIds']>().returns.toEqualTypeOf<{ vault: Uint8Array<ArrayBuffer>, device: Uint8Array<ArrayBuffer>, sequence: bigint }>()
  })

  it('keep the steps of an upload apart', () => {
    expectTypeOf<Vault['uploadStarted']>().parameters.toEqualTypeOf<[saved: Saved, ready: ReadyUpload]>()
    expectTypeOf<Vault['uploadFinished']>().parameter(1).toEqualTypeOf<StartedUpload>()
    expectTypeOf<ReadyUpload>().not.toExtend<StartedUpload>()
    expectTypeOf<StartedUpload>().not.toExtend<ReadyUpload>()
    expectTypeOf<object>().not.toExtend<ReadyUpload>()
  })

  it('keep the key of a vault and that of an entry apart', () => {
    expectTypeOf<Vault['openLock' | 'openLockWithPasskey']>().returns.toEqualTypeOf<Lock>()
    expectTypeOf<Lock['entry']>().toEqualTypeOf<(id: Uint8Array) => EntryLock>()
    expectTypeOf<Vault['lockEntry' | 'unlockEntry']>().parameters.toEqualTypeOf<[key: EntryLock]>()
    expectTypeOf<Lock>().not.toExtend<EntryLock>()
    expectTypeOf<EntryLock>().not.toExtend<Lock>()
  })

  it('take secrets as bytes', () => {
    expectTypeOf<Extract<Credential, { type: 'password' }>['password']>().toEqualTypeOf<Uint8Array>()
    expectTypeOf<Extract<Edit, { type: 'password' }>['value']>().toEqualTypeOf<Uint8Array>()
    expectTypeOf<Parameters<Core['createVault']>[0]['password']>().toEqualTypeOf<Uint8Array>()
    expectTypeOf<Vault['changePassword']>().parameter(1).toEqualTypeOf<Uint8Array>()
    expectTypeOf<Core['readSetupKey']>().toEqualTypeOf<(text: Uint8Array) => Uint8Array<ArrayBuffer>>()
  })

  it('are never any', () => {
    type AnyIn<T> = { [K in keyof T]: 0 extends 1 & T[K] ? K : never }[keyof T]
    expectTypeOf<AnyIn<Returned<Vault>>>().toBeNever()
    expectTypeOf<AnyIn<Returned<Core>>>().toBeNever()
    expectTypeOf<AnyIn<Returned<Round>>>().toBeNever()
    expectTypeOf<AnyIn<Returned<OtherCopy>>>().toBeNever()
    expectTypeOf<AnyIn<Returned<Lock>>>().toBeNever()
    expectTypeOf<AnyIn<Returned<EntryLock>>>().toBeNever()
    expectTypeOf<Y3pError['code']>().toEqualTypeOf<ErrorCode | PackageErrorCode>()
  })
})

it('names every error of the core', () => {
  const codes: Record<ErrorCode, true> = {
    Damaged: true,
    UnknownFormat: true,
    NeedsNewerVersion: true,
    WrongCredential: true,
    WrongPlace: true,
    InvalidContents: true,
    PasswordTooShort: true,
    TypingMistake: true,
    WrongCodeKind: true,
    TooLarge: true,
    NotFound: true,
    StorageChanged: true,
    SavedVaultChanged: true,
    Locked: true,
    NotAllowedForType: true,
    InvalidValue: true,
    ReadOnly: true,
    ClockExhausted: true,
    OutOfMemory: true,
    RandomFailed: true,
  }
  const source = readFileSync(new URL('../../../crates/y3p-core/src/error.rs', import.meta.url), 'utf8')
  const variants = source.match(/pub enum Error \{([^}]*)\}/)![1]!.match(/(?<=^\s*)\w+(?=,$)/gm)
  expect(Object.keys(codes)).toEqual(variants)
})
