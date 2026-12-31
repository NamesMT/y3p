import { isCloud } from '@local/app/sync/names'

// The host of the user's storage. Chrome gives a host, not a path or a port. Google and Microsoft let every extension ask them, so
// there y3p needs only `identity`, to sign in. Chrome gives that without a question.

// Firefox knows `identity` only as a permission from the start. It has another question instead: whether data may leave the browser,
// for every storage. Mozilla also counts an encrypted vault that goes to the user's own server.

interface Wanted extends chrome.permissions.Permissions {
  /** Only in Firefox: Chrome refuses the name. */
  data_collection?: string[]
}

const SIGN_IN: Wanted = {
  permissions: ['identity'],
}
/** Those of the manifest. */
const SENDING: Wanted = {
  data_collection: ['authenticationInfo', 'personallyIdentifyingInfo'],
}
/** For the first storage, and given back after the last. */
function once(address: string): Wanted {
  return import.meta.env.FIREFOX
    ? SENDING
    : isCloud(address)
      ? SIGN_IN
      : {}
}

/** It gives a host, not a port or a path. */
export function permissionFor(url: string): string {
  const { protocol, hostname } = new URL(url)
  return `${protocol}//${hostname}/*`
}

function wanted(address: string): Wanted {
  return {
    ...once(address),
    ...(!isCloud(address) && {
      origins: [
        permissionFor(address),
      ],
    }),
  }
}

export async function hasPermission(address: string): Promise<boolean> {
  return chrome.permissions.contains(wanted(address))
}

/** Only for Firefox: the user can take it back in `about:addons`, also one kind alone. */
export async function maySend(): Promise<boolean> {
  return chrome.permissions.contains(SENDING)
}

export async function askPermission(address: string): Promise<boolean> {
  return chrome.permissions.request(wanted(address))
}

/** Gives back everything but what is still used. */
export async function keepPermissions(addresses: string[]): Promise<void> {
  const used = new Set(addresses.filter(address => !isCloud(address)).map(permissionFor))
  const { origins = [], data_collection: data = [] }: Wanted = await chrome.permissions.getAll()
  const unused = origins.filter(origin => !used.has(origin))
  if (unused.length)
    await chrome.permissions.remove({ origins: unused })
  // What they allow, only the user takes back: it counts for all their devices.
  if (import.meta.env.FIREFOX) {
    // One of them can be left alone.
    const left = SENDING.data_collection!.filter(kind => data.includes(kind))
    if (!addresses.length && left.length)
      await chrome.permissions.remove({ data_collection: left } as Wanted)
  }
  else if (!addresses.some(isCloud) && await chrome.permissions.contains(SIGN_IN)) {
    await chrome.permissions.remove(SIGN_IN)
  }
}
