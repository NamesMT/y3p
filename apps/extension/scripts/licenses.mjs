// Writes `licenses.txt` of the extension: the notices of everything in it. What that is comes from the build
// itself, not from `package.json`. The build stops for a part without a text or with a licence that is not allowed.
import fs from 'node:fs'
import { createRequire, findPackageJSON } from 'node:module'
import path from 'node:path'

const app = path.resolve(import.meta.dirname, '..')
const repository = path.resolve(app, '../..')
const read = file => fs.readFileSync(file, 'utf8').replaceAll('\r\n', '\n').trim()

/** For code: those of the crates, and one more for npm packages. */
const forCode = [
  ...read(path.join(repository, 'deny.toml')).match(/^allow = \[([^\]]+)\]/m)[1].match(/[^"\s,]+/g),
  'ISC',
]

/** Texts that are not in the packages, unchanged from the repositories of their owners. */
const textOf = name => read(path.join(app, 'licenses', `${name}.txt`))

/** What is copied or adapted inside of something else, and has no package here. */
const copied = {
  esbuild: {
    name: 'esbuild, adapted in Rolldown',
    license: 'MIT',
    text: () => textOf('esbuild'),
  },
  shims: {
    name: 'es-module-shims, adapted in Vite',
    license: 'MIT',
    text: () => textOf('es-module-shims'),
  },
  shadcn: {
    name: 'shadcn-vue, adapted parts',
    license: 'MIT',
    text: () => textOf('shadcn-vue'),
  },
  tailwind: {
    name: 'Tailwind CSS, styles in UnoCSS',
    license: 'MIT',
    text: () => textOf('tailwindcss'),
  },
}

/** What tools write into the build. The packages are found from the extension, each from the one before it. */
const generated = [
  [
    /^\0vite\/modulepreload-polyfill/,
    () => [
      packageOf('vite'),
      copied.shims,
    ],
  ],
  [
    /^\0vite\//,
    () => [
      packageOf('vite'),
    ],
  ],
  [
    /^\0rolldown\//,
    () => [
      packageOf('vite', 'rolldown'),
      copied.esbuild,
    ],
  ],
  [
    /^\0plugin-vue:/,
    () => [
      packageOf('@vitejs/plugin-vue'),
    ],
  ],
  [
    /^\0virtual:wxt-/,
    () => [
      packageOf('wxt'),
    ],
  ],
  [
    /\/__uno\.css$/,
    () => [
      packageOf('@local/ui', '@unocss/preset-wind4'),
      copied.tailwind,
    ],
  ],
]

/** Packages that have no text, or one with more than what is used here. */
const texts = {
  'wxt': () => textOf('wxt'),
  '@unocss/preset-wind4': () => textOf('unocss'),
  // One text for each style sheet in it
  '@unocss/reset': text => `${textOf('unocss')}\n\n${between(text, '## [tailwind.css]', '\n----')}`,
  // Then those of what its server is made of
  'vite': text => between(text, '# Vite core license', '# Licenses of bundled dependencies'),
}

/** Files of others that are not code. Each has its notice beside it, as `<start of its name>-LICENSE.txt`. */
const files = {
  'locals/ui/src/fonts/ibm-plex-sans': ['IBM Plex Sans, from @fontsource-variable 6.0.1', 'OFL-1.1'],
  'locals/ui/src/fonts/manrope': ['Manrope, from @fontsource-variable 6.0.0', 'OFL-1.1'],
  'locals/ui/src/fonts/roboto-condensed': ['Roboto Condensed, from @fontsource-variable 6.0.1', 'OFL-1.1'],
  'locals/ui/src/first-run/common-passwords': ['Frequent passwords of SecLists, 2026-09-08', 'MIT'],
  'locals/ui/src/generator/eff-large-wordlist': [
    'EFF large word list, 2016-07-18',
    'CC-BY-3.0-US',
    () => textOf('cc-by-3.0-us'),
  ],
}

/** The Public Suffix List, of which `public-suffixes.mjs` makes what is shipped. */
function publicSuffixes(file) {
  const list = read(file)
  const [, version] = list.match(/^\/\/ VERSION: (\S+)$/m)
  const [, commit] = list.match(/^\/\/ COMMIT: (\S+)$/m)
  return {
    name: `Public Suffix List ${version}`,
    license: 'MPL-2.0',
    isData: true,
    text: () => `Source: https://raw.githubusercontent.com/publicsuffix/list/${commit}/public_suffix_list.dat
The newest one: https://publicsuffix.org/list/public_suffix_list.dat

Changed: \`public-suffixes.txt\` has the rules alone, without the comments, and with names in punycode. The rules
and their order are the same. It is under the same licence.

${textOf('mpl-2.0')}`,
  }
}

const isStyle = id => /\.css(?:\?|$)|[?&]type=style/.test(id)

/**
 * Gathers what is in a build. `plugin` goes into Vite and into its workers, `add` is for a file that another
 * way brings into the folder `out`, and `write` writes the notices there when everything is built. Without
 * `root`, everything outside of `node_modules` in this repository is ours.
 */
export function collectLicenses(root = repository) {
  /** Ids of modules, and paths of other files */
  const shipped = new Set()
  /** What of the built files comes from these. WXT makes the manifest and gives the pages their names. */
  const known = new Set([
    'manifest.json',
    'popup.html',
    'passkey.html',
    'vault.html',
    'test.html',
  ])

  function addModule(id) {
    if (shipped.has(id))
      return
    shipped.add(id)
    const file = id.replace(/\?.*/, '')
    if (!isStyle(id) || !fs.existsSync(file))
      return
    // Vite puts these into the style sheet, and does not tell.
    const css = read(file).replace(/\/\*.*?\*\//gs, '')
    for (const [, address] of css.matchAll(/@import\s+(?:url\(\s*)?["']?([^"'\s)]+)/g)) {
      addModule(address.startsWith('.')
        ? path.resolve(path.dirname(file), address)
        : createRequire(file).resolve(address))
    }
  }

  function plugin() {
    let base
    function gather(_options, bundle) {
      for (const file of Object.values(bundle)) {
        if (file.type === 'chunk') {
          known.add(file.fileName)
          // The style sheets that Vite makes of its modules
          file.viteMetadata?.importedCss.forEach(name => known.add(name))
          for (const [id, { renderedLength }] of Object.entries(file.modules)) {
            // Styles are always 0. Of others, nothing is left then.
            if (renderedLength > 0 || isStyle(id))
              addModule(id)
          }
        }
        else if (file.originalFileNames.length) {
          known.add(file.fileName)
          file.originalFileNames.forEach(name => addModule(path.resolve(base, name)))
        }
      }
    }
    return {
      name: 'y3p:licenses',
      configResolved(config) {
        base = config.root
      },
      // Before Vite removes scripts that only had styles. A worker has no `writeBundle`.
      generateBundle: { order: 'pre', handler: gather },
      writeBundle: gather,
    }
  }

  function write(out) {
    const mistakes = new Set()
    for (const file of fs.readdirSync(out, { recursive: true, withFileTypes: true })) {
      const name = path.relative(out, path.join(file.parentPath, file.name)).replaceAll(path.sep, '/')
      if (file.isFile() && !known.has(name))
        mistakes.add(`${name}: nobody says what is in it`)
    }

    /** By the text, so that each is there once */
    const names = new Map()
    for (const part of Array.from(shipped).flatMap(id => partsOf(id, root))) {
      if (part.mistake) {
        mistakes.add(part.mistake)
        continue
      }
      const name = `${part.name} (${part.license})`
      const text = part.text()
      if (!part.isException && !isAllowed(part.license, part.isData))
        mistakes.add(`${name}: this licence is not allowed`)
      else if (!text)
        mistakes.add(`${name}: no text of the licence`)
      else
        names.set(text, new Set(names.get(text)).add(name))
    }
    if (mistakes.size)
      throw new Error(`The notices are not complete. See scripts/licenses.mjs:\n${Array.from(mistakes).sort().join('\n')}`)

    const line = '='.repeat(80)
    const { version } = JSON.parse(read(path.join(app, 'package.json')))
    const others = Array.from(names, ([text, of]) => [
      Array.from(of).sort().join('\n'),
      text,
    ])
      .sort(([a], [b]) => a < b
        ? -1
        : 1)
    fs.writeFileSync(path.join(out, 'licenses.txt'), [
      [
        `y3p ${version} (MIT)`,
        read(path.join(repository, 'LICENSE')),
      ],
      ...others,
    ].map(([title, text]) => `${line}\n${title}\n${line}\n\n${text}\n`).join('\n'))
  }

  return {
    plugin,
    write,
    add(source, file) {
      shipped.add(source)
      known.add(file)
    },
  }
}

/** The parts from others in a module or file. */
function partsOf(id, root) {
  const file = id.replace(/\?.*/, '')
  const tool = generated.find(([pattern]) => pattern.test(file))
  if (tool)
    return tool[1]()
  const [inPackage] = file.match(/^.*\/node_modules\/(?:@[^/]+\/)?[^/]+/) ?? []
  if (inPackage) {
    return [
      readPackage(inPackage),
    ]
  }

  const name = path.relative(root, file).replaceAll(path.sep, '/')
  const isOurs = path.isAbsolute(file) && !name.startsWith('../')
  if (isOurs && /\.(?:css|html|js|ts|vue)$/.test(name)) {
    return name.startsWith('locals/ui/src/parts/')
      ? [copied.shadcn]
      : []
  }
  if (isOurs && name.endsWith('.wasm'))
    return ofCrates(path.join(path.dirname(file), 'licenses.txt'), name)
  // Drawn and written for y3p
  if (name.startsWith('apps/extension/icon/') || name.startsWith('locals/locales/dist/'))
    return []
  if (name === 'locals/app/src/fill/public-suffixes.txt') {
    return [
      publicSuffixes(file),
    ]
  }
  const start = Object.keys(files).find(start => name.startsWith(start))
  if (start) {
    const [title, license, more] = files[start]
    return [
      {
        name: title,
        license,
        isData: true,
        text: () => [
          read(path.join(root, `${start}-LICENSE.txt`)),
          more?.(),
        ].filter(Boolean).join('\n\n'),
      },
    ]
  }
  return [
    { mistake: `${isOurs
      ? name
      : id.replaceAll('\0', '\\u0000')}: nobody says whose it is` },
  ]
}

function packageOf(...names) {
  return readPackage(path.dirname(names.reduce(
    (from, name) => fs.realpathSync(findPackageJSON(name, from)),
    path.join(app, 'package.json'),
  )))
}

function readPackage(folder) {
  const { name, version, license } = JSON.parse(read(path.join(folder, 'package.json')))
  return {
    name: `${name} ${version}`,
    license,
    text() {
      const own = fs.readdirSync(folder)
        .filter(file => /^(?:copying|copyright|licen[cs]e|notice)(?:[.-]|$)/i.test(file))
        .sort((a, b) => a.toLowerCase() < b.toLowerCase()
          ? -1
          : 1)
        .map(file => read(path.join(folder, file)))
        .join('\n\n')
      return texts[name]?.(own) ?? own
    },
  }
}

/** The parts of a WebAssembly module, from the file that `scripts/licenses.mjs` of the repository writes. */
function ofCrates(file, name) {
  if (!fs.existsSync(file)) {
    return [
      { mistake: `${name}: no text of the licence` },
    ]
  }
  const [before, ...blocks] = `\n${read(file)}`.split(/\n={80}\n/)
  if (before || !blocks.length || blocks.length % 2) {
    return [
      { mistake: `${name}: its licenses.txt has another form` },
    ]
  }
  return blocks.flatMap((titles, index) => index % 2
    ? []
    : titles.split('\n').map((title) => {
        const [, crate, license] = title.match(/^(.*?) \((.*)\)$/) ?? [null, title]
        return {
          name: crate,
          license,
          // The exception for p256's dependency in deny.toml applies only to this crate.
          isException: crate.startsWith('subtle ') && license === 'BSD-3-Clause',
          text: () => blocks[index + 1].trim(),
        }
      }))
}

/** Whether we may ship something under this expression of SPDX. `/` is the old way to write `OR`. */
export function isAllowed(expression, isData = false) {
  const allowed = isData
    ? [
        ...forCode,
        'OFL-1.1',
        'MPL-2.0',
        'CC-BY-3.0-US',
      ]
    : forCode
  const inner = /\(([^()]*)\)/
  let rest = expression ?? ''
  while (inner.test(rest)) {
    rest = rest.replace(inner, (_, part) => isAllowed(part, isData)
      ? 'MIT'
      : 'none')
  }
  return rest.split(/ OR |\//).some(choice => choice.split(' AND ').every(it => allowed.includes(it.trim())))
}

function between(text, start, end) {
  const from = text.indexOf(start)
  const to = text.indexOf(end, from)
  if (from < 0 || to < 0)
    throw new Error(`A licence file has no "${start}" any more`)
  return text.slice(from, to).trim()
}
