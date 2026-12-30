// The Public Suffix List as the extension uses it. `src/fill/public-suffixes.txt` is the list itself,
// unchanged. To get a newer one, in `locals/app`:
// curl --fail --output src/fill/public-suffixes.txt https://publicsuffix.org/list/public_suffix_list.dat

const SOURCE = 'https://publicsuffix.org/list/public_suffix_list.dat'

/** A name in punycode, with `*.` or `!` in front as in the list. */
const RULE = /^(?:\*\.|!)?(?:[a-z0-9-]+\.)*[a-z0-9-]+$/

/** The rules of the list, one in a line and in punycode, after a line that says where they are from. */
export function publicSuffixRules(list) {
  // A part of the list would be worse than none: names of others would look like ordinary ones.
  for (const mark of [
    'BEGIN ICANN',
    'END ICANN',
    'BEGIN PRIVATE',
    'END PRIVATE',
  ]) {
    if (!list.includes(`// ===${mark} DOMAINS===`))
      throw new Error(`The Public Suffix List has no "${mark}"`)
  }
  const version = list.match(/^\/\/ VERSION: (\S+)$/m)?.[1]
  if (!version)
    throw new Error('The Public Suffix List has no version')

  const rules = list
    .split('\n')
    .map(line => line.trim())
    .filter(line => line && !line.startsWith('//'))
    .map(inPunycode)
  return [
    `// Made from the Public Suffix List ${version}, ${SOURCE}, under https://mozilla.org/MPL/2.0/`,
    ...rules,
  ].join('\n')
}

function inPunycode(rule) {
  const [, mark, name] = rule.match(/^(\*\.|!)?(.*)$/)
  const host = URL.parse(`https://${name}`)?.hostname
  const written = `${mark ?? ''}${host}`
  // `URL.parse` leaves out some of what is no name.
  if (!/^[\p{L}\p{M}\p{N}.-]+$/u.test(name) || !host || !RULE.test(written))
    throw new Error(`The Public Suffix List has a rule that y3p does not know: ${rule}`)
  return written
}
