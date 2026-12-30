import { afterEach, expect, it, vi } from 'vitest'
import { signIn } from './sign-in'

const address = 'https://example.org/?state=first'

afterEach(() => {
  signIn.cancel?.()
  vi.unstubAllGlobals()
})

it('opens nothing silently and reports a blocked window only once', async () => {
  const open = vi.fn(() => null)
  vi.stubGlobal('window', { open })
  expect(await signIn.visit(address, false)).toBeNull()
  expect(open).not.toHaveBeenCalled()
  signIn.prepare!()
  expect(await signIn.visit(address, true)).toBeNull()
  expect(open).toHaveBeenCalledOnce()
  expect(signIn.cancel).toBeUndefined()
})

it('closes an unused window and does not reopen it after cancellation', async () => {
  const close = vi.fn()
  const open = vi.fn(() => ({ close }))
  vi.stubGlobal('window', { open })
  const release = signIn.prepare!()
  signIn.cancel!()
  expect(await signIn.visit(address, true)).toBeNull()
  release()
  expect(close).toHaveBeenCalledOnce()
  expect(open).toHaveBeenCalledOnce()
})

it('waits for its own state and acknowledges it before closing the channel', async () => {
  const replace = vi.fn()
  vi.stubGlobal('window', {
    open: () => ({
      location: { replace },
    }),
  })
  const channel = new BroadcastChannel('sign-in-first')
  try {
    const received = Promise.withResolvers<unknown>()
    channel.onmessage = event => received.resolve(event.data)
    signIn.prepare!()
    const result = signIn.visit(address, true)
    expect(replace).toHaveBeenCalledWith(address)
    channel.postMessage('https://app.example/signed-in.html#state=other')
    const back = 'https://app.example/signed-in.html#state=first'
    channel.postMessage(back)
    expect(await result).toBe(back)
    expect(await received.promise).toBe('received')
    expect(signIn.cancel).toBeUndefined()
  }
  finally {
    channel.close()
  }
})
