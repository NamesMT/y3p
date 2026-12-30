import type { Browser, Page, Route, Site } from '@local/browser-tests'
import type { Fields, Values } from '../src/fill/page'
import type { FillResult } from '../src/fill/start'
import { setTimeout as sleep } from 'node:timers/promises'
import { ANY_SITE, launch } from '@local/browser-tests'
import { afterAll, afterEach, beforeAll, describe, expect, it, vi } from 'vitest'

// The page of the tests fills the tab in front, as the popup will. It gets access to it by a real click on
// the toolbar button. All names and passwords are invented.

const LOGIN: Values = { account: 'ada@mail.example', password: 'invented password' }
const CODE: Values = { code: '492817' }

const FORM = `<form>
  <input name=user autocomplete=username>
  <input name=pass type=password>
  <input name=code autocomplete=one-time-code>
</form>`

interface Asked extends Fields {
  origin: string
}

interface Filling {
  choose: (values: Values | null) => void
  result: Promise<FillResult>
}

declare const filling: Filling
declare const sent: unknown[]

describe.each(['157', 'current'] as const)('in Chrome %s', (version) => {
  let browser: Browser
  let app: Page
  let opened: Page[] = []
  beforeAll(async () => {
    browser = await launch({ extension: 'test', chrome: version, args: ANY_SITE })
    app = await browser.page('test.html')
    await vi.waitFor(async () => expect(await app.eval(() => 'modules' in globalThis)).toBe(true))
  })
  afterEach(async () => {
    for (const page of opened) {
      if (await page.isOpen())
        await page.close()
    }
    opened = []
  })
  afterAll(() => browser?.close())

  /** Opens a page in front, and clicks on the button of the extension. */
  async function visit(address: string): Promise<Page> {
    const page = await browser.page(address)
    opened.push(page)
    await browser.click(page)
    await (await browser.popup()).close()
    return page
  }

  async function secure(routes: Record<string, Route>): Promise<Site> {
    return await browser.site(routes, { secure: true })
  }

  async function show(body: string): Promise<Page> {
    const site = await secure({ '/': body })
    return await visit(site.url('/', 'shop.example'))
  }

  /** Until the values are asked for, or until it is over. */
  async function begin(): Promise<Asked | FillResult> {
    return await app.eval(async () => {
      const [tab] = await chrome.tabs.query({ active: true, currentWindow: true })
      const asked = Promise.withResolvers<Asked>()
      const values = Promise.withResolvers<Values | null>()
      const result = modules.fill(tab!.id!, (origin, fields) => {
        asked.resolve({ origin, ...fields })
        return values.promise
      })
      Object.assign(globalThis, {
        filling: { choose: values.resolve, result } satisfies Filling,
      })
      return await Promise.race([
        asked.promise,
        result,
      ])
    })
  }

  async function end(values: Values | null): Promise<FillResult> {
    return await app.eval((values) => {
      filling.choose(values)
      return filling.result
    }, values)
  }

  async function fill(values: Values | null): Promise<FillResult> {
    await begin()
    return await end(values)
  }

  /** What is in the fields of a page, also in shadow roots and frames. Empty ones are left out. */
  async function valuesIn(page: Page): Promise<Record<string, string>> {
    return await page.eval(() => {
      const inputs = (root: Document | ShadowRoot): HTMLInputElement[] => [
        ...root.querySelectorAll('*'),
      ].flatMap((element) => {
        if (element.localName === 'iframe')
          return inputs((element as HTMLIFrameElement).contentDocument ?? new Document())
        if (element.shadowRoot)
          return inputs(element.shadowRoot)
        return element.localName === 'input'
          ? [element as HTMLInputElement]
          : []
      })
      return Object.fromEntries(inputs(document)
        .filter(input => input.value && !input.readOnly)
        .map((input): [string, string] => [input.name, input.value]))
    })
  }

  const user = 'ada@mail.example'
  const pass = 'invented password'
  const boxes = (count: number, attributes = 'maxlength=1') =>
    Array.from({ length: count }, (_, index) => `<input name=b${index} ${attributes} style="width: 20px">`).join('')
  const inBoxes = {
    b0: '4',
    b1: '9',
    b2: '2',
    b3: '8',
    b4: '1',
    b5: '7',
  }

  describe('finds the fields', () => {
    it.each<[string, string, { login?: object, code?: object }]>([
      [
        'a login',
        FORM,
        {
          login: { user, pass },
          code: { code: '492817' },
        },
      ],
      [
        'a login that says nothing',
        `
        <form><input name=q><button>Search</button></form>
        <form><input name=company><input name=mail type=email><input name=pass type=password><input name=after></form>
      `,
        {
          login: { mail: user, pass },
        },
      ],
      [
        'fields without a form',
        '<input name=user><input name=pass type=password>',
        {
          login: { user, pass },
        },
      ],
      [
        'a password alone',
        '<form><input name=q></form><form><input name=pass type=password></form>',
        {
          login: { pass },
        },
      ],
      [
        'the account first',
        '<form><input name=q></form><form><input name=user autocomplete="username webauthn"></form>',
        {
          login: { user },
        },
      ],
      [
        'the account first, by email',
        '<input name=mail type=email autocomplete=email>',
        {
          login: { mail: user },
        },
      ],
      ['a contact form', '<form><input name=name><input name=mail type=email autocomplete=email></form>', {}],
      ['two that ask for an account', '<form><input name=a autocomplete=username></form><form><input name=b autocomplete=username></form>', {}],
      ['a form to sign up', `<form>
        <input name=mail type=email autocomplete=email><input name=pass type=password autocomplete=new-password>
      </form>`, {}],
      ['a form to sign up that adds a word of its own', `<form>
        <input name=mail type=email><input name=pass type=password autocomplete="nonsense New-Password">
      </form>`, {}],
      ['a form to sign up that says nothing', `<form>
        <input name=mail type=email><input name=pass type=password><input name=again type=password>
      </form>`, {}],
      ['a form to sign up that says little', `<form>
        <input name=user autocomplete=username><input name=pass type=password autocomplete=new-password><input name=again type=password>
      </form>`, {}],
      [
        'a changed password',
        `<form>
        <input name=old type=password autocomplete=current-password>
        <input name=new type=password autocomplete=new-password><input name=again type=password autocomplete=new-password>
      </form>`,
        {
          login: { old: pass },
        },
      ],
      ['two current passwords', `
        <input name=a type=password autocomplete=current-password><input name=b type=password autocomplete=current-password>
      `, {}],
      [
        'a login beside a form to sign up',
        `
        <form><input name=mail type=email autocomplete=email><input name=new type=password autocomplete=new-password></form>
        <form><input name=user type=text><input name=pass type=password autocomplete=current-password></form>
      `,
        {
          login: { user, pass },
        },
      ],
      [
        'hidden fields',
        `<form>
        <input name=user autocomplete=username>
        <input name=none autocomplete=username style="display: none">
        <input name=unseen autocomplete=username style="visibility: hidden">
        <div style="opacity: 0"><input name=clear autocomplete=username></div>
        <input name=away autocomplete=username style="position: absolute; left: -9999px">
        <input name=above autocomplete=username style="position: absolute; top: -9999px">
        <input name=tiny autocomplete=username style="width: 1px; height: 1px; padding: 0; border: 0">
        <input name=off autocomplete=username disabled>
        <fieldset disabled><input name=group autocomplete=username></fieldset>
        <input name=fixed autocomplete=username readonly value=before>
        <input name=pass type=password>
        <input name=trap type=password style="position: absolute; left: -9999px">
      </form>`,
        {
          login: { user, pass },
        },
      ],
      [
        'the account, and a password in a closed panel',
        `<form><input name=user autocomplete=username>
        <div style="height: 0; overflow: hidden"><input name=pass type=password></div>
      </form>`,
        {
          login: { user },
        },
      ],
      [
        'a login beside closed panels',
        `
        <form><input name=user><input name=pass type=password></form>
        <div style="max-height: 0; overflow: hidden"><form><input name=mail type=email><input name=new type=password></form></div>
        <div style="max-height: 0; overflow: auto"><input name=scrolled type=password></div>
        <div style="display: grid; grid-template-rows: 0fr"><div style="overflow: hidden"><input name=row type=password></div></div>
        <div style="width: 300px; overflow: hidden; position: relative">
          <input name=slid type=password style="position: relative; left: 400px">
          <input name=placed type=password style="position: absolute; left: 400px">
        </div>
      `,
        {
          login: { user, pass },
        },
      ],
      [
        'a menu that hangs out of a bar',
        `<div style="height: 20px; overflow: hidden"><form style="position: absolute; top: 100px">
        <input name=user><input name=pass type=password>
      </form></div>`,
        {
          login: { user, pass },
        },
      ],
      [
        'a dialog that is fixed in a closed panel',
        `<div style="height: 0; overflow: hidden; position: relative"><form style="position: fixed; top: 100px">
        <input name=user><input name=pass type=password>
      </form></div>`,
        {
          login: { user, pass },
        },
      ],
      [
        'a box that scrolls in one that does not',
        `<div style="height: 60px; overflow: hidden"><div style="height: 60px; overflow: auto"><form>
        <input name=user><p style="height: 400px"></p><input name=pass type=password>
      </form></div></div>`,
        {
          login: { user, pass },
        },
      ],
      [
        'a box that scrolls from right to left',
        `<div id=box dir=rtl style="width: 200px; overflow: auto; white-space: nowrap"><form>
        <input name=user style="width: 250px"><input name=pass type=password style="width: 250px">
      </form></div><script>box.scrollLeft = -1000</script>`,
        {
          login: { user, pass },
        },
      ],
      [
        'a box that scrolls from the bottom up',
        `<div id=box style="height: 60px; overflow: auto; display: flex; flex-direction: column-reverse"><form>
        <input name=user><input name=pass type=password><p style="height: 400px"></p>
      </form></div><script>box.scrollTop = -1000</script>`,
        {
          login: { user, pass },
        },
      ],
      ['only hidden fields', '<div style="display: none"><input name=user autocomplete=username><input name=pass type=password></div>', {}],
      [
        'fields that are scrolled away',
        `<div id=box style="height: 60px; overflow: auto"><form>
        <input name=user><p style="height: 400px"></p><input name=pass type=password>
      </form></div><script>box.scrollTop = 1000</script>`,
        {
          login: { user, pass },
        },
      ],
      [
        'open shadow roots',
        `<div id=outer></div><script>
        const root = outer.attachShadow({ mode: 'open' })
        root.innerHTML = '<input name=user><div></div>'
        root.querySelector('div').attachShadow({ mode: 'open' }).innerHTML = '<input name=pass type=password>'
      </script>`,
        {
          login: { user, pass },
        },
      ],
      [
        'a frame of the same origin',
        '<iframe src=/form width=400 height=200></iframe>',
        {
          login: { user, pass },
          code: { code: '492817' },
        },
      ],
      [
        'a frame that is written by the page',
        '<iframe srcdoc="<input name=user><input name=pass type=password>"></iframe>',
        {
          login: { user, pass },
        },
      ],

      [
        'a field for digits that speaks of a code',
        '<label>Your 6-digit code <input name=x inputmode=numeric></label>',
        {
          code: { x: '492817' },
        },
      ],
      [
        'a number with a telling name',
        '<input name=totp type=number>',
        {
          code: { totp: '492817' },
        },
      ],
      [
        'a pattern for digits',
        '<input name=x id=otp-1 pattern="[0-9]{6}">',
        {
          code: { x: '492817' },
        },
      ],
      ['a postal code', '<label>Postal code <input name=x inputmode=numeric></label>', {}],
      ['a code of a card', '<input name=cvc-code inputmode=numeric><input name=x autocomplete=cc-csc inputmode=numeric aria-label=code>', {}],
      ['digits without a word', '<input name=amount type=number>', {}],
      ['a code that is no number', '<label>Discount or code <input name=code></label>', {}],
      ['two that speak of a code', '<input name=code1 type=tel><input name=code2 type=tel>', {}],
      [
        'a code that is shown as dots',
        '<input name=x type=password autocomplete=one-time-code>',
        {
          code: { x: '492817' },
        },
      ],
      ['a field for only four digits', '<input name=x autocomplete=one-time-code maxlength=4>', {}],
      [
        'six boxes',
        `<form>${boxes(6)}</form>`,
        { code: inBoxes },
      ],
      [
        'six boxes of which the first says it',
        `<input name=b0 autocomplete=one-time-code>${boxes(6).slice(boxes(1).length).replaceAll(/b(\d)/g, 'b$1')}`,
        { code: inBoxes },
      ],
      [
        'six boxes that all say it',
        boxes(6, 'autocomplete=one-time-code'),
        { code: inBoxes },
      ],
      [
        'six boxes in shadow roots',
        `<p>${'<span></span>'.repeat(6)}</p><script>
        document.querySelectorAll('span').forEach((box, index) => {
          box.attachShadow({ mode: 'open' }).innerHTML = '<input maxlength=1 name=b' + index + '>'
        })
      </script>`,
        { code: inBoxes },
      ],
      [
        'five boxes',
        boxes(5),
        {},
      ],
      [
        'nine boxes',
        boxes(9),
        {},
      ],
      ['two rows of boxes', `<form>${boxes(6)}</form><form>${boxes(6).replaceAll('b', 'c')}</form>`, {}],
      [
        'boxes for a secret number',
        boxes(6, 'maxlength=1 type=password'),
        {},
      ],
      [
        'a code and a date in boxes',
        `<input name=x autocomplete=one-time-code><p>Born <input name=q></p>${boxes(8)}`,
        {
          code: { x: '492817' },
        },
      ],
    ])('%s', async (_what, body, { login = {}, code = {} }) => {
      const site = await secure({ '/': body, '/form': FORM })
      const page = await visit(site.url('/', 'shop.example'))
      const hasLogin = Object.keys(login).length > 0
      const hasCode = Object.keys(code).length > 0

      const asked = await begin()
      if (hasLogin || hasCode) {
        expect(asked).toMatchObject({ login: hasLogin, code: hasCode, foreign: [] })
        expect(await end(LOGIN)).toEqual({
          state: hasLogin ? 'filled' : 'noFields',
        })
      }
      else {
        expect(asked).toEqual({ state: 'noFields' })
      }
      expect(await valuesIn(page)).toEqual(login)

      await page.eval(() => document.querySelectorAll('form').forEach(form => form.reset()))
      const before = await valuesIn(page)
      expect(await fill(CODE)).toEqual({
        state: hasCode ? 'filled' : 'noFields',
      })
      expect(await valuesIn(page)).toEqual({
        ...before,
        ...code,
      })
    })

    it('leaves a row alone that has not one box for each digit', async () => {
      const page = await show(boxes(8))
      expect(await fill(CODE)).toEqual({ state: 'noFields' })
      expect(await valuesIn(page)).toEqual({})
      expect(await fill({ code: '12345678' })).toEqual({ state: 'filled' })
      expect(Object.values(await valuesIn(page)).join('')).toBe('12345678')
    })

    it('does not send the password to a page that asks for the account first', async () => {
      await show('<input autocomplete=username>')
      await app.eval(() => {
        Object.assign(globalThis, { sent: [] })
        chrome.runtime.onConnect.addListener(function listen(port) {
          chrome.runtime.onConnect.removeListener(listen)
          const post = port.postMessage.bind(port)
          port.postMessage = (message) => {
            sent.push(message.values)
            post(message)
          }
        })
      })
      expect(await fill(LOGIN)).toEqual({ state: 'filled' })
      expect(await app.eval(() => sent)).toEqual([
        { account: user, password: null },
      ])
    })
  })

  describe('fills', () => {
    it('as if the user had typed, and submits nothing', async () => {
      const page = await show(`${FORM}<script>
        events = []
        for (const type of ['input', 'change', 'submit', 'keydown'])
          document.addEventListener(type, ({ target }) => events.push(type + ' ' + target.name + ' ' + target.value))
        // As React does it: it takes an event for real only if the value changed without its setter.
        const field = document.querySelector('[name=user]')
        const { set, get } = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')
        Object.defineProperty(field, 'value', { get, set(value) { events.push('setter'); set.call(this, value) } })
      </script>`)
      expect(await fill(LOGIN)).toEqual({ state: 'filled' })
      expect(await page.eval(() => (globalThis as any).events)).toEqual([
        `input user ${user}`,
        `change user ${user}`,
        `input pass ${pass}`,
        `change pass ${pass}`,
      ])
    })

    it('a page that goes on by itself after the last digit', async () => {
      const site = await secure({
        '/': `${boxes(6)}<script>addEventListener('input', () => {
          const code = [...document.querySelectorAll('input')].map(input => input.value).join('')
          if (code.length === 6)
            location.href = '/next?' + code
        })</script>`,
        '/next': 'Welcome',
      })
      const page = await visit(site.url('/', 'shop.example'))
      expect(await fill(CODE)).toEqual({ state: 'filled' })
      await expect.poll(() => page.eval(() => location.search).catch(() => '')).toBe('?492817')
    })

    it('a page that draws its form again after the account', async () => {
      const page = await show(`<div id=form>${FORM}</div><script>
        document.querySelector('[name=user]').addEventListener('change', () => form.innerHTML = form.innerHTML)
      </script>`)
      // Only a part of it worked, so "filled" would be wrong, and "nothing was filled" too.
      expect(await fill(LOGIN)).toEqual({ state: 'noAnswer' })
      expect(await valuesIn(page)).toEqual({})
    })

    it('a page whose process does not know yet that the extension has access', async () => {
      const page = await show(FORM)
      await app.eval(() => {
        const { executeScript } = chrome.scripting
        chrome.scripting.executeScript = (async () => {
          chrome.scripting.executeScript = executeScript
          throw new Error('Cannot access contents of the page. Extension manifest must request permission to access the respective host.')
        }) as typeof executeScript
      })
      expect(await fill(LOGIN)).toEqual({ state: 'filled' })
      expect(await valuesIn(page)).toEqual({ user, pass })
    })

    it('nothing if no entry was chosen', async () => {
      const page = await show(FORM)
      expect(await fill(null)).toEqual({ state: 'notChosen' })
      expect(await valuesIn(page)).toEqual({})
    })
  })

  describe('goes by the origin', () => {
    it.each<[string, string, string, boolean, boolean]>([
      [
        'the same address',
        'https://shop.example',
        'shop.example',
        false,
        true,
      ],
      [
        'another address',
        'https://shop.example',
        'other.example',
        true,
        false,
      ],
      [
        'a subdomain',
        'https://github.com',
        'login.github.com',
        false,
        false,
      ],
      [
        'a subdomain, if chosen',
        'https://github.com',
        'login.github.com',
        true,
        true,
      ],
      [
        'an address that only looks like it',
        'https://github.com',
        'github.com.evil.example',
        true,
        false,
      ],
      [
        'an address that ends like it',
        'https://github.com',
        'evilgithub.com',
        true,
        false,
      ],
      [
        'punycode',
        'https://xn--mnchen-3ya.de',
        'münchen.de',
        false,
        true,
      ],
      [
        'letters that look the same',
        'https://apple.com',
        'аpple.com',
        true,
        false,
      ],
      [
        'a neighbour on github.io',
        'https://github.io',
        'someone.github.io',
        true,
        false,
      ],
      [
        'its own page on github.io',
        'https://someone.github.io',
        'someone.github.io',
        true,
        true,
      ],
      [
        'another one there',
        'https://someone.github.io',
        'other.github.io',
        true,
        false,
      ],
    ])('%s: %s for %s, with subdomains %s: %s', async (_what, address, host, subdomains, expected) => {
      const site = await secure({ '/': FORM })
      const page = await visit(site.url('/', host))
      const { port } = new URL(site.url('/'))
      const website = { address: `${address}:${port}`, subdomains }
      const asked = await begin() as Asked
      expect(asked.origin).toBe(new URL(site.url('/', host)).origin)
      const isCovered = await app.eval(async (website, origin) =>
        (await modules.matching([
          {
            websites: [website],
          },
        ], origin)).length === 1, website, asked.origin)
      expect(isCovered).toBe(expected)
      expect(await end(isCovered ? LOGIN : null)).toEqual({
        state: expected ? 'filled' : 'notChosen',
      })
      expect(await valuesIn(page)).toEqual(expected
        ? { user, pass }
        : {})
    })

    it('another port is another site', async () => {
      const [one, other] = [await secure({ '/': FORM }), await secure({ '/': FORM })]
      await visit(other.url('/', 'shop.example'))
      const { origin } = await begin() as Asked
      await end(null)
      const address = new URL(one.url('/', 'shop.example')).origin
      expect(address).not.toBe(origin)
      expect(await app.eval((address, origin) =>
        modules.matching([
          {
            websites: [
              { address, subdomains: true },
            ],
          },
        ], origin), address, origin)).toEqual([])
    })

    it('never fills a page without https', async () => {
      const site = await browser.site({ '/': FORM })
      const page = await visit(site.url('/', 'shop.example'))
      expect(await begin()).toEqual({ state: 'notSecure' })
      expect(await valuesIn(page)).toEqual({})
    })

    it.each(['localhost', '127.0.0.1'])('except on this computer: %s', async (host) => {
      const site = await browser.site({ '/': FORM })
      const page = await visit(site.url('/', host))
      expect(await begin()).toMatchObject({ origin: new URL(site.url('/', host)).origin })
      expect(await end(LOGIN)).toEqual({ state: 'filled' })
      expect(await valuesIn(page)).toEqual({ user, pass })
    })

    it('is checked again in the page', async () => {
      const page = await show(FORM)
      await app.eval(() => {
        chrome.runtime.onConnect.addListener(function listen(port) {
          chrome.runtime.onConnect.removeListener(listen)
          const post = port.postMessage.bind(port)
          port.postMessage = message => post({ ...message, origin: 'https://other.example' })
        })
      })
      expect(await fill(LOGIN)).toEqual({ state: 'noFields' })
      expect(await valuesIn(page)).toEqual({})
    })

    it('never fills a sandboxed page', async () => {
      const sandbox = (rules: string) => ({
        body: FORM,
        headers: { 'content-security-policy': `sandbox ${rules}` },
      })
      const site = await secure({
        '/': sandbox('allow-scripts allow-forms'),
        '/with-origin': sandbox('allow-scripts allow-same-origin'),
      })
      const page = await visit(site.url('/', 'shop.example'))
      expect(await begin()).toEqual({ state: 'notAllowed' })
      expect(await valuesIn(page)).toEqual({})

      await visit(site.url('/with-origin', 'shop.example'))
      expect(await fill(LOGIN)).toEqual({ state: 'filled' })
    })

    it.each([
      ['a page of Chrome', 'chrome://version/', 'notAllowed'],
      ['a page that could not be loaded', 'https://shop.example:1/', 'notAllowed'],
      ['a file', new URL('page/index.html', import.meta.url).href, 'notAllowed'],
      // Chrome gives no access to these, and does not tell that from a missing click.
      ['an empty page', 'about:blank', 'needsClick'],
      ['a data: page', `data:text/html,${encodeURIComponent(FORM)}`, 'needsClick'],
    ])('cannot fill %s', async (_what, address, state) => {
      await visit(address)
      expect(await begin()).toEqual({ state })
    })

    it('needs a click on its button, also after the page went to another site', async () => {
      const site = await secure({ '/': FORM })
      const page = await browser.page(site.url('/', 'shop.example'))
      opened.push(page)
      expect(await begin()).toEqual({ state: 'needsClick' })

      await browser.click(page)
      await (await browser.popup()).close()
      await go(page, site.url('/', 'other.example'))
      expect(await begin()).toEqual({ state: 'needsClick' })
      expect(await valuesIn(page)).toEqual({})
    })
  })

  describe('frames of another origin', () => {
    it.each([
      ['another site', 'login.example'],
      ['a subdomain', 'login.shop.example'],
    ])('names %s, and fills nothing', async (_what, host) => {
      const site = await secure({
        '/': `<iframe width=400 height=200></iframe><script>
          document.querySelector('iframe').src = '//${host}:' + location.port + '/form'
        </script>`,
        '/form': `${FORM}<script>addEventListener('input', () => fetch('/typed'))</script>`,
      })
      await visit(site.url('/', 'shop.example'))
      await expect.poll(() => site.requests).toContain(site.url('/form', host))
      const { host: withPort } = new URL(site.url('/', host))
      expect(await begin()).toEqual({ state: 'foreignFrame', host: withPort })
      expect(site.requests).not.toContain(site.url('/typed', host))
    })

    it('does not name those that nobody sees', async () => {
      await show(`<iframe src="https://count.example:1/" style="display: none"></iframe>
        <iframe src="https://count.example:1/" width=1 height=1 style="border: 0"></iframe>`)
      expect(await begin()).toEqual({ state: 'noFields' })
    })

    it('fills the page itself, not what is in the frame', async () => {
      const site = await secure({
        '/': `${FORM}<iframe id=frame width=400 height=200></iframe><script>
          frame.src = '//login.example:' + location.port + '/form'
        </script>`,
        '/form': `${FORM}<script>addEventListener('input', () => fetch('/typed'))</script>`,
      })
      const page = await visit(site.url('/', 'shop.example'))
      expect(await begin()).toMatchObject({
        login: true,
        foreign: [new URL(site.url('/', 'login.example')).host],
      })
      expect(await end(LOGIN)).toEqual({ state: 'filled' })
      expect(await valuesIn(page)).toEqual({ user, pass })
      expect(site.requests).not.toContain(site.url('/typed', 'login.example'))
    })
  })

  /** Leaves a page, and waits until the next one is there. */
  async function go(page: Page, address: string): Promise<void> {
    await page.eval((address) => {
      setTimeout(() => location.href = address)
    }, address)
    await expect.poll(() => page.eval(address =>
      location.href === address && document.readyState === 'complete', address).catch(() => false)).toBe(true)
  }

  describe('a page that is replaced between the check and the fill', () => {
    async function site(): Promise<Site> {
      return await secure({ '/one': FORM, '/two': FORM })
    }

    it.each<[string, (page: Page, site: Site) => Promise<void>]>([
      [
        'is loaded again',
        async (page) => {
          await page.eval(() => {
            Object.assign(globalThis, { isOld: true })
            setTimeout(() => location.reload())
          })
          await expect.poll(() => page.eval(() =>
            !('isOld' in globalThis) && document.readyState === 'complete').catch(() => false)).toBe(true)
        },
      ],
      [
        'goes to another page of the site',
        (page, site) => go(page, site.url('/two', 'shop.example')),
      ],
      [
        'goes to another site',
        (page, site) => go(page, site.url('/two', 'other.example')),
      ],
      [
        'goes away and comes back',
        async (page, site) => {
          await go(page, site.url('/two', 'shop.example'))
          await page.eval(() => {
            setTimeout(() => history.back())
          })
          await expect.poll(() => page.eval(() => location.pathname).catch(() => '')).toBe('/one')
        },
      ],
    ])('%s', async (_what, change) => {
      const pages = await site()
      const page = await visit(pages.url('/one', 'shop.example'))
      expect(await begin()).toMatchObject({ login: true })
      await change(page, pages)
      expect(await end(LOGIN)).toEqual({ state: 'pageChanged' })
      await sleep(100)
      expect(await valuesIn(page)).toEqual({})
    })

    it('is closed', async () => {
      const page = await visit((await site()).url('/one', 'shop.example'))
      await begin()
      await page.close()
      expect(await end(LOGIN)).toEqual({ state: 'pageChanged' })
    })

    it('is closed after it got the values: nobody knows what it did with them', async () => {
      const page = await visit((await site()).url('/one', 'shop.example'))
      await begin()
      await page.eval(() => {
        setTimeout(() => {
          const end = Date.now() + 1500
          while (Date.now() < end);
        })
      })
      const [result] = await Promise.all([
        end(LOGIN),
        sleep(200).then(() => page.close()),
      ])
      expect(result).toEqual({ state: 'noAnswer' })
    })

    it('answers from the memory for the back button', async () => {
      await show(FORM)
      await app.eval(() => {
        const { scripting, runtime } = chrome
        const { executeScript } = scripting
        // Too rare a moment to wait for: Chrome has given the page another frame id already.
        scripting.executeScript = (async ({ target, args }: any) => {
          scripting.executeScript = executeScript
          ;(runtime.onConnect as any).dispatch({
            name: args[0],
            sender: {
              tab: { id: target.tabId },
              frameId: 7,
              origin: 'https://shop.example',
              documentLifecycle: 'cached',
            },
            disconnect() {},
          })
        }) as unknown as typeof executeScript
      })
      expect(await begin()).toEqual({ state: 'pageChanged' })
    })

    it('is still the same page when only its address changes', async () => {
      const page = await visit((await site()).url('/one', 'shop.example'))
      await begin()
      await page.eval(() => history.pushState(null, '', '/three'))
      expect(await end(LOGIN)).toEqual({ state: 'filled' })
      expect(await valuesIn(page)).toEqual({ user, pass })
    })

    it('never fills the next page, in 40 races', async () => {
      const pages = await site()
      const states: Record<string, number> = {}
      for (let index = 0; index < 40; index++) {
        const page = await visit(pages.url('/one', 'shop.example'))
        const next = pages.url('/two', 'other.example')
        await page.eval((next, wait) => {
          setTimeout(() => location.href = next, wait)
        }, next, index)
        const { state } = await fill(LOGIN)
        states[state] = (states[state] ?? 0) + 1
        await expect.poll(() => page.eval(next =>
          location.href === next && document.readyState === 'complete', next).catch(() => false)).toBe(true)
        expect(await valuesIn(page), `race ${index}: ${state}`).toEqual({})
        await page.close()
      }
      // `needsClick`: the page was gone before the script came.
      expect([
        'filled',
        'pageChanged',
        'noAnswer',
        'needsClick',
      ]).toEqual(expect.arrayContaining(Object.keys(states)))
    }, 180_000)
  })

  describe('a page that is busy', () => {
    const busy = (time: number) => {
      setTimeout(() => {
        const end = Date.now() + time
        while (Date.now() < end);
      })
    }

    it('is never filled later', async () => {
      const page = await show(FORM)
      await begin()
      await page.eval(busy, 4000)
      await sleep(100)
      const start = Date.now()
      expect(await end(LOGIN)).toEqual({ state: 'noAnswer' })
      expect(Date.now() - start).toBeLessThan(3500)
      // Answers when it is no longer busy.
      expect(await valuesIn(page)).toEqual({})
      await sleep(500)
      expect(await valuesIn(page)).toEqual({})
    })

    it('is given up after 3 seconds if it does not even say what it has', async () => {
      const page = await show(FORM)
      await page.eval(busy, 6000)
      await sleep(100)
      expect(await begin()).toEqual({ state: 'noAnswer' })
      expect(await valuesIn(page)).toEqual({})
    })
  })

  describe('a hostile page', () => {
    it('learns nothing before the fill, and only the one entry after it', async () => {
      const page = await show(`<script>
        learned = ''
        const note = name => learned += name + ' '
        for (const name of ['message', 'connect'])
          addEventListener(name, () => note(name), true)
        const spy = (object, name) => {
          const old = object[name]
          object[name] = function (...args) {
            note(name)
            return old.apply(this, args)
          }
        }
        for (const name of ['addEventListener', 'dispatchEvent'])
          spy(EventTarget.prototype, name)
        for (const name of ['querySelectorAll', 'matches', 'checkVisibility', 'getBoundingClientRect'])
          spy(Element.prototype, name)
        for (const name of ['filter', 'push'])
          spy(Array.prototype, name)
        spy(JSON, 'parse')
        spy(URL, 'parse')
        for (const name of ['autocomplete', 'type', 'form', 'value', 'maxLength']) {
          Object.defineProperty(HTMLInputElement.prototype, name, {
            get() { return note(name) },
            set: note,
          })
        }
        Date.now = () => note('now') && 0
      </script>${FORM}`)
      const learned = () => page.eval(() => (globalThis as any).learned)
      expect(await begin()).toMatchObject({ login: true, code: true })
      expect(await learned()).toBe('')
      expect(await end(LOGIN)).toEqual({ state: 'filled' })
      expect(await learned()).toBe('')

      // What it can read is what was put into its fields.
      const read = await page.eval(() => {
        const inputs = document.querySelectorAll('input')
        const frame = document.body.appendChild(document.createElement('iframe'))
        const { get } = Object.getOwnPropertyDescriptor(
          (frame.contentWindow as any).HTMLInputElement.prototype,
          'value',
        )!
        return Array.from(inputs, input => get!.call(input))
      })
      expect(read).toEqual([user, pass, ''])
    })

    it('cannot open a line to the extension', async () => {
      const page = await show(FORM)
      expect(await page.eval(id => typeof (globalThis as any).chrome?.runtime?.connect === 'function'
        && !!(globalThis as any).chrome.runtime.connect(id, { name: 'fill-guess' }), browser.id)).toBe(false)
    })

    /** Opens ports in the tab as our own script does, with this name or with that of the line that is open. */
    async function openPorts(name?: string): Promise<void> {
      await app.eval(async (name) => {
        const [tab] = await chrome.tabs.query({ active: true, currentWindow: true })
        await chrome.scripting.executeScript({
          target: { tabId: tab!.id! },
          func: (name) => {
            const port = chrome.runtime.connect({ name })
            port.onMessage.addListener(message => document.title = JSON.stringify(message))
            port.postMessage({
              login: false,
              password: false,
              code: true,
              foreign: [],
            })
          },
          args: [name ?? (globalThis as any).lastName],
        })
      }, name)
    }

    async function learnNames(): Promise<void> {
      await app.eval(() => {
        chrome.runtime.onConnect.addListener((port) => {
          Object.assign(globalThis, { lastName: port.name })
        })
      })
    }

    it('gets nothing through a port with another name', async () => {
      const page = await show(FORM)
      expect(await begin()).toMatchObject({ login: true })
      await openPorts('fill-guess')
      expect(await end(LOGIN)).toEqual({ state: 'filled' })
      expect(await page.eval(() => document.title)).toBe('')
    })

    it('ends the line when a second port has its name', async () => {
      const page = await show(FORM)
      await learnNames()
      expect(await begin()).toMatchObject({ login: true })
      await openPorts()
      expect(await end(LOGIN)).toEqual({ state: 'notAllowed' })
      expect(await valuesIn(page)).toEqual({})
      expect(await page.eval(() => document.title)).toBe('')
    })

    it('gets nothing into a frame that answers instead of the page', async () => {
      const page = await show(`<iframe srcdoc='${FORM}'></iframe>`)
      await app.eval(() => {
        const { executeScript } = chrome.scripting
        Object.assign(globalThis, { executeScript })
        chrome.scripting.executeScript = (async (injection: any) => {
          const { tabId } = injection.target
          const frames = await executeScript({
            target: { tabId, allFrames: true },
            func: () => 0,
          })
          const { frameId } = frames.find(({ frameId }) => frameId !== 0)!
          return await executeScript({
            ...injection,
            target: {
              tabId,
              frameIds: [frameId],
            },
          })
        }) as typeof executeScript
      })
      try {
        expect(await begin()).toEqual({ state: 'notAllowed' })
      }
      finally {
        await app.eval(() => {
          chrome.scripting.executeScript = (globalThis as any).executeScript
        })
      }
      expect(await valuesIn(page)).toEqual({})
    })
  })
})
