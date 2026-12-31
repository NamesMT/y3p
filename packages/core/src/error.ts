/** The errors of the core. The table in `spec/README.md` says what each one means. */
export type ErrorCode
  = | 'Damaged'
    | 'UnknownFormat'
    | 'NeedsNewerVersion'
    | 'WrongCredential'
    | 'WrongPlace'
    | 'InvalidContents'
    | 'PasswordTooShort'
    | 'TypingMistake'
    | 'WrongCodeKind'
    | 'TooLarge'
    | 'NotFound'
    | 'StorageChanged'
    | 'SavedVaultChanged'
    | 'NotAllowedForType'
    | 'InvalidValue'
    | 'Locked'
    | 'ReadOnly'
    | 'ClockExhausted'
    | 'OutOfMemory'
    | 'RandomFailed'

/** The errors of this package. */
export type PackageErrorCode
  /**
   * The core stopped in the middle of a call, for example because there was no memory left.
   * Every vault and handle that came from it is gone, and its memory is wiped. Call `loadCore()`
   * again, and unlock what is saved.
   */
  = | 'CoreStopped'
  /** The vault was locked, or this was used up: an upload can only be started once. */
    | 'HandleUsed'

/** The error of every call that fails. It never contains anything from a vault. */
export class Y3pError extends Error {
  override readonly name = 'Y3pError'

  constructor(readonly code: ErrorCode | PackageErrorCode, options?: ErrorOptions) {
    super(code, options)
  }
}
