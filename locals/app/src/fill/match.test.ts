import { readFileSync } from 'node:fs'
import path from 'node:path'
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest'
import { publicSuffixRules } from '../../scripts/public-suffixes.mjs'

const list = readFileSync(path.join(import.meta.dirname, 'public-suffixes.txt'), 'utf8')
const rules = publicSuffixRules(list)

describe('publicSuffixRules', () => {
  it('keeps every rule, and says where they are from', () => {
    const [first, ...names] = rules.split('\n')
    expect(first).toMatch(/^\/\/ .*https:\/\/publicsuffix\.org\/list\/public_suffix_list\.dat.*MPL/)
    expect(names).toHaveLength(list.split('\n').filter(line => /^[^/\s]/.test(line)).length)
    expect(names).toEqual(expect.arrayContaining([
      'com',
      'co.uk',
      'github.io',
      '*.ck',
      '!www.ck',
      'xn--55qx5d.cn',
    ]))
  })

  it('refuses a list that is cut off or that it does not understand', () => {
    expect(() => publicSuffixRules(list.slice(0, list.length / 2))).toThrow('END ICANN')
    expect(() => publicSuffixRules(list.slice(0, -100))).toThrow('END PRIVATE')
    expect(() => publicSuffixRules(list.replace('// VERSION', '//'))).toThrow('version')
    for (const rule of [
      '*github.io',
      'a.*.github.io',
      'github.io // comment',
      'github.io\tx',
      'git<hub.io',
      'me@github.io',
    ])
      expect(() => publicSuffixRules(list.replace('\ngithub.io\n', `\n${rule}\n`)), rule).toThrow(rule)
  })
})

describe('with the list', () => {
  const read = vi.fn<(address: string) => Promise<Response>>()
  let match: typeof import('./match')
  beforeEach(async () => {
    vi.resetModules()
    vi.stubGlobal('fetch', read)
    read.mockReset().mockImplementation(async () => new Response(rules))
    match = await import('./match')
  })
  afterEach(() => vi.unstubAllGlobals())

  const entry = (address: string, subdomains = false) => ({
    websites: [
      { address, subdomains },
    ],
  })

  it.each<[string, boolean]>([
    ['com', true],
    ['co.uk', true],
    ['github.com', false],
    ['github.io', true],
    ['someone.github.io', false],
    ['xn--55qx5d.cn', true],
    ['example.xn--55qx5d.cn', false],

    // Rules with a star, and what they leave out
    ['ck', true],
    ['anything.ck', true],
    ['shop.anything.ck', false],
    ['www.ck', false],
    ['kobe.jp', true],
    ['city.kobe.jp', false],
    // No rule names it, but everybody has names directly below it.
    ['compute.amazonaws.com', true],

    // The list cannot tell.
    ['router', true],
    ['router.home-of-nobody', true],
    ['127.0.0.1', true],
    ['[::1]', true],
    ['', true],
  ])('says whether %s is a public suffix: %s', async (host, expected) => {
    expect((await match.publicSuffixes())(host)).toBe(expected)
  })

  it.each<[string, boolean]>([
    ['https://github.com', true],
    ['https://github.com:8443', true],
    ['https://xn--mnchen-3ya.de', true],
    ['https://github.io', false],
    ['https://co.uk', false],
    ['https://compute.amazonaws.com', false],
    ['https://127.0.0.1', false],
    ['http://127.0.0.1', false],
    ['http://localhost:3000', false],
    ['https://[::1]', false],
    ['https://router', false],
    // Not in the written form
    ['https://github.com/', false],
    ['http://github.com', false],
    ['github.com', false],
    ['', false],
  ])('says whether subdomains can be chosen for %s: %s', async (address, expected) => {
    expect(await match.canCoverSubdomains(address)).toBe(expected)
  })

  it.each([
    ['https://a.b.github.com', 'github.com'],
    ['https://github.com:8443', 'github.com'],
    ['https://shop.example.co.uk', 'example.co.uk'],
    ['https://a.someone.github.io', 'someone.github.io'],
    ['https://github.io', 'https://github.io'],
    ['https://127.0.0.1:8443', 'https://127.0.0.1:8443'],
    ['http://localhost:3000', 'http://localhost:3000'],
  ])('gives the site of %s: %s', async (origin, expected) => {
    expect(await match.siteOf(origin)).toBe(expected)
  })

  it('compares accounts as merging does', () => {
    expect(match.isSameAccount(' Alex@Example.com', 'alex@example.com ')).toBe(true)
    expect(match.isSameAccount('ａlex', 'alex')).toBe(true)
    expect(match.isSameAccount('ΑΛΕΞΗΣ', 'αλεξησ')).toBe(true)
    expect(match.isSameAccount('alex', 'alex2')).toBe(false)
  })

  it('finds the entries whose websites cover an origin', async () => {
    const entries = [
      entry('https://github.com'),
      entry('https://github.com', true),
      entry('https://com', true),
      entry('https://login.github.com'),
      { websites: [] },
      {
        websites: [
          { address: 'https://other.example', subdomains: false },
          { address: 'https://login.github.com', subdomains: false },
        ],
      },
    ]
    expect(await match.matching(entries, 'https://login.github.com')).toEqual([
      entries[1],
      entries[3],
      entries[5],
    ])
    expect(await match.matching(entries, 'https://github.com.evil.example')).toEqual([])
    expect(await match.matching(entries, 'null')).toEqual([])
  })

  it('gives nothing to a neighbour under a name that many share', async () => {
    expect(await match.matching([
      entry('https://github.io', true),
    ], 'https://someone.github.io')).toEqual([])
    expect(await match.matching([
      entry('https://amazonaws.com', true),
    ], 'https://bucket.s3.amazonaws.com')).toEqual([])
    expect(await match.matching([
      entry('https://amazonaws.com', true),
    ], 'https://x.eu-west-1.compute.amazonaws.com')).toEqual([])
    expect(await match.matching([
      entry('https://amazonaws.com', true),
    ], 'https://console.amazonaws.com')).toHaveLength(1)
  })

  it('reads the list only when it matters, and once', async () => {
    await match.matching([
      entry('https://github.com'),
      entry('https://github.com', true),
    ], 'https://github.com')
    await match.matching([
      entry('https://other.example', true),
    ], 'https://github.com')
    expect(read).not.toHaveBeenCalled()

    const entries = [
      entry('https://github.com', true),
    ]
    await Promise.all([
      match.matching(entries, 'https://a.github.com'),
      match.matching(entries, 'https://b.github.com'),
    ])
    await match.canCoverSubdomains('https://github.com')
    expect(read.mock.calls).toEqual([
      ['/public-suffixes.txt'],
    ])
  })

  it.each([
    [
      'cannot be read',
      async () => Promise.reject(new TypeError('Failed to fetch')),
    ],
    [
      'is not there',
      async () => new Response('', { status: 404 }),
    ],
    [
      'is empty',
      async () => new Response(''),
    ],
  ])('covers only exact addresses when the list %s, and reads it again the next time', async (_what, answer) => {
    read.mockImplementationOnce(answer)
    const entries = [
      entry('https://github.com', true),
    ]
    expect(await match.matching(entries, 'https://a.github.com')).toEqual([])
    expect(await match.matching(entries, 'https://a.github.com')).toEqual(entries)
  })
})
