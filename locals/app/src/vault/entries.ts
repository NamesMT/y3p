import type { EntryView, SitePasskeyView } from '@local/ui'
import type { EntrySummary, EntryType, OtherCopy, SitePasskeyInfo, Vault } from '@y3p/core'

/** What can be read, but maybe not changed */
export type Source = Vault | OtherCopy

/** How many entries a vault or a backup has, for the user to read. */
export interface Contents {
  /** Without the trash */
  counts: Record<EntryType, number>
  trash: number
}

export function contentsOf(vault: Source): Contents {
  const counts: Contents['counts'] = { code: 0, token: 0, password: 0 }
  let trash = 0
  for (const { kind, inTrash } of vault.list()) {
    if (inTrash !== null)
      trash++
    else if (kind)
      counts[kind]++
  }
  return { counts, trash }
}

/** By id. A copy doesn't say them. */
export function deviceNames(source: Source): Map<string, string> {
  return new Map('devices' in source
    ? source.devices().map(({ id, name }) => [
        id.toHex(),
        name,
      ])
    : [])
}

export function entriesOf(source: Source, list: EntrySummary[], readOnly: boolean): EntryView[] {
  const devices = deviceNames(source)
  const vault = 'code' in source
    ? source
    : undefined
  return list.map(entry => entryView(entry, devices, vault, readOnly))
}

/** A newer version put nothing into it. So if it is refused all the same, a secret with the extra lock does not open. */
export const isKnown = ({ kind, hasUnknownFields }: EntrySummary): boolean => kind !== null && !hasUnknownFields

export function entryView(entry: EntrySummary, devices: Map<string, string>, vault?: Vault, readOnly = true): EntryView {
  return {
    id: entry.id.toHex(),
    kind: entry.kind,
    name: entry.name,
    account: entry.account,
    icon: entry.icon,
    hue: entry.iconHue,
    websites: entry.websites,
    expiresOn: numberOf(entry.tokenExpiry),
    inTrashSince: numberOf(entry.inTrash),
    conflicts: entry.conflicts,
    canEdit: entry.kind !== null && !readOnly,
    codeBeside: entry.kind === 'password' && entry.hasCode,
    period: vault
      ? periodOf(vault, entry)
      : null,
    changed: entry.lastChange && {
      at: Number(entry.lastChange.atMs),
      device: devices.get(entry.lastChange.device.toHex()) ?? '',
    },
    locked: entry.locked,
    partlyLocked: entry.partlyLocked,
    sealed: entry.sealed,
    sitePasskey: entry.sitePasskey && passkeyView(entry.sitePasskey),
    hasPassword: entry.hasPassword,
    hasRecoveryCodes: entry.hasRecoveryCodes,
  }
}

/** The only algorithm that this version signs with: ES256 */
const KNOWN_ALGORITHM = 1

function passkeyView({ credentialId, userHandle, algorithm, rpId, userName, displayName, createdMs }: SitePasskeyInfo): SitePasskeyView {
  const base64url = (bytes: Uint8Array) => bytes.toBase64({ alphabet: 'base64url', omitPadding: true })
  return {
    credentialId: base64url(credentialId),
    userHandle: base64url(userHandle),
    rpId,
    userName,
    displayName,
    createdAt: Number(createdMs),
    isUnknown: algorithm !== KNOWN_ALGORITHM,
  }
}

export function numberOf(value: bigint | null): number | null {
  return value === null
    ? null
    : Number(value)
}

function periodOf(vault: Vault, { id, kind, inTrash }: EntrySummary): number | null {
  if (kind !== 'code' || inTrash !== null)
    return null
  try {
    return vault.code(id).period
  }
  catch {
    // It has no secret, or that has the extra lock.
    return null
  }
}
