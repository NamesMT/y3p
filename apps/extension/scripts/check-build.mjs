// Checks what WXT built: `node check-build.mjs`. `build` runs it. With `--twice`, it builds a copy of the
// project in another folder instead, which must give the same files.
import { execFileSync } from 'node:child_process'
import fs from 'node:fs'
import { homedir, tmpdir } from 'node:os'
import path from 'node:path'
import process from 'node:process'
import { isDeepStrictEqual } from 'node:util'
import { gzipSync } from 'node:zlib'
import { STOPS } from '@local/app/stops'
import { parseSync } from 'vite'
import { hasPath } from '../../../scripts/own-paths.mjs'

/** In bytes, compressed, for what opening it loads. Above this there is only a warning: what counts is how fast it opens. */
const LARGE_POPUP = 120_000

/** What no file may contain. Not the word `localhost` alone: the core's rules for websites have it. */
const forbidden = [
  [
    /(?<![\w$.-])data:(?:(?:application|audio|font|image|model|multipart|text|video)\/|[,;]|\$\{)|(["'`])data:\1|url\(\s*["']?data:/i,
    'a `data:` address, which the policy refuses',
  ],
  [/(?:localhost|127\.0\.0\.1):\d|\bws:\/\/|@vite\/client/, 'an address of a development server'],
  [/y3p-development/, 'the patch for the development server'],
  [/\[Vue warn\]/, 'the development version of Vue'],
]

/**
 * Something of each kind that is from others: how a built file shows that it is there, and what `licenses.txt`
 * then has. This knows nothing of how that file is made.
 */
const notices = [
  [/^manifest\.json\n/, 'y3p ', 'NamesMT'],
  [/^.*core_bg.*\.wasm\n/, 'argon2 ', 'The Rust standard library '],
  [/^.*import_bg.*\.wasm\n/, 'rxing '],
  [/^.*ibm-plex-sans.*\.woff2\n/, 'IBM Plex Sans, ', 'SIL OPEN FONT LICENSE'],
  [/^.*manrope.*\.woff2\n/, 'Manrope, ', 'SIL OPEN FONT LICENSE'],
  [/^.*roboto-condensed.*\.woff2\n/, 'Roboto Condensed, ', 'SIL OPEN FONT LICENSE'],
  [/^public-suffixes\.txt\n/, 'Public Suffix List ', 'Mozilla Public License Version 2.0'],
  [/^.*\.css\n/, '@unocss/reset ', 'Tailwind CSS, '],
  [/__v_isRef/, '@vue/reactivity '],
  [/data-reka-/, 'reka-ui ', 'shadcn-vue, '],
  [/lucide-/, '@lucide/vue ', 'Lucide Icons and Contributors'],
  [/abacus.{1,2}abdomen/s, 'EFF large word list, ', 'Creative Commons Attribution 3.0 United States'],
  [/1q2w3e4r5t.{1,2}qwertyuiop/s, 'Frequent passwords of SecLists, ', 'Daniel Miessler'],
]

/** Web pages get these, by names that `src/site-passkeys/arming.ts` has. In bytes: every page loads them once the user wants that. */
const IN_PAGES = {
  'passkey-page.js': 8000,
  'passkey-bridge.js': 8000,
  'quick-field.js': 8000,
  'save-login.js': 8000,
}

const LEFT_BY_WXT = 'globalThis.browser?.runtime?.id?globalThis.browser:globalThis.chrome;'

function ofPages(out) {
  return Object.entries(IN_PAGES).flatMap(([file, limit]) => {
    const place = path.join(out, file)
    if (!fs.existsSync(place))
      return [`${file} is not there`]
    const text = fs.readFileSync(place, 'utf8')
    return [
      ...(text.length > limit
        ? [`${file}: larger than ${limit} bytes`]
        : []),
      ...(/\bimport\b|\bexport\b/.test(text)
        ? [`${file}: loads something else`]
        : []),
      // This one runs beside the scripts of the page. WXT leaves a line without effect in every script.
      ...(file === 'passkey-page.js' && /\b(?:chrome|browser)(?:\.|\?\.|\[)/.test(text.replace(LEFT_BY_WXT, ''))
        ? [`${file}: something of the extension`]
        : []),
    ]
  })
}

/** What is wrong with the build in the folder `out` of the extension in `app`. */
export function mistakes(app, out) {
  const stops = stopsIn(app)
  const found = [
    ...ofManifest(app, out),
    ...ofPages(out),
    ...stops.left,
  ]
  const places = [
    path.resolve(app, '../..'),
    homedir(),
  ]

  const listed = fs.existsSync(path.join(out, 'licenses.txt'))
    ? fs.readFileSync(path.join(out, 'licenses.txt'), 'utf8')
    : ''
  const unlisted = new Set()

  for (const file of filesIn(out)) {
    // Also the WebAssembly, in which texts stand as they are.
    const bytes = fs.readFileSync(path.join(out, file))
    const text = bytes.toString('latin1')
    if (file === 'test.html' || text.includes('test.html'))
      found.push(`${file}: the page of the tests`)
    for (const [pattern, what] of forbidden) {
      if (pattern.test(text))
        found.push(`${file}: ${what}`)
    }
    if (places.some(place => hasPath(bytes, place)))
      found.push(`${file}: a path of this computer`)
    if (file !== 'licenses.txt') {
      for (const [sign, ...parts] of notices) {
        if (!sign.test(`${file}\n${text}`))
          continue
        parts.filter(part => !listed.includes(part)).forEach(part => unlisted.add(part))
      }
    }
    for (const name of stops.names) {
      if (['"', '\'', '`'].some(quote => bytes.includes(`(${quote}${name}${quote})`)))
        found.push(`${file}: a stop for tests, "${name}"`)
    }
  }
  return [
    ...found,
    ...Array.from(unlisted, part => `licenses.txt: "${part}" is missing`),
  ]
}

/** The version is that of `package.json`, and everything else must be as in `test/manifest.expected.json`. */
function ofManifest(app, out) {
  const read = file => JSON.parse(fs.readFileSync(file, 'utf8'))
  const built = read(path.join(out, 'manifest.json'))
  const firefox = path.basename(out) === 'dist-firefox'
  const manifest = read(path.join(app, firefox ? 'test/manifest-firefox.expected.json' : 'test/manifest.expected.json'))
  // Only with a client id of Google or Microsoft, which is never in the repository.
  if (process.env.WXT_GOOGLE_CLIENT_ID || process.env.WXT_MICROSOFT_CLIENT_ID)
    (firefox ? manifest.permissions : manifest.optional_permissions).push('identity')
  const expected = {
    ...manifest,
    version: read(path.join(app, 'package.json')).version,
  }
  return [
    ...new Set([
      ...Object.keys(expected),
      ...Object.keys(built),
    ]),
  ]
    .filter(key => !isDeepStrictEqual(built[key], expected[key]))
    .map(key => `manifest.json: "${key}" is ${JSON.stringify(built[key])}, expected ${JSON.stringify(expected[key])}`)
    // Chrome says nothing if it is not there, and then the file has the policy of the pages.
    .concat((built.sandbox?.pages ?? [])
      .filter(page => !fs.existsSync(path.join(out, page)))
      .map(page => `${page} is not there, so nothing has the policy of the sandbox`))
}

/**
 * In bytes, compressed: the scripts that the popup loads when it opens, and those that it loads only when they are
 * needed. The core is in a worker, so it does not count.
 */
export function popupSize(out) {
  const page = fs.readFileSync(path.join(out, 'popup.html'), 'utf8')
  const later = new Set()
  /** The size of these scripts and of all that they import, without those that were counted before. */
  const counted = new Set()
  function size(scripts) {
    let sum = 0
    // The set grows while it is read.
    for (const script of scripts) {
      if (counted.has(script) || !fs.existsSync(script))
        continue
      counted.add(script)
      const code = fs.readFileSync(script, 'utf8')
      sum += gzipSync(code).length
      const { staticImports, staticExports, dynamicImports } = parseSync(script, code).module
      const placeOf = address => address.startsWith('/')
        ? path.join(out, address)
        : path.resolve(path.dirname(script), address)
      for (const address of [
        ...staticImports.map(it => it.moduleRequest.value),
        ...staticExports.flatMap(it => it.entries).flatMap(it => it.moduleRequest?.value ?? []),
      ])
        scripts.add(placeOf(address))
      for (const { moduleRequest: { start, end } } of dynamicImports)
        later.add(placeOf(code.slice(start + 1, end - 1)))
    }
    return sum
  }
  return {
    start: size(new Set(Array.from(page.matchAll(/<script\s[^>]*src="([^"]+)"/g), ([, address]) => path.join(out, address)))),
    // A script that is loaded later can add more to it.
    later: size(later),
  }
}

/** Only if opening the popup loads a lot. What it loads later costs nothing then. */
export function sizeWarning({ start, later }) {
  const kilobytes = bytes => `${(bytes / 1000).toFixed(1)} KB`
  return start > LARGE_POPUP
    ? `Warning: the popup loads ${kilobytes(start)} of scripts when it opens, compressed, and ${kilobytes(later)} more only when they are needed. Check that it still opens fast.`
    : null
}

/** The names of the stops in our modules, and the calls that stay in the shipped build because of their form. */
function stopsIn(app) {
  const names = new Set()
  const left = []
  const root = path.resolve(app, '../..')
  const files = ['apps/extension/src', 'locals/app/src'].flatMap(folder =>
    filesIn(path.join(root, folder)).map(name => path.join(folder, name)))
  for (const file of files.filter(name => /\.(?:ts|vue)$/.test(name))) {
    const rest = fs.readFileSync(path.join(root, file), 'utf8').replace(STOPS, (_call, _quote, name) => {
      names.add(name)
      return ''
    })
    for (const [line] of rest.matchAll(/.*\bstep(?:\?\.)?\(.*/g))
      left.push(`${file}: \`${line.trim()}\` stays in the build. Only \`await step?.('name')\` is taken out, with one plain text`)
  }
  return { names, left }
}

export function filesIn(folder) {
  return fs.readdirSync(folder, { recursive: true, withFileTypes: true })
    .filter(entry => entry.isFile())
    .map(entry => path.relative(folder, path.join(entry.parentPath, entry.name)))
    .sort()
}

/** The files that only one of both folders has, or that are not the same. */
export function differences(one, other) {
  const read = (folder, file) => fs.existsSync(path.join(folder, file))
    ? fs.readFileSync(path.join(folder, file))
    : null
  return [
    ...new Set([
      ...filesIn(one),
      ...filesIn(other),
    ]),
  ]
    .filter(file => !isDeepStrictEqual(read(one, file), read(other, file)))
    .sort()
}

/** Copies what a build of the extension needs into a new folder, which the caller deletes. */
export function copyProject() {
  const root = path.resolve(import.meta.dirname, '../../..')
  const copy = fs.realpathSync(fs.mkdtempSync(path.join(tmpdir(), 'y3p-build-')))
  const made = [
    'dist',
    'dist-test',
    'dist-firefox',
    'packed',
    '.output',
    '.wxt',
  ].map(name => path.join(root, 'apps/extension', name))
  for (const name of [
    'apps',
    'locals',
    'packages',
    'scripts',
    'deny.toml',
    'LICENSE',
    'package.json',
    'pnpm-workspace.yaml',
  ]) {
    fs.cpSync(path.join(root, name), path.join(copy, name), {
      recursive: true,
      // The links between our packages are relative, so those of the copy stay inside it.
      verbatimSymlinks: true,
      filter: file => !made.includes(file) && !['.turbo', '.vite'].includes(path.basename(file)),
    })
  }
  fs.symlinkSync(path.join(root, 'node_modules'), path.join(copy, 'node_modules'), 'junction')
  return copy
}

/** As the scripts in `package.json` do it, without this check. */
export function build(app, out, environment = 'production') {
  execFileSync(process.execPath, [
    path.join(app, 'node_modules/wxt/bin/wxt.mjs'),
    'build',
    ...(out === 'dist-firefox'
      ? ['-b', 'firefox', '--mv3']
      : []),
  ], {
    cwd: app,
    env: { ...process.env, NODE_ENV: environment, OUT: out },
    stdio: ['ignore', 'ignore', 'inherit'],
  })
}

function buildTwice(dist) {
  const copy = copyProject()
  try {
    const app = path.join(copy, 'apps/extension')
    const out = path.basename(dist)
    build(app, out)
    return differences(dist, path.join(app, out)).map(file => `${file}: not the same when built in another folder`)
  }
  finally {
    fs.rmSync(copy, { recursive: true, force: true })
  }
}

if (import.meta.main) {
  const app = path.resolve(import.meta.dirname, '..')
  const dist = path.join(app, process.argv.includes('--firefox')
    ? 'dist-firefox'
    : 'dist')
  const found = process.argv.includes('--twice')
    ? buildTwice(dist)
    : mistakes(app, dist)
  const warning = sizeWarning(popupSize(dist))
  if (warning)
    console.warn(warning)
  if (found.length) {
    console.error(`The build is refused:\n${found.join('\n')}`)
    process.exitCode = 1
  }
}
