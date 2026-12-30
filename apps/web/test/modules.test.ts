import { afterEach, expect, it, vi } from 'vitest'
import { checkHeaders, headers } from '../scripts/headers.mjs'
import { checkBrowser } from '../src/check.js'
import { installation, safariSteps } from '../src/install'
import { versions } from '../src/versions'

vi.mock('../src/workers', () => ({ serviceWorkerURL: '/sw.js' }))
afterEach(() => vi.unstubAllGlobals())

it('refuses a missing header, a wider policy or a path without its rule', () => {
  checkHeaders(headers)
  for (const change of ['  Referrer-Policy: no-referrer', 'default-src \'none\';', '/reader/*'])
    expect(() => checkHeaders(headers.replace(change, ''))).toThrow()
})

it('names the browser floor and missing APIs before Vue starts', () => {
  const app = { textContent: '' }
  vi.stubGlobal('window', {})
  vi.stubGlobal('document', {
    getElementById: () => app,
  })
  vi.stubGlobal('navigator', { userAgent: 'Version/25 Safari/605', language: 'de-DE' })
  checkBrowser({ de: 'Fehlt' })
  expect(app.textContent).toMatch(/^Fehlt: Safari 26, .*IndexedDB.*OPFS/)
})

it('distinguishes a Mac from an iPad requesting the desktop site', () => {
  const safari = 'Macintosh Version/26 Safari/605'
  expect(safariSteps(safari, 0)).toBe('dock')
  expect(safariSteps(safari, 5)).toBe('home')
  expect(safariSteps('iPhone', 1)).toBe('home')
  expect(safariSteps('Macintosh Chrome/157 Safari/537', 0)).toBe('none')
})

it('uses an install prompt only once and notices installation', () => {
  const page = new EventTarget()
  vi.stubGlobal('window', page)
  vi.stubGlobal('matchMedia', () => Object.assign(new EventTarget(), { matches: false }))
  const { state, install } = installation()
  const prompt = vi.fn()
  page.dispatchEvent(Object.assign(new Event('beforeinstallprompt'), { prompt }))
  expect(state.value).toBe('prompt')
  void install()
  void install()
  expect(prompt).toHaveBeenCalledOnce()
  page.dispatchEvent(new Event('appinstalled'))
  expect(state.value).toBe('installed')
})

it('acknowledges a save only after it finishes and vetoes an update on failure', async () => {
  const workers = new EventTarget()
  vi.stubGlobal('navigator', { serviceWorker: workers })
  const save = Promise.withResolvers<void>()
  versions(vi.fn().mockReturnValueOnce(save.promise).mockRejectedValueOnce(new Error('disk')))
  const postMessage = vi.fn()
  const ask = () => workers.dispatchEvent(Object.assign(new Event('message'), {
    data: 'save',
    ports: [
      { postMessage },
    ],
  }))
  ask()
  expect(postMessage).not.toHaveBeenCalled()
  save.resolve()
  await save.promise
  expect(postMessage).toHaveBeenCalledWith(true)
  ask()
  await Promise.resolve()
  expect(postMessage).toHaveBeenLastCalledWith(false)
})
