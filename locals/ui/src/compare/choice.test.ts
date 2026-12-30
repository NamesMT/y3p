import type { DifferenceView } from '../model'
import { expect, it } from 'vitest'
import { ref } from 'vue'
import { differences } from '../../dev/vaults-data'
import { changeCount, crowded, picksOf } from './choice'

const byName = (name: string): DifferenceView => differences.find(({ there }) => there.name === name)!
const [github, cloudflare, mail, forum] = [
  byName('GitHub'),
  byName('Cloudflare'),
  byName('Mail'),
  byName('Forum'),
]

it('keeps everything at first', () => {
  const nothing = { values: {}, entries: [] }
  expect(picksOf(differences, nothing)).toEqual([])
  expect(changeCount(differences, nothing)).toBe(0)
})

it('takes values, and whole entries only where there is none', () => {
  const choice = {
    values: {
      [github.id]: ['password'],
    },
    entries: [mail.id, forum.id],
  }
  expect(picksOf(differences, choice)).toEqual([
    {
      id: github.id,
      keys: ['password'],
    },
    { id: mail.id, keys: null },
    { id: forum.id, keys: null },
  ])
  expect(changeCount(differences, choice)).toBe(3)
})

it('gives picks that can be sent to a worker', () => {
  const choice = ref({
    values: {
      [github.id]: ['password'],
    },
    entries: [cloudflare.id],
  })
  const picks = picksOf(differences, choice.value)
  expect(structuredClone(picks)).toEqual(picks)
})

it('takes values of an entry in the trash only together with the entry', () => {
  const values = {
    [cloudflare.id]: ['notes'],
  }
  expect(picksOf(differences, { values, entries: [] })).toEqual([])
  const choice = {
    values,
    entries: [cloudflare.id],
  }
  expect(picksOf(differences, choice)).toEqual([
    {
      id: cloudflare.id,
      keys: ['notes'],
    },
  ])
  // It leaves the trash, and its note is another one.
  expect(changeCount(differences, choice)).toBe(2)
  expect(picksOf(differences, {
    values: {},
    entries: [cloudflare.id],
  })).toEqual([
    { id: cloudflare.id, keys: [] },
  ])
})

it('finds the entries with more versions of one secret than can come back at once', () => {
  const fields = Array.from({ length: 12 }, (_, i) => ({ ...github.fields[0]!, key: `password ${i}` }))
  const many = [
    { ...github, fields },
  ]
  const chosen = (count: number) => ({
    values: {
      [github.id]: fields.slice(0, count).map(({ key }) => key),
    },
    entries: [],
  })
  expect(crowded(many, chosen(9))).toEqual([])
  // The one in use is perhaps written once more.
  expect(crowded(many, chosen(10))).toEqual(many)
})
