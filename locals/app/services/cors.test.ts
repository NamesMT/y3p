import type { Service } from '@local/sync-lab/services'
import { createHash } from 'node:crypto'
import { readFile } from 'node:fs/promises'
import { services, start } from '@local/sync-lab/services'
import { toUtf8 } from '@y3p/core'
import { afterAll, beforeAll, describe, expect, it } from 'vitest'
import { sign } from '../src/sync/sign'

// The rule that the guide tells people to paste, so that a browser lets the web app reach their bucket.

interface Rule {
  AllowedOrigins: string[]
  AllowedMethods: string[]
  AllowedHeaders: string[]
  ExposeHeaders: string[]
  MaxAgeSeconds: number
}

const ORIGIN = 'https://web.y3p.app'

async function ruleOfGuide(): Promise<Rule> {
  const guide = await readFile('../../apps/website/guide/web.md', 'utf8')
  const [rule] = JSON.parse(/```json\n(.*?)```/s.exec(guide)![1]!) as Rule[]
  return rule!
}

function xmlOf(rule: Rule) {
  return `<CORSConfiguration xmlns="http://s3.amazonaws.com/doc/2006-03-01/"><CORSRule>${[
    ...rule.AllowedOrigins.map(origin => `<AllowedOrigin>${origin}</AllowedOrigin>`),
    ...rule.AllowedMethods.map(method => `<AllowedMethod>${method}</AllowedMethod>`),
    ...rule.AllowedHeaders.map(header => `<AllowedHeader>${header}</AllowedHeader>`),
    ...rule.ExposeHeaders.map(header => `<ExposeHeader>${header}</ExposeHeader>`),
  ].join('')}<MaxAgeSeconds>${rule.MaxAgeSeconds}</MaxAgeSeconds></CORSRule></CORSConfiguration>`
}

const listOf = (header: string | null) => header?.toLowerCase().split(/, */) ?? []

describe.each(services)('%s', (name) => {
  let service: Service
  beforeAll(async () => {
    service = await start(name)
  })
  afterAll(() => service?.stop())

  async function ask(method: string, name: string, headers: Record<string, string> = {}, body = '') {
    const url = `${service.address}/${service.bucket}${name}`
    const bytes = toUtf8(body)
    const { host, ...signed } = await sign(service, method, url, headers, bytes)
    return await fetch(url, {
      method,
      headers: { ...signed, origin: ORIGIN },
      body: method === 'PUT'
        ? bytes
        : null,
    })
  }

  it('lets the web app send everything and read the tag', async () => {
    const rule = await ruleOfGuide()
    const xml = xmlOf(rule)
    const { status } = await ask('PUT', '?cors=', {
      'content-md5': createHash('md5').update(xml).digest('base64'),
    }, xml)
    expect(status).toBe(200)

    const url = `${service.address}/${service.bucket}/file`
    const preflight = (method: string) => fetch(url, {
      method: 'OPTIONS',
      headers: {
        'origin': ORIGIN,
        'access-control-request-method': method,
        'access-control-request-headers': rule.AllowedHeaders.join(','),
      },
    })
    for (const method of rule.AllowedMethods) {
      const { ok, headers } = await preflight(method)
      expect(ok).toBe(true)
      expect([ORIGIN, '*']).toContain(headers.get('access-control-allow-origin'))
      expect(listOf(headers.get('access-control-allow-methods'))).toContain(method.toLowerCase())
      expect(listOf(headers.get('access-control-allow-headers'))).toEqual(expect.arrayContaining(rule.AllowedHeaders))
    }

    expect((await ask('PUT', '/file', { 'content-type': 'application/octet-stream' }, 'x')).ok).toBe(true)
    const { ok, headers } = await ask('GET', '/file')
    expect(ok).toBe(true)
    expect(headers.get('etag')).toBeTruthy()
    expect([ORIGIN, '*']).toContain(headers.get('access-control-allow-origin'))
    expect(listOf(headers.get('access-control-expose-headers'))).toContain('etag')
  })
})
