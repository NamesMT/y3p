# Unencrypted export

A file that other programs can read, for whoever wants to leave y3p or use their data elsewhere. No vault depends on it, and y3p does not restore a vault from it. It is not encrypted: a client warns before it writes one, asks for the master password, and says that the file has to be deleted afterwards.

Entries with the extra lock ([lock.md](lock.md)) are in it like all others. If there are any, the client also needs the lock key: the master password that it asks for gives it, and so does the kit or the passkey. If a value of them does not open, the client names the entry before it writes the file.

Before writing links or CSV the client says how many passkeys will be left out, and how many entries have recovery codes. Only JSON can hold them.

There are three kinds. All are UTF-8 without a byte order mark, and lines end with a line feed, or in CSV with a carriage return and a line feed.

## 1. Links

One `otpauth://` link in each line, for every entry that is not in the trash and has a one-time code in use:

```text
otpauth://totp/GitHub:alex?secret=JBSWY3DPEHPK3PXP&algorithm=SHA1&digits=6&period=30&issuer=GitHub
```

- The label is the name, a colon and the account, or only the one of the two that is there. A colon inside of them becomes a space in the label. `issuer` has the whole name, and is missing if there is none.
- `secret` is base32 in capital letters, without `=`. `algorithm` is `SHA1`, `SHA256` or `SHA512`. All four settings are always there.
- Every value is percent-encoded.

A code with the extra lock that does not open has no line. Nothing else of the vault is in this file.

## 2. CSV

The passwords, in the columns that Chrome writes and most password managers read. The first line has their names:

```text
name,url,username,password,note
Forum,https://forum.example,alex,"a ""quoted"" one",
```

- A row for every entry that is not in the trash and has a password in use. An entry with several websites has one row for each of them, and the rest is the same. One without a website has an empty `url`.
- `username` is the account. What is missing is empty.
- An entry whose password or notes in use have the extra lock and do not open has no row.
- A value with a comma, a quotation mark or a line break, or with white space at an end, stands in quotation marks, and those inside it are doubled. Nothing else is changed: a spreadsheet can take a value that begins with `=` for a formula.

Codes, tokens, passkeys, recovery codes, earlier versions and the trash are not in this file, nor whether a website counts with its subdomains.

## 3. JSON

One object with everything that the client understands, also the trash and earlier versions:

| Name | Value |
|---|---|
| `format` | `"y3p-export"` |
| `version` | `1` |
| `exportedAt` | Date and time |
| `vault` | The name of the vault, or `""` |
| `complete` | `false` if an entry is not `complete`, or if the vault holds something unknown outside of its entries (format.md, section 10), as one that needs a newer client and was opened read-only always does |
| `entries` | A list of entries, in no special order |

Each entry has all of these:

| Name | Value |
|---|---|
| `type` | `"code"`, `"password"`, `"token"`: an entry can have secrets of another type too. Or `"unknown"`: then the file has no secrets of it |
| `complete` | `false` if this entry has something that is missing here: something unknown, or a value with the extra lock that does not open. One in use is `null` then, and an earlier one is not in `earlier` |
| `name` | Text, `""` if there is none |
| `account` | Text or `null` |
| `websites` | A list of `{"address", "subdomains"}`. `subdomains` says whether the entry is for those too |
| `password`, `token`, `notes` | The text in use, or `null` |
| `passkey` | The passkey of a website, as below, or `null`. It never changes, so it occurs only once, even if several versions hold it |
| `recoveryCodes` | The recovery codes of a website in use, in their order: a list of `{"code", "used"}`. Or `null`. `used` is `true` if the user marked it |
| `earlierRecoveryCodes` | The lists that are not in use, newest first: `{"codes", "changedAt", "conflicting"}`, with `codes` like `recoveryCodes` |
| `expiresOn` | When a token ends, as `YYYY-MM-DD`, or `null` |
| `code` | `null`, or the one-time code in use: `{"secret", "algorithm", "digits", "period", "link"}`. The first four are as in a link, with `digits` and `period` (in seconds) as numbers. `link` is the whole link |
| `icon`, `iconHue` | What the client uses for its picture, or `null` |
| `changedAt` | Date and time of the last change, or `null` |
| `inTrash` | Whether it is in the trash |
| `inTrashSince` | Date and time, or `null` if it is not in the trash or nobody knows since when |
| `earlier` | A list of versions of its secrets that are not in use, newest first for each field: `{"field", "value", "changedAt", "conflicting"}` |

- `field` is `"password"`, `"token"`, `"notes"` or `"code"`. For `"code"`, `value` is an object with `secret`, `algorithm`, `digits` and `period`, and otherwise text. `conflicting` is `true` if it was written on another device at the same time as the one in use, and nobody has chosen between them yet.
- Recovery codes have names of their own because a reader from before them refuses an entry with an unknown `field`. Their ids are not in the file: whoever reads it makes new ones. If a list is unreadable, the client names the entry, writes `null` or leaves the earlier one out, and marks the entry incomplete.
- `null` also stands for a time that no calendar has. Years over 9999 have a `+` and six digits.
- Dates with a time are in UTC, as `2026-12-29T09:15:00.000Z`.

### Passkey

The byte strings are base64url without padding. The limits are those of [the vault](format.md#8-contents). If the passkey is unreadable or its algorithm is unknown, the client names the entry, writes `null` and marks the entry incomplete.

| Name | Value |
|---|---|
| `credentialId` | The credential id, in bytes |
| `algorithm` | `"ES256"` |
| `privateKey` | PKCS#8 DER bytes for P-256. The public point in the EC private key is optional |
| `prfSecret` | 32 bytes, or `null` |
| `counter` | `"zero"` for a counter that stays at zero, `"time"` for the time in seconds |
| `rpId` | The RP ID as text |
| `userHandle` | Bytes, possibly empty |
| `userName`, `userDisplayName` | Text as the website gave it |
| `createdAt` | Date and time of creation, or `null` for a time outside the calendar |

**Later versions.** A new name can be added at any time, so a reader ignores those that it does not know. Any other change gets a new `version`.
