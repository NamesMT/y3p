import type { Website } from './index'
import { describe, expect, it } from 'vitest'
import { coversRpId, coversWebsite, websiteAddress } from './index'

describe('websiteAddress', () => {
  it.each([
    ['GitHub.com', 'https://github.com'],
    [' github.com ', 'https://github.com'],
    ['https://github.com/login?x=1', 'https://github.com'],
    ['https://github.com:443', 'https://github.com'],
    ['https://a.example:8443/', 'https://a.example:8443'],
    ['a.example:8443', 'https://a.example:8443'],
    ['bücher.example', 'https://xn--bcher-kva.example'],
    ['https://user@x.example', 'https://x.example'],
    ['https://[2001:DB8:0::1]:8443', 'https://[2001:db8::1]:8443'],
    ['router', 'https://router'],
    // One final dot goes, and only one.
    ['https://github.com.', 'https://github.com'],
    ['https://github.com.:8443/login', 'https://github.com:8443'],
    ['https://github.com..', null],
    ['https://.', null],
    // Only this computer may use `http`.
    ['http://localhost:3000', 'http://localhost:3000'],
    ['localhost:3000', 'http://localhost:3000'],
    ['LocalHost.', 'http://localhost'],
    ['localhost:80', 'http://localhost'],
    ['localhost:443', 'http://localhost:443'],
    ['127.0.0.1:3000/app', 'http://127.0.0.1:3000'],
    ['https://localhost', 'https://localhost'],
    ['http://github.com', null],
    ['http://localhost.example', null],
    ['http://app.localhost', null],
    ['http://127.0.0.2', null],
    ['http://[::1]', null],
    // Not a website
    ['', null],
    ['https://', null],
    ['two words', null],
    ['ftp://x.example', null],
    ['javascript:alert(1)', null],
    ['javascript://x.example/%0Aalert(1)', null],
    ['blob:https://x.example/1', null],
    ['chrome-extension://abcdefghijklmnop', null],
    ['about:blank', null],
  ])('%j gives %j', (text, address) => {
    expect(websiteAddress(text)).toBe(address)
    // The written form stays as it is.
    if (address !== null) {
      expect(websiteAddress(address)).toBe(address)
    }
  })
})

describe('coversWebsite', () => {
  const suffixes = [
    'com',
    'example',
    'github.io',
    'xn--p1ai',
    'app.render.example',
  ]
  const isPublicSuffix = (host: string): boolean => suffixes.includes(host)
  const exact = (address: string): Website => ({ address, subdomains: false })
  const withSubdomains = (address: string): Website => ({ address, subdomains: true })

  it.each<[Website, string, boolean]>([
    [
      exact('https://github.com'),
      'https://github.com',
      true,
    ],
    [
      exact('https://github.com'),
      'https://login.github.com',
      false,
    ],
    [
      exact('https://github.com'),
      'https://github.com:8443',
      false,
    ],
    [
      exact('https://github.com'),
      'http://github.com',
      false,
    ],
    [
      exact('https://a.example:8443'),
      'https://a.example:8443',
      true,
    ],
    [
      exact('http://localhost:3000'),
      'http://localhost:3000',
      true,
    ],
    [
      exact('http://localhost:3000'),
      'http://localhost:3001',
      false,
    ],
    [
      exact('http://localhost'),
      'https://localhost',
      false,
    ],

    [
      withSubdomains('https://github.com'),
      'https://github.com',
      true,
    ],
    [
      withSubdomains('https://github.com'),
      'https://login.github.com',
      true,
    ],
    [
      withSubdomains('https://github.com'),
      'https://a.b.github.com',
      true,
    ],
    [
      withSubdomains('https://github.com'),
      'https://evilgithub.com',
      false,
    ],
    [
      withSubdomains('https://github.com'),
      'https://github.com.evil.example',
      false,
    ],
    [
      withSubdomains('https://github.com'),
      'https://login.github.com:8443',
      false,
    ],
    [
      withSubdomains('https://github.com'),
      'http://login.github.com',
      false,
    ],
    [
      withSubdomains('https://login.github.com'),
      'https://github.com',
      false,
    ],
    [
      withSubdomains('https://a.example:8443'),
      'https://b.a.example:8443',
      true,
    ],
    [
      withSubdomains('https://a.example:8443'),
      'https://b.a.example',
      false,
    ],

    // Hosts whose subdomains belong to others, or that have none
    [
      withSubdomains('https://github.io'),
      'https://github.io',
      true,
    ],
    [
      withSubdomains('https://github.io'),
      'https://someone.github.io',
      false,
    ],
    [
      withSubdomains('https://someone.github.io'),
      'https://a.someone.github.io',
      true,
    ],
    [
      withSubdomains('https://render.example'),
      'https://dashboard.render.example',
      true,
    ],
    [
      withSubdomains('https://render.example'),
      'https://someone.app.render.example',
      false,
    ],
    [
      withSubdomains('https://render.example'),
      'https://app.render.example',
      false,
    ],
    [
      withSubdomains('https://router'),
      'https://router',
      true,
    ],
    [
      withSubdomains('https://router'),
      'https://a.router',
      false,
    ],
    [
      withSubdomains('http://127.0.0.1'),
      'http://127.0.0.1',
      true,
    ],
    [
      withSubdomains('http://127.0.0.1'),
      'http://1.127.0.0.1',
      false,
    ],
    [
      withSubdomains('https://[::1]'),
      'https://[::1]',
      true,
    ],
    [
      withSubdomains('http://localhost'),
      'http://localhost',
      true,
    ],
    [
      withSubdomains('http://localhost'),
      'http://app.localhost',
      false,
    ],
    [
      withSubdomains('https://localhost'),
      'https://app.localhost',
      false,
    ],

    // Not in the written form
    [
      withSubdomains('https://github.com/'),
      'https://github.com',
      false,
    ],
    [
      withSubdomains('https://github.com/'),
      'https://github.com/',
      false,
    ],
    [
      withSubdomains('github.com'),
      'https://github.com',
      false,
    ],
    [
      withSubdomains('https://GitHub.com'),
      'https://github.com',
      false,
    ],
    [
      withSubdomains('https://github.com:443'),
      'https://github.com',
      false,
    ],
    [
      withSubdomains('https://github.com.'),
      'https://github.com.',
      false,
    ],
    [
      withSubdomains('https://github.com'),
      'https://github.com.',
      false,
    ],
    [
      withSubdomains('https://github.com'),
      'https://login.github.com.',
      false,
    ],
    [
      exact('http://github.com'),
      'http://github.com',
      false,
    ],
    [
      exact('null'),
      'null',
      false,
    ],
    [
      exact(''),
      '',
      false,
    ],
    [
      exact('https://github.com'),
      'null',
      false,
    ],
  ])('%j and %s: %s', (website, origin, covered) => {
    expect(coversWebsite(website, origin, isPublicSuffix)).toBe(covered)
  })

  it('asks about the host in punycode', () => {
    const asked: string[] = []
    const website = withSubdomains('https://xn--p1ai.example')
    expect(coversWebsite(website, 'https://a.xn--p1ai.example', (host) => {
      asked.push(host)
      return false
    })).toBe(true)
    expect(asked).toEqual(['a.xn--p1ai.example', 'xn--p1ai.example'])
  })
})

describe('coversRpId', () => {
  const suffixes = [
    'com',
    'example',
    'github.io',
    'app.render.example',
  ]
  const isPublicSuffix = (host: string): boolean => suffixes.includes(host)

  it.each<[string, string, boolean]>([
    ['github.com', 'https://github.com', true],
    ['github.com', 'https://github.com:8443', true],
    ['github.com', 'https://a.login.github.com', true],
    ['login.github.com', 'https://github.com', false],
    ['github.com', 'https://evilgithub.com', false],
    ['github.com', 'https://github.com.evil.example', false],
    ['localhost', 'http://localhost:3000', true],
    ['localhost', 'https://app.localhost', false],
    ['router', 'https://router', true],
    ['router', 'https://a.router', false],
    // Hosts whose subdomains belong to others
    ['com', 'https://github.com', false],
    ['github.io', 'https://someone.github.io', false],
    ['someone.github.io', 'https://a.someone.github.io', true],
    ['render.example', 'https://someone.app.render.example', false],
    ['render.example', 'https://dashboard.render.example', true],
    // As the browser says, a page that is itself on the list has only its own host.
    ['github.io', 'https://github.io', true],
    // IP addresses
    ['127.0.0.1', 'http://127.0.0.1', false],
    ['10.0.0.1', 'https://10.0.0.1', false],
    ['0.0.1', 'https://10.0.0.1', false],
    ['[::1]', 'https://[::1]', false],
    // Not in the written form
    ['GitHub.com', 'https://github.com', false],
    ['github.com.', 'https://github.com', false],
    ['github.com:443', 'https://github.com', false],
    ['.com', 'https://github.com', false],
    ['', 'https://github.com', false],
    ['github.com', 'https://github.com/', false],
    ['github.com', 'http://github.com', false],
    ['github.com', 'null', false],
  ])('%j and %s: %s', (rpId, origin, covered) => {
    expect(coversRpId(rpId, origin, isPublicSuffix)).toBe(covered)
  })
})
