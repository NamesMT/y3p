import { isCloud } from '@local/app/sync/names'

// The host of the user's storage. Chrome gives a host, not a path or a port. Google and Microsoft let every extension ask them, so
// there y3p needs only `identity`, to sign in. Chrome gives that without a question.

const SIGN_IN: chrome.permissions.Permissions = {
  permissions: ['identity'],
}
/** Firefox knows it only as a permission from the start, which nobody can ask for or give back. */
const isAsked = !import.meta.env.FIREFOX

/** It gives a host, not a port or a path. */
export function permissionFor(url: string): string {
  const { protocol, hostname } = new URL(url)
  return `${protocol}//${hostname}/*`
}

function wanted(address: string): chrome.permissions.Permissions {
  return isCloud(address)
    ? SIGN_IN
    : {
        origins: [
          permissionFor(address),
        ],
      }
}

export async function hasPermission(address: string): Promise<boolean> {
  return (isCloud(address) && !isAsked) || chrome.permissions.contains(wanted(address))
}

export async function askPermission(address: string): Promise<boolean> {
  return (isCloud(address) && !isAsked) || chrome.permissions.request(wanted(address))
}

/** Gives back everything but what is still used. */
export async function keepPermissions(addresses: string[]): Promise<void> {
  const used = new Set(addresses.filter(address => !isCloud(address)).map(permissionFor))
  const { origins = [] } = await chrome.permissions.getAll()
  const unused = origins.filter(origin => !used.has(origin))
  if (unused.length)
    await chrome.permissions.remove({ origins: unused })
  // What they allow, only the user takes back: it counts for all their devices.
  if (isAsked && !addresses.some(isCloud) && await chrome.permissions.contains(SIGN_IN))
    await chrome.permissions.remove(SIGN_IN)
}
