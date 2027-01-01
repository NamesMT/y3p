# The extra lock

> **Format version `0x0002`.** [README.md](README.md) says how it can change.

An open vault has the vault key in memory, so whoever finds it open, or reads the memory of the client, has every secret in it. The user can put an extra lock on the entries that matter most. Their secrets are then encrypted a second time, with a key that an open vault does not have. The client gets that key only from the master password, the recovery kit or a passkey, for one action at a time, and wipes it afterwards.

It does not help against somebody who knows the master password, or a program that is on the computer when the user opens such an entry (section 9).

## 1. The lock key

The **lock key** is 32 random bytes, made together with the vault key and as permanent. Every vault has one, also if no entry is locked. It is stored only in wrapped form, beside the vault key in slots 1 and 2 (format.md, section 4), and an open vault never holds it.

A slot is always joined whole. So whatever opens the vault with a current credential also gives the lock key, and no change on two devices can separate the two.

- **Unlocking a vault** takes only the vault key out of a slot. The lock key is wiped at once.
- **An action on a locked entry** needs the lock key. The user gives the master password, the kit or the passkey for it, each time. An open vault, a held vault key or an earlier action is never enough: a vault key in place of a credential gives `WrongCredential`, whatever the file is.
- **A new master password or kit** needs the lock key too, because the new slot has it. It always comes out of the slot that the credential of the user has just opened (merging.md, section 6, "Vault-wide edits"), and never from anywhere else.
- For both, what opens an earlier file that is kept after `PasswordChanged` or `KitChanged` (merging.md, section 7) is enough too: that file holds the same lock key. One with another vault id gives `WrongPlace`, before anything is hashed.
- The vault key that a slot gives must be the one of the open vault. Otherwise `Damaged`, and the lock key is not used.
- A lock key belongs to the vault id and the vault key of the file that it came from. Wherever this chapter speaks of a key for another vault, one with the same id and another vault key is meant too: anybody can write the id of a vault into a file of their own, and what is sealed with the lock key of that file only they could open.

As long as a user can open the vault with a password or a kit, they can open the locked entries too. Whoever loses both loses both.

"The kit" is a normal kit here and below. A strict kit opens nothing without the master password.

## 2. With a passkey

A client that keeps the vault key for a passkey (codes.md, section 7) keeps the lock key in the same way, but under other secret bytes: the passkey gives them for a second random input of 32 bytes.

```text
info            = P"passkey/lock" || vault id
key             = HKDF(ikm: second secret bytes, salt: empty, info: info)
sealed lock key = nonce (24, random) || seal(key, nonce, aad: info, lock key)
```

- The rules and errors of codes.md, section 7 hold for it. Both sealed keys are made and deleted together.
- If the secret bytes for the two inputs are equal, the client asked for the same input twice: `InvalidValue`, and nothing is sealed.
- To unlock the vault, the client asks the passkey only for the first input, and for an action on a locked entry only for the second. So unlocking never gives it the lock key.

## 3. Sealed values

The **secret fields** of an entry are the fields 5 to 8 (notes, one-time code, password, token), field 17 (the passkey of a website), field 18 (the recovery codes of a website) and its **unknown secrets**: histories with a field number from 19 to 255, which only a later version understands (format.md, section 8). A version in a secret field can have a **sealed value** in place of a plain one: a byte string.

```text
entry lock   = HKDF(ikm: lock key, salt: empty, info: P"lock" || vault id || entry id)
plain        = L (4 bytes) || L bytes: CBOR of the value || zero bytes up to a multiple of 64
sealed value = nonce (24, random) || seal(entry lock, nonce, aad: field number (1 byte), plain)
```

- The plain bytes have the smallest multiple of 64 that is at least `4 + L`.
- The value inside is one that format.md, section 8 allows for the field, and no empty text. Empty text is never sealed: that a value is missing is no secret. Everything else is sealed, in fields 17 and 18 and in an unknown secret also `null` and an empty array or map.
- **In fields 17 and 18 and in an unknown secret,** the value inside is any CBOR value except for a byte string and empty text. Its arrays and maps are nested at most 8 deep, with the outermost as 1: a plain value has no more room at its place in a file, where the limit is 16 (format.md, section 7). Nothing else about it is checked when it is opened. Whether a passkey or a list of recovery codes has its form counts only when it is used (format.md, section 8).
- **Reading a file:** a byte string as the value of a version in a secret field has 104 bytes or more, and its length minus 40 is a multiple of 64. Otherwise `InvalidContents`. Nobody can check more without the key.
- **Opening a value:** `Damaged` if it does not open. `InvalidContents` if `L`, the padding, the CBOR or the value breaks a rule, also if the CBOR is over a limit of format.md, section 7. Such a value stays as it is, and the rest of the vault works. Only a client with a mistake, or somebody with the vault key, can write one.
- Every sealing takes a new random nonce. A client opens what it has just sealed and compares it with the plain value, before it saves anything.
- The **entry lock** opens one entry only. A client that needs a locked entry for longer than one step, such as a form, keeps this key and wipes the lock key.

The nonce and the padding hide everything but the rough length, and which values in a history are equal if they were so when the entry was locked (section 4). How many versions there are, when each was written and by which device stays readable for whoever has the vault open. So do name, account, icon, expiry, websites, for which website and account a passkey is (field 257), and how many recovery codes were used (field 258): the list, the search and filling need them.

### Joining

The rules of merging.md, section 3 hold, with one addition for the secret fields of entries, of any type. If both sides have a version with the same stamp, and one of the two values is a byte string and the other is not, **the byte string stays**. Otherwise the version with the greater encoded bytes stays, as always. No other history has this rule. If the two fields are of different kinds, which only an unknown field can be, the higher kind wins as always.

So sealing a value in place needs no new stamp: it wins over the plain one wherever an older file still has it, and no version or seen list changes.

Example. A and B have the password `A:5` "old". A locks the entry: `A:5` has a sealed value now. B, who has not received that, writes `B:9` "new", seen `{A:5}`. Merged, `A:5` is sealed and `B:9` is plain. The entry is locked, but not all of it: section 4 says how that ends.

A conflict compares values by their bytes, as always. Two devices that write the same text in a locked entry at the same time therefore cause one, which the user ends by picking either.

## 4. Locked entries

Field 16 of an entry is a single: 1 locked, 0 not locked. All three types have it. Only the edits below write it.

An entry **counts as locked** if field 16 is 1, or if the current version of a secret field that its type has is sealed. **Every type has fields 17 and 18 and every unknown secret**, also an unknown type, and an unknown type has no other secret field. So nobody takes the lock off by changing the field alone.

An entry that counts as locked is **partly locked** if one of its secret fields, also one that its type does not have, has a plain version that is not empty text. Another device can bring one, if it had not heard of the lock. The client then says that a part of the entry is not locked.

Whoever meets a sealed value needs the key for it, also in an entry that does not count as locked: earlier versions stay sealed after the lock was taken off.

So an entry whose only sealed value is the current one of an unknown secret counts as locked, also without field 16, and the edits below need the key for it. If only an earlier version there is sealed, it does not.

### Edits

The key is the entry lock of the entry. The checks are those of merging.md, section 6, with these additions:

- Before all other checks, but after the one for valid Unicode: a key for another vault gives `WrongPlace`, and one for another entry gives `InvalidValue`.
- After check 6, and before the ticks: `Locked` if the edit needs the key and has none. Then the sealed values that it needs are opened, by ascending field and stamp, and the first failure decides.

| Edit | Needs the key | Effect |
|---|---|---|
| Lock | always | Field 16 becomes `[0, stamp, 1]`, unless it is 1 already: then no tick is taken. `NotAllowedForType` for an unknown type |
| Unlock for good | always | `NotAllowedForType` for an unknown type, if the entry does not count as locked, or if field 17 or 18, or one of the fields 5 to 8 that its type has, is in conflict. Then `NeedsNewerVersion` if an unknown secret is in conflict. Each secret field that its type has and whose current value is sealed is written with that value, plain, as `write` does it but without clearing any version, in ascending order of field number. Then field 16 becomes `[0, stamp, 0]`: its tick is the last one, also if an unknown secret was written. All other versions stay sealed |
| Set a history value | if the entry counts as locked and the value is not empty text | `write` |
| Add a website, or make one count for its subdomains too | if the entry counts as locked | As always. Otherwise somebody at an open vault could have the password filled into a page of their own |
| Pick a version | if the entry counts as locked and the version is plain and not empty text | `write` with the value as it is: a sealed one stays sealed, in every entry |
| All others: other single values, marking a recovery code as used, removing a website or its subdomains, clear history, trash, restore, erase | no | As always |

No other edit writes an unknown secret, or takes a version or clears the history of one: `NotAllowedForType` (merging.md, section 6). Field 17 gets no new value either: only a new entry gets one. A version of it can be picked, and its history cleared.

A new entry is never locked. The user saves it and locks it then.

Clear history, trash, restore and erase never take a key, also if the client has one just then, so they seal nothing. Every other edit can take it, also one that does not need it, such as a new name.

**At the end of an edit with the key,** if the entry counts as locked then or did so before, every plain version in its secret fields except for empty text is sealed in place, also those that the edit has just written, and those in a field that its type does not have. This goes by ascending field number, so unknown secrets come last, and within a field by ascending stamp. Each value that is sealed takes its 24 random bytes in this order. "Before" matters if somebody has set field 16 to 0: the new value takes the place of the sealed one, and nobody has taken the lock off. After "Unlock for good" nothing is sealed. Without the key they stay, and so does what the client says about them.

- Sealing in place takes no tick. Locking an entry again only seals what is still plain, and changes nothing if nothing is.
- **Versions of one field that were plain before the edit and have equal values get the same sealed value**, so that two devices that had written the same do not get a conflict from the lock. It is made for the first of them, and the others take no random bytes. A plain value is never compared with one that was sealed before, or that the edit has just written: somebody with the vault key could put a guess into the history, and see from the bytes whether it is right.
- Unlocking for good needs new versions, because a sealed one wins over a plain one with the same stamp. The user ends a conflict first: otherwise one of the values would silently become an earlier version. This is also true for an unknown secret. This version cannot show that conflict or end it, so only a later one can, and the entry stays locked until then: that is what `NeedsNewerVersion` says here. Nothing else ever writes a plain value that came out of a sealed one into an entry.
- Two devices can lock an entry at the same time. Of each version, one of the two sealed values stays, and both hold the same. If that entry also has two open versions with the same text, they can then have different bytes: a conflict that the user ends by picking either. A copied device that takes a new id (merging.md, section 7) can leave one version sealed under one id and plain under the other in the same way: the entry is then partly locked. A version that was cleared under one id can also come back plain with the other: a locked entry is partly locked then, too.
- A sealed value has at least 104 bytes, and earlier versions are sealed too. So locking makes the vault larger, and unlocking for good does not make it smaller again. Clearing the history does.
- One device can unlock for good what another one locks, or edits, at the same time. The newer field 16 wins. A value that is sealed then stays sealed, still opens with the key, and makes the entry count as locked. The user can unlock it for good once more.

### Earlier copies on this device

A client can keep earlier files of the vault (format.md, section 5), which have the values as they were. So after an edit that sealed a plain version, the client also seals the plain versions of this entry in each of them. If it has the keys of several such entries, it does all of them in one step:

1. Open the copy with the vault key of the open vault, with all checks of format.md, section 6. Its place is the vault id of the open vault and any device id. If its minimum reader version is above 1: `NeedsNewerVersion`, before its contents are looked at. Then read these, with all checks of section 8. A copy without any of the entries is left as it is, and that is no failure.
2. For one entry after the other, as the client names them: seal every plain version in the secret fields of the entry, except for empty text, whether it is locked there or not. The order, and the rule for equal values, are those for the end of an edit, and all versions count as plain before it.
3. If there was none in any of them, the copy is left as it is, and that is no failure either. Otherwise write a file with the vault id, device id, sequence, minimum reader version (which is 1), slots and notes of the copy, a new file salt and nonce, and the new contents. The random bytes are taken in this order: 24 for each sealed value, the file salt, the nonce. Read the file back.

**A copy for which this fails stays as it was.** It can be the only file that the user can still open (merging.md, section 7, "Reports"). This includes one that gave `NeedsNewerVersion`: it can have the entry, and this version cannot write it again. The client says that such a copy still has the secret without the lock, and offers to delete it, but never the one that is kept after `PasswordChanged` or `KitChanged`.

**A lock that comes with a merge** brings no key, so nothing beside the vault can be sealed then. The client remembers every entry of which all is locked after the merge and was not before, if it knew the entry. As soon as it has the key of one, for whatever action, also only to show a secret, it seals the earlier copies as above and the drafts (section 5), and forgets the entry. A key that it holds already when the lock arrives need not count: the next one does. If a copy fails, the client remembers the entry until the user locks it here once more, and is told. Until then, earlier copies and drafts on this device have the secrets under the vault key alone, and the client says so at the entry.

**When another state of the vault takes the place of the one here,** such as a backup or a second copy, the earlier copies and drafts beside it can be from before the lock. The client remembers every entry of which all is locked in the new state, and that has a plain version in one of these copies or a draft from before the lock.

## 5. Showing and using a locked entry

- Everything that shows, copies, fills or calculates a sealed value asks for the credential first, once for each action. An action is about one entry, or is one that the user starts for many, such as an export.
- The question names the entry, and when filling also the host of the page. Whoever has the vault key can change both the name and the websites (section 9), so the user should see where a secret goes.
- Without a key for a sealed value: `Locked`. A list of versions has the sealed ones without their value then, so what is plain, such as the value in use after "Unlock for good", is shown without asking. A key for another vault or entry gives `WrongPlace` or `InvalidValue` before anything else. If a list of versions is shown and one of them does not open, the others are shown, and that one is named as unreadable. A one-time code that does not open gives the error of section 3.
- The client wipes the lock key when the action ends. What it opened is wiped when the user leaves the entry, and at the latest when the vault locks.
- Wrong tries count together with those at the lock screen.
- The private key and the prf secret of a passkey are never shown. A list of versions says of each one for which website and account it is, or that it is unreadable.
- An unknown secret is never shown, copied or filled, with or without the key: `NotAllowedForType`, if a caller can ask for one at all.

**Drafts.** What the user typed for a locked entry and did not save is sealed with its entry lock before it is stored, inside of what protects every draft (codes.md, section 5):

```text
plain        = L (4 bytes) || L bytes: the draft || zero bytes up to a multiple of 64
sealed draft = nonce (24, random) || seal(entry lock, nonce, aad: P"lock/draft", plain)
```

The padding and the errors are those of section 3, so that the length says little about a password.

The device id is not in it, because a device can take a new one while nobody gives the key.

A form takes the key only when the user first shows or changes a secret in it. Until then its draft has no secret. A form has no unknown fields, so no draft has an unknown secret. When an entry is locked, the client also seals or deletes every draft of it on the device. After a merge has brought the lock, it does so once it has the key (section 4).

## 6. Comparing and bringing back

Merging.md, section 12 compares values, so sealed ones are opened first, also those in fields 17 and 18 and in unknown secrets. The open vault and a copy of it have the same lock key. A vault with another id has its own. A key for another vault gives `WrongPlace`. If a side has a sealed value and there is no key for it: `Locked`, before anything else is compared.

After that, both sides are compared as if nothing were sealed. What a list says about an entry of the copy, such as whether it is locked, is about the copy as it is. Field 16 is never listed as a difference. A sealed value that does not open equals only the same bytes. An entry that has one, here or in the copy, is listed if it differs, but cannot be taken (merging.md, section 12, "What can be taken").

What is brought back into an entry is sealed at the end if the entry counts as locked here, or if it has field 16 with 1 or any sealed version in the copy. In the second case, field 16 is written after the other values, unless it is 1 already. Then every plain version of the entry is sealed, as after an edit with the key: `Locked` without the lock key of the open vault, after check 6 there and before the ticks. Versions that were sealed here keep the same bytes. An entry with an unknown secret, here or in the copy, cannot be taken, like every one with an unknown field. So nothing is ever brought back into one.

What a backup lacks (merging.md, section 12) needs no key, and looks only at stamps. So locking an entry counts as another change, and sealing in place as none. If the entry has an unknown field, locking it is important, like every edit of it that takes a tick. The mark never says which secrets a backup has without the extra lock.

## 7. Copying to another vault

Merging.md, section 13 holds, with these additions. A key for another vault gives `WrongPlace`, before check 1. After check 5: `Locked` if an entry that will be copied has a sealed version and there is no lock key of the source, or if it has a sealed version or field 16 with 1 and there is none of the target.

Every sealed value is opened with the lock key of the source. An entry that has field 16 with 1, or any sealed version, gets field 16 with 1 in the target, after its other fields, and all its values are sealed with the lock key of the target. In any other entry, a 0 in field 16 is copied like every single value. So the user gives a credential of each vault, unless the target was made in the same step.

It does not matter here whether the entry counts as locked. After "Unlock for good" the earlier versions are still sealed, and somebody with the vault key can put a plain value on top of a sealed one. Copying must not make any of these plain. So an entry that the user has unlocked for good can be locked again in the target.

An entry with a sealed value that does not open is not copied, and is named like one with unknown parts. One with an unknown secret has unknown parts. It is never copied, also with both keys, so its sealed values ask for none.

## 8. Importing and exporting

- "The same" (merging.md, section 6, "Adding imported entries") needs the secret. A sealed value is the same as none, so an entry whose password, code, token or passkey would decide can only have the same name.
- An unencrypted export (export.md) with locked entries needs the lock key: the master password, the kit or the passkey gives it. Then they are in the file like all others.
- If a value does not open, the client says so before it writes the file. In JSON, a value in use is then `null` and an earlier one is left out, and `complete` is `false` for the entry and the vault. In the other two kinds, the line or the row is left out.
- An unknown secret is not in an unencrypted export, sealed or not, and no key is needed for it. The entry is not `complete` then (export.md, section 3), and the client says that something is missing.
- An encrypted backup is a vault file, and needs no key.

## 9. What it does not protect

- **Earlier files.** A backup, an export, a version that a storage service still keeps, and the file of a device that has not synced since, have the secret under the vault key alone. So do the earlier copies and drafts of a device that has the lock from a merge, until the key was there once (section 4). The client says so when an entry is locked, and suggests to change the password at the website if somebody else may have had the vault open.
- **What was in memory or on the screen before.**
- **What is not in a secret field.** That includes field 257, and every unknown field that is no unknown secret. A later version puts no secret there (format.md, section 10).
- **Guessing.** Whoever has the vault open has the secret key too, and can try master passwords against slot 1, at the cost of Argon2id for each. So the lock is as strong as the master password on a stolen device. The client says so when the user locks an entry of a vault with a weak one, if it knows that.
- **An old password or kit.** The lock key never changes. Whoever has an earlier file of the vault, and the password or normal kit of that time, gets the lock key for good. Only a new vault has a new one (merging.md, section 14).
- **One entry for good.** The entry lock of an entry never changes either. A program that reads it from the memory of the client can open what is sealed in this entry later, as long as it can read the vault.
- **An entry that was erased.** If one device locks an entry, another one erases it, and a third one that knew of neither edits it, the entry comes back as that one had it: without the lock (merging.md, section 5).
- **A state of the vault that was set aside.** If the database and the second copy of a client differ and the user keeps the database, the client can keep the other state as an earlier copy without opening it. That can have a secret from before the lock, and the client does not say so.
- **An entry that comes back.** If an entry was erased here and another device brings it back locked, the client did not know it before the merge (section 4). Earlier copies from before stay as they are.
- **A guess in a forged copy.** Whoever has the vault key can put a guess at a sealed value into a copy. If the user then brings the whole entry back from there, how many versions are written shows whether the guess was right.
- **Changes.** Whoever has the vault key can write a vault file. They can replace or erase a locked secret, put an earlier value in its place, or replace it and set field 16 to 0, so that what the user enters next is not sealed. They can change the name or the websites, so that the user has a secret filled into another page or takes the lock off. They cannot read what is sealed, and they cannot make a slot that opens with the user's password or kit and holds another lock key.
- **Whoever can use the passkey.** On many computers the PIN of the user account is enough.
- **A client that somebody changed.** It gets the credential when the user types it.

## 10. Worked example

The vault of format.md, section 12, with the lock key `404142…5f`. The password `hunter22` of a field 7 of the entry `f0f1f2…ff`, with the nonce `101112…27`:

```text
info          7933702f312f6c6f636b000102030405060708090a0b0c0d0e0ff0f1f2f3f4f5f6f7f8f9fafbfcfdfeff
entry lock    f4930d601cd125aeecf6345410f150880113dc06a7a784679387aaff7391aa86
plain         000000096868756e7465723232, 51 zero bytes
sealed value  101112131415161718191a1b1c1d1e1f2021222324252627ec593dc281c63e38
              08362ea2cb0a0b6d0aedd85d0d4de8187ef1415d701d3e1dfcb52085efaec739
              bd7df823191de0d41910dc7e541506af6e4ce8ac5376cfbbdf19b95d9162ea3b
              9585102a8b75fd67
```

The lock key for a passkey, with the second secret bytes `808182…9f` and the nonce `191a1b…30`:

```text
sealed lock key  191a1b1c1d1e1f202122232425262728292a2b2c2d2e2f30f7f5a58bff839f04
                 7d3f2f8e55901f15f4710daab9368c20ba862d01478eedf2147b182104b5d1b3
                 e90d335975af83ed
```
