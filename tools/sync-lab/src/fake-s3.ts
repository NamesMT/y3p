import type { IncomingMessage, ServerResponse } from 'node:http'
import type { AddressInfo } from 'node:net'
import { Buffer } from 'node:buffer'
import { createHash } from 'node:crypto'
import { createServer } from 'node:http'

// The part of S3 that y3p uses, in memory, for one bucket. It does not check signatures: the vectors and the real
// services do. `lie` can answer in its place.

const tagOf = (bytes: Buffer): string => `"${createHash('md5').update(bytes).digest('hex')}"`

export interface FakeRequest {
  method: string
  /** Of the object, or empty for the bucket. */
  name: string
  query: URLSearchParams
  headers: IncomingMessage['headers']
  body: Buffer
}

export class FakeS3 {
  readonly objects = new Map<string, Buffer>()
  readonly requests: FakeRequest[] = []
  /** Whether it obeys `If-Match` and `If-None-Match`. */
  conditions = true
  /** Whether its list has the tags. */
  tags = true
  /** How many names are on one page. */
  page = 1000
  /** Answers instead of the storage, if it gives `true`. */
  lie: (request: FakeRequest, response: ServerResponse) => boolean | Promise<boolean> = () => false
  address = ''
  readonly #server = createServer((request, response) => {
    this.#answer(request, response).catch(() => response.destroy())
  })

  readonly bucket: string

  constructor(bucket = 'vaults') {
    this.bucket = bucket
  }

  static async start(bucket?: string): Promise<FakeS3> {
    const fake = new FakeS3(bucket)
    await new Promise<void>(resolve => fake.#server.listen(0, '127.0.0.1', resolve))
    fake.address = `http://127.0.0.1:${(fake.#server.address() as AddressInfo).port}`
    return fake
  }

  async stop(): Promise<void> {
    this.#server.closeAllConnections()
    await new Promise(resolve => this.#server.close(resolve))
  }

  async #answer(incoming: IncomingMessage, response: ServerResponse): Promise<void> {
    const url = new URL(incoming.url!, this.address)
    const chunks: Buffer[] = []
    for await (const chunk of incoming)
      chunks.push(chunk as Buffer)
    const [, bucket, ...parts] = url.pathname.split('/')
    const request: FakeRequest = {
      method: incoming.method!,
      name: decodeURIComponent(parts.join('/')),
      query: url.searchParams,
      headers: incoming.headers,
      body: Buffer.concat(chunks),
    }
    this.requests.push(request)
    if (await this.lie(request, response))
      return
    if (bucket !== this.bucket)
      return fail(response, 404, 'NoSuchBucket')
    if (!request.name)
      return this.#list(request, response)
    const { method, name, headers, body } = request
    const held = this.objects.get(name)
    if (method === 'PUT') {
      const { 'if-match': match, 'if-none-match': none } = headers
      if (this.conditions && match && !held)
        return fail(response, 404, 'NoSuchKey')
      if (this.conditions && ((match && tagOf(held!) !== match) || (none === '*' && held)))
        return fail(response, 412, 'PreconditionFailed')
      this.objects.set(name, body)
      response.writeHead(200, {
        etag: tagOf(body),
      }).end()
    }
    else if (method === 'DELETE') {
      this.objects.delete(name)
      response.writeHead(204).end()
    }
    else if (held) {
      response.writeHead(200, {
        etag: tagOf(held),
      }).end(held)
    }
    else {
      fail(response, 404, 'NoSuchKey')
    }
  }

  #list({ query }: FakeRequest, response: ServerResponse): void {
    const prefix = query.get('prefix') ?? ''
    const delimiter = query.get('delimiter')
    const after = query.get('continuation-token') ?? ''
    const names = [
      ...this.objects.keys(),
    ].filter(name => name.startsWith(prefix)).sort()
    const cut = (name: string): string => {
      const end = delimiter
        ? name.indexOf(delimiter, prefix.length)
        : -1
      return end < 0
        ? name
        : name.slice(0, end + 1)
    }
    const all = [
      ...new Set(names.map(cut)),
    ].filter(name => !after || name > after.slice('after '.length))
    const shown = all.slice(0, this.page)
    const isWhole = shown.length === all.length
    const rows = shown.map((name) => {
      const held = this.objects.get(name)
      return held
        ? `<Contents><Key>${encodeURIComponent(name)}</Key><LastModified>2026-12-28T00:00:00.000Z</LastModified>${this.tags
          ? `<ETag>${tagOf(held).replaceAll('"', '&quot;')}</ETag>`
          : ''}<Size>${held.length}</Size></Contents>`
        : `<CommonPrefixes><Prefix>${encodeURIComponent(name)}</Prefix></CommonPrefixes>`
    })
    xml(response, 200, `<ListBucketResult xmlns="http://s3.amazonaws.com/doc/2006-03-01/"><Name>${this.bucket}</Name><Prefix>${encodeURIComponent(prefix)}</Prefix><EncodingType>url</EncodingType><KeyCount>${shown.length}</KeyCount><IsTruncated>${!isWhole}</IsTruncated>${isWhole
      ? ''
      : `<NextContinuationToken>after ${shown.at(-1)}</NextContinuationToken>`}${rows.join('')}</ListBucketResult>`)
  }
}

export function xml(response: ServerResponse, status: number, text: string): void {
  response.writeHead(status, { 'content-type': 'application/xml' }).end(`<?xml version="1.0" encoding="UTF-8"?>\n${text}`)
}

export function fail(response: ServerResponse, status: number, code: string): void {
  xml(response, status, `<Error><Code>${code}</Code><Message>secret words of the storage</Message></Error>`)
}
