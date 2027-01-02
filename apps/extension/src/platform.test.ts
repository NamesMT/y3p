import { afterEach, beforeEach, expect, it, vi } from 'vitest'

vi.mock('./workers', () => ({
  startWorker: () => {},
}))
const flow = vi.fn<() => Promise<string | undefined>>()

let platform: typeof import('./platform')['platform']
beforeEach(async () => {
  vi.stubGlobal('chrome', {
    storage: {},
    identity: { launchWebAuthFlow: flow },
  })
  ;({ platform } = await import('./platform'))
})
afterEach(() => vi.unstubAllGlobals())

it('tells a page that was not loaded from a user who has to do something', async () => {
  const visit = () => platform.signIn.visit('https://accounts.example', 'hidden')
  flow.mockResolvedValueOnce('https://abc.chromiumapp.org/#state=1')
  expect(await visit()).toBe('https://abc.chromiumapp.org/#state=1')
  flow.mockRejectedValueOnce(new Error('User interaction required.'))
  expect(await visit()).toBeNull()
  flow.mockRejectedValueOnce(new Error('Authorization page could not be loaded.'))
  await expect(visit()).rejects.toThrow()
  // Without the permission
  vi.stubGlobal('chrome', {})
  expect(platform.signIn.returnAddress('googleDrive')).toBe('')
  expect(await visit()).toBeNull()
})
