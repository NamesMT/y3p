import importUrl from '@local/app/import/import-worker?worker&url'
import vaultUrl from '@local/app/vault/worker?worker&url'

const urls = { vault: vaultUrl, import: importUrl }

const trustedTypes = window.trustedTypes!

/**
 * The only Trusted Types policy that the pages allow. It accepts exactly the addresses of our own workers.
 * Vue would ask for one of its own: the build takes that out. So Chrome refuses `v-html`.
 */
const policy = trustedTypes.createPolicy('y3p-workers', {
  createScriptURL(url) {
    if (!Object.values(urls).includes(url))
      throw new TypeError('Not one of our workers')
    return url
  },
})

export function startWorker(name: keyof typeof urls): Worker {
  const url = policy.createScriptURL(urls[name])
  const started = import.meta.env.DEV
    ? inDevelopment(url)
    : url
  // The types of `Worker` do not know yet that it takes such an address.
  return new Worker(started as unknown as string, { type: 'module', name })
}

/**
 * With WXT's development server, a page crashes when it starts a worker from the address of that server.
 * So the worker is a small script of the page that imports it. This can go when
 * https://github.com/wxt-dev/wxt/issues/2599 is repaired. `wxt.config.ts` allows the policy only there.
 */
function inDevelopment(url: TrustedScriptURL): TrustedScriptURL {
  const address = new URL(url.toString(), import.meta.url)
  const script = new Blob([`import ${JSON.stringify(address)}`], { type: 'text/javascript' })
  return trustedTypes
    .createPolicy('y3p-development', {
      createScriptURL: url => url,
    })
    .createScriptURL(URL.createObjectURL(script))
}
