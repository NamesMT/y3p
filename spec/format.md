# Vault format

> **Format version `0x0002`.** [README.md](README.md) says how it can change.

## 1. Basic values

| Term | Meaning |
|---|---|
| `a \|\| b` | The bytes of `a` followed by the bytes of `b` |
| Text in `"quotes"` inside a formula | Its ASCII bytes, without a length or final zero |
| `P` | The label prefix: the 6 ASCII bytes `y3p/1/`. `P"file"` means `y3p/1/file` |
| Number | Unsigned. Outside CBOR it is big-endian with a fixed width. CBOR has its own encoding (section 7) |
| Byte order | Two byte strings are compared byte by byte, as unsigned numbers. If one ends first and all its bytes are equal, the shorter one is smaller |
| **Vault id** | 16 random bytes, the same in every file of the vault |
| **Device id** | 8 random bytes. Each copy of a vault that saves changes has its own |
| **Entry id** | 16 bytes. Random |
| **Slot id** | 16 bytes |
| **Sequence** | 1 to 2^64−1. A device's first sealed file has 1, and each later one has exactly 1 more than the saved file that it replaces. So a file that was sealed but not saved does not count. If there is no next one, refuse with `ClockExhausted` |
| **Tick** | 1 to 2^63−1. A device's position in the order of all changes. merging.md, section 2 says how to choose one |
| **Stamp** | A tick and the device id that made it. Compared by tick, then by device id in byte order |
| **List** | Short for "list of seen edits": at most one tick per device id. It **covers** a stamp if it has a tick for the stamp's device that is equal or greater |
| **Date** | Milliseconds since 1970-01-01 00:00 UTC, 0 to 2^64−1. Calculations with dates must not overflow |
| **Day** | Whole days since 1970-01-01, 0 to 2^64−1. Calculations with days must not overflow, for example when a reader converts them to milliseconds |
| **Fingerprint** | SHA-256 of a whole file, 32 bytes |
| **Short fingerprint** | The first 8 bytes of a fingerprint |
| **Place** | The vault id and device id a client expects, from where it found the file |

1 KiB is 1,024 bytes and 1 MiB is 1,048,576 bytes.

## 2. Algorithms and keys

| Use | Algorithm |
|---|---|
| Hash | SHA-256 |
| Password hash | Argon2id, version `0x13`, 1 lane, 32-byte output, 16-byte salt, no secret or associated data |
| Key derivation | HKDF with SHA-256 (RFC 5869), always 32 bytes of output |
| Encryption | XChaCha20-Poly1305 (draft-irtf-cfrg-xchacha-03): 32-byte key, 24-byte nonce, 16-byte tag after the encrypted bytes |

- `extract(salt, ikm)` and `expand(root, info)` are the two halves of HKDF. `HKDF(ikm, salt, info)` is `expand(extract(salt, ikm), info)`. An empty salt means zero bytes of salt, which RFC 5869 defines to equal 32 zero bytes.
- `seal(key, nonce, aad, plain)` gives the encrypted bytes and tag. `open` is the reverse and fails if anything was changed. `aad` is the authenticated data.
- Salts and nonces come from a cryptographically secure random source.

**Argon2id settings.** This version knows no others. A reader never hashes with another one: it gives an error *before* hashing or reserving memory.

| Setting | Memory | Passes | Use |
|---|---|---|---|
| 1 | 65,536 KiB | 3 | Default |
| 2 | 32,768 KiB | 6 | Devices short of memory |

| Key | Bytes | Where it is |
|---|---|---|
| **Vault key** | 32, random | Encrypts every file of the vault. Stored only in wrapped (encrypted) form in slots |
| **Lock key** | 32, random | Encrypts the secrets of locked entries once more (lock.md). Wrapped together with the vault key, and never held by an open vault |
| **Secret key** | 16, calculated from the vault key | Needed with the master password. On each device, in a strict kit and in pairing codes. Not in vault files |
| **Recovery code** | 16, random | Opens the vault alone. Only in a normal kit, never stored |

The **master password** is text chosen by the user. codes.md, section 1 turns it into `password bytes`.

```text
secret key = the first 16 bytes of HKDF(ikm: vault key, salt: empty, info: P"secret" || vault id)
```

So whoever has the vault key also has the secret key, and the secret key says nothing about the vault key. It stays the same as long as the vault key does. An open vault always calculates it, and never takes it from a file: otherwise somebody who once had the vault open could replace it with one forged file, and the next new master password would not open the vault.

## 3. File layout

| Offset | Bytes | Field |
|---|---|---|
| 0 | 4 | Magic: ASCII `Y3PV` = `59335056` |
| 4 | 2 | Format version: `0002` |
| 6 | 1 | Object type: 1 = vault file |
| 7 | 16 | Vault id |
| 23 | 8 | Device id |
| 31 | 8 | Sequence |
| 39 | 2 | Minimum reader version. This version of the format writes 1 |
| 41 | 32 | File salt, random |
| 73 | 24 | Nonce, random |
| 97 | 4 | `n`, the length of all slots in bytes |
| 101 | `n` | Slots |
| 101 + `n` | rest | Encrypted body, ending with its 16-byte tag |

A locally saved vault, a copy in storage and an exported backup are all this same file. The **header** is everything before the encrypted body, including the slots.

```text
body key = HKDF(ikm: vault key, salt: file salt, info: P"file" || vault id || device id || sequence)
body     = seal(body key, nonce, aad: header, plain body)
```

The sequence is 8 bytes in `info`.

**Plain body:** `L` (4 bytes), then `L` bytes of CBOR (section 8), then zero bytes up to the next multiple of 32,768. If `4 + L` is already a multiple, nothing is added.

| `L` | Plain body | Encrypted body with tag |
|---|---|---|
| 0, 1 or 32,764 | 32,768 | 32,784 |
| 32,765 | 65,536 | 65,552 |

(`L` = 0 is a valid container, but its contents are refused, because empty input is not CBOR.)

## 4. Slots

A **slot** holds the vault key and the lock key, wrapped with one way of unlocking. The **slots bytes** are the `n` bytes above, without their length. The **slots fingerprint** is SHA-256 of the slots bytes.

| Bytes | Field |
|---|---|
| 1 | Type |
| 16 | Slot id |
| 8 | Stamp: tick |
| 8 | Stamp: device id |
| 4 | Length of the contents alone |
| any | Contents |

- Slots are in ascending order of (type, slot id), without repeats.
- Every file has exactly one slot of type 1 and exactly one of type 2, both with slot id 16 zero bytes.
- Every other type, including 0, is unknown. Its slot id and contents can be anything. Unknown slots are kept, merged and written again unchanged. A removed slot of a later type stays, with empty contents.

**Type 1, password: 185 bytes.**

| Bytes | Field |
|---|---|
| 1 | Argon2id setting, 1 or 2 |
| 16 | Hash salt, random |
| 32 | Slot salt, random |
| 24 | Nonce, random |
| 80 | Wrapped keys |
| 32 | Check |

If the contents are empty, or their first byte is not 1 or 2, it is a **password slot of a later version**. This version never makes one. It keeps, merges and writes it like an unknown slot, whatever its length, but its slot id is 16 zero bytes like that of any other of type 1. An empty one means that no master password opens this vault.

**Type 2, recovery: 168 bytes, or 0 bytes.** Empty means that no recovery code opens this vault. That is the case with a strict kit, or without any kit.

| Bytes | Field |
|---|---|
| 32 | Slot salt, random |
| 24 | Nonce, random |
| 80 | Wrapped keys |
| 32 | Check |

```text
password slot:
  hash  = Argon2id(password bytes, hash salt, setting)
  root  = extract(salt: slot salt, ikm: hash || secret key)            48 bytes of ikm
  wrap  = expand(root, P"password/wrap"  || vault id)
  check = expand(root, P"password/check" || vault id)

recovery slot:
  root  = extract(salt: slot salt, ikm: recovery code)                 16 bytes of ikm
  wrap  = expand(root, P"recovery/wrap"  || vault id)
  check = expand(root, P"recovery/check" || vault id)

both:
  aad          = format version (2) || slot type (1) || slot id (16) || vault id (16)
                 || stamp tick (8) || stamp device id (8) || setting (1)            52 bytes
  wrapped keys = seal(wrap, nonce, aad, vault key || lock key)
```

The setting byte in `aad` is 0 for a recovery slot. Creating or replacing a slot gives it a new stamp, new salts and a new nonce. Sealing a file copies the bytes of all other slots, including their stamps.

**Opening a slot.** The credential comes first: a secret key or recovery code that does not have 16 bytes gives `InvalidValue` (section 6, "Opening one file", step 1). Then these steps, and the first failure wins.

1. Password slot of a later version: `NeedsNewerVersion`. Nothing is hashed. Recovery slot with empty contents: `WrongCredential`.
2. Calculate `check` and compare it with the stored one in constant time. Different: `WrongCredential`.
3. Open the wrapped keys. Failure: `Damaged`. The credential was right, but the slot was changed.

**Limits.** They count whole slots, including their 37 bytes before the contents.

| Limit | Applies when | Error |
|---|---|---|
| 256 KiB for all slots | Reading, and after merging | `TooLarge` |
| 16 KiB for one slot, 64 KiB for all | Adding a slot | `TooLarge` |

Replacing slot 1 or 2 is not adding. This version never adds a slot, so the second row is for later types. A reader does not check it.

## 5. Writing a file

1. Refuse with `ReadOnly` if the vault was opened read-only.
2. Take the next sequence. The minimum reader version is 1.
3. Encode the contents (section 8), with this device's notes as merging.md describes.
4. Take a new file salt and nonce. Build the header, the plain body and the encrypted body.
5. If the slots are over 256 KiB, the file is over 16 MiB (16,777,216 bytes), or the contents have over 4,000,000 CBOR items, refuse with `TooLarge`. For this, count the contents as if notes 7 were `[2^64−1, 32 bytes]`, the longest that it can be, also if it is shorter or missing. So an upload that finishes can always be noted.
6. Read the result back with the vault key and all checks of sections 6 and 8. If that fails, give that error.
7. Only now replace the saved vault. After any failure the saved vault stays as it was.

A file over 4 MiB (4,194,304 bytes) is saved and still receives changes, but it is never uploaded.

### Writing an earlier copy again

A client can keep earlier files of a vault on its device, to compare them with the vault (merging.md, section 12). Each one opens with the master password and the kit of its time. So when the user changes one of these, the client writes every such copy again, in the transaction that saves the vault:

1. Open the copy with the vault key of the open vault and any device id: steps 1 to 14 of section 6. A file of another vault gives `WrongPlace`.
2. Write a file with the vault id, device id, sequence and minimum reader version of the copy, **the slots of the open vault**, a new file salt and nonce, and the same `L` bytes of contents. They are not decoded, so nothing is lost that this version does not know. For the size, the limits of step 5 hold for the contents as they are. This also works if the open vault is read-only, because it does not change.
3. Read the result back: steps 1 to 14 of section 6.

A copy for which this fails is deleted, because the old password or kit still opens it. The client says so.

The same holds when a round brings a new password or kit from another device (`PasswordChanged` or `KitChanged`), but not before the user is safe from being locked out. merging.md, section 7, says when.

The result has the vault id, device id and sequence of another genuine file, but another fingerprint. Another device would take it for the file of a copied device (merging.md, section 7). So it is only ever opened to compare it. It is never exported, uploaded, merged, or used as the saved vault.

This does nothing about files that have left the device: an exported backup still opens with the master password and the kit of its time.

## 6. Reading a file

Everything is hostile until step 13 succeeds. Declared lengths are checked before memory is reserved. First failure wins.

| Step | Check | Error |
|---|---|---|
| 1 | The file is at most 16 MiB | `TooLarge` |
| 2 | The first 4 bytes are `Y3PV`. If the file is shorter, compare the bytes it has | `UnknownFormat` |
| 3 | At least 6 bytes | `Damaged` |
| 4 | Format version is `0002` | `UnknownFormat` |
| 5 | At least 7 bytes | `Damaged` |
| 6 | Object type is 1 | `NeedsNewerVersion` |
| 7 | At least 101 bytes. Sequence and minimum reader version are not 0 | `Damaged` |
| 8 | `n` is at most 262,144 | `TooLarge` |
| 9 | File length − 101 − `n` − 16 is a multiple of 32,768 and at least 32,768 | `Damaged` |
| 10 | The slots fill exactly `n` bytes, are in order without repeats, each tick is 1 to 2^63−1, there is exactly one slot of type 1 and one of type 2 with a zero slot id, and their contents have the lengths in section 4, except for a password slot of a later version | `Damaged` |
| 11 | If the client expects a place: vault id and device id match it | `WrongPlace` |
| 12 | The client has the vault key, or gets it from a slot (below) | see below |
| 13 | The body opens with the body key | `Damaged` |
| 14 | `4 + L` is at most the length of the plain body, the plain body is the smallest multiple of 32,768 that is at least `4 + L`, and all padding is zero | `Damaged` |

So an empty file is `Damaged`, and so is one that was cut short at any point.

No device uploads more than 4 MiB (section 11). A client therefore does not open a file **from storage** that is larger, and can stop a download right after 4 MiB. It does steps 2 to 6 with the first 7 bytes, and their errors stay, also for a file over 16 MiB. A file that passes these steps is `TooLarge`. A saved vault or a backup can have 16 MiB.

After step 14 the file is **genuine**: someone with the vault key made it. Only then does the client look at the minimum reader version, use its slots for merging, and read its contents (section 8). Before that, it uses the slots only to look for the vault key.

A backup that the user picks has no expected place, so step 11 is skipped.

### Opening one file

For a device's own saved vault, or one backup.

1. Turn the credential into bytes, with the errors of codes.md. A secret key or recovery code given as bytes must have 16, and a held vault key 32: otherwise `InvalidValue`. The password is checked before the secret key, so one that is too short gives `PasswordTooShort` also with a secret key of a wrong length.
2. Do steps 1 to 11.
3. Get the vault key: with a master password and secret key from slot 1, with a recovery code from slot 2, or directly if the client already holds it.
4. Do steps 13 and 14, then read the contents.

Any failure gives its own error. A held vault key that does not fit gives `Damaged` in step 13.

### Finding the key among several files

For a new device that joins and has no saved vault. Any header may be forged, so one bad file must not stop the search, and the work is limited. There is at most one file per device id; more than one is `InvalidValue`.

1. Turn the credential into bytes, as above.
2. Do steps 1 to 11 for each file. Drop files that fail, and those over 4 MiB. If none is left, refuse with `NotFound`.
3. Take from each file the slot that fits the credential. Files whose slots have equal stamps *and* equal contents form one group. A file is **expected** if the pairing code's slots fingerprint equals its slots fingerprint.
4. Order the groups: those with an expected file first, then the greater stamp first, then the greater contents (byte order) first. Order the files the same way: by group, then expected files first, then by device id ascending.
5. Use only the first 64 files in this order. Drop groups that have no file left. With a master password, open only the slots of the first 16 groups. The files of the other groups are still tried in step 6.
6. For each of these groups in order, open its slot once. If that fails, also with `NeedsNewerVersion`, go on with the next group. If it gives a vault key, try steps 13 and 14 and then the contents with this key on each of the files kept in step 5, in order. The first file that succeeds, with minimum reader version 1, ends the search.
7. If no file succeeded, the first of these that applies is the error:
   1. `NeedsNewerVersion` if a file was genuine with a minimum reader version above 1, its contents gave `NeedsNewerVersion`, or a slot did in step 6. The master password can be right then, but only a later version can tell
   2. `TooLarge` if step 5 left out a file or a group's slot
   3. `Damaged` if a check value in a slot matched
   4. `StorageChanged` if there is a pairing code and no file was expected in step 3. This says only that no readable file in storage fits the code, not that the credential is right
   5. `WrongCredential`

A client that already holds the vault key skips the groups, orders the files by expected first and then device id, and gives `Damaged` in place of the last two errors.

Once the vault key is known, every file from step 2, also those beyond the first 64, is opened with it. Those that fail are reported and ignored. Only then are the current slots decided, by merging.

## 7. CBOR

Contents are CBOR (RFC 8949) in its core deterministic encoding (section 4.2.1), limited to this subset:

| Item | First byte | Notes |
|---|---|---|
| Unsigned integer | `00` to `1B` | 0 to 2^64−1 |
| Bytes | `40` to `5B` | |
| Text | `60` to `7B` | Valid UTF-8: no overlong forms, no surrogates, nothing above U+10FFFF. Not normalised |
| Array | `80` to `9B` | |
| Map | `A0` to `BB` | Keys are unsigned integers in ascending order without repeats |
| `false`, `true`, `null` | `F4`, `F5`, `F6` | |

Numbers and lengths use the shortest form. Everything else is refused: negative numbers, tags, floats, `undefined`, other simple values, indefinite lengths, and anything after the one top-level item.

**Decoding.** Read items from the first byte to the last. At each item, first failure wins:

1. No byte left: `Damaged`.
2. This is item number 4,000,001: `TooLarge`. Every item counts as one: each array and map itself, each map key, and everything inside them.
3. The first byte is not allowed (a map key must be an unsigned integer), the number is cut short, or it has a shorter form: `Damaged`.
4. Bytes or text: more bytes declared than are left, or text that is not valid UTF-8: `Damaged`.
5. Array or map: nested deeper than 16: `Damaged`. The outermost array or map has depth 1. Items that are not arrays or maps have no depth.
6. Array: more items declared than bytes left: `Damaged`. Map: twice the declared pairs is more than the bytes left: `Damaged`.
7. A map key that is not greater than the key before it: `Damaged`.

After the top-level item, any byte left over: `Damaged`.

Step 6 is more than a shortcut, because it decides the error near the limit of step 2. If item 4,000,000 is a map that declares 2 pairs, and 3 bytes are left, that is `Damaged`. Without twice the pairs it would be the `TooLarge` of the next item.

A declared count is never used to reserve memory. Lists grow as items are really decoded. If that fails: `OutOfMemory`.

**Encoded value** means the CBOR bytes of a value. Comparing two values always means comparing their encoded bytes in byte order. For text this puts shorter before longer: `"b"` is `6162` and `"aa"` is `626161`, so `"aa"` is greater.

## 8. Contents

In this section `{1: x}` is a CBOR map, `[x, y]` an array, `...` a repetition, and "bytes(8)" a byte string of 8 bytes. A map with other keys than listed is refused as described under "Checks".

### Building blocks

| Name | Encoding |
|---|---|
| Stamp | `[tick, device id bytes(8)]` |
| List | `[[device id bytes(8), tick], ...]` |
| Record | `{field number: field, ...}` |
| Collection | `[[id bytes, record], ...]` |

**Order.** Every array that is keyed by an id or key (lists, collections, entries, erased entries, items) is in ascending order of the *encoded* key, without repeats. For ids of equal length that is plain byte order. Versions in a history are in ascending order of stamp, without repeats. That is the order of their encoded stamps too.

**Fields.** The first number of a field is its kind. The kind decides how it merges (merging.md, section 3).

| Kind | Encoding | Use |
|---|---|---|
| 0 single | `[0, stamp, value]` | One value, newest wins |
| 1 history | `[1, cleared list, [[stamp, value, seen list], ...]]` | Keeps older and conflicting versions |
| 2 mark | `[2, value]` | Permanent, once set |
| 3 items | `[3, [[key, stamp, value or null], ...]]` | A set. `null` means removed |

Keys and values are any CBOR value unless a table below says more.

### Body

```text
{1: settings record,
 2: devices,          collection; the id is a device id, bytes(8)
 3: entries,          [[entry id bytes(16), entry], ...]
 4: erased entries,   [[entry id bytes(16), list], ...]
 5: notes,
 16 and up: unknown collections}
```

Keys 1 to 5 are always present, also when empty.

- **Shared contents** are everything except key 5. All devices end up with the same ones.
- **Notes** belong to the device that wrote the file. They are never merged.

**Entry:** `{1: type, 2: included list, 3: record, 4: [trash date, trash list]}`. Key 4 is present only if the entry was ever put in the trash. The **included list** covers every edit the entry contains, also edits whose values were replaced since.

Entry types: 1 code, 2 password, 3 token. Every other number is an unknown type.

### Known fields

"Text or null" means both are valid. Items can always be `null` as well (removed), except in field 258.

**Settings** (body key 1). There is no field 2: like every unknown number, it is kept and not used.

| Field | Kind | Value |
|---|---|---|
| 1 vault name | single | text |
| 3 kits | items | key: bytes(32), SHA-256 of the contents of the recovery slot that belongs to the kit. Value: `[kit id, type 1 normal or 2 strict, created date]`. The kit id is text of exactly 4 symbols from the row in codes.md, section 2 |

The **current kit** is the item in field 3 whose key matches the current recovery slot and whose value is not `null`. A strict kit has an empty recovery slot, so its key is SHA-256 of nothing, `e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855`. If no item matches, there is no kit. Items of older kits stay, except that a new strict kit replaces the item of an earlier strict one, which has the same key. Both have the same kit code, so both work.

**Device** (collection in body key 2)

| Field | Kind | Value |
|---|---|---|
| 1 name | single | text |
| 2 added | single | date |
| 3 newest format version it can read | single | 0 to 65,535. This version writes 2 |
| 4 removed | mark | `[sequence, short fingerprint bytes(8), date]`: the newest known file of the device (merging.md, section 6), and when it was removed. Sequence 0 and 8 zero bytes if there is none. Sequence 0 is valid only with 8 zero bytes |

**Entry record** (entry key 3)

| Field | Kind | Value | Used by types |
|---|---|---|---|
| 1 name | single | text or null | 1, 2, 3 |
| 2 account | single | text or null | 1, 2, 3 |
| 3 icon | single | text or null | 1, 2, 3 |
| 4 icon hue | single | 0 to 359, or null | 1, 2, 3 |
| 5 notes | history | text, or sealed | 1, 2, 3 |
| 6 one-time code | history | `[secret bytes, algorithm, digits, period]`, or sealed | 1, and 2 (below) |
| 7 password | history | text, or sealed | 2 |
| 8 token | history | text, or sealed | 3 |
| 9 token expiry | single | day, or null | 3 |
| 10 websites | items | key: address, text, see "Website addresses" below. Value: 0 this address only, 1 and subdomains | 1, 2 |
| 16 locked | single | 0 or 1, see lock.md, section 4 | 1, 2, 3 |
| 17 passkey | history | `[algorithm, credential id, RP ID, user handle, private key, prf secret, counter]`, or sealed. See "Passkeys of websites" below | 2 |
| 18 recovery codes | history | `[[id bytes(16), text], ...]`, or sealed. See "Recovery codes of websites" below | 1, 2 |
| 257 passkey to find | single | `[algorithm, credential id, RP ID, user handle, user name, display name, created date]` | 2 |
| 258 used recovery codes | items | key: the id of a code, bytes(16). Value: 1 | 1, 2 |

A **sealed** value is a byte string of 104 bytes or more whose length minus 40 is a multiple of 64 (lock.md, section 3).

One-time code: the secret is 1 to 128 bytes. Algorithm 1 is SHA-1, 2 SHA-256, 3 SHA-512. Digits are 6 to 8. The period is 1 to 300 seconds.

**Icon:** the name of a built-in symbol, or one letter or emoji.

- One letter or emoji is one character as people count them, however many code points it has. It is shown as it is.
- The names, and what the pictures show: `code` (the brackets `< >`), `cloud`, `chat` (a speech bubble), `mail` (an envelope), `box` (a package), `bank` (a building with columns), `cart` (a shopping cart), `game` (a game controller), `home` (a house), `key`, `shield`, `globe`, `star`. A later version may add names, always of two or more letters from `a` to `z`, but never changes or removes one.
- For `null` or a missing field, a reader shows the first letter of the entry's name. It does the same for any text that it does not know, and keeps that text.

**Icon hue:** a hue of the colour space OKLCH, in degrees. `null` or a missing field means grey. How a client gets its colour from the hue, with which lightness and strength, is up to the client.

- An entry of any type, also an unknown one, may hold any of these fields, because merging can combine two types. The last column says which ones a client uses.
- A **password with a one-time code** has type 2 and field 6. This version never writes the code of such an entry with a new value, but a later one can. So a client already shows the code, compares it and copies it (merging.md, sections 6, 12 and 13).
- A client never writes field 17 or 257 into an entry that exists already, except for a version of field 17 that the entry has (merging.md, section 6).
- No field is required. A missing field, or a `null` name, is shown as empty.
- The device id in a stamp or list need not have a device record. A reader never refuses a file because of that.
- Any other field number, in any record, is an **unknown field**. It only has to be a well-formed field of kind 0 to 3, except for an unknown secret (below). The same is true for every field in an unknown collection, whose ids can be bytes of any length.
- Text is stored exactly as given, without normalisation.
- Text that is not valid Unicode, for example with an unpaired surrogate, is never written: `InvalidValue`, before any other check. This is true for every text that a user or a client gives: names, notes, addresses, keys of items, storage settings and master passwords. Many programming languages replace such a character without a word, and would store something else than what was given.

### Passkeys of websites

A **passkey of a website** signs the user in there without a password. In this format, "passkey" alone is the one that unlocks a vault (codes.md, section 7). passkeys.md says how one is made and what it signs.

**Each one is an entry of its own,** or belongs to a password that was added in the same step, for example from another app. It is written when the entry is made, and never changed. So every version in the history of field 17 is the same passkey, and no merge, no choice between versions and no cleared history can lose one. A second passkey for the same account is a second entry.

| Part | Encoding |
|---|---|
| Algorithm | 1 to 65,535. 1 is ES256: ECDSA with P-256 and SHA-256. A reader keeps all others, and never signs with them |
| Credential id | 1 to 1,023 bytes |
| RP ID | text of 1 to 253 bytes: the domain of the website |
| User handle | 0 to 64 bytes. Empty: only its credential id finds the passkey |
| Private key | For ES256: bytes(32), the number, most significant byte first. For others: 1 to 4,096 bytes |
| Prf secret | bytes(32), or `null` |
| Counter | 0: always zero. 1: the time in seconds |
| User name, display name | text, as the website gave it |
| Created date | date |

- Field 17 is a secret. Field 257 is none and stays readable in a locked entry, like the name, the account and the websites. It says which passkey the entry has, so that the client can offer it.
- The two **fit each other** if algorithm, credential id, RP ID and user handle are the same. Only then does a client use or show the passkey. So whoever changes field 257 cannot move a passkey to another website.
- A passkey that does not fit, or has not the form above, is unreadable: `InvalidContents` when it is used. The file is still valid ("Values of secrets" below). Field 257 is checked like fields 1 to 10.

### Recovery codes of websites

Many websites give a list of codes for signing in without the second step, mostly each for one use. They are no recovery kit: that opens a vault (codes.md).

Field 18 has the codes that are kept, in the order of the website. Field 258 says which of them were used.

- There is at least one code. Each has an id that no other code in the list has, and a text that is not empty. "No codes" is empty text in place of the list.
- **Only the id says which code is meant,** also if two codes have the same text. The client takes 16 new random bytes for each code that the user adds. It keeps the id of a code whose text stays the same, also when the user moves it, or adds and removes others. A code with another text is a new one.
- A code is used if field 258 has its id, in every version of field 18. The client writes an item only when the user says that the code was used, and never for one that was not. No edit changes or removes an item. To take a mark back, the client writes the list again with a new id for this code.
- Field 18 is a secret. Field 258 is none and stays readable in a locked entry. It says how many codes were used and when, but not which texts.
- A list without this form is unreadable, as with field 17: `InvalidContents` when it is used, and the file is still valid ("Values of secrets" below). Field 258 is checked like fields 1 to 10.

So two devices can use different codes at the same time, and both marks stay when they are merged. An old copy cannot undo one. If two devices type the same list at the same time, that is a conflict between two lists with other ids, and a mark counts only for its own list. The client shows both lists with their marks before the user picks one. Only the website knows whether a code still works: a mark can be missing, for example after a backup was restored.

### Unknown secrets

The field numbers 17 to 255 of an entry are for secrets that every version locks, also those that it does not know. This version knows fields 17 and 18. An unknown field with a number from 19 to 255 is an **unknown secret** if it is a history, in an entry of any type, also an unknown one.

- The value of a version is any CBOR value, or a sealed one. A byte string is always a sealed value, and must have the form above. Byte strings inside of an array or a map are values like any other.
- A single, a mark or a set of items with a number from 19 to 255 is no secret, and has no such rule. Neither has a field with any other unknown number, whatever its kind, or a field of a record that is not an entry.
- The **secret fields** of an entry are the fields 5 to 8, 17, 18 and its unknown secrets. lock.md says how they are joined, sealed and opened.
- An unknown secret is still an unknown field. So what this text says about unknown fields holds for it too: this version never shows its value, and changes it only to seal it or to unlock the entry for good.

The numbers end at 255 because a sealed value is bound to its field number in one byte (lock.md, section 3).

### Values of secrets

**The value of a version in a history with a number from 17 to 255 never makes a file invalid,** except for a byte string without the form of a sealed value. A version of y3p that knows the field, and finds another value there than it expects, plain or after opening, treats it as one that does not open: `InvalidContents` when it is used. It keeps the value, merges it, seals it and copies it like any other, and everything else in the vault works. This holds for every version, also with a higher minimum reader version, and in this one for fields 17 and 18.

### Website addresses

A client writes the key of field 10 only in this form. A reader accepts any text there, and editing does not check the form: a wrong one only matches nothing.

- `scheme://host` or `scheme://host:port`, as the [URL standard](https://url.spec.whatwg.org/#origin) serialises an origin: lower case, internationalised names in punycode, IPv6 addresses in brackets, and no port if it is the usual one of the scheme. The host has no final dot.
- The scheme is `https`. It is `http` only for the hosts `localhost` and `127.0.0.1`.
- No path, query, user name or final `/`.

An address **covers** the origin that a browser reports for a page:

- Value 0: if both are the same text.
- Value 1: also if scheme and port are the same, and the host of the page ends in `.` and the host of the address. If the host of the address is an IP address, `localhost`, a name without a dot, or a public suffix, value 1 means the same as 0, and a client does not offer it. It also does not cover a page whose host is a public suffix or has one below the host of the address: `render.com` does not cover `someone.app.render.com`. A public suffix is a name under which different people can have their own names, by the [Public Suffix List](https://publicsuffix.org/) with its private part: `co.uk`, but also `github.io`.
- An address or an origin that is not in the form above, for example with a final dot, matches nothing.

### Notes

| Key | Value |
|---|---|
| 1 own uploads | The last 1,000 files that were marked as *started*, for an upload or an export (merging.md, section 7), or that a round found to have left this device: `[[sequence, short fingerprint bytes(8), last tick], ...]`, ascending by sequence without repeats. "Last tick" is key 3 of the notes inside that file, 0 to 2^63−1 |
| 2 known files of other devices | `[[device id bytes(8), sequence, short fingerprint bytes(8), latest date, uploads], ...]`, ascending by device id, then short fingerprint, without repeats of that pair. "Latest date" is key 4 of that file's notes. "Uploads" are the last 20 of key 1 of that file's notes, in the same form. Sequence 0 marks the record of a backup that was restored (merging.md, section 7). In key 1 and in "uploads" it is not allowed |
| 3 last tick | 0 to 2^63−1 |
| 4 latest date | The greatest time this device has seen while its clock looked right. A date |
| 6 moved notice | `[1 storage moved or 2 fresh keys, date]`. Optional, in one file only (merging.md, section 14) |
| 7 last upload | `[sequence, bytes(32)]`: the sequence and content digest (section 9) of the last file whose upload *finished*, or that a round found in storage (merging.md, section 7, step 7). Optional |
| 16 and up | Any value. A device keeps these in its own file and writes them again unchanged |

Keys 1 to 4 are always present. Key 5 is not used and is refused. A device's own current id never appears in key 2.

### Checks

These run after section 6, on the CBOR bytes of a genuine file. The table is for a minimum reader version of 1. First failure wins.

| Step | Check | Error |
|---|---|---|
| 1 | The bytes decode as CBOR (section 7) | see section 7 |
| 2 | The body is a map, has keys 1 to 5, and has no key 0 | `InvalidContents` |
| 3 | The body has no key 6 to 15 | `NeedsNewerVersion` |
| 4 | The notes are a map, have keys 1 to 4, and have no key 0 or 5 | `InvalidContents` |
| 5 | The notes have no key 8 to 15 | `NeedsNewerVersion` |
| 6 | The entries are an array of `[bytes(16), map]`, and no such map has key 0 | `InvalidContents` |
| 7 | No entry has a key above 4 | `NeedsNewerVersion` |
| 8 | Everything else in this section | `InvalidContents` |

Step 8 includes:

- every shape, order, repeat, range and count described above, including at most 1,000 and 20 items in the notes
- an unknown field kind (4 or more)
- a known field with another kind than its table says, or a value or key that its table does not allow, except for the values in fields 17 and 18 ("Values of secrets")
- an entry whose included list does not cover every stamp in its own record: the stamps of singles, versions and items, in known and unknown fields. Seen lists and cleared lists do not count. A seen list can cover the stamp of its own version, or a later one: a reader accepts that
- field 17, 18 or an unknown secret with a version whose value is a byte string, but not one with the form of a sealed value
- a history that holds a version covered by its own cleared list
- an entry whose id is also in erased entries, with a list there that covers its included list

Sizes of names, notes and other text are *not* checked when reading (section 11).

### Newer minimum reader version

If a genuine file has a minimum reader version above 1:

- **Opened as this device's vault, or as a backup:** it opens **read-only**. Steps 3, 5 and 7 do not refuse; those keys are left out. Fields of an unknown kind are left out too, also those with a known field number. Nothing else in such a field is checked, not even that it has a second item, and its stamps do not count for the included list. All other checks stay the same, also the one for byte strings in fields 17 and 18 and in unknown secrets. Every edit, merge, seal and upload of this vault is refused with `ReadOnly`, because writing it would drop what was left out. Opening changes nothing: the notes and upload mark are not updated (merging.md, sections 2 and 7). The vault can still be exported, which marks it as every other one.
- **Met while merging or joining:** the file is skipped and reported as `NeedsNewerVersion`, without looking at its contents. The local vault stays writable.

## 9. Content digest

```text
content digest = SHA-256(P"digest" || CBOR of the body map without key 5 || slots bytes)
```

The map is encoded again with the remaining keys. Two vaults with equal shared contents and slots have the same digest, whatever their notes. It decides whether a device needs to upload.

## 10. Room for later versions

An installed client cannot learn new rules, so this version already treats newer things safely:

| Newer thing | What this version does |
|---|---|
| Slot of an unknown type | Keeps and merges it, never uses it |
| Unknown field number | Keeps and merges it by its kind. The entry works normally, with a small note |
| Unknown secret: a history with a field number from 19 to 255 in an entry (section 8) | The same. Also seals it when the entry is locked, and keeps it sealed when merging (lock.md) |
| Unknown entry type | Keeps, merges, trashes, restores and erases it. Shows "needs a newer y3p". Refuses to edit its fields |
| Body key 16 and up (a new shared collection) | Keeps and merges it |
| Notes key 16 and up | Keeps it in the device's own file |
| Body keys 6 to 15, notes keys 8 to 15, entry keys above 4 | Refuses with `NeedsNewerVersion`, or opens read-only if the minimum reader version says so |
| Fifth field kind, or any other change to these rules | Needs a higher minimum reader version |
| Password slot that is empty, or begins with another Argon2id setting | Keeps and merges it. Opening it with the master password gives `NeedsNewerVersion`. The kit, a held vault key and a file with an older password slot still open the vault |
| Any other change to slots of type 1 or 2 | Needs a new format version. Older readers would call such a file `Damaged`, before they can check that it is genuine |
| Object type other than 1 | Refuses with `NeedsNewerVersion`. In storage it is left alone |
| Other format version | Refuses with `UnknownFormat` |

An **entry with unknown parts** has an unknown type or an unknown field. Clients also follow these rules, because they cannot be added later:

- Refuse to move an entry with unknown parts to another vault.
- Say that an entry is locked, or partly locked, by the rules of lock.md, section 4, also if only an unknown secret is the reason. An unknown secret that is plain in a locked entry is sealed like the others, by locking the entry again. Only in an entry of an unknown type it stays plain: a version that knows the type has to lock that again.
- Before an entry is unlocked for good, say that its secrets become readable for whoever has the vault open. That includes an unknown secret, and need not be said apart: a client cannot tell one from other unknown fields. If it is refused with `NeedsNewerVersion`, because an unknown secret is in conflict, say that only a newer y3p can end the conflict.
- Ask of an open vault, and of another copy of it, whether it holds **something unknown outside of its entries**: a settings field other than 1 and 3, a field of a device record other than 1 to 4, or a record in a collection with body key 16 and up. It also counts if the minimum reader version is above 1, because something can have been left out. Slots and notes do not count. Then:
  - After copying entries to another vault, also all of them, say that something is only in the old one, and to keep that and update. Never say that everything was copied, or that the old vault is not needed any more.
  - When comparing with another copy that has it, say that the copy can hold something that is not listed.
  - An unencrypted export is not `complete` (export.md, section 3).
- Warn when an unencrypted export leaves something out.
- Before moving storage, removing a device or deleting a vault, look for unrecognised objects and for files that need a newer version. If there are any, name them and recommend updating. The user can continue after a warning.
- Never let them block starting fresh keys. Name them and continue from what can be read, with the local copy if needed.
- When moving storage or starting fresh keys, leave unrecognised objects in the old place.

Rules for whoever extends the format:

- A known field never gets new kinds of values. Use a new field number instead: old readers keep that, but refuse a known field they cannot check. The fields from 17 to 255 are no exception: an old reader keeps a new kind of value there, but cannot use it.
- A new secret goes into an entry, as a history with a field number from 19 to 255, and nowhere else: only that is locked by older clients, and what a backup lacks (merging.md, section 12) says nothing about other parts. "No value" is written there as empty text, because everything else is sealed. A secret that is bytes goes into an array or a map.
- A history in an entry that is no secret gets a number from 256, and not 257 or 258. Singles, marks and items can have any new number, and never hold a secret: they stay readable in a locked entry.
- A field number keeps its kind for good.
- A later version that knows more of these fields never refuses a file because of a value there (section 8, "Values of secrets"). It also never gives a byte string another meaning there, not even with a higher minimum reader version. An older client cannot check the new rules: when it unlocks an entry for good, it writes the value plain as it was sealed.
- Every field from 17 to 255 that is a history counts for every type in lock.md, section 4, also if only some types use it, as with fields 17 and 18. Otherwise two versions would not agree on whether an entry is locked.
- Things old clients may safely ignore go in new field numbers and keys from 16. Everything else raises the minimum reader version.
- A higher limit than 4 MiB for uploads needs no new format version. Older clients cannot merge a larger file, but they report it as `NotRecognised` and never overwrite it (merging.md, sections 7 and 9).
- Unknown objects in storage are never moved or reported as damaged. They are deleted only as part of deleting the whole vault, after a warning.

## 11. Limits

| Limit | Checked | Error |
|---|---|---|
| 16 MiB per file | Reading, writing, merging | `TooLarge` |
| 3 MiB per file | Adding imported entries (merging.md, section 6) | `TooLarge` |
| 4 MiB per upload | Before uploading | The file is saved but not uploaded |
| 4 MiB per file from storage | Reading, before step 1 of section 6 | `TooLarge`, unless the first 7 bytes give another error |
| Slots | Section 4 | `TooLarge` |
| 4,000,000 CBOR items | Reading, writing, merging | `TooLarge` |
| CBOR depth 16 | Reading | `Damaged` |
| Vault name, device name, entry name, account: 1 KiB each | Editing only | `TooLarge` |
| Icon: 64 bytes | Editing only | `TooLarge` |
| Password: 4 KiB | Editing only | `TooLarge` |
| Notes, token: 64 KiB each | Editing only | `TooLarge` |
| User name and display name of a passkey: 1 KiB each | Editing only | `TooLarge` |
| Recovery codes of a website: 256 bytes each; 100 per entry | Editing only | `TooLarge` |
| Website address: 2 KiB; websites that are not removed: 100 per entry | Editing only | `TooLarge` |

Text is measured in bytes of UTF-8. A value of exactly the limit is allowed. The limits for editing are not checked when reading, so that a merge can never make a vault unreadable.

## 12. Worked example

A new vault with one code entry, made at 1798761600000 ms (2027-01-01 00:00 UTC). The first tick is 1798761600000 × 65,536 = 117883640217600000 = `01a2ce8bd4000000`, and each later stamp is 1 higher. Example values count upwards so they are easy to spot; real ones are random. Long hex is broken after 32 bytes.

| Input | Value |
|---|---|
| Vault id | `000102…0f` (16 bytes) |
| Device id | `a1a2a3a4a5a6a7a8` |
| Vault key | `202122…3f` (32 bytes) |
| Lock key | `404142…5f` (32 bytes) |
| Secret key | `c8d83d248ca2ef3f927e81fdb9890780`, calculated from the vault key and vault id |
| Recovery code | `505152…5f` (16 bytes) |
| Master password | `horse-battery` |
| Password slot | setting 1, hash salt `606162…6f`, slot salt `707172…8f`, nonce `909192…a7`, tick + 1 |
| Recovery slot | slot salt `b0b1b2…cf`, nonce `d0d1d2…e7`, tick + 2 |
| File | sequence 1, file salt `c0c1c2…df`, nonce `e0e1e2…f7` |

**Password slot**

```text
Argon2id      bfad7d75feb48ad2354e90a30150fe32e18d03cd53a8fda345fd500d11fe9535
root          97274d4793d68e230846537656898708b6f06863031bcd3bb5aa6bb73c6135e9
wrap          2646af7ac6b88a510d03e6a54be79e78a2c791b9fe7cdd2eca8e2b383bb45db5
check         944e9849b92967dbcc0a732618871e3bf86c39b3ee4dcb28ba48269b145766f4
aad           00020100000000000000000000000000000000000102030405060708090a0b0c0d0e0f01a2ce8bd4000001a1a2a3a4a5a6a7a801
wrapped keys  0eebe73fc0716de257bd3edf97f425dec9e5114aafd27f08531b9d990055f0aa
              d83c66e488997dd11b0d3000737db2b79e6a8d53bd66f178739f4becaf34d95f
              b44382e23f30e602fdf51d6352d733d4
```

The whole slot, 222 bytes:

```text
010000000000000000000000000000000001a2ce8bd4000001a1a2a3a4a5a6a7
a8000000b901606162636465666768696a6b6c6d6e6f70717273747576777879
7a7b7c7d7e7f808182838485868788898a8b8c8d8e8f90919293949596979899
9a9b9c9d9e9fa0a1a2a3a4a5a6a70eebe73fc0716de257bd3edf97f425dec9e5
114aafd27f08531b9d990055f0aad83c66e488997dd11b0d3000737db2b79e6a
8d53bd66f178739f4becaf34d95fb44382e23f30e602fdf51d6352d733d4944e
9849b92967dbcc0a732618871e3bf86c39b3ee4dcb28ba48269b145766f4
```

**Recovery slot**, 205 bytes:

```text
020000000000000000000000000000000001a2ce8bd4000002a1a2a3a4a5a6a7
a8000000a8b0b1b2b3b4b5b6b7b8b9babbbcbdbebfc0c1c2c3c4c5c6c7c8c9ca
cbcccdcecfd0d1d2d3d4d5d6d7d8d9dadbdcdddedfe0e1e2e3e4e5e6e76d4fe3
165f67cb9f88356f451b6666fcab9187bd1d5a4466ced17731bcf32ae3394cc1
39ed981406233c5ccbed2aa06010d6b2fec925b41e5ff43e9f407d99c185d113
6b365c88f8ff3fb5e4913fd620e72028655a74dcbbe2d7fec511d2952fd7ca72
322fbf8bbd298db0bf34b3d2d3
```

The slots are 427 bytes together, and the slots fingerprint is `5cb7a0ce995a4508983ddd1b9759b8bb4d0e2aaaaf70d9daa8fae651ce94444d`.

**First 101 bytes of the file**

```text
59335056000201000102030405060708090a0b0c0d0e0fa1a2a3a4a5a6a7a800
000000000000010001c0c1c2c3c4c5c6c7c8c9cacbcccdcecfd0d1d2d3d4d5d6
d7d8d9dadbdcdddedfe0e1e2e3e4e5e6e7e8e9eaebecedeeeff0f1f2f3f4f5f6
f7000001ab
```

**CBOR of the body**, 356 bytes. Names: vault "Home", device "Laptop", entry "Example" with id `f0f1f2…ff`, SHA-1, 6 digits, 30 seconds, and the 20-byte secret `12345678901234567890` in ASCII. The kit has the id `7K3Q`.

```text
a501a2018300821b01a2ce8bd400000048a1a2a3a4a5a6a7a864486f6d650382
03818358202e768b94f6ada7e26aaa21c17facae794dba168086b9e565414f67
229befdf50821b01a2ce8bd400000348a1a2a3a4a5a6a7a88364374b3351011b
000001a2ce8bd40002818248a1a2a3a4a5a6a7a8a3018300821b01a2ce8bd400
000448a1a2a3a4a5a6a7a8664c6170746f70028300821b01a2ce8bd400000548
a1a2a3a4a5a6a7a81b000001a2ce8bd400038300821b01a2ce8bd400000648a1
a2a3a4a5a6a7a80203818250f0f1f2f3f4f5f6f7f8f9fafbfcfdfeffa3010102
818248a1a2a3a4a5a6a7a81b01a2ce8bd400000803a2018300821b01a2ce8bd4
00000748a1a2a3a4a5a6a7a8674578616d706c65068301808183821b01a2ce8b
d400000848a1a2a3a4a5a6a7a884543132333435363738393031323334353637
3839300106181e80048005a401800280031b01a2ce8bd4000008041b000001a2
ce8bd400
```

The same body in readable form, with `T` for the first tick and `A` for the device id:

```text
{1: {1: [0, [T, A], "Home"],
     3: [3, [[h'2e768b94f6ada7e26aaa21c17facae794dba168086b9e565414f67229befdf50', [T+3, A], ["7K3Q", 1, 1798761600000]]]]},
 2: [[A, {1: [0, [T+4, A], "Laptop"], 2: [0, [T+5, A], 1798761600000], 3: [0, [T+6, A], 2]}]],
 3: [[h'f0f1f2…ff', {1: 1,
                     2: [[A, T+8]],
                     3: {1: [0, [T+7, A], "Example"],
                         6: [1, [], [[[T+8, A], [h'313233…30', 1, 6, 30], []]]]}}]],
 4: [],
 5: {1: [], 2: [], 3: T+8, 4: 1798761600000}}
```

**Encryption**

```text
info              7933702f312f66696c65000102030405060708090a0b0c0d0e0fa1a2a3a4a5a6a7a80000000000000001
body key          9d48a07f73f485786ba115d20b3f6925c60eec5ceeff982de46b1534b43a6740
plain body        00000164, the 356 bytes above, 32408 zero bytes
encrypted, start  05957d8491a35d1586eeb7b6e4425c57d68679da5b202c76c32cc23bfe4cd289
tag               71ebc74133aa51effa8a67e8c726e7c5
```

| Result | Value |
|---|---|
| File length | 33312 bytes |
| Fingerprint | `921ee3272c0e8c81fcbce64f07eb8de31ae205ecddedbcc812288a2589a37366` |
| Content digest | `ecc38c17dc5666ca3bb5579c16c4dbaccc11d3401fdb0b23796f7f2e439d1b51` (over 330 bytes of CBOR and 427 bytes of slots) |
