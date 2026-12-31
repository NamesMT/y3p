import type { Browser, Page } from '@local/browser-tests'
import type { Code } from './codes'
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs'
import { tmpdir } from 'node:os'
import path from 'node:path'
import { setTimeout as sleep } from 'node:timers/promises'
import { launch } from '@local/browser-tests'
import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, it } from 'vitest'
import { COUNTER_LINK, filmOf, KIT, LINK, OTHER_LINK, PARTS, pngOf, svg, WEBSITE } from './codes'
import { closed, closePopup, fill, hasTitle, openPopup, press, shows, text } from './daily-help'
import { closePages, create, lock, names, openApp } from './vault-help'

// Scanning and import as a person does it: by what stands in the real popup and the real full page. The page for
// tests makes the vaults, and says what is saved.

let browser: Browser
let app: Page
let number: number
const opened: Page[] = []

const films = mkdtempSync(path.join(tmpdir(), 'y3p-screens-'))

async function start(film?: (Code | null)[]): Promise<void> {
  const args = []
  if (film) {
    const file = path.join(films, 'film.y4m')
    writeFileSync(file, filmOf(film))
    args.push('--use-fake-ui-for-media-stream', '--use-fake-device-for-media-stream', `--use-file-for-fake-video-capture=${file}`)
  }
  browser = await launch({ extension: 'test', chrome: 'current', args })
}
beforeEach(async () => {
  app = await openApp(browser)
  number = await create(app, 'Home')
  await app.eval(number => chrome.storage.local.set({ last: number }), number)
})
afterEach(async () => {
  for (const page of opened.splice(0)) {
    if (await page.isOpen())
      await page.close()
  }
  await closePages()
})
afterAll(() => rmSync(films, { recursive: true, force: true }))

async function site(...codes: string[]): Promise<Page> {
  const { url } = await browser.site({ '/': `<title>A page</title><h1>Set up your phone</h1>${codes.join(' ')}` })
  const page = await browser.page(url('/'))
  opened.push(page)
  return page
}

let lastScan = 0
/** Chrome allows two pictures in a second. */
async function scan(web: Page): Promise<Page> {
  const popup = await openPopup(browser, web)
  await shows(popup, 'No codes in Home yet')
  await sleep(Math.max(1, lastScan + 800 - Date.now()))
  lastScan = Date.now()
  await press(popup, 'Scan this page for a QR code')
  return popup
}

/** The full page that the popup opened. */
async function handed(popup: Page): Promise<Page> {
  await popup.closed()
  const page = await browser.opened('vault.html')
  opened.push(page)
  return page
}

async function startImport(source: string): Promise<Page> {
  const page = await browser.page('vault.html')
  opened.push(page)
  await press(page, 'Import')
  await hasTitle(page, 'Where do you import from')
  await press(page, source)
  return page
}
const GOOGLE = 'Google Authenticator Scan the QR codes that your phone shows, or open pictures of them'
const AUTHENTICATOR = 'authenticator.cc Open a backup file of the browser extension'
const CODES = 'QR code or link From a website or any other app'

/** Chooses a file, as the window of the system would. */
async function give(page: Page, name: string, bytes: Uint8Array, type = ''): Promise<void> {
  await expect.poll(() => page.eval(() => !!document.querySelector('input[type=file]'))).toBe(true)
  await page.eval((name, bytes, type) => {
    const input = document.querySelector<HTMLInputElement>('input[type=file]')!
    const files = new DataTransfer()
    files.items.add(new File([
      Uint8Array.fromBase64(bytes),
    ], name, { type }))
    input.files = files.files
    input.dispatchEvent(new Event('change'))
  }, name, bytes.toBase64(), type)
}
const file = (name: string) => readFileSync(path.join(import.meta.dirname, '../../../crates/y3p-import/tests/files', name))
const picture = (page: Page, code: Code) => give(page, 'code.png', pngOf(code), 'image/png')

async function paste(page: Page, link: string): Promise<void> {
  await press(page, 'Paste a link')
  await fill(page, 'Setup link', link)
  await press(page, 'Read the link')
}

/** The rows of the list that are chosen. */
function chosen(page: Page) {
  return page.eval(() => Array.from(document.querySelectorAll('#offered li'))
    .filter(row => row.querySelector('[role=checkbox]')!.ariaChecked === 'true')
    .map(row => row.querySelector('label > span')!.textContent.trim()))
}
const toggle = (page: Page, index: number) => page.click(`#offered li[data-index="${index}"] [role=checkbox]`)
const drafts = () => app.eval(async number => (await vaults.run(number, 'listDrafts')).map(({ name }) => name), number)
const saved = () => names(app, number)

describe('import', () => {
  beforeAll(() => start())
  afterAll(() => browser?.close())

  it('saves the one code of a page, and shows it only then', async () => {
    const popup = await scan(await site(svg(LINK), svg(WEBSITE)))
    await shows(popup, 'This code is not saved yet.')
    expect(await drafts()).toEqual(['Northwind'])
    expect(await text(popup)).not.toMatch(/GEZD|\d{3} ?\d{3}/)
    await fill(popup, 'Name', 'Wind')
    await press(popup, 'Save')
    await shows(popup, 'Wind')
    await shows(popup, 'Saved in Home.')
    await expect.poll(saved).toEqual(['Wind'])
    expect(await drafts()).toEqual([])
    // The key is the one of the link.
    expect(await app.eval(async (number) => {
      const shown = await vaults.run(number, 'secret', vaults.entries(number).value[0]!.id, 'otp')
      return 'text' in shown && shown.text
    }, number)).toBe('GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ')
    await closePopup(popup)
  })

  it('keeps a draft if the popup closes before Save, and none after Cancel', async () => {
    const web = await site(svg(LINK))
    let popup = await scan(web)
    await shows(popup, 'This code is not saved yet.')
    await closePopup(popup)
    expect([await saved(), await drafts()]).toEqual([
      [],
      ['Northwind'],
    ])
    popup = await scan(web)
    await shows(popup, 'This code is not saved yet.')
    await press(popup, 'Cancel')
    await shows(popup, 'No codes in Home yet')
    await expect.poll(drafts).toEqual(['Northwind'])
    await closePopup(popup)
  })

  it('lets the user pick one of several, and names what is no code', async () => {
    let popup = await scan(await site(svg(LINK, { scale: 3 }), svg(OTHER_LINK, { scale: 3 }), svg(KIT, { scale: 3 })))
    await hasTitle(popup, '3 QR codes found')
    await shows(popup, 'This is a recovery kit')
    await press(popup, 'Shop minh')
    await shows(popup, 'This code is not saved yet.')
    await press(popup, 'Save')
    await expect.poll(saved).toEqual(['Shop'])
    await closePopup(popup)
    popup = await openPopup(browser, await site(svg(KIT)))
    await sleep(800)
    await press(popup, 'Scan this page for a QR code')
    await shows(popup, 'This is a recovery kit, not a login code.')
    await closePopup(popup)
  })

  it.each([
    ['a counter-based code', COUNTER_LINK, 'Bank y3p can’t make this kind of code'],
    ['a recovery kit', KIT, 'This is a recovery kit'],
  ])('names %s beside the only code that can be saved', async (_, other, said) => {
    const popup = await scan(await site(svg(LINK, { scale: 3 }), svg(other, { scale: 3 })))
    await hasTitle(popup, '2 QR codes found')
    await shows(popup, said)
    await press(popup, 'Northwind alex@mail.example')
    await shows(popup, 'This code is not saved yet.')
    await press(popup, 'Cancel')
    await closePopup(popup)
  })

  it('reads a box that the user draws in the full page', async () => {
    const web = await site(svg(OTHER_LINK), svg(LINK), svg(WEBSITE))
    const place = await web.eval(() => {
      const { x, y, width, height } = document.querySelectorAll('svg')[1]!.getBoundingClientRect()
      return [
        [x / innerWidth, y / innerHeight],
        [(x + width) / innerWidth, (y + height) / innerHeight],
      ] as [number, number][]
    })
    const popup = await openPopup(browser, web)
    await sleep(800)
    // As if the whole picture took too long
    await popup.eval(() => {
      const real = setTimeout
      let isFirst = true
      globalThis.setTimeout = ((run: () => void, ms: number, ...rest: []) => {
        const isRead = ms === 5000 && isFirst
        isFirst &&= !isRead
        return real(run, isRead
          ? 0
          : ms, ...rest)
      }) as typeof setTimeout
    })
    await press(popup, 'Scan this page for a QR code')
    await shows(popup, 'Reading took too long')
    await press(popup, 'Draw a box around it')
    const page = await handed(popup)
    await hasTitle(page, 'Draw a box')
    await expect.poll(() => page.eval(() => !!document.querySelector('#picture canvas'))).toBe(true)
    const [from, to] = await page.eval((place) => {
      const { x, y, width, height } = document.querySelector('#picture canvas')!.getBoundingClientRect()
      return place.map(([right, down]) => ({ x: x + right * width, y: y + down * height }))
    }, place)
    const mouse = (type: string, point: object) => page.send('Input.dispatchMouseEvent', {
      type,
      ...point,
      button: 'left',
      buttons: 1,
      clickCount: 1,
    })
    await mouse('mousePressed', from!)
    await mouse('mouseMoved', to!)
    await mouse('mouseReleased', to!)
    await press(page, 'Read this part')
    await shows(page, 'This code is not saved yet.')
    await press(page, 'Save')
    await shows(page, 'Northwind', 'main')
    await expect.poll(saved).toEqual(['Northwind'])
  })

  it('joins three parts from a page, a picture and a link, and keeps what the user chose', async () => {
    const page = await handed(await scan(await site(svg(PARTS[0]))))
    await hasTitle(page, '1 of 3 scanned')
    await picture(page, PARTS[2])
    await hasTitle(page, '2 of 3 scanned')
    await picture(page, PARTS[2])
    await shows(page, 'You scanned this one already')
    await press(page, 'Go on without the rest')
    await shows(page, 'Part 2 of 3 is missing')
    expect(await chosen(page)).toEqual(['Northwind', 'Shop', 'Library'])
    await toggle(page, 2)
    await toggle(page, 0)
    await press(page, 'Scan what is missing')
    await paste(page, PARTS[1].text)
    await hasTitle(page, 'Review')
    // Library has moved behind the entries of the second part.
    expect(await chosen(page)).toEqual(['Shop', 'Post'])
    await shows(page, 'Counter-based code (HOTP)')
    await press(page, 'Import 2 codes')
    await hasTitle(page, '2 codes added')
    await shows(page, 'You left it out')
    await shows(page, 'Export a backup now')
    await expect.poll(saved).toEqual(['Post', 'Shop'])
    await press(page, 'Open codes')
    await shows(page, 'Shop')
  })

  it('goes on in the vault of the popup, also if an open page shows another', async () => {
    const other = await create(app, 'Work')
    const page = await browser.page(`vault.html#${other}`)
    opened.push(page)
    await shows(page, 'No codes in Work yet')
    const popup = await scan(await site(svg(PARTS[0])))
    await popup.closed()
    await hasTitle(page, '1 of 3 scanned')
    await shows(page, 'Import into Home')
    expect(await page.eval(() => location.hash)).toBe(`#${number}`)
  })

  it('knows the parts that are saved when the rest comes later', async () => {
    const page = await startImport(GOOGLE)
    await picture(page, PARTS[0])
    await hasTitle(page, '1 of 3 scanned')
    await press(page, 'Go on without the rest')
    await press(page, 'Import 2 codes')
    await hasTitle(page, '2 codes added')
    await press(page, 'Scan what is missing')
    await hasTitle(page, '1 of 3 scanned')
    await picture(page, PARTS[0])
    await shows(page, 'You scanned this one already')
    await picture(page, PARTS[1])
    await hasTitle(page, '2 of 3 scanned')
    await picture(page, PARTS[2])
    await hasTitle(page, 'Review')
    expect(await chosen(page)).toEqual(['Post', 'Library'])
    await press(page, 'Import 2 codes')
    await hasTitle(page, '2 codes added')
    expect(await text(page)).not.toContain('missing')
    await expect.poll(saved).toEqual(['Library', 'Northwind', 'Post', 'Shop'])
  })

  it('opens a file with two passwords, one after the other', async () => {
    const page = await startImport(AUTHENTICATOR)
    await give(page, 'code.txt', new TextEncoder().encode('hello'))
    await shows(page, 'y3p doesn’t know this kind of file')
    await give(page, 'authenticator.json', file('authenticator-two-passwords.json'))
    await hasTitle(page, 'This file has a password')
    await fill(page, 'Password of the file', 'wrong')
    await press(page, 'Open')
    await shows(page, 'The password is wrong, or the file is damaged.')
    await fill(page, 'Password of the file', 'synthetic-password-a')
    await press(page, 'Open')
    await hasTitle(page, 'Review')
    await shows(page, 'did not open')
    const before = await chosen(page)
    await toggle(page, await page.eval(() => Number(document.querySelector<HTMLElement>('#offered li')!.dataset.index)))
    await fill(page, 'Another password', 'synthetic-password-a')
    await press(page, 'Try it')
    await shows(page, 'It opened no more entries.')
    await fill(page, 'Another password', 'synthetic-password-b')
    await press(page, 'Try it')
    await expect.poll(() => text(page), { timeout: 15_000 }).not.toContain('did not open')
    // The second password opens one that y3p can't make. The one that was taken out stays out.
    await shows(page, 'Synthetic · Counter-based code (HOTP)')
    const after = await chosen(page)
    expect(after).toEqual(before.slice(1))
    await press(page, 'Import 1 code')
    await hasTitle(page, '1 code added')
    await expect.poll(saved).toEqual(after.toSorted())
  })

  it('takes a file of 2FAS, and knows it the second time', async () => {
    const source = '2FAS Open a backup file'
    let page = await startImport(source)
    await give(page, 'backup.2fas', file('twofas-schema-4.2fas'))
    await hasTitle(page, 'Review')
    const all = await chosen(page)
    expect(all.length).toBeGreaterThan(1)
    await press(page, `Import ${all.length} codes`)
    await hasTitle(page, `${all.length} codes added`)
    await page.close()
    page = await startImport(source)
    await give(page, 'backup.2fas', file('twofas-schema-4.2fas'))
    await hasTitle(page, 'Review')
    await shows(page, 'Already there')
    expect(await chosen(page)).toEqual([])
    expect((await saved()).length).toBe(all.length)
  })

  it('takes a list of passwords, with a code in it, and leads to them', async () => {
    const source = 'Passwords (CSV) From Chrome, Firefox, Safari or a password manager'
    const list = new TextEncoder().encode([
      'Title,URL,Username,Password,Notes,OTPAuth,Folder',
      'Forum,https://forum.example/,alex,"one, ""two""",,otpauth://totp/Forum:alex?secret=GEZDGNBV,',
      'Router,http://router.example/,alex,three,,,Work',
      'Empty,https://empty.example/,alex,,,,',
      '',
    ].join('\n'))
    let page = await startImport(source)
    await shows(page, 'The file is not encrypted')
    await give(page, 'passwords.csv', list)
    await hasTitle(page, 'Review 4 entries')
    await shows(page, 'Without a password')
    await shows(page, 'y3p does not import these parts of the file')
    await shows(page, 'Folder')
    await shows(page, 'http://router.example')
    await press(page, 'Import 3 entries')
    await hasTitle(page, '3 entries added')
    await shows(page, 'y3p does not import these parts of the file')
    await press(page, 'Open passwords')
    await shows(page, 'Forum')
    await shows(page, 'Router')
    expect((await saved()).length).toBe(3)
    await page.close()
    page = await startImport(source)
    await give(page, 'passwords.csv', list)
    await shows(page, 'Already there')
    expect(await chosen(page)).toEqual([])
  })

  it('takes a file of Bitwarden with a password, and names what stays behind', async () => {
    const page = await startImport('Bitwarden Open an export with passwords, passkeys and codes')
    await give(page, 'account.json', file('bitwarden-account.json'))
    await shows(page, 'This file opens only in its Bitwarden account')
    await shows(page, 'choose “.json (Encrypted)” and the type “Password protected”')
    await give(page, 'bitwarden.json', file('bitwarden-password-argon2.json'))
    await hasTitle(page, 'This file has a password')
    await fill(page, 'Password of the file', 'Caf\u00E9 au lait ')
    await press(page, 'Open')
    await hasTitle(page, 'Review 14 entries')
    for (const said of [
      'Some passkeys couldn’t be read',
      'Without its custom fields',
      'Without websites that have the rule',
      'In the trash when it was exported',
      'Passkey · Only a passkey',
      'Wi-Fi · Secure note',
      'Card · Payment card',
      'folders',
    ])
      await shows(page, said)
    await press(page, 'Import 5 entries')
    await hasTitle(page, '5 entries added')
    await shows(page, 'Some passkeys couldn’t be read')
    await shows(page, 'Northwind Password')
    await expect.poll(saved).toEqual([
      'Game Store',
      'Northwind',
      'Northwind',
      'Only a code',
      'forum.example',
    ])
    const northwind = await app.eval(async (number) => {
      const { id, hue, websites } = vaults.entries(number).value.find(({ name, kind }) => name === 'Northwind' && kind === 'password')!
      const [passwords] = await vaults.run(number, 'versions', id)
      return {
        hasHue: hue !== null,
        subdomains: websites.map(({ subdomains }) => subdomains),
        versions: passwords!.versions.length,
      }
    }, number)
    expect(northwind).toMatchObject({ hasHue: true, versions: 3 })
    expect(northwind.subdomains.toSorted()).toEqual([false, false, false, true])
  })

  it('chooses a login with a new passkey and recognises the same one on the next import', async () => {
    const source = 'Bitwarden Open an export with passwords, passkeys and codes'
    const exported = JSON.parse(new TextDecoder().decode(file('bitwarden-passkey.json')))
    const login = exported.items[0].login
    login.password = 'invented'
    const keys = login.fido2Credentials
    for (const step of ['password', 'both', 'again']) {
      login.fido2Credentials = step === 'password'
        ? []
        : keys
      const page = await startImport(source)
      await give(page, 'bitwarden.json', new TextEncoder().encode(JSON.stringify(exported)))
      await hasTitle(page, 'Review 1 entry')
      if (step !== 'password')
        await shows(page, 'Password and Passkey')
      if (step === 'again') {
        await shows(page, 'Already there')
        expect(await chosen(page)).toEqual([])
      }
      else {
        expect(await chosen(page)).toEqual(['Forum'])
        await press(page, 'Import 1 entry')
        await hasTitle(page, '1 entry added')
      }
      await page.close()
    }
    expect(await saved()).toEqual(['Forum', 'Forum'])
  })

  it('leaves archived logins of Bitwarden out at first, and names what is lost of one that is there already', async () => {
    const login = (name: string, change: object) => ({
      type: 1,
      name,
      login: { username: 'alex', password: name },
      ...change,
    })
    const exported = new TextEncoder().encode(JSON.stringify({
      encrypted: false,
      items: [
        login('Forum', {
          fields: [
            { name: 'PIN', value: '0000', type: 1 },
          ],
        }),
        login('Old bank', { archivedDate: '2026-03-04T09:15:00.000Z' }),
      ],
    }))
    const source = 'Bitwarden Open an export with passwords, passkeys and codes'
    let page = await startImport(source)
    await give(page, 'bitwarden.json', exported)
    await hasTitle(page, 'Review 2 entries')
    await shows(page, 'Archived in the other app')
    expect(await chosen(page)).toEqual(['Forum'])
    await press(page, 'Import 1 entry')
    await hasTitle(page, '1 entry added')
    await page.close()
    page = await startImport(source)
    await give(page, 'bitwarden.json', exported)
    await hasTitle(page, 'Review 2 entries')
    await toggle(page, 1)
    await press(page, 'Import 1 entry')
    await hasTitle(page, '1 entry added')
    await shows(page, 'Already there · Without its custom fields')
  })

  it('takes back a file that y3p exported', async () => {
    const entry = {
      websites: [],
      notes: null,
      code: null,
      inTrash: false,
      earlier: [],
    }
    const exported = {
      format: 'y3p-export',
      version: 1,
      entries: [
        {
          ...entry,
          type: 'password',
          name: 'Forum',
          password: 'three',
          earlier: [
            { field: 'password', value: 'two' },
            { field: 'password', value: 'one' },
          ],
        },
        {
          ...entry,
          type: 'token',
          name: 'Registry',
          token: 'invented',
          expiresOn: '2027-01-02',
        },
        {
          ...entry,
          type: 'password',
          name: 'Old forum',
          password: 'x',
          inTrash: true,
        },
      ],
    }
    const page = await startImport('y3p (JSON) A file from “Export without encryption”')
    await give(page, 'y3p.json', new TextEncoder().encode(JSON.stringify(exported)))
    await hasTitle(page, 'Review 3 entries')
    await shows(page, 'In the trash when it was exported')
    await press(page, 'Import 2 entries')
    await hasTitle(page, '2 entries added')
    await press(page, 'Open passwords')
    await shows(page, 'Forum')
    expect((await saved()).length).toBe(2)
  })

  it('clears the screen when the vault locks, and keeps a scanned code as a draft', async () => {
    const list = await startImport(GOOGLE)
    await picture(list, PARTS[0])
    await press(list, 'Go on without the rest')
    await shows(list, 'Northwind')
    const form = await startImport(CODES)
    await paste(form, OTHER_LINK.text)
    await shows(form, 'This code is not saved yet.')
    await lock(app, number)
    for (const page of [list, form]) {
      await hasTitle(page, 'Unlock')
      expect(await text(page)).not.toMatch(/Northwind|Shop/)
    }
    expect(await app.eval(async (number, password) => {
      await vaults.unlock(number, {
        password: modules.toUtf8(password),
      }, 30)
      return (await vaults.run(number, 'listDrafts')).map(({ name }) => name)
    }, number, 'invented words for a test')).toEqual(['Shop'])
  })
})

describe('the camera', () => {
  beforeAll(() => start([PARTS[0], PARTS[1], LINK, PARTS[2]]))
  afterAll(() => browser?.close())

  it('scans all parts, refuses another code meanwhile, and turns off', async () => {
    const page = await startImport(GOOGLE)
    await press(page, 'Start camera')
    await hasTitle(page, 'Review 5 entries')
    expect(await page.eval(() => document.querySelector('video'))).toBe(null)
    expect(await chosen(page)).toEqual(['Northwind', 'Shop', 'Post', 'Library'])
  })
})

describe('the camera, for one code', () => {
  beforeAll(() => start([null, WEBSITE, LINK]))
  afterAll(() => browser?.close())
  const secret = new URL(LINK.text).searchParams.get('secret')!
  const hasVideo = (page: Page) => page.eval(() => !!document.querySelector('video'))

  it('fills the form that is open, and turns off', async () => {
    const page = await browser.page('vault.html')
    opened.push(page)
    await press(page, 'Add a code')
    await fill(page, 'Name', 'My own name')
    await press(page, 'Read a QR code')
    await press(page, 'Use the camera')
    await expect.poll(() => page.eval(() => document.querySelector<HTMLInputElement>('#entry-secret')?.value), { timeout: 15_000 }).toBe(secret)
    expect(await page.eval(() => document.querySelector<HTMLInputElement>('#entry-name')!.value)).toBe('My own name')
    await closed(page)
    expect(await hasVideo(page)).toBe(false)
    await press(page, 'Save')
    await shows(page, 'My own name', 'article')
    await expect.poll(saved, { timeout: 15_000 }).toEqual(['My own name'])
  })

  it('is one step from a popup that found no code', async () => {
    const web = await site()
    const popup = await scan(web)
    await hasTitle(popup, 'No QR code found')
    await press(popup, 'Use the camera')
    const page = await handed(popup)
    await hasTitle(page, 'Scan a QR code')
    // An address does not turn it on.
    expect(await hasVideo(page)).toBe(false)
    await press(page, 'Start camera')
    await shows(page, 'This code is not saved yet.')
    expect(await hasVideo(page)).toBe(false)
    await press(page, 'Save')
    await expect.poll(async () => (await saved()).length).toBe(1)
  })

  it('is one step from the form in the popup, which keeps what was typed', async () => {
    const web = await site()
    const popup = await openPopup(browser, web)
    await shows(popup, 'No codes in Home yet')
    await press(popup, 'Add a code')
    await fill(popup, 'Name', 'Typed before')
    await press(popup, 'Read a QR code')
    await press(popup, 'Use the camera on the full page')
    const page = await handed(popup)
    await hasTitle(page, 'Scan a QR code')
    await expect.poll(drafts).toEqual(['Typed before'])
  })

  it('waits for a locked vault', async () => {
    await lock(app, number)
    const page = await browser.page(`vault.html#camera=${number}`)
    opened.push(page)
    await hasTitle(page, 'Unlock')
    await fill(page, 'Master password', 'invented words for a test')
    await press(page, 'Unlock')
    await hasTitle(page, 'Scan a QR code')
  })
})
