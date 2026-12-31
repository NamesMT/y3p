import assert from 'node:assert/strict'
import fs from 'node:fs'
import { tmpdir } from 'node:os'
import path from 'node:path'
import { build } from 'vite'
import { collectLicenses, isAllowed } from './licenses.mjs'

const root = fs.realpathSync(fs.mkdtempSync(path.join(tmpdir(), 'y3p-licenses-')))
const MIT = 'Permission is hereby granted, free of charge.'
let apps = 0

/** A package from others, as it is in `node_modules`. */
function module(name, license, files = {}) {
  return Object.fromEntries(Object.entries({
    'package.json': JSON.stringify({
      name,
      version: '1.2.3',
      license,
      main: 'index.js',
      sideEffects: false,
    }),
    'index.js': `export const text = 'code of ${name}'`,
    ...files,
  }).map(([file, text]) => [`node_modules/${name}/${file}`, text]))
}

/** Builds an app of these files as Vite does it for the extension, and gives its notices. */
async function noticesOf(files, { plugins = [], after = () => {} } = {}) {
  const app = path.join(root, `app-${apps++}`)
  for (const [name, text] of Object.entries(files)) {
    fs.mkdirSync(path.dirname(path.join(app, name)), { recursive: true })
    fs.writeFileSync(path.join(app, name), text)
  }
  const licenses = collectLicenses(app)
  const out = path.join(app, 'dist')
  await build({
    root: app,
    configFile: false,
    logLevel: 'silent',
    plugins: [
      ...plugins,
      licenses.plugin(),
    ],
    worker: {
      format: 'es',
      plugins: () => [
        licenses.plugin(),
      ],
    },
    build: {
      assetsInlineLimit: 0,
      modulePreload: false,
      rolldownOptions: {
        input: path.join(app, 'main.js'),
      },
    },
  })
  after(out, licenses)
  licenses.write(out)
  return fs.readFileSync(path.join(out, 'licenses.txt'), 'utf8')
}

function use(...names) {
  return {
    'main.js': names.map((name, index) => `import { text as text${index} } from '${name}'\nconsole.log(text${index})`).join('\n'),
  }
}
const licence = { LICENSE: `${MIT} The owner of a.` }

try {
  // What is shipped is named with its text, and nothing else is. y3p itself comes first.
  const notices = await noticesOf({
    'main.js': `import { text } from 'passes on'
import { text as unused } from 'unused'
import './main.css'
console.log(text, new Worker(new URL('./worker.js', import.meta.url), { type: 'module' }))`,
    'worker.js': `import { text } from '@in/worker'\npostMessage(text)`,
    'main.css': `/* @import 'nothing'; */\n@import './more.css' layer(base);`,
    'more.css': `@import 'styles/all.css';`,
    ...module('a', 'MIT', licence),
    // Vite tells about this one too, although nothing of it is left.
    ...module('passes on', 'MIT', { 'package.json': '{ "main": "index.js" }', 'index.js': `export { text } from 'a'` }),
    ...module('unused', 'MIT', licence),
    ...module('@in/worker', '(ISC OR GPL-3.0-only)', { 'license.md': 'The ISC text.\r\n', 'NOTICE': 'And a notice.' }),
    ...module('styles', 'MIT', { 'all.css': 'a { color: red }', ...licence }),
  })
  assert.match(notices, /^=+\ny3p \S+ \(MIT\)\n=+\n\nMIT License\n\nCopyright \(c\) \d{4} NamesMT/)
  assert.match(notices, /\na 1\.2\.3 \(MIT\)\nstyles 1\.2\.3 \(MIT\)\n=+\n\nPermission is hereby granted, free of charge\. The owner of a\.\n/)
  assert.equal(notices.split('The owner of a.').length, 2)
  assert.match(notices, /\n@in\/worker 1\.2\.3 \(\(ISC OR GPL-3\.0-only\)\)\n=+\n\nThe ISC text\.\n\nAnd a notice\.\n/)
  assert.doesNotMatch(notices, /unused|passes on|undefined/)

  // The helpers of Rolldown, which it adapted from another tool
  const withHelper = await noticesOf({
    'main.js': `import * as all from './all.js'\nconsole.log(all)`,
    'all.js': `export const text = 'ours'`,
  })
  assert.match(withHelper, /\nrolldown \S+ \(MIT\)\n/)
  assert.match(withHelper, /\nesbuild, adapted in Rolldown \(MIT\)\n=+\n\nMIT License\n\nCopyright \(c\) 2020 Evan Wallace\n/)

  // Every mistake at once
  await assert.rejects(noticesOf({
    ...use('a', 'textless', 'copyleft', 'silent'),
    ...module('a', 'MIT', licence),
    ...module('textless', 'MIT'),
    ...module('copyleft', 'AGPL-3.0-only', licence),
    ...module('silent', undefined, licence),
  }), ({ message }) => {
    assert.match(message, /^textless 1\.2\.3 \(MIT\): no text of the licence$/m)
    assert.match(message, /^copyleft 1\.2\.3 \(AGPL-3\.0-only\): this licence is not allowed$/m)
    assert.match(message, /^silent 1\.2\.3 \(undefined\): this licence is not allowed$/m)
    assert.doesNotMatch(message, /^a /m)
    return true
  })

  // What a tool wrote into the build, without anybody who says whose it is
  await assert.rejects(noticesOf(use('\0helper'), {
    plugins: [
      {
        name: 'helper',
        resolveId: id => id.includes('helper')
          ? '\0helper'
          : undefined,
        load: id => id === '\0helper'
          ? `export const text = 'helper'`
          : undefined,
      },
    ],
  }), /^\\u0000helper: nobody says whose it is$/m)

  // Files that are not code, as a text and as a file
  await assert.rejects(noticesOf({
    'main.js': `import words from './words.txt?raw'\nconsole.log(words, new URL('./letters.woff2', import.meta.url))`,
    'words.txt': 'one two',
    'letters.woff2': 'letters',
  }), ({ message }) => {
    assert.match(message, /^words\.txt: nobody says whose it is$/m)
    assert.match(message, /^letters\.woff2: nobody says whose it is$/m)
    return true
  })

  // A WebAssembly module needs the notices that `scripts/licenses.mjs` of the repository writes beside it.
  const line = '='.repeat(80)
  const withModule = {
    'main.js': `console.log(new URL('./core_bg.wasm', import.meta.url))`,
    'core_bg.wasm': 'module',
  }
  const ofModule = await noticesOf({
    ...withModule,
    'licenses.txt': `${line}\none 1.0.0 (MIT/Apache-2.0)\ntwo 2.0.0 (MIT)\n${line}\n\nTheir text\n\n${line}\nthree 3.0.0 (Unicode-3.0)\n${line}\n\nIts text\n`,
  })
  assert.match(ofModule, /\none 1\.0\.0 \(MIT\/Apache-2\.0\)\ntwo 2\.0\.0 \(MIT\)\n=+\n\nTheir text\n\n=+\nthree 3\.0\.0 \(Unicode-3\.0\)\n=+\n\nIts text\n$/)
  await assert.rejects(noticesOf(withModule), /^core_bg\.wasm: no text of the licence$/m)
  const forCrate = name => noticesOf({
    ...withModule,
    'licenses.txt': `${line}\n${name} 2.6.1 (BSD-3-Clause)\n${line}\n\nIts text\n`,
  })
  assert.match(await forCrate('subtle'), /subtle 2\.6\.1 \(BSD-3-Clause\)/)
  await assert.rejects(forCrate('another'), /this licence is not allowed/)
  await assert.rejects(noticesOf({
    ...withModule,
    'licenses.txt': `${line}\none 1.0.0 (GPL-2.0-only)\n${line}\n\nIts text\n`,
  }), /^one 1\.0\.0 \(GPL-2\.0-only\): this licence is not allowed$/m)

  // Files that no part of the build told about
  await assert.rejects(noticesOf({
    ...use('a'),
    ...module('a', 'MIT', licence),
  }, {
    after(out) {
      fs.writeFileSync(path.join(out, 'late.js'), '')
      fs.writeFileSync(path.join(out, 'late.css'), '')
      fs.writeFileSync(path.join(out, 'late.html'), '')
      fs.writeFileSync(path.join(out, 'picture.png'), '')
    },
  }), ({ message }) => {
    assert.match(message, /^late\.js: nobody says what is in it$/m)
    assert.match(message, /^late\.css: nobody says what is in it$/m)
    assert.match(message, /^late\.html: nobody says what is in it$/m)
    assert.match(message, /^picture\.png: nobody says what is in it$/m)
    return true
  })
}
finally {
  fs.rmSync(root, { recursive: true, force: true })
}

for (const [expression, expected] of [
  ['MIT', true],
  ['Unlicense OR MIT', true],
  ['MIT/Apache-2.0', true],
  ['(MIT OR Apache-2.0) AND Unicode-3.0', true],
  ['MIT AND GPL-3.0-only', false],
  ['(MIT OR GPL-3.0-only) AND AGPL-3.0-only', false],
  ['GPL-2.0-only OR LGPL-3.0-only', false],
  ['Apache-2.0 WITH LLVM-exception', false],
  // Fine for a font or a list, which others can still take out. Not for code.
  ['MPL-2.0', false],
  ['', false],
])
  assert.equal(isAllowed(expression), expected, expression)
