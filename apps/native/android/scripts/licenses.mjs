import process from 'node:process'
import { block, text, writeLicenses } from '../../scripts/licenses.mjs'

const [targets, ...dependencies] = process.argv.slice(2)
// All under Apache-2.0
const known = /^(?:androidx\.[\w.]+|org\.jetbrains(?:\.kotlinx?)?|com\.google\.guava|com\.getkeepsafe\.relinker|net\.java\.dev\.jna|org\.jspecify):/
const libraries = dependencies.filter(name => !name.startsWith('io.flutter:')).sort()
const unknown = libraries.filter(name => !known.test(name))
if (unknown.length) {
  console.error(`Nobody has said what the licence is of: ${unknown.join(', ')}`)
  process.exit(1)
}

writeLicenses(targets.split(','), [
  block(libraries.map(name => `${name} (Apache-2.0)`), text('apache-2.0')),
  block(['libffi, in JNA (MIT)'], text('libffi')),
])
