# Codes and passwords

> **Format version `0x0002`.** [README.md](README.md) says how it can change.

Terms, `P`, `HKDF`, `seal` and the Argon2id settings are defined in [format.md](format.md), sections 1 and 2.

## 1. Master password

The user's text becomes `password bytes` in these steps, both when setting and when typing a password:

1. The text must be valid Unicode. Unpaired surrogates: `InvalidValue`.
2. Normalise it to NFKC (Unicode Standard Annex #15) with the data of **Unicode 18.0.0**. Code points that are unassigned in 18.0.0 pass through unchanged, with combining class 0 and no decomposition.
3. Count the code points of the result. Under 4: `PasswordTooShort`.
4. Encode the result as UTF-8. Over 2^32−1 bytes, the limit of Argon2: `TooLarge`. There is no other limit.

Nothing else is changed. Spaces at the start or end count, and so does upper or lower case.

| Typed | Result |
|---|---|
| `éabc` with U+00E9, or with `e` U+0301 | Both become `c3a9616263` |
| `１２３４` (full width) | `1234` = `31323334` |
| `1234` and a space | `3132333420`, a different password from `1234` |
| `abc`, or `é` in either form | `PasswordTooShort` |
| `ﬃa` (U+FB03, `a`) | `ffia`, 4 code points, valid |

Many platforms have older Unicode data built in. Check the version, because different data gives different password bytes and the vault would not open.

## 2. Symbols

Codes that people type use 32 symbols. The position in this row is the value, 0 to 31:

```text
0123456789ABCDEFGHJKMNPQRSTVWXYZ
```

**Reading typed symbols**, in this order:

1. Remove every tab, line feed, carriage return, space and `-` (U+0009, U+000A, U+000D, U+0020, U+002D).
2. Change `a` to `z` into `A` to `Z`.
3. Change `O` to `0`, and `I` and `L` to `1`.
4. A wrong number of symbols, or any character not in the row above (`U` for example): `TypingMistake`.

**Random symbols:** take one random byte per symbol. The symbol is the one at (byte mod 32).

## 3. Kit code

A **recovery kit** is what the user prints. It holds one of two keys:

| Type | Key | What it opens |
|---|---|---|
| 1 normal | Recovery code | The vault, alone |
| 2 strict | Secret key | The vault, together with the master password |

The kit code is 150 bits, most significant bit first, written as 30 symbols of 5 bits each:

| Bits | Field |
|---|---|
| 4 | Kit version: 1 |
| 2 | Type: 1 or 2 |
| 128 | Key |
| 16 | Checksum |

```text
checksum = first 2 bytes of SHA-256("y3p/kit" || kit version (1 byte) || type (1 byte) || key)
```

`y3p/kit` has no label prefix. The checksum is calculated the same way in every kit and format version, so any reader can tell a typing mistake from a newer kit.

**Written form:** upper case, 6 groups of 5 symbols joined by `-`. A writer refuses any other type, and a key that does not have 16 bytes, with `InvalidValue`.

**Reading.** First failure wins.

1. Read the typed symbols (section 2). Not 30 symbols, or a wrong one: `TypingMistake`.
2. The checksum of the version, type and key bits does not match: `TypingMistake`.
3. Kit version is not 1: `NeedsNewerVersion`.
4. Type is not 1 or 2: `InvalidValue`.

The checksum misses about 1 in 65,536 mistakes. Such a kit then fails with `WrongCredential`.

**Kit id:** 4 random symbols, stored in the vault (format.md, settings field 3) and printed on the kit, so that people can tell kits apart. It is not part of the code.

**As a QR code** (ISO/IEC 18004): the written form, 35 characters, and nothing else: no link and no kit id. In alphanumeric mode and with error correction M it is version 2, 25 × 25 squares. The writer chooses the mask. It is shown dark on light, with an empty border of at least 4 squares. The text that a scanner finds is read like a typed code.

**Example.** Type 1, key `000102030405060708090a0b0c0d0e0f`.

```text
hashed       7933702f6b69740101000102030405060708090a0b0c0d0e0f
checksum     e31c
first bits   00010 10000 00000 00000 01000 00010 ...
symbols      2 G 0 0 8 2 ...
kit code     2G008-20C20-A1G71-04GM2-RC1M7-0ZRRW
also read    2goo8 2oc2o alg7l o4gm2 rclm7 ozrrw
```

Type 2, key `404142434445464748494a4b4c4d4e4f`: `340GA-28D24-AHJ79-14MMJ-TC9N7-4YQEP`

## 4. Pairing and storage update codes

A **pairing code** adds a new device. A **storage update code** tells an existing device about new storage. Both are encrypted with a **pairing password** that the client generates: 10 random symbols, shown as `XXXXX-XXXXX`. It is hashed as 10 upper-case ASCII bytes, without the dash.

| Offset | Bytes | Field |
|---|---|---|
| 0 | 4 | Magic: ASCII `Y3PC` = `59335043` |
| 4 | 2 | Format version: `0002` |
| 6 | 1 | Purpose: 1 pairing, 2 storage update |
| 7 | 1 | Argon2id setting. Writers use 1. Readers accept 1 and 2 |
| 8 | 16 | Salt, random |
| 24 | 24 | Nonce, random |
| 48 | rest | Encrypted CBOR, ending with its 16-byte tag |

```text
hash = Argon2id(pairing password, salt, setting)
key  = HKDF(ikm: hash, salt: salt, info: P"code/pairing")      purpose 1
key  = HKDF(ikm: hash || vault key, salt: salt, info: P"code/storage")      purpose 2
rest = seal(key, nonce, aad: the first 48 bytes, CBOR)
```

The same salt is used twice, in Argon2id and in HKDF.

The key of a storage update code needs the vault key, so only an unlocked vault can make or read one. A writer without one refuses with `NotFound`, before everything else. Without that, anyone with a copy of a vault file could make a code that sends a device to other storage, because the vault id is not secret.

**Text form:** `y3p-pair:` or `y3p-store:`, then all bytes in base64url (RFC 4648, section 5) without `=`. The bytes are at most 65,536, so at most 87,382 characters after the prefix. A writer refuses more with `TooLarge`.

### Contents

| Key | Pairing | Storage update | Value |
|---|---|---|---|
| 1 | yes | yes | Vault id, bytes(16) |
| 2 | yes | no | Secret key, bytes(16) |
| 3 | yes | yes | Storage |
| 4 | yes | no | Slots fingerprint, bytes(32) |
| 5 | yes | no | Known files: `[[device id bytes(8), sequence, short fingerprint bytes(8)], ...]` |

All listed keys are required. Key 5 is not empty, and in ascending order of device id, without repeats. It holds the writer's own file, and the newest known file (merging.md, section 6) of every other device in notes 2 that is not marked as removed.

Before writing a pairing code, the writer uploads if it needs to (merging.md, section 9), and then reads its own file back from storage. Key 4 and the writer's own item describe that file. First failure wins:

1. It still needs to upload: `TooLarge` if the saved file is over 4 MiB, otherwise the reason why the upload stopped. That can be the client's own storage error, an open question, a refused round, a removal, or an own file that is not recognised.
2. Storage cannot be reached: the client's own storage error.
3. There is no such file: `NotFound`.
4. The file is not the upload in notes 1 with the sequence in notes 7: `StorageChanged`.

**Storage** is `[kind, settings]`:

| Kind | Settings |
|---|---|
| 1 our server | `{1: address, 2: device code}` |
| 2 S3-compatible | `{1: address, 2: region, 3: bucket, 4: folder, 5: key id, 6: secret, 7: path style}` |
| 3 Google Drive | `{1: account id, 2: account name, 3: folder id}` |
| 4 OneDrive | `{1: account id, 2: account name}` |

Path style is `true` or `false`. Everything else is text, and text that is not valid Unicode is not written (format.md, section 8). All keys are required. Without a folder, key 4 of kind 2 is empty text.

For Google Drive and OneDrive there is no login in the code: whoever reads it signs in by themselves, to the same account. The account name only says to people which one that is. The folder of Google Drive is that of the vault (sync.md, section 6). On OneDrive the id of the vault is enough to find it (sync.md, section 7).

A pairing code never contains the vault key, so the new device still needs the master password.

### Reading

The client says which purpose it wants. First failure wins.

| Step | Check | Error |
|---|---|---|
| 1 | Remove every tab, line feed, carriage return and space from the code | |
| 2 | It does not start with the prefix of the other purpose | `WrongCodeKind` |
| 3 | It starts with the prefix of the wanted purpose, in lower case | `UnknownFormat` |
| 4 | At most 87,382 Unicode code points follow, valid or not | `TooLarge` |
| 5 | They are base64url without `=`: only its 64 characters, a length that is not 1 more than a multiple of 4, and unused bits at the end are zero | `Damaged` |
| 6 | The first 4 bytes are `Y3PC`. If there are fewer, compare the ones there are | `UnknownFormat` |
| 7 | At least 6 bytes | `Damaged` |
| 8 | Format version is `0002` | `UnknownFormat` |
| 9 | At least 64 bytes | `Damaged` |
| 10 | Purpose is the wanted one | `WrongCodeKind` |
| 11 | Setting is 1 or 2 | `Damaged` |
| 12 | The pairing password is 10 symbols (section 2) | `TypingMistake` |
| 13 | Storage update only: a vault is unlocked | `NotFound` |
| 14 | The encrypted part opens | `WrongCredential` |
| 15 | It is valid CBOR (format.md, section 7) | see there |
| 16 | It is a map | `InvalidContents` |
| 17 | It has no keys other than the ones for this purpose | `NeedsNewerVersion` |
| 18 | Key 3 is not a storage of an unknown kind: an array of 2 items whose first is a number other than 1, 2, 3 and 4 | `NeedsNewerVersion` |
| 19 | Key 3 is not a storage of kind 1, 2, 3 or 4 whose settings are a map with other keys than the ones for its kind | `NeedsNewerVersion` |
| 20 | Everything else under "Contents": required keys, types, order, no repeats, at least one known file, sequences of at least 1 | `InvalidContents` |
| 21 | Storage update only: key 1 is the id of that vault | `WrongPlace` |

In step 14 a wrong password, a changed code, and a storage update code for another vault cannot be told apart. The purpose is authenticated and also changes the key, so one kind of code cannot be turned into the other.

**Example.** Pairing password `7K3Q9-X2MWD`, salt `010203…10`, nonce `212223…38`. The vault is the one in format.md, section 12, and its only file is the one shown there. Storage is our server at `https://sync.example` with device code `code-1`.

```text
first 48 bytes
59335043000201010102030405060708090a0b0c0d0e0f102122232425262728
292a2b2c2d2e2f303132333435363738
```

```text
CBOR, 128 bytes
a50150000102030405060708090a0b0c0d0e0f0250c8d83d248ca2ef3f927e81
fdb9890780038201a2017468747470733a2f2f73796e632e6578616d706c6502
66636f64652d310458205cb7a0ce995a4508983ddd1b9759b8bb4d0e2aaaaf70
d9daa8fae651ce94444d05818348a1a2a3a4a5a6a7a80148921ee3272c0e8c81
```

```text
Argon2id  209c0b0a454f697a88bfb3cc5b64ec7da6d20587a0bd44485bece88ae6fb3c80
key       9c176de2f823303e1074eba0d118d83e832130d7ae4381fc0a5b5929c1b02c8b
```

The code, 192 bytes before base64url:

```text
y3p-pair:WTNQQwACAQEBAgMEBQYHCAkKCwwNDg8QISIjJCUmJygpKissLS4vMDEyMzQ1Njc4yDJTRmyQnkNL7VvWCVGx_ZMugAXySfnNfAsOi_QbiWSixcBBA9Ebj-VnOfZLr5Q7_JSiBpO_47T1-vGtSCj4BcnaBYwbBzpHMxoAzSmAWDX2zQRZCZSofsnqo3QRnFAFbqo4GMikhW6Tj1UmJr_yHs6dgwCXyQuTBUA2srI8EbNWANQmW-FFn3_h3g7Rgyj8
```

## 5. Local secrets

A device stores some things encrypted beside its vault, never inside it:

```text
info         = P"local" || vault id || device id || purpose
key          = HKDF(ikm: vault key, salt: empty, info: info)
local secret = nonce (24, random) || seal(key, nonce, aad: info, plain)
```

- The purpose is one of these ASCII texts. This version has no other. A local secret opens only for the purpose for which it was sealed.

  | Purpose | What it is |
  |---|---|
  | `storage` | The login for the storage |
  | `draft` | What only this device keeps for itself, such as an unsaved form or the mark of a backup |

- The plain bytes are up to the client, because a local secret never leaves its device.
- Fewer than 40 bytes, or a failure to open: `Damaged`.
- After a device takes a new id (merging.md, section 7), the client opens each local secret with the old device id, seals it with the new one, and saves it in the same transaction as the vault. A login that the user gets back by signing in again can be dropped instead.

**Example.** Vault key, vault id and device id from format.md, section 12, purpose `storage`, nonce `010203…18`, plain bytes `login`:

```text
info          7933702f312f6c6f63616c000102030405060708090a0b0c0d0e0fa1a2a3a4a5a6a7a873746f72616765
key           dd1e54b28a8a5c5dfd1fba92838823d997b6c8d8db94e226036e46e29db75372
local secret  0102030405060708090a0b0c0d0e0f101112131415161718a1888b681e1d32cc18b80e1f6c723afdd3c20cb5f7
```

## 6. One-time codes

The time-based codes of RFC 6238, counted from 1970 (T0 = 0). Input: the secret, algorithm, digits and period of an entry (format.md, section 8) and the time in milliseconds.

1. A secret that is not 1 to 128 bytes, an unknown algorithm, digits not 6 to 8, a period not 1 to 300, or a time that is not a date as in format.md, section 1: `InvalidValue`.
2. `seconds = floor(milliseconds / 1000)`, `counter = floor(seconds / period)`.
3. `mac = HMAC(secret, counter as 8 bytes, big-endian)` with SHA-1, SHA-256 or SHA-512.
4. `offset` = the last byte of `mac` mod 16.
5. `number` = the 4 bytes of `mac` from `offset`, big-endian, without the highest bit.
6. The code is `number mod 10^digits` in decimal, with zeros in front up to `digits`.
7. Seconds left: `period − (seconds mod period)`, so 1 to `period`.

**Example.** Secret `12345678901234567890` in ASCII, SHA-1, period 30, time 59,000 ms:

```text
counter   1
mac       75a48a19d4cbe100644e8ac1397eea747a2d33ab
offset    11
number    1094287082
code      287082 with 6 digits, 94287082 with 8 digits
left      1 second
```

At 29,999 ms there is 1 second left, and at 30,000 ms there are 30.

**The code of an entry** comes from the current version (merging.md, section 3) of its one-time code field, with the settings in that version. First failure wins:

1. No such entry, or it is in the trash: `NotFound`.
2. Its type is not 1 or 2: `NotAllowedForType`.
3. It has no one-time code field, or the field has no version: `NotFound`.

**Reading a setup key.** Websites show the secret in Base32 (RFC 4648, section 6), and people copy or type it. First failure wins:

1. Remove every tab, line feed, carriage return, space, `-` and `=`, wherever it is.
2. Change `a` to `z` into `A` to `Z`.
3. A character other than `A` to `Z` and `2` to `7`: `TypingMistake`.
4. 1, 3 or 6 symbols more than a multiple of 8, which no bytes give: `TypingMistake`.
5. Each symbol is 5 bits, most significant first: `A` to `Z` are 0 to 25, `2` to `7` are 26 to 31. Every 8 bits are a byte. The bits that are left at the end are ignored, also if they are not zero.
6. Not 1 to 128 bytes: `InvalidValue`.

**Example.** `jbsw y3dp-ehpk 3pxp` and `JBSWY3DPEHPK3PXP====` are both `48656c6c6f21deadbeef`. `JBSW1` and `A` give `TypingMistake`.

## 7. Unlocking with a passkey

A passkey of the device, such as a fingerprint reader, a phone or a security key, can give 32 secret bytes: the `prf` extension of WebAuthn. They are always the same for the same passkey and input, and only after the user has shown who they are. A client can keep the vault key encrypted with them, beside the vault and never inside it:

```text
info        = P"passkey" || vault id
key         = HKDF(ikm: secret bytes, salt: empty, info: info)
sealed key  = nonce (24, random) || seal(key, nonce, aad: info, vault key)
```

- Reading: not 72 bytes: `Damaged`. A failure to open: `WrongCredential`.
- The core seals only for whoever has just given the master password or the kit, like the changes of merging.md, section 6. An open vault is not enough.
- The client uses a new passkey and a new random input of 32 bytes for each vault on each device. It keeps the input and the id of the passkey beside the sealed key. It takes the bytes only if the answer says that the user was verified, not only present.
- The sealed key stays on its device. It is in no backup, export or storage. The passkey can be copied to other devices by whoever keeps it, such as Google or Apple: alone it opens nothing.
- When the master password changes, on this device or another, the client deletes the sealed key, and never uses it again. When the user turns this off, no copy of it stays on the device.
- For locked entries, the client keeps the lock key too, under secret bytes for a second input (lock.md, section 2).
- The sealed key takes the place of no other way to open the vault. The client asks for the master password again from time to time, or the user forgets it. The user can choose how often, or turn that off.

**Example.** Vault key and vault id from format.md, section 12, secret bytes `606162…7f`, nonce `010203…18`:

```text
info        7933702f312f706173736b6579000102030405060708090a0b0c0d0e0f
key         d78ff56236f06504d01e90096899a804f5917223d4dedae9ef9050d0bf8fa6fb
sealed key  0102030405060708090a0b0c0d0e0f1011121314151617185486647463456852
            d8b89c0a6a2dd5ce1f4e0bd6fddaef4934cd63709d7a8bce360068b2df224493
            fe0b398dc0f40381
```
