import { readFileSync, writeFileSync } from 'node:fs'
import path from 'node:path'
import process from 'node:process'
import { build } from 'vite'

const root = path.resolve(import.meta.dirname, '..')

/** A small extension around the pages of `dev`, with the policy of the real one. */
export const extension = path.join(root, 'dist-test')

const once = globalThis as { built?: Promise<void> }

/** Vitest calls this before all tests, for each project in its configuration. */
export function setup(): Promise<void> {
  return once.built ??= make()
}

async function make(): Promise<void> {
  const { NODE_ENV } = process.env
  process.env.NODE_ENV = 'production'
  try {
    await build({
      configFile: path.join(root, 'vite.config.ts'),
      logLevel: 'warn',
    })
  }
  finally {
    process.env.NODE_ENV = NODE_ENV
  }

  const real = JSON.parse(readFileSync(path.join(root, '../../apps/extension/test/manifest.expected.json'), 'utf8'))
  writeFileSync(path.join(extension, 'manifest.json'), JSON.stringify({
    manifest_version: 3,
    name: 'y3p interface',
    version: '0',
    content_security_policy: real.content_security_policy,
    action: { default_popup: 'popup.html' },
  }))
}
