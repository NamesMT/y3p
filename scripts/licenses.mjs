/**
 * The licence notices of the crates that a WebAssembly module is made of. As a program, it writes those of a
 * native one, for this computer: `node scripts/licenses.mjs y3p-server`.
 */
import { execFileSync } from 'node:child_process'
import { globSync, readdirSync, readFileSync } from 'node:fs'
import path from 'node:path'
import process from 'node:process'

const root = path.resolve(import.meta.dirname, '..')

// In the standard library, and linked into at least one of the modules. Cargo does not list them.
const inLibrary = ['dlmalloc', 'hashbrown', 'libm']

function run(command, ...args) {
  return execFileSync(command, args, {
    cwd: root,
    encoding: 'utf8',
    maxBuffer: 64 * 1024 * 1024,
  })
}

const wasm = 'wasm32-unknown-unknown'

/**
 * All crates from others that this one depends on, also those of which the linker leaves nothing,
 * and the standard library. Crates with the same text stand together. `own` has texts by the name of a crate that
 * lacks its own. `target` can also be several.
 */
export function licenses(crate, target = wasm, own = {}) {
  const cratesList = [crate].flat()
  const crates = new Map()
  for (const one of [target].flat())
    collect(crates, cratesList, one, own)
  const line = '='.repeat(80)
  return Array.from(crates, ([text, names]) => `${line}\n${Array.from(names).join('\n')}\n${line}\n\n${text}\n`).join('\n')
}

/** Adds the names of all parts for one target to the texts in `crates`. */
function collect(crates, cratesList, target, own) {
  const used = new Set()
  for (const one of cratesList) {
    const tree = run('cargo', 'tree', '--locked', '-p', one, '-e', 'normal,no-proc-macro', '--target', target, '--prefix', 'none', '--format', '{p}')
    for (const line of tree.split('\n'))
      used.add(line.split(' ').slice(0, 2).join(' '))
  }
  const { packages } = JSON.parse(run('cargo', 'metadata', '--locked', '--format-version', '1', '--filter-platform', target))

  const add = (name, text) => crates.set(text, (crates.get(text) ?? new Set()).add(name))
  for (const { name, version, license, source, manifest_path: manifest } of packages) {
    if (!source || !used.has(`${name} v${version}`))
      continue
    const text = [
      own[name],
      notice(path.dirname(manifest), license),
    ].filter(Boolean).join('\n\n')
    if (!text)
      throw new Error(`${name} ${version} has no licence file`)
    add(`${name} ${version}${license
      ? ` (${license})`
      : ''}`, text)
  }
  standardLibrary(target).forEach(([name, text]) => add(name, text))
  // The C library is a part of such a program. The text is from the release that Rust has, 1.2.5.
  if (target.endsWith('-musl'))
    add('musl 1.2.5 (MIT)', readFileSync(path.join(root, 'crates', cratesList[0], 'licenses/musl.txt'), 'utf8').trim())
}

/** Names and texts, from the files that come with every toolchain. Stops if one is missing. */
function standardLibrary(target) {
  const sysroot = run('rustc', '--print', 'sysroot').trim()
  const folder = path.join(sysroot, 'share/doc/rust')
  const read = file => readFileSync(path.join(folder, file), 'utf8').trim()
  const [own, ...others] = read('COPYRIGHT-library.html').split('<h3>📦 ')
  const find = (text, pattern) => {
    const found = text.match(pattern)?.[1]
    if (!found)
      throw new Error(`the notices of the standard library have no ${pattern}`)
    return found
  }

  const owner = find(own, /<code>\.<\/code>.*?<b>Copyright:<\/b> (.*?)<\/p>/s)
  const mit = read('licenses/MIT.txt')
  const placeholder = find(mit, /^Copyright \(c\) (<year> <copyright holders>)$/m)
  const notices = [
    [
      'The Rust standard library (MIT OR Apache-2.0)',
      mit.replace(placeholder, owner),
    ],
    [
      'The Unicode tables of the Rust standard library (Unicode-3.0)',
      read('licenses/Unicode-3.0.txt'),
    ],
  ]
  const blocksOf = (blocks, crate) => blocks.filter(block => block.replace(/-\d.*/s, '').replaceAll('-', '_') === crate.replaceAll('-', '_'))
  // Those of the whole toolchain: the file of the library lacks some of its crates.
  const ofToolchain = target === wasm
    ? []
    : read('COPYRIGHT.html').split('<h3>📦 ').slice(1)
  for (const crate of target === wasm
    ? inLibrary
    : cratesOfLibrary(sysroot, target)) {
    // Also the versions that only tests and tools of the library use: the file does not tell.
    let blocks = blocksOf(others, crate)
    if (blocks.length === 0)
      blocks = blocksOf(ofToolchain, crate)
    if (blocks.length === 0)
      throw new Error(`the notices of the standard library have no ${crate}`)
    for (const block of blocks) {
      const version = find(block, /^.+?-(\d.*?)<\/h3>/)
      const license = find(block, /<b>License:<\/b> (.*?)<\/p>/)
      // Without Apache-2.0, where there is a choice.
      const text = find(block, /<code>(?!LICENSE-APACHE)[^<]*<\/code><\/summary>\s*<pre>(.*?)<\/pre>/s)
      notices.push([
        `${crate} ${version} (${license})`,
        text.replace(/&#(\d+);/g, (_, code) => String.fromCodePoint(code)).trim(),
      ])
    }
  }
  return notices
}

/** The crates from others with which the standard library was built for this target. */
function cratesOfLibrary(sysroot, target) {
  const own = /^(?:alloc|compiler_builtins|core|panic_\w+|proc_macro|profiler_builtins|rustc_std_workspace_\w+|std|std_detect|sysroot|test|unwind)$/
  const crates = globSync('*.rlib', {
    cwd: path.join(sysroot, 'lib/rustlib', target, 'lib'),
  })
    .map(file => file.replace(/^lib(.*)-[^-]*$/, '$1'))
    .filter(crate => !own.test(crate))
    .sort()
  if (crates.length === 0)
    throw new Error(`the toolchain has no standard library for ${target}`)
  // A part of `compiler_builtins`
  return [...crates, 'libm']
}

function notice(folder, license) {
  // Also deeper: tables from others can have their licence beside them.
  const files = readdirSync(folder, { recursive: true })
    .filter(file => /^(?:copying|copyright|licen[cs]e|notice|unlicense)/i.test(path.basename(file)))
    .sort()
  const read = file => readFileSync(path.join(folder, file), 'utf8').trim()
  // Some crates have the text only at the start of their source.
  if (files.length === 0)
    return read('src/lib.rs').match(/^\/\*.*?permission notice.*?\*\//is)?.[0]
  // MIT is the shortest one, where a crate gives the choice. What is no choice stays.
  if (files.some(file => /mit/i.test(path.basename(file))))
    return files.filter(file => !/apache|unlicense/i.test(path.basename(file))).map(read).join('\n\n')
  // Under Apache-2.0, the names of the authors are often only in the sources.
  const authors = license === 'Apache-2.0'
    ? globSync('src/**/*.rs', { cwd: folder }).flatMap(file => read(file).match(/copyright (?:\(c\) )?\d{4}.*/gi) ?? [])
    : []
  return [
    ...new Set(authors),
  ].sort().concat('', files.map(read)).join('\n').trim()
}

if (import.meta.main) {
  const [crate] = process.argv.slice(2)
  const host = run('rustc', '-vV').match(/^host: (.*)$/m)[1]
  process.stdout.write(`${readFileSync(path.join(root, 'LICENSE'), 'utf8')}\n${licenses(crate, host)}`)
}
