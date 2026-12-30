#!/usr/bin/env node
// Runs `test/long`: `pnpm -F @local/extension test:long [minutes] [users] [seed]`. It uses the build for tests, so
// run `pnpm run build:test` before. Without a seed, it takes a new one, and says which.
import { spawn } from 'node:child_process'
import { once } from 'node:events'
import process from 'node:process'

const [minutes = '10', users = '1', seed = String(1 + Date.now() % 1e6)] = process.argv.slice(2).filter(arg => arg !== '--')
if (![minutes, users, seed].every(arg => Number(arg) > 0)) {
  console.error('Usage: test:long [minutes] [users] [seed]')
  process.exit(2)
}
console.warn(`To repeat this: pnpm -F @local/extension test:long ${minutes} ${users} ${seed}`)
const codes = await Promise.all(Array.from({
  length: Number(users),
}, async (_, i) => {
  const child = spawn('vitest', [
    'run',
    '--project',
    'long',
    '--disable-console-intercept',
  ], {
    stdio: ['ignore', 'inherit', 'inherit'],
    env: {
      ...process.env,
      LONG_MINUTES: minutes,
      LONG_SEED: String(Number(seed) + i),
    },
  })
  return (await once(child, 'exit'))[0]
}))
process.exit(codes.every(code => code === 0)
  ? 0
  : 1)
