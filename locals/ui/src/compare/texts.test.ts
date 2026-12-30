import { expect, it } from 'vitest'
import { differences } from '../../dev/vaults-data'
import { valueOf } from './texts'

const { there } = differences[0]!
const entry = {
  ...there,
  account: null,
  hue: 210,
  expiresOn: 20_454,
  websites: [
    { address: 'https://github.com', subdomains: true },
    { address: 'http://localhost:8080', subdomains: false },
  ],
}

it.each([
  [
    { field: 'name' },
    'GitHub',
  ],
  [
    { field: 'account' },
    null,
  ],
  [
    { field: 'hue' },
    'Close to teal',
  ],
  [
    { field: 'expiresOn' },
    '1 January 2026',
  ],
  [
    { field: 'website', address: 'https://github.com' },
    'github.com and subdomains',
  ],
  [
    { field: 'website', address: 'http://localhost:8080' },
    'http://localhost:8080',
  ],
  [
    { field: 'website', address: 'https://gitlab.com' },
    null,
  ],
] as const)('shows %j as %s', (field, text) => {
  expect(valueOf(entry, field)).toBe(text)
})
