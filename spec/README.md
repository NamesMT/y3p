# y3p specification

> **Format version `0x0002`.** This is the first release baseline. The [version policy](#version-policy) distinguishes optional fields, required reader upgrades and incompatible formats. Every later y3p still opens vaults of this version, and brings them over without losing anything. Version `0x0001` was never released.

y3p is an encrypted vault for one-time codes, passwords, passkeys of websites and tokens. A vault is shared by several devices without a central authority: each device writes its own complete, encrypted file, and any device can merge the files of the others.

This folder is the authority on the format. If software and this text disagree, one of them has a bug, and the text is only changed on purpose.

| File | What it defines |
|---|---|
| [format.md](format.md) | Vault files: every byte, key derivation, encryption, contents, limits, checks and errors |
| [codes.md](codes.md) | Master password text, recovery kit, pairing and storage update codes, local secrets, one-time codes, unlocking with a passkey |
| [merging.md](merging.md) | Time stamps, edits, merging, trash, erasing, copied devices, uploads, bringing values back from another copy, what a backup lacks, copying entries to another vault |
| [sync.md](sync.md) | Names in storage, the requests of our server, S3-compatible storage, what a client keeps to |
| [lock.md](lock.md) | The extra lock: the secrets of chosen entries, encrypted once more |
| [passkeys.md](passkeys.md) | Passkeys of websites: what is signed, and in which order it is checked |
| [export.md](export.md) | The unencrypted export, for other programs. No vault depends on it |

Read them in that order. Each term is defined before it is used, and the basic ones are in section 1 of format.md.

## Scope

Defined here: everything needed to read, write and merge vault files, to exchange the codes people carry between devices, to keep the files in storage, to move entries between vaults, to add entries that were imported from another app, and to sign in to websites with passkeys.

## Words used for requirements

- **Must** and plain statements ("the reader checks...") are requirements.
- **Reader**: software that opens a file. **Writer**: software that makes one. **Client**: both.
- **Refuse with `Name`**: stop, change nothing, and give the error `Name` from the table below.
- "First failure wins": when checks are numbered, they run in that order and the first one that fails decides the error. Where a list of checks is not numbered, all of them give the same error, so their order does not matter.

## Errors

These names are part of the specification. No error may contain a secret, a name, a website or any other vault content.

| Name | Meaning |
|---|---|
| `Damaged` | Bytes are cut short, changed or malformed, or authentication failed |
| `UnknownFormat` | Not a y3p file or code, or another format version |
| `NeedsNewerVersion` | Made by a newer y3p, using something this version must not ignore |
| `WrongCredential` | Wrong master password, secret key, recovery code, pairing password or passkey. Or a storage update code for another vault |
| `WrongPlace` | Genuine-looking, but for another vault or device than expected |
| `InvalidContents` | Decrypted correctly, but the contents break a rule |
| `PasswordTooShort` | Master password under 4 code points |
| `TypingMistake` | A typed code or setup key has a wrong length, symbol or checksum |
| `WrongCodeKind` | A pairing code where a storage update code was wanted, or the reverse |
| `TooLarge` | Over a size or count limit |
| `NotFound` | The entry, version or website does not exist, or the entry is in the trash. Or there is no file or open vault to work with |
| `StorageChanged` | The file in storage is not the one this device uploaded last. Or, when joining: no readable file in storage fits the pairing code, so nothing says whether the password is wrong. Or, when removing a device: its file in storage was not merged yet |
| `SavedVaultChanged` | Something else is saved than what the open vault came from, for example because another tab saved a change. The client opens what is saved and makes the change there (rule 8 below) |
| `Locked` | A secret of the entry has the extra lock, and the call has no key for it (lock.md) |
| `NotAllowedForType` | The edit does not apply to this type or state of entry |
| `InvalidValue` | A value outside its allowed range |
| `ReadOnly` | The vault was opened read-only. Or this device was removed, and its vault takes no more edits |
| `ClockExhausted` | The next tick or sequence would pass its limit |
| `OutOfMemory` | Memory could not be reserved |
| `RandomFailed` | The random source gave no bytes |

`OutOfMemory` and `RandomFailed` depend on the machine and can happen instead of any other result.

## Version policy

- The **format version** is in every vault file, pairing code and storage update code. (Kit codes have their own version: codes.md, section 3.) A client reads exactly the versions it was made for, and refuses others with `UnknownFormat`. Each version has one fixed set of algorithms. Nothing is negotiated.
- This is version `0x0002`, with the label prefix `y3p/1/`. An incompatible change raises the version, and the prefix if a label would get another meaning. What readers of this version can skip or refuse on their own (format.md, section 10) needs no new one. Versions `0xFF00` to `0xFFFF` are for trials, and no released software writes them.
- The **reader version** says what a reader understands within one format version. It is 1 now. A file states the lowest reader version that may read it fully. Section 10 of format.md says how older readers treat newer contents.

## What users must know

A client tells its users this in plain words, where it matters:

- Removing a device, or changing the master password, takes nothing back from somebody who had the vault open on that device. That person can keep a copy, and can still open every file of the vault that they get. The vault key and the secret key stay the same. Only a new vault has new ones (merging.md, section 14).
- Making a new kit does not take back a normal kit that somebody has. With it and any old file of the vault, such as a backup or an earlier version that Google Drive or OneDrive still keeps, that person gets the vault key, and can open every later file that they get. Here too, only a new vault helps.
- The same is true for the extra lock: whoever had the password or a normal kit, and has a file of that time, can open the locked entries of every later file too. Locking an entry does nothing about files that have left the device before (lock.md, section 9).
- Printing a new strict kit does not make an earlier strict kit useless. All strict kits of a vault hold the same secret key, so each of them works with the current master password.

## Test vectors

The folder `vectors/` beside this one holds test files that any implementation can check itself against. [vectors/README.md](../vectors/README.md) explains every field, and lists the rules that have none.

- One JSON file per area: `{"format": "0002", "cases": [{"name", "input", "expect"}]}`.
- Bytes are lower-case hex. Every 64-bit number is a decimal string, because JSON numbers lose precision above 2^53.
- `expect` holds the resulting values, or `{"error": "Damaged"}` with a name from the table above.
- Every random value that was used is listed in `input` by the name of its field, so a writer can produce the same bytes.
- Test both directions: read the given bytes, and write them again from the values.

If a vector and this text disagree, report it. Do not adapt to the vector silently.

## What a client must never do

1. Trust anything in a file before its body has been authenticated, except as the reading steps in format.md allow. This includes the password-hashing setting.
2. Run Argon2id for a file or code of y3p with any setting other than the two in format.md. Files of other apps, which a client may import, need the setting of that app. The client must know it, and never take it from the file.
3. Put a secret, name, website, note or code in a log, error, address, notification, context menu or unencrypted storage. There are two exceptions: the secret key, which each device must keep, and the name of a vault, on a device where the user asks to see it while the vault is locked. Never save the master password, the recovery code, the unwrapped vault key or lock key, or the key of a locked entry. Wipe the lock key when the action of the user ends. The vault key can be saved encrypted with a secret that is not on the device in a readable form, and that comes only after the user has shown who they are, for example with a fingerprint (codes.md, section 7). The user turns this on with the master password or the kit. The client says that whoever can unlock the passkey can then open the vault.
4. Reuse a salt or nonce. Everything that is newly encrypted gets new random ones.
5. Write, merge or upload a vault that it opened read-only.
6. Drop contents it does not understand. Unknown slots, fields, entry types and collections are kept, merged and written again.
7. Write another device's file, or use a device id that another copy is using. An earlier copy that was written again after a new password or kit (format.md, section 5) is only ever compared.
8. Save a result that was based on an earlier read of the saved vault. Under one lock per vault: read, change, save.
9. Skip a step of an upload (merging.md, section 9), treat a started upload as finished, or give the user a copy of the saved vault without marking it first (section 7).
10. Erase anything as a side effect of merging, or without the user asking for it.
11. Create an empty vault because an existing one could not be found or opened.
12. Move, delete or call damaged a stored object that it does not recognise.
13. Remove anything because a file is missing or old, or apply a large removal without asking (merging.md, section 8).
14. Say nothing about a changed master password or kit, or throw away the saved file from before that round while the user has not shown that the new one works, or set another one (merging.md, section 7, "Reports").
15. Delete a file of a removed device that it has not merged, or merge it, without asking (merging.md, section 6).
