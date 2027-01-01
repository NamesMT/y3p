import type { PlainFormat, PlainParts } from '@local/ui'
import type { Approval, EntrySummary, HistoryField, OtpInfo, RevealedVersion, Vault } from '@y3p/core'
import type { Vaults } from '../vault/client'
import type { ExportedPasskey, ExportedPasskeys } from '../vault/locks'
import type { ExportResult } from './export'
import { websiteAddress } from '@y3p/core'
import { isLocked, passkeyForExport, reveal } from '../vault/locks'
import { codeOf, VaultError, wipe } from '../vault/protocol'
import { TICKS } from '../vault/versions'
import { fileTime, pickFile, saveFile } from './export'

// The export without encryption: `spec/export.md`. `partsOf` and `plainFile` run in the vault worker.

/** All that an entry can have: after a merge of two types, also what its own type does not have. */
const FIELDS = [
  'otp',
  'password',
  'token',
  'notes',
  'siteRecoveryCodes',
] as const

/** Whether a later version put something into it that this one does not understand. */
const isPartly = ({ kind, hasUnknownFields }: EntrySummary): boolean => !kind || hasUnknownFields

/** Without the trash */
const inPlace = (vault: Vault): EntrySummary[] => vault.list().filter(({ inTrash }) => inTrash === null)

/** Whether it has this secret in use, also one that does not open */
function has(vault: Vault, { id, kind }: EntrySummary, field: HistoryField): boolean {
  const version = kind && reveal(vault, id.toHex(), field).find(({ current }) => current)
  return !!version && (version.unreadable || !!version.value)
}

/** Whether one of these secrets has a version that does not open. */
function isUnreadable(vault: Vault, { id, kind }: EntrySummary, fields: readonly HistoryField[], onlyInUse = false): boolean {
  return kind !== null && fields.some(field => reveal(vault, id.toHex(), field)
    .some(({ unreadable, current }) => unreadable && (current || !onlyInUse)))
}

/** All that JSON can hold, for `Keys.holdAll`. Nothing else asks the core for private keys. */
export function passkeysOf(vault: Vault, approval: Approval): ExportedPasskeys {
  const ids = vault.list().filter(({ sitePasskey }) => sitePasskey).map(({ id }) => id)
  // It would hash the password for nothing.
  if (!ids.length)
    return {}
  return Object.fromEntries(vault.exportSitePasskeys(approval, ids).map((one, at) => [
    ids[at]!.toHex(),
    one.type === 'passkey'
      ? one
      : null,
  ]))
}

/** Undefined if absent, null if unreadable. A passkey added after approval needs a fresh export. */
function passkeyOf(vault: Vault, { id, kind, sitePasskey }: EntrySummary): ExportedPasskey | null | undefined {
  if (!kind)
    return undefined
  const current = reveal(vault, id.toHex(), 'sitePasskey').find(version => version.current)
  if (!current && !sitePasskey)
    return undefined
  if (!current?.sitePasskey || current.unreadable || current.sitePasskey.algorithm !== 1)
    return null
  const exported = passkeyForExport(vault, id.toHex())
  if (exported === undefined || (exported && exported.credentialId.toHex() !== current.sitePasskey.credentialId.toHex()))
    throw new VaultError('Changed')
  return exported
}

/** What `plainFile` has in this format, and what it cannot have. Without secrets. `Locked` if it needs the key for all entries. */
export function partsOf(vault: Vault, format: PlainFormat): PlainParts {
  const list = vault.list()
  const here = list.filter(({ kind, inTrash }) => kind && inTrash === null)
  const isDamaged = (entry: EntrySummary) => format === 'json'
    ? isUnreadable(vault, entry, FIELDS)
    : isUnreadable(vault, entry, format === 'csv'
        ? ['password', 'notes']
        : ['otp'], true)
  const codes = here.filter(entry => has(vault, entry, 'otp'))
  const passwords = here.filter(entry => has(vault, entry, 'password'))
  const meant = {
    json: list.filter(({ kind }) => kind),
    csv: passwords,
    links: codes,
  }[format]
  const inFile = format === 'json'
    ? meant
    : meant.filter(entry => !isDamaged(entry))
  return {
    entries: here.length,
    trash: list.filter(({ kind, inTrash }) => kind && inTrash !== null).length,
    codes: format === 'links'
      ? inFile.length
      : codes.length,
    passwords: format === 'csv'
      ? inFile.length
      : passwords.length,
    omittedPasskeys: format === 'json'
      ? 0
      : here.filter(entry => entry.sitePasskey || reveal(vault, entry.id.toHex(), 'sitePasskey').length).length,
    omittedRecoveryCodes: format === 'json'
      ? 0
      : here.filter(entry => has(vault, entry, 'siteRecoveryCodes')).length,
    unreadablePasskeys: format === 'json'
      ? meant.filter(entry => passkeyOf(vault, entry) === null).map(({ name }) => name)
      : [],
    locked: inFile.filter(isLocked).length,
    unreadable: meant.filter(isDamaged).map(({ name }) => name),
    leftOut: list.filter(isPartly).map(({ name }) => name),
    hasUnknown: vault.hasUnknownOutsideEntries(),
  }
}

function inUse(vault: Vault, { id, kind }: EntrySummary, field: HistoryField): string {
  return kind
    ? reveal(vault, id.toHex(), field).find(({ current }) => current)?.value ?? ''
    : ''
}

/** One for each website, because no other program takes several in one row. */
function rowsOf(vault: Vault, entry: EntrySummary): string[][] {
  const password = inUse(vault, entry, 'password')
  // `spec/export.md`: no row if one of its values does not open
  if (!password || isUnreadable(vault, entry, ['notes'], true))
    return []
  const urls = entry.websites.map(({ address }) => websiteAddress(address) ?? address)
  return (urls.length
    ? urls
    : ['']).map(url => [
    entry.name,
    url,
    entry.account ?? '',
    password,
    inUse(vault, entry, 'notes'),
  ])
}

function quoted(text: string): string {
  return /[",\r\n]|^\s|\s$/.test(text)
    ? `"${text.replaceAll('"', '""')}"`
    : text
}

function everything(vault: Vault) {
  const entries = vault.list().map(entry => entryOf(vault, entry))
  return {
    format: 'y3p-export',
    version: 1,
    exportedAt: new Date().toISOString(),
    vault: vault.name(),
    complete: !vault.hasUnknownOutsideEntries() && entries.every(({ complete }) => complete),
    entries,
  }
}

function entryOf(vault: Vault, entry: EntrySummary) {
  const { kind, name, account, websites, icon, iconHue, tokenExpiry, inTrash, lastChange } = entry
  const versions = kind
    ? FIELDS.map(field => ({
        field,
        all: reveal(vault, entry.id.toHex(), field),
      }))
    : []
  const inUse = (field: HistoryField) => versions.find(one => one.field === field)?.all.find(({ current }) => current)
  const earlierVersions = versions.flatMap(({ field, all }) => all.filter(({ current, unreadable }) => !current && !unreadable).map(version => ({ field, version })))
  const otp = inUse('otp')
  const passkey = passkeyOf(vault, entry)
  return {
    type: kind ?? 'unknown',
    complete: passkey !== null && !isPartly(entry) && !versions.some(({ all }) => all.some(({ unreadable }) => unreadable)),
    name,
    account,
    websites: websites.map(({ address, subdomains }) => ({ address, subdomains })),
    password: inUse('password')?.value || null,
    passkey: passkey
      ? encoded(passkey)
      : null,
    token: inUse('token')?.value || null,
    expiresOn: tokenExpiry === null
      ? null
      : dateOf(Number(tokenExpiry) * 86_400_000)?.split('T')[0] ?? null,
    code: otp?.value && otp.otp
      ? {
          ...settingsOf(otp.value, otp.otp),
          link: linkFor(entry, otp.value, otp.otp),
        }
      : null,
    notes: inUse('notes')?.value || null,
    icon,
    iconHue,
    changedAt: lastChange && dateOf(Number(lastChange.atMs)),
    inTrash: inTrash !== null,
    inTrashSince: inTrash === null
      ? null
      : dateOf(Number(inTrash)),
    recoveryCodes: codesOf(inUse('siteRecoveryCodes')),
    earlierRecoveryCodes: earlierVersions.filter(({ field }) => field === 'siteRecoveryCodes').map(({ version }) => ({
      codes: codesOf(version) ?? [],
      changedAt: dateOf(Number(version.stamp.tick / TICKS)),
      conflicting: version.conflicting,
    })),
    earlier: earlierVersions.filter(({ field }) => field !== 'siteRecoveryCodes').map(({ field, version }) => earlierOf(field, version)),
  }
}

function encoded({ credentialId, privateKey, prfSecret, countsByTime, rpId, userHandle, userName, displayName, createdMs }: ExportedPasskey) {
  const bytes = (value: Uint8Array) => value.toBase64({ alphabet: 'base64url', omitPadding: true })
  return {
    credentialId: bytes(credentialId),
    algorithm: 'ES256',
    privateKey: bytes(privateKey),
    prfSecret: prfSecret && bytes(prfSecret),
    counter: countsByTime ? 'time' : 'zero',
    rpId,
    userHandle: bytes(userHandle),
    userName,
    userDisplayName: displayName,
    createdAt: dateOf(Number(createdMs)),
  }
}

function codesOf(version: RevealedVersion | undefined) {
  return version?.recoveryCodes?.length
    ? version.recoveryCodes.map(({ text, used }) => ({ code: text, used }))
    : null
}

function earlierOf(field: HistoryField, { value, otp, stamp, conflicting }: RevealedVersion) {
  return {
    field: field === 'otp'
      ? 'code'
      : field,
    value: otp
      ? settingsOf(value, otp)
      : value,
    changedAt: dateOf(Number(stamp.tick / TICKS)),
    conflicting,
  }
}

function settingsOf(secret: string, { algorithm, digits, period }: OtpInfo) {
  return {
    secret,
    algorithm: algorithm.toUpperCase(),
    digits,
    period,
  }
}

/** `null` for a time that no calendar has. */
function dateOf(ms: number): string | null {
  const date = new Date(ms)
  return Number.isNaN(date.getTime())
    ? null
    : date.toISOString()
}

function linkOf(vault: Vault, entry: EntrySummary): string | null {
  if (!entry.kind)
    return null
  const version = reveal(vault, entry.id.toHex(), 'otp').find(({ current }) => current)
  return version?.value && version.otp
    ? linkFor(entry, version.value, version.otp)
    : null
}

function linkFor({ name, account }: EntrySummary, secret: string, otp: OtpInfo): string {
  // The first colon in it ends the name. `issuer` has the name as it is.
  const label = [name, account ?? ''].map(part => encodeURIComponent(part.replaceAll(':', ' '))).filter(Boolean).join(':')
  const query = Object.entries({
    ...settingsOf(secret, otp),
    ...(name && { issuer: name }),
  })
    .map(([key, value]) => `${key}=${encodeURIComponent(value)}`)
  return `otpauth://totp/${label}?${query.join('&')}`
}

const TEXTS: Record<PlainFormat, (vault: Vault) => string> = {
  json: vault => `${JSON.stringify(everything(vault), null, 2)}\n`,
  csv: vault => [
    [
      'name',
      'url',
      'username',
      'password',
      'note',
    ],
    ...inPlace(vault).flatMap(entry => rowsOf(vault, entry)),
  ].map(row => `${row.map(quoted).join(',')}\r\n`).join(''),
  links: vault => inPlace(vault).flatMap(entry => linkOf(vault, entry) ?? []).map(link => `${link}\n`).join(''),
}

/** `Locked` if it needs the key for all entries. */
export function plainFile(vault: Vault, format: PlainFormat): Uint8Array<ArrayBuffer> {
  return new TextEncoder().encode(TEXTS[format](vault))
}

/**
 * Straight from the click. It is never a backup: y3p does not remember that it was made. With an entry that has the extra
 * lock, `openAll` comes before.
 */
export async function exportPlain(vaults: Vaults, number: number, format: PlainFormat): Promise<ExportResult> {
  if (!vaults.views.value.some(vault => vault.number === number && vault.open))
    throw new VaultError('NotOpen')
  const name = `y3p-${fileTime()}-NOT-ENCRYPTED.${format === 'links'
    ? 'txt'
    : format}`
  // Chrome empties the file as soon as it is picked. This reads the same secrets, so it fails before that.
  await vaults.run(number, 'plainParts', format)
  const picked = await pickFile(name)
  if (!picked)
    return null
  const { handle } = picked
  try {
    // Chrome has emptied what was there, and that can have been the last backup.
    if (handle?.name.endsWith('.y3p'))
      await vaults.doubtExport(number)
    const file = await vaults.run(number, 'plainFile', format)
    try {
      return await saveFile(handle, file, name)
    }
    finally {
      wipe(file)
    }
  }
  catch (error) {
    throw handle && codeOf(error) !== 'ReadBack'
      ? new VaultError('WriteBackup', { cause: error })
      : error
  }
}
