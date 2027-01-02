import type { Part } from './message'
import { globSync, readdirSync, readFileSync } from 'node:fs'
import path from 'node:path'
import { expect, it } from 'vitest'
import { languages } from './languages'
import { parse } from './message'

// What a translation can get wrong without anybody seeing it.

const folder = path.join(import.meta.dirname, 'sheets')
const codes = Object.keys(languages)

/** The cells of a sheet. The build reads them with a library; this shows that a text is where it seems to be. */
function rowsOf(text: string): string[][] {
  const rows: string[][] = [[]]
  for (const [all, end, quoted, plain] of text.matchAll(/(^|,|\n)(?:"((?:[^"]|"")*)"|([^,\n"]*))/g)) {
    if (end === '\n' && all.length + 1 <= text.length)
      rows.push([])
    rows.at(-1)!.push(quoted?.replaceAll('""', '"') ?? plain ?? '')
  }
  return rows.filter(row => row.length > 1)
}

const sheets = readdirSync(folder).filter(name => name.endsWith('.csv')).map((name) => {
  const [head, ...rows] = rowsOf(readFileSync(path.join(folder, name), 'utf8'))
  return {
    name: name.replace('.csv', ''),
    head,
    rows,
  }
})

/** The values and tags in a text, and the forms of each choice. */
function namesIn(parts: Part[]): string[] {
  return parts.flatMap((part) => {
    if (typeof part === 'string')
      return []
    if (part.type === 'value')
      return [`{${part.name}}`]
    if (part.type === 'tag') {
      return [
        `<${part.name}>`,
        ...namesIn(part.parts),
      ]
    }
    const { name, type, forms } = part
    return [
      type === 'select'
        ? `{${name}: ${Object.keys(forms).sort().join()}}`
        : `{${name}}`,
      ...Object.values(forms).flatMap(namesIn),
    ]
  })
}
function same(parts: Part[]) {
  return [
    ...new Set(namesIn(parts)),
  ].sort()
}

function pluralsIn(parts: Part[]): string[][] {
  return parts.flatMap(part => typeof part === 'string' || part.type === 'value'
    ? []
    : part.type === 'tag'
      ? pluralsIn(part.parts)
      : [
          ...part.type === 'plural'
            ? [
                Object.keys(part.forms).filter(form => !form.startsWith('=')),
              ]
            : [],
          ...Object.values(part.forms).flatMap(pluralsIn),
        ])
}

it('have a column for each language, and each key once, under the name of its sheet', () => {
  expect(sheets.length).toBeGreaterThan(0)
  const keys = sheets.flatMap(({ name, head, rows }) => {
    expect(head, name).toEqual(['KEY', 'Description', ...codes])
    return rows.map(([key, ...cells]) => {
      expect(cells, key).toHaveLength(codes.length + 1)
      expect(key).toMatch(new RegExp(`^${name}\\.[a-z][A-Za-z0-9]*$`))
      return key
    })
  })
  expect(keys.filter((key, index) => keys.indexOf(key) !== index)).toEqual([])
})

it('have the same values and tags in every language, and all its forms of plurals', () => {
  const wrong: string[] = []
  for (const { rows } of sheets) {
    for (const [key, , english, ...others] of rows) {
      const wanted = same(parse(english!))
      for (const [index, text] of [english, ...others].entries()) {
        const code = codes[index]!
        if (!text)
          continue
        try {
          const parts = parse(text)
          if (String(same(parts)) !== String(wanted))
            wrong.push(`${key} (${code}): ${same(parts)} and not ${wanted}`)
          const forms = new Intl.PluralRules(code).resolvedOptions().pluralCategories
          for (const plural of pluralsIn(parts)) {
            // Some have `many` only from a million on, with a "de" after it: y3p counts nothing so large.
            const missing = forms.filter(form => !plural.includes(form) && (form !== 'many' || code === 'ru'))
            const needless = plural.filter(form => !(forms as string[]).includes(form))
            if (missing.length || needless.length)
              wrong.push(`${key} (${code}): plural lacks ${missing}, or has ${needless} for nothing`)
          }
        }
        catch (error) {
          wrong.push(`${key} (${code}): ${(error as Error).message}`)
        }
      }
    }
  }
  expect(wrong).toEqual([])
})

it('are all used', () => {
  const root = path.join(import.meta.dirname, '../../..')
  const code = [
    'locals/ui/src',
    'locals/app/src',
    'apps/extension/src',
    'apps/web/src',
  ]
    .flatMap(folder => globSync(`${folder}/**/*.{ts,vue}`, { cwd: root }))
    .map(file => readFileSync(path.join(root, file), 'utf8'))
    .concat(globSync('apps/native/lib/**/*.dart', { cwd: root }).map(file => readFileSync(path.join(root, file), 'utf8')))
    // There, `trash.title` is `trash_title`.
    .concat(globSync('apps/native/android/app/src/main/**/*.{kt,xml}', { cwd: root }).map(file => readFileSync(path.join(root, file), 'utf8').replaceAll(/(?:R\.string\.|@string\/)([a-z]+)_(\w+)/gi, '\'$1.$2\'')))
    .concat(readFileSync(path.join(root, 'apps/extension/scripts/chrome-texts.mjs'), 'utf8'))
    .concat(readFileSync(path.join(root, 'apps/web/scripts/build.mjs'), 'utf8'))
    .concat(readFileSync(path.join(root, 'apps/website/.vitepress/theme/EveryDay.vue'), 'utf8'))
    .join('\n')
  const whole = new Set(Array.from(code.matchAll(/['"`]([a-z]+\.\w+)['"`]/gi), ([, key]) => key))
  // The scenes of `EveryDay.vue`, each with a title and a text
  const scenes = Array.from(code.matchAll(/^ {2}(\w+): \[\d/gm), ([, name]) => `site.${name}`)
  // Such as `import.${problem}Title`, or `${title}Text`
  const made = Array.from(code.matchAll(/\bt\(`([^`]+)`/g), ([, key]) => new RegExp(`^${key!.replace('.', '\\.').replace(/\$\{[^}]+\}/g, '(.+)')}$`))
  const site = [
    'config.ts',
    'theme/Landing.vue',
    ...globSync('theme/tests/*.vue', {
      cwd: path.join(root, 'apps/website/.vitepress'),
    }),
  ].map(file => readFileSync(path.join(root, 'apps/website/.vitepress', file), 'utf8')).join('\n')
  const isUsed = (key: string): boolean => whole.has(key) || scenes.includes(key.replace(/About$/, '')) || (key.startsWith('site.') && site.includes(`'${key.slice(5).replace(/(?<=.)About$/, '')}'`)) || made.some((form) => {
    const [, part] = form.exec(key) ?? []
    return part !== undefined && (!part.includes('.') || whole.has(part))
  })
  const keys = sheets.flatMap(({ rows }) => rows.map(([key]) => key!))
  expect(keys.filter(key => !isUsed(key))).toEqual([])
})

// Empty cells show English. Until every language is done, `MISSING=1` lists them.
it.runIf(process.env.MISSING)('lack nothing', () => {
  expect(sheets.flatMap(({ rows }) => rows.flatMap(([key, , ...cells]) => cells.flatMap((text, index) => text
    ? []
    : [`${key} (${codes[index]})`])))).toEqual([])
})
