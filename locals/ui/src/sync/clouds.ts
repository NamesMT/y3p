import type { StorageType } from '../model'

/** Storage where each device signs in by itself, and no code has a key. */
export type CloudType = Exclude<StorageType, 'server' | 's3'>

/** Its names, which are the same in every language */
export interface Cloud {
  name: string
  /** Whose account it is */
  owner: string
  /** Where the user takes back that y3p may use the files */
  access: string
  folder: string
}

export const CLOUDS: Record<CloudType, Cloud> = {
  googleDrive: {
    name: 'Google Drive',
    owner: 'Google',
    access: 'myaccount.google.com/connections',
    folder: 'y3p',
  },
  oneDrive: {
    name: 'OneDrive',
    owner: 'Microsoft',
    access: 'account.live.com/consent/Manage',
    folder: 'Apps/y3p',
  },
}

export function cloudOf(type: string): Cloud | null {
  return type in CLOUDS
    ? CLOUDS[type as CloudType]
    : null
}
