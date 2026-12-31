import type { NewKitView } from '@local/ui'
import type { KitKind } from '@y3p/core'
import type { Saving } from '../vault/operations'
import type { Typed } from '../vault/protocol'
import { toUtf8 } from '@y3p/core'
import { copyId } from '../store/second'
import { codeOf, VaultError } from '../vault/protocol'
import { answerFor, approved } from './access'

// See `edits` in `vault/operations.ts`.

interface MadeKit {
  /** Nothing keeps its code. The page wipes the drawing. */
  kit: NewKitView
  /** Earlier copies that could not be written again, and are gone. */
  deleted: number
}

/** The kit before it still opens the vault here, but only until the user has this one. */
export async function newKit(saving: Saving, typed: Typed, kind: KitKind): Promise<MadeKit> {
  const { core, vault, found, changes } = saving
  const old = vault.kit()
  const { id, code } = await approved(saving, typed, (approval) => {
    try {
      return vault.newKit(approval, kind)
    }
    catch (error) {
      // An old password still opens the vault here, but a strict kit works only with the new one.
      throw kind === 'strict' && approval.old && codeOf(error) === 'WrongCredential'
        ? new VaultError('ConfirmAccess')
        : error
    }
  })
  const deleted = await answerFor(saving, [])
  // If Chrome ends now, nobody has seen the code. So the file from before stays as it is, unless an earlier one does.
  if (old && !found.oldAccess?.kit) {
    delete changes.replaced
    changes.row = {
      ...changes.row,
      oldAccess: {
        ...found.oldAccess,
        kit: copyId(found),
      },
    }
  }
  const printed = toUtf8(code)
  try {
    return {
      kit: {
        id,
        kind,
        code,
        drawing: core.drawKit(printed),
      },
      deleted,
    }
  }
  finally {
    printed.fill(0)
  }
}

/** The user has it. `Changed` if another page made a newer one meanwhile. */
export async function confirmKit(saving: Saving, id: string): Promise<void> {
  const { vault, found, changes } = saving
  if (vault.kit()?.id !== id)
    throw new VaultError('Changed')
  changes.row = { kitSaved: id }
  if (found.oldAccess?.kit)
    await answerFor(saving, ['kit'])
}
