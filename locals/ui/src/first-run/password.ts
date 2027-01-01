import { generate } from '../generator/generate'
import { randomBelow } from '../generator/random'

const WORD = /^[\p{L}\p{M}]{3,}$/u

/**
 * For a new password the app wants 8 characters, more than the core, and warns of `weak` ones. `common` gets the text
 * in lower case.
 * Characters are counted as in spec/codes.md, section 1.
 */
export function passwordStrength(password: string, common: (text: string) => boolean): 'refused' | 'weak' | 'fine' {
  const text = password.normalize('NFKC')
  const length = [...text].length
  if (length < 8)
    return 'refused'
  const words = text.split(/[ \-.,_]/).filter(part => WORD.test(part))
  return words.length < 4 && (length < 10 || common(text.toLowerCase()))
    ? 'weak'
    : 'fine'
}

/** About 64 bits: far more than anybody can guess from a stolen file. */
export function suggestPassword(): string {
  return generate({ kind: 'words', count: 5 }, randomBelow)
}
