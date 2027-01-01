import { afterEach, expect, it, vi } from 'vitest'

afterEach(() => vi.unstubAllGlobals())

it('keeps the new switch when the permission event reads the old value', async () => {
  const reading = Promise.withResolvers<void>()
  const resume = Promise.withResolvers<void>()
  let first = true
  let saved = false
  let granted = true
  let scripts: chrome.scripting.RegisteredContentScript[] = []
  vi.stubGlobal('chrome', {
    permissions: {
      request: async () => granted,
      contains: async () => granted,
    },
    storage: {
      local: {
        async get() {
          const passkeysEverywhere = saved
          if (first) {
            first = false
            reading.resolve()
            await resume.promise
          }
          return { passkeysEverywhere }
        },
        async set(value: { passkeysEverywhere: boolean }) { saved = value.passkeysEverywhere },
        async remove() { saved = false },
      },
      session: {
        get: async () => ({}),
      },
    },
    tabs: {
      query: async () => [],
    },
    scripting: {
      getRegisteredContentScripts: async () => scripts,
      registerContentScripts: async (values: typeof scripts) => { scripts.push(...values) },
      unregisterContentScripts: async ({ ids }: { ids: string[] }) => { scripts = scripts.filter(script => !ids.includes(script.id)) },
    },
  })
  const { setEverywhere, updateScripts } = await import('./arming')
  const event = updateScripts()
  await reading.promise
  const click = setEverywhere(true)
  // Let the click reach the scripts lock before the event continues.
  try {
    await vi.waitFor(async () => expect((await navigator.locks.query()).pending?.some(lock => lock.name === 'passkey-scripts')).toBe(true))
  }
  finally {
    resume.resolve()
  }
  await event
  expect(await click).toBe(true)
  expect(saved).toBe(true)
  expect(scripts.map(script => script.id)).toEqual(['every-bridge', 'every-page', 'quick-field'])

  granted = false
  await updateScripts()
  expect(saved).toBe(false)
  expect(scripts).toEqual([])
})
