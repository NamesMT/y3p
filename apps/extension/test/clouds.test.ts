import type { Browser, Page } from '@local/browser-tests'
import type { OwnServer } from '@local/sync-lab/services'
import { certificate, launch } from '@local/browser-tests'
import { FakeDrive } from '@local/sync-lab/fake-drive'
import { FakeOneDrive } from '@local/sync-lab/fake-onedrive'
import { startServer } from '@local/sync-lab/services'
import { afterAll, beforeAll, describe, expect, it } from 'vitest'
import { fill, goToSettings, hasTitle, isOwner, nav, press, shows, text } from './daily-help'
import { add, create, openApp, openPopup, PASSWORD } from './vault-help'

// Sync through Google Drive and OneDrive, as people see it at three computers. For these browsers, Google and Microsoft
// are small ones of ours. All of them have the test build: only that one always has a client id.

const NAME = 'ana@mail.example'
const FOLDER = /^[\da-f]{32}$/

const services = [
  {
    name: 'Google Drive',
    owner: 'Google',
    scope: 'https://www.googleapis.com/auth/drive.file',
    says: 'It can use only the files that it made itself',
    async start() {
      const fake = await FakeDrive.start(certificate())
      const files = () => [
        ...fake.files.values(),
      ]
      const { account } = fake
      return {
        fake,
        files,
        isWrite: ({ method }: { method: string }) => method === 'PATCH',
        other: () => fake.account = { permissionId: '99', emailAddress: 'other@mail.example' },
        same: () => fake.account = account,
        hide() {
          const folder = files().find(({ name }) => FOLDER.test(name))!
          folder.trashed = true
          return () => folder.trashed = false
        },
      }
    },
  },
  {
    name: 'OneDrive',
    owner: 'Microsoft',
    scope: 'openid profile Files.ReadWrite.AppFolder',
    says: 'It can use only this one folder',
    async start() {
      const fake = await FakeOneDrive.start(certificate())
      const files = () => [
        ...fake.items.values(),
      ].filter(({ parent }) => parent)
      const { account } = fake
      return {
        fake,
        files,
        isWrite: ({ method, path }: { method: string, path: string }) => method === 'PUT' && path.includes('approot'),
        other: () => fake.account = { ...account, oid: '99' },
        same: () => fake.account = account,
        hide() {
          const folder = files().find(({ name }) => FOLDER.test(name))!
          const { name } = folder
          folder.name = 'gone'
          return () => folder.name = name
        },
      }
    },
  },
]

describe.each(services)('$name', ({ name, owner, scope, says, start: startFake }) => {
  let cloud: Awaited<ReturnType<typeof startFake>>
  let server: OwnServer
  let first: Browser
  let second: Browser
  let third: Browser | undefined
  let app: Page
  let laptop: Page
  let desktop: Page
  let kitCode: string

  function start() {
    return launch({
      extension: 'test',
      chrome: 'current',
      hosts: ['http://127.0.0.1/*'],
      permissions: ['identity'],
      args: cloud.fake.args,
    })
  }
  beforeAll(async () => {
    [cloud, server] = [await startFake(), await startServer()];
    [first, second] = await Promise.all([
      start(),
      start(),
    ])
    app = await openApp(first)
    await create(app, 'Home')
    await add(app, 1, 'GitHub')
    kitCode = await app.eval(async (password) => {
      const { kit } = await vaults.run(1, 'newKit', {
        password: modules.toUtf8(password),
      }, 'normal')
      await vaults.run(1, 'confirmKit', kit.id)
      return kit.code
    }, PASSWORD)
    // As in `sync-screens.test.ts`: nobody can answer Chrome here.
    for (const page of [app, await openApp(second)])
      await page.eval(() => void navigator.locks.request('permissions', { mode: 'shared' }, () => new Promise(() => {})))
    laptop = await first.page('vault.html#1')
  }, 600_000)
  afterAll(async () => {
    await Promise.all([
      first?.close(),
      second?.close(),
      third?.close(),
      cloud?.fake.stop(),
      server?.stop(),
    ])
  })

  const files = () => cloud.files().filter(({ name }) => name.endsWith('.y3p'))
  const writes = () => cloud.fake.requests.filter(cloud.isWrite).length

  it('asks nobody before the user has read what they see', async () => {
    await shows(laptop, 'GitHub')
    await goToSettings(laptop, 'Sync')
    await press(laptop, 'Set up sync')
    await isOwner(laptop)
    await hasTitle(laptop, 'Sync this vault')
    await press(laptop, name)
    await press(laptop, 'Continue')
    await hasTitle(laptop, `Connect ${name}`)
    await shows(laptop, says)
    expect(cloud.fake.visits).toEqual([])
  })

  it('changes nothing if the user does not sign in, or leaves the box empty', async () => {
    cloud.fake.person = 'refuses'
    await press(laptop, `Connect ${name}`)
    await shows(laptop, 'You are not signed in')
    cloud.fake.person = 'leavesBoxEmpty'
    await press(laptop, `Connect ${name}`)
    await shows(laptop, `${owner} doesn’t let y3p use its files`)
    expect(cloud.files()).toEqual([])
  })

  it('connects, and says to which account', async () => {
    cloud.fake.person = 'signsIn'
    await press(laptop, `Connect ${name}`)
    await hasTitle(laptop, 'Connected')
    expect(files()).toHaveLength(1)
    const visit = cloud.fake.visits.at(-1)!.searchParams
    expect(visit.get('scope')).toBe(scope)
    expect(visit.get('redirect_uri')).toBe('https://jdinbnhdmjdijmhglhphihcplkpapakl.chromiumapp.org/')
    await press(laptop, 'Done')
    await shows(laptop, NAME)
    await shows(laptop, 'Synced')
  })

  it('joins on another computer, only with the same account', async () => {
    await press(laptop, 'Add a device')
    await isOwner(laptop)
    await shows(laptop, `The other device then signs in to the same ${owner} account.`)
    const { code, password } = await laptop.eval(() => ({
      code: document.querySelector('textarea')!.value,
      password: document.querySelector('main ol li:nth-child(2) p')!.textContent.trim(),
    }))
    await press(laptop, 'Done')
    desktop = await second.page('vault.html')
    await press(desktop, 'Join a synced vault')
    await fill(desktop, 'Pairing code', code)
    await fill(desktop, 'Pairing password', password)
    await press(desktop, 'Continue')
    await hasTitle(desktop, 'Joining this vault')
    await shows(desktop, NAME)
    await fill(desktop, 'Master password', PASSWORD)
    await fill(desktop, 'Name of this device', 'Desktop')
    cloud.other()
    await press(desktop, 'Join')
    await shows(desktop, `This is another ${owner} account`)
    expect(files()).toHaveLength(1)
    cloud.same()
    await press(desktop, 'Join')
    await shows(desktop, 'GitHub')
    await shows(desktop, 'Synced')
    expect(files()).toHaveLength(2)
  })

  it('uploads an edit from the popup, which closes at once', async () => {
    const popup = await openPopup(second)
    await popup.eval(() => vaults.syncNow(1))
    const before = writes()
    await popup.eval(() => {
      chrome.storage.session.onChanged.addListener(({ 'sync-1': change }) => {
        if ((change?.newValue as { state: { type: string } } | undefined)?.state.type === 'uploading')
          window.close()
      })
    })
    await add(popup, 1, 'From the popup')
    await popup.closed()
    await expect.poll(writes, { timeout: 30_000 }).toBeGreaterThan(before)
    await nav(laptop, 'Codes')
    await goToSettings(laptop, 'Sync')
    await press(laptop, 'Sync now')
    await nav(laptop, 'Codes')
    await shows(laptop, 'From the popup')
  })

  it('goes on by itself when a login has ended', async () => {
    // The popup opened over another page.
    await desktop.send('Page.bringToFront')
    cloud.fake.endLogins()
    await goToSettings(desktop, 'Sync')
    await press(desktop, 'Sync now')
    await shows(desktop, 'Synced')
    expect(cloud.fake.visits.at(-1)!.searchParams.get('prompt')).toBe('none')
    expect(cloud.fake.visits.at(-1)!.searchParams.get('login_hint')).toBe(NAME)
  })

  it('waits for the user if they want to ask, and opens no window by itself', async () => {
    cloud.fake.person = 'asks'
    cloud.fake.endLogins()
    await press(desktop, 'Sync now')
    await shows(desktop, `Sign in to ${owner} again`)
    expect(cloud.fake.visits.at(-1)!.searchParams.get('prompt')).toBe('none')
    await press(desktop, 'Sign in')
    await shows(desktop, 'State')
    await expect.poll(() => text(desktop)).not.toContain(`Sign in to ${owner} again`)
    await shows(desktop, 'Synced')
    cloud.fake.person = 'signsIn'
  })

  it('joins with only the kit', async () => {
    third = await start()
    const tablet = await third.page('vault.html')
    await press(tablet, 'Join a synced vault')
    await press(tablet, 'With the recovery kit')
    await press(tablet, 'Continue')
    await press(tablet, `In ${name}`)
    await press(tablet, 'Continue')
    await hasTitle(tablet, 'Joining this vault')
    await shows(tablet, NAME)
    await fill(tablet, 'Kit code', kitCode)
    await fill(tablet, 'Name of this device', 'Tablet')
    await press(tablet, 'Join')
    await shows(tablet, 'From the popup')
    await third.close()
    third = undefined
  })

  it('says that the folder is gone, and keeps the vault', async () => {
    const show = cloud.hide()
    await press(desktop, 'Sync now')
    await shows(desktop, 'The vault is not there any more')
    await shows(desktop, `in the trash of ${name}`)
    show()
    await press(desktop, 'Try again')
    await shows(desktop, 'Synced')
  })

  it('can stop although they let nobody in', async () => {
    cloud.fake.person = 'asks'
    cloud.fake.endLogins()
    await press(desktop, 'Stop syncing')
    await hasTitle(desktop, 'Stop syncing')
    await press(desktop, 'Stop syncing')
    await shows(desktop, 'Set up sync')
  })

  it('moves away to a server, and says so if it can’t read the old place before', async () => {
    await goToSettings(laptop, 'Sync')
    await press(laptop, 'Move or change access')
    await isOwner(laptop)
    await shows(laptop, `Home is at ${name} (${NAME}) now.`)
    await press(laptop, 'Continue')
    await hasTitle(laptop, 'Where to move')
    await press(laptop, 'A y3p server')
    await press(laptop, 'Continue')
    await fill(laptop, 'Address of the server', server.address)
    await fill(laptop, 'Invite', await server.invite())
    await press(laptop, 'Move')
    await shows(laptop, 'The place where the vault is now doesn’t answer')
    cloud.fake.person = 'signsIn'
    await press(laptop, 'Move')
    await hasTitle(laptop, 'Bring your other devices along')
    await press(laptop, 'Done')
    await shows(laptop, `moved here from ${name}.`)
  })
})
