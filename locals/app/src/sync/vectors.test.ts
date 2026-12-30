import type { S3Settings } from './s3'
import { readFileSync } from 'node:fs'
import { expect, it } from 'vitest'
import { deviceOf, fileName, isFolder, readAddress, vaultPrefix } from './names'
import { listAddress, objectAddress } from './s3'
import { sign } from './sign'

// `vectors/sync.json`: vectors/README.md explains it.

type Values = Record<string, unknown>
const file = new URL('../../../../vectors/sync.json', import.meta.url)
const { cases } = JSON.parse(readFileSync(file, 'utf8')) as { cases: { name: string, input: Values, expect: Values }[] }

async function run(input: Values): Promise<Values> {
  const text = (name: string): string => input[name] as string
  if ('method' in input) {
    const login = {
      region: text('region'),
      keyId: text('key_id'),
      secret: text('secret'),
    }
    const headers = Object.fromEntries((input.headers as string[]).map(line => line.split(': ')))
    const { authorization } = await sign(login, text('method'), text('url'), headers, Uint8Array.fromHex(text('body')), Number(input.time_ms))
    return { authorization, signature: authorization!.split('Signature=')[1] }
  }
  if ('bucket' in input) {
    const settings = {
      address: text('address'),
      bucket: text('bucket'),
      pathStyle: input.path_style,
      folder: text('folder'),
    } as S3Settings
    const prefix = vaultPrefix(settings.folder, text('vault_id'))
    return {
      url: 'device_id' in input
        ? objectAddress(settings, fileName(prefix, text('device_id')))
        : listAddress(settings, `${prefix}devices/`, '', text('continuation') ?? ''),
    }
  }
  if ('address' in input) {
    return {
      address: readAddress(text('address')),
    }
  }
  const prefix = vaultPrefix(text('folder'), text('vault_id'))
  if ('listed' in input) {
    return {
      device_id: deviceOf(prefix, text('listed')),
    }
  }
  return {
    object_key: isFolder(text('folder'))
      ? fileName(prefix, text('device_id'))
      : null,
  }
}

it.each(cases)('$name', async ({ input, expect: wanted }) => {
  // How a signature is made on the way helps only whoever looks for a mistake.
  const { canonical: _, to_sign: __, ...results } = wanted
  expect(await run(input)).toEqual(results)
})
