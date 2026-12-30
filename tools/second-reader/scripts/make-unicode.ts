// Makes src/unicode-18.ts from the data files of Unicode 18.0.0, and checks it with their own tests:
//
//   node scripts/make-unicode.ts <folder>
//
// The folder needs UnicodeData.txt, CompositionExclusions.txt and NormalizationTest.txt from
// https://www.unicode.org/Public/18.0.0/ucd/

import { readFileSync, writeFileSync } from 'node:fs'
import { join } from 'node:path'
import process from 'node:process'

const folder = process.argv[2]
if (folder === undefined)
  throw new Error('Usage: node scripts/make-unicode.ts <folder>')

/** The lines of a data file, without comments, split at `;`. */
function readData(name: string): string[][] {
  const text = readFileSync(join(folder!, name), 'utf8')
  if (name !== 'UnicodeData.txt' && !text.startsWith(`# ${name.replace('.txt', '-18.0.0.txt')}`))
    throw new Error(`${name} is not from Unicode 18.0.0`)
  return text.split('\n').map(line => line.replace(/#.*/, '').trim()).filter(line => line !== '').map(line => line.split(';'))
}

const parse = (codes: string): number[] => codes.trim().split(/\s+/).map(code => Number.parseInt(code, 16))
const show = (codes: number[]): string => codes.map(code => code.toString(16).toUpperCase()).join(',')

const classes = new Map<number, number>()
const canonical = new Map<number, number[]>()
const decompositions = new Map<number, number[]>()
for (const fields of readData('UnicodeData.txt')) {
  const code = Number.parseInt(fields[0]!, 16)
  if (fields[3] !== '0')
    classes.set(code, Number(fields[3]))
  if (fields[5] === '')
    continue
  const mapping = parse(fields[5]!.replace(/^<\w+>/, ''))
  decompositions.set(code, mapping)
  if (!fields[5]!.startsWith('<'))
    canonical.set(code, mapping)
}

const expand = (code: number): number[] => decompositions.get(code)?.flatMap(expand) ?? [code]

// Full composition exclusion of UAX #15: the listed ones, single code points, and what does not start with a starter.
const excluded = new Set(readData('CompositionExclusions.txt').map(fields => Number.parseInt(fields[0]!, 16)))
const compositions = [...canonical].filter(([code, mapping]) =>
  !excluded.has(code) && mapping.length === 2 && !classes.has(code) && !classes.has(mapping[0]!))

function table(name: string, comment: string, entries: string[]): string {
  const lines = ['']
  for (const entry of entries) {
    if (lines.at(-1)!.length + entry.length > 110)
      lines.push('')
    lines[lines.length - 1] += lines.at(-1) === ''
      ? entry
      : ` ${entry}`
  }
  return `\n/** ${comment} */\nexport const ${name} = \`\n${lines.join('\n')}\n\`\n`
}

const byCode = <T>(map: Iterable<[number, T]>): [number, T][] => [...map].sort(([a], [b]) => a - b)

const output = new URL('../src/unicode-18.ts', import.meta.url)
writeFileSync(output, [
  '// Made by scripts/make-unicode.ts from the data files of Unicode 18.0.0. Do not edit.\n',
  '// Copyright © 1991-2026 Unicode, Inc. The Unicode License V3 is in LICENSE-UNICODE, beside the folder src.\n',
  table('CLASSES', 'code=canonical combining class, where it is not 0. The class is decimal, all else hexadecimal.', byCode(classes).map(([code, value]) => `${show([code])}=${value}`)),
  table('DECOMPOSITIONS', 'code=full compatibility decomposition. Without Hangul syllables.', byCode(decompositions).map(([code]) => `${show([code])}=${show(expand(code))}`)),
  table('COMPOSITIONS', 'code=the two code points that compose to it. Without Hangul syllables.', byCode(compositions).map(([code, mapping]) => `${show([code])}=${show(mapping)}`)),
].join(''))

// The rule of NormalizationTest.txt: NFKC of all five columns is column 4, and what part 1 does not list stays.
const { nfkc } = await import('../src/nfkc.ts')
const listed = new Set<number>()
let lines = 0
for (const columns of readData('NormalizationTest.txt').filter(columns => columns.length > 5)) {
  const texts = columns.slice(0, 5).map(codes => String.fromCodePoint(...parse(codes)))
  if (texts.some(text => nfkc(text) !== texts[3]))
    throw new Error(`Wrong result for ${columns[0]}`)
  if (parse(columns[0]!).length === 1)
    listed.add(parse(columns[0]!)[0]!)
  lines += 1
}
for (let code = 0; code <= 0x10FFFF; code++) {
  const text = String.fromCodePoint(code)
  if (text.isWellFormed() && !listed.has(code) && nfkc(text) !== text)
    throw new Error(`${show([code])} changed`)
}
process.stdout.write(`${classes.size} classes, ${decompositions.size} decompositions, ${compositions.length} compositions. ${lines} lines of NormalizationTest.txt are right.\n`)
