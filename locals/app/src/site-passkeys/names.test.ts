import { expect, it } from 'vitest'
import { registered } from './names'

it('finds the part that somebody has registered', () => {
  const suffixes = [
    'com',
    'uk',
    'co.uk',
    'github.io',
    'io',
    'localhost',
  ]
  const domain = (host: string) => registered(host, name => suffixes.includes(name))
  expect([
    'example.com',
    'login.example.com',
    'a.b.example.co.uk',
    'alex.github.io',
    'localhost',
    'github.io',
  ].map(domain)).toEqual([
    'example.com',
    'example.com',
    'example.co.uk',
    'alex.github.io',
    '',
    '',
  ])
})
