import type { PlainFormat, PlainParts } from '@local/ui'
import type { EntrySummary, HistoryField, OtpInfo, RevealedVersion, Vault } from '@y3p/core'
import type { Vaults } from '../vault/client'
import type { ExportResult } from './export'
import { websiteAddress } from '@y3p/core'
import { codeOf, VaultError, wipe } from '../vault/protocol'
import { TICKS } from '../vault/versions'
import { fileTime, pickFile, saveFile } from './export'

// The export without encryption: `spec/export.md`. `partsOf` and `plainFile` run in the vault worker.

/** All that an entry can have: after a merge of two types, also what its own type does not have. */
const FIELDS = ['otp', 'password', 'token', 'notes'] as const

/** Whether a later version put something into it that this one does not understand. */
const isPartly = ({ kind, hasUnknownFields }: EntrySummary): boolean => !kind || hasUnknownFields

/** Without the trash */
const inPlace = (vault: Vault): EntrySummary[] => vault.list().filter(({ inTrash }) => inTrash === null)

/** What `plainFile` has, and what it cannot have. Without secrets. */
export function partsOf(vault: Vault): PlainParts {
  const list = vault.list()
  const here = list.filter(({ inTrash }) => inTrash === null)
  return {
    entries: here.filter(({ kind }) => kind).length,
    trash: list.filter(({ kind, inTrash }) => kind && inTrash !== null).length,
    codes: here.filter(entry => linkOf(vault, entry)).length,
    passwords: here.filter(entry => inUse(vault, entry, 'password')).length,
    leftOut: list.filter(isPartly).map(({ name }) => name),
    hasUnknown: vault.hasUnknownOutsideEntries(),
  }
}

function inUse(vault: Vault, { id, kind }: EntrySummary, field: HistoryField): string {
  return kind
    ? vault.reveal(id, field).find(({ current }) => current)?.value ?? ''
    : ''
}

/** One for each website, because no other program takes several in one row. */
function rowsOf(vault: Vault, entry: EntrySummary): string[][] {
  const password = inUse(vault, entry, 'password')
  if (!password)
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
  const list = vault.list()
  return {
    format: 'y3p-export',
    version: 1,
    exportedAt: new Date().toISOString(),
    vault: vault.name(),
    complete: !vault.hasUnknownOutsideEntries() && !list.some(isPartly),
    entries: list.map(entry => entryOf(vault, entry)),
  }
}

function entryOf(vault: Vault, entry: EntrySummary) {
  const { kind, name, account, websites, icon, iconHue, tokenExpiry, inTrash, lastChange } = entry
  const versions = kind
    ? FIELDS.map(field => ({
        field,
        all: vault.reveal(entry.id, field),
      }))
    : []
  const inUse = (field: HistoryField) => versions.find(one => one.field === field)?.all.find(({ current }) => current)
  const otp = inUse('otp')
  return {
    type: kind ?? 'unknown',
    complete: !isPartly(entry),
    name,
    account,
    websites: websites.map(({ address, subdomains }) => ({ address, subdomains })),
    password: inUse('password')?.value || null,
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
    earlier: versions.flatMap(({ field, all }) => all.filter(({ current }) => !current).map(version => earlierOf(field, version))),
  }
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
  const version = vault.reveal(entry.id, 'otp').find(({ current }) => current)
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

export function plainFile(vault: Vault, format: PlainFormat): Uint8Array<ArrayBuffer> {
  return new TextEncoder().encode(TEXTS[format](vault))
}

/** Straight from the click. It is never a backup: y3p does not remember that it was made. */
export async function exportPlain(vaults: Vaults, number: number, format: PlainFormat): Promise<ExportResult> {
  if (!vaults.views.value.some(vault => vault.number === number && vault.open))
    throw new VaultError('Locked')
  const name = `y3p-${fileTime()}-NOT-ENCRYPTED.${format === 'links'
    ? 'txt'
    : format}`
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
