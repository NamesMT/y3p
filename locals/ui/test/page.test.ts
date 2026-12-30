import type { Browser, Page } from '@local/browser-tests'
import { cutOff } from '@local/browser-tests/cut-off'
import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, it } from 'vitest'
import { asPhone, contrastOf, focused, inLook, isOpen, ringOf, settle, start } from './helpers'

// The full page, its forms, the trash and the earlier versions, on `dev/page.html`.

let browser: Browser
let page: Page
beforeAll(async () => {
  browser = await start()
})
beforeEach(() => open())
afterEach(() => page.close())
afterAll(() => browser?.close())

/** `query`: how the first try to save ends, or `drafts`. */
async function open(query = '') {
  await page?.close().catch(() => {})
  page = await browser.page(`${inLook('page.html')}&${query}`)
  await page.send('Emulation.setDeviceMetricsOverride', {
    width: 1100,
    height: 900,
    deviceScaleFactor: 1,
    mobile: false,
  })
}

/** The button, link or field with this name, as a selector. Of the last one, because dialogs come last. */
function named(name: string): Promise<string> {
  return expect.poll(() => page.eval((name) => {
    document.querySelectorAll('[data-test]').forEach(element => element.removeAttribute('data-test'))
    const found = [
      ...document.querySelectorAll<HTMLElement>('button, input, [role=checkbox], [role=radio]'),
    ].findLast((element) => {
      const label = element.getAttribute('aria-labelledby')?.split(' ').map(id => document.getElementById(id)?.textContent).join(' ')
      return element.checkVisibility() && (label ?? element.ariaLabel ?? element.textContent).trim() === name
    })
    found?.setAttribute('data-test', '')
    return !!found
  }, name), { message: `"${name}"` }).toBe(true).then(() => '[data-test]')
}
const click = async (name: string) => page.click(await named(name))
function exists(name: string) {
  return page.eval(name => [
    ...document.querySelectorAll<HTMLElement>('button'),
  ].some(button =>
    button.checkVisibility() && (button.ariaLabel ?? button.textContent).trim() === name), name)
}
function nav(name: string) {
  return page.eval((name) => {
    [
      ...document.querySelectorAll<HTMLElement>('nav button'),
    ].find(button => button.textContent.trim().startsWith(name))!.click()
  }, name)
}
/** The row of this entry in the list */
async function row(name: string) {
  await expect.poll(() => page.eval((name) => {
    const rows = [
      ...document.querySelectorAll('[role=grid] [role=row]'),
    ]
    rows.forEach(row => row.removeAttribute('data-test-row'))
    const found = rows.find(row => row.querySelector('b')!.textContent.trim() === name)
    found?.setAttribute('data-test-row', '')
    return !!found
  }, name), { message: name }).toBe(true)
  await page.click('[data-test-row] button')
}
const text = (selector = 'main') => page.eval(selector => document.querySelector(selector)?.textContent.trim() ?? '', selector)
const title = () => text('main h2')
const hasTitle = (title: string) => expect.poll(() => text('main h2')).toBe(title)
const value = (id: string) => page.eval(id => (document.getElementById(id) as HTMLInputElement).value, id)
const given = () => page.eval(() => JSON.parse(document.getElementById('given')!.textContent)) as Promise<any>
const question = () => text('[role=alertdialog] h2')
const asks = (title: string) => expect.poll(question).toBe(title)
const closed = () => expect.poll(() => page.eval(() => !document.querySelector('[role=dialog], [role=alertdialog]'))).toBe(true)
const hasFocus = (name: string) => expect.poll(() => focused(page)).toBe(name)
async function copyPassword() {
  await click('Copy password')
}
/** With the password, which has the focus on the lock screen. */
async function unlock() {
  await expect.poll(() => page.eval(() => (document.activeElement as HTMLInputElement).type)).toBe('password')
  await page.type('any')
  await page.key('Enter')
}
const errorOf = (id: string) => text(`#${id}-error`)

/** Writes over what is in a field. */
async function fill(id: string, content: string) {
  await page.eval(id => (document.getElementById(id) as HTMLInputElement).select(), id)
  await page.eval(id => document.getElementById(id)!.focus(), id)
  if (content)
    await page.type(content)
  else
    await page.eval(() => document.execCommand('delete'))
}
/** Only a delay of exactly 30 seconds becomes short. */
function hurry(page: Page) {
  return page.eval(() => {
    const real = globalThis.setTimeout
    globalThis.setTimeout = ((run: () => void, delay: number) => real(run, delay === 30_000
      ? 700
      : delay)) as typeof setTimeout
  })
}

describe('a form', () => {
  const labels = () => page.eval(() => [
    ...document.querySelectorAll<HTMLElement>('main label[id], main summary b'),
  ]
    .map(label => label.textContent))

  it.each([
    [
      'Codes',
      'Add code to Personal',
      [
        'Vault',
        'Name',
        'Account',
        'Setup key',
        'Website',
        'Match',
        'Advanced',
        'Algorithm',
        'Digits',
        'Seconds per code',
        'Notes',
      ],
    ],
    [
      'Passwords',
      'Add password to Personal',
      [
        'Vault',
        'Name',
        'Account',
        'Password',
        'Website',
        'Match',
        'Notes',
      ],
    ],
    [
      'Tokens',
      'Add token to Personal',
      [
        'Vault',
        'Name',
        'Used for',
        'Token',
        'Expires on',
        'Notes',
      ],
    ],
  ])('has the fields of %s in their order', async (kind, name, fields) => {
    await nav(kind)
    await click('Add an entry')
    await hasTitle(name)
    await hasFocus('entry-name')
    await click('Add notes')
    await hasFocus('entry-notes')
    expect(await labels()).toEqual(fields)
  })

  it('shows every mistake at its field, and keeps the text', async () => {
    await click('Add an entry')
    await page.click('summary')
    await fill('entry-period', '900')
    await fill('entry-website', 'http://example.com')
    await click('Save')
    await hasFocus('entry-name')
    expect(await errorOf('entry-name')).toBe('Give this entry a name.')
    expect(await errorOf('entry-secret')).toBe('Enter the setup key.')
    expect(await errorOf('entry-period')).toBe('Enter a whole number from 1 to 300.')
    expect(await errorOf('entry-website')).toBe('y3p fills only on websites with https.')
    expect(await value('entry-period')).toBe('900')
    expect(await value('entry-website')).toBe('http://example.com')
    expect((await given()).save).toEqual({})

    // Each goes away when its field changes.
    await fill('entry-period', '60')
    expect(await errorOf('entry-period')).toBe('')
    expect(await errorOf('entry-name')).not.toBe('')
    await fill('entry-name', 'Shop')
    await fill('entry-secret', 'not a key')
    await fill('entry-website', 'shop.example')
    await click('Save')
    await expect.poll(async () => (await given()).save).toMatchObject({
      name: 'Shop',
      secret: 'not a key',
      period: 60,
      websites: [
        { address: 'https://shop.example', subdomains: false },
      ],
    })
  })

  it.each(['0', '1.5', '301', '', 'abc'])('takes no period of "%s"', async (period) => {
    await click('Edit')
    await page.click('summary')
    await fill('entry-period', period)
    await click('Save')
    await expect.poll(() => errorOf('entry-period')).toBe('Enter a whole number from 1 to 300.')
    await hasFocus('entry-period')
  })

  it('shows what the app finds wrong with a setup key, and keeps the text', async () => {
    await open('save=key')
    await click('Edit')
    await fill('entry-secret', 'JBSW 1111')
    await click('Save')
    await expect.poll(() => errorOf('entry-secret')).toContain('That key doesn’t look right')
    await hasFocus('entry-secret')
    expect(await value('entry-secret')).toBe('JBSW 1111')
  })

  it('gives only what was changed', async () => {
    await click('Edit')
    await fill('entry-account', 'mai@example.com')
    await expect.poll(async () => (await given()).change).toEqual({ account: 'mai@example.com' })
    await fill('entry-account', 'alex@example.com')
    await expect.poll(async () => (await given()).change).toEqual({})

    // Looking at the secret and the notes changes nothing, and neither does emptying the field of the key.
    await click('Show setup key')
    await expect.poll(() => value('entry-secret')).toBe('JBSWY3DPEHPK3PXP')
    await fill('entry-secret', '')
    await click('Show notes')
    await expect.poll(() => value('entry-notes')).toContain('Recovery codes')
    expect((await given()).change).toEqual({})
    await fill('entry-notes', '')
    await page.key('Tab')
    await page.eval(() => document.getElementById('entry-name')!.focus())
    await page.key('Enter')
    await hasTitle('GitHub')
    expect((await given()).save).toEqual({ notes: '' })
    await hasFocus('Edit')
  })

  it('takes the first colour from the name, until the user picks one', async () => {
    await click('Add an entry')
    await fill('entry-name', 'My bank')
    await expect.poll(async () => typeof (await given()).change.hue).toBe('number')
    await page.click('#entry-icon')
    await expect.poll(() => page.eval(() => (document.activeElement as HTMLElement).ariaLabel)).toBe('Letter or emoji')
    // Its own radio buttons: the arrow keys go through them.
    await page.key('ArrowRight')
    await expect.poll(async () => (await given()).change.icon).toBe('code')
    await page.click('[aria-label=Grey]')
    await expect.poll(async () => (await given()).change).toEqual({ name: 'My bank', icon: 'code', hue: null })
    await page.click('[aria-label="Another colour"]')
    await expect.poll(() => page.eval(() => !!document.querySelector('#entry-hue'))).toBe(true)
    await page.eval(() => document.getElementById('entry-hue')!.focus())
    await page.key('ArrowRight')
    await expect.poll(async () => (await given()).change.hue).toBe(262)
    await page.click('[aria-label="Letter or emoji"]')
    await fill('entry-letter', '🏦BC')
    await expect.poll(() => value('entry-letter')).toBe('🏦B')
    expect((await given()).change.icon).toBe('🏦B')
  })

  it('adds and removes websites', async () => {
    await click('Edit')
    await fill('entry-website', 'GitHub.com')
    await page.key('Enter')
    await expect.poll(() => errorOf('entry-website')).toBe('github.com is already on the list.')
    await fill('entry-website', 'gist.github.com')
    await page.key('Enter')
    await expect.poll(() => value('entry-website')).toBe('')
    await hasFocus('entry-website')
    expect(await title()).toBe('Edit GitHub')
    await click('Remove github.com')
    await hasFocus('entry-website')
    await expect.poll(async () => (await given()).change).toEqual({
      websites: [
        { address: 'https://gist.github.com', subdomains: false },
      ],
    })
  })

  it('offers subdomains only for an address that allows them', async () => {
    await click('Edit')
    const options = async () => {
      await page.click('#entry-match')
      await expect.poll(() => isOpen(page, '[role=listbox]')).toBe(true)
      const found = await page.eval(() => [
        ...document.querySelectorAll('[role=option]'),
      ].map(option => option.ariaDisabled ?? option.getAttribute('aria-disabled')))
      await settle(page)
      await page.key('Escape')
      await expect.poll(() => isOpen(page, '[role=listbox]')).toBe(false)
      return found[1]
    }
    await fill('entry-website', 'someone.github.io')
    await settle(page)
    expect(await options()).toBe('true')
    await fill('entry-website', 'example.com')
    await settle(page)
    expect(await options()).not.toBe('true')
  })

  it('gives the date of a token as a day', async () => {
    await nav('Tokens')
    await row('npm publish')
    await click('Edit')
    expect(await value('entry-expiry')).toBe('2027-03-01')
    await page.eval(() => {
      const field = document.getElementById('entry-expiry') as HTMLInputElement
      field.value = ''
      field.dispatchEvent(new Event('input'))
    })
    await expect.poll(async () => (await given()).change).toEqual({ expiresOn: null })
  })

  it('takes a generated password only when the user wants it', async () => {
    await nav('Passwords')
    await click('Edit')
    await click('Generate')
    const generated = () => text('#generated')
    await expect.poll(async () => (await generated()).length).toBe(20)
    const first = await generated()
    await click('Another one')
    await expect.poll(generated).not.toBe(first)
    for (const kind of ['Small letters', 'Capital letters', 'Digits'])
      await click(kind)
    await expect.poll(generated).toMatch(/^[!#$%&*+\-=?@_]{20}$/)
    // The last kind stays.
    expect(await page.eval(() => [
      ...document.querySelectorAll('[role=checkbox]'),
    ].map(box => (box as HTMLButtonElement).disabled))).toEqual([false, false, false, true])
    await click('Words')
    await expect.poll(async () => (await generated()).split('-').length).toBeGreaterThanOrEqual(5)
    await page.key('Escape')
    await closed()
    expect(await value('entry-secret')).toBe('')

    await click('Generate')
    await expect.poll(async () => (await generated()).length).toBeGreaterThan(0)
    const taken = await generated()
    await click('Use this password')
    await closed()
    expect(await value('entry-secret')).toBe(taken)
    expect((await given()).change).toEqual({ secret: taken, secretCopied: false })
  })
})

describe('leaving a form', () => {
  async function change() {
    await click('Edit')
    await hasFocus('entry-name')
    await fill('entry-name', 'GitHub 2')
  }

  it('asks nothing when nothing was changed', async () => {
    await click('Edit')
    await hasFocus('entry-name')
    await page.key('Escape')
    await hasTitle('GitHub')
    await hasFocus('Edit')
    expect(await question()).toBe('')
  })

  it.each([
    [
      'Escape',
      () => page.key('Escape'),
      'GitHub',
    ],
    [
      'Cancel',
      () => click('Cancel'),
      'GitHub',
    ],
    [
      'another vault',
      () => nav('Vault 02'),
      '',
    ],
    [
      'another kind',
      () => nav('Tokens'),
      'Home Assistant',
    ],
    [
      'the trash',
      () => nav('Trash'),
      'Trash',
    ],
    [
      'locking',
      () => nav('Lock'),
      '',
    ],
    [
      'settings',
      () => nav('Settings'),
      '',
    ],
    [
      'earlier versions',
      () => click('View earlier versions'),
      'Earlier versions of GitHub',
    ],
    [
      'deleting',
      () => click('Move to trash'),
      'Google',
    ],
    [
      'moving',
      () => click('Move to another vault'),
      'GitHub',
    ],
    [
      'the line of the trash',
      () => click('Review'),
      'Trash',
    ],
  ])('asks once with %s', async (_, leave, next) => {
    await change()
    await leave()
    await asks('Save your changes?')
    await hasFocus('Keep editing')
    expect(await text('[role=alertdialog]')).not.toContain('copied')
    await page.key('Escape')
    await closed()
    await settle(page)
    expect(await value('entry-name')).toBe('GitHub 2')

    await leave()
    await asks('Save your changes?')
    await click('Discard')
    await hasTitle(next)
    await settle(page)
    expect(await question()).toBe('')
    expect((await given()).save).toEqual({})
  })

  it('leaves the spaces around a saved name alone', async () => {
    await row('npm')
    await hasTitle('npm')
    await click('Edit')
    await fill('entry-website', 'npmjs.org')
    await expect.poll(async () => Object.keys((await given()).change)).toEqual(['websites'])
    await fill('entry-website', '')
    await expect.poll(async () => (await given()).change).toEqual({})
    await page.key('Escape')
    await hasTitle('npm')
    expect(await question()).toBe('')
  })

  it('asks when only grey was picked for a new entry, which is in the draft', async () => {
    await click('Add an entry')
    await page.click('#entry-icon')
    await page.click('[aria-label=Purple]')
    await page.click('[aria-label=Grey]')
    await expect.poll(async () => (await given()).change).toEqual({ hue: null })
    await page.key('Escape')
    await asks('Save your changes?')
  })

  it('counts an address that is not added yet as a change', async () => {
    await click('Edit')
    await fill('entry-website', 'gist.github')
    await expect.poll(async () => (await given()).change.websites).toHaveLength(2)
    await fill('entry-website', 'github.com')
    await expect.poll(async () => (await given()).change).toEqual({})
    await fill('entry-website', 'gist.github.com')
    await expect.poll(() => page.eval(() => document.getElementById('entry-match')!.textContent.trim())).toBe('This address only')
    await page.click('#entry-match')
    await page.click('[role=option]:last-child')
    await expect.poll(async () => (await given()).change).toEqual({
      websites: [
        { address: 'https://github.com', subdomains: false },
        { address: 'https://gist.github.com', subdomains: true },
      ],
    })
    await expect.poll(() => isOpen(page, '[role=listbox]')).toBe(false)
    await page.eval(() => document.getElementById('entry-website')!.focus())
    await page.key('Escape')
    await asks('Save your changes?')
    await click('Save')
    await hasTitle('GitHub')
    expect((await given()).save.websites).toHaveLength(2)
  })

  it('leaves an address that is not added yet in the draft when the vault locks', async () => {
    await click('Edit')
    await fill('entry-website', 'gist.github.com')
    await expect.poll(async () => (await given()).change.websites).toHaveLength(2)
    await page.eval(() => {
      dispatchEvent(new Event('lock-now'))
    })
    await expect.poll(() => text()).toContain('Master password')
    await settle(page)
    expect((await given()).change.websites).toHaveLength(2)
  })

  it('does not go on when the vault locks before an answer', async () => {
    await change()
    await click('Move to trash')
    await asks('Save your changes?')
    await page.eval(() => {
      dispatchEvent(new Event('lock-now'))
    })
    await expect.poll(() => text()).toContain('Master password')
    await unlock()
    await hasTitle('GitHub')
  })

  it('goes on after saving', async () => {
    await change()
    await nav('Tokens')
    await asks('Save your changes?')
    await click('Save')
    await hasTitle('Home Assistant')
    expect((await given()).save).toEqual({ name: 'GitHub 2' })
  })

  it('stays when there is a mistake, and shows it', async () => {
    await change()
    await fill('entry-name', '')
    await nav('Tokens')
    await asks('Save your changes?')
    await click('Save')
    await closed()
    await hasFocus('entry-name')
    expect(await title()).toBe('Edit GitHub')
    expect(await errorOf('entry-name')).toBe('Give this entry a name.')
  })

  it('stays when it could not be saved, and tries again', async () => {
    await open('save=full')
    await change()
    await nav('Tokens')
    await asks('Save your changes?')
    await click('Save')
    await expect.poll(() => text()).toContain('There’s no space left on this device.')
    await settle(page)
    expect(await value('entry-name')).toBe('GitHub 2')
    await click('Try again')
    await hasTitle('GitHub 2')
  })

  it('waits for a save that is running, and takes nothing in the meantime', async () => {
    await open('save=slow')
    await change()
    await page.key('Enter')
    await page.type(' and more')
    await page.key('Escape')
    await nav('Tokens')
    await settle(page)
    expect(await value('entry-name')).toBe('GitHub 2')
    expect(await question()).toBe('')
    await hasTitle('Home Assistant')
    expect((await given()).save).toEqual({ name: 'GitHub 2' })
  })

  it('takes nothing from the mouse either while it saves', async () => {
    await open('save=slow')
    await click('Edit')
    await page.click('main summary')
    await page.click('#entry-icon')
    await page.click('[aria-label="Another colour"]')
    await expect.poll(() => page.eval(() => !!document.querySelector('#entry-hue'))).toBe(true)
    await fill('entry-name', 'GitHub 2')
    const before = (await given()).change
    await page.key('Enter')
    await page.click('main [data-slider-impl]')
    await page.click('#entry-digits')
    await settle(page)
    expect(await title()).toBe('Edit GitHub')
    expect(await isOpen(page, '[role=listbox]')).toBe(false)
    await hasTitle('GitHub 2')
    expect(await given()).toMatchObject({ save: before, change: before })
  })

  describe('with a new password', () => {
    const sentence = 'You copied a new password that isn’t saved.'
    const line = 'The password you copied before is kept in Earlier versions.'
    beforeEach(async () => {
      await nav('Passwords')
      await click('Edit')
    })
    async function generate() {
      await click('Generate')
      await click('Use this password')
      await closed()
    }

    it('keeps the generator button under the pointer when Copied arrives late', async () => {
      await generate()
      const before = await value('entry-secret')
      // Hold back the first toast's layout until the pointer is in place.
      await page.eval(() => {
        const sheet = new CSSStyleSheet()
        sheet.insertRule('[data-toasts] { display: none !important }')
        document.adoptedStyleSheets.push(sheet)
      })
      await copyPassword()
      await click('Generate')
      const button = await named('Use this password')
      const point = await page.hover(button)
      await page.eval(() => void document.adoptedStyleSheets.pop())
      await expect.poll(() => text('[role=dialog] [data-toasts]')).toContain('Copied')
      expect(await page.eval(() => {
        const box = document.querySelector('[data-test]')!.getBoundingClientRect()
        return { x: box.x + box.width / 2, y: box.y + box.height / 2 }
      })).toEqual(point)
      for (const type of ['mousePressed', 'mouseReleased']) {
        await page.send('Input.dispatchMouseEvent', {
          type,
          ...point,
          button: 'left',
          clickCount: 1,
        })
      }
      await closed()
      expect(await value('entry-secret')).not.toBe(before)
    })

    it('says so if it was generated and copied', async () => {
      await generate()
      await copyPassword()
      await click('Cancel')
      await asks('Save your changes?')
      expect(await text('[role=alertdialog]')).toContain(sentence)
      // Also with another one in the field now
      await page.key('Escape')
      await closed()
      await generate()
      await click('Cancel')
      await asks('Save your changes?')
      expect(await text('[role=alertdialog]')).toContain(sentence)
    })

    it('says nothing if it was only generated', async () => {
      await generate()
      await click('Cancel')
      await asks('Save your changes?')
      expect(await text('[role=alertdialog]')).not.toContain(sentence)
    })

    it('says nothing if it was typed and copied', async () => {
      await fill('entry-secret', 'typed by hand')
      await copyPassword()
      await click('Cancel')
      await asks('Save your changes?')
      expect(await text('[role=alertdialog]')).not.toContain(sentence)
    })

    it('keeps the one that was copied when another one is saved', async () => {
      await generate()
      const first = await value('entry-secret')
      expect((await given()).change).toEqual({ secret: first, secretCopied: false })
      await copyPassword()
      await expect.poll(async () => (await given()).change).toEqual({ secret: first, secretCopied: true })
      expect(await text()).not.toContain(line)
      await generate()
      const second = await value('entry-secret')
      expect(await text()).toContain(line)
      await click('Save')
      await expect.poll(() => exists('Edit')).toBe(true)
      expect((await given()).save).toEqual({
        secret: second,
        secretCopied: false,
        copied: [first],
      })

      await click('Earlier versions')
      await hasTitle('Earlier versions of GitHub')
      expect(await text('main li')).toContain('In use')
      await page.click('main li:nth-child(2) button')
      await expect.poll(() => text('main li:nth-child(2)')).toContain(first)
    })

    it('keeps the one that was copied when the field is empty again', async () => {
      await generate()
      const first = await value('entry-secret')
      await copyPassword()
      await fill('entry-secret', '')
      await expect.poll(async () => (await given()).change).toEqual({
        copied: [first],
      })
      expect(await text()).toContain(line)
      await click('Cancel')
      await asks('Save your changes?')
      expect(await text('[role=alertdialog]')).toContain(sentence)
      await click('Save')
      await expect.poll(async () => (await given()).save).toEqual({
        copied: [first],
      })
    })

    it('keeps it for a new entry too', async () => {
      await click('Cancel')
      await page.click('#add')
      await hasTitle('Add password to Personal')
      await fill('entry-name', 'New shop')
      await generate()
      const first = await value('entry-secret')
      await copyPassword()
      await generate()
      const secret = await value('entry-secret')
      await click('Save')
      await expect.poll(async () => (await given()).save).toMatchObject({
        name: 'New shop',
        secret,
        copied: [first],
      })
    })

    describe('that Chrome copies, without the button', () => {
      /** As with the keyboard or Chrome's menu */
      async function press(command: 'copy' | 'cut') {
        await page.send('Input.dispatchKeyEvent', {
          type: 'rawKeyDown',
          commands: [command],
        })
        await page.send('Input.dispatchKeyEvent', { type: 'keyUp' })
      }
      const mark = (from: number, to: number) => page.eval((from, to) => {
        const field = document.getElementById('entry-secret') as HTMLInputElement
        field.focus()
        field.setSelectionRange(from, to)
      }, from, to)
      /** The text from the start of one element to the end of another */
      const markText = (from: string, to: string) => page.eval((from, to) => {
        const [start, end] = [from, to].map(selector => document.querySelector(selector)!.firstChild!)
        getSelection()!.setBaseAndExtent(start!, 0, end!, end!.textContent!.length)
      }, from, to)

      it('counts it', async () => {
        await generate()
        const first = await value('entry-secret')
        await mark(0, 20)
        await press('copy')
        await expect.poll(async () => (await given()).change).toEqual({ secret: first, secretCopied: true })
      })

      it('tells the app of an old one too, which is not kept as a new one', async () => {
        await click('Show password')
        await expect.poll(() => value('entry-secret')).not.toBe('')
        await mark(0, 3)
        await press('copy')
        await expect.poll(async () => (await given()).byHand).toBe(1)
        expect((await given()).change ?? {}).toEqual({})
      })

      it('counts it when it is cut', async () => {
        await generate()
        const first = await value('entry-secret')
        await mark(0, 20)
        await press('cut')
        await expect.poll(async () => (await given()).change).toEqual({
          copied: [first],
        })
        expect(await value('entry-secret')).toBe('')
      })

      it('does not count it if nothing is marked, or if it is hidden', async () => {
        await generate()
        const first = await value('entry-secret')
        await mark(3, 3)
        await press('copy')
        await press('cut')
        await click('Hide password')
        await mark(0, 20)
        await press('copy')
        await press('cut')
        await settle(page)
        expect((await given()).change).toEqual({ secret: first, secretCopied: false })
      })

      it.each([
        ['alone', '#generated'],
        ['with the title', '[role=dialog] h2'],
      ])('counts one in the generator, marked %s', async (_, from) => {
        await click('Generate')
        const first = await text('#generated')
        await markText(from, '#generated')
        await press('copy')
        await expect.poll(async () => (await given()).change).toEqual({
          copied: [first],
        })
        await click('Another one')
        await expect.poll(() => text('#generated')).not.toBe(first)
        await click('Use this password')
        await closed()
        expect(await text()).toContain(line)
        await click('Save')
        await expect.poll(async () => (await given()).save).toEqual({
          secret: expect.not.stringContaining(first),
          secretCopied: false,
          copied: [first],
        })
      })

      it('asks about one in the generator that was not used', async () => {
        await click('Generate')
        await markText('#generated', '#generated')
        await press('copy')
        await page.key('Escape')
        await closed()
        await click('Cancel')
        await asks('Save your changes?')
        expect(await text('[role=alertdialog]')).toContain(sentence)
      })

      it('knows that one in the generator was copied when it is used', async () => {
        await click('Generate')
        const secret = await text('#generated')
        await markText('#generated', '#generated')
        await press('copy')
        await click('Use this password')
        await closed()
        expect((await given()).change).toEqual({ secret, secretCopied: true })
        expect(await text()).not.toContain(line)
      })

      it('counts none in the generator if other text is marked', async () => {
        await click('Generate')
        await press('copy')
        await markText('[role=dialog] h2', '[role=dialog] h2')
        await press('copy')
        await settle(page)
        expect((await given()).change).toEqual({})
      })
    })

    it('keeps the last nine, in the order in which they were copied', async () => {
      const all: string[] = []
      for (let i = 0; i < 10; i++) {
        await generate()
        all.push(await value('entry-secret'))
        await copyPassword()
      }
      await expect.poll(async () => (await given()).change).toEqual({
        secret: all[9],
        secretCopied: true,
        copied: all.slice(0, 9),
      })
      await generate()
      await expect.poll(async () => (await given()).change).toEqual({
        secret: await value('entry-secret'),
        secretCopied: false,
        copied: all.slice(1),
      })
      // One that is copied again is the newest.
      await fill('entry-secret', all[4]!)
      await copyPassword()
      await fill('entry-secret', 'typed by hand')
      await expect.poll(async () => (await given()).change).toEqual({
        secret: 'typed by hand',
        copied: [
          ...all.slice(1, 4),
          ...all.slice(5),
          all[4],
        ],
      })
    })

    it('does not count one that was typed', async () => {
      await fill('entry-secret', 'typed by hand')
      await copyPassword()
      await generate()
      const secret = await value('entry-secret')
      expect(await text()).not.toContain(line)
      await click('Save')
      await expect.poll(async () => (await given()).save).toEqual({ secret, secretCopied: false })
    })

    describe('that comes back from a draft', () => {
      beforeEach(async () => {
        await open('drafts')
        await nav('Passwords')
        await click('Edit')
      })
      async function lockAndOpen() {
        await page.eval(() => {
          dispatchEvent(new Event('lock-now'))
        })
        await unlock()
        await click('Go on with Edited password: GitHub')
        await hasTitle('Edit GitHub')
      }
      async function isAsked(says: boolean) {
        await click('Cancel')
        await asks('Save your changes?')
        expect((await text('[role=alertdialog]')).includes(sentence)).toBe(says)
        await page.key('Escape')
        await closed()
      }

      it('knows that it was copied', async () => {
        await generate()
        const first = await value('entry-secret')
        await copyPassword()
        await lockAndOpen()
        expect(await value('entry-secret')).toBe(first)
        expect(await text()).not.toContain(line)
        await isAsked(true)
        await generate()
        const second = await value('entry-secret')
        expect(await text()).toContain(line)

        await lockAndOpen()
        expect(await text()).toContain(line)
        await isAsked(true)
        await click('Save')
        await expect.poll(async () => (await given()).save).toEqual({
          secret: second,
          secretCopied: false,
          copied: [first],
        })
      })

      it('knows that it was generated, and counts it when it is copied then', async () => {
        await generate()
        const first = await value('entry-secret')
        await lockAndOpen()
        await isAsked(false)
        await copyPassword()
        await generate()
        await click('Save')
        await expect.poll(async () => (await given()).save.copied).toEqual([first])
      })

      it('knows that it was typed', async () => {
        await fill('entry-secret', 'typed by hand')
        await lockAndOpen()
        await copyPassword()
        await isAsked(false)
        await click('Save')
        await expect.poll(async () => (await given()).save).toEqual({ secret: 'typed by hand' })
      })
    })
  })
})

describe('when the entry changed elsewhere', () => {
  it('shows both values, and saves only after a choice for each', async () => {
    await open('save=changed')
    await click('Edit')
    await fill('entry-name', 'GitHub 2')
    await click('Save')
    await expect.poll(() => text('[role=dialog] h2')).toBe('GitHub was also changed elsewhere')
    const save = () => page.eval(() => [
      ...document.querySelectorAll<HTMLButtonElement>('[role=dialog] button'),
    ].find(button => button.textContent.trim() === 'Save')!.disabled)
    expect(await page.eval(() => document.querySelectorAll('[role=dialog] [data-state=checked]').length)).toBe(0)
    expect(await save()).toBe(true)
    expect(await text('[role=dialog]')).toContain('alex.work@example.com')
    expect(await text('[role=dialog]')).toContain('github.com and subdomains, gist.github.com')
    // The secrets are hidden at first.
    expect(await text('[role=dialog]')).not.toContain('new-password')
    await click('Show Setup key, the saved one')
    await expect.poll(() => text('[role=dialog]')).toContain('their-new-password')
    expect(await text('[role=dialog]')).not.toContain('my-new-password')

    for (const [group, side] of [
      [1, 1],
      [2, 2],
      [3, 1],
    ]) {
      expect(await save()).toBe(true)
      await page.click(`[role=dialog] section:nth-of-type(${group}) [role=radiogroup] > :nth-child(${side}) [role=radio]`)
    }
    await expect.poll(save).toBe(false)
    await click('Save')
    await closed()
    expect((await given()).picks).toEqual({ account: 'mine', secret: 'theirs', websites: 'mine' })
  })

  it('goes back to the form without a choice', async () => {
    await open('save=changed')
    await click('Edit')
    await fill('entry-name', 'GitHub 2')
    await click('Save')
    await click('Back to the form')
    await closed()
    expect(await value('entry-name')).toBe('GitHub 2')
  })

  it.each([
    [
      'trash',
      'GitHub is in the trash',
      ['Keep editing', 'Restore and save', 'Save as a new entry'],
    ],
    [
      'erased',
      'GitHub was erased',
      ['Keep editing', 'Save as a new entry'],
    ],
  ])('offers what is possible: %s', async (how, name, answers) => {
    await open(`save=${how}`)
    await click('Edit')
    await fill('entry-name', 'GitHub 2')
    await click('Save')
    await asks(name)
    await hasFocus('Keep editing')
    expect(await page.eval(() => [
      ...document.querySelectorAll('[role=alertdialog] button'),
    ].map(button => button.textContent.trim()))).toEqual(answers)
    await page.key('Escape')
    await closed()
    expect(await value('entry-name')).toBe('GitHub 2')
  })
})

describe('a draft', () => {
  beforeEach(() => open('drafts'))

  it('is offered, and opens with what was typed', async () => {
    expect(await text('body')).toContain('Your changes are not saved yet')
    await click('Go on with Edited password: GitHub')
    await hasTitle('Edit GitHub')
    expect(await value('entry-secret')).toBe('typed-before-it-locked')
    expect(await value('entry-notes')).toBe('Changed on Sunday')
    await page.key('Escape')
    await asks('Save your changes?')
  })

  it('is discarded only after a question', async () => {
    await click('Discard Edited password: GitHub')
    await asks('Discard these changes?')
    await hasFocus('Keep them')
    await page.key('Escape')
    await closed()
    expect(await exists('Go on with Edited password: GitHub')).toBe(true)
    await click('Discard Edited password: GitHub')
    await asks('Discard these changes?')
    await click('Discard')
    await expect.poll(() => exists('Go on with Edited password: GitHub')).toBe(false)
    // One that is damaged can only be deleted.
    expect(await exists('Go on with Unsaved form')).toBe(false)
    expect(await exists('Discard Unsaved form')).toBe(true)
  })
})

describe('the focus', () => {
  it('is at the next entry after deleting, and at the entry after Undo', async () => {
    await click('Edit')
    await page.eval(() => [
      ...document.querySelectorAll<HTMLElement>('main button'),
    ].find(button => button.textContent.trim() === 'Move to trash')!.focus())
    await page.key('Enter')
    await hasTitle('Google')
    await hasFocus('Edit')
    // The toasts are loaded when the first one is shown.
    await expect.poll(() => exists('Undo')).toBe(true)
    await page.key('F8')
    await page.key('Tab')
    await page.key('Tab')
    await hasFocus('Undo')
    await page.key('Enter')
    await hasTitle('GitHub')
    await hasFocus('Edit')
  })

  it('goes to the password after switching to a locked vault', async () => {
    await page.click('nav button:nth-of-type(2)')
    await expect.poll(() => text()).toContain('Master password')
    await unlock()
    await expect.poll(() => page.eval(() => document.activeElement!.localName)).not.toBe('body')
  })

  it('goes to the next row in the trash, and to the title when it is empty', async () => {
    await nav('Trash')
    await page.eval(() => document.querySelector<HTMLElement>('main li button')!.focus())
    await page.key('Enter')
    await hasFocus('Restore Old forum')
    await page.key('Enter')
    await expect.poll(() => text()).toContain('The trash is empty.')
    await expect.poll(() => page.eval(() => document.activeElement === document.querySelector('main h2'))).toBe(true)
  })

  it('is somewhere after erasing', async () => {
    await nav('Trash')
    await click('Erase Old shop')
    await asks('Erase 1 entry permanently?')
    await click('Erase 1 entry')
    await closed()
    await hasFocus('Restore Old forum')
  })
})

describe('the trash', () => {
  beforeEach(() => nav('Trash'))

  it('says since when, and what is due', async () => {
    await hasTitle('Trash')
    expect(await text()).toContain('1 entry has been here for 30 days. Nothing is erased until you choose.')
    expect(await text('main li')).toMatch(/Code · alex@example\.com · in the trash since \d+\s\w+/)
  })

  it('starts on "Keep in trash", names what would be gone, and erases nothing by itself', async () => {
    await click('Review before erasing')
    await asks('Erase 1 entry permanently?')
    await hasFocus('Keep in trash')
    expect(await text('[role=alertdialog] ul')).toContain('Old shop')
    expect(await text('[role=alertdialog] ul')).not.toContain('Old forum')
    expect(await text('[role=alertdialog]')).toContain('exported backups can still hold')
    expect(await page.eval(() => document.querySelector('[role=alertdialog] [role=checkbox]')!.ariaChecked)).toBe('false')
    await page.key('Enter')
    await closed()
    expect(await text()).toContain('Old shop')
  })

  it('names the unsaved forms that go with an entry, and no others', async () => {
    await open('drafts')
    await nav('Trash')
    await click('Erase Old shop')
    await asks('Erase 1 entry permanently?')
    expect(await text('[role=alertdialog]')).toContain('1 unsaved form goes too')
    await click('Keep in trash')
    await closed()
    await click('Erase Old forum')
    await asks('Erase 1 entry permanently?')
    expect(await text('[role=alertdialog]')).not.toContain('unsaved form')
  })

  it('offers everything when nothing is due', async () => {
    await click('Restore Old shop')
    await click('Empty the trash')
    await asks('Erase 1 entry permanently?')
    expect(await text('[role=alertdialog] ul')).toContain('Old forum')
  })

  it('has a quiet line above the page, which can wait', async () => {
    await nav('Codes')
    await click('Review')
    await hasTitle('Trash')
    await click('Not now')
    await expect.poll(() => exists('Not now')).toBe(false)
  })
})

describe('a secret', () => {
  const secret = () => text('[data-secret]')

  it('hides after 30 seconds', async () => {
    await hurry(page)
    await click('Show')
    await click('Show notes')
    await expect.poll(secret).toBe('482 913')
    expect(await text()).toContain('Recovery codes')
    await expect.poll(secret).toBe('••• •••')
    await expect.poll(() => text()).not.toContain('Recovery codes')
  })

  it('is hidden again after leaving the entry', async () => {
    await click('Show')
    await expect.poll(secret).toBe('482 913')
    await row('Google')
    await hasTitle('Google')
    expect(await secret()).toBe('••• •••')
    await row('GitHub')
    await hasTitle('GitHub')
    expect(await secret()).toBe('••• •••')
  })

  it('hides after 30 seconds in a form, also one that is being typed', async () => {
    await hurry(page)
    await click('Edit')
    await click('Show setup key')
    await click('Show notes')
    await expect.poll(() => value('entry-secret')).toBe('JBSWY3DPEHPK3PXP')
    await expect.poll(() => value('entry-secret')).toBe('')
    await expect.poll(() => page.eval(() => !document.getElementById('entry-notes'))).toBe(true)
    expect((await given()).change).toEqual({})

    await fill('entry-secret', 'ABCDEFGH')
    await click('Show setup key')
    const type = () => page.eval(() => (document.getElementById('entry-secret') as HTMLInputElement).type)
    expect(await type()).toBe('text')
    await expect.poll(type).toBe('password')
    expect(await value('entry-secret')).toBe('ABCDEFGH')
  })

  it('hides after 30 seconds among the earlier versions', async () => {
    await hurry(page)
    await click('Earlier versions')
    await page.click('main li:nth-child(2) button')
    await expect.poll(() => text()).toContain('old-JBSW')
    await expect.poll(() => text()).not.toContain('old-JBSW')
  })
})

describe('earlier versions', () => {
  it('can be brought back, one at a time shown', async () => {
    await click('Earlier versions')
    await hasTitle('Earlier versions of GitHub')
    expect(await text('main li')).toContain('In use')
    await page.click('main li:nth-child(2) button')
    await page.click('main li:nth-child(3) button')
    await expect.poll(() => text()).toContain('older-JBSW')
    expect(await text()).not.toContain('old-JBSW')
    await page.click('main li:nth-child(3) button:last-child')
    await expect.poll(() => page.eval(() => document.querySelectorAll('main section section:first-of-type li').length)).toBe(4)
    expect(await text('main li')).toContain('In use')
  })

  it('are cleared only after a question, which says what stays', async () => {
    await click('Earlier versions')
    await click('Clear earlier versions: Setup key')
    await asks('Clear 2 earlier versions?')
    await hasFocus('Keep them')
    expect(await text('[role=alertdialog]')).toContain('exported backups can still hold them')
    await click('Clear')
    await closed()
    expect(await exists('Clear earlier versions: Setup key')).toBe(false)
    expect(await page.eval(() => document.activeElement!.localName)).not.toBe('body')
  })

  it('are not cleared while they are part of a conflict', async () => {
    await row('My bank')
    await click('Compare them')
    await click('Clear earlier versions: Setup key')
    await asks('Clear 1 earlier version?')
  })

  it.each([
    ['Keep the newest', 3],
    ['Use this one', 4],
  ])('end a conflict: %s', async (answer, versions) => {
    await row('My bank')
    expect(await text()).toContain('Changed on two devices')
    await click('Compare them')
    await page.eval((answer) => {
      [
        ...document.querySelectorAll<HTMLElement>('main button'),
      ].find(button => button.textContent.trim() === answer)!.click()
    }, answer)
    await expect.poll(() => text()).not.toContain('Changed on two devices')
    expect(await page.eval(() => document.querySelectorAll('main li').length)).toBe(versions)
  })
})

it('changes nothing of an entry that only a newer version understands', async () => {
  await row('From the future')
  await hasTitle('From the future')
  expect(await text()).toContain('Made by a newer version of y3p')
  expect(await exists('Edit')).toBe(false)
})

it('says in the left column what the backup of the vault is', async () => {
  expect(await text('nav')).toMatch(/Last backup \d+\s[A-Z][a-z]+/)
  expect(await exists('Back up again')).toBe(false)
  await nav('Vault 02')
  // It is locked, so nobody knows.
  await expect.poll(() => text('nav')).not.toMatch(/backup/i)
  expect(await text('nav')).not.toContain('Not backed up')
  expect(await exists('Back up now')).toBe(false)
})

describe('the list', () => {
  const isSelected = (name: string) => expect.poll(() => text('[role=grid] [aria-selected=true] b')).toBe(name)

  it('opens an entry and copies nothing', async () => {
    await isSelected('GitHub')
    await row('Google')
    await hasTitle('Google')
    await isSelected('Google')
    await settle(page)
    expect(await page.eval(() => document.body.textContent)).not.toContain('Copied')
    expect(await page.eval(() => document.querySelectorAll('[role=grid] [aria-label]').length)).toBe(0)
  })

  it('opens one after the other with the arrow keys', async () => {
    await page.click('[type=search]')
    await page.key('ArrowDown')
    await hasTitle('Google')
    await page.key('ArrowUp')
    await page.key('ArrowUp')
    await hasTitle('From the future')
    await isSelected('From the future')
    await hasFocus('Search codes')
  })

  it('opens what was searched for with Enter, and nothing before that', async () => {
    await page.click('[type=search]')
    await page.type('bank')
    await expect.poll(() => text('[role=grid]')).toContain('My bank')
    expect(await title()).toBe('GitHub')
    await page.key('Enter')
    await hasTitle('My bank')
    await page.key('Escape')
    await isSelected('My bank')
  })

  it('has no current row when a search finds nothing', async () => {
    const pointsTo = () => page.eval(() => document.querySelector('[type=search]')!.getAttribute('aria-activedescendant'))
    await page.click('[type=search]')
    expect(await pointsTo()).not.toBeNull()
    await page.type('zzzz')
    await expect.poll(() => page.eval(() => !document.querySelector('[role=grid]'))).toBe(true)
    expect(await pointsTo()).toBeNull()
  })

  it('can add an entry beside the search field', async () => {
    await click('Add an entry')
    await hasTitle('Add code to Personal')
  })
})

describe('a code for the form', () => {
  beforeEach(async () => {
    await click('Add an entry')
    await hasFocus('entry-name')
  })
  const websites = async () => (await given()).change.websites

  it('comes from a link, with its unusual settings on the screen', async () => {
    await click('Paste a setup link')
    await hasFocus('setup-link')
    await page.type('https://example.com')
    await click('Read the link')
    await expect.poll(() => text('[role=dialog]')).toContain('This is not a setup link')
    await fill('setup-link', 'otpauth://any')
    await click('Read the link')
    await closed()
    expect(await value('entry-name')).toBe('From a link')
    expect(await value('entry-account')).toBe('alex')
    expect(await value('entry-secret')).toBe('ABCDEFGH')
    expect(await value('entry-period')).toBe('60')
    expect(await page.eval(() => document.querySelector('details')!.open)).toBe(true)
    expect((await given()).change).toMatchObject({
      secret: 'ABCDEFGH',
      algorithm: 'sha256',
      digits: 8,
      period: 60,
    })
    expect(await websites()).toEqual([
      { address: 'https://shop.example', subdomains: false },
    ])
  })

  it('leaves a name that was typed, and is picked if there are several', async () => {
    await page.type('Mine')
    await click('Paste a setup link')
    await hasFocus('setup-link')
    await page.type('several')
    await click('Read the link')
    await expect.poll(() => text('[role=dialog]')).toContain('2 codes found')
    await page.click('[role=dialog] li:nth-child(2) button')
    await closed()
    expect(await value('entry-name')).toBe('Mine')
    expect(await value('entry-secret')).toBe('ABCDEFGH')
  })
})

it('moves an entry from its page too', async () => {
  await click('Move to another vault')
  await expect.poll(() => text('[role=dialog]')).toContain('Unlock the other vault first.')
})

it('moves an entry only to a vault that is open', async () => {
  await click('Edit')
  await click('Move to another vault')
  await expect.poll(() => text('[role=dialog]')).toContain('Unlock the other vault first.')
  await page.key('Escape')
  await closed()
  await nav('Vault 02')
  await unlock()
  await nav('Personal')
  await click('Edit')
  await click('Move to another vault')
  await expect.poll(() => text('[role=dialog]')).toContain('Work · 02')
  await click('Move')
  await closed()
  await hasTitle('Google')
  await expect.poll(() => page.eval(() => document.activeElement!.localName)).not.toBe('body')
})

it('shows the code that a later version put beside a password', async () => {
  await nav('Passwords')
  await row('GitHub')
  expect(await exists('Show the one-time code')).toBe(false)
  await row('Google')
  await hasTitle('Google')
  expect(await text('main article')).not.toContain('482 913')
  await click('Show the one-time code')
  await expect.poll(() => text('main article')).toContain('482 913')
  await click('Hide the one-time code')
  await expect.poll(() => text('main article')).not.toContain('482 913')
})

it('says nothing secret to a screen reader before it is shown', async () => {
  const spoken = async () => JSON.stringify((await page.send('Accessibility.getFullAXTree')).nodes
    .filter(({ ignored }: any) => !ignored).map(({ name }: any) => name?.value))
  expect(await spoken()).not.toMatch(/482|•/)
  await click('Show')
  await expect.poll(spoken).toContain('482 913')
})

describe.each(['none', 'active'])('with forced colours: %s', (forced) => {
  beforeEach(() => page.send('Emulation.setEmulatedMedia', {
    features: [
      { name: 'forced-colors', value: forced },
      { name: 'prefers-reduced-motion', value: 'reduce' },
    ],
  }))

  it.each([
    [
      'an entry',
      () => row('My bank'),
      15,
    ],
    [
      'a form',
      async () => {
        await click('Edit')
        await page.click('#entry-icon')
      },
      20,
    ],
    [
      'the trash',
      () => nav('Trash'),
      12,
    ],
  ])('shows the focus everywhere: %s', async (_, go, least) => {
    await go()
    await page.eval(() => document.querySelector<HTMLElement>('nav button')!.focus())
    let stops = 0
    for (; stops < 40; stops++) {
      await page.key('Tab')
      const { name, ring, colours } = await ringOf(page)
      if (name === 'body')
        break
      expect(ring, name).toBe(true)
      expect((await contrastOf(page, [colours]))[0], name).toBeGreaterThanOrEqual(3)
    }
    expect(stops).toBeGreaterThanOrEqual(least)
  })
})

describe('with large text', () => {
  const screens: [string, () => Promise<unknown>][] = [
    [
      'an entry',
      () => click('Show notes'),
    ],
    [
      'a form',
      async () => {
        await click('Edit')
        await page.click('#entry-icon')
        await page.click('summary')
        await click('Show notes')
        await fill('entry-name', '')
        await click('Save')
      },
    ],
    [
      'the trash',
      () => nav('Trash'),
    ],
    [
      'the earlier versions',
      async () => {
        await row('My bank')
        await click('Compare them')
      },
    ],
    [
      'a draft',
      () => open('drafts'),
    ],
    [
      'the generator',
      async () => {
        await nav('Passwords')
        await click('Edit')
        await click('Generate')
      },
    ],
    [
      'a password that is kept',
      async () => {
        await nav('Passwords')
        await click('Edit')
        for (let i = 0; i < 2; i++) {
          await click('Generate')
          await click('Use this password')
          await closed()
          if (!i)
            await copyPassword()
        }
        await expect.poll(() => text()).toContain('is kept in Earlier versions.')
      },
    ],
    [
      'the question before erasing',
      async () => {
        await nav('Trash')
        await click('Review before erasing')
      },
    ],
  ]
  it.each(screens)('cuts nothing off: %s', async (_, go) => {
    await go()
    for (const width of [1200, 800, 360]) {
      await page.send('Emulation.setDeviceMetricsOverride', {
        width,
        height: 900,
        deviceScaleFactor: 1,
        mobile: false,
      })
      // As Chrome's setting for the size of the text does it
      await page.eval(() => {
        document.documentElement.style.fontSize = '200%'
      })
      await settle(page)
      // The radio buttons of the icons are fields without text, and without an id.
      expect((await cutOff(page)).filter(Boolean), `${width} px`).toEqual([])
      expect(await page.eval(() => document.documentElement.scrollWidth), `${width} px`).toBeLessThanOrEqual(width)
    }
  })
})

describe('on a narrow page', () => {
  const size = (width: number) => page.send('Emulation.setDeviceMetricsOverride', {
    width,
    height: 700,
    deviceScaleFactor: 1,
    mobile: false,
  })
  const boxes = () => page.eval(() => ['nav', '[aria-label=Entries]', 'main'].map((selector) => {
    const { left, top, width } = document.querySelector(selector)!.getBoundingClientRect()
    return {
      left,
      top: Math.round(top),
      width: Math.round(width),
    }
  }))

  it('has a bar above the list and the entry', async () => {
    await size(800)
    await settle(page)
    const [nav, list, main] = await boxes()
    expect(nav).toMatchObject({ left: 0, width: 800 })
    expect(list!.top).toBeGreaterThan(nav!.top)
    expect(list!.width).toBeGreaterThan(400)
    expect(main!.top).toBe(list!.top)
    expect(await exists('Lock Personal')).toBe(true)
  })

  it('switches the vault in a menu', async () => {
    await size(800)
    await settle(page)
    expect(await page.eval(() => [
      ...document.querySelectorAll('nav button[aria-current]'),
    ].filter(button => button.checkVisibility()).map(button => button.textContent.trim().split(/\s/)[0]))).toEqual([
      'Codes',
      'Passwords',
      'Tokens',
      'Trash',
      'Settings',
    ])
    await page.click('nav [aria-haspopup=menu]')
    await expect.poll(() => page.eval(() => document.querySelectorAll('[role=menuitemradio]').length)).toBe(2)
    await page.click('[role=menuitemradio]:last-of-type')
    await expect.poll(() => text('nav [aria-haspopup=menu]')).toContain('Vault 02')
  })
})

describe('on a phone', () => {
  beforeEach(() => asPhone(page))
  const sees = () => page.eval(() => ['[role=grid]', 'main h2'].map(selector => !!document.querySelector(selector)?.checkVisibility()))
  const press = (label: string) => click(label)

  it('copies with a tap on a row, and opens the entry with its button', async () => {
    await expect.poll(sees).toEqual([true, false])
    await row('Google')
    await expect.poll(() => text('[role=grid]')).toContain('Code copied.')
    expect(await sees()).toEqual([true, false])

    await press('Open Google, alex@example.com')
    await expect.poll(sees).toEqual([false, true])
    expect(await title()).toBe('Google')
    await press('Back')
    await expect.poll(sees).toEqual([true, false])
    await hasFocus('Open Google, alex@example.com')
  })

  it('keeps the place in the list behind an entry and its form', async () => {
    await asPhone(page, 390, 420)
    const top = () => page.eval(() => document.querySelector('[role=grid]')!.parentElement!.scrollTop)
    await page.eval(() => document.querySelector('[role=grid]')!.parentElement!.scrollTo(0, 150))
    const before = await top()
    expect(before).toBeGreaterThan(50)
    await page.eval(() => document.querySelectorAll<HTMLElement>('[data-open]')[4]!.click())
    await press('Edit')
    await hasFocus('entry-name')
    await press('Cancel')
    await press('Back')
    await expect.poll(sees).toEqual([true, false])
    expect(await top()).toBe(before)
  })

  it('has no keyboard over the list: nothing takes the focus into the search field', async () => {
    await settle(page)
    expect(await focused(page)).toBe('body')
    await press('Open Google, alex@example.com')
    await press('Edit')
    await press('Move to trash')
    await expect.poll(sees).toEqual([true, false])
    await settle(page)
    expect(await focused(page)).not.toBe('Search codes')
  })

  it('has targets for fingers, and fields that Safari does not zoom in on', async () => {
    const small = () => page.eval(() => [
      ...document.querySelectorAll<HTMLElement>('button, input'),
    ].filter(element => element.checkVisibility() && element.getBoundingClientRect().height < 44).map(element => element.ariaLabel ?? element.textContent))
    const texts = () => page.eval(() => Array.from(document.querySelectorAll('input, textarea'), field => Number.parseFloat(getComputedStyle(field).fontSize)).filter(size => size < 16))
    const check = async (where: string) => {
      expect(await small(), where).toEqual([])
      expect(await texts(), where).toEqual([])
    }
    // The sidebar of a wide page goes.
    await expect.poll(small).toEqual([])
    await check('the list')
    await press('Open Google, alex@example.com')
    await check('an entry')
    await press('Edit')
    await hasFocus('entry-name')
    await check('a form')
    await press('Cancel')
    await press('Lock Personal')
    await expect.poll(() => text('h1:not(.sr-only)')).toContain('Unlock')
    await check('the lock screen')
    // Above the keyboard, which takes about 340 px
    expect(await page.eval(() => document.querySelector('[type=submit]')!.getBoundingClientRect().bottom)).toBeLessThan(844 - 340)
  })
})
