#!/usr/bin/env node
/**
 * Writes `lib/src/ui/symbols.dart`: the symbols for the icons of entries, as `locals/ui/src/entry/symbols.ts` has them, from
 * the pictures of Lucide. Run it after a change there, and after an update of Lucide.
 *
 * Each picture becomes steps with absolute places, so that the app needs no reader for SVG.
 */
import { readFileSync, writeFileSync } from 'node:fs'
import { createRequire } from 'node:module'
import path from 'node:path'

const app = path.resolve(import.meta.dirname, '..')
const ui = path.resolve(app, '../../locals/ui')
const main = createRequire(path.join(ui, 'package.json')).resolve('@lucide/vue')
const lucide = path.resolve(path.dirname(main), '../..')
const source = readFileSync(path.join(ui, 'src/entry/symbols.ts'), 'utf8')

/** How many numbers each command of a path takes */
const counts = {
  M: 2,
  L: 2,
  H: 1,
  V: 1,
  Q: 4,
  C: 6,
  A: 7,
  Z: 0,
}

/** `M`, `L`, `Q`, `C`, `A` with the radius and the two flags, and `Z` */
function stepsOf(d) {
  const steps = []
  let [x, y] = [0, 0]
  let start = [0, 0]
  for (const [, letter, rest] of d.matchAll(/([a-z])([^a-z]*)/gi)) {
    const command = letter.toUpperCase()
    const isRelative = letter !== command
    const numbers = (rest.match(/-?(?:\d+(?:\.\d+)?|\.\d+)/g) ?? []).map(Number)
    const count = counts[command]
    if (count === undefined || (count
      ? !numbers.length || numbers.length % count
      : numbers.length)) {
      throw new Error(`Can't read ${letter}${rest}`)
    }
    if (command === 'Z') {
      steps.push(['Z']);
      [x, y] = start
      continue
    }
    for (let at = 0; at < numbers.length; at += count) {
      const given = numbers.slice(at, at + count)
      const placed = pairs => pairs.map((number, index) => isRelative
        ? number + (index % 2
          ? y
          : x)
        : number)
      if (command === 'H' || command === 'V') {
        const to = given[0] + (isRelative
          ? command === 'H'
            ? x
            : y
          : 0)
        steps.push([
          'L',
          ...command === 'H'
            ? [to, y]
            : [x, to],
        ])
      }
      else if (command === 'A') {
        const [radius, other, turn, isLarge, isClockwise, ...end] = given
        if (radius !== other || turn || ![0, 1].includes(isLarge) || ![0, 1].includes(isClockwise))
          throw new Error(`Can't read ${letter}${rest}`)
        steps.push([
          'A',
          radius,
          isLarge,
          isClockwise,
          ...placed(end),
        ])
      }
      else {
        // More places after the first one of `M` are lines.
        steps.push([
          command === 'M' && at
            ? 'L'
            : command,
          ...placed(given),
        ])
      }
      [x, y] = steps.at(-1).slice(-2)
      if (command === 'M' && !at)
        start = [x, y]
    }
  }
  return steps
}

function pathOf([element, attributes]) {
  if (element === 'path')
    return attributes.d
  if (element === 'polyline')
    return `M${attributes.points}`
  const { x, y, width, height, rx, cx, cy, r, x1, y1, x2, y2 } = Object.fromEntries(Object.entries(attributes).map(([name, value]) => [
    name,
    Number(value),
  ]))
  switch (element) {
    case 'circle':
      return `M${cx - r} ${cy}a${r} ${r} 0 1 1 ${2 * r} 0a${r} ${r} 0 1 1 ${-2 * r} 0z`
    case 'rect': {
      const corner = (right, down) => `a${rx} ${rx} 0 0 1 ${right * rx} ${down * rx}`
      return `M${x + rx} ${y}h${width - 2 * rx}${corner(1, 1)}v${height - 2 * rx}${corner(-1, 1)}h${2 * rx - width}${corner(-1, -1)}v${2 * rx - height}${corner(1, -1)}z`
    }
    case 'line':
      return `M${x1} ${y1}L${x2} ${y2}`
    default:
      throw new Error(`Can't draw ${element}`)
  }
}

const symbols = Array.from(source.matchAll(/^ {2}(\w+): \{ label: '([\w.]+)', picture: (\w+) \}/gm), ([, name, label, picture]) => ({ name, label, picture }))
if (!symbols.length)
  throw new Error('No symbols')
const lines = []
for (const { name, label, picture } of symbols) {
  const file = picture.replace(/(?<=[a-z])(?=[A-Z\d])/g, '-').toLowerCase()
  const { __iconData: { node } } = await import(path.join(lucide, `dist/esm/icons/${file}.mjs`))
  const text = node.flatMap(part => stepsOf(pathOf(part))).map(([command, ...numbers]) => [
    command,
    ...numbers.map(number => String(Math.round(number * 1000) / 1000)),
  ].join(' ')).join('\n')
  lines.push(`  '${name}': (\n    '${label}',\n    '''\n${text}''',\n  ),`)
}
const licence = readFileSync(path.join(lucide, 'LICENSE'), 'utf8').trim()
writeFileSync(path.join(app, 'lib/src/ui/symbols.dart'), `// Written by scripts/symbols.mjs, never by hand.

/// The built-in symbols, by the name that an entry stores: what people call it, and the lines of its picture in a square
/// of 24.
const symbols = {
${lines.join('\n')}
};

/// Of these pictures
const symbolsLicence = '''
${licence}
''';
`)
