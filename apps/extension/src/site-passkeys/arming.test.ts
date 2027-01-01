import { afterEach, beforeEach, expect, it, vi } from 'vitest'

/** What `chrome.storage.local` has, whether the browser gave the permission, and the scripts for new pages */
let saved: Record<string, unknown>
let granted: boolean
let scripts: string[]
let onRead: () => Promise<void>

beforeEach(() => {
  saved = {}
  granted = true
  scripts = []
  onRead = async () => {}
  vi.stubGlobal('chrome', {
    permissions: {
      request: async () => granted,
      contains: async () => granted,
      getAll: async () => ({}),
      remove: async () => !(granted = false),
    },
    storage: {
      local: {
        async get() {
          const values = { ...saved }
          await onRead()
          return values
        },
        set: async (values: object) => void Object.assign(saved, values),
        remove: async (name: string) => void delete saved[name],
      },
      session: {
        get: async () => ({}),
      },
    },
    tabs: {
      query: async () => [],
    },
    scripting: {
      getRegisteredContentScripts: async () => scripts.map(id => ({ id })),
      registerContentScripts: async (values: { id: string }[]) => void scripts.push(...values.map(({ id }) => id)),
      unregisterContentScripts: async ({ ids }: { ids: string[] }) => void (scripts = scripts.filter(id => !ids.includes(id))),
    },
  })
})
afterEach(() => vi.unstubAllGlobals())

it('keeps the new switch when the permission event reads the old value', async () => {
  const reading = Promise.withResolvers<void>()
  const resume = Promise.withResolvers<void>()
  onRead = async () => {
    onRead = async () => {}
    reading.resolve()
    await resume.promise
  }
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
  expect(saved.passkeysEverywhere).toBe(true)
  expect(scripts).toEqual([
    'every-bridge',
    'every-page',
    'quick-field',
    'save-login',
  ])

  granted = false
  await updateScripts()
  expect(saved.passkeysEverywhere).toBeUndefined()
  expect(scripts).toEqual([])
})

it('offers to save logins only after a click that showed the switch', async () => {
  const { savesLogins, setEverywhere, setSavesLogins, updateScripts, wouldSaveLogins } = await import('./arming')
  // Turned on before y3p could do that
  saved.passkeysEverywhere = true
  await updateScripts()
  expect(await wouldSaveLogins()).toBe(false)
  expect(scripts).not.toContain('save-login')
  await setSavesLogins(true)
  expect(scripts).toContain('save-login')

  // Off from the start
  await setEverywhere(false)
  granted = true
  saved = {}
  expect(await wouldSaveLogins()).toBe(true)
  await setSavesLogins(false)
  await setEverywhere(true)
  expect(await savesLogins()).toBe(false)
  expect(scripts).toEqual(['every-bridge', 'every-page', 'quick-field'])
})

it('leaves nothing behind when turning the access on fails', async () => {
  const { setEverywhere } = await import('./arming')
  const { registerContentScripts } = chrome.scripting
  chrome.scripting.registerContentScripts = async (values: chrome.scripting.RegisteredContentScript[]) => {
    if (values[0]!.id === 'save-login')
      throw new Error('full')
    await registerContentScripts(values)
  }
  await expect(setEverywhere(true)).rejects.toThrow('full')
  expect(saved.passkeysEverywhere).toBeUndefined()
  expect(scripts).toEqual([])
  expect(granted).toBe(false)

  granted = true
  chrome.storage.local.remove = async () => {
    throw new Error('full')
  }
  await expect(setEverywhere(false)).rejects.toThrow('full')
  expect(granted).toBe(false)
})
