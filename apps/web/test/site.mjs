import assert from 'node:assert/strict'
import process from 'node:process'
import * as playwright from 'playwright'
import { headersFor } from '../scripts/headers.mjs'
import { clouds } from './clouds.mjs'
import { askForUpdate, hashOf, startSite, waitForVersion } from './server.mjs'

void run()
async function run() {
  for (const name of process.argv.slice(2)) {
    const browser = await playwright[name].launch()
    const site = await startSite()
    const { files, origin, reader, requests } = site
    try {
      await clouds(browser, origin, files)
      const context = await browser.newContext()
      context.setDefaultTimeout(8000)
      const errors = []
      context.on('weberror', error => errors.push(error.error().message))
      const page = await context.newPage()
      await page.goto(origin)
      await page.locator('h1').waitFor()
      await page.evaluate(async () => {
        await navigator.serviceWorker.ready
      })
      await page.goto(origin)
      await page.waitForFunction(() => !!navigator.serviceWorker.controller)
      await page.locator('h1').waitFor()
      for (const url of [
        '/',
        reader,
        '/assets/unknown.js',
        '/?other',
      ]) {
        const response = await page.evaluate(async (url) => {
          const response = await fetch(url)
          return {
            status: response.status,
            headers: Object.fromEntries(response.headers),
          }
        }, url)
        if (url === '/' || url === reader) {
          for (const [header, value] of Object.entries(headersFor(url)))
            assert.equal(response.headers[header.toLowerCase()], value)
        }
        else {
          assert.equal(response.status, 404)
          assert(requests.includes(url))
        }
      }
      const second = await context.newPage()
      await second.goto(origin)
      await second.locator('h1').waitFor()
      const update = () => page.evaluate(async () => {
        const registration = await navigator.serviceWorker.ready
        await registration.update()
      })
      // The server has already removed the previous release's lazy chunks.
      const old = Array.from(files.keys()).find(url => url.startsWith('/assets/Toasts-'))
      const bytes = files.get(old)
      files.delete(old)
      files.set('/', String(files.get('/')).replace('<title>y3p', '<title>next'))
      site.release()
      site.broken = true
      await update()
      await page.evaluate(async () => {
        const worker = (await navigator.serviceWorker.ready).installing
        if (worker)
          await new Promise(resolve => worker.addEventListener('statechange', resolve, { once: true }))
      })
      assert.equal(await page.evaluate(async () => !!(await navigator.serviceWorker.ready).waiting), false)
      site.broken = false
      site.offline = true
      await page.goto(origin)
      await page.locator('h1').waitFor()
      assert.equal(await page.title(), 'y3p')
      await page.goto(`${origin}/?utm=1`)
      await page.locator('h1').waitFor()
      assert.equal(await page.title(), 'y3p')
      assert(!requests.includes('/?utm=1'))
      site.offline = false
      await page.evaluate(waitForVersion)
      assert.equal(await second.title(), 'y3p')
      const oldHash = await second.evaluate(async url => new Uint8Array(await crypto.subtle.digest('SHA-256', await (await fetch(url)).arrayBuffer())).toHex(), old)
      assert.equal(oldHash, hashOf(bytes))
      await second.evaluate(() => {
        navigator.serviceWorker.addEventListener('message', (event) => {
          if (event.data === 'save')
            sessionStorage.saved = 'yes'
        })
      })
      // Another tab cannot save.
      await second.evaluate(() => {
        const { postMessage } = MessagePort.prototype
        window.allow = () => MessagePort.prototype.postMessage = postMessage
        MessagePort.prototype.postMessage = function () {
          postMessage.call(this, false)
        }
      })
      assert.equal(await page.evaluate(askForUpdate), false)
      assert.equal(await second.title(), 'y3p')
      await second.evaluate(() => void window.allow())
      await page.evaluate(askForUpdate).catch(() => {})
      for (const tab of [page, second]) {
        await tab.waitForFunction(() => document.title === 'next')
        await tab.locator('h1').waitFor()
      }
      assert.equal(await second.evaluate(() => sessionStorage.saved), 'yes')
      site.offline = true
      await page.goto(origin)
      await page.locator('h1').waitFor()
      assert.deepEqual(errors, [])
      process.stdout.write(`${name} passed\n`)
    }
    finally {
      site.close()
      await browser.close()
    }
  }
}
