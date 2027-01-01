import type { EntryView } from '@local/ui'
import type { Login } from './login'
import { isSameAccount } from '@local/app/fill/match'
import { fillable } from './entry'

/** The passwords of a vault that this login can be: for its website, with the same account or if one of both is not known. */
export async function entriesFor(entries: readonly EntryView[], origin: string, { account }: Login): Promise<EntryView[]> {
  return (await fillable(entries, origin)).filter(entry => entry.kind === 'password'
    && (!account || !entry.account || isSameAccount(entry.account, account)))
}
