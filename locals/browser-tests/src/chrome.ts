import { execFileSync } from 'node:child_process'
import { createHash } from 'node:crypto'
import { existsSync, mkdirSync, mkdtempSync, renameSync, rmSync, writeFileSync } from 'node:fs'
import { homedir } from 'node:os'
import path from 'node:path'
import process from 'node:process'

/** The oldest version that has everything: see `docs/chrome-versions.md`. */
const VERSION = '157.0.8103.78'
/** Of the zip below. It was taken from a download whose MD5 was the one that Google's storage gives. */
const SHA256 = '9223832977a13db3646201b1341c1f9cf08afa3ceae92540116d7b0c062364fb'
const ADDRESS = `https://storage.googleapis.com/chrome-for-testing-public/${VERSION}/linux64/chrome-linux64.zip`

const cache = path.join(homedir(), '.cache/y3p')
const folder = path.join(cache, 'chrome-157')

/** Where the program of Chrome 157 is. Downloads it once, about 200 MB, and needs `unzip`. */
export async function chrome157(): Promise<string> {
  const program = path.join(folder, 'chrome')
  if (existsSync(program))
    return program
  if (process.platform !== 'linux' || process.arch !== 'x64')
    throw new Error('The tests know Chrome 157 only for Linux on x64')

  console.warn(`Downloading Chrome ${VERSION} into ${folder}`)
  const response = await fetch(ADDRESS)
  if (!response.ok)
    throw new Error(`${ADDRESS}: ${response.status}`)
  const zip = new Uint8Array(await response.arrayBuffer())
  const found = createHash('sha256').update(zip).digest('hex')
  if (found !== SHA256)
    throw new Error(`${ADDRESS} has the SHA-256 ${found}, not ${SHA256}`)

  // Unpacked beside its place and then renamed, so that half a browser is never taken for a whole one.
  mkdirSync(cache, { recursive: true })
  const unpacked = mkdtempSync(path.join(cache, 'download-'))
  try {
    const file = path.join(unpacked, 'chrome.zip')
    writeFileSync(file, zip)
    execFileSync('unzip', ['-q', file, '-d', unpacked])
    try {
      renameSync(path.join(unpacked, 'chrome-linux64'), folder)
    }
    catch (error) {
      // The tests of another package were faster.
      if (!existsSync(program))
        throw error
    }
  }
  finally {
    rmSync(unpacked, { recursive: true, force: true })
  }
  return program
}

/** Vitest calls this once before all tests, as a `globalSetup`, so that no test waits for a download. */
export async function setup(): Promise<void> {
  await chrome157()
}
