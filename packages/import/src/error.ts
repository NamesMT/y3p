/** Why nothing was read. */
export type ImportErrorCode
  /** It is no text, link or file that this package reads. */
  = | 'NotRecognised'
  /** It is the code of a recovery kit. The client says so, and does not show it. */
    | 'RecoveryKit'
  /** The file is encrypted. The client asks for its password, and reads it again with that. */
    | 'NeedsPassword'
  /** Only the account that the file is from can open it. The client says how to export another one. */
    | 'OnlyForAccount'
  /** The password opens nothing in the file, or the file was changed. */
    | 'WrongPassword'
  /** A later version of the other app wrote it. */
    | 'NeedsNewerVersion'
  /** Over a limit. Also a picture whose length does not fit its width and height. */
    | 'TooLarge'
    | 'Damaged'
    | 'OutOfMemory'
  /**
   * The module stopped in the middle of a call. Its memory is wiped, and what was read before stays.
   * `loadImport()` gives a new one. The same input would probably stop that too.
   */
    | 'ImportStopped'

/** The error of every call that fails. It never contains anything of what was read. */
export class ImportError extends Error {
  override readonly name = 'ImportError'

  constructor(readonly code: ImportErrorCode, options?: ErrorOptions) {
    super(code, options)
  }
}
