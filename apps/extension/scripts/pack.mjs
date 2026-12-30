// Makes what a person gets of the extension, in `packed`: a folder to load unpacked, the same as a zip, and the
// SHA-256 of each file. `run pack` builds before, and never
// from a cache: that would leave old files in `dist`, and check nothing. With `--store`, it makes only a zip for the Chrome Web Store.
import { Buffer } from 'node:buffer'
import { createHash } from 'node:crypto'
import fs from 'node:fs'
import path from 'node:path'
import process from 'node:process'
import { createZip } from '@aklinker1/zero-zip'
import { filesIn } from './check-build.mjs'

const app = path.resolve(import.meta.dirname, '..')
const dist = path.join(app, 'dist')
const packed = path.join(app, 'packed')
const forStore = process.argv.includes('--store')

const { version } = JSON.parse(fs.readFileSync(path.join(dist, 'manifest.json'), 'utf8'))
const files = filesIn(dist).map(file => [
  file.replaceAll(path.sep, '/'),
  contentOf(file),
])

/** The store knows the id of the extension, and refuses a zip that has a `key`. */
function contentOf(file) {
  const bytes = fs.readFileSync(path.join(dist, file))
  if (!forStore || file !== 'manifest.json')
    return bytes
  const { key, ...manifest } = JSON.parse(bytes.toString())
  return Buffer.from(JSON.stringify(manifest))
}

/** Without times, so that the same files always give the same zip. */
async function zipOf(folder) {
  const zip = createZip()
  files.forEach(([file, bytes]) => zip.addFile(folder + file, bytes))
  return await zip.toBuffer()
}

// Nothing old may stay in it. Only what this makes is deleted.
const folder = path.join(packed, 'y3p')
const name = `y3p-${version}${forStore ? '-store' : ''}.zip`
fs.mkdirSync(packed, { recursive: true })
const zip = await zipOf(forStore ? '' : 'y3p/')
fs.writeFileSync(path.join(packed, name), zip)

if (!forStore) {
  fs.rmSync(folder, { recursive: true, force: true })
  fs.cpSync(dist, folder, { recursive: true })
  const sums = [
    [name, zip],
    ...files.map(([file, bytes]) => [`y3p/${file}`, bytes]),
  ].map(([file, bytes]) => `${createHash('sha256').update(bytes).digest('hex')}  ${file}\n`).join('')
  // `sha256sum -c SHA256SUMS` reads it.
  fs.writeFileSync(path.join(packed, 'SHA256SUMS'), sums)
  console.log(`${sums}\nFolder: ${folder}`)
}
console.log(`Zip: ${path.join(packed, name)}`)
