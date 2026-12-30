import { toUtf8 } from '@y3p/core'

// AWS Signature Version 4, as S3 wants it: each part of the path is encoded once.

export interface Login {
  region: string
  keyId: string
  secret: string
}

/** Every byte but the few that never need it. `encodeURIComponent` leaves five more. */
export function encode(text: string): string {
  return encodeURIComponent(text).replace(/[!'()*]/g, char => `%${char.charCodeAt(0).toString(16).toUpperCase()}`)
}

/** Sorted, as it is signed and sent. */
export function queryOf(values: Record<string, string>): string {
  return Object.entries(values)
    .map(([name, value]) => [
      encode(name),
      encode(value),
    ] as const)
    .sort(([a], [b]) => a < b
      ? -1
      : 1)
    .map(pair => pair.join('='))
    .join('&')
}

export async function sha256(bytes: Uint8Array<ArrayBuffer>): Promise<Uint8Array<ArrayBuffer>> {
  return new Uint8Array(await crypto.subtle.digest('SHA-256', bytes))
}

async function hmac(key: Uint8Array<ArrayBuffer>, text: string): Promise<Uint8Array<ArrayBuffer>> {
  const algorithm = { name: 'HMAC', hash: 'SHA-256' }
  const imported = await crypto.subtle.importKey('raw', key, algorithm, false, ['sign'])
  return new Uint8Array(await crypto.subtle.sign(algorithm, imported, toUtf8(text)))
}

/**
 * The headers for this request, with the signature in one of them. `headers` are signed too, in lower case.
 * `url` is exactly as it is sent, with a query of `queryOf`.
 */
export async function sign(
  { region, keyId, secret }: Login,
  method: string,
  url: string,
  headers: Record<string, string>,
  body: Uint8Array<ArrayBuffer>,
  now = Date.now(),
): Promise<Record<string, string>> {
  const { host, pathname, search } = new URL(url)
  const time = new Date(now).toISOString().replace(/[:-]|\.\d+/g, '')
  const hash = (await sha256(body)).toHex()
  const sent = { ...headers, 'x-amz-content-sha256': hash, 'x-amz-date': time }
  const signed = Object.entries({ ...sent, host }).sort(([a], [b]) => a < b
    ? -1
    : 1)
  const names = signed.map(([name]) => name).join(';')
  const request = [
    method,
    pathname,
    search.slice(1),
    ...signed.map(([name, value]) => `${name}:${value.trim()}`),
    '',
    names,
    hash,
  ].join('\n')
  const scope = `${time.slice(0, 8)}/${region}/s3/aws4_request`
  const text = [
    'AWS4-HMAC-SHA256',
    time,
    scope,
    (await sha256(toUtf8(request))).toHex(),
  ].join('\n')
  let key = toUtf8(`AWS4${secret}`)
  for (const part of scope.split('/'))
    key = await hmac(key, part)
  const signature = (await hmac(key, text)).toHex()
  return {
    ...sent,
    authorization: `AWS4-HMAC-SHA256 Credential=${keyId}/${scope},SignedHeaders=${names},Signature=${signature}`,
  }
}
