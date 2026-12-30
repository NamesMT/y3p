import type { Browser, Page } from '@local/browser-tests'
import type { Proxy } from './proxy'
import { launch } from '@local/browser-tests'
import { afterAll, beforeAll, describe, expect, it } from 'vitest'
import { closePopup, fill, hasTitle, openPopup, press, shows, text, unlockWith } from './daily-help'
import { startProxy } from './proxy'
import { PASSWORD, SETUP_KEY } from './vault-help'

// The first day of a new user, in the shipped build. Everything that Chrome wants from the internet goes to a
// proxy of the test, also what the background worker and new tabs ask for.

describe.each(['157', 'current'] as const)('in Chrome %s', (version) => {
  let browser: Browser
  let web: Page
  let proxy: Proxy
  beforeAll(async () => {
    proxy = await startProxy()
    browser = await launch({
      extension: 'shipped',
      chrome: version,
      args: proxy.args,
    })
    web = await browser.page('http://shop.example/')
  })
  afterAll(async () => {
    await browser?.close()
    proxy?.stop()
  })

  it('leads from the first run to the first copied code, and asks nobody on the internet', async () => {
    // From its start on, so that nothing is missed.
    const background = await browser.background()

    const first = await openPopup(browser, web)
    await press(first, 'Set up y3p')
    await first.closed()
    const page = await browser.opened('vault.html')
    await press(page, 'Create a vault')
    await fill(page, 'Vault name', 'Personal')
    await fill(page, 'Master password', PASSWORD)
    await fill(page, 'Confirm password', PASSWORD)
    await press(page, 'Create vault')
    await hasTitle(page, 'Choose a recovery kit')
    await press(page, 'Skip for now')
    await press(page, 'Skip without saving')
    await press(page, 'Add a code')
    await fill(page, 'Name', 'GitHub')
    await fill(page, 'Setup key', SETUP_KEY)
    await press(page, 'Save')
    await shows(page, 'Codes 1')

    const popup = await openPopup(browser, web)
    await press(popup, 'Copy code for GitHub')
    await shows(popup, 'Code copied.')
    expect(await text(popup, 'body')).toContain('GitHub')
    await closePopup(popup)

    await press(page, 'Lock Personal')
    await unlockWith(page, PASSWORD)
    await shows(page, 'Codes 1')

    // The proxy hears of everything that leaves the browser.
    expect(proxy.requests().filter(address => !address.includes('shop.example'))).toEqual([])
    expect(proxy.requests()).toContain('http://shop.example/')
    expect(await background.violations()).toEqual([])
  })
})
