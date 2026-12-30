import { words } from './words'

/** Without `l`, `I`, `O`, `0` and `1`, which look like others. */
export const kinds = {
  lower: 'abcdefghijkmnopqrstuvwxyz',
  upper: 'ABCDEFGHJKLMNPQRSTUVWXYZ',
  digits: '23456789',
  symbols: '!#$%&*+-=?@_',
}

export type GeneratorOptions
  = | { kind: 'characters', length: number, lower: boolean, upper: boolean, digits: boolean, symbols: boolean }
    | { kind: 'words', count: number }

/**
 * Makes a password. `random` gives a whole number from 0 to `limit` - 1, each equally likely.
 * `length` is at least the number of chosen kinds, and one kind is chosen: a `RangeError` otherwise.
 */
export function generate(options: GeneratorOptions, random: (limit: number) => number): string {
  if (options.kind === 'words')
    return Array.from({ length: options.count }, () => words[random(words.length)]!).join('-')

  const chosen = (['lower', 'upper', 'digits', 'symbols'] as const)
    .filter(kind => options[kind])
    .map(kind => kinds[kind])
  if (!chosen.length || options.length < chosen.length)
    throw new RangeError('No kind of character is chosen, or there are more of them than characters')

  const draw = (characters: string) => characters[random(characters.length)]!
  const all = chosen.join('')
  // One of each kind, and the rest from all of them
  const drawn = Array.from({ length: options.length }, (_, i) => draw(chosen[i] ?? all))
  // In any order, so that nobody knows where those are
  for (let i = drawn.length - 1; i > 0; i--) {
    const other = random(i + 1)
    ;[drawn[i], drawn[other]] = [drawn[other]!, drawn[i]!]
  }
  return drawn.join('')
}
