import { expect, it } from 'vitest'
import { deviceOf, exactly, fileName, GOOGLE, GRAPH, isFolder, isOwnFile, readAddress, vaultPrefix } from './names'

const VAULT = '000102030405060708090a0b0c0d0e0f'
const DEVICE = 'a1a2a3a4a5a6a7a8'

it('makes the names of the files, and knows only these', () => {
  const prefix = vaultPrefix('my/folder', VAULT)
  const name = `my/folder/${VAULT}/devices/${DEVICE}.y3p`
  expect(fileName(prefix, DEVICE)).toBe(name)
  expect(fileName(vaultPrefix('', VAULT), DEVICE)).toBe(`${VAULT}/devices/${DEVICE}.y3p`)
  expect(deviceOf(prefix, name)).toBe(DEVICE)
  for (const other of [
    name.toUpperCase(),
    `${name}.old`,
    name.replace('.y3p', '.txt'),
    name.replace('devices', 'objects'),
    name.replace('devices/', 'devices/x/'),
    name.replace(DEVICE, DEVICE.toUpperCase()),
    name.replace(DEVICE, '../../../../secrets'),
    `x${name}`,
    '',
  ])
    expect(deviceOf(prefix, other), other).toBe(null)
})

it('allows only plain folders', () => {
  for (const folder of [
    '',
    'a',
    'a/b-c_d.e',
    'x'.repeat(100),
  ])
    expect(isFolder(folder), folder).toBe(true)
  for (const folder of [
    '/',
    '/a',
    'a/',
    'a//b',
    '.',
    'a/../b',
    'a b',
    'é',
    'a%2Fb',
    'a?b',
    'x'.repeat(101),
    'a/'.repeat(300),
  ])
    expect(isFolder(folder), folder).toBe(false)
})

it('allows only addresses that are safe to send a login to', () => {
  for (const [typed, address] of [
    ['https://sync.example', 'https://sync.example'],
    [' https://Sync.Example/ ', 'https://sync.example'],
    ['https://example.org:8443/y3p/', 'https://example.org:8443/y3p'],
    ['http://localhost:8420', 'http://localhost:8420'],
    ['http://127.0.0.1:3900/', 'http://127.0.0.1:3900'],
  ])
    expect(readAddress(typed!), typed).toBe(address)
  for (const typed of [
    '',
    'sync.example',
    'http://sync.example',
    'http://localhost.example',
    'http://192.168.1.2',
    'http://[::1]:8420',
    'ftp://localhost',
    'https://me@sync.example',
    'https://me:word@sync.example',
    'https://sync.example/?a',
    'https://sync.example?',
    'https://sync.example/#a',
    'https://sync.example/a/../b',
    'https://sync.example/a//b',
    'https://sync.example/a b',
    'https://sync.example/%2e%2e/b',
    'https://sync.example\\@evil.example',

    'javascript:alert(1)',
  ])
    expect(readAddress(typed), typed).toBe(null)
})

it('refuses an address that Chrome would send in another way', () => {
  expect(exactly('https://a.example/b?c=%2F')).toBe('https://a.example/b?c=%2F')
  for (const url of [
    'https://a.example/b/../c',
    'https://a.example/b?c= ',
    'https://A.example/',
    'b',
  ])
    expect(() => exactly(url), url).toThrow('notStorage')
})

it('knows what can be a file in Google Drive', () => {
  const isOwn = (url: string) => isOwnFile(url, { type: 'googleDrive', address: GOOGLE }, VAULT, DEVICE)
  const files = `${GOOGLE}/upload/drive/v3/files`
  expect(isOwn(`${files}/1aB_-9?uploadType=media`)).toBe(true)
  for (const url of [
    `${files}?uploadType=media`,
    `${files}/?uploadType=media`,
    `${files}/1/permissions?uploadType=media`,
    `${files}/..?uploadType=media`,
    `${files}/1?uploadType=media&x=1`,
    `${files}/1?uploadType=media#`,
    `${files}/1?uploadType=media\n`,
    `${GOOGLE}.example.org/upload/drive/v3/files/1?uploadType=media`,
    `${GOOGLE}/drive/v3/files/1?uploadType=media`,
  ])
    expect(isOwn(url), url).toBe(false)
})

it('knows the one address of a file in OneDrive', () => {
  const isOwn = (url: string) => isOwnFile(url, { type: 'oneDrive', address: GRAPH }, VAULT, DEVICE)
  const file = `${GRAPH}/v1.0/me/drive/special/approot:/${VAULT}/${DEVICE}.y3p`
  expect(isOwn(`${file}:/content`)).toBe(true)
  for (const url of [
    file,
    `${file}:/content?a=1`,
    `${file}:/content#`,
    `${file}:/content\n`,
    `${file}:/createUploadSession`,
    `${file.replace(DEVICE, 'f'.repeat(16))}:/content`,
    `${file.replace(VAULT, 'f'.repeat(32))}:/content`,
    `${file.replace('graph', 'graph.x')}:/content`,
    `${GRAPH}/v1.0/me/drive/items/1/content`,
    `${GRAPH}/${VAULT}/devices/${DEVICE}.y3p`,
  ])
    expect(isOwn(url), url).toBe(false)
})
