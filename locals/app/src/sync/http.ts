import type { PreparedPut } from './storage'
import { MAX_FILE, StorageError } from './storage'

// The only file that talks to a network, beside the upload of the background worker, which uses it too.

/** How long an answer can take to begin, and then to go on. */
export const IDLE = 30_000
/** For the whole request, so that nobody can hold the lock of the uploads for ever. Nobody says how far a file that is sent is. */
export const LONGEST = 300_000

let mayReach = async (): Promise<boolean> => true

/**
 * Asked before every request. In Firefox, the user can take back at any moment that data may leave the browser, and
 * Firefox itself then still lets it out. Only a page or the background knows it: a worker asks its page.
 */
export function checkFirst(how: () => Promise<boolean>): void {
  mayReach = how
}

export async function checkReach(): Promise<void> {
  if (!await mayReach())
    throw new StorageError('permission')
}

export interface Request {
  method: 'GET' | 'POST' | 'PUT' | 'PATCH' | 'DELETE'
  url: string
  headers?: Record<string, string>
  body?: string | Uint8Array<ArrayBuffer>
  /** The most bytes of the answer that are read. More are left out. */
  most: number
  /** For the answer to begin. */
  waitMs?: number
  signal?: AbortSignal
}

export interface Answer {
  status: number
  headers: Headers
  bytes: Uint8Array<ArrayBuffer>
}

export async function send({ method, url, headers, body, most, waitMs = body instanceof Uint8Array
  ? LONGEST
  : IDLE, signal }: Request): Promise<Answer> {
  await checkReach()
  const stop = new AbortController()
  let timer = setTimeout(() => stop.abort(), waitMs)
  const end = setTimeout(() => stop.abort(), LONGEST)
  try {
    const response = await fetch(url, {
      method,
      headers,
      body,
      signal: signal
        ? AbortSignal.any([signal, stop.signal])
        : stop.signal,
      // A redirect could lead the login or the file to somebody else.
      redirect: 'manual',
      credentials: 'omit',
      referrerPolicy: 'no-referrer',
      cache: 'no-store',
    })
    if (response.type === 'opaqueredirect' || (response.status >= 300 && response.status < 400))
      throw new StorageError('notStorage')
    const bytes = new Uint8Array(new ArrayBuffer(0, { maxByteLength: most }))
    for await (const chunk of response.body ?? []) {
      clearTimeout(timer)
      timer = setTimeout(() => stop.abort(), IDLE)
      const start = bytes.length
      const taken = chunk.subarray(0, most - start)
      bytes.buffer.resize(start + taken.length)
      bytes.set(taken, start)
      // Leaving the loop cancels the rest.
      if (bytes.length === most)
        break
    }
    return {
      status: response.status,
      headers: response.headers,
      bytes: bytes.slice(),
    }
  }
  catch (error) {
    if (error instanceof StorageError)
      throw error
    // Whoever stopped it knows why.
    signal?.throwIfAborted()
    throw new StorageError(stop.signal.aborted
      ? 'slow'
      : 'offline')
  }
  finally {
    clearTimeout(timer)
    clearTimeout(end)
  }
}

/**
 * Reads a file at an address that the storage gave in an answer, and that is a login by itself. So ours never goes
 * along, and like everywhere, nobody is followed any further.
 */
export async function getGiven(address: string, most: number, signal?: AbortSignal): Promise<Answer> {
  const url = URL.parse(address)
  if (url?.protocol !== 'https:' || url.username || url.password)
    throw new StorageError('notStorage')
  return await send({
    method: 'GET',
    url: url.href,
    most,
    signal,
  })
}

/** Sends a file with a request that was prepared before. Gives the answer as it is. */
export function sendPut({ method = 'PUT', url, headers }: PreparedPut, bytes: Uint8Array<ArrayBuffer>, signal?: AbortSignal, waitMs?: number): Promise<Answer> {
  if (bytes.length > MAX_FILE)
    throw new StorageError('tooLarge')
  return send({
    method,
    url,
    headers,
    body: bytes,
    most: 64 * 1024,
    signal,
    waitMs,
  })
}

/** From `Retry-After`, which can also be a date. At most an hour. */
export function waitOf({ headers }: Answer): number {
  const text = headers.get('retry-after') ?? ''
  const ms = /^\d+$/.test(text)
    ? Number(text) * 1000
    : Date.parse(text) - Date.now()
  return Math.min(Math.max(ms || 0, 0), 3_600_000)
}

/** The clock of the storage. */
export const timeOf = ({ headers }: Answer): number | null => Date.parse(headers.get('date') ?? '') || null

/** `null` if it is not UTF-8. */
export function textOf(bytes: Uint8Array): string | null {
  try {
    return new TextDecoder('utf-8', { fatal: true }).decode(bytes)
  }
  catch {
    return null
  }
}

export const sumOf = async (bytes: Uint8Array<ArrayBuffer>): Promise<string> => new Uint8Array(await crypto.subtle.digest('SHA-256', bytes)).toHex()

export type Json = Record<string, unknown>

export const isObject = (value: unknown): value is Json => typeof value === 'object' && value !== null && !Array.isArray(value)

/** `null` if it is no JSON object. */
export function jsonOf({ bytes }: Pick<Answer, 'bytes'>): Json | null {
  try {
    const value: unknown = JSON.parse(textOf(bytes) ?? '')
    return isObject(value)
      ? value
      : null
  }
  catch {
    return null
  }
}
