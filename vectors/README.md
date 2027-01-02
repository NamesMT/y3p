# Test vectors

Files that any implementation of the y3p format can check itself against. The rules are in [`spec/`](../spec/README.md). If a vector and the spec disagree, one of them has a mistake: report it, and do not adapt to the vector.

> **Format version `0x0002`.** New cases can come, and an old one changes only if it was wrong or the format changes. [`spec/README.md`](../spec/README.md) says when that can happen.

## Form

One JSON file for each area, all in the same form:

```json
{ "format": "0002", "cases": [{ "name": "...", "input": {}, "expect": {} }] }
```

- `name` is unique in its file. If it starts with a file name and a number, like `format.md 12`, the case is an example from that section of the spec. In refused cases it says which step decides, if the spec numbers them. `step 4 before 6` fails both steps, and shows which comes first.
- `expect` has the results, or `{"error": "Damaged"}` with a name from the table of errors in the spec.
- Random bytes that a writer needs are in `input`, by the name of their field. With them it must give the same bytes as in `expect`. Several cases repeat a salt or nonce. Real software never does.
- Only a few inputs of Argon2id are different, so a slow implementation can keep the results.
- Everything is ASCII. Other characters are written as `\uXXXX`, because an editor could change them.

**Reading and writing.** A case that lists random bytes, or a value to write, is for both directions: write it, compare every value in `expect`, and read the result back. A case with a finished `slot`, `file`, `code` or `local_secret` in `input` is only for reading. If a case for writing is refused, the writer refuses it: do not write it and wait for the error of the reader.

### Values

| Value | In JSON |
|---|---|
| Bytes, ids, keys | Lower-case hex |
| Numbers that can have 64 bits: ticks, sequences, times, counters | Decimal strings |
| Other numbers | Numbers |

**Long values in parts.** Long bytes can be a string, one part, or an array of parts that are joined in order. A part is one of these:

| Part | Meaning |
|---|---|
| `"00ff"` | These bytes |
| `{"repeat": "07", "times": 32764}` | These bytes, so many times |
| `{"file_of": "format.md 12", "start": 0, "end": 528}` | Only in `file.json`: a part of `expect.file` of the case with that name, from byte `start` up to but not including byte `end` |

A `code` in `pairing.json` can be in parts of the first two kinds too. There they are text, not hex. Results can be in parts as well.

### CBOR values

Contents of a vault are shown in a form that JSON can hold and people can read:

| CBOR | JSON |
|---|---|
| Unsigned integer | Decimal string: `"5"` |
| Bytes | `h:` and hex: `"h:00ff"` |
| Text | `t:` and the text: `"t:Mail"` |
| Array | Array |
| Map | Object, with the keys as decimal strings |
| `true`, `false`, `null` | The same |

For example, `["0", ["5", "h:a1a1a1a1a1a1a1a1"], "t:Mail"]` is a field of kind 0 with the stamp of tick 5 by device `a1a1a1a1a1a1a1a1`, and the value "Mail". Sort map keys as numbers when encoding: a JSON reader can give them in another order.

**Shared contents** are the body map without its key 5, the notes, in this form. All of them are valid: with notes of a device that they do not name, they are a body that a reader accepts.

## Areas

### `cbor.json`

Section 7 of format.md. The names of refused cases have the step under "Decoding".

- `input.cbor` → `expect.value`, a CBOR value. Encoding the value gives the same bytes. One case, with the most items allowed, has an empty `expect`: the input is valid, and its value is too large to show.
- `input.utf16` → `expect.cbor`: a text to write, as UTF-16 code units like in `nfkc.json`. With an unpaired surrogate it is refused (section 8 of format.md).
- `input.a`, `input.b`, CBOR values in the form above and not hex → `expect.order`: whether `a` is `less` than, `equal` to or `greater` than `b`, by their encoded bytes.

### `nfkc.json`

Section 1 of codes.md: `input.text` is a master password, and `expect.password_bytes` is what goes into Argon2id. Two cases use Unicode 18.0.0. Two have `input.utf16` instead of the text: UTF-16 code units, 2 bytes each, big-endian, with an unpaired surrogate. They are for software whose texts can hold one. There is no case for `TooLarge`, which takes over 4 GiB.

### `kit.json`

Sections 2 and 3 of codes.md.

- `input.type`, `input.key` → `expect.code`, written, or refused. On the way, `hashed` is what the checksum is calculated from, and `checksum` its 2 bytes.
- `input.code`, as a user could type it → `expect.type` and `expect.key`.
- `input.random`, 4 random bytes → `expect.kit_id`.

### `totp.json`

Section 6 of codes.md. `input` has `secret`, `algorithm`, `digits`, `period` and `time_ms`. `expect` has `code` and `seconds_left`, and on the way `counter`, `mac`, `offset` and `number`, as in the steps there. One `time_ms` has more than 64 bits.

Cases with `input.shared` are about "The code of an entry": the shared contents of a vault, and the `id` of the entry. `expect` has only `code` and `seconds_left`.

### `password-slot.json` and `recovery-slot.json`

Section 4 of format.md: one slot. The step in a name is that of "Opening a slot". Before that comes the credential itself (section 6, "Opening one file", step 1).

| `input` | |
|---|---|
| `vault_id` | |
| `tick`, `device_id` | The stamp of the slot |
| `password`, `secret_key` | Text, and 16 bytes. Password slot only. In a case with `vault_key`, it is the secret key that belongs to that key and `vault_id` (section 2 of format.md) |
| `recovery_code` | Recovery slot only. `null`: the slot is empty |
| `vault_key`, `lock_key` | What the slot wraps |
| `setting`, `hash_salt` | For Argon2id. Password slot only |
| `slot_salt`, `nonce` | |
| `slot` | Only in cases for reading: the whole slot, with its 37 bytes before the contents |

| `expect` | |
|---|---|
| `hash` | Result of Argon2id. Password slot only |
| `root`, `wrap`, `check`, `aad` | As in the formulas of section 4 |
| `wrapped_keys` | 80 bytes |
| `slot` | The whole slot |

Opening the slot gives back `vault_key` and `lock_key`.

### `slots.json`

Steps 8 and 10 of reading a file (section 6 of format.md): `input.slots` are the slots bytes, without their length. `expect.slots` lists each slot with `type`, `slot_id`, `tick`, `device_id` and `contents`, in the order of the file, and `expect.fingerprint` is the slots fingerprint. The `contents` of a slot can be in parts. Writing the list gives the same bytes. The keys in these slots are not all real.

### `file.json`

Sections 3, 5 and 6 of format.md, up to step 14. What is in the contents does not matter here: only in the example they are CBOR.

| `input` | |
|---|---|
| `vault_key` | A key that the client holds |
| `vault_id`, `device_id`, `sequence`, `min_reader`, `file_salt`, `nonce` | Fields of the header |
| `slots` | The slots bytes, without their length |
| `contents` | The `L` bytes in the plain body, before the padding |
| `file` | Only in cases for reading |
| `place` | Only in cases for reading: the `vault_id` and `device_id` that the client expects. Without it, step 11 is skipped |
| `from_storage` | Only in cases for reading: `true` if the file comes from storage, where the limit is 4 MiB. In a round (merging.md, section 7), all that is left of the error is the report |

| `expect` | |
|---|---|
| `info`, `body_key` | Of the key derivation in section 3 |
| `file`, `fingerprint` | The whole file |
| `contents` | Of a file that was only read |

A `min_reader` above 1 is no error in this area. The largest files that can be written have only their `fingerprint` in `expect`. `slots` and `contents` can be in parts.

### `pairing.json` and `storage-update.json`

Section 4 of codes.md. The step in a name is that of the table under "Reading". The wanted purpose is the one of the file.

| `input` | |
|---|---|
| `password_random` | 10 random bytes that give the pairing password |
| `salt`, `nonce` | The setting for writing is always 1 |
| `contents` | The contents, as a CBOR value |
| `code`, `password` | Only in cases for reading: what the user typed. `code` can be in parts |
| `cbor` | In cases for steps 15 and later: the encrypted part, already opened. In most refused cases `contents` shows it as a CBOR value. With `password_random`, it takes the place of `contents`: the longest code that can be written, whose `expect` is empty, and one that is too long |
| `vault_key` | Only in `storage-update.json`, in cases with a whole code: the key of the unlocked vault, or `null` if there is none |
| `unlocked_vault` | Only for step 21: the id of the unlocked vault |

| `expect` | |
|---|---|
| `password` | As it is shown, with a dash |
| `cbor` | The encoded contents |
| `header` | The first 48 bytes |
| `hash`, `key` | Result of Argon2id, and of HKDF, which gets the hash and then, for a storage update, the vault key |
| `code` | The whole text |
| `contents` | Of a code that was only read, as a CBOR value |

### `local-secret.json`

Section 5 of codes.md. `input` has `vault_key`, `vault_id`, `device_id`, `purpose` (as text), `nonce` and `plain`. `expect` has `info`, `key` and `local_secret`. For reading, `input.local_secret` takes the place of the last two inputs.

### `passkey.json`

Section 7 of codes.md. `input` has `vault_id`, `secret` (what the passkey gives), `vault_key` and `nonce`. `expect` has `info`, `key` and `sealed_key`. For reading, `input.sealed_key` takes the place of the last two inputs.

Cases with `lock_key` in place of `vault_key`, or `sealed_lock_key` in place of `sealed_key`, are about the lock key (section 2 of lock.md). Their `secret` is what the passkey gives for the second input.

### `body.json`

Sections 8 and 9 of format.md. The step in a name is that of the table under "Checks".

- `input.cbor` is the CBOR of a genuine file, `input.min_reader` the minimum reader version in its header, and `input.device_id` its device id.
- If it is refused and still a CBOR value, `input.value` shows that value.
- `expect.value` is what the reader has after reading. With a minimum reader version of 1, that is everything, and writing it gives the same bytes. Above 1, what this version does not know is left out, and it cannot be written.
- `input.slots` → `expect.content_digest`: the content digest with these slots bytes.

Names that start with `newer` have a minimum reader version above 1.

### `fields.json`

Sections 1 and 3 of merging.md.

- `input.a`, `input.b` → `expect.joined`: fields as CBOR values. `b` joined with `a` gives the same.
- `input.history`, a field of kind 1 → `expect.current`, the stamp of the current version or `null`, `expect.replaced`, the stamps of all replaced versions in ascending order, and `expect.conflict`.
- `input.list`, `input.other`, lists as CBOR values → `expect.covers`, whether `list` covers `other`, and `expect.joined`.

### `merge.json`

Sections 4 and 5 of merging.md.

- `input.a`, `input.b` → `expect.merged`: shared contents.
- `input.a_slots`, `input.b_slots` → `expect.merged_slots`: slots bytes. Their keys are not real. In one case they are over 256 KiB together, which only a file with them must not be.

For all of these, also in `erase.json`: `b` merged with `a` gives the same, and merging the result with `a`, `b` or itself changes nothing.

The cases that start with `simulator` come from random runs with several devices, copies of them, backups and removed devices. Each was cut down to what its name says, so a name has everything that happens in it.

### `erase.json`

Section 5 of merging.md.

- `input.a`, `input.b` → `expect.merged`, as in `merge.json`.
- `input.files` → `expect.merged`: the first merged with the second, and the result with the third. Two cases have the same files in another order, and another result.

### `split.json`

Step 1 of `split(common)` in section 7 of merging.md: `input.shared` with the device ids `old` and `new`, and `common` → `expect.shared`.

### `sync.json`

Sections 1, 2 and 4 of sync.md. Here `null` in `expect` means that it is not allowed.

- `input.folder`, `input.vault_id`, `input.device_id` → `expect.object_key`, the name of the file.
- `input.listed`, a name from a list, with `folder` and `vault_id` → `expect.device_id`, or `null` for an unknown object.
- `input.address`, as a user could type it → `expect.address`, as it is used.
- `input.bucket`, with `address`, `path_style`, `folder` and `vault_id` → `expect.url`, exactly as it is sent: of the file of `device_id`, or without one of the list of files. `continuation` is the token for the next page.
- `input.method`, `url`, `headers`, `body` (hex), `region`, `key_id`, `secret` and `time_ms` → `expect.authorization`, the header. On the way, `canonical` is the canonical request and `to_sign` the string to sign. The three examples of AWS are from its documentation, and so is the login, which belongs to nobody.

## Areas with an open vault

The areas below begin with a vault that is open on a device, or make one. They have these forms in common.

### A file in parts

These files are too long to show, and their bytes do not matter. So a case lists what is in one, and the implementation writes it (format.md, section 5). All files are written with the vault key of format.md, section 12, and without any check beyond those of that section.

| Field | |
|---|---|
| `device_id`, `sequence` | Of the header |
| `salt` | One byte: 32 of it are the file salt, and 24 of it the nonce |
| `shared` | The shared contents, as a CBOR value |
| `notes` | Key 5 of the body, as a CBOR value |
| `slots` | The slots bytes, which can be in parts. Without it: a password slot with slot id 0, tick 1, device `a1a1a1a1a1a1a1a1`, and as contents the byte 1 and 184 zeros, then an empty recovery slot with the same id, tick and device |
| `vault_id` | Without it: that of format.md, section 12 |
| `min_reader` | Without it: 1 |
| `stored_as` | The device id under which storage has the file. Without it: `device_id` |
| `padding` | Makes a file long. Settings field 99 is added to `shared`: kind 0, the stamp of tick 1 by device `a1a1a1a1a1a1a1a1`, and a text with so many "x" |

Instead of these, a file can have its bytes: `file`, in parts, with `device_id`, where it was stored.

### An open vault

`input.vault` is the saved file in parts, with what is saved beside it (section 7 of merging.md, "The saved vault"):

| Field | |
|---|---|
| `mark` | The upload mark, `started` or `finished`. Without it: none |
| `removed` | `true` if this device was removed |
| `last_finished` | `content_digest`, `time_ms` and `repeats` of the last finished upload |

It is opened with the vault key, and the clock is checked with the next three. An error of a later step is the result. A vault with a minimum reader version above 1 opens read-only.

| `input` | |
|---|---|
| `time_ms` | The clock during the whole case. Without it: 0 |
| `storage_ms` | Storage time, if it is known |
| `clock_wrong` | `true`: the clock jumped (section 2 of merging.md), so it looks wrong |

**What changed.** `expect` has the `device_id`, `shared`, `notes` and `slots` of the vault afterwards, but each only if it is not what it was right after opening. So a case without `notes` says that no tick was taken.

### `site-passkey.json`

Sections 2 to 7 of [passkeys.md](../spec/passkeys.md). A website registers a passkey, then signs in after the vault has been saved and opened again. The client also exports the passkey with an approval.

- `create` and `sign_in` in the input are the two challenges. Both requests have the same `rp_id`, `origin`, `top_origin` (or `null`), `verified` and `prf` (zero to two byte strings). `verified` means that the client has the lock key. `open_vault_verifies`, if given, is the part of the request with that name. Only sign-in uses `backed_up`. Registration also takes `user_handle`, `user_name` and `display_name`.
- A native app on Android has `certificate`, the SHA-256 of its signing certificate, in place of `origin` and `top_origin`. A browser on Android has `create_hash` and `sign_in_hash`, its client data hashes, in place of the two challenges and `top_origin`. Its `client_data` in `expect` are empty.
- `random` gives the credential id, private key, prf secret, entry id and additional bytes for signing, in that order. The save uses its own salt and nonce.
- `expect.id` is the entry id. `secret` and `info` are the saved values of fields 17 and 257 in CBOR notation. `create` and `sign_in` have the bytes for the website, with the prf results in input order. `export` has the readable field, PKCS#8 private key, prf secret and counter mode.

### `clock.json`

Section 2 of merging.md. There are three forms:

- `input.last_tick` is notes 3 → `expect.tick`, the next tick, or `ClockExhausted`.
- `input.latest_dates` are the latest dates in notes 2 → `expect.clock_wrong`. `last_right` has the clock at the last check that found it right (`time_ms`), and the time that really passed since (`passed_ms`).
- `input.vault` → `expect.notes`, all of them after opening, and `expect.clock_wrong`.

### `edit.json`

Section 6 of merging.md. `input.do` has one edit → what changed, or the error. A field is `{"field": 7, "value": ...}`, and a website `{"address": "...", "value": ...}` with the value `null` to remove it. The passkey of a new entry is `{"passkey": [algorithm, credential id, RP ID, user handle, private key, prf secret or null, counter, user name, display name, date]}`: one edit, which writes the fields 17 and 257. Recovery codes of a website are `{"codes": [[id, text, used], ...]}`: field 18 gets the list, and each code with `true` a mark in field 258. An empty list writes empty text. `{"used_code": id}` marks one code. A value is a CBOR value, or a text in parts. Each edit that makes a slot has its random bytes, as in `password-slot.json`.

| `input.do` | |
|---|---|
| `add` | A new entry with this `id`, `type` and `changes` |
| `import` | A list of these, added in one change |
| `change` | The `changes` of the entry `id` |
| `pick` | A `version`, by its stamp, of a `field` of the entry `id` |
| `clear` | The history of a `field` of the entry `id` |
| `trash`, `restore`, `erase` | The id of the entry |
| `rename_vault`, `rename_device` | The name |
| `change_password` | `password`, `setting`, `hash_salt`, `slot_salt`, `nonce` |
| `new_kit` | `type` 1 or 2, as in codes.md, section 3, `random` for the kit id, and for type 1 `recovery_code`, `slot_salt` and `nonce` |
| `remove_device` | The id of the device. A round with its file came before, if there was one |
| `new_vault` | No vault is open before. All ids, keys, names and random bytes → the whole `shared`, `notes` and `slots` |

In `change_password` and `new_kit`, the user has shown the current master password, and the lock key is that of the example, `404142…5f`.

Two only look:

- `look_up_kit` → `expect.kit`: the item of the current kit in settings field 3, or `null` (format.md, section 8).
- `find`, a list of new entries → `expect.found`, for each one the answer to "which entries are there already": `{"error": ...}`, `{"same": id}`, `{"repeated": place in the list, from 0}`, `{"same_name": id}` or `"no"`.

### `lock.json`

Sections 3 to 5 of lock.md, in the form of `edit.json`. `input.lock_key` is the lock key of the vault, if the user gave a credential. `input.nonces` are what the values are sealed with, in the order in which they are sealed.

Histories 19 to 255 of an entry are secrets of a later version (format.md, section 8). This version seals, opens and compares them too, without knowing what they are.

| `input.do` | |
|---|---|
| `lock`, `unlock` | "Lock" and "Unlock for good": the id of the entry |
| `change`, `pick` | As in `edit.json` |
| `show` | The versions of a `field` of the entry `id` that the client shows → `expect.versions`: `[stamp, value]` for each, newest first, and `null` for a value that does not open. For field 17, `value` is what field 257 says of the passkey, and `null` also for one that cannot be used. For field 18, it is a list of `[id, text, used]`, with the marks that field 258 has now, and `null` also for a list without the right form |

### `key-search.json`

Section 6 of format.md, "Finding the key among several files". `input.files` are the files in storage, and the credential is `password` and `secret_key`, `recovery_code` or `vault_key`. `code` is what a pairing code says: `slots_fingerprint`, and sometimes `known`, below → `expect.vault_key`. In all cases the files are of the vault of format.md, section 12, and what opens a file is not in question afterwards.

### `remember.json`

Section 7 of merging.md, "Remembering files": a round of `input.vault` with `input.files`, in their order → `expect.known`, notes 2 afterwards.

### `round.json`

Sections 7 and 8 of merging.md: one round.

| `input` | |
|---|---|
| `files` | The files that were read from storage |
| `listed` | The device ids in storage's list. Without it, the list is not known |
| `new_id` | The id that a split takes |
| `answers` | What the client asked in this round before: the `id` of the entry, whether it was `shown` as `trashed` or `erased`, and `keep`, `true` for **Keep them** |
| `wanted` | Removed devices whose files the user wants merged |

| `expect` | |
|---|---|
| `outcome` | `complete`, `waits` (section 8), `removed` (steps 1 and 4) or `refused`, with the `error` |
| `reports` | Each is an array: the name, and what is in brackets in the table of reports. They are in ascending order of their JSON text, only so that they can be compared |
| `asked` | What the client has to show: `[entry id, "trashed" or "erased"]` |
| `save` | `file`: a new file is saved. `state`: only what is beside the file. `nothing` |
| `repeats` | If they are all that is saved |

What changed is also there after a round that is not complete. An error alone means that no round began.

Cases with `input.old_slots`, a file in parts, are about "Which files are still old" → `expect.old_password`, `expect.old_kit`.

### `restore.json`

Section 10 of merging.md. `input.files`, `listed`, `code` and the credential are those of `key-search.json` and `round.json`, and `backup` in their place is the file to restore. `device_id` and `device_name` are the new device. `code.known` is key 5 of the pairing code, as `[device id, sequence, short fingerprint]`.

`expect` has the whole `shared`, `notes` and `slots` of the new vault, before it is saved, and `reports`. `not_removed` has the devices whose removal the restored vault does not keep. `read_only`: the backup is only shown.

### `upload.json`

Section 9 of merging.md, section 14 about the notice, and the steps before a pairing code (codes.md, section 4). `input.stored` is this device's own file as storage gives it now. Without it, storage says that there is none.

| `input.do` | `expect` |
|---|---|
| Nothing | `upload`: `no`, `now`, `{"after": time}` if an automatic upload waits until then, `too large` or `removed` |
| `check` | Step 1. `next`: `continue`, `round`, or the report with which it stops |
| `start` | Step 2: what changed, and the `mark` |
| `finish` | Steps 2 to 4: the same, and `last_finished` |
| `export` | "Exporting": what changed, and the `mark` |
| `pairing` | Keys 4 and 5 of the code: `slots_fingerprint`, and `known` as in `restore.json` |
| `moved`, `fresh_keys` | `notice`: the notes of the file with the notice, and `next`: those of the file after it |

### `compare.json`

Section 12 of merging.md. `input.copy` is the other copy, a file in parts. With another `vault_id`, it is a vault from which this one was made.

- Without `picks`, `expect.differences` lists the entries: the `id`, `here` (`live`, `trash`, `erased` or `missing`), `can_take`, and for an entry that is here its `fields`, which are empty if only something unknown differs. Each of these is a `field` or an `address`, for a history with the `version` in the copy, and `earlier` with the newest version here that has this value. For used recovery codes it is only `{"field": 258}`. `expect.mark` is the mark of the copy as a backup. `expect.unknown_in` has `vault` or `copy` for each that holds something unknown outside of its entries (format.md, section 10), and is missing if none does.
- With `picks`, each with an `id` and `fields` in the same form, or without these for the whole entry → what changed.
- `input.lock_key` and `input.copy_lock_key` are the lock keys of the open vault and of the copy, if the user gave a credential for it (section 6 of lock.md). Both are given also when it is the same key: a side without one has none. `input.nonces` are what the values that are brought back are sealed with, in their order.
- `input.mark` without a copy is a mark, as a CBOR value: `expect.important` are the ids of the entries with that answer, and `expect.others` is how many have another change.

### `copy.json`

Section 13 of merging.md. `input.vault` is the target, and `input.source` the other vault. `ids` are the picked entries, or without it all of them, and `with_trash` says that those in the trash go along. `new_ids` are the new random ids, in the order of the copied entries. Without it, the ids are kept. `lock_key` and `source_lock_key` are the lock keys of the target and of the source, if the user gave a credential (section 7 of lock.md), and `nonces` are what the values are sealed with, in their order.

`expect` has what changed in the target, `copied` with pairs of the old and the new id, `left` with the entries that were not copied, and `conflicts` with the ids in the source of those that had one.

## Missing

The cases for reading a setup key (codes.md, section 6) are in [`crates/y3p-import/tests/files/base32.json`](../crates/y3p-import/tests/files/base32.json), because all our readers of setup keys share them.

Some rules cannot have a vector: comparing in constant time, `OutOfMemory` and `RandomFailed`. Others would need a very large file: a password over 4 GiB, and merged contents with over 4,000,000 CBOR items. What a client does between these steps, such as locks, questions and what it saves together, is not here either.

## Making them

```sh
cargo run -p y3p-vectors              # write the files again
cargo run -p y3p-vectors -- --check   # fail if that would change one
```

Never edit a JSON file by hand. The cases are in `crates/y3p-vectors`, and `crates/y3p-core/tests/vectors.rs` tests the Rust core with them.
