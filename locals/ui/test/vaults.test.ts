import type { Browser, Page } from '@local/browser-tests'
import type { Look } from '../src/index'
import { launch } from '@local/browser-tests'
import { afterAll, beforeAll, describe, expect, inject, it } from 'vitest'
import { storeProblems } from '../dev/vaults-data'
import { builtInThemes, tintedTheme, writeTheme } from '../src/theme'
import { extension } from './build'
import { asDrawn, focused } from './helpers'
import { arrive, nameOfFocus, openScreen, press, tabTo, textOf, titleOf, tooWide, waysOutOf } from './setup-helpers'

let browser: Browser
beforeAll(async () => {
  browser = await launch({ extension, chrome: 'current' })
})
afterAll(() => browser?.close())

const open = (screen: string, state = '', more: Record<string, string> = {}) => openScreen(browser, screen, state, 'vaults.html', more)
const settings = (section: string, state = '', more: Record<string, string> = {}) => open('Settings', state, { section, ...more })

/** What the app was told last. */
const done = (page: Page) => page.eval(() => document.querySelector('output')!.textContent)
const heard = (page: Page) => page.eval(() => document.querySelector('[aria-live]')!.textContent)
/** The buttons that are in the page and can be pressed. */
function buttons(page: Page): Promise<string[]> {
  return page.eval(() => Array.from(document.querySelectorAll('main button:enabled:not([role=radio], [role=checkbox])'), button => button.textContent.trim()))
}
/** Clicks on a radio button or checkbox, or on its label: by the start of its name, in a group if there are several. */
function choose(page: Page, name: string, group = ''): Promise<void> {
  return page.eval((name, group) => {
    const nameOf = (element: Element) => element.getAttribute('aria-labelledby')!.split(' ').map(id => document.getElementById(id)!.textContent.trim()).join(' ')
    const found = Array.from(document.querySelectorAll<HTMLElement>('[role=radio], [role=checkbox]'))
      .filter(element => nameOf(element).startsWith(name) && (!group || element.closest('[role=radiogroup]')?.ariaLabel === group))
    if (found.length !== 1)
      throw new Error(`${found.length} times "${name}" in "${group}"`)
    found[0]!.click()
  }, name, group)
}
function checked(page: Page): Promise<string[]> {
  return page.eval(() => Array.from(document.querySelectorAll('main [aria-checked=true]'), element => document.getElementById(element.getAttribute('aria-labelledby')!)!.textContent.trim()))
}

describe('comparing', () => {
  it.each([
    ['', 'Personal is already here', 'Personal · Backup from 25 December'],
    ['earlier', 'Compare with an earlier copy', 'Personal · Earlier copy from 25 December'],
    ['removed', 'Compare with the removed vault', 'Personal · Removed vault from 25 December'],
    ['device', 'Choose what to keep', 'Personal · Old device from 25 December'],
    ['other', 'Compare with the other copy', 'Personal · Other copy from 25 December'],
  ])('keeps everything at first, with %j', async (state, title, context) => {
    const page = await open('CompareCopies', state)
    await arrive(page, title)
    expect(await textOf(page)).toContain(context)
    // 1 field of GitHub and 8 of the forum
    expect(await checked(page)).toEqual(Array.from({ length: 9 }).fill('Keep current'))
    expect(await buttons(page)).not.toContain('Save changes')
    expect((await buttons(page)).includes('Open as a separate vault instead')).toBe(state === '')
    await page.close()
  })

  it('counts what will be saved, and gives back only that', async () => {
    const page = await open('CompareCopies')
    const saves = async () => (await buttons(page)).find(text => text.startsWith('Save'))
    await choose(page, 'Bring back', 'GitHub · alex@example.com · Password')
    expect(await saves()).toBe('Save 1 change')
    await choose(page, 'Mail')
    expect(await saves()).toBe('Save 2 changes')
    // Its note can be chosen only when the entry comes back.
    expect(await textOf(page)).not.toContain('Notes')
    await choose(page, 'Cloudflare')
    await choose(page, 'Bring back', 'Cloudflare · alex@example.com · Notes')
    expect(await saves()).toBe('Save 4 changes')
    await choose(page, 'Keep current', 'GitHub · alex@example.com · Password')
    expect(await saves()).toBe('Save 3 changes')

    await press(page, 'Save 3 changes')
    await expect.poll(() => titleOf(page)).toBe('Settings')
    expect(JSON.parse(await done(page))).toEqual([
      {
        id: '03',
        keys: ['notes'],
      },
      { id: '04', keys: null },
    ])
    await page.close()
  })

  it('shows both values of what has no history, and says when one will be gone', async () => {
    const page = await open('CompareCopies')
    const cards = (field: string) => page.eval(label =>
      Array.from(document.querySelectorAll(`[role=radiogroup][aria-label="${label}"] > *`), card => card.lastElementChild!.textContent.trim()), `Forum · alex.t · ${field}`)
    expect(await cards('Name')).toEqual(['Forum', 'Old forum name'])
    expect(await cards('Account')).toEqual(['alex.t', 'None'])
    expect(await cards('Colour')).toEqual(['Close to orange', 'Close to teal'])
    expect(await cards('Icon')).toEqual(['Chat', 'O First letter of the name'])

    const gone = 'The current value will be gone'
    await choose(page, 'Bring back', 'Forum · alex.t · Password 1')
    expect(await textOf(page)).not.toContain(gone)
    await choose(page, 'Bring back', 'Forum · alex.t · Account')
    expect(await textOf(page)).toContain(gone)

    await press(page, 'Bring back all 8 values')
    expect(await buttons(page)).toContain('Save 8 changes')
    // Name, account, icon, colour and the website that is only here: the other one is new, and the password has a history.
    expect((await textOf(page)).split(gone)).toHaveLength(6)
    expect(await textOf(page)).toContain('Of several values for one secret, the newest one is used')
    await press(page, 'Keep all current values')
    expect(new Set(await checked(page))).toEqual(new Set(['Keep current']))
    await page.close()
  })

  it('says what comes back with an entry, and names what cannot', async () => {
    const page = await open('CompareCopies')
    const text = await textOf(page)
    expect(text).toContain('Cloudflare · alex@example.com Code · In the trash here · Restore this entry')
    expect(text).toContain('Mail · alex@example.com Code · Erased here · Recover as a new entry')
    expect(text).toContain('Forum · alex@example.com Token · In the trash there · Not in Personal · Add this entry')
    expect(text).toContain('These can’t be brought back They were made by a newer version of y3p')
    expect(text).toContain('Passkey for the bank')
    expect(text).toContain('also an earlier version here')
    await press(page, 'Choose all 3 entries')
    expect(await buttons(page)).toContain('Save 3 changes')
    expect(await textOf(page)).toContain('It was changed on two devices.')
    await press(page, 'Choose none of these')
    expect(await buttons(page)).not.toContain('Save 3 changes')
    await page.close()

    const trash = await open('CompareCopies', 'fromTrash')
    expect(await textOf(trash)).toContain('In the trash of the other copy since 8 December. What is shown here is nowhere in Personal')
    await trash.close()
  })

  it('gets one secret at a time, and hides it after 30 seconds', async () => {
    const page = await open('CompareCopies')
    const has = (text: string) => page.eval(text => document.documentElement.outerHTML.includes(text), text)
    await page.eval(() => {
      const real = globalThis.setTimeout
      const ms = (limit?: number) => limit === 30_000
        ? 1500
        : limit
      globalThis.setTimeout = ((run: () => void, limit?: number, ...rest: unknown[]) => real(run, ms(limit), ...rest)) as typeof setTimeout
    })
    expect(await has('new-Lantern-84')).toBe(false)
    await press(page, 'Show: Password, Backup · 24 December')
    await expect.poll(() => has('old-Harbour-57')).toBe(true)
    expect(await has('new-Lantern-84')).toBe(false)
    expect(await heard(page)).not.toContain('old-Harbour-57')
    // It chose nothing.
    expect(await checked(page)).not.toContain('Bring back')
    expect(await nameOfFocus(page)).toBe('Hide: Password, Backup · 24 December')
    await expect.poll(() => has('old-Harbour-57')).toBe(false)
    await page.close()
  })

  it('hides a secret together with its entry', async () => {
    const page = await open('CompareCopies')
    await choose(page, 'Cloudflare')
    await press(page, 'Show: Notes, Backup · 24 December')
    await expect.poll(() => textOf(page)).toContain('Use the team inbox.')
    await choose(page, 'Cloudflare')
    await choose(page, 'Cloudflare')
    await expect.poll(() => textOf(page)).toContain('Notes')
    expect(await textOf(page)).not.toContain('Use the team inbox.')
    await page.close()
  })

  it('lets the user choose by field when an entry has too many versions', async () => {
    const page = await open('CompareCopies', 'tooLarge')
    await press(page, 'Bring back all 12 values')
    await press(page, 'Save 12 changes')
    const text = 'Too many values of one secret were chosen for GitHub · alex@example.com. Choose fewer than 10 for each secret'
    await expect.poll(() => textOf(page)).toContain(`Nothing was brought back ${text}`)
    await expect.poll(() => heard(page)).toContain(text)
    // What was chosen stays.
    await choose(page, 'Keep current', 'GitHub · alex@example.com · Password 12')
    expect(await buttons(page)).toContain('Save 11 changes')
    // Below 10, the reason is still the one of that try.
    for (const version of [11, 10])
      await choose(page, 'Keep current', `GitHub · alex@example.com · Password ${version}`)
    expect(await buttons(page)).toContain('Save 9 changes')
    expect(await textOf(page)).toContain(`Nothing was brought back ${text}`)
    expect(await heard(page)).not.toContain('would get too large')
    await page.close()
  })

  it('starts again when the vault was changed meanwhile', async () => {
    const page = await open('CompareCopies', 'changed')
    await choose(page, 'Mail')
    await choose(page, 'Bring back', 'Forum · alex.t · Name')
    const other = 'Password 2'
    await press(page, `Show: ${other}, Backup · 20 December`)
    await press(page, `Show: ${other}, Personal · 26 December`)
    await expect.poll(async () => (await textOf(page)).split('invented')).toHaveLength(3)
    await press(page, 'Save 2 changes')
    await expect.poll(() => textOf(page)).toContain('Personal was changed since the list was made.')
    // The values can be others now.
    await expect.poll(() => textOf(page)).not.toContain('invented')
    expect(new Set(await checked(page))).toEqual(new Set(['Keep current']))
    await page.close()
  })

  it('offers nothing where nothing can be taken', async () => {
    const newer = await open('CompareCopies', 'newer')
    expect(await textOf(newer)).toContain('It can have more than what is listed here')
    expect(await textOf(newer)).toContain('Mail · alex@example.com')
    expect(await newer.eval(() => document.querySelectorAll('[role=radio], [role=checkbox]').length)).toBe(0)
    await newer.close()

    const unknown = await open('CompareCopies', 'unknown')
    expect(await textOf(unknown)).toContain('This copy has something from a newer version of y3p It is not listed here')
    expect(await checked(unknown)).not.toHaveLength(0)
    await unknown.close()

    const none = await open('CompareCopies', 'none')
    expect(await textOf(none)).toContain('Nothing to bring back: Personal has everything that is in use in this copy.')
    expect(await buttons(none)).toEqual(['Done', 'Open as a separate vault instead'])
    await none.close()
  })

  it('opens a backup as a separate vault', async () => {
    const page = await open('CompareCopies')
    await press(page, 'Open as a separate vault instead')
    await arrive(page, 'Open as a separate vault')
    expect(await textOf(page)).toContain('The backup has 11 codes, 3 passwords and 2 tokens.')
    await page.close()
  })

  it('copies a backup whose own vault is not here', async () => {
    const page = await open('OpenAsSeparate', 'alone')
    expect(await textOf(page)).toContain('All entries of the backup go into a new vault with new keys.')
    expect(await textOf(page)).not.toContain('beside')
    await page.close()
  })

  it('lists the earlier copies, the newest first', async () => {
    const page = await open('EarlierCopies')
    expect(await page.eval(() => Array.from(document.querySelectorAll('li b'), element => element.textContent.replace('\u00A0', ' ')))).toEqual([
      '26 December, 11:20',
      '26 December, 10:15',
      '25 December, 07:30',
      '21 December, 09:05',
      '19 December, 18:40',
    ])
    expect(await textOf(page)).toContain('26 December, 10:15 Before you brought values back')
    expect(await textOf(page)).toContain('25 December, 07:30 Chrome can’t read this copy any more.')
    expect((await buttons(page)).filter(text => text === 'Compare')).toHaveLength(4)
    await press(page, 'Compare, 21 December, 09:05')
    await expect.poll(() => done(page)).toBe('2')
    await page.close()
    const empty = await open('EarlierCopies', 'empty')
    expect(await textOf(empty)).toContain('There are none yet.')
    await empty.close()
  })
})

describe('a vault that does not open as usual', () => {
  it.each([
    [
      'copyNewer',
      'Personal went back to an older state',
      ['Use the second copy', 'Use the database'],
      [
        'Second copy Saved 26 December, 10:15 The newest state that y3p knows of',
        'Database Saved 24 December, 17:05 You may need a different master password for this save.',
      ],
    ],
    [
      'copyDifferent',
      'There are two states of Personal',
      ['Use the second copy', 'Use the database'],
      [
        'Each can have something that the other one lacks.',
        'You may need a different master password for this save.',
        'Saved 26 December, 10:15',
        'Saved 24 December, 17:05',
      ],
    ],
    [
      'sameDate',
      'There are two states of Personal',
      ['Use the second copy', 'Use the database'],
      ['Both have the same date'],
    ],
    [
      'olderThanMark',
      'The last changes to Personal are missing',
      ['Use the second copy', 'Use the database'],
      [
        'y3p knows of a later save than the two states',
        'First choose what to go on with here',
        'You may need a different master password and recovery kit for this save.',
      ],
    ],
    [
      'onlyDatabase',
      'The last changes to Personal are missing',
      ['Use the database'],
      ['a later save than the one that is left'],
    ],
    [
      'missing',
      'Personal is missing',
      ['Use the second copy', 'Restore a backup'],
      [
        'It is from 26 December, 10:15, and has your last changes.',
        'Your last backup is from 25 December. It opens with kit 7M2K.',
      ],
    ],
    [
      'missingLast',
      'Personal is missing',
      ['Use the second copy', 'Restore a backup'],
      ['Your last changes are not in it.', 'y3p knows of no backup of it.'],
    ],
    [
      'gone',
      'Personal is missing',
      ['Restore a backup', 'Stop showing this vault'],
      ['There is no second copy on this device either.', 'It opens with kit 7M2K.'],
    ],
    [
      'goneForGood',
      'Personal is missing',
      ['Restore a backup', 'Stop showing this vault'],
      ['y3p knows of no backup of it.'],
    ],
    [
      'onlyEarlier',
      'Personal is missing',
      ['Open the earlier copy', 'Restore a backup', 'Stop showing this vault'],
      ['There is no second copy, but an earlier copy from 24 December, 17:05.', 'You need the last recovery kit'],
    ],
    [
      'earlierAndUnreadable',
      'Personal is missing',
      ['Open the earlier copy', 'Restore a backup', 'Stop showing this vault'],
      ['Something newer may still be on this device', 'an earlier copy from 24 December, 17:05', 'y3p deletes what it can’t read.'],
    ],
    [
      'unreadable',
      'Personal is missing',
      ['Restore a backup', 'Stop showing this vault'],
      ['Chrome can’t read it now. Close Chrome and start it again first.'],
    ],
    [
      'busy',
      'The database doesn’t answer',
      ['Try again'],
      ['Close the other pages of y3p'],
    ],
    [
      'newerDatabase',
      'These vaults are from a newer y3p',
      ['Try again'],
      ['Update y3p. Nothing was changed.'],
    ],
    [
      'noDatabase',
      'The database doesn’t open',
      ['Show my codes'],
      ['Close Chrome and start it again. After that, everything may be there as before.', 'can’t save anything'],
    ],
    [
      'noDatabaseOlder',
      'The database doesn’t open',
      ['Show my codes'],
      ['they have no second copy that it can read: Work.', 'is from before the last change: Personal.'],
    ],
    [
      'noDatabaseUnread',
      'The database doesn’t open',
      [],
      ['Close Chrome and start it again.', 'they have no second copy that it can read: Personal.'],
    ],
    [
      'stillNoDatabase',
      'The database doesn’t open',
      ['Show my codes', 'Make a new database'],
      ['Chrome was started again', 'gone for good: all earlier copies, and changes in forms that you did not save.'],
    ],
    [
      'stillNoDatabaseLost',
      'The database doesn’t open',
      ['Show my codes', 'Make a new database'],
      [
        'This is then gone too',
        'Whole vaults, because they have no second copy that y3p can read: Work and Team.',
        'The last change to these vaults, because their second copy doesn’t have it: Personal.',
        'Only the new one then opens: Personal.',
      ],
    ],
    [
      'stillNoDatabaseUnread',
      'The database doesn’t open',
      ['Make a new database'],
      ['Then only a backup brings them back.'],
    ],
    [
      'diskFull',
      'No space left on this device',
      ['Show my codes', 'Try again'],
      ['You can read your codes, but not change anything.'],
    ],
    [
      'diskFullOlder',
      'No space left on this device',
      ['Show my codes', 'Try again'],
      ['What y3p can show is from before your last change.'],
    ],
    [
      'diskFullUnread',
      'No space left on this device',
      ['Try again'],
      ['y3p can’t show Personal until there is some space.', 'Nothing was changed.'],
    ],
  ])('says what is the matter in the state %s, and has a way on', async (state, title, ways, texts) => {
    expect(storeProblems).toHaveProperty(state)
    const page = await open('StoreProblem', state)
    await arrive(page, title)
    const text = await textOf(page)
    for (const part of texts)
      expect(text).toContain(part)
    expect(await buttons(page)).toEqual(ways)
    await page.close()
  })

  it('takes what the user chose, and says when it did not work', async () => {
    const page = await open('StoreProblem', 'copyDifferent')
    await press(page, 'Use the database')
    await expect.poll(() => done(page)).toBe('database')
    await press(page, 'Use the second copy')
    await expect.poll(() => done(page)).toBe('copy')
    await page.close()
    const failed = await open('StoreProblem', 'failed')
    expect(await textOf(failed)).toContain('That did not work There is no space left on this device.')
    await failed.close()
  })

  it('never says that a missing vault is gone while something of it is left', async () => {
    for (const [state, isLost] of [
      ['goneForGood', true],
      ['onlyEarlier', false],
      ['unreadable', false],
    ] as const) {
      const page = await open('StoreProblem', state)
      await press(page, 'Stop showing this vault')
      await expect.poll(() => focused(page)).toBe('Keep showing it')
      const question = await page.eval(() => document.querySelector('[role=alertdialog]')!.textContent)
      expect(question.includes('Its entries are already gone from this device'), state).toBe(isLost)
      expect(question.includes('What is left of it on this device can’t be opened after that'), state).toBe(!isLost)
      await page.close()
    }
  })

  it('makes a new database when the user has read what goes with the old one', async () => {
    const page = await open('StoreProblem', 'stillNoDatabaseLost')
    await press(page, 'Make a new database')
    await expect.poll(() => done(page)).toBe('replace')
    await page.close()
  })

  it('asks before a missing vault is forgotten', async () => {
    const page = await open('StoreProblem', 'gone')
    await press(page, 'Stop showing this vault')
    await expect.poll(() => focused(page)).toBe('Keep showing it')
    await page.key('Enter')
    await expect.poll(() => focused(page)).toBe('Stop showing this vault')
    expect(await done(page)).toBe('')
    await page.key('Enter')
    await expect.poll(() => focused(page)).toBe('Keep showing it')
    await press(page, 'Stop showing it')
    await expect.poll(() => done(page)).toBe('forget')
    await page.close()
  })
})

describe('a kit code', () => {
  const code = '2G008-20C20-A1G71-04GM2-RC1M7-0ZRRW'

  it('opens a vault with a normal kit, and leads to a new password', async () => {
    const page = await open('RecoverVault')
    await arrive(page, 'Use a recovery kit code')
    await tabTo(page, 'Kit code')
    await page.type('2G008')
    await page.key('Enter')
    await expect.poll(() => textOf(page)).toContain('A kit code has 30 characters. You have typed 5.')
    expect(await nameOfFocus(page)).toBe('Kit code')
    await page.type(code.slice(5))
    await page.key('Enter')
    await arrive(page, 'Set a new master password')
    expect(await done(page)).toBe('opened')
    await fillPassword(page, 'k7Wq2ZpR9x')
    await arrive(page, 'Master password changed')
    expect(await textOf(page)).toContain('your recovery kit still works')
    expect(await textOf(page)).toContain('1 earlier copy on this device could not be changed')
    await page.close()
  })

  it('asks for the password too if the kit is strict, and for the code again', async () => {
    const page = await open('RecoverVault')
    await tabTo(page, 'Kit code')
    await page.type(code.replace('2', 'S'))
    await page.key('Enter')
    await expect.poll(() => textOf(page)).toContain('This is a strict kit.')
    await expect.poll(() => nameOfFocus(page)).toBe('Master password')
    await page.key('Enter')
    await expect.poll(() => textOf(page)).toContain('Type the master password.')
    await page.type('discarded')
    await press(page, 'Use another kit')
    await expect.poll(() => nameOfFocus(page)).toBe('Kit code')
    await page.key('Enter')
    await expect.poll(() => nameOfFocus(page)).toBe('Master password')
    await page.type('invented')
    await page.key('Enter')
    await expect.poll(() => done(page)).toBe('opened with invented')
    await page.close()
  })

  it('says why it did not open, and waits after too many wrong ones', async () => {
    const page = await open('RecoverVault', 'wrong')
    await tabTo(page, 'Kit code')
    await page.type(code)
    await page.key('Enter')
    await expect.poll(() => textOf(page)).toContain('The vault did not open This kit does not open it.')
    await expect.poll(() => nameOfFocus(page)).toBe('Kit code')
    await page.close()

    const waiting = await open('RecoverVault', 'waits')
    await tabTo(waiting, 'Kit code')
    await waiting.type(code)
    await press(waiting, 'Try again in 8 seconds')
    expect(await done(waiting)).toBe('')
    await waiting.close()
  })
})

async function fillPassword(page: Page, password: string): Promise<void> {
  await page.click('[data-new-password]')
  await page.type(password)
  await tabTo(page, 'Confirm password')
  await page.type(password)
  await page.key('Enter')
}

describe('new keys', () => {
  it('changes the password only after asking why', async () => {
    const page = await open('ChangePassword')
    await arrive(page, 'Why do you want a new password?')
    expect(await checked(page)).toEqual([])
    expect(await buttons(page)).toEqual(['Cancel'])
    await choose(page, 'I just want another one')
    await press(page, 'Continue')
    await arrive(page, 'Choose a new master password')
    expect(await textOf(page)).toContain('Backups that you exported before don’t change.')
    await fillPassword(page, 'k7Wq2ZpR9x')
    await arrive(page, 'Master password changed')
    const text = await textOf(page)
    expect(text).toContain('1 earlier copy on this device could not be changed, so y3p deleted it.')
    expect(text).toContain('on this device, the old password still opens them, and anywhere else the kit from that time')
    await press(page, 'Export a new backup')
    await expect.poll(() => done(page)).toBe('export')
    await page.close()
  })

  it('recommends a new vault if someone may know the password', async () => {
    const page = await open('ChangePassword')
    await choose(page, 'Someone may know it')
    await press(page, 'Continue')
    await arrive(page, 'A new password is not enough')
    expect(await textOf(page)).toContain('then changing your important passwords on their websites')
    await press(page, 'Only change the password')
    await arrive(page, 'Choose a new master password')
    await page.close()
    const other = await open('ChangePassword')
    await choose(other, 'Someone may know it')
    await press(other, 'Continue')
    await arrive(other, 'A new password is not enough')
    await press(other, 'Copy everything to a new vault')
    await arrive(other, 'Copy everything to a new vault')
    await other.close()
  })

  it.each([
    ['ChangePassword', 'master password'],
    ['ChangeKit', 'recovery kit'],
  ])('says in %s when an older copy still opens', async (screen, what) => {
    const page = await open(screen, 'left')
    const text = `An older copy still opens with the old ${what}`
    expect(await textOf(page)).toContain(text)
    expect(await heard(page)).toContain(text)
    await press(page, 'Try again')
    await expect.poll(() => textOf(page)).not.toContain(text)
    await page.close()

    const stuck = await open(screen, 'stuck')
    const failed = 'The older copy was not changed'
    expect(await textOf(stuck)).not.toContain(failed)
    await press(stuck, 'Try again')
    await expect.poll(() => textOf(stuck)).toContain(`${failed} There is no space left on this device.`)
    await expect.poll(() => heard(stuck)).toContain(failed)
    expect(await textOf(stuck)).toContain(text)
    await stuck.close()
  })

  it.each([
    [
      '',
      'I just want another one',
      'Normal',
      null,
    ],
    [
      '',
      'Someone may have it',
      'Normal',
      'Someone who has kit 7M2K and an old copy of Personal, such as a backup, can still open that copy without your password.',
    ],
    [
      '',
      'I just want another one',
      'Strict',
      'Whoever finds kit 7M2K and an old copy of Personal, such as a backup, can still open that copy without your password.',
    ],
    [
      'strict',
      'I just want another one',
      'Strict',
      null,
    ],
    [
      'strict',
      'I just want another one',
      'Normal',
      null,
    ],
    [
      'strict',
      'Someone may have it',
      'Strict',
      'can still open that copy if they also have your password',
    ],
  ])('makes a new kit in place of a %s one: %s, %s', async (state, why, kind, advice) => {
    const page = await open('ChangeKit', state)
    await arrive(page, 'Make a new recovery kit')
    expect(await buttons(page)).toEqual(['Cancel'])
    await choose(page, why)
    await choose(page, kind)
    await press(page, 'Continue')
    if (advice) {
      await arrive(page, 'A new kit is not enough')
      expect(await textOf(page)).toContain(advice)
      await press(page, 'Only make a new kit')
    }
    await expect.poll(() => done(page)).toBe(`made a ${kind.toLowerCase()} kit`)
    await page.close()
  })

  it('says that the old kit is gone, also if the new one is not saved', async () => {
    const page = await open('ChangeKit', 'done')
    expect(await textOf(page)).toContain('Kit 7M2K no longer opens Personal. Backups that you exported before still open only with that kit')
    await page.close()
    const skipped = await openScreen(browser, 'SkipKit', 'replaced')
    expect(await textOf(skipped)).toContain('Kit 7M2K no longer works for Personal.')
    expect(await textOf(skipped)).toContain('Personal is marked “Not backed up”.')
    await skipped.close()
  })

  // See `spec/README.md`, "What users must know".
  it.each([
    ['ChangeKit', 'strict'],
    ['ChangeKit', 'strictDone'],
    ['ChangeKit', 'strictSkipped'],
    ['SkipKit', 'replacedStrict'],
  ])('says in %s %s that a strict kit still opens the vault after a new one', async (screen, state) => {
    const page = screen === 'SkipKit'
      ? await openScreen(browser, screen, state)
      : await open(screen, state)
    const text = await textOf(page)
    expect(text).toMatch(/still opens Personal together with your master password/)
    expect(text).not.toMatch(/no longer/)
    await page.close()
  })

  it('never says that a skipped kit was saved, but what happened to the older copies', async () => {
    const page = await open('ChangeKit', 'skipped')
    await arrive(page, 'Kit 7M2K was replaced')
    const text = await textOf(page)
    expect(text).toContain('An older copy still opens with the old recovery kit')
    expect(text).toContain('2 earlier copies on this device could not be changed, so y3p deleted them.')
    expect(text).toContain('You did not save the new kit')
    expect(text).not.toContain('New recovery kit saved')
    // A backup would open only on this device.
    expect(await buttons(page)).toEqual(['Try again', 'Done'])
    await press(page, 'Done')
    await expect.poll(() => titleOf(page)).toBe('Settings')
    await page.close()
  })

  it('copies everything to a new vault, which needs another password', async () => {
    const page = await open('CopyToNewVault')
    expect(await textOf(page)).toContain('y3p copies 16 entries')
    await choose(page, 'Also copy the trash (4 entries)')
    await fillPassword(page, 'the old password')
    await expect.poll(() => textOf(page)).toContain('This is the old password. The new vault needs another one.')
    expect(await nameOfFocus(page)).toBe('Master password')
    await page.type('!')
    expect(await textOf(page)).not.toContain('This is the old password.')
    await page.eval(() => document.querySelectorAll('input[type=password]').forEach((field) => {
      (field as HTMLInputElement).value = ''
      field.dispatchEvent(new Event('input'))
    }))
    await fillPassword(page, 'k7Wq2ZpR9x')
    await arrive(page, 'Everything was copied')
    expect(await done(page)).toBe('with the trash')
    expect(await buttons(page)).toEqual(['Save a recovery kit', 'Not now'])
    // The app comes back after kit and backup.
    await press(page, 'Save a recovery kit')
    await arrive(page, 'What is left to do')
    await page.close()
  })

  it('says before that unsaved forms are not copied', async () => {
    const page = await open('CopyToNewVault', 'drafts')
    expect(await textOf(page)).toContain('2 unsaved forms are not copied They stay only in Personal.')
    await page.close()
  })

  it('names what was not copied, and then keeps the old vault', async () => {
    const page = await open('CopyToNewVault', 'some')
    const text = await textOf(page)
    expect(text).toContain('Personal 2 has 15 entries from Personal.')
    expect(text).toContain('1 entry was not copied A newer version of y3p made it. It is only in Personal. Update y3p, and then move it. Passkey for the bank')
    expect(text).toContain('In Personal 2, these have the newest value in use.')
    await press(page, 'Save a recovery kit')
    await arrive(page, 'What is left to do')
    await page.close()
  })
})

it.each([
  ['newer', 'Personal has changed since it was copied What is new here is only in Personal. Move it to Personal 2'],
  ['notKnown', 'Personal may have changed since it was copied'],
  ['unknown', 'Something else was not copied A newer version of y3p saved it, and it is only in Personal. Keep Personal, and update y3p.'],
])('says what only the old vault has (%s)', async (state, text) => {
  const page = await open('CopyToNewVault', state)
  expect(await textOf(page)).toContain(text)
  expect(await buttons(page)).toEqual(['Save a recovery kit', 'Not now'])
  await page.close()
})

describe('the guide after a theft', () => {
  it.each([
    ['start', 'Manage devices for Personal', 'lockOut'],
    ['s3', 'Use the new access key', 'lockOut'],
    ['start', 'Save a recovery kit', 'kit'],
    ['noBackup', 'Export a backup', 'export'],
    ['half', 'Export a new backup', 'export'],
    ['start', 'Set up sync', 'connect'],
    ['half', 'Add a device', 'addDevice'],
    ['locked', 'Unlock Personal', 'unlockOld'],
    ['lockedHere', 'Unlock Personal', 'unlockOld'],
    ['ready', 'Stop and delete', 'endOld'],
    ['local', 'Remove Personal', 'remove'],
    ['start', 'Close', 'close'],
    ['done', 'Don’t show this guide any more', 'hide'],
  ])('offers %s / %s', async (state, button, action) => {
    const page = await open('FreshKeys', state)
    await press(page, button)
    await expect.poll(() => done(page)).toBe(action)
    await page.close()
  })

  it.each([
    ['start', 'First back up Personal 2 and sync it.'],
    ['half', 'Your backup is missing the latest changes.'],
    ['waiting', 'First make sure Personal 2 has synced.'],
    ['locked', 'Unlock Personal'],
    ['lockedHere', 'Unlock Personal'],
    ['unchecked', 'Personal may have changed since it was copied'],
    ['noBackup', 'First export a new backup of Personal 2.'],
    ['left', 'GitHub · alex@example.com'],
    ['unknown', '2 entries were not copied'],
    ['done', '5 of 5'],
  ])('offers neither stopping sync nor removal when %s', async (state, why) => {
    const page = await open('FreshKeys', state)
    const text = await textOf(page)
    expect(text).toContain(why)
    expect(text).toContain('You can’t take back a copy someone already has.')
    expect(await buttons(page)).not.toContain('Stop and delete')
    expect(await buttons(page)).not.toContain('Remove Personal')
    // Nobody can manage a locked vault.
    expect(state === 'locked' && (await buttons(page)).includes('Manage devices for Personal')).toBe(false)
    await page.close()
  })

  it('waits for the end of sync before offering removal', async () => {
    const page = await open('FreshKeys', 'ready')
    expect(await buttons(page)).toContain('Stop and delete')
    expect(await buttons(page)).not.toContain('Remove Personal')
    expect(await textOf(page)).toContain('Devices that were offline')
    await page.close()

    const local = await open('FreshKeys', 'local')
    expect(await buttons(local)).toContain('Remove Personal')
    expect(await textOf(local)).toContain('You can put it back under “Removed vaults”.')
    expect(await textOf(local)).not.toContain('Sync Personal 2')
    await local.close()
  })

  it.each([
    ['drive', 'Google'],
    ['oneDrive', 'Microsoft'],
  ])('sends the user to their account for %s', async (state, owner) => {
    const page = await open('FreshKeys', state)
    expect(await textOf(page)).toContain(`sign the stolen device out of your ${owner} account`)
    expect(await page.eval(() => document.querySelector('ol > li')!.querySelector('button'))).toBeNull()
    await page.close()
  })

  const names = (page: Page) => page.eval(() => Array.from(document.querySelectorAll('[role=checkbox]'), box =>
    document.getElementById(box.getAttribute('aria-labelledby')!)!.textContent.trim()))

  it('keeps each tick in its place until the list opens again', async () => {
    const page = await open('FreshKeys', 'half')
    await press(page, 'See the list')
    await arrive(page, 'Changes on websites')
    expect(await done(page)).toBe('websites')
    const first = [
      'GitHub · alex@example.com',
      'Mail · alex@example.com',
      'Build server · alex.t',
      'Old forum name',
      'Cloudflare · alex@example.com',
    ]
    expect(await names(page)).toEqual(first)
    expect(await checked(page)).toEqual(first.slice(3))
    expect(await page.eval(() => !!document.querySelector('input[type=search]'))).toBe(false)
    await choose(page, 'GitHub')
    await expect.poll(() => done(page)).toBe('tick 01 true')
    expect(await checked(page)).toContain(first[0])
    expect(await textOf(page)).toContain('3 of 5')
    await choose(page, 'Cloudflare')
    await expect.poll(() => done(page)).toBe('tick 03 false')
    expect(await names(page)).toEqual(first)
    await press(page, 'Back')
    await arrive(page, 'What is left to do')
    expect(await done(page)).toBe('back')
    await press(page, 'See the list')
    await arrive(page, 'Changes on websites')
    expect(await names(page)).toEqual([
      first[1],
      first[4],
      first[2],
      first[0],
      first[3],
    ])
    await press(page, 'Open Mail, alex@example.com')
    await expect.poll(() => done(page)).toBe('open 04')
    await press(page, 'mail.example.org, Mail · alex@example.com')
    await expect.poll(() => done(page)).toBe('visit https://mail.example.org')
    await page.close()
  })

  it('searches all 1,000 entries even before the later rows are shown', async () => {
    const page = await open('FreshList', 'long')
    const first = await names(page)
    expect(first.length).toBeLessThan(1000)
    await page.eval(() => Array.from(document.querySelectorAll('button')).find(button => button.textContent.trim() === 'Show more entries')!.click())
    await expect.poll(async () => (await names(page)).length).toBeGreaterThan(first.length)
    expect(await nameOfFocus(page)).toBe((await names(page))[first.length])
    await page.eval(() => document.querySelector<HTMLInputElement>('input[type=search]')!.focus())
    await page.type('shop 1000')
    await expect.poll(() => names(page)).toEqual(['Shop 1000 · alex@example.com'])
    await page.type('x')
    await expect.poll(() => textOf(page)).toContain('No entries match your search.')
    await page.close()
  })
})

describe('the vaults', () => {
  it('are shown with their state, and renamed only while open', async () => {
    const page = await settings('vaults')
    const text = await textOf(page)
    expect(text).toContain('Personal 01 Open · Last backup 25 December')
    expect(text).toContain('Vault 02 Locked. Unlock it to rename it.')
    expect(text).toContain('Shared with the whole family and its friends 04 Read-only · Not backed up')
    expect((await buttons(page)).filter(text => text === 'Rename')).toHaveLength(1)

    await press(page, 'Rename Personal')
    await expect.poll(() => nameOfFocus(page)).toBe('Vault name')
    await page.eval(() => document.querySelector<HTMLInputElement>('[role=dialog] input')!.select())
    await page.type('Mine')
    await page.key('Enter')
    await expect.poll(() => textOf(page)).toContain('Mine 01')
    await expect.poll(() => page.eval(() => document.querySelector('[role=dialog]') === null)).toBe(true)
    await expect.poll(() => nameOfFocus(page)).toBe('Rename Mine')
    await page.close()
  })

  it('keep the typed name when it could not be saved', async () => {
    const page = await settings('vaults', 'failed')
    await press(page, 'Rename Personal')
    await expect.poll(() => nameOfFocus(page)).toBe('Vault name')
    await page.type('Mine')
    await page.key('Enter')
    await expect.poll(() => page.eval(() => document.querySelector('[role=dialog]')!.textContent)).toContain('The name was not saved')
    expect(await page.eval(() => document.querySelector<HTMLInputElement>('[role=dialog] input')!.value)).toContain('Mine')

    // The next dialog says nothing of it before a new try.
    await page.key('Escape')
    await expect.poll(() => nameOfFocus(page)).toBe('Rename Personal')
    await expect.poll(() => heard(page)).toBe('')
    await page.key('Enter')
    await expect.poll(() => nameOfFocus(page)).toBe('Vault name')
    expect(await page.eval(() => document.querySelector('[role=dialog]')!.textContent)).not.toContain('The name was not saved')
    expect(await heard(page)).toBe('')
    await page.key('Enter')
    await expect.poll(() => heard(page)).toContain('The name was not saved')
    await page.close()
  })

  it('keep the dialog open while a new name is saved', async () => {
    const page = await settings('vaults')
    await press(page, 'Rename Personal')
    await expect.poll(() => nameOfFocus(page)).toBe('Vault name')
    // Saving never ends.
    await page.eval(() => {
      globalThis.setTimeout = (() => 0) as unknown as typeof setTimeout
    })
    await page.key('Enter')
    const button = (name: string) => page.eval((name) => {
      const found = Array.from(document.querySelectorAll<HTMLButtonElement>('[role=dialog] button')).find(button => (button.ariaLabel ?? button.textContent.trim()) === name)!
      found.click()
      return { disabled: found.disabled, working: found.ariaDisabled === 'true' }
    }, name)
    await expect.poll(() => button('Save')).toEqual({ disabled: false, working: true })
    expect((await button('Cancel')).disabled).toBe(true)
    await button('Close')
    await page.key('Escape')
    // Two frames, in which it would close.
    const state = () => page.eval(() => new Promise<string | undefined>(resolve =>
      requestAnimationFrame(() => requestAnimationFrame(() => resolve(document.querySelector<HTMLElement>('[role=dialog]')?.dataset.state)))))
    expect(await state()).toBe('open')
    await page.close()
  })

  it.each([
    ['', 'Personal', 'Last change 25 December, 12:00 Last backup 25 December'],
    ['locked', 'Vault 02', 'Last backup Never There is no backup of this vault'],
    ['noKit', 'Personal', 'Your last backup has no recovery kit It opens only with this vault on this device'],
  ])('are removed only after the shown name was typed (%s)', async (state, name, text) => {
    const page = await open('RemoveVault', state)
    expect(await textOf(page)).toContain(text)
    await tabTo(page, `Type ${name} to confirm`)
    for (const wrong of [
      '',
      name.toLowerCase(),
    ]) {
      await page.eval(() => document.querySelector('input')!.select())
      if (wrong)
        await page.type(wrong)
      await page.key('Enter')
      await expect.poll(() => textOf(page)).toContain(`Type “${name}”, with the same capital letters.`)
      expect(await done(page)).toBe('')
      expect(await nameOfFocus(page)).toBe(`Type ${name} to confirm`)
    }
    await page.eval(() => document.querySelector('input')!.select())
    await page.type(name)
    await press(page, 'Move to Removed vaults')
    await arrive(page, 'Removed vaults')
    expect(await done(page)).toBe('removed')
    await page.close()
  })

  it('can be put back, compared, or deleted for good after another question', async () => {
    const page = await open('RemovedVaults')
    expect(await textOf(page)).toContain('Vault 05 Removed 22 December')
    expect(await buttons(page)).toEqual([
      'Put back',
      'Delete for good',
      'Put back',
      'Delete for good',
      'Compare',
      'Delete for good',
      'Back',
    ])

    await press(page, 'Delete for good: Vault 05')
    await expect.poll(() => focused(page)).toBe('Keep it')
    expect(await page.eval(() => document.querySelector('[role=alertdialog]')!.textContent)).toContain('Delete Vault 05 for good?')
    await page.key('Escape')
    await expect.poll(() => nameOfFocus(page)).toBe('Delete for good: Vault 05')
    expect(await done(page)).toBe('')

    await page.key('Enter')
    await expect.poll(() => focused(page)).toBe('Keep it')
    await press(page, 'Delete for good')
    await expect.poll(() => done(page)).toBe('deleted 5')
    // Its buttons are gone.
    await expect.poll(() => nameOfFocus(page)).toBe('Removed vaults')
    await press(page, 'Put back Old work')
    await expect.poll(() => done(page)).toBe('put back 3')
    await expect.poll(() => nameOfFocus(page)).toBe('Removed vaults')
    await press(page, 'Compare Personal')
    await expect.poll(() => titleOf(page)).toBe('Personal is already here')
    await page.close()
  })
})

describe('the settings', () => {
  /** The controls as a screen reader gets them: role, name and state. */
  async function controls(page: Page): Promise<string[]> {
    const { nodes } = await page.send('Accessibility.getFullAXTree')
    const roles = [
      'switch',
      'slider',
      'combobox',
      'radio',
    ]
    return nodes.filter((node: any) => !node.ignored && roles.includes(node.role.value)).map(({ role, name, value, properties }: any) => {
      const state = Object.fromEntries(properties.map((property: any) => [property.name, property.value.value]))
      return `${role.value} ${name.value}: ${value?.value ?? state.checked}${state.disabled ? ', disabled' : ''}`
    })
  }
  const { look, mode } = {
    look: inject('look'),
    mode: inject('mode'),
  }

  it('say the state of every control', async () => {
    const lookPage = await settings('look')
    const names = { calm: 'Calm', compact: 'Compact', large: 'Large' }
    const looks = Object.entries(names).map(([value, name]) => `radio ${name}: ${value === look}`)
    const hues = {
      calm: [50, 47, 100],
      compact: [285, 12, 40],
      large: [180, 12, 110],
    }[look]
    expect((await controls(lookPage)).sort()).toEqual([
      ...looks,
      `radio Light: ${mode === 'light'}`,
      `radio Dark: ${mode === 'dark'}`,
      'radio Same as device: false',
      'combobox Language: Same as Chrome',
      `slider Main colour: ${hues[0]}`,
      `slider Button colour: ${hues[1]}`,
      `slider Colour strength: ${hues[2]}`,
      'switch Show all codes: false',
    ].sort())
    expect(await lookPage.eval(() => document.querySelector('[aria-valuetext]')!.ariaValueText)).toBe(`${hues[2]} percent`)
    await lookPage.close()

    const filling = await settings('filling')
    expect(await controls(filling)).toEqual([
      'switch Offer to remember websites: true',
      'switch Fill from the right-click menu: false',
      'combobox Clear copied items after: 30 seconds',
    ])
    await tabTo(filling, 'Fill from the right-click menu')
    await filling.key(' ')
    await expect.poll(() => controls(filling)).toContain('switch Fill from the right-click menu: true')
    await tabTo(filling, 'Clear copied items after')
    await filling.key('Enter')
    await expect.poll(() => focused(filling)).toBe('30 seconds')
    await filling.key('End')
    await expect.poll(() => focused(filling)).toBe('Never')
    await filling.key('Enter')
    await expect.poll(() => controls(filling)).toContain('combobox Clear copied items after: Never')
    expect(await textOf(filling)).toContain('stay on the clipboard until something else is copied')
    await filling.close()

    const advanced = await settings('advanced')
    expect(await controls(advanced)).toEqual([
      'combobox Delay before passkey buttons work: 0.5 seconds',
      'combobox Hide shown passwords after: 30 seconds',
      'combobox Remind me of my master password: Every 7 days',
    ])
    expect(await textOf(advanced)).toContain('doesn’t answer by accident')
    await tabTo(advanced, 'Delay before passkey buttons work')
    await advanced.key('Enter')
    await expect.poll(() => focused(advanced)).toBe('0.5 seconds')
    await advanced.key('Home')
    await expect.poll(() => focused(advanced)).toBe('No delay')
    await advanced.key('Enter')
    await expect.poll(() => controls(advanced)).toContain('combobox Delay before passkey buttons work: No delay')
    expect(await textOf(advanced)).toContain('A website could try to cause that')
    await tabTo(advanced, 'Remind me of my master password')
    await advanced.key('Enter')
    await expect.poll(() => focused(advanced)).toBe('Every 7 days')
    await advanced.key('End')
    await expect.poll(() => focused(advanced)).toBe('Never')
    await advanced.key('Enter')
    await expect.poll(() => textOf(advanced)).toContain('Keep your recovery kit safe')
    await advanced.close()

    const web = await settings('advanced', 'web')
    expect(await controls(web)).toEqual([
      'combobox Clear copied items after: 30 seconds',
      'combobox Hide shown passwords after: 30 seconds',
      'combobox Remind me of my master password: Every 7 days',
    ])
    expect(await textOf(web)).toContain('only while this tab is open')
    await web.close()

    const unlocking = await settings('unlocking')
    expect(await controls(unlocking)).toEqual([
      'combobox Ask for the master password again after: 30 minutes',
      'switch Unlock with biometrics/passkey: false',
      'switch Lock when the computer locks: true',
      'switch Show the vault name while locked: false',
    ])
    await press(unlocking, 'Lock all vaults now')
    await expect.poll(() => done(unlocking)).toBe('lock all')
    await unlocking.close()
  })

  it('that weaken a vault need it to be open', async () => {
    const unlocking = await settings('unlocking', 'locked')
    expect(await textOf(unlocking)).toContain('Personal is locked')
    expect((await controls(unlocking)).every(control => control.endsWith(', disabled'))).toBe(true)
    await unlocking.close()
    const filling = await settings('filling', 'locked')
    expect(await controls(filling)).toContain('combobox Clear copied items after: 30 seconds, disabled')
    await filling.close()
    const advanced = await settings('advanced', 'locked')
    expect(await controls(advanced)).toEqual([
      'combobox Delay before passkey buttons work: 0.5 seconds, disabled',
      'combobox Hide shown passwords after: 30 seconds, disabled',
      'combobox Remind me of my master password: Every 7 days, disabled',
    ])
    await advanced.close()
    const looks = await settings('look', 'locked')
    expect(await controls(looks)).toContain('switch Show all codes: false, disabled')
    await looks.close()
  })

  it('show one page after the other', async () => {
    const page = await settings('look')
    expect(await nameOfFocus(page)).toBe('Look')
    for (const name of [
      'Filling',
      'Manage vaults',
      'Advanced',
      'Unlocking',
      'Backup and recovery',
      'Import and export',
    ]) {
      await page.eval((name) => {
        Array.from(document.querySelectorAll<HTMLElement>('nav button')).find(button => button.textContent.trim() === name)!.click()
      }, name)
      expect(await page.eval(() => document.querySelector('h2')!.textContent.trim())).toBe(name)
      expect(await page.eval(() => document.querySelector('[aria-current=page]')!.textContent.trim())).toBe(name)
    }
    await page.close()
    const none = await settings('look', 'noVault')
    expect(await none.eval(() => document.querySelectorAll('nav button').length)).toBe(4)
    await none.close()
  })

  /** Of each look in the choice: its font, the size of a code, the corners, and its colours. */
  function previews(page: Page) {
    return page.eval(() => Array.from(document.querySelectorAll<HTMLElement>('main [data-look]'), (element) => {
      const style = getComputedStyle(element)
      const code = getComputedStyle(element.querySelector('.text-code')!)
      return {
        look: element.dataset.look,
        font: style.fontFamily.split(',')[0]!.replaceAll('"', ''),
        text: style.fontSize,
        code: code.fontSize,
        corners: style.borderRadius,
        colours: [style.backgroundColor, code.color],
      }
    }))
  }
  const looks = {
    calm: {
      font: 'IBM Plex Sans',
      text: '15px',
      code: '22px',
      corners: '14px',
    },
    compact: {
      font: 'Roboto Condensed',
      text: '14px',
      code: '16px',
      corners: '4px',
    },
    large: {
      font: 'Manrope',
      text: '17px',
      code: '34px',
      corners: '10px',
    },
  }

  it('show every look in itself, inside of each other one', async () => {
    const page = await settings('look')
    const check = async (themeOf: (look: Look) => typeof builtInThemes.calm) => {
      const found = await previews(page)
      expect(found.map(({ look }) => look)).toEqual(['calm', 'compact', 'large'])
      for (const { look, colours, ...rest } of found) {
        const { background, text } = themeOf(look as Look)[mode]
        expect(rest).toEqual(looks[look as Look])
        expect(await asDrawn(page, colours)).toEqual([background, text])
      }
    }
    await check(look => builtInThemes[look])

    // With the controls, all three have the new colours, and so does the page.
    await tabTo(page, 'Main colour')
    await page.key('Home')
    const accent = { calm: 85, compact: 12, large: 12 }[look]
    const strength = { calm: 1, compact: 0.4, large: 1.1 }[look]
    await check(other => tintedTheme(other, { ground: 0, accent }, strength))
    const body = () => page.eval(() => getComputedStyle(document.body).backgroundColor)
    expect(await asDrawn(page, [await body()])).toEqual([tintedTheme(look, { ground: 0, accent }, strength)[mode].background])
    await press(page, 'Original colours')
    await check(look => builtInThemes[look])
    await page.close()
  })

  it('open a theme file', async () => {
    const theme = {
      ...builtInThemes.large,
      name: 'Forest',
      light: builtInThemes.compact.light,
      dark: builtInThemes.compact.dark,
    }
    const page = await settings('look', '', {
      file: writeTheme(theme),
    })
    await press(page, 'Open a theme')
    await expect.poll(() => textOf(page)).toContain('They come from the theme file “Forest”.')
    expect(await page.eval(() => document.documentElement.dataset.look)).toBe('large')
    const [background] = await asDrawn(page, [await page.eval(() => getComputedStyle(document.body).backgroundColor)])
    expect(background).toBe(theme[mode].background)

    // Another look has its own colours, and the file waits.
    await choose(page, 'Calm', 'Layout')
    await expect.poll(() => page.eval(() => document.documentElement.dataset.look)).toBe('calm')
    expect(await textOf(page)).not.toContain('Forest')
    expect(await buttons(page)).not.toContain('Original colours')
    await choose(page, 'Large', 'Layout')
    await expect.poll(() => textOf(page)).toContain('They come from the theme file “Forest”.')
    expect(await buttons(page)).toContain('Original colours')
    await page.close()
  })

  it.each([
    ['<b>theme</b>', 'It is no theme, or it is damaged.'],
    [
      JSON.stringify({ ...builtInThemes.calm, '<img src=x>': 1 }),
      '<img src=x>',
    ],
    [
      JSON.stringify({
        ...builtInThemes.calm,
        dark: { ...builtInThemes.calm.dark, text: '#22324f' },
      }),
      'In its dark version, the text on the background is hard to read',
    ],
  ])('say why the theme file %s is refused', async (file, text) => {
    const page = await settings('look', '', { file })
    await press(page, 'Open a theme')
    await expect.poll(() => textOf(page)).toContain('The theme was not opened')
    expect(await textOf(page)).toContain(text)
    await expect.poll(() => heard(page)).toContain(text)
    expect(await page.eval(() => document.documentElement.dataset.look)).toBe(look)
    await page.close()
  })
})

it.each([
  ['CompareCopies', '', 'Save 1 change'],
  ['StoreProblem', 'missing', 'Use the second copy'],
  ['ChangeKit', '', 'Continue'],
  ['RemoveVault', '', 'Move to Removed vaults'],
])('has no way out of %s %s while it works', async (screen, state, start) => {
  const page = await open(screen, state)
  if (screen === 'CompareCopies')
    await choose(page, 'Mail')
  if (screen === 'ChangeKit')
    await choose(page, 'I just want another one')
  if (screen === 'RemoveVault') {
    await tabTo(page, 'Type Personal to confirm')
    await page.type('Personal')
  }
  // Showing a value and choosing change nothing in the vault.
  const harmless = /^(?:Show: |Bring back all|Choose all)/
  expect((await waysOutOf(page, start)).filter(name => !harmless.test(name))).toEqual([])
  await page.close()
})

const screens = [
  ['CompareCopies'],
  ['CompareCopies', 'newer'],
  ['OpenAsSeparate'],
  ['EarlierCopies'],
  ['StoreProblem', 'copyNewer'],
  ['StoreProblem', 'missing'],
  ['StoreProblem', 'stillNoDatabaseLost'],
  ['RecoverVault'],
  ['RecoverVault', 'strict'],
  ['SetPassword'],
  ['SetPassword', 'left'],
  ['ChangePassword'],
  ['ChangePassword', 'left'],
  ['ChangeKit'],
  ['ChangeKit', 'skipped'],
  ['CopyToNewVault'],
  ['CopyToNewVault', 'some'],
  ['CopyToNewVault', 'newer'],
  ['FreshKeys', 'half'],
  ['FreshKeys', 'left'],
  ['FreshList'],
  ['RemoveVault'],
  ['RemovedVaults'],
] as const

it('has room for everything in a narrow window with text of 24 px', async () => {
  for (const [screen, state] of screens) {
    const page = await open(screen, state)
    expect(await tooWide(page), `${screen} ${state}`).toEqual([])
    await page.close()
  }
  for (const section of [
    'look',
    'filling',
    'vaults',
    'unlocking',
    'backup',
    'moving',
  ]) {
    const page = await settings(section)
    expect(await tooWide(page), section).toEqual([])
    await page.close()
  }
})
