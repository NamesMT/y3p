import type { CloudType, StorageType } from '@local/ui'
import { StorageError } from './storage'

// Names and addresses: `spec/sync.md`, sections 1 and 2.

/** Of Google Drive, for its requests and as the address of a vault there. */
export const GOOGLE = 'https://www.googleapis.com'
/** The same of OneDrive. */
export const GRAPH = 'https://graph.microsoft.com'
export const CLOUD_ADDRESS: Record<CloudType, string> = { googleDrive: GOOGLE, oneDrive: GRAPH }
export const isCloud = (address: string): boolean => address === GOOGLE || address === GRAPH
/** The logins there, in `platform.session` */
export const LOGINS = 'cloud-logins'
/** The folder of y3p in OneDrive, whatever its name is, and wherever the user moves it. */
export const ONEDRIVE_ROOT = `${GRAPH}/v1.0/me/drive/special/approot`

const PART = /^[\w.-]{1,100}$/
const isPart = (part: string): boolean => PART.test(part) && part !== '.' && part !== '..'

/** Also the empty one. */
export function isFolder(folder: string): boolean {
  return !folder || (folder.length <= 500 && folder.split('/').every(isPart))
}

export const isVaultId = (id: string): boolean => /^[\da-f]{32}$/.test(id)
export const isDeviceId = (id: string): boolean => /^[\da-f]{16}$/.test(id)

export const oneDriveFolder = (vault: string): string => `${ONEDRIVE_ROOT}:/${vault}`
export const oneDriveFile = (vault: string, device: string): string => `${oneDriveFolder(vault)}/${device}.y3p`

/** Where everything of a vault is. */
export const vaultPrefix = (folder: string, vault: string): string => `${folder && `${folder}/`}${vault}/`
export const fileName = (prefix: string, device: string): string => `${prefix}devices/${device}.y3p`

/** The device, if this is exactly the name of its file in a folder. */
export function deviceIn(name: string): string | null {
  const device = name.slice(0, -'.y3p'.length)
  return isDeviceId(device) && name === `${device}.y3p`
    ? device
    : null
}
/** The same with the whole name of an object. */
export function deviceOf(prefix: string, name: string): string | null {
  const folder = `${prefix}devices/`
  return name.startsWith(folder)
    ? deviceIn(name.slice(folder.length))
    : null
}

const LOCAL = ['localhost', '127.0.0.1']

/** The address of a service as it is used, without `/` at the end. `null` if it is not allowed. */
export function readAddress(text: string): string | null {
  const url = URL.parse(text.trim())
  if (!url || !(url.protocol === 'https:' || (url.protocol === 'http:' && LOCAL.includes(url.hostname))))
    return null
  // `URL` hides an empty query, and takes `..` out of a path, also as `%2e`.
  if (url.username || url.password || /[?#@\\%\s]/.test(text.trim()) || /\/\.{1,2}(?:\/|$)/.test(text.trim()))
    return null
  const path = url.pathname.replace(/\/$/, '')
  return !path || path.slice(1).split('/').every(isPart)
    ? url.origin + path
    : null
}

/** Whether this is where the storage keeps the file of this device. `address` is that of the saved row: see `syncOf`. */
export function isOwnFile(url: string, { type, address }: { type: StorageType, address: string }, vault: string, device: string): boolean {
  if (type === 'server')
    return url === `${address}/v1/vaults/${vault}/files/${device}`
  // Drive names a file by an id that says nothing, and the login reaches only files of y3p.
  if (type === 'googleDrive')
    return url.startsWith(`${GOOGLE}/upload/drive/v3/files/`) && /^[\w-]+\?uploadType=media$/.test(url.slice(`${GOOGLE}/upload/drive/v3/files/`.length))
  if (type === 'oneDrive')
    return url === `${oneDriveFile(vault, device)}:/content`
  const end = `/${fileName(vaultPrefix('', vault), device)}`
  // The login has the name of the folder.
  return url.startsWith(`${address}/`) && url.endsWith(end) && isFolder(url.slice(address.length + 1, -end.length))
}

/** Only what Chrome sends in exactly this way: otherwise a signature is wrong, or the place is another one. */
export function exactly(url: string): string {
  if (URL.parse(url)?.href !== url)
    throw new StorageError('notStorage')
  return url
}
