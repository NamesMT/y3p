import type { Problem } from './compare'

export type StoreErrorCode
  /** The user has to choose first: see `Store.settle`. */
  = | Problem
  /** The database is damaged: opening failed three times. A new worker tries again. */
    | 'CannotOpen'
  /**
   * It did not open in two workers. Until Chrome was started again, or the user has let y3p make a new one, nobody
   * tries it, and `readSecondCopy` has what can be shown.
   */
    | 'NoDatabase'
  /** A newer version of y3p has saved it. Nothing may be changed, and only an update helps. */
    | 'NewerDatabase'
  /**
   * There is too little space. Nothing was opened or saved, and what is saved is as it was: Chrome could
   * empty the database if it was used now. To show what is saved, use `readSecondCopy`.
   */
    | 'DiskFull'
  /** The database was closed, or gave an error while it was read. Open the store again. */
    | 'Closed'
  /** Another page has the lock, perhaps a frozen one, or Chrome gives no answer. Try again later. */
    | 'Busy'
  /**
   * The transaction failed, and `cause` has the reason. Nothing was saved. Chrome can close the database after
   * that, so open the store again.
   */
    | 'NotSaved'
  /** Nothing is saved under this number: the vault was erased. For a draft: or it was removed. */
    | 'NoVault'
  /** What the user has chosen from is no longer so. For a draft: something was erased since. */
    | 'Changed'

/** The error of the store. It never contains anything from a vault. */
export class StoreError extends Error {
  override readonly name = 'StoreError'

  constructor(readonly code: StoreErrorCode, options?: ErrorOptions) {
    super(code, options)
  }
}
