/** Bytes that came from the module, in memory of their own. The client wipes them after use. */
export type Bytes = Uint8Array<ArrayBuffer>

/** The hash of a one-time code. */
export type Algorithm = 'sha1' | 'sha256' | 'sha512'

/** What every entry has. All texts are UTF-8. */
interface AnyItem {
  /**
   * The issuer, or the account if there is none. Empty if there is neither. A password without a name has the
   * host of its website.
   */
  name: Bytes
  account: Bytes | null
  notes: Bytes | null
  /** As they stand in the file: these can be anything. */
  websites: Bytes[]
  /** Only from our own export (see `spec/export.md`) and from Bitwarden. */
  extra?: Extra
}

/** What only some files say about an entry. */
export interface Extra {
  /** A login can have one even without a password. */
  passkey: Passkey | null
  /** Of the website, in its order. Only from our own export. */
  recoveryCodes: RecoveryCode[]
  /** For each of `websites`, whether its subdomains count too. */
  subdomains: boolean[]
  /** `null` if the file says nothing about it: then the client chooses. */
  look: Look | null
  /** In days since 1970. */
  expiresOn: number | null
  inTrash: boolean
  /** The user has put it aside in the other app. */
  archived: boolean
  /**
   * Versions that are not in use any more: at most 10 of the notes, 10 of the recovery codes, and 10 of the
   * secret that the entry has. Newest first for each of these. A text can be empty.
   */
  earlier: Earlier[]
  /** How many more there were in the file. The client says so. */
  leftOut: number
  /** What else of the entry stays behind, each at most once. The client says so. */
  lacks: Lack[]
}

/** ES256 on P-256. The private key is the 32-byte number, most significant byte first. Texts are UTF-8. */
export interface Passkey {
  credentialId: Bytes
  privateKey: Bytes
  prfSecret: Bytes | null
  countsByTime: boolean
  rpId: Bytes
  userHandle: Bytes
  userName: Bytes
  displayName: Bytes
  createdMs: bigint
}

/** A code of a website for signing in without the second step. */
export interface RecoveryCode {
  /** UTF-8, 1 to 256 bytes. */
  text: Bytes
  used: boolean
}

/** The picture of an entry. */
export interface Look {
  icon: Bytes | null
  /** 0 to 359. */
  iconHue: number | null
}

/**
 * A part of an entry that could not be imported.
 *
 * - `fields`: fields that the user has made.
 * - `passkeys`: one or more unreadable or unsupported passkeys.
 * - `websiteRules`: websites that are a regular expression, or on which nothing may be filled in.
 */
export type Lack = 'fields' | 'passkeys' | 'websiteRules'

export type Earlier = Otp | { password: Bytes } | { token: Bytes } | { notes: Bytes } | { recoveryCodes: RecoveryCode[] }

export interface Otp {
  /** The secret itself, not in base32: 1 to 128 bytes. */
  secret: Bytes
  algorithm: Algorithm
  /** 6 to 8. */
  digits: number
  /** In seconds, 1 to 300. */
  period: number
}

export type CodeItem = AnyItem & Otp

export interface PasswordItem extends AnyItem {
  /** Exactly as it stands in the file: 1 to 4,096 bytes. */
  password: Bytes
}

/** Only from our own export. */
export interface TokenItem extends AnyItem {
  /** 1 to 65,536 bytes. */
  token: Bytes
}

/** An entry of our own export or of Bitwarden without its usual secret, possibly with a passkey. `missing` is its type. */
export interface MissingItem extends AnyItem {
  missing: 'code' | 'password' | 'token'
}

/** An entry that a vault can take. */
export type Item = CodeItem | PasswordItem | TokenItem | MissingItem

/**
 * Why an entry cannot be imported. Nothing is replaced by a usual value, because that would give wrong
 * codes.
 *
 * - `counter`: its codes count uses, not time (HOTP).
 * - `steam`: a code of Steam.
 * - `algorithm`, `digits`, `period`: a value that a vault does not support.
 * - `secret`: missing, or not readable.
 * - `unknownType`: a kind of code that is not known.
 * - `noPassword`: an entry of a list of passwords that has none.
 * - `passkey`: its only secret is an unreadable or unsupported passkey.
 * - `note`, `card`, `identity`, `sshKey`, and `document` for a bank account, a driver’s license or a passport:
 *   what other apps keep beside logins.
 * - `tooLong`: a text or the secret is over the limits of a vault.
 * - `unreadable`: anything else, also an encrypted entry that needs another password.
 */
export type Reason
  = | 'counter'
    | 'steam'
    | 'algorithm'
    | 'digits'
    | 'period'
    | 'secret'
    | 'unknownType'
    | 'noPassword'
    | 'passkey'
    | 'note'
    | 'card'
    | 'identity'
    | 'sshKey'
    | 'document'
    | 'tooLong'
    | 'unreadable'

export interface Refused {
  /**
   * Counts from 1, in the order of the text or file. In a backup of authenticator.cc the accounts have an
   * `index` instead, and that is their order.
   */
  position: number
  /** `null` if it has none, or none that can be shown. */
  name: Bytes | null
  reason: Reason
}

/**
 * One QR code of a Google Authenticator export, which can have several. The client collects all of them
 * before it adds anything, and says which are missing.
 */
export interface Part {
  /** The same in all parts of one export. A part with another number belongs to another export. */
  export: number
  /** Counts from 0, and is below `count`. */
  index: number
  /** Not checked, and up to 2,147,483,647: never loop over it. */
  count: number
}

/** Everything that was read. What cannot be imported is in `refused`: the client shows it by name. */
export interface Found {
  entries: Item[]
  refused: Refused[]
  /** Only for a Google Authenticator export. */
  part: Part | null
  /**
   * The names of columns of a list of passwords that have values and are not read. Of a file of Bitwarden also
   * those of its lists, `folders` and `collections`. The client shows them.
   */
  unread?: Bytes[]
}

/**
 * What a picture shows. It decides what is tried to find a code.
 *
 * - `page`: the screen or a part of it, as it is. There can be several codes.
 * - `camera`: a frame of a camera, or a photo.
 */
export type PictureKind = 'page' | 'camera'

/**
 * The readers. Everything that they take can be secret, and hostile: see `loadImport` for what the client
 * must do about it. They take copies, so the client wipes its own bytes after the call.
 *
 * Every error is an `ImportError`, or a `TypeError` for an argument of another type.
 */
export interface Importer {
  /**
   * Reads one setup link, one export link of Google Authenticator, or several lines of setup links, in
   * UTF-8. At most 1 MiB.
   */
  readText: (text: Uint8Array) => Found
  /**
   * Reads a backup of 2FAS or authenticator.cc, an export of Bitwarden, a file of setup links, a list of
   * passwords as CSV, or our own export as JSON. At most 16 MiB.
   *
   * The CSV has the names of its columns in the first line, as Chrome, Firefox, Safari and 1Password write
   * them: `password`, and `name`, `title` or `url`. Also read are `username`, `note` or `notes`, and `otpauth` or
   * `totp`, which becomes an entry of its own. Rows that differ only in the website are one entry.
   * The columns of Bitwarden are read too, where a code can also be only its key.
   *
   * A login of Bitwarden with a password and a code becomes two entries, each with the name, the account and the
   * websites. A website counts with its subdomains only if it has the rule for the domain itself: one without a
   * rule has the usual one of the user, which is not in the file.
   *
   * The password is that of the file, in UTF-8 and exactly as it was typed. It is only used if the file
   * needs one. Hashing it can take some seconds.
   */
  readFile: (bytes: Uint8Array, password: Uint8Array | null) => Found
  /**
   * Finds the QR codes in a picture and gives what is in each, or an empty list. That goes to `readText`,
   * or to the core if the user is scanning a recovery kit.
   *
   * The picture is RGBA, as `getImageData` of a canvas gives it. At most 7680 pixels on a side, and as many
   * as 7680 x 4320. The client stops the worker after some seconds: a picture made for it can take more
   * than 20.
   */
  readPicture: (rgba: Uint8ClampedArray, width: number, height: number, kind: PictureKind) => Bytes[]
  /**
   * The same for the frame of a camera, without a way through a canvas: the first plane that
   * `VideoFrame.copyTo` gives for a format like `I420` or `NV12`, which has one byte of brightness for each
   * pixel. `stride` is that of its layout: how many bytes after the start of a row the next one starts.
   */
  readFrame: (grey: Uint8Array, width: number, height: number, stride: number) => Bytes[]
}
