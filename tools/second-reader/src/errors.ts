/** The names from the table of errors in spec/README.md that this tool can give. */
export type ErrorName
  = | 'ClockExhausted'
    | 'Damaged'
    | 'InvalidContents'
    | 'InvalidValue'
    | 'Locked'
    | 'NeedsNewerVersion'
    | 'NotAllowedForType'
    | 'NotFound'
    | 'PasswordTooShort'
    | 'RandomFailed'
    | 'ReadOnly'
    | 'StorageChanged'
    | 'TooLarge'
    | 'TypingMistake'
    | 'UnknownFormat'
    | 'WrongCodeKind'
    | 'WrongCredential'
    | 'WrongPlace'

export class VaultError extends Error {
  override name = 'VaultError'
  readonly code: ErrorName

  constructor(code: ErrorName) {
    super(code)
    this.code = code
  }
}

/** Refuse with `error` unless `ok`. */
export function check(ok: boolean, error: ErrorName): asserts ok {
  if (!ok)
    throw new VaultError(error)
}
