# Edits and merging

> **Format version `0x0002`.** See [README.md](README.md).

Every device edits its own copy of the vault and merges the files of the others. Merging the same contents gives the same result in any order and any number of times, with one exception that section 5 describes. Which files are merged can depend on when the removal of a device becomes known, and on whether the user wants a late file of that device (section 7, step 3). Merging never looks at a clock, at which device is running it, or at what was saved before.

## 1. Words

Stamps, ticks, lists, records, fields, notes and short fingerprints are defined in [format.md](format.md), sections 1 and 8. "Notes 3" means key 3 of this device's notes.

In examples, `A:5` is the stamp with tick 5 by device A, `{A:5, B:7}` is a list, and device ids are ordered A < B < C < N. Real ticks are much larger.

| Word | Meaning |
|---|---|
| List L **covers** stamp `d:t` | L has a tick for `d`, and it is at least `t` |
| List L **covers** list M | L covers every stamp in M. Every list covers the empty list |
| **Join** of two lists | Every device that is in either, with the greater tick |
| **Add** a stamp to a list | Join the list with the list that holds only that stamp |
| Entry **in the trash** | It has a trash list, and that list covers its included list |
| **Visible** entry | An entry that is not in the trash |

Example: `{A:5, B:7}` covers `A:4` and `{B:7}`, but not `A:6` or `C:1`. Its join with `{A:6, C:1}` is `{A:6, B:7, C:1}`.

## 2. Ticks, dates and the clock

### Next tick

```text
next tick:
  clock looks right:  t = max(clock ms × 65,536, notes 3 + 1)
  clock looks wrong:  t = notes 3 + 1
  t >= 2^63:          refuse with ClockExhausted, change nothing
  notes 3 = t
```

If the clock looks right and is 2^47 ms or more, that is also `ClockExhausted`: the multiplication must not overflow. The stamp is `[t, this device's current id]`.

Example: notes 3 is 65,536,007 and the clock says 1,000 ms (65,536,000). The next tick is 65,536,008. At 2,000 ms it would be 131,072,000.

### Raising the clock

After opening or merging a file, notes 3 becomes the greatest of:

- this device's notes 3, and the file's notes 3
- every tick in the file's shared contents: stamps of singles, versions and items, and all seen, cleared, included, trash and erased lists, also in unknown fields and collections
- the tick of every slot in the file

A number inside a key, a value or a mark is no tick, whatever it looks like, and the uploads in notes 1 and 2 do not count either. A file that is skipped or ignored raises nothing.

Without this, a device with a slow clock could change a password it has just received and lose to the older one.

Example: device B has notes 3 = 10 and merges a file with notes 3 = 40. The file holds an erased list `{A:38}` and a password slot with tick 31. B's notes 3 becomes 40, and its next edit gets at least 41.

### Dates

The client reads the clock once per open, edit, round or seal, and uses that value for all its ticks and dates. Creating, joining or restoring a vault counts as opening it.

- **Trash date:** the greatest of the clock, notes 4, the latest dates in all records of notes 2, also those of backups (section 7), and storage time if it was known at the last check of the clock (below), as it was then. This is used even while the clock looks wrong. So a slow clock makes the date too early only if no recent date is known (section 11).
- **All other dates** are the clock as it is.
- **Notes 4** becomes the greater of itself and the clock whenever the vault is opened, changed or sealed while the clock looks right. This alone does not cause a new file.

### Does the clock look wrong?

**Storage time** is known only if another computer gave it during this check, for example in the reply of a server. The time of a file in a local or synced folder is never storage time: it can come from the clock of this device, or be old.

If the last answer of the storage was more than 24 hours away from the clock, a client can save the difference, and use the clock plus this difference as storage time until the next answer. A smaller difference is never saved: the clock can go wrong later, and would then look right.

The check is part of opening, creating, joining and restoring. It is made after raising the clock and before the first tick, with or without storage time. All limits are 24 hours = 86,400,000 ms, and a difference of exactly 24 hours is still right. The clock looks wrong if any of these is true:

1. Storage time is known, and differs from the clock by more than 24 hours in either direction.
2. The clock jumped by more than 24 hours, in either direction, while the client was running: it differs that much from its value at the last check that found it right, plus the time that really passed since. That time comes from a monotonic clock that also counts sleep. Without one, and before the first check that found the clock right, leave out this check.
3. The clock is more than 24 hours behind the greatest latest date in notes 2. If storage time is known, dates more than 24 hours ahead of it are left out here.

While it looks wrong, the client warns the user, and takes ticks without the clock.

## 3. Joining fields

Two fields with the same number in the same record are joined by kind. "Greater value" compares encoded values (format.md, section 7).

### Different kinds

The field with the higher kind wins, whole. This can only happen to unknown fields.

### Kind 0, single

The field with the greater stamp wins. If the stamps are equal, the one with the greater encoded value.

| One side | Other side | Result |
|---|---|---|
| `A:5` "Mail" | `B:7` "E-mail" | `B:7` "E-mail" |
| `A:5` "b" | `A:5` "aa" | `A:5` "aa", because `626161` is greater than `6162` |

### Kind 1, history

A **version** is a stamp, a value and a **seen list**: which edits its author had seen. The **cleared list** says which versions are gone for good.

```text
join(H1, H2):
  cleared  = join of both cleared lists
  versions = all versions of both sides
             same stamp on both sides: keep the one whose encoded [stamp, value, seen list] is greater
             (secret fields of an entry, format.md, section 8: a sealed value first, lock.md, section 3)
  drop every version whose stamp is covered by cleared
```

Merging never trims anything else. Reading a history:

| Word | Meaning |
|---|---|
| **Current** version | The one with the greatest stamp |
| **Replaced** version | Its stamp is covered by the seen list of *another* version in the same history |
| **Conflict** | The versions that are not replaced hold more than one different value. Shown as "Changed on two devices" |

Example. Both devices start with `A:5` "old", seen `{}`.

1. A writes "red": `A:8` "red", seen `{A:5}`.
2. B, who has not received that, writes "blue": `B:9` "blue", seen `{A:5}`.
3. Joined: three versions. `A:5` is replaced. `A:8` and `B:9` are not, and their values differ, so there is a conflict. `B:9` is current.
4. B's user picks "red". That is a new version `B:12` "red", seen `{A:8, B:9}`. The other three are now replaced, and the conflict is gone.
5. B clears the history: cleared `{A:8, B:9}`, one version `B:12`. Joining an old copy that still has `A:5` and `A:8` does not bring them back.

If both devices had typed "red" in steps 1 and 2, there would be two unreplaced versions with equal values, and no conflict.

Two versions can replace each other, because a seen list can cover later stamps. Then no version is left that is not replaced, and that is no conflict either.

A conflict in a field that does not fit the entry's type (section 6), or that this version does not know, is not shown, because the user could not end it. The first can happen after two types were merged. The versions stay. In an unknown secret, such a conflict also keeps an entry from being unlocked for good (lock.md, section 4). A conflict in field 17 is shown in every known type, because it does the same. It can only be one of sealed values: two devices that lock the same passkey make different bytes.

### Kind 2, mark

The greater encoded value wins.

Example: device record field 4. `[7, 2222…, 900]` and `[9, 1111…, 950]` give the second, because the encoded sequence 9 is greater than 7.

### Kind 3, items

All keys of both sides. A key on both sides is joined like a single: greater stamp, then greater encoded value. `null` is a value like any other, and removed items stay as `null`.

Example with the key `https://a.example`:

| One side | Other side | Result |
|---|---|---|
| `A:5` 0 | `B:7` null | `B:7` null: it stays removed when an older file comes in |
| `B:7` null | `A:9` 1 | `A:9` 1: added again later |

## 4. Joining the larger parts

| Part | Rule |
|---|---|
| Record | All field numbers of both sides. On both sides: join the fields |
| Settings | Join as a record |
| Devices, unknown collections | All ids of both sides. On both sides: join the records |
| Entry type | The higher number |
| Entry included list | Join |
| Entry record | Join as a record |
| Entry trash | On one side: keep it. On both: the later date, and the join of the lists |
| Erased entries | All ids of both sides. On both sides: join the lists |
| Slots | All (type, slot id) pairs of both sides. On both sides: the slot with the greater stamp, or with equal stamps the greater contents in byte order. The slot is taken whole |
| Notes | Never joined. Section 7 says what a device writes down |

Nothing is removed because it is empty: an empty record, history or collection stays. An unknown collection on one side only is kept.

Slots are taken only from genuine files. Joining them never fails because of their size: section 7, step 9 checks it after all files are merged, and format.md, section 5, step 5 when a file is written.

## 5. Merging shared contents

```text
merge(X, Y):
  1. join settings, devices, erased entries and unknown collections (section 4)
  2. take the entries of X and of Y that are not erased, and join them (section 4)

  an entry is erased if the joined erased entries have its id with a list that covers its included list
```

- An entry with an edit that nobody who erased it had seen stays, although its id is in the erased entries. All of that copy stays, also versions that were cleared elsewhere since (section 11).
- Step 2 looks at each side by itself. A copy that is erased is left out, and brings nothing into the one of the other side.
- The erased entries keep the id and its list for good. If the entry is erased again, the lists are joined.
- Merging never fails because of size. The limits for the file and for CBOR items are checked where those for slots are (section 4).

**Order of merging.** The order can decide how much *already erased* content comes along in an entry that stays, because step 2 leaves out whole copies. After the devices have exchanged files, they agree on that too. For everything else, any order gives the same result. A version in a history that nobody who erased the entry had seen is never lost this way. A single value, such as a name, can be: the newest one wins as always, even if it was already erased.

### Example: trash

Entry E has included list `{A:5}`.

1. B trashes it at date 1000: trash `[1000, {A:5}]`. That covers `{A:5}`, so E is in the trash.
2. A, who has not received that, renames it with `A:8`. A's included list is `{A:8}`.
3. Merged: included `{A:8}`, trash `[1000, {A:5}]`. The trash list does not cover `A:8`, so E is visible again, with the new name.
4. Trashed again at date 1500: trash `[1500, {A:8}]`.

### Example: erase

1. B erases E, which it knew as `{A:5}`. B has erased `E: {A:5}` and no entry E.
2. A has renamed E with `A:8`, included `{A:8}`. When merged, `{A:5}` does not cover `{A:8}`: E is visible again, and stays in the erased entries with `{A:5}`.
3. B trashes and erases E again. Erased: `E: {A:8}`.
4. C still has E with an edit `C:9`, included `{A:5, C:9}`. The list does not cover `C:9`, so the copy of C comes back. Its name is the one from before `A:8`.
5. An old copy with included `{A:7}` comes in. It is left out.

## 6. Edits

### Rules for every edit

- Checks run in this order, and the first failure decides. A failed edit changes nothing. Text that is not valid Unicode is refused before all of them (format.md, section 8).
  1. The vault is read-only, or this device was removed (section 7, step 1): `ReadOnly`
  2. An existing entry is edited, but it does not exist or is in the trash: `NotFound`
  3. The edit does not fit the entry's type or state: `NotAllowedForType`
  4. The picked version, or the website to remove, does not exist: `NotFound`
  5. The value is not allowed by the field tables of format.md: `InvalidValue`
  6. A value that the user enters is over a limit, or the edit adds a website (new, or `null` before) and the entry would then have more than 100: `TooLarge`. Picking a version and removing a website never give this: the value is in the vault already
  7. The edit needs a tick and there is none: `ClockExhausted`
- One edit can write several values of an entry, all or none of them. Each check is made for all values before the next check. No value at all, except in a new entry, or two for the same field, website or used recovery code: `InvalidValue`, in check 5. For check 6, the websites are counted as they are after the whole edit.
- More than 100 recovery codes, or one with more than 256 bytes (format.md, section 11): `TooLarge`, in check 6. An id that is there twice and an empty code give `InvalidValue`, in check 5.
- Every value that is written gets a new tick of its own. An edit that writes several values takes them in ascending order of field number, and within a set of items in ascending order of encoded key.
- Every stamp used in an entry is added to its included list.
- Writing the value that is already there is a normal edit.
- Entries can have an extra lock. lock.md, section 4 says which edits then need a key.

| Entry type | Fields that can be edited |
|---|---|
| 1 code | 1 to 6, 10, 18, 258 |
| 2 password | 1 to 5, 7, 10, 18, 258 |
| 3 token | 1 to 5, 8, 9 |
| Unknown | None: `NotAllowedForType` |

**A new entry** of type 2 can also have fields 17 and 257, the passkey of a website (format.md, section 8). A client writes both or none, for the same passkey, so that they fit each other. An ES256 key that is no private key of the curve gives `InvalidValue` in check 5 (passkeys.md, section 7). In an entry that exists already, both give `NotAllowedForType`.

Picking a version of a field and clearing its history are possible for the same fields, and also for field 6 of type 2 (format.md, section 8) and for fields 17 and 18 of types 1 to 3: nothing new is entered there. A later version does the same with every field from 17 to 255 that it knows. `null` can be written to fields 2, 3, 4 and 9. For the name and all others it gives `InvalidValue`.

### What each edit writes

| Edit | Effect |
|---|---|
| New entry | A random id, type 1, 2 or 3 (else `InvalidValue`, checked right after check 1), and its fields as below. No key 4 |
| Set a single value | `[0, stamp, value]` |
| Set a history value | `write`, below |
| Add or change a website | Item `[address, stamp, 0 or 1]` |
| Set the recovery codes | `write` with the list, or with empty text if there is none. Then each of them that the user marked as used, as below |
| Mark a recovery code as used | Item `[id, stamp, 1]` in field 258. Nothing, and no tick, if it is there already. The id is not checked against field 18 |
| Remove a website | Item `[address, stamp, null]`. `NotFound` if it is missing or already `null` |
| Pick a version | `write` with the value of the picked version. To dismiss a conflict, pick the current version |
| Clear history | `clear`, below |
| Trash | Key 4 becomes the trash join (section 4) of the old key 4, if any, and `[trash date, copy of the included list]`. No tick |
| Restore | Only from the trash, else `NotAllowedForType`. A new stamp is added to the included list. Nothing else changes; key 4 stays |
| Erase | Only from the trash, else `NotAllowedForType`. The entry is removed, and its id goes to erased entries with its included list, joined with the list that is there already, if any. No tick |

For restore and erase, `NotFound` means only that no entry has this id.

Only the user erases entries. They can do that at any time, also while the clock looks wrong. The trash date only says since when an entry is in the trash: nothing is erased because of it.

```text
write(history, stamp, value):
  seen = cleared list, joined with the seen list of every version, with the stamp of every version added
  open = all versions that are not replaced
  add the version [stamp, value, seen]
  replaced = all replaced versions, newest stamp first
  for all but the first 10 of them, if not in open: add the stamp to the cleared list
  drop every version the cleared list covers

clear(history):
  if there is no such field, or no version is replaced: do nothing, take no tick
  add the stamps of all replaced versions to the cleared list
  drop every version the cleared list covers
  take a new tick, and add its stamp to the entry's included list only
```

Only `write` and `clear` move the cleared list. The stamp in `clear` makes the clear an edit that an erasing device can have missed. If it did, the entry stays with its cleared list, and the cleared versions stay gone. Without the stamp, the entry would be erased with that list, and an older copy that stays because of another edit would bring them back. If the erasing device had seen the clear, the stamp does not help, and such a copy does bring them back (section 11).

Example of trimming: A writes 12 passwords with ticks 1 to 12. After the 12th there are 11 replaced versions, one too many. The cleared list becomes `{A:1}`, and the versions `A:2` to `A:12` stay. The seen list of `A:12` is `{A:11}`.

Example of an open version: B was offline and wrote `B:2`, while A wrote `A:3` to `A:13`. Merged, `B:2` and `A:13` are open. A writes `A:14`. That replaces both, and `B:2` is now the oldest of 12 replaced versions. It stays, because nobody may have looked at it, and only `A:3` is cleared. The next write clears `B:2` too.

If one edit writes several versions to one history (section 12), `open` has what was not replaced before the first of them.

Example of seen lists after clearing: the history from section 3 has cleared `{A:8, B:9}` and `B:12` with seen `{A:8, B:9}`. A then writes `A:14`: its seen list is `{A:8, B:12}`.

Example of restoring: E has included `{A:5}` and trash `[1000, {A:5}]`. B restores it with tick 9: included `{A:5, B:9}`. The trash list no longer covers it, so it is visible.

### Adding imported entries

A list of new entries, for example from the file of another app, is added in one change: all of them or none.

- The checks for a new entry are made for each entry in the order of the list, up to check 6, and the first failure decides. Only then come the ticks: `ClockExhausted`. At the end, if the vault as a file would be over 3 MiB (3,145,728 bytes), with notes 7 counted as in format.md, section 5, step 5: `TooLarge`. An empty list changes nothing, and is no error.
- The entries are written in the order of the list, each as "New entry" above. So the ticks rise in that order.

The limit leaves room below the 4 MiB of an upload. Adding a single entry by hand does not have it.

**Before that, the client asks which entries are there already.** `ReadOnly` as in check 1. Otherwise the answer for each entry is the first of these that is true:

| Answer | Meaning |
|---|---|
| It cannot be added | One of the checks 2 to 6 for a new entry fails. The answer has the error. The client leaves the entry out, and names it with the reason |
| The same | An entry of the vault is the same (below) |
| Repeated | An earlier entry of the list is the same, and can be added. The answer names the first one |
| Same name | An entry of the vault has the same type, name and account |
| No | None of these |

Two entries **are the same** if they have the same type, a secret that is not empty, and:

| Type | Equal |
|---|---|
| 1 code | The secret, the algorithm, the digits and the period |
| 2 password | The password, the credential id of the passkey, the account, and the addresses of the websites. If there is no website, also the name |
| 3 token | The token |

- The secret of type 2 can be the password, the passkey or both. A password or passkey that is missing on both sides is equal there. One that is missing on one side only is not: otherwise a passkey that the vault does not have would be left out. The credential id is that of field 17. A passkey there that is sealed or has not its form is the same as none.
- Of an entry in the vault, only the current version counts. An entry with an earlier version, or with the other value of a conflict, can only have the same name.
- Secrets and addresses are compared as they are. Names and accounts are compared without white space (the Unicode property White_Space) at both ends, then in NFKC (codes.md, section 1), then with each character in lower case. Missing, `null` and empty are equal.
- Entries in the trash count too. If more than one entry fits, one that is not in the trash comes first, then the one with the smallest id.

The client chooses at first all that can be added, except for those that are the same or repeated. It says which ones have the same name: the user may have a new secret there, and only one of the two may work. For one that is the same as an entry in the trash, it offers to restore that. "The same" and "repeated" speak only of the values in the table above. If another value differs, such as the notes, name, account, websites or expiry date, the client shows it.

### Vault-wide edits

A client asks for the master password or the recovery kit before it changes the password, makes a kit, writes a pairing or storage update code, chooses where the vault is stored, or ends sync for all devices. It checks that against the slots of the open vault, and never takes the vault key for it: whoever finds an open vault has that. As long as an earlier file is kept after `PasswordChanged` or `KitChanged` (section 7), what opens that file is enough too. A user who has neither can still copy everything to a new vault (section 13).

This stops somebody who uses the client, and not somebody who reads the vault key from its memory (section 11, "Storage and forged files").

| Edit | Effect, in order |
|---|---|
| Vault name | Settings field 1 |
| Device name | Field 1 of this device's record |
| Change the master password | A new type 1 slot with a new stamp and setting 1 (or 2 on a device short of memory), made with the secret key that belongs to the vault key (format.md, section 2). That key does not change, so the client has nothing else to store. This also replaces a password slot of a later version, if the user wants that |
| New normal kit | A new random recovery code. A new type 2 slot with a new stamp. Then an item in settings field 3 with the next tick |
| New strict kit | A type 2 slot with a new stamp and empty contents. Then the item. The kit holds the secret key, which does not change. `NeedsNewerVersion`, right after check 1, if the password slot is one of a later version (format.md, section 4): a strict kit works only with the master password, so this version could open the vault with neither. `WrongCredential`, right after that, if the client did not ask for the master password that opens the vault now, but for the kit or an earlier password: a user who has forgotten the password would lose the vault |
| Remove a device | Field 4 of its record, as described below. No tick |

After a new master password or kit, the client also writes every earlier copy again that it keeps on this device (format.md, section 5).

After a new kit, the client first keeps the saved file from before, as after `KitChanged` (below), until the user has the new one. Otherwise nobody could open the vault with a kit if the client ended before it showed the code.

**Removing a device:**

1. This device itself: `NotAllowedForType`.
2. If that device's file can be read, run a round with it (section 7). If the round does not complete, the device is not removed. A file that an existing removal mark drops stays dropped, and the removal goes on. A file that cannot be read does not stop the removal either: the client then warns that the latest changes of that device may be missing.
3. The new mark is the sequence and short fingerprint of the newest known file, and the date.
4. If the device has no record, create one with field 4 only. If field 4 exists already, join the two marks (section 3), then use the earlier of the two dates.

**After a removal** is uploaded, the client reads storage again, because the removed device can have uploaded a file in the meantime. All devices ignore that file from then on (section 7, step 3), and the removed device may never come back. So on the report `RemovedDeviceChanged` the client asks the user. Only if the user trusts that device, the client runs a round with the answer that the files of this device are merged (section 7, step 3). The other devices get the contents with the next file of this device.

A removal also ends the access of that device to the storage, at the latest once the removal is uploaded. Our server does this for one device (sync.md, section 3), and there the client does it before it merges the last file, so that nothing new comes in between. S3-compatible storage has one key for all devices, so there the client tells the user that only a new key keeps the removed device out.

The client does not remove the device again for this. A greater mark would no longer match the file, so marks in it would count: if the devices removed each other, this device would then be removed too. So removals that the removed device made after its own removal do not count. If the user wants them, they remove those devices here.

For a stolen device the answer is fresh keys, not merging. The client never deletes the file of a removed device that it has not merged without asking the user.

The **newest known file** of a device is the one with the greatest sequence, then the greatest short fingerprint, among its records in notes 2 and its file if that was just merged. The record of a backup does not count. If there is none: sequence 0 and 8 zero bytes.

**New vault.** Random vault id, device id, vault key and lock key; no entries. The two names are checked like in an edit (checks 5 and 6). Ticks are taken in this order: vault name, password slot, recovery slot, kit item, then this device's record fields 1, 2 and 3. Without a kit, the recovery slot is empty, with a tick of its own like any slot. Only the kit item and its tick are left out. The notes start with empty arrays, and 0 in notes 3 and 4. All this happens in memory, and the vault is saved once, at the end.

## 7. Merging files

### The saved vault

A device keeps, together and saved in one transaction:

- the **saved file**: its last sealed file
- the **upload mark** of exactly that file: none, *started* or *finished*. A newly sealed file has none
- whether this device was removed (step 4 below)
- about the last *finished* upload: its content digest, the clock at that moment, and the number of **repeats** (section 9). A newly sealed file does not change these

The mark is kept outside the file, because a file cannot contain its own fingerprint. When the device opens its saved file:

1. Raise the clock from the file itself (section 2).
2. Mark *started* or *finished*: add `[sequence, short fingerprint, last tick]` of the saved file at the end of notes 1, unless it is there already. If there are now more than 1,000, drop the first.
3. Mark *finished*: set notes 7 to the sequence and content digest of the saved file.

**Exporting.** A **backup** is a copy of the saved file that the user gets. Before the client gives it away, it sets the mark of that file to *started* if it has none, in one transaction (as in section 9, step 2). *Finished* stays. An open vault follows the mark. Nothing is uploaded, so this is also done for a file over 4 MiB and on a removed device. The mark is outside the file, so it is also set for a vault that is locked or opens read-only. When the backup is restored elsewhere, the files of the new device say something about it, and this device then knows that it was no copy.

### Reports

A merge gives the user a set of reports. Their order has no meaning.

| Report | Meaning |
|---|---|
| `Unreadable(device)` | Any other failure in reading the file, also `WrongPlace` |
| `NotRecognised(device)` | The file starts with `Y3PV` but has another format version or object type (format.md, section 6, steps 4 and 6), or is over 4 MiB. Nothing is proven, because the header is not authenticated. The client suggests updating |
| `NeedsNewerVersion(device)` | Genuine, but its minimum reader version is above 1, or its contents gave that error |
| `OlderThanKnown(device)` | Storage gave an older file than someone has seen, of a device that was not removed |
| `DifferentThanKnown(device)` | Same sequence as a known file, but another file |
| `Missing(device)` | A known file is no longer in storage |
| `StorageWentBack` | This device's own file in storage is an older one |
| `BecameNewDevice(old, new)` | This device took a new id |
| `RemovedHere` | This device was removed by another one |
| `SlotsNotExpected` | Joining only: no merged file has the slots fingerprint of the pairing code |
| `Moved(device, kind, date)` | A merged file of this device has notes 6 |
| `RemovedDeviceChanged(device)` | Step 3 dropped a file of this removed device, and after the round this vault does not know that file (no record in notes 2 is of it or lists it, also not that of a backup). It can have changes that nobody else has |
| `PasswordChanged(device, date)` | The vault has another slot of type 1 than before the round. The old master password does not open it any more, unless the new one is the same |
| `KitChanged(device, date)` | The same for the slot of type 2. A normal kit from before does not open the vault any more. Strict kits still do, with the current master password |
| `EntryCameBack(id)` | The vault has an entry with this id, which it did not have before the round, and which is also in its erased entries (section 5) |

The last three are given only by a round that completes, because no other one changes the vault. A slot is another one if its stamp or its contents differ. The stamp is authenticated with the wrapped key (format.md, section 4), so with another stamp alone nothing opens the slot any more. Only an empty slot that replaces an empty one is not reported. The device and the date of a changed slot are those of its stamp: the date is the tick divided by 65,536, rounded down to milliseconds. It is about right, not exact, because ticks can be ahead of the clock.

`EntryCameBack` is not given for an entry that is visible again because somebody took it out of the trash or edited it. The client sees that by comparing the list of entries before and after the round.

**After `PasswordChanged` or `KitChanged`,** the user can be locked out: two devices can have changed the password before they synced, and then the later change wins, also if that is the password that the user has forgotten. A removed device that still has the vault key can change both on purpose. So the client shows these reports while the vault is still unlocked. It asks for the password or kit that opens the new slot, or offers to set a new one, which needs one that still unlocks the vault here (section 6, "Vault-wide edits"). Until one of these has worked, it keeps the saved file from before the round, which the old password or kit still opens. It keeps it in the transaction that saves the new file, so that a crash loses neither the file nor the report. If the new slot of type 2 is empty, no recovery code opens it, and it is enough that the user has read that. If the new slot of type 1 is one of a later version (format.md, section 4), the client says that y3p needs an update for the new password. The kept file stays until the updated client has opened the new slot, or the user has set another password.

Only then does the client write every earlier copy again that it keeps on this device (format.md, section 5), in one transaction. Otherwise they would still open with the old password or kit. The kept file is deleted in that transaction, or written again like the others if it stays as an earlier copy.

If a credential does not open the saved file, also because that needs a newer version, the client tries the kept file. If it opens that one, the client opens the saved file with the vault key from it, and shows the report again. The place of the kept file is the device id from before that round. It never takes the place of the saved file, which can have newer edits. A later round does not replace the kept file either: the user may know only the password of the first one.

**Which files are still old.** The file of a device that has not synced since then still opens with the old password or kit, for anyone who can read storage. So a client can say which devices have to sync once more. For a file that a round has merged, compare its slots with those of the vault:

- It has the old password if its slot of type 1 is not empty and is another one (above).
- It has an old kit if its slot of type 2 is not empty and is another one.

An empty slot opens with nothing.

This is right only for merged files: the slot of a file that was not merged can be the newer one. A file of another vault gives `WrongPlace`.

### One round

A round merges the files read from storage into the open vault, or none if storage only gave its list. Each file comes with the device id under which it was stored, at most one per device id (more: `InvalidValue`). Their order does not matter. If another device's file is listed but its download fails, the round goes on without it. A client that cannot hold all files leaves some out in the same way: it still gives the complete list, and tells the user which files were not read. The **own file** is the one stored under this device's id. All steps use the device id from before the round unless they say otherwise.

- **Lock.** A round holds the upload lock (section 9) from reading storage until the result is saved. A round that an upload runs uses the lock that the upload already holds.
- **All or nothing.** A round that is stopped, refused or waiting for an answer (section 8) changes nothing, with three exceptions: step 4 saves the removal, a file that step 5 added to notes 1 stays there, and notes 7 and the repeats stay as step 7 left them. If step 5 split, notes 7 is removed. Such a round does not report `BecameNewDevice`, because no id was taken.
- **Waiting.** A complete round that has to wait (section 8) is not finished. It does not give the three reports of a round that completes.
- **Saving.** After any round outside section 10, the client seals and saves a new file if the shared contents, the slots, or notes other than notes 4 changed. Without a new file for a removed notes 7, the *finished* mark of the old one would set it again. Changed repeats are saved too, without a new file.

1. **Removed before.** If this device is saved as removed, or its own record in the shared contents has field 4: report `RemovedHere` and stop.
2. **Open** every file (format.md, sections 6 and 8), with this vault's id and the file's device id as its place. Those that fail are reported and dropped. A file from storage that is over 4 MiB is not opened. It is `NotRecognised` if it starts with `Y3PV`, because a later version may allow larger files, and otherwise `Unreadable`. So a client can stop a download right after 4 MiB. `OutOfMemory` stops the round.
3. **Ignore removed devices.** A **removal mark** is field 4 of a device record. It matches a file of that device with a greater sequence than its own. This device's own file is never matched, and a mark for the same device as the file it is in is ignored in the whole round, also in step 8. If devices removed each other, the earliest removal wins:
   1. List the marks of this vault and of all files by date, then by id of the removed device, then by encoded value.
   2. Take them in this order. Skip a mark from a file if a mark taken before it matches that file. Marks of this vault are never skipped.
   3. Drop every file that any taken mark matches, also if a greater mark for the same device was taken. If this vault does not know a dropped file after step 8, report `RemovedDeviceChanged`. But a file is not dropped if the user has answered, for this round, that the files of its device are merged.

   Nothing else changes with that answer. A mark in such a file is still skipped if a mark taken before matches the file. A skipped mark is ignored in the whole round, also in step 8.

   Ignoring a mark leaves out field 4 only. The record that had it is merged like any other, also if nothing else is in it.
4. **Removed now.** If a taken mark is for this device's id: save that this device was removed, report `RemovedHere` and stop. Nothing else of this round is kept, and there is no split. Otherwise join the taken marks into this vault's device records: field 4 only, in a new record if there is none. The files they came in may have been dropped.
5. **Claims.** Do "Copied devices" below. This may change the device id.
6. **Replays.** Report older and different files ("Older and missing files" below).
7. **Own file.** Only if step 5 did not split. The first that applies:
   - Storage's list of files is known and the own file is not in it: if notes 7 is present, report `Missing` for this device and remove notes 7.
   - The own file was reported `NotRecognised` or `NeedsNewerVersion`: notes 7 stays.
   - The own file was reported `Unreadable`: remove notes 7.
   - The own file was opened and has notes 6 (section 14): remove notes 7. It belongs in the storage that this device left.
   - The own file was opened, and its short fingerprint is the last one in notes 1, or that of the upload in notes 1 with the sequence in notes 7: its upload has arrived. Set notes 7 to its sequence and content digest, and the repeats (section 9) to 0.
   - The own file was opened and is another one: if notes 7 is present and its sequence is greater than the file's, report `StorageWentBack`. Then remove notes 7.
8. **Merge** the files one after the other: the own file first, then by device id ascending. For each file:
   1. merge the shared contents (section 5) and join the slots (section 4)
   2. raise the clock (section 2)
   3. remember its records (below)
   4. if it has notes 6, report `Moved`

   Then report missing files ("Older and missing files" below), and dropped files that are not known.
9. **Limits.** If the vault as a file would now be over a limit of format.md, section 5, step 5: refuse with `TooLarge`. No earlier step refuses because of size.
10. **Large removals.** Do section 8. After **Keep them**, do step 9 again. If that refuses, the client shows the entries answered with **Keep them** again, and the user can accept their removal instead. If the user does not, the round is refused.

An old file is merged like any other. It cannot undo anything newer.

Example of step 3: B's file 4 has a removal mark for D with sequence 7. D's file 9 comes in the same round, or B's mark is already in this vault: file 9 is dropped. D's file 7 would be merged. If this vault has a mark with sequence 7 and B's file brings one with 9, D's file 9 is still dropped, and can come in with the next round.

Example of devices that removed each other: A removed B at date 100, with sequence 7. B had not received that and removed A at date 150, with sequence 4. Storage has A's file 5 and B's file 8. A's mark comes first and matches file 8. So every device except B skips B's mark and drops file 8, and A stays. B takes its own mark too, but A's comes before it: B gets `RemovedHere`.

Example of step 7: the upload of file 7 finished. File 8 reached storage, but the reply was lost. The upload of file 9 failed. Storage has file 8, which is not the last one in notes 1 (9) and not lower than notes 7 (7). There is no report, notes 7 is removed, and the device uploads again.

### Remembering files

Notes 2 holds **records** of other devices' files. A record with sequence 0 is that of a **backup** that was restored (section 10): nobody says that this file was ever in storage. Its date and uploads count like those of any other record. Normally there is one record per device. If a device was copied and neither copy's file follows from the other, both files have a record, and each copy will find the other's and notice. An older file can also get a second record when it is no longer among the last 20 uploads of the newer one. That is harmless.

```text
remember(device, sequence, short fingerprint F, latest date, uploads, listed):
  1. device is this device's id (the new one after a split): stop
  2. a record of this device has F among its uploads: stop
  3. remove every record of this device whose short fingerprint is in listed
  4. there is no record of this device with F: add one, with the last 20 of uploads

between a backup and a file that is none:
  in step 2, the record of a backup does not stop the file
  in step 3, a backup does not remove the record of the file
  in step 4, the file replaces the record of a backup with the same F
```

So a backup never takes the place of a file, whichever comes first.

"This device" in steps 2 to 4 is the `device` being remembered. For each merged file, call it:

1. for the file itself, with `uploads` and `listed` both the whole notes 1 of the file. A file that is being restored gets sequence 0 here. Skip this for the own file, unless the device split in this round. After a split, the own file belongs to another device, the old id
2. then for each record in notes 2 of the file, in order, with `uploads` and `listed` both the record's uploads

A record is removed only in step 3, never because its sequence is lower. Taking over the records of others is needed: the merged file already includes the contents of those files.

Example. B's files 10, 11 and 12 have short fingerprints f10, f11 and f12. File 12 lists f10 and f11.

- A remembers f11 and merges file 12: f11 is listed, so only f12 stays.
- C's file then brings a record for f11. f12 has f11 among its uploads, so nothing changes.
- A copy of B, made after file 10, uploads its own file 11 with g11, listing only f10. D's file brings that record. f12 does not list g11 and g11 does not list f12, so A now has both.

Example of a backup. B made one after file 11. It has short fingerprint b, and lists f10 and f11. It was restored on N, and A, which remembers f11, merges N's file with the record of the backup. A now has f11 and b. In the other order it would be the same. File 12 then lists f10, f11 and b, because exporting put b in B's notes 1. So only f12 stays.

### Copied devices

Two copies of a device with the same id would make different edits with the same stamps. This happens when a computer or browser profile is copied, or an old local vault is restored. A copy is found by comparing what files say about this device with notes 1.

First, a file can show that the **saved file** of this device has left it, whatever the mark says: a copy of this device uploaded or exported exactly this file. Then nothing in it is unknown to this device. Add the saved file to notes 1, as if its mark was *started*, if one of these is true:

- the own file has the fingerprint of the saved file
- a record for this device, in notes 2 of another remaining file of the round, has the short fingerprint of the saved file, and its sequence or 0

A **claim** is a sequence, a short fingerprint and an upload list:

- the own file claims its own sequence and short fingerprint, with its notes 1
- every other file claims each record for this device in its notes 2, with that record's uploads

```text
for every claim in every remaining file of the round:
  if its short fingerprint is in notes 1: skip                          a normal upload of ours
  if notes 1 holds 1,000 uploads and the claim's age is lower than the sequence of the first:
    if it comes from another device's file: skip                        too old to know
    if merging the own file would leave the content digest unchanged: skip
join the claims that are left and have the same short fingerprint:
  the greatest sequence, and all uploads of their lists
a claim follows from another one if that has a lower sequence, and its short fingerprint
  is in the claim's upload list. Also over several steps
for every claim that no other one follows from:
  list   = its upload list, and those of all claims that it follows from
  common = greatest last tick among uploads in notes 1 whose short fingerprint
           is also in list; 0 if there is none
if there was such a claim: split(smallest common)
```

- The **age** of a claim is its sequence. For the record of a backup it is the sequence of the last upload in its list, or 0 if the list is empty.
- "Would leave unchanged" means merging that one file into the vault as it was before the round.
- Claims that follow from each other are about one line of files, and only the last one of a line counts. The others can still show an upload that both sides know, because a record has only 20 uploads.
- A claim about a backup has sequence 0. So others can follow from it, but it never follows from another one. That can only make `common` lower.

Example. An old copy of D has only upload 1 in notes 1, with last tick 50. Storage has D's own file 25, whose notes 1 has uploads 1 to 24, and B's file with a record of D's file 26. That has only the uploads 6 to 25. File 26 follows from file 25, so it alone counts, with uploads 1 to 25 in the joined list, and `common` is 50. With its own list alone, `common` would be 0, and all entries that D erased since then could come back.

```text
split(common):
  old = this device's id;  new = a new random device id
  1. in the shared contents:
       every stamp old:t with t > common becomes new:t
         (singles, versions, items; in all records, known and unknown)
       every list with old:t where t > common gets old:common and new:t
         (seen, cleared, included, trash, erased; leave old out if common is 0)
     put histories and lists back in their order
     ids of device records, item keys, marks and slots do not change
  2. this device's id = new;  the next sequence is 1
     notes 1 = empty;  remove notes 7
     all other notes stay, also notes 2 and notes 3
  3. add a device record for new, one new tick each: field 1 the name in old's record
     (left out if it has none), field 2 the clock, field 3 2
  4. report BecameNewDevice(old, new)
```

Slot stamps keep the old id, because they are authenticated inside the slot. If both copies changed the password or the kit, one slot wins as always (section 4), and the other password or kit simply stops working.

Afterwards the client also moves its local secrets (codes.md, section 5), deletes the mark of its last backup (section 12), and gets access to storage for the new id. The new device has the name of the old one. So the client tells the user, on both, when two devices that were not removed have the same name: whoever did not copy a device learns that somebody else did.

A split can show an extra "Changed on two devices". Apart from the limits in section 11, it never hides an edit.

Example. Device A was copied. Both copies know the uploads with last ticks 60 and 100. This copy then edited another entry F with tick 110 and erased it, and wrote a password in E with tick 120. The other copy renamed E with tick 200 and uploaded. B received that, made an edit `B:210`, and trashed E.

This copy's state, with the new id N and `common` = 100:

| Part | Before | After the split |
|---|---|---|
| E, name | `A:60` "Mail" | `A:60` "Mail" |
| E, password versions | `A:90` "x", `A:120` "y" | `A:90` "x", `N:120` "y" |
| Seen list of "y" | `{A:90, B:70}` | `{A:90, B:70}` |
| E, included | `{A:120, B:70}` | `{A:100, B:70, N:120}` |
| Erased F | `{A:110}` | `{A:100, N:110}` |

B's file has E with included `{A:200, B:210}` and the same trash list. Merged:

- included `{A:200, B:210, N:120}`, which the trash list does not cover. E is visible, with the name "Post" from the other copy and the password "y".
- Without the split, `{A:200, B:210}` would have covered `A:120`. E would have stayed in the trash, and "y" would have been erased with it, though B never saw it.

### Older and missing files

This only makes reports. Nothing is left out of the merge because of it.

**Known files** of a device are pairs of sequence and short fingerprint from: this device's notes 2 before the round, notes 2 of every remaining file of the round, and, when joining, key 5 of the pairing code. Records of backups are left out: nobody can expect these files in storage. The uploads inside a record are not known files either.

For each remaining file of another device, first match only:

1. A known file of that device has a greater sequence, and its record has no field 4 after step 4 of the round: `OlderThanKnown`.
2. A known file of that device has the same sequence and another short fingerprint: `DifferentThanKnown`.

If storage's list of files is known: for each other device that has a known file, is not in the list, and has no field 4 in its record in the merged contents (after step 8): `Missing`.

Example: this device remembers B's file 5. Storage offers B's file 5 and C's file, whose notes know B's file 7. The report is `OlderThanKnown(B)`. File 5 is merged anyway.

The older file of a removed device can stay in storage for good, so it is not reported. Another file with the same sequence is reported also then: it passes the removal mark and is merged, and it can hold edits of a copy.

## 8. Large removals

**Before** is this vault just before step 8 of the round, after a split. **After** is the merged result.

- **Would be trashed:** entries that are visible before and in the trash after.
- **Would be erased:** entries that are visible before and are not there after.

Entries that were already in the trash before do not count.

The removals are **large** if both together are at least 10, and 4 times that number is more than the number of visible entries before. So 10 of 39 is large, but 10 of 40 and 9 of 12 are not.

An entry is **answered** if the client already asked about it in this round, unless it was last shown as trashed and would now be erased. The client asks if one of these is true:

- The removals are large, and at least one of them is not answered.
- An entry that was last shown as trashed would now be erased.

It shows every entry that is not answered, and whether it would be trashed or erased. The user accepts, or answers **Keep them**. After the answer the round starts again from reading storage. An answer counts for each entry it was given for until the round is complete, also if fewer entries would be removed by then. The same is true for the answer that the files of a removed device are merged (section 7, step 3). A later answer for an entry replaces the earlier one.

**One question at a time.** From the question until the round that asked it ends, every other round of this vault waits too when it gets to step 10, for example in another tab, even if it has nothing to ask. Afterwards it starts again from reading storage. A waiting round, also the one that asked, lets go of the upload lock. An upload does not wait: it stops at once (section 9, step 1). If the round that asked ends without being complete, for example because the client is closed, the question and its answers are gone, and the next round asks again.

If the client does not have to ask (again), the entries answered with **Keep them** are kept, and all other removals happen:

```text
keep:
  for each entry answered with Keep them that would be trashed or erased, in ascending order of id:
    if it would be erased: put it there again, as it was before
    take a new tick and add its stamp to the included list of the entry
```

Keep runs after all files of the round are merged, so the new ticks are above everything in them. Two devices that both keep an erased entry end up with one copy.

Example: E, included `{A:5}`, is visible here. B's file has erased `E: {A:5}`. After the merge E is gone, because it holds nothing B had not seen. Keep puts it there again. With the new tick `A:20` its included list is `{A:20}`, which the erased list `{A:5}` does not cover.

## 9. Uploads

A device writes only its own file in storage. A removed device (section 7, steps 1 and 4) never uploads as this device again, and its vault takes no more edits (section 6). What was edited before can still be saved. The client offers to join as a new device (section 10), or to export.

**It needs to upload** if notes 7 is missing or its digest is not the current content digest. Changed notes alone never cause an upload. (A notice is the one exception: section 14.) If the saved file is over 4 MiB, none of the steps below is done.

Uploads of one vault run one at a time, under an upload lock that is held from step 1 until the last step. Rounds use the same lock.

1. **Read this device's own file from storage again.**
   - Storage says there is none, or it is `Unreadable`: continue. Files over 4 MiB are looked at as in step 2 of a round.
   - The download failed, or reading it gave `OutOfMemory`: stop, and try again later.
   - It is `NotRecognised` or `NeedsNewerVersion`: stop and report that. Uploading would overwrite something this version cannot read.
   - Its short fingerprint is in notes 1, or it has the fingerprint of the saved file: continue.
   - Otherwise run a round with this file and all others in storage (section 7), so that a removal is noticed before a split. If the round was refused, gave `RemovedHere`, or waits for an answer (section 8): stop. If it changed anything: save and start again. Else continue.
2. **Mark started.** In one transaction, check that this device is not saved as removed and that the file about to be uploaded is still the saved file, and set its upload mark to *started*. If it was removed, stop. If another file is saved by now, start again with that one.
3. **Upload the file.** If a removal is noticed from here on, the upload is not taken back.
4. **Mark finished.** If that file is still the saved file, set its mark to *finished*. If its content digest is the saved one of the last finished upload, add 1 to the repeats, else set them to 0. Save its digest and the clock. If another file was saved meanwhile, change nothing.

An open vault follows the marks. Step 2 adds the file to notes 1. Step 4 sets notes 7 to the sequence and digest of the uploaded file, not of the vault as it is now, and only if it sets the mark.

**Waiting.** If the device needs to upload, but the content digest is still that of the last finished upload, storage did not return what it was given. An automatic upload then waits until the clock is at least 2^repeats minutes, at most 60, after the last finished upload, or is before it. Otherwise storage that keeps returning a wrong file would cause endless uploads. If the user asks for a sync or a pairing code, there is no wait. Failed uploads are not counted here: the client spaces out its own retries.

| If this is left out | This goes wrong |
|---|---|
| Step 1 | A copy of this device is overwritten and its edits are lost from storage |
| The check in step 2 | The wrong file is remembered. The uploaded one is unknown later, and the device splits for no reason |
| *Started* before uploading | The same, after a crash during the upload |
| Waiting for *finished* | After a failed upload the device believes its edits are in storage |

Example: file 7 is saved and marked *started*, then the upload fails. When opened again, notes 1 ends with file 7 and notes 7 still has file 6. The device needs to upload. If storage did receive file 7, the next round finds a known fingerprint and nothing splits.

## 10. New devices

Used for joining a synced vault, and for restoring a backup on a device that does not have the vault. All steps run in memory until the last one.

A removed device joins as a new one, beside its old saved vault. It never goes on under its old id: a copy of it can have used the same ticks for other edits, and this device cannot find that out any more, because its rounds stop before "Copied devices". So the old vault is only shown and exported. The user brings back what only that one has, by comparing the two (section 12).

1. Get the vault key (format.md, section 6). Joining: "Finding the key among several files", but first check the name for this device with checks 5 and 6 of section 6, so that a wrong one costs no hashing. Restoring: "Opening one file", with its errors, and only then the same checks of the name. A backup that opens read-only is only shown, and nothing is created.
   So a backup can always be opened and read without the steps after this one, which can fail: a full vault has no room for what a new device adds, `TooLarge` in step 3 or 7. The client then still shows its entries, compares them (section 12), and copies those that the user picks into another vault (section 13).
2. Start with the vault id and vault key of the file that was opened, a new device id, no slots, empty settings, devices, entries and erased entries, empty notes 1 and 2, notes 3 and 4 of 0, and the next sequence 1.
   The device id is random. A client can have made it before, because our server has to know it first (sync.md, section 3). One that is listed in storage or among the files, or has a record in the vault after step 3: `InvalidValue`.
3. Run a round. None of its files is an own file, and step 3 of the round always leaves at least one.
   - Joining: with all files in storage.
   - Restoring: with the backup alone, up to 16 MiB. Its place is the one in its own header. Storage is not read, also if the device could: a removal mark in storage would drop a backup that is newer. The files in storage come with the first normal round afterwards. The backup is remembered with sequence 0 (section 7).
   - After restoring, remove field 4 from every device record. These can only be removals that the backup itself knew. One of them counts again only if a file in a later round still has its mark and that is not skipped (section 11). So when the client has restored the file, it names the devices that were removed in it, and says that they can come back with the next round: then the user looks at the devices, and removes those again that do not belong there.
4. The entered credential must open its slot in the merged vault (format.md, section 4) and give this vault's vault key. That is slot 1 for a master password with a secret key, and slot 2 for a recovery code. If that slot is a password slot of a later version, refuse with `NeedsNewerVersion`: the password can be the right one. If it does not open, the credential fits only an older file: refuse with `WrongCredential`, also with a pairing code. A held vault key needs no check.

   Then look at every file that passed step 2 of the round, with the slot that the credential opened **in step 1**, also at one that step 3 of the round dropped. Report `PasswordChanged` or `KitChanged` for a slot of the merged vault if at least one of these files has another one. The slot from step 1 need not be the merged one, because the search begins with the slots that a pairing code expects. A slot in another file says nothing about the credential that was not entered. Example: somebody made a new slot for the same password, and also replaced the kit. If the search opened the new slot, joining with that password reports nothing. If it opened the old one, because the pairing code is from before the change, joining reports both. With a held vault key no credential was tried, so there is no such report, and the client does what section 7 says for both. A backup that is restored cannot have other slots than the restored vault. `EntryCameBack` is not given in this section, because everything is new.
5. When joining with a pairing code: if no merged file has the expected slots fingerprint, report `SlotsNotExpected`.
6. Add this device's record, one new tick each: field 1 its name, field 2 the clock, field 3 2.
7. Seal and save the first file. Also store the secret key, which every later unlock with the master password needs. It is calculated from the vault key (format.md, section 2). If a secret key was typed and is another one, somebody with the vault key made the password slot with it: the password will not open the vault on this device, so the client offers to set one now. If a vault is saved in that place by now, for example because another tab was faster, this step fails, and the client opens that one. There is one place for the new vault of a vault id, whatever its new device id is, so that both tabs look at the same one. For a removed device it is beside the place of its old vault.

If any step fails, nothing is created.

Restoring a backup where the vault already exists never replaces it, and creates no new device. The user compares the two and picks values, which are written as new edits (section 12). The same is done with the old vault of a removed device, after it has joined.

There is one other use beside an existing vault: the user can turn a backup into a separate vault with new keys. Then only step 1 is done, and the entries of the opened backup are copied into a new vault (section 13).

## 11. What remains

These are known limits, not mistakes in an implementation.

**Normal use**

None of these needs a copied or restored device, or a wrong clock.

| What happens | What the user sees | What to do |
|---|---|---|
| Two devices change the same name, account, icon, expiry or website of an entry, or the name of the vault, before they sync | The later change, without "Changed on two devices". The other one is gone, because these values have no history | Write it again |
| Two devices change the master password or the kit before they sync | `PasswordChanged` or `KitChanged` on the device whose change was earlier. Only the later one opens the vault | Section 7, "Reports" |
| A device uploads once more before it learns that it was removed | `RemovedDeviceChanged` on the others. Until somebody merges that file, its changes are only there and on the removed device | Section 6, "After a removal" |
| An entry is put in the trash | It stays there with its secret, in the files of all devices, until the user erases it | Erase it. A client can offer that after some time, for example 30 days |

**Copied devices**

- Two copies of a device that upload in the same moment are found later through the records in notes 2. If one of the copies never comes online again, or is removed before that, an edit whose hiding only that copy could notice stays hidden. So does an edit whose place another one with the same stamp and a greater value took (section 3). The old vault of a removed copy still has the edit. If the copy is lost, the edit can be gone for good (next point). The copy that never comes online again can also be the state of a disk before it was set back to an older image.
- If two copies uploaded in the same moment and one of them is lost, **a password can be lost for good**, also one that was uploaded. It does not matter whether the lost copy had noticed the other one: if it had taken a new id, but nobody got a file with that id, at most its old upload is left. The others cannot tell the edits in that from those of the other copy. This loss is accepted: it needs a copied device, two uploads in the same moment, and the loss of one of the two copies.
  - If the file of the other copy took the place of its upload in storage before anybody read that, everything that only the lost copy had is gone, although its upload had finished.
  - If others have an edit of the other copy with the same stamp in the same field, only the greater value stays (section 3). The smaller one is gone.
  - If somebody replaced, cleared, trashed or erased an edit of the other copy with the same or a later tick, the list of that also covers the edits in the old upload, for the same secret or entry. A value from there is then only an earlier version, without a conflict, or it is in the trash. If the history was cleared, it is gone. The same happens without that, before or after the old upload arrives, when 10 newer versions were replaced (section 6). If the entry was erased, it is gone too, unless the other copy still has it, and reads the old upload itself in the round in which it splits. If it learns of the lost copy only from the records of another device, it splits as well, but the erased list of the others then covers the old upload.
  - It also works the other way round. If the lost copy is the one whose edits others had already, the lists in the old upload of the copy that is left can cover them: if that copy had replaced, cleared, trashed or erased something with the same or a later tick, in the same secret or entry. The password of the lost copy is then hidden or gone, also on devices that had it.
- An older upload can arrive late and take the place of a newer file in storage. A copy that uploads after that does not see the newer file. So wherever this section says "in the same moment", this case is meant too.
- Storage can lose or damage the file of one copy before the other one has read it. The other one does not see it then, and uploads. So wherever this section says that a file took the place of another one unseen, or that two copies uploaded in the same moment, this case is meant too.
- A split compares only the uploads that both sides list. If there are none in common, `common` is 0, and an entry that was erased can come back. Records list only 20 uploads, so without this device's own file in the round, `common` can be too low. The same happens with it, if a backup was made after that file: a claim about a backup follows from no other, so its own 20 uploads must reach back far enough.
- A split gives a new id to every edit after `common`, also if others have it already: this device had uploaded it, or made it before it was copied. Such an edit then exists under two ids, and a list that covers one of them does not cover the other. An edit that was trashed, erased or cleared after being seen can then become visible again, also when `common` is not 0.
- A copy that is more than 1,000 entries of notes 1 (uploads and exports) behind can be missed, because claims from that long ago are skipped.
- A device compares claims with the uploads of its current id only. With three or more copies of one device, a claim about an earlier id that arrives in a later round is not noticed, and an edit made before the first split can stay hidden.
- A saved file that was copied by hand, for example out of a browser profile, was not exported. For the device it is a copy, and the device may take a new id when that file is used elsewhere.
- If two copies of a device upload in the same moment, the mark of a backup (section 12) can cover an edit that only the other copy had made. When that edit arrives, it can be missing from the answer, on every device. Until the next backup, the client can then say that the last one is less far behind than it is.
- While a vault moves to another storage (section 14), one copy of a device can still upload to the old one and the other already to the new one. Neither then finds the other at its own upload. If the id is removed before they meet, a value of one of them can be only in the old vault of that copy, although it was uploaded and others had it. If nobody removes the id, they find each other and nothing is lost.
- While a vault moves, a device can upload to the old storage after the last reading, before it has seen the notice. If another device than the one that moved the vault removes it before it follows, that upload is not merged: it is only in the old storage, where step 5 of section 14 reports it as `RemovedDeviceChanged`, and in the old vault of the removed device.
- On our server, a device that joined in the old storage while the vault moves, and that no other device knows yet, is left out for good if a removed device let it in, or if its access has ended. What it saved there is only in its own vault then.
- After a copied device split, the file and records of the old id can stay in storage. They can cause `OlderThanKnown` until that device is removed, and `DifferentThanKnown` also after that.

**Erased entries**

- An erased entry that comes back brings everything that the device with the unseen edit still had in it, also versions that others have replaced or cleared since. No device has to be copied, restored or removed for that. Example: A clears the old passwords of an entry. B merges that, and erases the entry. D has received neither, and renames it. D's copy comes back with all the old passwords in it, because the cleared list went away with the erased entry. They stay until somebody clears the history again. If D never received the newest password, the old one in its copy can even be the current one again, and clearing does not remove that.
- For the same reason, an entry that comes back can be visible although somebody has put every edit in it in the trash. Example: A writes a password. B, who has not received that, renames the entry and puts it in the trash. C merges both: the entry is visible, because B's trash list does not cover the password. Then A, who has not received the new name, puts the entry in the trash and erases it. The copy of C comes back, and A's trash list, which covers the password, went away with the erased entry. It also happens to somebody who only put the entry in the trash, if two others erased it who together had seen all that is in it.
- An entry that was erased, came back, and was then only put in the trash can become visible again, if it came back without an edit that was in it the first time. The trash list does not cover that edit, and the erased list does not cover what is new. Example: A writes a password, and B merges it. C, who has not received that, renames the entry. A erases the entry, receives the copy of C, and puts it in the trash. B has the password and the new name in one entry. The same can happen without such an edit if a device split: that leaves the old id with `common` in every list that had a later tick of it. If the entry is erased again instead, both lists together cover all of it.

**Backups**

- If a backup of a copied device is restored, and that device is removed or gone before it learns of that, nobody is left who could notice the copy and split. Then edits in the backup and edits of the other copy can hide each other.
- A removal can be undone by restoring a backup, which takes all marks out. Example: A removes the lost device C, exports a backup before it uploads that, and is lost too. N restores the backup. Now nobody has a mark for C, and its newer files are merged again. The client says so (section 10, step 3), and the user removes C once more.

- A value that is brought back from a copy (section 12) names the version of the copy as seen. If the device of that version was copied, its other copy can have written another value with a lower tick. That one then counts as replaced, although nobody has seen it: it is an earlier version, without "Changed on two devices", and it goes when 10 newer ones were replaced. If the device that brings back is the copied one, it is the other way round: after it has taken a new id, the value that it brought back can show as "Changed on two devices" again.
- If an entry was erased and came back, by a merge (section 5), from a copy (section 12) or by **Keep them** (section 8), the mark of a later backup can cover a password that this entry does not have there. If another device's copy of the entry brings that password later, it counts only as another change, until the next backup.

**Removed devices**

- What was edited on a removed device and reached nobody is only in its old vault. Joining as a new device does not bring it along: the user picks it from there (section 10).
- A removal works only from when it is known. If a newer file of the removed device was merged in an earlier round, its edits stay, and travel on in other devices' files.
- Which of two devices that removed each other survives depends on the clocks of both. A removal made earlier on a device that was offline wins when it arrives, and a device that learned only the later one brings both: then both are removed. The same happens if a third device that did not know the first removal removes the same device later with the same or a higher sequence, because its mark and later date replace the earlier ones. With three or more, all devices can end up removed. A new device can still join from the files in storage, but sometimes only with an older password.

**Clocks**

- One unlock with a clock that is far ahead but looks right can make every other device, also a new one, find its own correct clock wrong whenever it does not know storage time. It is enough that a new file, for example after one edit, is saved before the vault is locked, and uploaded: its date then goes into the notes of all of them. They warn the user until that date has passed. New trash dates are up to that date on every device. Setting the clock right or removing that device does not end this.
- Storage that once gave a time far ahead has a smaller effect: entries that were put in the trash then have a date that is too late.
- A trash date is too early if the clock of the device was behind, and it did not know storage time or only an old one, and knew no recent date, its own or from others. It is too early by at most as much as the clock was behind.

**Storage and forged files**

- Storage can keep a new device from joining, by hiding files or adding forged headers. The error can then be `TooLarge`.
- Storage that gives very old files again can make every device keep a small record of each, for good.
- Anyone who holds the vault key can forge files, including removal marks and their dates. Forged files can also make a merge, and a comparison (section 12), very slow. One forged file is enough to do each of these:
  - replace the master password and the kit. That is reported (section 7), and a user who knows the old ones can set new ones, unless the same file has used up the ticks
  - use up the ticks, so that nobody can edit any more (`ClockExhausted`)
  - fill the notes of every device with files that never existed, until no vault fits into an upload any more

  Deleting the file or removing the device does not end the last two. Only starting fresh keys answers all of this, and it must write every stamp and the notes new.

## 12. Bringing values back

A vault can be compared with another copy of it: a backup, an earlier copy on the same device, or the old vault of a removed device. The user picks what to bring back, and that is written as new edits. The copy is never merged.

**Opening the copy.** It is opened as in format.md, section 6, "Opening one file", with the vault key of the open vault and any device id. That key opens every file of the vault, also one from before a new master password or kit. A file of another vault gives `WrongPlace`. A backup can also be opened first, with its own credential (section 10, step 1). Nothing in the open vault changes. This also works if that is read-only, or if its device was removed.

### Comparing

Values are compared, never stamps: two copies can hold different values with the same stamp. Missing, `null` and empty text are equal, and mean "no value". Only in fields 17 and 18 and in an unknown secret (format.md, section 8), `null` is a value like any other. One-time codes are equal only if the secret, the algorithm, the digits and the period are, and recovery codes only if the ids, the texts and the order are.

An entry of the copy is compared with the one that has the same id here:

| Here | Meaning |
|---|---|
| Live, in the trash | It is here |
| Erased | It is not here, but in the erased entries |
| Missing | Neither |

**Which entries are listed:**

- one that is live in the copy and live here, if one of its fields differs (below), or if the copy has a type or an unknown field with another value than here
- one that is live in the copy and in the trash here, always
- one that is erased or missing here, also if it is in the trash of the copy
- one that is in the trash of the copy and is here, live or in the trash, if a secret field of it, also an unknown secret, has a value that would be lost with the copy: that of a version that is current or not replaced there, is not empty, and is in no version here. An unknown field with this number that is no history here has no version

Of an entry in the trash of the copy that is here, only the secrets with such a value are compared, and nothing else of the entry. Each of them is compared as a whole (below), so its current version can be listed too, although its value is an earlier version here. If that is only an unknown secret, no field is listed: the entry has something that only a later version can show. Example: a removed device changed a password and then put the entry in the trash. Otherwise nobody would be told of that password.

An **unknown field** has another value than here if one of these is true. What only this vault has does not count:

- It has another kind here.
- Kind 0, or an item of kind 3: the value is another one. Missing and `null` are equal here too.
- Kind 1: something would be listed for it if it were a password (below), with `null` as an ordinary value in an unknown secret. The sealed values of an unknown secret (format.md, section 8) were opened before, like all others (lock.md, section 6).
- Kind 2: the mark is another one, or is missing here.

Any other entry in the trash of the copy that is here is not listed, also if its values differ. Neither is one that only this vault has.

**Which fields differ**, for an entry that is here:

| Field | Differs if |
|---|---|
| Name | It is another one. Not if it is empty in the copy |
| Account, icon, icon hue, token expiry | The value is another one, or is empty on one side |
| Website | For each address: its value is another one, or it is only on one side |
| Notes, one-time code, password, token, passkey (field 17), recovery codes (field 18) | The current versions have other values. Not if that of the copy is empty |
| The same | Also each version of the copy that is not replaced and not current there, is not empty, and whose value is in no version here. Of equal ones, the newest |
| Used recovery codes (field 258) | The copy has an id that is missing here |

Field 257 is not compared for an entry that is here: a passkey never changes, and so the two cannot differ unless somebody forged one.

A name and a secret that are empty in the copy are left out because "no value" cannot be written there. If the value of the copy is an earlier version here, the comparison says which one. Versions that were replaced in the copy are not compared. The client can show them, with all others of that entry.

**What can be taken.** Nothing, if the copy needs a newer version. Otherwise every entry except these: it has an unknown type, or a field that its type does not have, in the copy; or here it has another type or unknown fields; or it is here and its passkey differs. Such an entry is only shown. The passkey of an entry never changes, so nothing writes another one over it: a user who wants the one of the copy erases the entry here, and takes the whole one.

The fields that a type has are here those of the table in section 6, field 16 (lock.md, section 4), and fields 6, 17 and 257 for type 2. A field that this version does not know is never one of them. Section 13 means the same.

A copy that holds something unknown outside of its entries (format.md, section 10) has more than what is listed. So can one that needs a newer version, because something can have been left out when it was opened (format.md, section 8). The client says that.

### Writing

The user picks whole entries, or fields of entries that are here. The checks are those of section 6, for all picks before the next check:

1. This vault takes no edits: `ReadOnly`
2. An entry that is not in the comparison, as it would be now: `NotFound`
3. One that cannot be taken: `NotAllowedForType`
4. A field or version that is not in the comparison: `NotFound`
5. No pick at all, one without a field (except for an entry in the trash here), or the same entry or field twice: `InvalidValue`
6. More than 10 versions would be written to one history of an entry that is here: `TooLarge`
7. There are not enough ticks: `ClockExhausted`
8. No file could hold the vault afterwards (section 7, step 9): `TooLarge`. The limits for values that the user enters do not count

Then, all or nothing:

1. Notes 3 becomes the greatest of itself and every tick in the shared contents of the copy, as after merging it (section 2). Otherwise the values of the device that made the copy could win over later edits here.
2. An entry in the trash is restored (section 6).
3. Each field is written with the value of the copy, and a new tick: a single value also if it is `null`, or as `null` if it is missing. A website that the copy does not have gets `null`.
   Field 258 gets every id that is missing here. So it does whenever a version of field 18 is written, also if field 258 was not picked or not listed: a list never comes back without what is known about its codes.
4. A version is written with `write` (section 6). Then the stamp that it has in the copy is added to the seen list of the new version, because the user has seen that one too. Without this, the value would show as "Changed on two devices" when the device that made the copy syncs. The stamp is not added to the included list: the user has not seen what else that device changed. A value that is written once more (below) names the current version of the copy as seen, if the value is from there. If it is from here, there is nothing to add.

Each pick is done as a whole before the next one, in the order in which they were given. All of them are compared with the vault as it was before the call. In a pick, fields are written in ascending order of field number, then address, then stamp in the copy.

**A vault with another id** can be compared in the same way, if this one was made from it with the ids of the entries kept (section 14). A copy that was opened with its own credential and has this vault's id, but another vault key, is also one: anybody can write that id into a file. The stamps of such a copy mean nothing here. So notes 3 is not raised in step 1, and nothing is added to a seen list in step 4.

**A whole entry that is here** means all fields that differ. If at least one version of a history is written, its last one is the value that is current in the copy, or the one that was current here if that is empty. If there is none here either, it is the empty value of the copy: a losing value never ends up in use. It is written once more, unless the last one written is that version of the copy. A value from here is always written once more: a version here and one of the copy can have the same stamp and different values.

**At most 10 versions** go to one history of an entry that is here, with the one that is written once more. More would clear most of the earlier versions here in one step (section 6). The comparison still lists all of them, so the user can pick fewer.

**An entry that is erased or missing** is written as a new entry with the same id, with the type of the copy and without a trash date. If it was erased, its id stays in the erased entries: their list does not cover the new ticks. All its fields are written, also what is `null`. Of each history at most 11 versions come along, in ascending order of their stamps, so that the current one stays current: first the current one, then those that are not replaced in the copy, then the newest. The current one can be replaced itself, because an earlier version can name a later stamp as seen (format.md, section 8). If nothing is written, because the entry in the copy has no field, and it was erased here, one new tick goes into its included list, as when an entry is restored. Otherwise the erased list would cover it.

Everything else in the copy stays there: its settings, devices, slots, notes, trash and erased entries, and its included, seen and cleared lists.

### What the client says

- A name, account, icon, icon hue, expiry or website that is replaced here is gone, because it has no history. So the client shows both values before.
- Every version that is written makes one more replaced version. If there are more than 10, the oldest are cleared, but none that was open before (section 6).
- If two values of a conflict in the copy come back, the newer one is current and the other one an earlier version. The client says which entries had one.
- It names every entry that cannot be taken.
- It says which of the listed entries are in the trash of the copy. Another name, account, icon, expiry or website of such an entry is not listed if the entry is here.

Example. The copy is the old vault of the removed device D. There the password has two versions that nothing replaced, `B:80` "red" and `D:100` "blue". This vault has `A:60` "green", and notes 3 is 90. The comparison lists "red" and "blue". The user picks the whole entry. Notes 3 becomes 100, and N writes `N:101` "red", seen `{A:60, B:80}`, and `N:102` "blue", seen `{A:60, B:80, D:100, N:101}`. "blue" is current, and there is no conflict, also after merging a file that has `B:80`.

### What a backup lacks

A client can say how far the last backup is behind, without keeping the backup. When it has written one, it makes a **mark** of that file, and saves it. The file is opened like any other copy (above). The mark is CBOR (format.md, section 7):

```text
[1, list, [entry id bytes(16), ...]]
```

- 1 is the format of the mark.
- The list is the join of all included lists and all erased lists in the file. It covers every edit of an entry that the file contains. It can also cover edits that the file does not contain (section 11).
- The ids are those of the entries that are not in the trash there, in ascending order.

A mark is only for the device that made it. It has no names and no secrets, but it says how many entries there are, and when each device last changed one. Reading a mark: an array that starts with another number is `NeedsNewerVersion`, and everything else that is not a mark is `InvalidValue`.

Each entry of the open vault that is not in the trash is one of these. The first that is true counts:

| Answer | Meaning |
|---|---|
| Important | Its id is not in the mark: it is new, or was erased or in the trash in the file |
| Important | A version in its fields 5 to 8, 17 or 18 has a stamp that the list of the mark does not cover. It need not be the current one |
| Important | It cannot be taken by this version (above), because of its type or a field, and the list of the mark does not cover its included list: the change can be a new secret |
| Another change | The list of the mark does not cover its included list |
| No change | None of these |

- A new version in an unknown secret (format.md, section 8) is important by the third row: its stamp is in the included list too.
- Putting an entry in the trash and erasing it take no tick. The backup then has more than the vault, so they do not count.
- The names of the vault and its devices, new passwords and new kits do not count here. The client knows itself which kit and password the backup opens with.
- After this device took a new id (section 7), its mark no longer says what the backup lacks. The other copy goes on with the old id, so the mark can cover an edit of that copy that the backup does not have: a new password would be missing from the answer. Edits that the backup has can also count once more. So the client deletes the mark in the transaction that saves the new id. Until the next backup it says that it does not know how far the last one is behind.

Example. The mark has the list `{A:50, B:20}` and the ids E and F. Device B, whose clock is behind, had written the password `B:30` in E, and that arrives now. A has a newer one, `A:45`, so `B:30` is not current. E is still important, because the backup does not have that password. In F, A has changed the name with `A:51`: that is another change.

## 13. Copying entries to another vault

Entries of an open vault or an opened backup, the source, can be copied into an open vault with another vault id, the target. This is used for moving entries, for turning a backup into a separate vault, and for copying everything to a new vault with new keys. The user picks entries, or takes all, and says whether those in the trash go along. For a copy of everything into a new vault, the entries can keep their ids (section 14). The source does not change, so it can also be read-only, or the vault of a removed device.

The checks are these, in this order. A failed copy changes nothing:

1. The target takes no edits (section 6, check 1): `ReadOnly`
2. Both have the same vault id: `InvalidValue`. Section 12 is for that
3. A picked entry does not exist in the source: `NotFound`
4. A picked entry is in the trash, and those are not to go along: `NotAllowedForType`
5. No entry is picked, or the same one twice, or the target has or has erased an entry with an id that is to be kept: `InvalidValue`. Taking all entries of an empty vault is not an error
6. There are not enough ticks: `ClockExhausted`
7. No file could hold the target afterwards (section 7, step 9): `TooLarge`. The limits for values that the user enters do not count

**Entries that are not copied** are named to the user, and the others are copied all the same. These are entries with an unknown type, or with a field that their type does not have. If the source needs a newer version, it is every entry, because something can have been left out of each one when the file was opened (format.md, section 8).

**Each other entry** becomes a new entry of the target (section 6), with a new random id, or its own if ids are kept, and the type of the source. The entries are written in the order in which they were picked, or by ascending id if all are taken. Every value gets a new tick of the target, in ascending order of field number, then address, then stamp in the source:

- Single values, websites and the marks of used recovery codes are written as they are. The ids of recovery codes stay. What is `null` is left out. A version is not, whatever its value is.
- Of each history, at most 11 versions go along: first the current one, then those that are not replaced in the source, then the newest (section 12). Each is written with `write` (section 6). So the current value stays current, the others are earlier versions, and there is no conflict any more.
- An entry in the trash gets key 4: its trash date in the source, and a copy of its new included list. Every other entry has no key 4.

Stamps and the included, seen and cleared lists of the source are not copied, and ids only as said above.

**What the client does and says:**

- To move entries, it saves the target first. Only when that has worked, it puts the entries in the trash of the source. If the source has changed since the copy, for example in another tab, the copy does not have that change: the client says so, or copies again.
- It names every entry that was not copied, and does not put it in the trash of the source.
- If the source holds something unknown outside of its entries, it says that this is only in the source (format.md, section 10).
- It says which entries had a conflict: the newest value is in use in the copy.
- The two entries know nothing of each other. An edit that another device made in the source before it learned of the move takes the entry out of the trash there (section 5), and does not reach the target.
- An entry with more than 11 versions of one secret that nothing replaced loses the oldest of these in the copy. The source still has them.

Example. The source has a password with two versions that nothing replaced, `A:5` "red" and `B:6` "blue". In the target, notes 3 is 90 and the clock is behind that. Its device N writes `N:91` "red" with an empty seen list, and `N:92` "blue", seen `{N:91}`. "blue" is current, and there is no conflict.

## 14. Another storage, and new keys

### The notice

A device that leaves a storage tells the others there with **one file that has notes 6** (format.md, section 8): kind 1 if the vault moved to another storage, kind 2 if somebody made a new vault with new keys. The date is the clock. The others get the report `Moved` (section 7).

1. The device seals and saves this file like any other. Only a device that was not removed does this: `ReadOnly`.
2. It uploads the file to the old storage, by steps 1 to 3 of section 9. It is never marked as *finished*, because that would say something about the storage that is used now. If the reply is lost, the client uploads it again. If another file is saved before the upload started, for example by another tab, that one has no notice: begin again with step 1 here, and not as in section 9, step 2.
3. The next file is sealed without the notice, also if nothing else changed, and before any upload to the new storage.

Whoever gets the report uses this storage no more, for as long as the file with the notice is there. So the client does not record such a file as read, and looks at it in every round. Two notices mean nothing: that of this device itself, which has come back since (a copy that took a new id is another device), and that of a removed device.

Because the file is *started*, notes 1 knows it. So nobody takes the device for a copied one when the others follow it to the new storage.

### Moving to another storage

The vault, its keys and the ids of the devices stay the same.

1. Connect the new storage. If it has files of this vault already, refuse it: old notices there would stop whoever follows, and old files would say that their devices have followed. A complete round in the old one.
2. Under the upload lock, make the new storage the one for uploads. **From now on the old one is only read**, apart from the notice. A round with files from there gets no list and not this device's own file. So it cannot say that something is missing, or that an upload has arrived. The one exception is an own file there that this device does not know (section 9, step 1): a copy of this device made it. It goes into the round like in section 9, also before the notice and in step 5. If the device takes a new id, it continues with step 3 under that one.
3. Upload to the new storage, read the file back, and open it. Then read the old storage once more, and upload what is new there. If nothing is, and every file could be read, leave the notice.
4. Other devices follow with a storage update code. They need not leave a notice of their own. Once they have seen the notice, they upload nothing to the old storage, and what is new on them comes along when they follow. So it is not read all the time, only before the device that moved the vault removes another one, and in step 5. A removed device must lose its access there too, whoever removed it. So on our server, the device that moved the vault ends the access of all removed devices, and of the ones that these added and the vault does not know: as soon as it knows of the removal, again until it worked, and before each round that reads the old storage. It looks again until nobody is left whose access must end, because they can add others meanwhile. No round reads what the ones saved that the vault does not know, so the client remembers them before it ends their access. It also leaves out the file of any other device that is not in the vault and has no access there: it can have ended that itself. The one exception is whoever loses it only in step 5. The device that moved the vault reads the last file there before it removes one, or says that it could not.
5. Before the old files are deleted, nobody else may be able to write there any more. On our server, a complete round reads them before this device ends the access of all others, and it remembers whom that ended. Then one complete round reads them again, the result is uploaded to the new storage and read back. Files that could not be merged stay. If all files are to stay there, the old storage is read a last time too.

Seeing a device in the new storage does not prove that its last upload to the old one was merged. Only step 5 does.

### Starting fresh keys

For a stolen device, or a password or kit that somebody else may know. Nothing of the old vault is trusted except the values of its entries, because its other contents can be made to lock the user out (section 11, "Storage and forged files").

1. Make a new vault: a new vault id, vault key, secret key, password slot and kit, and a new device id.
2. Copy all entries into it (section 13), with their ids. Their stamps, lists and notes begin new. What cannot be copied is named. If the old vault also holds something unknown outside of its entries, the client says to keep it (format.md, section 10).
3. Save it, and connect it to a storage that whoever has the old keys cannot reach. On S3, that needs a new access key, and with Google Drive or OneDrive, an account that only the user can open.
4. The old vault stays synced until the new one has a saved kit, a backup file and a finished upload. Until then, edits that other devices still make in it arrive here, and the client says what the old vault has got since it was copied. Then the client offers to end sync for all, and to delete the files: only after a last complete round, so that everything which could be read stays in the old vault on this device.
5. The old vault keeps its own password, until the user removes it. Before that, the client says again what only it has. What a device had that was offline the whole time is only there.

A device that finds the notice, or whose access has ended, keeps its old vault. It joins the new one as a new device (section 10), with a pairing code: the notice says nothing about where that is, because anybody with the old keys can write one. Then its user compares the two (section 12), and picks what only the old one has. Nothing is taken over without the user, because the values can be those of a thief. The lists of erased ids are not copied.
