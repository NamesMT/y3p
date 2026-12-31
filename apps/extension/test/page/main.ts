import type { WebNotices } from '@local/app/page/web'
import { usePlatform } from '@local/app/platform'
import * as marks from '@local/app/vault/marks'
import vaultUrl from '@local/app/vault/worker?worker&url'
import { useLanguage } from '@local/locales'
import { toUtf8 } from '@y3p/core'
import { createApp, effectScope, h, ref } from 'vue'
import stoppableUrl from './vault.ts?worker&url'
import testsUrl from './worker.ts?worker&url'

declare global {
  /** For the browser tests: what they use of the extension. */
  // eslint-disable-next-line vars-on-top
  var modules: Awaited<ReturnType<typeof load>>
}

// The pages allow one Trusted Types policy, and `src/workers.ts` makes it. Here it also accepts the workers of
// the tests, so that nothing in `src/` has to know of them.
const trustedTypes = window.trustedTypes!
const createPolicy = trustedTypes.createPolicy.bind(trustedTypes)
let policy: Pick<TrustedTypePolicy, 'createScriptURL'>
let isStoppable = false
let firstStop = ''
trustedTypes.createPolicy = ((name: string, rules?: TrustedTypePolicyOptions) => {
  if (name !== 'y3p-workers')
    return createPolicy(name, rules)
  const createScriptURL = (url: string) => {
    if (url === testsUrl)
      return url
    return isStoppable && url === vaultUrl
      ? stoppableUrl + firstStop
      : rules!.createScriptURL!(url)
  }
  return policy = createPolicy(name, { createScriptURL })
}) as typeof createPolicy

async function load() {
  // After the lines above: it has `src/workers.ts`.
  const { platform } = await import('../../src/platform')
  usePlatform(platform)
  await useLanguage('en')
  return {
    vue: { createApp, effectScope, h, ref },
    workers: await import('../../src/workers'),
    ...await import('@local/app/backup/export'),
    ...await import('../../src/capture'),
    ...await import('@local/app/clipboard'),
    ...await import('@local/app/drafts'),
    ...await import('../../src/fill/entry'),
    ...await import('../../src/fill/line'),
    ...await import('@local/app/fill/match'),
    ...await import('../../src/fill/problem'),
    ...await import('../../src/fill/remember'),
    ...await import('../../src/fill/start'),
    ...await import('@local/app/import/camera'),
    ...await import('@local/app/import/kit'),
    ...await import('@local/app/import/parts'),
    ...await import('../../src/import/picture'),
    ...await import('@local/app/import/reader'),
    ...await import('@local/app/import/review'),
    ...await import('@local/app/session/keys'),
    ...await import('../../src/background/read'),
    ...await import('@local/app/settings'),
    ...await import('../../src/permissions'),
    ...await import('../../src/site-passkeys/arming'),
    ...await import('../../src/site-passkeys/waiting'),
    ...await import('@local/app/site-passkeys/known'),
    ...await import('../../src/useFill'),
    ...await import('@local/app/useLocked'),
    ...await import('@local/app/vault/client'),
    ...await import('@local/app/vault/locked'),
    ...await import('@local/app/vault/texts'),
    toUtf8,
    /** The full page, with what only the web app gives it */
    async startWeb(web: WebNotices) {
      const [{ start }, { default: page }] = await Promise.all([
        import('@local/app/start'),
        import('@local/app/page/Page.vue'),
      ])
      await start(platform, page, { web })
    },
    /** From now on, each vault worker is that of `vault.ts`. */
    stoppable: () => void (isStoppable = true),
    /** Those that start from now on stop there. For a worker that has only one call. */
    stopNew: (step: string) => void (firstStop = `#${encodeURIComponent(step)}`),
    /** Starts `worker.ts`, which has the modules that need a dedicated worker. */
    startTestWorker() {
      const url = policy.createScriptURL(testsUrl)
      const worker = new Worker(url as unknown as string, { type: 'module', name: 'tests' })
      // Workers have no `chrome.*`: the page keeps the marks of the store for them.
      worker.onmessage = async ({ data, ports }) => {
        if (data.call)
          return ports[0]!.postMessage(await (marks[data.call as keyof typeof marks] as (...args: unknown[]) => unknown)(...data.args))
        const area = chrome.storage[data.area as 'session' ?? 'local']
        if (data.write)
          await area.set({ [data.write]: data.value })
        const { [data.read]: found = null } = data.read
          ? await area.get<Record<string, unknown>>(data.read)
          : {}
        ports[0]!.postMessage(found)
      }
      return worker
    },
  }
}

load().then(loaded => globalThis.modules = loaded)
