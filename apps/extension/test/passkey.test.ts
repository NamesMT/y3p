import type { Browser, Page } from '@local/browser-tests'
import { rmSync } from 'node:fs'
import { launch } from '@local/browser-tests'
import { afterAll, beforeAll, expect, it } from 'vitest'
import { closePopup, fill, goToSettings, hasTitle, isOwner, lockLast, nav, openPopup, press, shows, text, unlockWith } from './daily-help'
import { profileFolder } from './store-help'
import { add, changePassword, create, openApp, PASSWORD, testWorker } from './vault-help'

// Unlocking with a fingerprint or the like: a reader that Chrome only pretends to have.

const SWITCH = 'Unlock with biometrics/passkey'
const BUTTON = 'Unlock with biometrics/passkey'
const NEXT = 'five fresh words for this'

declare global {
  // eslint-disable-next-line vars-on-top
  var given: string
}

const profile = profileFolder()
let browser: Browser
/** Of the tests. */
let app: Page
let page: Page
let authenticatorId: string
beforeAll(async () => {
  browser = await launch({ extension: 'test', chrome: 'current', profile })
  app = await openApp(browser)
  await create(app, 'Personal')
  await add(app, 1, 'GitHub')
  page = await browser.page('vault.html#1')
  await page.send('WebAuthn.enable')
  ;({ authenticatorId } = await page.send('WebAuthn.addVirtualAuthenticator', {
    options: {
      protocol: 'ctap2',
      ctap2Version: 'ctap2_1',
      transport: 'internal',
      hasResidentKey: true,
      hasUserVerification: true,
      isUserVerified: true,
      hasPrf: true,
      automaticPresenceSimulation: true,
    },
  }))
})
afterAll(async () => {
  await browser?.close()
  rmSync(profile, { recursive: true, force: true, maxRetries: 5 })
})

const passkeys = async (): Promise<unknown[]> => (await page.send('WebAuthn.getCredentials', { authenticatorId })).credentials
const isOn = () => page.eval(() => document.querySelector('main [role=switch]')!.getAttribute('aria-checked'))
/** Whether each saved state of the vault has something that a passkey opens */
async function saved(): Promise<boolean[]> {
  const worker = await testWorker(app)
  return await worker.eval(() => workerModules.backups.passkeys())
}

async function turnOn(password = PASSWORD): Promise<void> {
  await goToSettings(page, 'Unlocking')
  expect(await isOn()).toBe('false')
  await press(page, SWITCH)
  await isOwner(page, password)
  await hasTitle(page, SWITCH)
  await shows(page, 'Whoever can unlock this device may open the vault')
  await press(page, 'Turn on')
  await expect.poll(isOn, { timeout: 15_000 }).toBe('true')
}
async function lockIt(): Promise<void> {
  await nav(page, 'Codes')
  await lockLast(page, 'Personal')
  await hasTitle(page, 'Unlock')
}

it('is turned on only with the master password', async () => {
  await shows(page, 'GitHub')
  await goToSettings(page, 'Unlocking')
  await press(page, SWITCH)
  await isOwner(page, 'another password')
  await shows(page, 'This is not the master password')
  await press(page, 'Cancel')
  expect(await passkeys()).toEqual([])
  expect(await saved()).not.toContain(true)

  await turnOn()
  expect(await passkeys()).toHaveLength(1)
  // The name is for whoever keeps it.
  expect(JSON.stringify(await passkeys())).not.toContain('Personal')
})

it('unlocks with the button, and with Enter in the empty field', async () => {
  await lockIt()
  await press(page, BUTTON)
  await shows(page, 'GitHub')
  await lockIt()
  await shows(page, BUTTON)
  await expect.poll(() => page.eval(() => document.activeElement?.tagName)).toBe('INPUT')
  await page.key('Enter')
  await shows(page, 'GitHub')
})

it('unlocks in the popup', async () => {
  await lockIt()
  // The popup is another page, for which Chrome pretends to have nothing: it gets what this one was given.
  await page.eval(() => {
    const get = navigator.credentials.get.bind(navigator.credentials)
    navigator.credentials.get = async (options) => {
      const credential = await get(options) as PublicKeyCredential
      globalThis.given = new Uint8Array(credential.getClientExtensionResults().prf!.results!.first as ArrayBuffer).toHex()
      return credential
    }
  })
  await press(page, BUTTON)
  await shows(page, 'GitHub')
  const given = await page.eval(() => globalThis.given)
  await lockIt()
  const popup = await openPopup(browser, page)
  await shows(popup, BUTTON)
  await popup.eval((given) => {
    navigator.credentials.get = async () => ({
      response: {
        authenticatorData: new Uint8Array(37).fill(4).buffer,
      },
      getClientExtensionResults: () => ({
        prf: {
          results: { first: Uint8Array.fromHex(given).buffer },
        },
      }),
    }) as unknown as PublicKeyCredential
  }, given)
  await press(popup, BUTTON)
  await shows(popup, 'GitHub')
  await closePopup(popup)
  await shows(page, 'GitHub')
})

/** How long ago the master password was typed last */
function age(days: number) {
  return page.eval(async (days) => {
    const { 'settings-1': settings } = await chrome.storage.local.get<Record<string, object>>('settings-1')
    await chrome.storage.local.set({
      'settings-1': {
        ...settings,
        typedAt: Date.now() - days * 24 * 3_600_000,
      },
    })
    location.reload()
  }, days)
}

it('asks for the master password after one week', async () => {
  await lockIt()
  await age(7)
  await shows(page, 'Type your master password this time')
  expect(await text(page)).not.toContain(BUTTON)
  await unlockWith(page, PASSWORD)
  await shows(page, 'GitHub')
  await lockIt()
  await shows(page, BUTTON)
  await unlockWith(page, PASSWORD)
  await shows(page, 'GitHub')
})

it('asks as often as the user wants', async () => {
  await goToSettings(page, 'Advanced')
  await shows(page, 'Every 7 days')
  // The last one
  await page.eval(() => Array.from(document.querySelectorAll('main [role=combobox]')).at(-1)!.setAttribute('data-last', ''))
  await page.click('[data-last]')
  await press(page, 'Never')
  await shows(page, 'Keep your recovery kit safe')
  await lockIt()
  await age(400)
  await shows(page, BUTTON)
  expect(await text(page)).not.toContain('Type your master password this time')
  await unlockWith(page, PASSWORD)
  await shows(page, 'GitHub')
})

it('ends with a new master password', async () => {
  await changePassword(app, 1, NEXT)
  expect(await saved()).not.toContain(true)
  await lockIt()
  await shows(page, 'Master password')
  await expect.poll(() => page.eval(() => document.activeElement?.tagName)).toBe('INPUT')
  expect(await text(page)).not.toContain(BUTTON)
  await unlockWith(page, NEXT)
  await shows(page, 'GitHub')

  // In place of the old one
  await turnOn(NEXT)
  expect(await passkeys()).toHaveLength(1)
  expect(await saved()).toContain(true)
})

// From then on, this reader refuses everybody.
it('stays locked if the user is not recognised, and takes the master password', async () => {
  await lockIt()
  await page.send('WebAuthn.setUserVerified', { authenticatorId, isUserVerified: false })
  await press(page, BUTTON)
  await expect.poll(() => page.eval(() => document.querySelector<HTMLButtonElement>('form [type=submit]')!.textContent.trim())).toBe('Unlock')
  expect(await text(page)).not.toContain('GitHub')
  await unlockWith(page, NEXT)
  await shows(page, 'GitHub')
})

it('leaves nothing on the device when it is turned off', async () => {
  await goToSettings(page, 'Unlocking')
  await press(page, SWITCH)
  await expect.poll(isOn).toBe('false')
  expect(await saved()).not.toContain(true)
  await lockIt()
  await fill(page, 'Master password', '')
  expect(await text(page)).not.toContain(BUTTON)
})

it('says so if a reader has no secret to give', async () => {
  await unlockWith(page, NEXT)
  await shows(page, 'GitHub')
  await page.send('WebAuthn.removeVirtualAuthenticator', { authenticatorId })
  ;({ authenticatorId } = await page.send('WebAuthn.addVirtualAuthenticator', {
    options: {
      protocol: 'ctap2',
      transport: 'internal',
      hasResidentKey: true,
      hasUserVerification: true,
      isUserVerified: true,
      automaticPresenceSimulation: true,
    },
  }))
  await goToSettings(page, 'Unlocking')
  await press(page, SWITCH)
  await isOwner(page, NEXT)
  await press(page, 'Turn on')
  await shows(page, 'A passkey can’t unlock a vault from there.')
  await press(page, 'Cancel')
  expect(await saved()).not.toContain(true)
})
