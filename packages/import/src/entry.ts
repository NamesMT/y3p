import type { Edit, EntryType, NewEntry } from '@y3p/core'
import type { Earlier, Item, RecoveryCode } from './types'
import { websiteAddress } from '@y3p/core'

// A mark at the start of a text stays, like everything else in it.
const decoder = new TextDecoder('utf-8', { fatal: true, ignoreBOM: true })

/**
 * Makes what `Vault.lookFor` and `Vault.addEntries` of `@y3p/core` take. It needs no vault, and neither
 * of the two modules.
 *
 * - Websites get their written form with `websiteAddress`, and count without their subdomains, unless the file
 *   says so. `leftOut` has those that cannot have it, or are too long with it, as they were in the file:
 *   the client names them.
 * - The secret bytes, including the private key and `prf` secret of a passkey, belong to `item`. The client
 *   wipes them when they are added or the user stops.
 * - `earlier` has older versions, which only our own export and Bitwarden have: the oldest first for each type of edit. An
 *   entry has only one value of each at a time. So to keep them, the client adds the entry with the oldest of
 *   each, and then writes the later ones with `Vault.edit`, in the end the value in use.
 *
 * **`same` and `repeated` of `lookFor` are only about the secret and its settings,** and of a login also
 * about its passkey, the account and the websites. They say nothing about the rest, such as the notes. The client does not
 * choose such an entry at first, so it shows which of these differ: otherwise notes that only the other app has
 * stay behind without a word.
 */
export function toNewEntry(item: Item): { entry: NewEntry, leftOut: string[], earlier: Edit[] } {
  const { name, account, notes, websites, extra } = item
  const secret = 'missing' in item
    ? null
    : editOf(item)
  const edits: Edit[] = [
    {
      type: 'name',
      value: decoder.decode(name),
    },
  ]
  if (secret)
    edits.push(secret)
  if (extra?.passkey) {
    const { rpId, userName, displayName, ...passkey } = extra.passkey
    edits.push({
      type: 'sitePasskey',
      // ES256
      algorithm: 1,
      ...passkey,
      rpId: decoder.decode(rpId),
      userName: decoder.decode(userName),
      displayName: decoder.decode(displayName),
    })
  }
  if (extra?.recoveryCodes.length)
    edits.push(codesOf(extra.recoveryCodes))
  if (account) {
    edits.push({
      type: 'account',
      value: decoder.decode(account),
    })
  }
  if (notes)
    edits.push({ type: 'notes', value: notes })
  if (extra?.look?.icon) {
    edits.push({
      type: 'icon',
      value: decoder.decode(extra.look.icon),
    })
  }
  if (extra?.look && extra.look.iconHue !== null)
    edits.push({ type: 'iconHue', value: extra.look.iconHue })
  if (extra && extra.expiresOn !== null) {
    edits.push({
      type: 'tokenExpiry',
      value: BigInt(extra.expiresOn),
    })
  }

  // The core refuses an entry that has the same address twice.
  const addresses = new Map<string, boolean>()
  const leftOut: string[] = []
  websites.forEach((website, at) => {
    const text = decoder.decode(website)
    const address = websiteAddress(text)
    // The limit of the core for an address, which is ASCII. It counts `https://` and punycode too.
    if (address === null || address.length > 2048)
      leftOut.push(text)
    else
      addresses.set(address, addresses.get(address) || (extra?.subdomains[at] ?? false))
  })
  addresses.forEach((subdomains, address) => edits.push({ type: 'addWebsite', address, subdomains }))
  return {
    entry: {
      kind: kindOf(item),
      edits,
    },
    leftOut,
    earlier: extra?.earlier.map(editOf).reverse() ?? [],
  }
}

function kindOf(item: Item): EntryType {
  if ('missing' in item)
    return item.missing
  if ('secret' in item)
    return 'code'
  return 'password' in item
    ? 'password'
    : 'token'
}

/** An item also has notes, so these come last. */
function editOf(value: Earlier): Edit {
  if ('secret' in value) {
    const { secret, algorithm, digits, period } = value
    return {
      type: 'otp',
      secret,
      algorithm,
      digits,
      period,
    }
  }
  if ('password' in value)
    return { type: 'password', value: value.password }
  if ('token' in value)
    return { type: 'token', value: value.token }
  if ('recoveryCodes' in value)
    return codesOf(value.recoveryCodes)
  return { type: 'notes', value: value.notes }
}

/** The file has no ids. */
function codesOf(codes: RecoveryCode[]): Edit {
  return {
    type: 'siteRecoveryCodes',
    codes: codes.map(code => ({
      ...code,
      id: crypto.getRandomValues(new Uint8Array(16)),
    })),
  }
}
