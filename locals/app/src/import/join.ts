import type { FormChanges, FoundCode, ReadProblem } from '@local/ui'
import type { Found, Item, Refused } from '@y3p/import'
import type { Problem, Read } from './reader'
import { toNewEntry } from '@y3p/import'
import { wipe } from '../vault/protocol'
import { placesOf } from './parts'

// What was read, on its way to the screens.

/**
 * One file, read with two passwords. Each entry keeps its place, and what the first password opened stays the
 * same object. One that cannot be imported gets its real reason from the password that opens it. `null` if the
 * file is not the same any more. What is not used of the second is wiped.
 */
export function joinPasswords(first: Found, second: Found): Found | null {
  const others = placesOf(second)
  const places = placesOf(first)
  if (places.length !== others.length) {
    wipe(second)
    return null
  }
  const entries: Item[] = []
  const refused: Refused[] = []
  places.forEach((place, at) => {
    const other = others[at]!
    if (!('reason' in place)) {
      entries.push(place)
      wipe(other)
    }
    else if ('reason' in other) {
      refused.push(place.reason === 'unreadable'
        ? other
        : place)
    }
    else {
      entries.push(other)
    }
  })
  return { entries, refused, part: null }
}

const LETTERS = 'ABCDEFGHIJKLMNOPQRSTUVWXYZ234567'

/** As a setup key is written, which is what a form holds. */
export function toBase32(bytes: Uint8Array): string {
  let text = ''
  let value = 0
  let bits = 0
  for (const byte of bytes) {
    value = value << 8 | byte
    bits += 8
    while (bits >= 5) {
      bits -= 5
      text += LETTERS[value >> bits & 31]
    }
    value &= (1 << bits) - 1
  }
  return bits
    ? text + LETTERS[value << 5 - bits & 31]
    : text
}

/** For the form of one scanned code. `null` if that would leave something out without a word. */
export function changesOf(item: Item): FormChanges | null {
  const { entry: { edits }, leftOut } = toNewEntry(item)
  if (leftOut.length || item.notes || !('secret' in item))
    return null
  const { algorithm, digits, period } = item
  const changes: FormChanges & { name: string, websites: NonNullable<FormChanges['websites']> } = {
    name: '',
    account: '',
    secret: toBase32(item.secret),
    algorithm,
    digits,
    period,
    websites: [],
  }
  for (const edit of edits) {
    if (edit.type === 'name')
      changes.name = edit.value
    else if (edit.type === 'account')
      changes.account = edit.value ?? ''
    else if (edit.type === 'addWebsite')
      changes.websites.push({ address: edit.address, subdomains: edit.subdomains })
  }
  return changes
}

/** What the user hears. The two about passwords have a page of their own. */
export function readProblem(problem: Problem, from: 'picture' | 'link' | 'file'): ReadProblem {
  switch (problem) {
    case 'NotRecognised':
      return ({
        picture: 'notPicture',
        link: 'notLink',
        file: 'notBackup',
      } as const)[from]
    case 'RecoveryKit':
      return 'kit'
    case 'NeedsNewerVersion':
      return 'newer'
    case 'OnlyForAccount':
      return 'onlyForAccount'
    case 'TooLarge':
      return 'tooLarge'
    case 'Damaged':
      return 'damaged'
    case 'TimeOver':
      return 'slow'
    default:
      return 'failed'
  }
}

/** Why the codes of a picture gave nothing. */
export function codesProblem(codes: readonly Read[]): ReadProblem {
  const problems = codes.flatMap(code => 'problem' in code
    ? code.problem
    : [])
  if (problems.includes('RecoveryKit'))
    return 'kit'
  return problems.length
    ? 'notSetup'
    : 'nothing'
}

/**
 * All codes of a picture: first those that can be imported, in their order, and then the others. Beside another
 * code, only the user knows whether the one that can be imported is the right one.
 */
export function codesToPick(codes: readonly Read[]): FoundCode[] {
  const textOf = (bytes: Uint8Array) => new TextDecoder().decode(bytes)
  const none = { name: '', account: null, part: null }
  const found = codes.flatMap(code => 'found' in code
    ? code.found
    : [])
  return [
    ...found.flatMap(({ entries }) => entries).map(({ name, account }) => ({
      ...none,
      name: textOf(name),
      account: account && textOf(account),
      problem: null,
    })),
    ...found.flatMap(({ refused }) => refused).map(({ name }) => ({
      ...none,
      name: name
        ? textOf(name)
        : '',
      problem: 'unsupported' as const,
    })),
    ...codes.filter(code => 'problem' in code).map(code => ({
      ...none,
      problem: codesProblem([code]),
    })),
  ]
}
