import type { Server, ServerResponse } from 'node:http'
import type { AddressInfo } from 'node:net'
import { createServer } from 'node:http'
import { afterEach, beforeEach, expect, it, vi } from 'vitest'
import { checkFirst, IDLE, LONGEST, send, waitOf } from './http'

let server: Server
let url: string
let answer: (response: ServerResponse) => void
beforeEach(async () => {
  server = createServer((_, response) => answer(response))
  await new Promise<void>(resolve => server.listen(0, '127.0.0.1', resolve))
  url = `http://127.0.0.1:${(server.address() as AddressInfo).port}/`
})
afterEach(async () => {
  vi.useRealTimers()
  vi.restoreAllMocks()
  server.closeAllConnections()
  await new Promise(resolve => server.close(resolve))
})

const ask = () => send({ method: 'GET', url, most: 1_000_000 }).then(({ bytes }) => bytes.length, ({ message }) => message as string)

const wait = globalThis.setTimeout
const STEP = 5000

/** Goes on with the clock while the answer comes, and gives how long it took to end. */
async function ends(asked: Promise<unknown>): Promise<number> {
  const over = asked.then(() => true)
  for (let passed = 0; passed < 2 * LONGEST; passed += STEP) {
    // The bytes on their way need real time.
    if (await Promise.race([
      over,
      new Promise<boolean>(resolve => wait(resolve, 20, false)),
    ])) {
      return passed
    }
    await vi.advanceTimersByTimeAsync(STEP)
  }
  throw new Error('It never ended')
}

it('ends a request that nobody answers', async () => {
  vi.useFakeTimers({
    toFake: ['setTimeout', 'clearTimeout'],
  })
  answer = () => {}
  const asked = ask()
  const took = await ends(asked)
  expect(await asked).toBe('slow')
  expect(took).toBeGreaterThanOrEqual(IDLE)
  expect(took).toBeLessThan(IDLE + 2 * STEP)
})

it('ends an answer that stops, and one that never ends', async () => {
  vi.useFakeTimers({
    toFake: ['setTimeout', 'clearTimeout'],
  })
  answer = response => void response.writeHead(200).write('x')
  let asked = ask()
  expect(await ends(asked)).toBeLessThan(IDLE + 2 * STEP)
  expect(await asked).toBe('slow')

  answer = (response) => {
    response.writeHead(200)
    const drip = () => {
      response.write('x')
      setTimeout(drip, IDLE - STEP)
    }
    drip()
  }
  asked = ask()
  const took = await ends(asked)
  expect(await asked).toBe('slow')
  expect(took).toBeGreaterThanOrEqual(LONGEST - STEP)
  expect(took).toBeLessThan(LONGEST + 2 * STEP)
})

it('sends nothing that Chrome knows of the user, and follows nobody', async () => {
  const asked = vi.spyOn(globalThis, 'fetch')
  answer = response => response.end('four')
  expect(await ask()).toBe(4)
  expect(asked.mock.calls[0]![1]).toMatchObject({
    credentials: 'omit',
    redirect: 'manual',
    referrerPolicy: 'no-referrer',
    cache: 'no-store',
  })
})

it('sends nothing once the user took back that data may leave the browser', async () => {
  const asked = vi.spyOn(globalThis, 'fetch')
  answer = response => response.end('four')
  let isAllowed = false
  checkFirst(async () => isAllowed)
  try {
    expect(await ask()).toBe('permission')
    expect(asked).not.toHaveBeenCalled()
    isAllowed = true
    expect(await ask()).toBe(4)
  }
  finally {
    checkFirst(async () => true)
  }
})

it('waits as long as it is asked to, but at most an hour', () => {
  const waits = (value?: string) => waitOf({
    status: 429,
    headers: new Headers(value === undefined
      ? {}
      : { 'retry-after': value }),
    bytes: new Uint8Array(),
  })
  expect(['7', '999999', '-1', 'soon', undefined].map(waits)).toEqual([7000, 3_600_000, 0, 0, 0])
  const later = waits(new Date(Date.now() + 60_000).toUTCString())
  expect(later).toBeGreaterThan(50_000)
  expect(later).toBeLessThanOrEqual(60_000)
})
