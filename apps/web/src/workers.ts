import type { GivenModule } from '@local/app/import/serve'
import vaultUrl from '@local/app/vault/worker?worker&url'
import wasm from '../../../packages/import/pkg/import_bg.wasm?url'
import importUrl from './import-worker.ts?worker&url'

const urls = { vault: vaultUrl, import: importUrl, service: '/sw.js' }

/** The only Trusted Types policy that the pages allow. It accepts exactly the addresses of our own workers. */
const policy = window.trustedTypes?.createPolicy('y3p-workers', {
  createScriptURL(url) {
    if (!Object.values(urls).includes(url))
      throw new TypeError('Not one of our workers')
    return url
  },
})

/** The types of `Worker` do not know yet that it takes such an address. */
function trusted(name: keyof typeof urls): string {
  return (policy?.createScriptURL(urls[name]) ?? urls[name]) as unknown as string
}

export const serviceWorkerURL = trusted('service')

let reading: Promise<WebAssembly.Module | null> | undefined
/** Once for all import workers. After a failure, the next one tries it again. */
function readModule(): Promise<WebAssembly.Module | null> {
  return reading ??= WebAssembly.compileStreaming(fetch(wasm)).catch(() => {
    reading = undefined
    return null
  })
}

export function startWorker(name: 'vault' | 'import'): Worker {
  const worker = new Worker(trusted(name), { type: 'module', name })
  if (name === 'import')
    void readModule().then(module => worker.postMessage({ module } satisfies GivenModule))
  return worker
}
