#!/usr/bin/env node
/**
 * Runs all fuzz targets in `crates/y3p-core/fuzz` and `crates/y3p-import/fuzz`, starting from their
 * seeds and from what earlier runs found. Needs cargo-fuzz.
 *
 * usage: fuzz.mjs [seconds per target] [targets at the same time] [only this crate]
 *
 * An input that fails is left in the folder `artifacts` there. Make it a fixed test before repairing what
 * it found.
 */
import { execFileSync, spawn } from 'node:child_process'
import { once } from 'node:events'
import { readFileSync } from 'node:fs'
import { availableParallelism } from 'node:os'
import path from 'node:path'
import process from 'node:process'

const [seconds = 60, jobs = Math.max(1, Math.min(8, availableParallelism() >> 1))] = process.argv.slice(2, 4).map(Number)
const crates = process.argv[4]
  ? [process.argv[4]]
  : ['y3p-core', 'y3p-import']
// Works with the stable compiler. The code has no `unsafe` for a sanitizer to look at.
const options = ['--sanitizer', 'none']

const waiting = crates.flatMap((crate) => {
  const cwd = path.join(import.meta.dirname, '../crates', crate, 'fuzz')
  execFileSync('cargo', [
    'run',
    '--quiet',
    '--locked',
    '--example',
    'seeds',
  ], { cwd, stdio: 'inherit' })
  execFileSync('cargo', ['fuzz', 'build', ...options], { cwd, stdio: 'inherit' })
  const targets = execFileSync('cargo', ['fuzz', 'list'], { cwd, encoding: 'utf8' }).split('\n').filter(Boolean)
  return targets.map(target => ({ cwd, target }))
})

const failed = []
async function run({ cwd, target }) {
  const limits = [`-max_total_time=${seconds}`, '-timeout=10']
  const child = spawn('cargo', [
    'fuzz',
    'run',
    ...options,
    target,
    '--',
    ...limits,
  ], { cwd })
  let output = ''
  for (const stream of [child.stdout, child.stderr])
    stream.on('data', data => output += data)
  const [status] = await once(child, 'close')
  const lines = output.trimEnd().split('\n')
  if (status === 0) {
    const last = lines.findLast(line => line.includes(' cov: '))
    console.log(`${target}: ${last?.trim()}`)
  }
  else {
    failed.push(target)
    console.error(`${target} failed:\n${lines.slice(-60).join('\n')}`)
    // In CI the file itself is gone afterwards.
    const [, file] = output.match(/Test unit written to (\S+)/) ?? []
    if (file)
      console.error(`The input in base64:\n${readFileSync(path.resolve(cwd, file), 'base64')}`)
  }
}

await Promise.all(Array.from({ length: jobs }, async () => {
  for (let next = waiting.shift(); next; next = waiting.shift())
    await run(next)
}))
if (failed.length > 0) {
  console.error(`[fuzz] failed: ${failed.join(', ')}`)
  process.exitCode = 1
}
