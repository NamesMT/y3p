import type { ImportError } from './error'
import type { CodeItem, Importer } from './types'
import { Buffer } from 'node:buffer'
import { readFileSync } from 'node:fs'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { draw, file, LINK } from './testing'

// Each test starts with an instance of its own: its memory never shrinks, so what an earlier one
// used and gave back would hide what this one uses.
let importer: Importer
let loadImport: typeof import('./index').loadImport
let raw: typeof import('../pkg/import.js')
beforeEach(async () => {
  vi.resetModules()
  ;({ loadImport } = await import('./index'))
  raw = await import('../pkg/import.js')
  importer = await loadImport()
})

const encoder = new TextEncoder()
const bytes = (text: string) => encoder.encode(text)

/** With an `é` and a space at the end. */
const PASSWORD = bytes('Caf\u00E9 au lait ')

/** What a call throws. */
function thrown(run: () => unknown): Error {
  try {
    run()
  }
  catch (error) {
    return error as Error
  }
  throw new Error('it did not fail')
}

/** What is behind an error, as far as a client can know. */
function codeOf(run: () => unknown): unknown {
  try {
    run()
  }
  catch (error) {
    return (error as ImportError).code ?? error
  }
  return undefined
}

/** The memory of the instance that is there. */
function memory() {
  return Buffer.from(raw.initSync({
    module: new Uint8Array(),
  }).memory.buffer)
}

describe('readText', () => {
  it('reads setup links', () => {
    const link = 'otpauth://totp/Ti%E1%BB%87m:minh?secret=GEZDGNBV&algorithm=SHA512&digits=8&period=60'
    expect(importer.readText(bytes(`${LINK}\n${link}`))).toEqual({
      entries: [
        {
          name: bytes('Northwind'),
          account: bytes('alex'),
          notes: null,
          websites: [],
          secret: bytes('12345'),
          algorithm: 'sha1',
          digits: 6,
          period: 30,
        },
        {
          name: bytes('Tiệm'),
          account: bytes('minh'),
          notes: null,
          websites: [],
          secret: bytes('12345'),
          algorithm: 'sha512',
          digits: 8,
          period: 60,
        },
      ],
      refused: [],
      part: null,
    })
  })

  it('names what it refuses, and why', () => {
    const lines = [
      'otpauth://hotp/Shop?secret=GEZDGNBV',
      'otpauth://totp/Shop?secret=blz-GEZDGNBV',
      'otpauth://totp/Shop?secret=stm-GEZDGNBV',
      'otpauth://totp/Shop?secret=GEZDGNBV&algorithm=MD5',
      'otpauth://totp/Shop?secret=GEZDGNBV&digits=5',
      'otpauth://totp/Shop?secret=GEZDGNBV&period=0',
      'otpauth://totp/Shop',
      'otpauth://yandex/Shop?secret=GEZDGNBV',
      `otpauth://totp/Shop?secret=${'A'.repeat(208)}`,
      'something else',
    ]
    const { entries, refused } = importer.readText(bytes(lines.join('\n')))
    expect(entries).toMatchObject([
      { digits: 8 },
    ])
    const name = bytes('Shop')
    expect(refused).toEqual([
      { position: 1, name, reason: 'counter' },
      { position: 3, name, reason: 'steam' },
      { position: 4, name, reason: 'algorithm' },
      { position: 5, name, reason: 'digits' },
      { position: 6, name, reason: 'period' },
      { position: 7, name, reason: 'secret' },
      { position: 8, name, reason: 'unknownType' },
      { position: 9, name, reason: 'tooLong' },
      { position: 10, name: null, reason: 'unreadable' },
    ])
  })

  it('reads one part of a Google Authenticator export', () => {
    // One account, version 1, the second of three parts, and the id -2.
    const account = '0a19 0a053132333435 1204616c6578 1a0453686f70 2001 2801 3002'
    const rest = '1001 1803 2001 28feffffffffffffffff01'
    const data = Uint8Array.fromHex(`${account}${rest}`.replaceAll(' ', '')).toBase64()
    const link = `otpauth-migration://offline?data=${encodeURIComponent(data)}`
    expect(importer.readText(bytes(link))).toMatchObject({
      entries: [
        {
          name: bytes('Shop'),
          account: bytes('alex'),
          secret: bytes('12345'),
        },
      ],
      part: { export: -2, index: 1, count: 3 },
    })
  })
})

describe('readFile', () => {
  it('reads a 2FAS backup', () => {
    const plain = importer.readFile(file('twofas-schema-4.2fas'), null)
    expect(plain.entries.length).toBeGreaterThan(1)
    expect(importer.readFile(file('twofas-android-password.2fas'), PASSWORD)).toEqual(plain)
  })

  it('reads an authenticator.cc backup', () => {
    const plain = importer.readFile(file('authenticator-8.0.2.json'), null)
    expect(plain.entries.flatMap(({ websites }) => websites).length).toBeGreaterThan(0)
    expect(importer.readFile(file('authenticator-8.0.2-password.json'), PASSWORD)).toEqual(plain)
    expect(importer.readFile(file('authenticator-8.0.2.txt'), null).entries).toHaveLength(2)
  })

  it('reads the same ES256 key in our own export and both kinds of Bitwarden JSON', () => {
    const own = importer.readFile(file('y3p-passkey.json'), null)
    const plain = importer.readFile(file('bitwarden-passkey.json'), null)
    expect(importer.readFile(file('bitwarden-passkey-password.json'), bytes('invented'))).toEqual(plain)
    const key = own.entries[0]!.extra!.passkey
    expect(key).toEqual({
      credentialId: Uint8Array.of(0, 255, 254),
      privateKey: Uint8Array.from({ length: 32 }, (_, at) => at + 1),
      prfSecret: new Uint8Array(32).fill(7),
      countsByTime: false,
      rpId: bytes('forum.example'),
      userHandle: Uint8Array.of(0, 255, 254),
      userName: bytes('alex'),
      displayName: bytes('Alex'),
      createdMs: 1709251198123n,
    })
    expect(plain.entries[0]!.extra!.passkey).toEqual({
      ...key,
      credentialId: Uint8Array.fromHex('000102030405460788090a0b0c0d0e0f'),
      prfSecret: null,
      countsByTime: true,
    })
  })

  it('reads an export of Bitwarden', () => {
    const plain = importer.readFile(file('bitwarden.json'), null)
    expect(importer.readFile(file('bitwarden-password.json'), PASSWORD)).toEqual(plain)
    expect(importer.readFile(file('bitwarden-password-argon2.json'), PASSWORD)).toEqual(plain)
    expect(plain.unread).toEqual([
      bytes('folders'),
    ])
    expect(plain.entries[0]!.extra).toEqual({
      passkey: null,
      recoveryCodes: [],
      subdomains: [
        false,
        true,
        false,
        false,
        false,
        false,
      ],
      look: null,
      expiresOn: null,
      inTrash: false,
      archived: false,
      earlier: [
        {
          password: bytes('the one before'),
        },
        {
          password: bytes('the oldest'),
        },
      ],
      leftOut: 0,
      lacks: ['websiteRules', 'passkeys', 'fields'],
    })
    expect(plain.refused.map(({ reason }) => reason)).toEqual([
      'steam',
      'passkey',
      'noPassword',
      'note',
      'card',
      'identity',
      'sshKey',
      'document',
    ])
    expect(importer.readFile(file('bitwarden.csv'), null).entries).toHaveLength(5)
  })

  it('takes a password exactly as it is', () => {
    for (const name of [
      'twofas-android-password.2fas',
      'authenticator-8.0.2-password.json',
      'bitwarden-password.json',
      'bitwarden-password-argon2.json',
    ]) {
      for (const password of [
        PASSWORD.subarray(0, -1),
        bytes('Cafe\u0301 au lait '),
        new Uint8Array(),
        new Uint8Array([0xFF]),
      ])
        expect(codeOf(() => importer.readFile(file(name), password))).toBe('WrongPassword')
    }
  })
})

describe('readPicture', () => {
  const { rgba, width, height } = draw()

  it('reads what is on a page and before a camera', () => {
    expect(importer.readPicture(rgba, width, height, 'page')).toEqual([
      bytes(LINK),
    ])
    expect(importer.readPicture(rgba, width, height, 'camera')).toEqual([
      bytes(LINK),
    ])
    // Only on a page.
    const inverted = rgba.map((value, at) => at % 4 === 3
      ? value
      : 255 - value)
    expect(importer.readPicture(inverted, width, height, 'page')).toHaveLength(1)
    expect(importer.readPicture(inverted, width, height, 'camera')).toEqual([])
  })

  it.each([
    ['blue on yellow', '00008cff', 'fff078ff'],
    ['red on green', 'c80000ff', '00c800ff'],
    ['light on dark', 'f0f0f0ff', '141e3cff'],
    ['black on nothing', '000000ff', '00000000'],
    ['half black on nothing', '00000080', 'ff000000'],
  ])('reads a code that is %s', (_, dark, light) => {
    const { rgba } = draw(dark, light)
    expect(importer.readPicture(rgba, width, height, 'page')).toEqual([
      bytes(LINK),
    ])
  })

  it('gives an empty list if there is no code', () => {
    expect(importer.readPicture(new Uint8ClampedArray(400), 10, 10, 'page')).toEqual([])
    expect(importer.readPicture(new Uint8ClampedArray(), 0, 0, 'camera')).toEqual([])
  })

  it('refuses a size that does not fit', () => {
    const read = (length: number, width: number, height: number) =>
      codeOf(() => importer.readPicture(new Uint8ClampedArray(length), width, height, 'page'))
    expect(read(400, 10, 11)).toBe('TooLarge')
    expect(read(400, 9, 10)).toBe('TooLarge')
    expect(read(399, 10, 10)).toBe('TooLarge')
    expect(read(7681 * 4, 7681, 1)).toBe('TooLarge')
    // The product does not fit into 32 bits.
    expect(read(0, 2 ** 31, 2)).toBe('TooLarge')
    expect(read(0, 2 ** 16, 2 ** 16)).toBe('TooLarge')
  })
})

describe('readFrame', () => {
  const { rgba, width, height } = draw()
  const stride = width + 13
  /** What stands between the rows is no part of the picture. */
  const frame = new Uint8Array(stride * height - 13).map((_, at) =>
    at % stride < width
      ? rgba[(Math.floor(at / stride) * width + at % stride) * 4]!
      : at * 97)

  it('reads the brightness of a frame', () => {
    expect(importer.readFrame(frame, width, height, stride)).toEqual([
      bytes(LINK),
    ])
    // A buffer can be longer than its plane.
    const longer = new Uint8Array(frame.length * 2)
    longer.set(frame)
    expect(importer.readFrame(longer, width, height, stride)).toEqual([
      bytes(LINK),
    ])
    expect(importer.readFrame(new Uint8Array(100), 10, 10, 10)).toEqual([])
    expect(importer.readFrame(new Uint8Array(), 0, 0, 0)).toEqual([])
  })

  it('refuses a size that does not fit', () => {
    const read = (length: number, width: number, height: number, stride: number) =>
      codeOf(() => importer.readFrame(new Uint8Array(length), width, height, stride))
    expect(read(118, 10, 10, 12)).toBeUndefined()
    expect(read(117, 10, 10, 12)).toBe('TooLarge')
    expect(read(118, 10, 11, 12)).toBe('TooLarge')
    expect(read(118, 10, 10, 9)).toBe('TooLarge')
    expect(read(7681, 7681, 1, 7681)).toBe('TooLarge')
    // Where the last row starts does not fit into 32 bits.
    expect(read(118, 1, 3, 2 ** 31)).toBe('TooLarge')
  })
})

describe('errors', () => {
  it('have a code and nothing else', async () => {
    const { ImportError } = await import('./index')
    const error = thrown(() => importer.readText(bytes('crimson')))
    expect(error).toBeInstanceOf(ImportError)
    expect(error).toMatchObject({ name: 'ImportError', code: 'NotRecognised', message: 'NotRecognised' })
    expect(error).not.toHaveProperty('cause')
  })

  it('come from every reader', () => {
    const readText = (text: string) => codeOf(() => importer.readText(bytes(text)))
    const readFile = (text: string) => codeOf(() => importer.readFile(bytes(text), null))
    expect(codeOf(() => importer.readText(new Uint8Array([0xFF])))).toBe('NotRecognised')
    expect(readText('2G008-20C20-A1G71-04GM2-RC1M7-0ZRRW')).toBe('RecoveryKit')
    expect(readFile('{}')).toBe('NotRecognised')
    expect(readFile('{')).toBe('Damaged')
    expect(readFile('{"schemaVersion":5,"services":[]}')).toBe('NeedsNewerVersion')
    expect(codeOf(() => importer.readFile(file('twofas-android-password.2fas'), null))).toBe('NeedsPassword')
    expect(codeOf(() => importer.readFile(file('bitwarden-account.json'), PASSWORD))).toBe('OnlyForAccount')
  })

  it('refuse what has another type', () => {
    const rgba = new Uint8ClampedArray(16)
    const grey = new Uint8Array(4)
    for (const run of [
      () => importer.readText(LINK as never),
      () => importer.readFile([1, 2] as never, null),
      () => importer.readFile(grey, 'password' as never),
      () => importer.readFile(grey, undefined as never),
      () => importer.readPicture(grey as never, 1, 1, 'page'),
      () => importer.readPicture(rgba, 2, 2, 'photo' as never),
      () => importer.readPicture(rgba, 2 + 2 ** 32, 2, 'page'),
      () => importer.readPicture(rgba, 2, -1, 'page'),
      () => importer.readFrame(grey, 2, 1.5, 2),
      () => importer.readFrame(grey, 2, 2, Number.NaN),
    ])
      expect(run, String(run)).toThrow(TypeError)
    // None of them reached the module.
    expect(importer.readText(bytes(LINK)).entries).toHaveLength(1)
  })
})

describe('memory of the module', () => {
  it('takes nothing that is too large', () => {
    const before = memory().length
    const large = new Uint8Array(256 * 1024 * 1024)
    for (const run of [
      () => importer.readText(large),
      () => importer.readFile(large, null),
      () => importer.readPicture(new Uint8ClampedArray(large.buffer), 8192, 8192, 'page'),
      () => importer.readFrame(large, 16384, 16384, 16384),
    ])
      expect(codeOf(run), String(run)).toBe('TooLarge')
    expect(memory().length - before).toBeLessThan(1024 * 1024)
  })

  it('does not keep passwords and links', () => {
    const link = 'otpauth://totp/turquoise-shop:magpie-account?secret=MRSWCZTTORUWGYLM'
    const { entries: [item] } = importer.readText(bytes(link))
    const password = 'violet-umbrella-stand'
    for (const name of ['twofas-android-password.2fas', 'authenticator-8.0.2-password.json', 'bitwarden-password-argon2.json'])
      expect(codeOf(() => importer.readFile(file(name), bytes(password)))).toBe('WrongPassword')
    const all = memory()
    for (const secret of [
      password,
      'turquoise-shop',
      'magpie-account',
      'MRSWCZTTORUWGYLM',
      (item as CodeItem).secret,
    ])
      expect(all.includes(secret), String(secret)).toBe(false)
  })
})

describe('a module that stopped', () => {
  /** An array that says something else about its length each time. */
  function broken(length: () => number): Uint8Array {
    return Object.defineProperty(new Uint8Array(8), 'length', { get: length })
  }

  it('says so, wipes its memory, and is replaced', async () => {
    const isWiped = () => memory().every(byte => byte === 0)
    expect(isWiped()).toBe(false)
    // Rust copies nothing if the length changes meanwhile: this is a real panic.
    let length = 8
    const error = thrown(() => importer.readText(broken(() => length--)))
    expect(error).toMatchObject({
      code: 'ImportStopped',
      cause: expect.any(WebAssembly.RuntimeError),
    })
    expect(isWiped()).toBe(true)
    expect(codeOf(() => importer.readText(bytes(LINK)))).toBe('ImportStopped')

    for (const fresh of await Promise.all([
      loadImport(),
      loadImport(),
    ]))
      expect(fresh.readText(bytes(LINK)).entries).toHaveLength(1)
    // It is not the old one that works again.
    expect(codeOf(() => importer.readText(bytes(LINK)))).toBe('ImportStopped')
  })

  it('also stops after an error of JavaScript in the middle of a call', async () => {
    const error = thrown(() => importer.readText(broken(() => {
      throw new Error('crimson')
    })))
    expect(error).toMatchObject({ code: 'ImportStopped', message: 'ImportStopped' })
    expect(error.cause).toBeUndefined()
    expect((await loadImport()).readText(bytes(LINK)).entries).toHaveLength(1)
  })
})

describe('loadImport', () => {
  beforeEach(() => {
    vi.resetModules()
  })
  afterEach(() => {
    vi.restoreAllMocks()
  })

  it('takes a module that is compiled already', async () => {
    const instantiate = vi.spyOn(WebAssembly, 'instantiate')
    const module = new WebAssembly.Module(readFileSync(new URL('../pkg/import_bg.wasm', import.meta.url)))
    const { loadImport } = await import('./index')
    expect((await loadImport(module)).readText(bytes(LINK)).entries).toHaveLength(1)
    expect(instantiate).toHaveBeenCalledExactlyOnceWith(module, expect.anything())
  })

  it('can be tried again after an error', async () => {
    vi.spyOn(WebAssembly, 'instantiate').mockRejectedValueOnce(new Error('no memory'))
    const { loadImport } = await import('./index')
    await expect(loadImport()).rejects.toThrow('no memory')
    expect((await loadImport()).readText(bytes(LINK)).entries).toHaveLength(1)
  })
})
