import { mkdtempSync, rmSync } from 'node:fs'
import { tmpdir } from 'node:os'
import path from 'node:path'
import { ANY_SITE, launch } from '@local/browser-tests'
import { expect, it } from 'vitest'
import { goToSettings, prepare, press, shows, unlockWith } from './daily-help'
import { add, PASSWORD } from './vault-help'

it.each(['toolbar', 'shortcut', 'automatic'])('generates, saves and fills from a focused field with %s access', async (mode) => {
  const profile = mkdtempSync(path.join(tmpdir(), 'y3p-quick-'))
  await prepare(profile, ['Home'], app => add(app, 1, 'Example OTP'))
  const browser = await launch({
    extension: 'shipped',
    chrome: 'current',
    profile,
    args: ANY_SITE,
    hosts: mode === 'automatic'
      ? ['https://*/*', 'http://localhost/*']
      : [],
  })
  try {
    const settings = await browser.page('vault.html#1')
    await unlockWith(settings, PASSWORD)
    await shows(settings, 'Lock Home')
    await goToSettings(settings, 'Filling')
    const quick = 'Show input field quick button'
    await shows(settings, quick)
    const registered = () => settings.eval(async () => (await chrome.scripting.getRegisteredContentScripts()).some(script => script.id === 'quick-field'))
    expect(await registered()).toBe(false)
    if (mode === 'automatic') {
      await press(settings, 'Enable always-on site access')
      await expect.poll(registered).toBe(true)
    }
    const site = await browser.site({ '/': '<input id=user><input id=pass type=password><input autocomplete=one-time-code>' }, { secure: true })
    const page = await browser.page(site.url('/', 'shop.example'))
    const icon = 'html > div'
    const visible = () => page.eval(selector => !!document.querySelector(selector), icon)
    if (mode !== 'automatic') {
      await page.click('#pass')
      expect(await visible()).toBe(false)
      if (mode === 'toolbar')
        await browser.click(page)
      else
        await page.key('F', { alt: true, shift: true })
      const initial = await browser.popup()
      await shows(initial, 'Home', 'body')
      await initial.key('Escape')
      await initial.closed()
      await expect.poll(() => page.eval(() => document.hasFocus())).toBe(true)
      expect(await registered()).toBe(false)
    }
    await page.click('#user')
    expect(await visible()).toBe(false)
    await page.click('#pass')
    await expect.poll(visible).toBe(true)
    await page.key('Escape')
    await expect.poll(visible).toBe(false)
    await page.click('#user')
    await page.click('#pass')
    await page.click(icon)
    const popup = await browser.popup()
    await press(popup, 'Generate a password')
    await press(popup, 'Use this password')
    await expect.poll(() => popup.eval(() => !document.querySelector('[role=dialog]') && !!document.querySelector<HTMLInputElement>('#entry-secret')?.value)).toBe(true)
    await press(popup, 'Save')
    await shows(popup, 'shop.example', '[role=row]')
    expect(await page.eval(() => document.querySelector<HTMLInputElement>('#pass')!.value)).toBe('')
    await popup.click('[role=row] b')
    await expect.poll(() => page.eval(() => document.querySelector<HTMLInputElement>('#pass')!.value.length)).toBeGreaterThan(8)
    if (await popup.isOpen())
      await popup.close()
    await page.click('[autocomplete=one-time-code]')
    await expect.poll(visible).toBe(true)
    await page.click(icon)
    const codes = await browser.popup()
    await shows(codes, 'Example OTP', '[role=row]')
    await codes.click('[role=row] b')
    await press(codes, 'Fill once')
    await expect.poll(() => page.eval(() => document.querySelector<HTMLInputElement>('[autocomplete=one-time-code]')!.value)).toMatch(/^\d{6}$/)
    if (await codes.isOpen())
      await codes.close()
    await page.click('#pass')
    await page.click(icon)
    const changed = await browser.popup()
    await shows(changed, 'shop.example', '[role=row]')
    await page.eval(() => {
      const old = document.querySelector<HTMLInputElement>('#pass')!
      old.value = ''
      old.replaceWith(old.cloneNode())
    })
    await changed.click('[role=row] b')
    await shows(changed, 'Nothing to fill was found', 'body')
    expect(await page.eval(() => document.querySelector<HTMLInputElement>('#pass')!.value)).toBe('')
    await changed.close()
    await page.eval(() => {
      const field = document.createElement('input')
      field.type = 'password'
      field.autocomplete = 'new-password'
      document.body.append(field)
    })
    await page.click('[autocomplete=new-password]')
    await page.click(icon)
    const signup = await browser.popup()
    await shows(signup, 'Generate a password', 'body')
    expect(await signup.eval(() => document.body.textContent.includes('Choose an entry to fill'))).toBe(false)
    await signup.close()
    await page.click('#pass')
    await expect.poll(visible).toBe(true)
    await press(settings, mode === 'automatic'
      ? 'Enable always-on site access'
      : quick)
    await expect.poll(visible).toBe(false)
    await expect.poll(registered).toBe(false)
    await shows(settings, quick)
    expect(await settings.eval(async () => (await chrome.storage.local.get('quick-field'))['quick-field'] !== false)).toBe(mode === 'automatic')
  }
  finally {
    await browser.close()
    rmSync(profile, { recursive: true, force: true, maxRetries: 5 })
  }
})
