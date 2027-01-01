import type { Vaults } from '@local/app/vault/client'
import type { EntryView, Shown } from '@local/ui'
import type { Fields, Values } from './page'
import type { FillResult } from './start'
import { matching } from '@local/app/fill/match'
import { codeOf, VaultError } from '@local/app/vault/protocol'
import { websiteAddress } from '@y3p/core'
import { LineError } from './line'
import { fill } from './start'

// Which entries can be filled, and with what.

/** Whether there is a website where it can be filled. With only a passkey, there is nothing to fill. */
function isForPages({ kind, inTrashSince, sitePasskey, hasPassword }: EntryView) {
  return (kind === 'code' || (kind === 'password' && (hasPassword || !sitePasskey))) && inTrashSince === null
}

/** The entries that can be filled on a page, by their websites. The origin has to come from Chrome. */
export async function fillable(entries: readonly EntryView[], origin: string): Promise<EntryView[]> {
  return await matching(entries.filter(isForPages), origin)
}

/** Reads the one secret that is needed, and no more. Throws `NotFound` if there is nothing to fill. */
export async function valuesOf(
  { kind, account }: EntryView,
  { password }: Fields,
  read: Record<'code' | 'password', () => Shown | Promise<Shown>>,
): Promise<Values> {
  if (kind === 'code') {
    return {
      code: textOf(await read.code()),
    }
  }
  if (!password) {
    if (!account)
      throw new VaultError('NotFound')
    return { account, password: null }
  }
  try {
    return {
      account,
      password: textOf(await read.password()),
    }
  }
  catch (error) {
    if (codeOf(error) === 'NotFound' && account)
      return { account, password: null }
    throw error
  }
}

function textOf(shown: Shown): string {
  return 'code' in shown
    ? shown.code
    : shown.text
}

/**
 * For the buttons of the popup, which name `website`. `once`: the user has just chosen to fill it there although it is
 * no website of the entry. Throws the errors of `vaults.run`.
 */
export async function fillEntry(tabId: number, vaults: Pick<Vaults, 'run'>, number: number, entry: EntryView, website: string, once = false, target = ''): Promise<FillResult> {
  return await fill(tabId, async (origin, fields) => {
    // The button stood there for another page. Another address of the same entry is one too.
    const canFill = once
      ? isForPages(entry)
      : (await fillable([entry], origin)).length > 0
    if (websiteAddress(origin) !== website || !canFill)
      throw new LineError('pageChanged')
    return await valuesOf(entry, fields, {
      code: () => vaults.run(number, 'code', entry.id),
      password: () => vaults.run(number, 'secret', entry.id, 'password'),
    })
  }, target)
}
