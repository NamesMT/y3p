import type { Browser, Page } from '@local/browser-tests'
import { launch } from '@local/browser-tests'
import { afterAll, beforeAll, describe, expect, inject, it } from 'vitest'
import { newKit } from '../dev/setup-data'
import { extension } from './build'
import { asDrawn, inLook } from './helpers'
import { arrive, nameOfFocus, openScreen, press, tabTo, textOf, titleOf, tooWide, waysOutOf } from './setup-helpers'

let browser: Browser
beforeAll(async () => {
  browser = await launch({ extension, chrome: 'current' })
})
afterAll(() => browser?.close())

const { code } = newKit('normal')
const groups = code.split('-')
const strong = 'k7Wq2ZpR9x'

/** The number of the group that is asked for. */
async function askedGroup(page: Page): Promise<number> {
  return Number(/type its group (\d)/.exec(await textOf(page))![1])
}

const warning = 'This password is easy to guess. If someone gets this device or a copy of its disk, they can keep guessing without limit. The same is true if they have a backup and your strict recovery kit. We recommend 5 random words, or at least 10 random characters.'

it('goes from the welcome to a saved backup by keyboard alone', async () => {
  const page = await browser.page(inLook('setup.html'))
  await arrive(page, 'Welcome to y3p')
  await press(page, 'Create a vault')

  await arrive(page, 'Your first vault')
  await tabTo(page, 'Master password')
  await page.type(strong)
  await tabTo(page, 'Confirm password')
  await page.type(strong)
  await page.key('Enter')

  await arrive(page, 'Choose a recovery kit')
  await press(page, 'Show my kit')
  await arrive(page, 'Recovery kit 7M2K')
  for (const group of groups)
    expect(await textOf(page)).toContain(group)
  await press(page, 'I saved it')

  await arrive(page, 'Check your saved kit')
  // Nobody can copy it from the page, also not from the sheet for the printer.
  const source = await page.eval(() => document.documentElement.outerHTML)
  for (const group of groups)
    expect(source).not.toContain(group)
  const asked = await askedGroup(page)
  await tabTo(page, `Group ${asked} of 6`)
  await page.type(groups[asked - 1]!.toLowerCase())
  await page.key('Enter')

  await expect.poll(() => titleOf(page)).toBe('Personal')
  expect(await textOf(page)).toContain('Personal is not backed up You saved kit 7M2K. You still need a backup that it opens.')
  await press(page, 'Export a backup')
  // An empty vault does not count.
  await arrive(page, 'Nothing to back up yet')
  await press(page, 'Add an entry')
  await expect.poll(() => titleOf(page)).toBe('Personal')
  await press(page, 'Add an entry')
  await press(page, 'Export a backup')
  await arrive(page, 'Export an encrypted backup')
  expect(await textOf(page)).toContain('this site can see edits you make')
  await press(page, 'Export encrypted backup')
  await arrive(page, 'Backup saved')
  await press(page, 'Done')
  await expect.poll(() => textOf(page)).toContain('Last backup 25 December')
  await page.close()
})

it('shows each look in itself, and takes the chosen one', async () => {
  const page = await openScreen(browser, 'Welcome')
  const order = ['Calm', 'Compact', 'Large']
  const start = order.findIndex(name => name.toLowerCase() === inject('look'))
  await tabTo(page, order[start]!)
  const fonts = await page.eval(() => Array.from(document.querySelectorAll('main .text-code'), element => getComputedStyle(element).fontFamily.split(',')[0]!.replaceAll('"', '')))
  expect(fonts).toEqual(['IBM Plex Sans', 'Roboto Condensed', 'Manrope'])
  await page.key('ArrowRight')
  const next = order[(start + 1) % 3]!
  await expect.poll(() => page.eval(() => document.documentElement.dataset.look)).toBe(next.toLowerCase())
  expect(await nameOfFocus(page)).toBe(next)
  await page.close()
})

describe('a new master password', () => {
  it.each([
    [
      'CreateVault',
      '',
      'Create vault',
      'Choose a recovery kit',
    ],
    [
      'RestoreHere',
      '',
      'Restore this vault',
      'Personal',
    ],
  ])('is asked about in %s when it is weak', async (screen, state, submit, next) => {
    const page = await openScreen(browser, screen, state)
    const title = await titleOf(page)
    const fill = async (password: string, again = password) => {
      await page.click('[data-new-password]')
      await page.type(password)
      await tabTo(page, 'Confirm password')
      await page.type(again)
      await page.key('Enter')
    }
    const values = () => page.eval(() => Array.from(document.querySelectorAll<HTMLInputElement>('input[type=password]'), field => field.value))

    await fill('abcdefg')
    await expect.poll(() => textOf(page)).toContain('Use at least 8 characters.')
    expect(await nameOfFocus(page)).toBe('Master password')

    // Another one at the end
    await page.type('h')
    expect(await textOf(page)).not.toContain('Use at least 8 characters.')
    await page.key('Enter')
    await expect.poll(() => textOf(page)).toContain('This is not the same password. Type it again.')
    expect(await nameOfFocus(page)).toBe('Confirm password')
    await page.type('h')
    await page.key('Enter')

    await expect.poll(() => textOf(page)).toContain(warning)
    await expect.poll(() => page.eval(() => document.querySelector('[aria-live]')!.textContent.trim())).toContain(warning)
    expect(await nameOfFocus(page)).toBe('Choose a longer one')
    // It is a question, so there is no other way on.
    expect(await textOf(page)).not.toContain(submit)
    expect(await titleOf(page)).toBe(title)

    await page.key('Enter')
    await expect.poll(values).toEqual(['', ''])
    expect(await nameOfFocus(page)).toBe('Master password')
    expect(await textOf(page)).not.toContain('easy to guess')

    // A common one, in capitals. A change takes the question away, as it was about another password.
    await fill('QWERTYUIOP')
    await expect.poll(() => nameOfFocus(page)).toBe('Choose a longer one')
    await page.click('[data-new-password]')
    await page.type('!')
    await expect.poll(() => textOf(page)).not.toContain('easy to guess')

    await page.eval(() => location.reload())
    await expect.poll(() => titleOf(page).catch(() => '')).toBe(title)
    await fill('12345678')
    await expect.poll(() => nameOfFocus(page)).toBe('Choose a longer one')
    await press(page, 'Use it anyway')
    await expect.poll(() => titleOf(page)).toBe(next)
    await page.close()
  })

  it('can be five random words, which the user types once more', async () => {
    const page = await openScreen(browser, 'CreateVault')
    const values = () => page.eval(() => Array.from(document.querySelectorAll<HTMLInputElement>('[data-new-password]'), field => field.value))
    await press(page, 'Suggest 5 random words')
    await expect.poll(() => nameOfFocus(page)).toBe('Master password')
    const [first] = await values()
    expect(first).toMatch(/^[a-z]+(-[a-z]+){4,}$/)
    // The user can read it.
    expect(await page.eval(() => document.querySelector<HTMLInputElement>('[data-new-password]')!.type)).toBe('text')
    expect(await textOf(page)).toContain('Write these words down')

    await press(page, 'Suggest 5 random words')
    await expect.poll(async () => (await values())[0]).not.toBe(first)
    await press(page, 'Create vault')
    await expect.poll(() => textOf(page)).toContain('This is not the same password. Type it again.')
    expect(await nameOfFocus(page)).toBe('Confirm password')
    await page.type((await values())[0]!)
    await page.key('Enter')
    await arrive(page, 'Choose a recovery kit')
    await page.close()
  })

  it('needs names too, and can want a second vault', async () => {
    const page = await openScreen(browser, 'CreateVault')
    await page.eval(() => {
      const field = document.querySelector('input')!
      field.value = '  '
      field.dispatchEvent(new Event('input'))
    })
    await page.click('[data-new-password]')
    await page.type(strong)
    await tabTo(page, 'Confirm password')
    await page.type(strong)
    await page.key('Enter')
    await expect.poll(() => textOf(page)).toContain('Give the vault a name.')
    expect(await nameOfFocus(page)).toBe('Vault name')
    await page.type('Home')
    await tabTo(page, 'Set up a separate passwords vault next')
    await page.key(' ')
    await press(page, 'Create vault')
    await arrive(page, 'Choose a recovery kit')
    await press(page, 'Skip for now')
    await arrive(page, 'Skip saving your kit?')
    await press(page, 'Skip without saving')
    await expect.poll(() => textOf(page)).toContain('A separate passwords vault comes next.')
    expect(await textOf(page)).toContain('Home is not backed up')
    await page.close()
  })

  it('stays when the vault could not be created', async () => {
    const page = await openScreen(browser, 'CreateVault', 'failed')
    expect(await textOf(page)).toContain('The vault was not created There is no space left on this device.')
    await page.close()
  })
})

describe('the kit', () => {
  it('is asked for one random group, and explains a wrong one', async () => {
    const asked = new Set<number>()
    const page = await openScreen(browser, 'CheckKit')
    for (let i = 0; i < 20 && asked.size < 3; i++) {
      asked.add(await askedGroup(page))
      await press(page, 'Show kit again')
      await arrive(page, 'Recovery kit 7M2K')
      await press(page, 'I saved it')
      await arrive(page, 'Check your saved kit')
    }
    expect(asked.size).toBe(3)

    const group = await askedGroup(page)
    const field = `Group ${group} of 6`
    const clear = () => page.eval(() => document.querySelector('input')!.select())
    await tabTo(page, field)
    for (const [typed, text] of [
      ['', 'A group has 5 characters.'],
      ['2G0', 'A group has 5 characters.'],
      ['00000', `That is not group ${group} of kit 7M2K.`],
      [groups[group % 6]!, `That is group ${group % 6 + 1}. Type group ${group}.`],
    ] as const) {
      await clear()
      if (typed)
        await page.type(typed)
      await page.key('Enter')
      await expect.poll(() => textOf(page), { message: typed }).toContain(text)
      expect(await nameOfFocus(page)).toBe(field)
      expect(await titleOf(page)).toBe('Check your saved kit')
    }
    await page.close()
  })

  it.each([
    ['ChooseKit', 'Save a recovery kit first'],
    ['ShowKit', 'Kit 7M2K was made, but you did not confirm that you saved it.'],
  ])('can be skipped at %s, and then nothing is backed up', async (screen, state) => {
    const page = await openScreen(browser, screen)
    const title = await titleOf(page)
    await press(page, 'Skip for now')
    await arrive(page, 'Skip saving your kit?')
    expect(await textOf(page)).toContain('Personal stays marked “Not backed up”.')
    await press(page, 'Go back to my kit')
    await arrive(page, title)
    await press(page, 'Skip for now')
    await arrive(page, 'Skip saving your kit?')
    await press(page, 'Skip without saving')
    await expect.poll(() => textOf(page)).toContain(`Personal is not backed up ${state}`)
    // An export does not change that, and the screen says so.
    await page.eval(() => location.replace(`${location.href.replace(/screen=\w+/, 'screen=ExportBackup')}noKit`))
    await arrive(page, 'Export an encrypted backup')
    expect(await textOf(page)).toContain('Without a kit, the backup opens only on this device.')
    await press(page, 'Export anyway')
    await arrive(page, 'Backup saved')
    expect(await textOf(page)).toContain('This backup opens only on this device')
    await press(page, 'Done')
    await expect.poll(() => textOf(page)).toContain('Personal is not backed up')
    await page.close()
  })

  it.each(['normal', 'strict'])('of the kind %s is alone on the paper', async (kind) => {
    const page = await openScreen(browser, 'ShowKit', kind)
    const visible = () => page.eval(() => {
      const found: { text: string, isKit: boolean }[] = []
      const texts = document.createTreeWalker(document.body, NodeFilter.SHOW_TEXT)
      while (texts.nextNode()) {
        const element = texts.currentNode.parentElement!
        const text = texts.currentNode.textContent!.trim()
        if (text && !element.closest('script, .sr-only') && element.checkVisibility())
          found.push({ text, isKit: !!element.closest('[data-printed-kit]') })
      }
      return found
    })
    expect((await visible()).some(({ isKit }) => isKit)).toBe(false)

    await page.send('Emulation.setEmulatedMedia', { media: 'print' })
    const printed = await visible()
    expect(printed.filter(({ isKit }) => !isKit)).toEqual([])
    const text = printed.map(({ text }) => text).join(' ')
    expect(text).toContain('y3p recovery kit 7M2K')
    expect(text).toContain(groups.join(' '))
    expect(text).toContain('Scan it only with y3p.')
    expect(text.includes('only together with the master password')).toBe(kind === 'strict')
    // Black on white, also from a dark page
    const colours = await page.eval(() => {
      const kit = getComputedStyle(document.querySelector('[data-printed-kit]')!)
      return [
        kit.color,
        kit.backgroundColor,
        getComputedStyle(document.body).backgroundColor,
        getComputedStyle(document.documentElement).colorScheme,
      ]
    })
    expect(colours.pop()).toBe('light')
    expect(await asDrawn(page, colours)).toEqual(['#000000', '#ffffff', '#ffffff'])
    await page.send('Emulation.setEmulatedMedia', { media: '' })

    const { data } = await page.send('Page.printToPDF')
    // eslint-disable-next-line node/prefer-global/buffer
    const pdf = Buffer.from(data, 'base64').toString('latin1')
    expect(pdf.match(/\/Type\s*\/Page\b/g)).toHaveLength(1)

    await page.eval(() => {
      globalThis.print = () => {
        document.title = 'printed'
      }
    })
    await press(page, 'Print kit')
    expect(await page.eval(() => document.title)).toBe('printed')
    await page.close()
  })

  it.each([
    ['main', {}],
    [
      'main',
      {
        features: [
          { name: 'forced-colors', value: 'active' },
        ],
      },
    ],
    [
      '[data-printed-kit]',
      { media: 'print' },
    ],
  ])('is drawn whole as a QR code in %s, with %j', async (place, media) => {
    const page = await openScreen(browser, 'ShowKit')
    await page.send('Emulation.setEmulatedMedia', media)
    const clip = await page.eval((place) => {
      const { x, y, width, height } = document.querySelector(`${place} svg`)!.getBoundingClientRect()
      return {
        x: x + scrollX,
        y: y + scrollY,
        width,
        height,
        scale: 4,
      }
    }, place)
    expect(clip.width).toBe(clip.height)
    const { data } = await page.send('Page.captureScreenshot', { clip, captureBeyondViewport: true })
    const { size, dark } = newKit('normal').drawing
    // The middle of each square, with the light edge around
    const seen = await page.eval(async (data, side) => {
      const picture = await createImageBitmap(new Blob([
        Uint8Array.fromBase64(data),
      ]))
      const context = new OffscreenCanvas(picture.width, picture.height).getContext('2d', { willReadFrequently: true })!
      context.drawImage(picture, 0, 0)
      const at = (i: number) => Math.floor((i + 0.5) * picture.width / side)
      return Array.from({ length: side * side }, (_, i) =>
        context.getImageData(at(i % side), at(Math.floor(i / side)), 1, 1).data[0]! < 128
          ? 1
          : 0)
    }, data, size + 8)
    const expected = Array.from({ length: (size + 8) ** 2 }, (_, i) => {
      const [x, y] = [i % (size + 8) - 4, Math.floor(i / (size + 8)) - 4]
      return x < 0 || y < 0 || x >= size || y >= size
        ? 0
        : dark[y * size + x]
    })
    expect(seen).toEqual(expected)
    await page.close()
  })
})

describe('the backup', () => {
  it.each([
    ['none', 'Personal is not backed up', 'Save a recovery kit'],
    ['kit', 'Personal is not backed up', 'Export a backup'],
    ['behind', '3 entries are not in your backup', 'Export a new backup'],
    ['fine', 'Last backup 25 December Kit 7M2K opens it.', 'Export a new backup'],
    ['unknown', 'y3p doesn’t know what your backup lacks. Export a new one.', 'Export a new backup'],
  ])('has a next step in the state %s', async (state, title, step) => {
    const page = await openScreen(browser, 'Home', state)
    expect(await textOf(page)).toContain(title)
    await tabTo(page, step)
    await page.close()
  })

  it('warns before it is skipped', async () => {
    const page = await openScreen(browser, 'ExportBackup')
    await press(page, 'Skip for now')
    await arrive(page, 'Skip the backup?')
    await press(page, 'Go back to the backup')
    await arrive(page, 'Export an encrypted backup')
    await press(page, 'Skip for now')
    await arrive(page, 'Skip the backup?')
    await press(page, 'Skip without a backup')
    await expect.poll(() => textOf(page)).toContain('Personal is not backed up')
    await page.close()
  })

  it('counts a download only after the user chose it again and it was the same', async () => {
    const page = await openScreen(browser, 'ExportBackup', 'handed')
    const text = await textOf(page)
    expect(text).toContain('can’t see whether it was saved')
    expect(text).toContain('Only then does it count as a backup.')
    expect(text).not.toContain('Backup saved')

    await press(page, 'Export again')
    await expect.poll(() => textOf(page)).toContain('This is not a backup yet There is no space left on this device.')
    await page.close()

    const other = await openScreen(browser, 'ExportBackup', 'handed')
    await press(other, 'Choose a file')
    await expect.poll(() => textOf(other)).toContain('This is not a backup yet The file that you chose is not the one')
    expect(await textOf(other)).not.toContain('Backup saved')
    await press(other, 'Choose a file')
    await arrive(other, 'Backup saved')
    await other.close()
  })

  it('opens with a typed kit, and says what is wrong with it', async () => {
    const page = await openScreen(browser, 'OpenBackup')
    await arrive(page, 'Open an encrypted backup')
    await tabTo(page, 'Kit code')
    await page.type('2G008-20C20')
    expect(await textOf(page)).toContain('10 of 30 characters')
    await page.key('Enter')
    await expect.poll(() => textOf(page)).toContain('A kit code has 30 characters. You have typed 10.')
    expect(await nameOfFocus(page)).toBe('Kit code')
    await page.type('-A1G71-04GM2-RC1M7-0ZRRU')
    await page.key('Enter')
    await expect.poll(() => textOf(page)).toContain('no U')

    const write = async (text: string) => {
      await page.eval(() => document.querySelector('input')!.select())
      await page.type(text)
      await page.key('Enter')
    }
    // Right in its form, but the core refuses it.
    await write(code.replace('2G008', '2G009'))
    await expect.poll(() => textOf(page)).toContain('There is a typing mistake in the code.')
    await expect.poll(() => nameOfFocus(page)).toBe('Kit code')
    await write(code.toLowerCase().replaceAll('-', ' '))
    await arrive(page, 'Restore Personal on this device?')
    expect(await textOf(page)).toContain('11 codes, 3 passwords and 2 tokens')
    await page.close()
  })

  it('opens with a scanned kit, and a strict one also needs the password', async () => {
    const page = await openScreen(browser, 'OpenBackup')
    await press(page, 'Scan the kit instead')
    expect(await page.eval(() => document.querySelector('output')!.textContent)).toBe('scan')
    await page.close()

    const other = await openScreen(browser, 'OpenBackup', 'strict')
    expect(await textOf(other)).toContain('It also needs the master password that the vault had at the time of the export.')
    expect(await textOf(other)).not.toContain('Kit code')
    await press(other, 'Use another kit')
    await expect.poll(() => nameOfFocus(other)).toBe('Kit code')
    await other.close()
  })

  it('says what is wrong until the next try', async () => {
    const page = await openScreen(browser, 'OpenBackup', 'wrong')
    const failed = 'The backup did not open This kit doesn’t open this backup.'
    expect(await textOf(page)).toContain(failed)
    await page.type(code)
    expect(await textOf(page)).not.toContain('There is a typing mistake')
    await page.key('Enter')
    await expect.poll(() => textOf(page)).toContain(failed)
    await page.close()
  })

  it('has a way on from a file that nothing opens', async () => {
    const page = await openScreen(browser, 'OpenBackup', 'damaged')
    await arrive(page, 'Couldn’t read this file')
    expect(await textOf(page)).toContain('Nothing has changed.')
    await press(page, 'Choose another file')
    await arrive(page, 'Open an encrypted backup')
    await page.close()
  })

  it('is restored without a new password when the old one was used', async () => {
    const page = await openScreen(browser, 'RestoreHere', 'strict')
    expect(await textOf(page)).not.toContain('Set a new master password')
    await tabTo(page, 'New device name')
    await page.key('Enter')
    await expect.poll(() => titleOf(page)).toBe('Personal')
    expect(await page.eval(() => document.querySelector('output')!.textContent)).toBe('restored on Laptop')
    await page.close()
  })
})

it.each([
  ['ChooseKit', '', 'Show my kit'],
  ['CheckKit', '', 'Confirm'],
  ['ExportBackup', '', 'Export encrypted backup'],
  ['ExportBackup', 'noKit', 'Export anyway'],
  ['ExportBackup', 'handed', 'Choose a file'],
])('has no way out of %s %s while it works', async (screen, state, start) => {
  const page = await openScreen(browser, screen, state)
  if (screen === 'CheckKit') {
    const asked = await askedGroup(page)
    await tabTo(page, `Group ${asked} of 6`)
    await page.type(groups[asked - 1]!)
  }
  expect(await waysOutOf(page, start)).toEqual([])
  await page.close()
})

const screens = [
  ['Welcome'],
  ['CreateVault'],
  ['CreateVault', 'passwords'],
  ['ChooseKit'],
  ['ShowKit'],
  ['CheckKit'],
  ['SkipKit'],
  ['Home', 'behind'],
  ['ExportBackup'],
  ['ExportBackup', 'saved'],
  ['SkipExport'],
  ['OpenBackup'],
  ['OpenBackup', 'strict'],
  ['RestoreHere'],
] as const

it('has room for everything in a narrow window with text of 24 px', async () => {
  for (const [screen, state] of screens) {
    const page = await openScreen(browser, screen, state)
    expect(await tooWide(page), `${screen} ${state}`).toEqual([])
    await page.close()
  }
})
