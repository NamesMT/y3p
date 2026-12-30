import type { Edit, NewEntry } from '@y3p/core'
import type { Algorithm, CodeItem, Earlier, Found, Importer, ImportError, ImportErrorCode, Item, loadImport, MissingItem, Otp, Own, Part, PasswordItem, PictureKind, Reason, Refused, TokenItem, toNewEntry } from './index'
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
    own?: Own
    password: Bytes
  }>()
  expectTypeOf<Own>().toEqualTypeOf<{
    subdomains: boolean[]
    icon: Bytes | null
    iconHue: number | null
    expiresOn: number | null
    inTrash: boolean
    earlier: Earlier[]
    leftOut: number
  }>()
  expectTypeOf<Earlier>().toEqualTypeOf<Otp | { password: Bytes } | { token: Bytes } | { notes: Bytes }>()
  expectTypeOf<Otp>().toEqualTypeOf<{
    secret: Bytes
    algorithm: Algorithm
    digits: number
    period: number
  }>()
  expectTypeOf<typeof toNewEntry>().toEqualTypeOf<(item: Item) => { entry: NewEntry, leftOut: string[], earlier: Edit[] }>()
  expectTypeOf<Algorithm>().toEqualTypeOf<'sha1' | 'sha256' | 'sha512'>()
  expectTypeOf<Refused>().toEqualTypeOf<{ position: number, name: Bytes | null, reason: Reason }>()
  expectTypeOf<Reason>().toEqualTypeOf<'counter' | 'steam' | 'algorithm' | 'digits' | 'period' | 'secret' | 'unknownType' | 'noPassword' | 'tooLong' | 'unreadable'>()
  expectTypeOf<Part>().toEqualTypeOf<{ export: number, index: number, count: number }>()
  expectTypeOf<ImportError['code']>().toEqualTypeOf<ImportErrorCode>()
  expectTypeOf<ImportErrorCode>().toEqualTypeOf<'NotRecognised' | 'RecoveryKit' | 'NeedsPassword' | 'WrongPassword' | 'NeedsNewerVersion' | 'TooLarge' | 'Damaged' | 'OutOfMemory' | 'ImportStopped'>()
})
