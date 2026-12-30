import { expect, it } from 'vitest'
import { parse } from './message'

it('reads values, plurals, choices and tags, also inside of each other', () => {
  expect(parse('Plain, with “quotes” & more')).toEqual(['Plain, with “quotes” & more'])
  expect(parse('{number, plural, =0 {None} one {# of <b>{name}</b>} other {# more}}.')).toEqual([
    {
      type: 'plural',
      name: 'number',
      forms: {
        '=0': ['None'],
        'one': [
          { type: 'value', name: 'number' },
          ' of ',
          {
            type: 'tag',
            name: 'b',
            parts: [
              { type: 'value', name: 'name' },
            ],
          },
        ],
        'other': [
          { type: 'value', name: 'number' },
          ' more',
        ],
      },
    },
    '.',
  ])
  expect(parse('# is only a sign in {kind, select, a {#1} other {}}')).toEqual([
    '# is only a sign in ',
    {
      type: 'select',
      name: 'kind',
      forms: {
        a: ['#1'],
        other: [],
      },
    },
  ])
})

it.each([
  '{',
  '}',
  '{name',
  '{na me}',
  '{}',
  '{n, plural, one {a}}',
  '{n, plural, one {a} one {b} other {c}}',
  '{n, number}',
  '<b>open',
  '<b>a</i>',
  'a </b>',
  '1 < 2',
  '1 > 2',
])('refuses %j', text => expect(() => parse(text)).toThrow(SyntaxError))
