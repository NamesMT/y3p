import type { Edit, NewEntry } from '@y3p/core'
import type { Algorithm, CodeItem, Earlier, Extra, Found, Importer, ImportError, ImportErrorCode, Item, Lack, loadImport, Look, MissingItem, Otp, Part, Passkey, PasswordItem, PictureKind, Reason, RecoveryCode, Refused, TokenItem, toNewEntry } from './index'
import { expectTypeOf, it } from 'vitest'

type Bytes = Uint8Array<ArrayBuffer>

it('types are those that the clients use', () => {
  expectTypeOf<typeof loadImport>().toEqualTypeOf<(module?: WebAssembly.Module) => Promise<Importer>>()
  expectTypeOf<Importer>().toEqualTypeOf<{
    readText: (text: Uint8Array) => Found
    readFile: (bytes: Uint8Array, password: Uint8Array | null) => Found
    readPicture: (rgba: Uint8ClampedArray, width: number, height: number, kind: PictureKind) => Bytes[]
    readFrame: (grey: Uint8Array, width: number, height: number, stride: number) => Bytes[]
  }>()
  expectTypeOf<PictureKind>().toEqualTypeOf<'page' | 'camera'>()
  expectTypeOf<Found>().toEqualTypeOf<{ entries: Item[], refused: Refused[], part: Part | null, unread?: Bytes[] }>()
  expectTypeOf<Item>().toEqualTypeOf<CodeItem | PasswordItem | TokenItem | MissingItem>()
  expectTypeOf<PasswordItem>().toEqualTypeOf<{
    name: Bytes
    account: Bytes | null
    notes: Bytes | null
    websites: Bytes[]
    extra?: Extra
    password: Bytes
  }>()
  expectTypeOf<Passkey>().toEqualTypeOf<{
    credentialId: Bytes
    privateKey: Bytes
    prfSecret: Bytes | null
    countsByTime: boolean
    rpId: Bytes
    userHandle: Bytes
    userName: Bytes
    displayName: Bytes
    createdMs: bigint
  }>()
  expectTypeOf<Extra>().toEqualTypeOf<{
    passkey: Passkey | null
    recoveryCodes: RecoveryCode[]
    subdomains: boolean[]
    look: Look | null
    expiresOn: number | null
    inTrash: boolean
    archived: boolean
    earlier: Earlier[]
    leftOut: number
    lacks: Lack[]
  }>()
  expectTypeOf<Look>().toEqualTypeOf<{ icon: Bytes | null, iconHue: number | null }>()
  expectTypeOf<Lack>().toEqualTypeOf<'fields' | 'passkeys' | 'websiteRules'>()
  expectTypeOf<Earlier>().toEqualTypeOf<Otp | { password: Bytes } | { token: Bytes } | { notes: Bytes } | { recoveryCodes: RecoveryCode[] }>()
  expectTypeOf<Otp>().toEqualTypeOf<{
    secret: Bytes
    algorithm: Algorithm
    digits: number
    period: number
  }>()
  expectTypeOf<typeof toNewEntry>().toEqualTypeOf<(item: Item) => { entry: NewEntry, leftOut: string[], earlier: Edit[] }>()
  expectTypeOf<Algorithm>().toEqualTypeOf<'sha1' | 'sha256' | 'sha512'>()
  expectTypeOf<Refused>().toEqualTypeOf<{ position: number, name: Bytes | null, reason: Reason }>()
  expectTypeOf<Reason>().toEqualTypeOf<'counter' | 'steam' | 'algorithm' | 'digits' | 'period' | 'secret' | 'unknownType' | 'noPassword' | 'passkey' | 'note' | 'card' | 'identity' | 'sshKey' | 'document' | 'tooLong' | 'unreadable'>()
  expectTypeOf<Part>().toEqualTypeOf<{ export: number, index: number, count: number }>()
  expectTypeOf<ImportError['code']>().toEqualTypeOf<ImportErrorCode>()
  expectTypeOf<ImportErrorCode>().toEqualTypeOf<'NotRecognised' | 'RecoveryKit' | 'NeedsPassword' | 'OnlyForAccount' | 'WrongPassword' | 'NeedsNewerVersion' | 'TooLarge' | 'Damaged' | 'OutOfMemory' | 'ImportStopped'>()
})
