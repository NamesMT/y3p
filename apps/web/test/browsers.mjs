import { spawnSync } from 'node:child_process'
import path from 'node:path'
import process from 'node:process'

function run(command, args) {
  const result = spawnSync(command, args, { stdio: 'inherit' })
  if (result.error)
    throw result.error
  if (result.status !== 0)
    process.exit(result.status ?? 1)
}

const scripts = ['test/site.mjs', 'test/app.mjs']
for (const script of scripts)
  run(process.execPath, [script, 'chromium'])
run(process.execPath, ['test/logins.mjs'])
if (spawnSync('docker', ['info'], { stdio: 'ignore' }).status !== 0)
  throw new Error('Firefox and WebKit need Docker. Install it and start the daemon.')
for (const script of scripts) {
  run('docker', [
    'run',
    '--rm',
    '--network',
    'none',
    '--ipc=host',
    '-v',
    `${path.resolve('../..', 'node_modules')}:/repo/node_modules:ro`,
    '-v',
    `${path.resolve('../../locals/app')}:/repo/locals/app:ro`,
    '-v',
    `${path.resolve('../../locals/tsconfig')}:/repo/locals/tsconfig:ro`,
    '-v',
    `${path.resolve('../../tools/sync-lab')}:/repo/tools/sync-lab:ro`,
    '-v',
    `${process.cwd()}:/repo/apps/web:ro`,
    '-w',
    '/repo/apps/web',
    'mcr.microsoft.com/playwright:v1.66.1-noble',
    'node',
    script,
    'firefox',
    'webkit',
  ])
}
