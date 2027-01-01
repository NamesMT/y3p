import type { Browser, Page } from '@local/browser-tests'
import { readFileSync } from 'node:fs'
import path from 'node:path'
import { launch } from '@local/browser-tests'
import { afterAll, beforeAll, describe, expect, it, vi } from 'vitest'
import { hasTitle, press, shows } from './daily-help'

// The built extension in headless Chrome. Needs `build` and `build:test`: `pnpm run test:browser` makes both.

const ID = 'jdinbnhdmjdijmhglhphihcplkpapakl'

it('is the same extension in both builds', () => {
  const [shipped, test] = ['dist', 'dist-test'].map(folder =>
    JSON.parse(readFileSync(path.resolve(import.meta.dirname, '..', folder, 'manifest.json'), 'utf8')))
  // Only the test build always has a client id for Google.
  const withGoogle = [
    ...new Set([...shipped.optional_permissions, 'identity']),
  ]
  expect(test).toEqual({ ...shipped, optional_permissions: withGoogle })
})

describe.each(['157', 'current'] as const)('in Chrome %s', (version) => {
  describe('the shipped build', () => {
    let browser: Browser
    beforeAll(async () => {
      browser = await launch({ extension: 'shipped', chrome: version })
    })
    afterAll(() => browser?.close())

    it('has the id that its key gives', () => {
      expect(browser.id).toBe(ID)
    })

    it('opens the popup by a click on its button, and Escape closes it', async () => {
      const site = await browser.site({ '/': 'A page' })
      await browser.click(await browser.page(site.url('/')))
      const popup = await browser.popup()
      await hasTitle(popup, 'Welcome to y3p')
      // Chrome gives it its size a moment after it opens.
      await expect.poll(() => popup.eval(() => [innerWidth, innerHeight])).toEqual([420, 560])

      // The control for all tests of Escape: with nothing open, it closes the popup.
      await popup.key('Escape')
      await popup.closed()
    })

    it('draws the full page', async () => {
      const page = await browser.page('vault.html')
      await hasTitle(page, 'Welcome to y3p')
      // The theme and the fonts of all looks, from the package: the policy lets them in.
      expect(await page.eval(() => getComputedStyle(document.body).backgroundColor)).toBe('rgb(251, 241, 234)')
      expect(await page.eval(() => document.fonts.ready.then(() =>
        Array.from(document.fonts, ({ status }) => status).filter(status => status === 'loaded').length))).toBe(3)
    })

    it('offers automatic passkey detection before the first vault and leaves it off on refusal', async () => {
      const page = await browser.page('vault.html')
      await shows(page, 'Enable always-on site access')
      const enabled = () => page.eval(() => document.querySelector('[role=switch]')?.ariaChecked)
      expect(await enabled()).toBe('false')
      await page.eval(() => {
        chrome.permissions.request = (async () => false) as typeof chrome.permissions.request
      })
      await press(page, 'Enable always-on site access')
      await shows(page, 'didn’t grant access')
      expect(await enabled()).toBe('false')
      expect(await page.eval(() => chrome.scripting.getRegisteredContentScripts())).toEqual([])
      await page.close()
    })

    it('runs the background worker', async () => {
      const background = await browser.background()
      expect(await background.eval(() => chrome.runtime.id)).toBe(ID)
    })
  })

  describe('the build for tests', () => {
    let browser: Browser
    let page: Page
    beforeAll(async () => {
      browser = await launch({ extension: 'test', chrome: version })
      page = await browser.page('test.html')
      await vi.waitFor(async () => expect(await page.eval(() => 'modules' in globalThis)).toBe(true))
    })
    afterAll(() => browser?.close())

    it('makes a vault in the vault worker, and opens it', async () => {
      const views = await page.eval(async () => {
        const vaults = modules.openVaults()
        await vaults.create({
          name: 'Home',
          device: 'Laptop',
          password: modules.toUtf8('correct horse battery staple'),
        })
        return vaults.views.value
      })
      expect(views).toEqual([
        expect.objectContaining({ number: 1, name: 'Home', open: true }),
      ])
    })

    it('starts the import worker, and that of the tests', async () => {
      await page.eval(() => {
        modules.workers.startWorker('import')
        modules.startTestWorker()
      })
      await page.worker('import')
      const worker = await page.worker('tests')
      await expect.poll(() => worker.eval(() => 'workerModules' in globalThis)).toBe(true)
    })

    it('sends no form to another address', async () => {
      const site = await browser.site({ '/': 'A page' })
      await page.eval((action) => {
        const form = document.createElement('form')
        form.action = action
        form.append('secret')
        document.body.append(form)
        form.submit()
      }, site.url('/'))
      expect(await page.violation()).toContain(`form-action 'none'`)
      expect(site.requests).toEqual([])
    })

    it('refuses eval', async () => {
      // eslint-disable-next-line no-eval
      await expect(page.eval(() => (0, eval)('1 + 1'))).rejects.toThrow('EvalError')
      expect(await page.violation()).toContain('TrustedScript')
    })

    it('refuses v-html', async () => {
      const drawn = await page.eval(() => {
        const { createApp, h } = modules.vue
        const place = document.createElement('div')
        try {
          // What Vue makes of `<p v-html="text" />`
          createApp(() => h('p', { innerHTML: '<b>drawn</b>' })).mount(place)
        }
        catch {}
        return place.textContent
      })
      expect(drawn).toBe('')
      expect(await page.violation()).toContain('TrustedHTML')
    })

    it('refuses a worker from a blob: address', async () => {
      await expect(page.eval(() => {
        const script = new Blob(['postMessage(1)'], { type: 'text/javascript' })
        return void new Worker(URL.createObjectURL(script))
      })).rejects.toThrow('TrustedScriptURL')
      expect(await page.violation()).toContain('TrustedScriptURL')
    })

    it('makes no policy for other workers', async () => {
      await expect(page.eval(() => {
        window.trustedTypes!.createPolicy('another', {
          createScriptURL: url => url,
        })
      })).rejects.toThrow('another')
      expect(await page.violation()).toContain('another')
    })
  })
})
