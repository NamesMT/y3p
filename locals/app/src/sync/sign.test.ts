import { expect, it } from 'vitest'
import { encode, queryOf, sign } from './sign'

// The examples in the documentation of AWS: "Signature Calculations for the Authorization Header", single chunk.
const login = {
  region: 'us-east-1',
  keyId: 'AKIAIOSFODNN7EXAMPLE',
  secret: 'wJalrXUtnFEMI/K7MDENG/bPxRfiCYEXAMPLEKEY',
}
const NOW = Date.UTC(2013, 4, 24)
const BUCKET = 'https://examplebucket.s3.amazonaws.com/'

async function signature(url: string, headers: Record<string, string> = {}): Promise<string> {
  const { authorization } = await sign(login, 'GET', BUCKET + url, headers, new Uint8Array(), NOW)
  return authorization!.split('Signature=')[1]!
}

it('signs like the examples of AWS', async () => {
  expect(await signature('test.txt', { range: 'bytes=0-9' })).toBe('f0e8bdb87c964420e857bd35b5d6ed310bd44f0170aba48dd91039c6036bdb41')
  expect(await signature('?lifecycle=')).toBe('fea454ca298b7da1c68078a5d1bdbfbbe0d65c699e0f91ac7a200a0136783543')
  expect(await signature('?max-keys=2&prefix=J')).toBe('34b48302e7b5fa45bde8084f4b7868a86f0a534bc59db6670ed5711ef69dc6f7')
})

it('names what it signed', async () => {
  const headers = await sign(login, 'PUT', `${BUCKET}a`, { 'if-match': '"tag"' }, new Uint8Array(3), NOW)
  expect(Object.keys(headers).sort()).toEqual([
    'authorization',
    'if-match',
    'x-amz-content-sha256',
    'x-amz-date',
  ])
  expect(headers['x-amz-date']).toBe('20130524T000000Z')
  expect(headers.authorization).toContain('Credential=AKIAIOSFODNN7EXAMPLE/20130524/us-east-1/s3/aws4_request,SignedHeaders=host;if-match;x-amz-content-sha256;x-amz-date,')
  expect(JSON.stringify(headers)).not.toContain(login.secret)
})

it('encodes every byte that could be read in another way', () => {
  expect(encode('a/b c+d%e=f&g!\'()*~-_.é')).toBe('a%2Fb%20c%2Bd%25e%3Df%26g%21%27%28%29%2A~-_.%C3%A9')
  expect(queryOf({ 'prefix': 'x/', 'delimiter': '/', 'max-keys': '2' })).toBe('delimiter=%2F&max-keys=2&prefix=x%2F')
})
