import assert from 'node:assert/strict'
import http from 'node:http'
import { build, runnerImport } from 'vite'

export async function clouds(browser, origin, files) {
  const { module: { FakeDrive } } = await runnerImport('@local/sync-lab/fake-drive', { configFile: false })
  const { module: { FakeOneDrive } } = await runnerImport('@local/sync-lab/fake-onedrive', { configFile: false })
  const { output } = await build({
    configFile: false,
    logLevel: 'error',
    define: {
      'import.meta.env.VITE_GOOGLE_CLIENT_ID': '"invented"',
      'import.meta.env.VITE_MICROSOFT_CLIENT_ID': '"invented"',
    },
    build: {
      write: false,
      target: 'esnext',
      rolldownOptions: { input: 'test/cloud-page.js' },
    },
  })
  files.set('/clouds.html', '<button id="googleDrive">Google</button><button id="oneDrive">Microsoft</button><button id="cancel">Cancel</button><script type="module" src="/assets/clouds.js"></script>')
  const google = await FakeDrive.start()
  const microsoft = await FakeOneDrive.start()
  // Both services live on another origin. Commit a page there before redirecting so COOP severs the opener.
  const provider = http.createServer((request, response) => {
    const isMicrosoft = request.url.startsWith('/common/')
    const fake = isMicrosoft ? microsoft : google
    const host = isMicrosoft ? 'login.microsoftonline.com' : 'accounts.google.com'
    request.pipe(http.request(fake.address + request.url, {
      method: request.method,
      headers: { ...request.headers, host },
    }, (answer) => {
      if (answer.statusCode === 302) {
        response.writeHead(200, { 'content-type': 'text/html' })
        response.end(`<a href="${answer.headers.location}">Continue</a>`)
        answer.resume()
        return
      }
      response.writeHead(answer.statusCode, answer.headers)
      answer.pipe(response)
    }))
  })
  const context = await browser.newContext({
    proxy: { server: 'http://127.0.0.1:1', bypass: '127.0.0.1' },
  })
  context.setDefaultTimeout(8000)
  try {
    await new Promise(resolve => provider.listen(0, '127.0.0.1', resolve))
    const local = `http://127.0.0.1:${provider.address().port}`
    const script = output[0].code.replaceAll(/https:\/\/(accounts\.google\.com|www\.googleapis\.com(?!\/auth\/)|login\.microsoftonline\.com)/g, local)
    files.set('/assets/clouds.js', script)
    const page = await context.newPage()
    await page.goto(`${origin}/clouds.html`)
    async function start(page, name) {
      const opened = context.waitForEvent('page')
      await page.getByText(name).click()
      const popup = await opened
      await popup.getByText('Continue').waitFor()
      return popup
    }
    await (await start(page, 'Google')).close()
    await page.getByText('Cancel').click()
    await page.waitForFunction(() => document.title === 'closed')
    const other = await context.newPage()
    await other.goto(`${origin}/clouds.html`)
    const first = await start(page, 'Google')
    const second = await start(other, 'Microsoft')
    for (const [tab, popup, fake] of [
      [other, second, microsoft],
      [page, first, google],
    ]) {
      const closed = popup.waitForEvent('close')
      await popup.getByText('Continue').click()
      await closed
      await tab.waitForFunction(() => document.title === 'signIn')
      assert.equal(fake.visits.at(-1).searchParams.get('redirect_uri'), `${origin}/signed-in.html`)
      assert(!fake.visits.some(url => url.searchParams.get('prompt') === 'none'))
    }
    await page.goto(`${origin}/signed-in.html#state=unknown`)
    assert.equal(page.url(), `${origin}/signed-in.html`)
    await page.getByText('You are not signed in').waitFor()
  }
  finally {
    await context.close()
    provider.close()
    await google.stop()
    await microsoft.stop()
    files.delete('/clouds.html')
    files.delete('/assets/clouds.js')
  }
}
