//! The extra lock of single entries (`spec/lock.md`, sections 4 to 7): edits that need its key, and
//! what an open vault shows with one.

use std::collections::BTreeMap;

use super::compare::{OtherCopy, Plan, Sides, empty_entry};
use super::{Approval, Difference, Here, Pick, Vault};
use crate::edit::{OpenVersions, Write, holds};
use crate::field::Field;
use crate::limits::MAX_LOCAL_FILE_BYTES;
use crate::lock::{EntryLock, LOCKED, Lock, Locks, is_sealed_now};
use crate::{
    Code, Credential, Edit, Entry, EntryId, Env, Error, HistoryField, NewHeader, NextStamp,
    RevealedVersion, Shared, Stamp, decode_body, encode_body, open_file, read_header, seal_file,
};

impl Vault {
    /// The lock key, for one action of the user. As [`Vault::approve`]: only the master password or
    /// the recovery kit gives it, never the key of the open vault.
    pub fn open_lock(&self, credential: Credential<'_>, old: Option<&[u8]>) -> Result<Lock, Error> {
        self.approve(credential, old).map(Approval::into_lock)
    }

    /// Puts the extra lock on an entry, and seals every secret in it that is still plain. Changes
    /// nothing if it is locked already and nothing is plain.
    ///
    /// Afterwards the client calls [`Vault::seal_copy`] for each earlier copy that it keeps. What
    /// has left the device before still has the secrets without the lock: the client says so.
    ///
    /// Takes 24 random bytes for each value that it seals.
    pub fn lock_entry(&mut self, env: &mut dyn Env, key: &EntryLock) -> Result<(), Error> {
        self.change_locked(env, key, |shared, next| {
            let entry = shared.known_entry(key.entry)?;
            if !entry.has_lock_on() {
                let stamp = entry.next_stamp(next)?;
                entry.put(locked(true), stamp, &OpenVersions::new())?;
            }
            Ok(())
        })
    }

    /// Takes the extra lock off for good. The values in use become plain, as new versions. The
    /// earlier ones stay sealed.
    ///
    /// `NotAllowedForType` if there is nothing to unlock, or while the entry was changed on two
    /// devices: the user picks a version first. `NeedsNewerVersion` if that is so in a secret that
    /// only a later version understands: this one can't show or end it, so the entry stays locked.
    pub fn unlock_entry(&mut self, env: &mut dyn Env, key: &EntryLock) -> Result<(), Error> {
        self.change_with(env, key, false, |shared, next| {
            let entry = shared.known_entry(key.entry)?;
            if !entry.is_locked() || !entry.conflicts().is_empty() {
                return Err(Error::NotAllowedForType);
            }
            if entry.own_secrets().any(|(_, history)| history.conflict()) {
                return Err(Error::NeedsNewerVersion);
            }
            let mut writes = vec![];
            for (field, history) in entry.own_secrets().filter(|(_, held)| is_sealed_now(held)) {
                let Some((_, version)) = history.current() else {
                    continue;
                };
                writes.push(Write {
                    field,
                    address: None,
                    value: key.open(field, &version.value)?,
                    copied: None,
                });
            }
            // Nobody asked to clear a version here.
            let keep = entry.all_versions();
            writes.push(locked(false));
            entry.put_all(writes, next, &keep)
        })
    }

    /// As [`Vault::edit`], for an entry with the extra lock. Also seals what another device
    /// brought. Takes 24 random bytes for each value that it seals.
    pub fn edit_locked(
        &mut self,
        env: &mut dyn Env,
        key: &EntryLock,
        edits: Vec<Edit>,
    ) -> Result<(), Error> {
        self.change_locked(env, key, |shared, next| {
            shared.edit_with(key.entry, next, edits, true)
        })
    }

    /// As [`Vault::choose_version`], where that gives `Locked`.
    pub fn choose_version_locked(
        &mut self,
        env: &mut dyn Env,
        key: &EntryLock,
        field: HistoryField,
        pick: Stamp,
    ) -> Result<(), Error> {
        self.change_locked(env, key, |shared, next| {
            shared.choose_version_with(key.entry, next, field, pick, true)
        })
    }

    /// As [`Vault::reveal`], also for sealed values.
    pub fn reveal_locked(
        &self,
        key: &EntryLock,
        field: HistoryField,
    ) -> Result<Vec<RevealedVersion>, Error> {
        self.check_entry_lock(key)?;
        self.shared.reveal_with(key.entry, field, Some(key))
    }

    /// As [`Vault::code`], also for a sealed one.
    pub fn code_locked(&self, env: &dyn Env, key: &EntryLock) -> Result<Code, Error> {
        self.check_entry_lock(key)?;
        self.shared.code_with(key.entry, env.now_ms(), Some(key))
    }

    /// Seals the secrets of these entries in an earlier copy of this vault that the client keeps on
    /// the device, after they were sealed here. `None` if the copy has nothing to seal. Its slots
    /// stay.
    ///
    /// **The result is only for [`Vault::open_copy`],** as that of [`Vault::rewrite_copy`]. If this
    /// fails, the client keeps the copy as it is, and says so: it can be the only file that the user
    /// can still open. `NeedsNewerVersion` for one that only a later version can write again: it can
    /// still have the secrets of these entries.
    ///
    /// Takes 24 random bytes for each value, one entry after the other as they are given, then the file salt (32) and nonce (24).
    pub fn seal_copy(
        &self,
        env: &mut dyn Env,
        keys: &[&EntryLock],
        file: &[u8],
    ) -> Result<Option<Vec<u8>>, Error> {
        for key in keys {
            self.check_entry_lock(key)?;
        }
        let place = Some((self.id, read_header(file)?.device));
        let (header, body) = open_file(file, &self.key, place)?;
        if header.min_reader > crate::body::READER_VERSION {
            return Err(Error::NeedsNewerVersion);
        }
        let (mut shared, notes) = decode_body(&body, header.min_reader, header.device)?;
        let mut any = false;
        for key in keys {
            if let Some(entry) = shared.entries.get_mut(&key.entry) {
                let before = entry.clone();
                any |= key.seal_all(env, entry, Some(&before))?;
            }
        }
        if !any {
            return Ok(None);
        }
        let new = NewHeader {
            min_reader: header.min_reader,
            vault: header.vault,
            device: header.device,
            sequence: header.sequence,
            slots: header.slots,
        };
        let body = encode_body(&shared, &notes, new.device)?;
        let copy = seal_file(env, &new, &self.key, &body)?;
        // One that does not open must not replace the other.
        let (header, body) = open_file(&copy, &self.key, place)?;
        decode_body(&body, header.min_reader, header.device)?;
        Ok(Some(copy))
    }

    /// The entries of the copy that are not the same here, by ascending id. Compares
    /// values, never stamps. An entry that is in the trash there is only listed if it is not
    /// here at all, or if a secret of it has a value that is in no version here.
    ///
    /// Not listed: entries that only this vault has, a name or secret that is empty in the copy,
    /// and versions that somebody had replaced there. [`OtherCopy::reveal`] shows those.
    ///
    /// Needs the key of each side that has a sealed value, or gives `Locked`. Both sides have the
    /// same one if they are the same vault. A value that does not open cannot be taken.
    pub fn compare(&self, copy: &OtherCopy, locks: Locks<'_>) -> Result<Vec<Difference>, Error> {
        let here = self.shared.opened(self.hash(), locks.here)?;
        let there = copy.shared.opened(copy.vault, locks.there)?;
        let sides = Sides {
            ours: here.as_ref().unwrap_or(&self.shared),
            theirs: there.as_ref().unwrap_or(&copy.shared),
            copy,
        };
        Ok(sides.differences())
    }

    /// Writes the picked values as new edits, all of them or none. Takes nothing else from the copy.
    ///
    /// The picks are compared with the vault as it is now: what does not differ any more gives
    /// `NotFound`. `NotAllowedForType` if [`Difference::can_take`] is `false`. No pick, an empty
    /// one, or the same twice: `InvalidValue`. `TooLarge` if no file could hold the result, or if
    /// more than 10 versions of one secret of an entry here would be written.
    ///
    /// So the value that was in use here stays as an earlier version if the field has a history.
    /// A name, account, icon, expiry or website has none: the client shows both before it calls
    /// this.
    ///
    /// Needs the keys as [`Vault::compare`] does. What it writes into a locked entry is sealed, and
    /// an entry that has something sealed in the copy is locked here afterwards: `Locked` without the key of
    /// this vault.
    ///
    /// Takes 24 random bytes for each value that it seals.
    pub fn bring_back(
        &mut self,
        env: &mut dyn Env,
        copy: &OtherCopy,
        picks: &[Pick],
        locks: Locks<'_>,
    ) -> Result<(), Error> {
        self.check_writable()?;
        let ours = self.shared.opened(self.hash(), locks.here)?;
        let theirs = copy.shared.opened(copy.vault, locks.there)?;
        let sides = Sides {
            ours: ours.as_ref().unwrap_or(&self.shared),
            theirs: theirs.as_ref().unwrap_or(&copy.shared),
            copy,
        };
        let plans = sides.plans(picks)?;
        // What is sealed in the copy stays so, whether or not that counts as locked.
        let is_locked_there = |plan: &Plan<'_>| {
            let there = copy.shared.entries.get(&plan.id);
            there.is_some_and(Entry::is_copied_locked)
        };
        let is_sealed = |plan: &Plan<'_>| {
            let before = self.shared.entries.get(&plan.id);
            is_locked_there(plan) || before.is_some_and(Entry::is_locked)
        };
        if locks.here.is_none() && plans.iter().any(is_sealed) {
            return Err(Error::Locked);
        }

        let mut ticks = self.ticks(env.now_ms());
        // The stamps of another vault mean nothing here, and its ticks can be used up.
        let is_same_vault = copy.vault == self.hash();
        if is_same_vault {
            // Otherwise the edits of the device that made the copy could win over later ones here.
            ticks.last = ticks.last.max(copy.shared.greatest_tick());
        }
        let next: &mut NextStamp<'_> = &mut || ticks.next_stamp();
        let mut changed = BTreeMap::new();
        for plan in plans {
            let is_locked_there = is_locked_there(&plan);
            let lock = locks.here.filter(|_| is_sealed(&plan));
            let Plan {
                id,
                here,
                there,
                mut writes,
            } = plan;
            // As it is saved: writing looks at no value, so what is sealed stays as it is.
            let before = self.shared.entries.get(&id);
            let mut entry = before.map_or_else(|| empty_entry(there.kind), Entry::clone);
            // Without any edit, its erased list would cover it.
            let stays_erased = here == Here::Erased && writes.is_empty();
            if entry.in_trash() || stays_erased {
                entry.next_stamp(next)?;
            }
            if !is_same_vault {
                writes.iter_mut().for_each(|write| write.copied = None);
            }
            if is_locked_there {
                writes.retain(|write| write.field != LOCKED);
            }
            let open = before.map(|entry| entry.open_versions(&writes));
            entry.put_all(writes, next, &open.unwrap_or_default())?;
            if is_locked_there && !entry.has_lock_on() {
                entry.put_all(vec![locked(true)], next, &OpenVersions::new())?;
            }
            if let Some(lock) = lock {
                lock.entry(id).seal_all(env, &mut entry, before)?;
            }
            changed.insert(id, entry);
        }
        self.replace_entries(changed, MAX_LOCAL_FILE_BYTES)?;
        self.changed(&ticks);
        Ok(())
    }

    fn check_entry_lock(&self, key: &EntryLock) -> Result<(), Error> {
        if key.vault == self.hash() {
            Ok(())
        } else {
            Err(Error::WrongPlace)
        }
    }

    /// An edit with the key of the entry. At its end, an entry that was locked or is it now has
    /// nothing plain any more. Everything or nothing.
    fn change_locked(
        &mut self,
        env: &mut dyn Env,
        key: &EntryLock,
        change: impl FnOnce(&mut Shared, &mut NextStamp<'_>) -> Result<(), Error>,
    ) -> Result<(), Error> {
        self.change_with(env, key, true, change)
    }

    /// `stays_locked`: a new value in the place of the only sealed one is sealed too, whatever
    /// field 16 says. Only the user takes the lock off.
    fn change_with(
        &mut self,
        env: &mut dyn Env,
        key: &EntryLock,
        stays_locked: bool,
        change: impl FnOnce(&mut Shared, &mut NextStamp<'_>) -> Result<(), Error>,
    ) -> Result<(), Error> {
        self.check_entry_lock(key)?;
        self.check_writable()?;
        let before = self.shared.entries.get(&key.entry);
        let before = before.filter(|entry| !entry.in_trash());
        let before = before.ok_or(Error::NotFound)?.clone();
        let mut ticks = self.ticks(env.now_ms());
        let last = ticks.last;
        let mut result = change(&mut self.shared, &mut || ticks.next_stamp());
        let mut sealed = false;
        if result.is_ok()
            && let Some(entry) = self.shared.entries.get_mut(&key.entry)
            && (entry.is_locked() || stays_locked && before.is_locked())
        {
            result = key
                .seal_all(env, entry, Some(&before))
                .map(|any| sealed = any);
        }
        if result.is_err() {
            self.shared.entries.insert(key.entry, before);
        } else if sealed || ticks.last != last {
            self.changed(&ticks);
        }
        result
    }
}

impl OtherCopy {
    /// As [`OtherCopy::reveal`], also for sealed values.
    pub fn reveal_locked(
        &self,
        key: &EntryLock,
        field: HistoryField,
    ) -> Result<Vec<RevealedVersion>, Error> {
        if key.vault != self.vault {
            return Err(Error::WrongPlace);
        }
        self.shared.reveal_with(key.entry, field, Some(key))
    }
}

/// What the lock writes.
fn locked(is_locked: bool) -> Write {
    Write {
        field: LOCKED,
        address: None,
        value: crate::cbor::Value::Uint(is_locked.into()),
        copied: None,
    }
}

impl Shared {
    fn known_entry(&mut self, id: EntryId) -> Result<&mut Entry, Error> {
        let entry = self.entries.get_mut(&id).ok_or(Error::NotFound)?;
        if holds(entry.kind, LOCKED) {
            Ok(entry)
        } else {
            Err(Error::NotAllowedForType)
        }
    }
}

impl Entry {
    pub(super) fn set_lock_on(&mut self) {
        let stamp = Stamp {
            tick: 1,
            device: crate::DeviceId([0; 8]),
        };
        let on = crate::cbor::Value::Uint(1);
        self.fields.insert(LOCKED, Field::Single(stamp, on));
    }

    fn all_versions(&self) -> OpenVersions {
        let fields = self.fields.iter();
        let histories = fields.filter_map(|(number, field)| match field {
            Field::History(history) => Some((*number, history.versions.keys().copied().collect())),
            _ => None,
        });
        histories.collect()
    }
}

#[cfg(test)]
#[allow(
    clippy::disallowed_methods,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unwrap_used
)]
mod tests {
    use super::super::testing::{
        Machine, NOW, Other, PASSWORD, World, code, entry, entry_of, example, history, key, name,
        password, passwords, secret, text, with_password,
    };
    use super::super::{FieldName, Here, NewVault, OtherCopy, Pick, Vault};
    use crate::cbor::Value;
    use crate::crypto::HashSetting;
    use crate::lock::{LOCKED, is_sealed};
    use crate::testing::{A, B, at};
    use crate::{
        Approval, ClockReport, Credential, Edit, EntryId, EntryLock, EntryType, Error, Field,
        HistoryField, KitKind, Lock, Locks, Stamp, VaultId,
    };
    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    const SECRET: HistoryField = HistoryField::Password;

    fn lock() -> Lock {
        Approval::for_tests(&example()).into_lock()
    }

    fn entry_lock(id: EntryId) -> EntryLock {
        lock().entry(id)
    }

    fn site(address: &str, subdomains: bool) -> Edit {
        let address = address.to_owned().into();
        Edit::AddWebsite {
            address,
            subdomains,
        }
    }

    fn values(vault: &Vault, id: EntryId) -> Vec<(Stamp, Value)> {
        let history = vault.shared.entries[&id].history(SECRET).unwrap();
        let versions = history.versions.iter();
        versions
            .map(|(stamp, version)| (*stamp, version.value.clone()))
            .collect()
    }

    fn shown(vault: &Vault, id: EntryId) -> Vec<String> {
        let versions = vault.reveal_locked(&entry_lock(id), SECRET).unwrap();
        versions.iter().map(|v| v.value.to_string()).collect()
    }

    fn summary(vault: &Vault, id: EntryId) -> (bool, bool, Vec<HistoryField>) {
        let list = vault.list();
        let entry = list.iter().find(|entry| entry.id == id).unwrap();
        (entry.locked, entry.partly_locked, entry.sealed.clone())
    }

    /// A vault with a locked password that had another one before, and that entry.
    fn locked() -> (World, Vault, EntryId) {
        let (mut world, mut vault, id, _) = with_password();
        let env = &mut world.env;
        let site = site("https://a.example", false);
        vault.edit(env, id, vec![password("second"), site]).unwrap();
        vault.lock_entry(env, &entry_lock(id)).unwrap();
        (world, vault, id)
    }

    #[test]
    fn a_locked_entry_shows_its_secrets_only_with_the_key() {
        let (mut world, mut vault, id) = locked();
        assert_eq!(summary(&vault, id), (true, false, vec![SECRET]));
        assert_eq!(without_key(&vault, id), ["", ""]);
        assert_eq!(shown(&vault, id), ["second", "start"]);
        assert!(values(&vault, id).iter().all(|(_, value)| is_sealed(value)));

        // Nothing of it is in what the key of the vault opens.
        let saved = vault.save(&mut world.env).unwrap();
        let (_, body) = crate::open_file(&saved.file, vault.key(), None).unwrap();
        for word in ["second", "start"] {
            assert!(!body.windows(word.len()).any(|part| part == word.as_bytes()));
        }

        // Again, there is nothing to do.
        let before = vault.shared.clone();
        vault.lock_entry(&mut world.env, &entry_lock(id)).unwrap();
        assert!(vault.shared == before);
        assert!(!vault.needs_saving());
    }

    #[test]
    fn a_locked_code_is_calculated_only_with_the_key() {
        let env = &mut Machine::at(NOW);
        let mut vault = example();
        let plain = vault.code(env, entry()).unwrap();
        vault.lock_entry(env, &entry_lock(entry())).unwrap();
        assert_eq!(vault.code(env, entry()).err(), Some(Error::Locked));
        let code = vault.code_locked(env, &entry_lock(entry())).unwrap();
        assert_eq!(*code.code, *plain.code);
    }

    #[test]
    fn edits_of_a_locked_entry_that_need_the_key() {
        let (mut world, mut vault, id) = locked();
        let env = &mut world.env;
        let wider = || site("https://a.example", true);
        let new = || site("https://b.example", false);
        for edits in [
            vec![password("third")],
            vec![Edit::Notes("a note".to_owned().into())],
            vec![name("new"), password("third")],
            vec![new()],
            vec![wider()],
        ] {
            let before = vault.shared.clone();
            assert_eq!(vault.edit(env, id, edits), Err(Error::Locked));
            assert!(vault.shared == before);
        }
        // The first failure is another one.
        let long = "x".repeat(70_000);
        let refused = vault.edit(env, id, vec![password(&long)]);
        assert_eq!(refused, Err(Error::TooLarge));

        for edits in [
            vec![name("new")],
            vec![password("")],
            vec![site("https://a.example", false)],
            vec![Edit::RemoveWebsite("https://a.example".to_owned().into())],
        ] {
            assert_eq!(vault.edit(env, id, edits), Ok(()));
        }
        // An empty value is no secret.
        assert_eq!(summary(&vault, id), (true, false, vec![]));

        let key = entry_lock(id);
        let edits = vec![password("third"), new(), wider()];
        vault.edit_locked(env, &key, edits).unwrap();
        assert_eq!(summary(&vault, id), (true, false, vec![SECRET]));
        assert_eq!(shown(&vault, id), ["third", "", "second", "start"]);
    }

    #[test]
    fn a_sealed_version_is_picked_without_the_key() {
        let (mut world, mut vault, id) = locked();
        let env = &mut world.env;
        let first = values(&vault, id)[0].clone();
        vault.choose_version(env, id, SECRET, first.0).unwrap();
        assert_eq!(shown(&vault, id), ["start", "second", "start"]);
        assert_eq!(values(&vault, id)[2].1, first.1);

        // It stays sealed in an entry that is not locked any more, and that is locked again then,
        // but for the plain version from before.
        vault.unlock_entry(env, &entry_lock(id)).unwrap();
        vault.choose_version(env, id, SECRET, first.0).unwrap();
        assert_eq!(summary(&vault, id), (true, true, vec![SECRET]));
    }

    #[test]
    fn unlocking_for_good_makes_only_the_current_value_plain() {
        let (mut world, mut vault, id) = locked();
        let env = &mut world.env;
        let key = entry_lock(id);
        for round in 0..20 {
            vault.unlock_entry(env, &key).unwrap();
            assert_eq!(summary(&vault, id), (false, false, vec![]), "{round}");
            let plain = values(&vault, id);
            let (last, earlier) = plain.split_last().unwrap();
            assert_eq!(last.1, text("second"));
            assert!(earlier.iter().all(|(_, value)| is_sealed(value)));
            assert_eq!(vault.unlock_entry(env, &key), Err(Error::NotAllowedForType));
            vault.lock_entry(env, &key).unwrap();
        }
        // Nobody asked to clear anything.
        assert_eq!(shown(&vault, id).last().unwrap(), "start");
        assert_eq!(values(&vault, id).len(), 22);
    }

    /// With the key of the vault alone, somebody can write a file that says so.
    #[test]
    fn the_field_alone_takes_no_lock_off() {
        let (mut world, mut vault, id) = locked();
        let tick = vault.notes.last_tick + 5;
        let entry = vault.shared.entries.get_mut(&id).unwrap();
        let off = Field::Single(at(B, tick), Value::Uint(0));
        entry.fields.insert(LOCKED, off);
        assert_eq!(summary(&vault, id), (true, false, vec![SECRET]));
        let env = &mut world.env;
        let refused = vault.edit(env, id, vec![password("third")]);
        assert_eq!(refused, Err(Error::Locked));
        let key = entry_lock(id);
        vault
            .edit_locked(env, &key, vec![password("third")])
            .unwrap();
        assert!(values(&vault, id).iter().all(|(_, value)| is_sealed(value)));
    }

    #[test]
    fn a_plain_value_from_another_device_is_sealed_later() {
        let (mut world, mut vault, id, _) = with_password();
        let mut other = Other::new(B, 1);
        other.shared = vault.shared.clone();
        vault.lock_entry(&mut world.env, &entry_lock(id)).unwrap();
        let plain = other.shared.clone();
        let next: &mut dyn FnMut() -> Result<Stamp, Error> =
            &mut || Ok(at(B, vault.notes.last_tick + 9));
        other
            .shared
            .edit(id, next, vec![password("theirs")])
            .unwrap();

        let merged = vault.shared.merge(&other.shared);
        assert!(merged == other.shared.merge(&vault.shared));
        // The sealed value stays, although the other device has the same version plain.
        assert!(vault.shared.merge(&plain) == vault.shared);
        assert!(plain.merge(&vault.shared) == vault.shared);
        vault.shared = merged;
        vault.notes.last_tick += 9;
        assert_eq!(summary(&vault, id), (true, true, vec![]));
        assert_eq!(without_key(&vault, id), ["theirs", ""]);
        assert_eq!(shown(&vault, id), ["theirs", "start"]);

        vault.lock_entry(&mut world.env, &entry_lock(id)).unwrap();
        assert_eq!(summary(&vault, id), (true, false, vec![SECRET]));
    }

    /// Two devices had typed the same. Locking must not make a conflict of it, and must not say
    /// whether a guess that somebody added is right.
    #[test]
    fn only_values_that_were_plain_together_share_their_bytes() {
        let env = &mut Machine::at(NOW);
        let mut vault = example();
        let id = EntryId([9; 16]);
        let both = super::super::testing::conflict(&[(at(A, 5), "same"), (at(B, 6), "same")]);
        let entry = entry_of(2, &[(7, both)]);
        vault.shared.entries.insert(id, entry);
        vault.lock_entry(env, &entry_lock(id)).unwrap();
        let sealed = values(&vault, id);
        assert_eq!(sealed[0].1, sealed[1].1);
        let list = vault.list();
        let shown = list.iter().find(|entry| entry.id == id).unwrap();
        assert!(shown.conflicts.is_empty());

        let guess = entry_of(2, &[(7, history(&[(at(B, 90), "same")]))]);
        let merged = vault.shared.entries[&id].join(&guess);
        vault.shared.entries.insert(id, merged);
        let key = entry_lock(id);
        vault
            .edit_locked(env, &key, vec![password("same")])
            .unwrap();
        let sealed = values(&vault, id);
        assert_eq!(sealed.len(), 4);
        for (at, one) in sealed.iter().enumerate().skip(2) {
            assert!(is_sealed(&one.1));
            assert!(
                !sealed[..at].iter().any(|(_, other)| *other == one.1),
                "{at}"
            );
        }
    }

    /// A forged file can have these. Comparing each with all others would take minutes.
    #[test]
    fn many_versions_are_sealed_quickly() {
        let env = &mut Machine::at(NOW);
        let mut vault = example();
        let id = EntryId([9; 16]);
        let mut many = crate::History::default();
        for tick in 1..=40_000 {
            let version = crate::Version {
                value: text(&tick.to_string()),
                seen: crate::Seen::default(),
            };
            many.versions.insert(at(B, tick), version);
        }
        let many = Field::History(many);
        vault.shared.entries.insert(id, entry_of(2, &[(7, many)]));
        vault.lock_entry(env, &entry_lock(id)).unwrap();
        assert_eq!(values(&vault, id).len(), 40_000);
    }

    #[test]
    fn a_conflict_is_ended_before_unlocking() {
        let env = &mut Machine::at(NOW);
        let mut vault = example();
        let id = EntryId([9; 16]);
        let both = super::super::testing::conflict(&[(at(A, 5), "one"), (at(B, 6), "two")]);
        vault.shared.entries.insert(id, entry_of(2, &[(7, both)]));
        let key = entry_lock(id);
        vault.lock_entry(env, &key).unwrap();
        assert_eq!(vault.unlock_entry(env, &key), Err(Error::NotAllowedForType));
        vault.choose_version(env, id, SECRET, at(A, 5)).unwrap();
        vault.unlock_entry(env, &key).unwrap();
        assert_eq!(shown(&vault, id)[0], "one");
    }

    #[test]
    fn a_value_that_does_not_open_hides_no_other() {
        let (mut world, mut vault, id) = locked();
        let entry = vault.shared.entries.get_mut(&id).unwrap();
        let Some(Field::History(history)) = entry.fields.get_mut(&7) else {
            panic!("no history");
        };
        let first = history.versions.values_mut().next().unwrap();
        first.value = Value::Bytes(vec![7; 104]);
        let versions = vault.reveal_locked(&entry_lock(id), SECRET).unwrap();
        let shown = versions.iter().map(|v| (v.value.as_str(), v.unreadable));
        assert_eq!(shown.collect::<Vec<_>>(), [("second", false), ("", true)]);
        // Everything else goes on.
        let env = &mut world.env;
        let key = entry_lock(id);
        vault
            .edit_locked(env, &key, vec![password("third")])
            .unwrap();
        vault.unlock_entry(env, &key).unwrap();
        assert!(vault.save(env).is_ok());
    }

    #[test]
    fn a_failed_edit_changes_nothing() {
        let (mut world, mut vault, id, _) = with_password();
        world.env.fills = 0;
        let before = (vault.shared.clone(), vault.notes.clone());
        let key = entry_lock(id);
        let failed = vault.lock_entry(&mut world.env, &key);
        assert_eq!(failed, Err(Error::RandomFailed));
        assert!((vault.shared.clone(), vault.notes.clone()) == before);
        assert!(!vault.needs_saving());

        world.env.fills = 100;
        let env = &mut world.env;
        let mut other = example();
        other.id = VaultId([7; 16]);
        let other = Approval::for_tests(&other).into_lock().entry(id);
        assert_eq!(vault.lock_entry(env, &other), Err(Error::WrongPlace));
        let refused = vault.reveal_locked(&other, SECRET);
        assert_eq!(refused.err(), Some(Error::WrongPlace));
        let missing = entry_lock(EntryId([7; 16]));
        assert_eq!(vault.lock_entry(env, &missing), Err(Error::NotFound));
        vault.trash(env, id).unwrap();
        assert_eq!(vault.lock_entry(env, &key), Err(Error::NotFound));
        let unknown = EntryId([9; 16]);
        vault.shared.entries.insert(unknown, entry_of(4, &[]));
        let refused = vault.lock_entry(env, &entry_lock(unknown));
        assert_eq!(refused, Err(Error::NotAllowedForType));
    }

    #[test]
    fn only_the_user_gives_the_lock_key() {
        let env = &mut Machine::at(NOW);
        let mut vault = example();
        let (secret, code, key) = (secret(), code(), key());
        let old = vault.save(env).unwrap().file;
        let password = |password| Credential::Password {
            password,
            secret: &secret,
        };
        let recovery = Credential::Recovery(&code);
        let open = |vault: &Vault, credential, file| {
            let lock = vault.open_lock(credential, file);
            lock.map(|lock| lock.key.as_bytes().to_vec())
        };
        let right = Ok(crate::testing::up(0x40, 32));
        let wrong = Err(Error::WrongCredential);
        assert_eq!(open(&vault, password(PASSWORD), None), right);
        assert_eq!(open(&vault, recovery, None), right);
        assert_eq!(open(&vault, password("other"), None), wrong);
        assert_eq!(open(&vault, Credential::Key(&key), None), wrong);
        assert_eq!(open(&vault, Credential::Key(&key), Some(&old)), wrong);

        // A new password and kit have the same one, and the file that is kept still gives it.
        let low = HashSetting::LowMemory;
        let approval = vault.approve(recovery, None).unwrap();
        vault.change_password(env, approval, "newer", low).unwrap();
        assert_eq!(open(&vault, password("newer"), None), right);
        assert_eq!(open(&vault, password(PASSWORD), None), wrong);
        assert_eq!(open(&vault, password(PASSWORD), Some(&old)), right);
    }

    #[test]
    fn an_earlier_copy_is_sealed_too() {
        let (mut world, mut vault, id, saved) = with_password();
        let key = entry_lock(id);
        let env = &mut world.env;
        vault.lock_entry(env, &key).unwrap();
        let copy = vault.seal_copy(env, &[&key], &saved.file).unwrap().unwrap();
        assert_eq!(vault.seal_copy(env, &[&key], &copy), Ok(None));
        let opened = vault.open_copy(&copy).unwrap();
        assert!(opened.reveal(id, SECRET).unwrap()[0].locked);
        let versions = opened.reveal_locked(&key, SECRET).unwrap();
        assert_eq!(*versions[0].value, "start");
        // It opens with what opened it before.
        let secret = secret();
        let credential = Credential::Password {
            password: PASSWORD,
            secret: &secret,
        };
        assert!(OtherCopy::open(&copy, credential).is_ok());
        let [old, new] = [&saved.file, &copy].map(|file| crate::read_header(file).unwrap());
        assert_eq!((old.device, old.sequence), (new.device, new.sequence));
        assert_eq!(old.slots, new.slots);

        let missing = entry_lock(EntryId([7; 16]));
        assert_eq!(vault.seal_copy(env, &[&missing], &saved.file), Ok(None));
        let mut damaged = saved.file.clone();
        *damaged.last_mut().unwrap() ^= 1;
        let refused = vault.seal_copy(env, &[&key], &damaged);
        assert_eq!(refused, Err(Error::Damaged));
    }

    #[test]
    fn several_entries_are_sealed_in_one_copy() {
        let (mut world, mut vault, first, _) = with_password();
        let env = &mut world.env;
        let edits = vec![password("other")];
        let second = vault.add_entry(env, EntryType::Password, edits).unwrap();
        let saved = vault.save(env).unwrap();
        let [one, two, missing] = [first, second, EntryId([7; 16])].map(entry_lock);
        // Each value, one entry after the other, then the file salt and nonce.
        env.given = [vec![1; 24], vec![2; 24], vec![3; 32], vec![4; 24]].concat();
        let keys = [&two, &missing, &one];
        let copy = vault.seal_copy(env, &keys, &saved.file).unwrap().unwrap();
        assert!(env.given.is_empty());
        assert_eq!(copy[41..97], [vec![3; 32], vec![4; 24]].concat());
        let opened = vault.open_copy(&copy).unwrap();
        for (key, nonce, value) in [(&one, 2, "start"), (&two, 1, "other")] {
            assert_eq!(*opened.reveal_locked(key, SECRET).unwrap()[0].value, value);
            let history = opened.shared.entries[&key.entry].history_at(7).unwrap();
            let Value::Bytes(sealed) = &history.versions.values().next().unwrap().value else {
                panic!("not sealed");
            };
            assert_eq!(sealed[..24], [nonce; 24]);
        }
        assert_eq!(vault.seal_copy(env, &keys, &copy), Ok(None));

        // One key of another vault, and nothing is sealed.
        let foreign = Lock {
            vault: crate::lock::VaultHash::of(VaultId([9; 16]), &key()),
            ..lock()
        };
        let refused = vault.seal_copy(env, &[&one, &foreign.entry(second)], &saved.file);
        assert_eq!(refused, Err(Error::WrongPlace));
    }

    #[test]
    fn a_copy_from_before_the_lock_differs_only_in_its_values() {
        let (mut world, mut vault, id, saved) = with_password();
        let env = &mut world.env;
        let old = vault.open_copy(&saved.file).unwrap();
        let key = entry_lock(id);
        vault.lock_entry(env, &key).unwrap();
        let lock = lock();
        let locks = Locks {
            here: Some(&lock),
            there: None,
        };
        let refused = vault.compare(&old, Locks::default());
        assert_eq!(refused, Err(Error::Locked));
        assert_eq!(vault.compare(&old, locks), Ok(vec![]));

        vault.edit_locked(env, &key, vec![password("new")]).unwrap();
        let found = vault.compare(&old, locks).unwrap();
        assert_eq!(found.len(), 1);
        let version = found[0].fields[0].version;
        let picks = [Pick {
            id,
            fields: Some(vec![(FieldName::Secret(SECRET), version)]),
        }];
        let refused = vault.bring_back(env, &old, &picks, Locks::default());
        assert_eq!(refused, Err(Error::Locked));
        let before = values(&vault, id);
        vault.bring_back(env, &old, &picks, locks).unwrap();
        assert_eq!(shown(&vault, id), ["start", "new", "start"]);
        let after = values(&vault, id);
        assert_eq!(after[..2], before);
        assert!(is_sealed(&after[2].1));
    }

    #[test]
    fn an_entry_that_was_locked_comes_back_locked() {
        let (mut world, mut vault, id) = locked();
        let saved = world.upload(&mut vault);
        let copy = vault.open_copy(&saved.file).unwrap();
        let env = &mut world.env;
        vault.trash(env, id).unwrap();
        vault.erase(env, id).unwrap();
        let lock = lock();
        let picks = [Pick { id, fields: None }];
        let one = |here, there| Locks { here, there };
        let refused = vault.bring_back(env, &copy, &picks, one(None, Some(&lock)));
        assert_eq!(refused, Err(Error::Locked));
        let locks = one(Some(&lock), Some(&lock));
        let found = vault.compare(&copy, locks).unwrap();
        assert_eq!(found[0].here, Here::Erased);
        vault.bring_back(env, &copy, &picks, locks).unwrap();
        assert_eq!(summary(&vault, id), (true, false, vec![SECRET]));
        assert_eq!(shown(&vault, id)[0], "second");
        assert_eq!(vault.compare(&copy, locks), Ok(vec![]));
    }

    #[test]
    fn a_locked_entry_stays_locked_in_another_vault() {
        let (mut world, mut vault, id) = locked();
        let open = vault
            .add_entry(&mut world.env, EntryType::Password, vec![password("open")])
            .unwrap();
        let env = &mut world.env;
        let new = NewVault {
            password: "another",
            setting: HashSetting::LowMemory,
            vault_name: "Work",
            device_name: "Laptop",
            kit: None,
        };
        let report = ClockReport::default();
        let mut target = Vault::create(env, &new, report).unwrap().0;
        let secret = target.secret();
        let credential = Credential::Password {
            password: "another",
            secret: &secret,
        };
        let theirs = target.open_lock(credential, None).unwrap();
        let ours = lock();
        let one = |here, there| Locks { here, there };
        for (locks, error) in [
            (one(None, None), Error::Locked),
            (one(Some(&ours), None), Error::Locked),
            (one(None, Some(&theirs)), Error::Locked),
            (one(Some(&theirs), Some(&ours)), Error::WrongPlace),
        ] {
            let refused = vault.copy_to(env, &mut target, None, true, true, locks);
            assert_eq!(refused, Err(error));
        }
        // The other entry alone needs none.
        let none = Locks::default();
        let copied = vault.copy_to(env, &mut target, Some(&[open]), true, true, none);
        assert_eq!(copied.unwrap().entries, [(open, open)]);

        let locks = one(Some(&ours), Some(&theirs));
        let copied = vault.copy_to(env, &mut target, Some(&[id]), true, true, locks);
        assert_eq!(copied.unwrap().entries, [(id, id)]);
        assert_eq!(passwords(&target, open), ["open"]);
        assert_eq!(summary(&target, id), (true, false, vec![SECRET]));
        assert_eq!(without_key(&target, id), ["", ""]);
        let versions = target.reveal_locked(&theirs.entry(id), SECRET).unwrap();
        assert_eq!(*versions[0].value, "second");
        let saved = target.save(env).unwrap();
        let found = target.open_copy(&saved.file).unwrap();
        assert_eq!(vault.compare(&found, locks), Ok(vec![]));
    }

    /// What somebody at the open vault sees. Whatever is hidden is said to be so.
    fn without_key(vault: &Vault, id: EntryId) -> Vec<String> {
        let versions = vault.reveal(id, SECRET).unwrap();
        for version in &versions {
            assert_eq!(version.locked, version.value.is_empty());
            assert!(!version.unreadable);
        }
        let values = versions.iter().map(|version| version.value.to_string());
        values.collect()
    }

    #[test]
    fn the_value_in_use_is_shown_after_unlocking_for_good() {
        let (mut world, mut vault, id) = locked();
        vault.unlock_entry(&mut world.env, &entry_lock(id)).unwrap();
        assert_eq!(without_key(&vault, id), ["second", "", ""]);
    }

    /// Only an entry that is locked in the copy is locked by bringing it back.
    #[test]
    fn bringing_back_into_an_entry_locked_by_its_value_leaves_field_16() {
        let (mut world, mut vault, id, _) = with_password();
        let env = &mut world.env;
        vault.edit(env, id, vec![name("old")]).unwrap();
        let backup = vault.save(env).unwrap().file;
        let key = entry_lock(id);
        vault.lock_entry(env, &key).unwrap();
        let first = values(&vault, id)[0].0;
        vault.unlock_entry(env, &key).unwrap();
        // A sealed version is in use again, and field 16 is 0.
        vault.choose_version(env, id, SECRET, first).unwrap();
        vault.edit(env, id, vec![name("new")]).unwrap();
        let field = |vault: &Vault| vault.shared.entries[&id].fields[&LOCKED].clone();
        let before = field(&vault);
        let copy = vault.open_copy(&backup).unwrap();
        let lock = lock();
        let locks = Locks {
            here: Some(&lock),
            there: Some(&lock),
        };
        let picks = [Pick { id, fields: None }];
        vault.bring_back(env, &copy, &picks, locks).unwrap();
        assert_eq!(field(&vault), before);
    }

    /// An earlier version can be sealed in an entry that does not count as locked: the user took the
    /// lock off, or somebody with the vault key put another value on top.
    #[test]
    fn what_was_sealed_is_never_plain_in_a_copy() {
        for is_forged in [false, true] {
            let (mut world, mut vault, id) = locked();
            let env = &mut world.env;
            if is_forged {
                let entry = vault.shared.entries.get_mut(&id).unwrap();
                let stamp = at(B, vault.notes.last_tick);
                entry
                    .fields
                    .insert(LOCKED, Field::Single(stamp, Value::Uint(0)));
                let Some(Field::History(history)) = entry.fields.get_mut(&7) else {
                    panic!("no history");
                };
                history.write(stamp, text("junk")).unwrap();
            } else {
                vault.unlock_entry(env, &entry_lock(id)).unwrap();
            }
            assert!(!summary(&vault, id).0);
            let newest = if is_forged { "junk" } else { "second" };
            let expected = [newest, "second", "start"];
            let ours = lock();
            let one = |here, there| Locks { here, there };

            let mut target = example();
            target.id = VaultId([9; 16]);
            target.shared.entries.clear();
            let theirs = Approval::for_tests(&target).into_lock();
            let refused = vault.copy_to(env, &mut target, None, true, true, one(Some(&ours), None));
            assert_eq!(refused, Err(Error::Locked));
            let locks = one(Some(&ours), Some(&theirs));
            let copied = vault.copy_to(env, &mut target, Some(&[id]), true, true, locks);
            assert_eq!(copied.unwrap().entries, [(id, id)]);
            assert_eq!(summary(&target, id), (true, false, vec![SECRET]));
            assert!(
                values(&target, id)
                    .iter()
                    .all(|(_, value)| is_sealed(value))
            );
            let shown = target.reveal_locked(&theirs.entry(id), SECRET).unwrap();
            let shown = shown.iter().map(|version| version.value.as_str());
            assert_eq!(shown.collect::<Vec<_>>(), expected);

            let copy = vault.as_copy();
            vault.trash(env, id).unwrap();
            vault.erase(env, id).unwrap();
            let picks = [Pick { id, fields: None }];
            let locks = one(Some(&ours), Some(&ours));
            vault.bring_back(env, &copy, &picks, locks).unwrap();
            assert_eq!(summary(&vault, id), (true, false, vec![SECRET]));
            assert!(values(&vault, id).iter().all(|(_, value)| is_sealed(value)));
            assert_eq!(self::shown(&vault, id), expected);
        }
    }

    /// Anybody can make a file with the id of this vault, and give its password to the user.
    #[test]
    fn the_lock_key_of_a_forged_file_seals_nothing() {
        let (mut world, mut vault, id) = locked();
        let env = &mut world.env;
        let mut forged = example();
        forged.key = crate::crypto::VaultKey::from_bytes(&[7; 32]).unwrap();
        let wrong = Approval::for_tests(&forged).into_lock();
        let key = wrong.entry(id);
        let refused = vault.edit_locked(env, &key, vec![password("third")]);
        assert_eq!(refused, Err(Error::WrongPlace));
        assert_eq!(
            vault.reveal_locked(&key, SECRET).err(),
            Some(Error::WrongPlace)
        );
        let copy = vault.as_copy();
        assert_eq!(
            copy.reveal_locked(&key, SECRET).err(),
            Some(Error::WrongPlace)
        );
        let ours = lock();
        for (here, there) in [(&wrong, &ours), (&ours, &wrong)] {
            let locks = Locks {
                here: Some(here),
                there: Some(there),
            };
            assert_eq!(vault.compare(&copy, locks), Err(Error::WrongPlace));
        }
        let secret = secret();
        let approval = Approval::for_tests(&forged);
        let low = HashSetting::LowMemory;
        let refused = vault.change_password(env, approval, "newer", low);
        assert_eq!(refused, Err(Error::WrongPlace));
        let password = Credential::Password {
            password: PASSWORD,
            secret: &secret,
        };
        assert!(vault.open_lock(password, None).is_ok());
    }

    #[test]
    fn a_strict_kit_needs_the_password() {
        let env = &mut Machine::at(NOW);
        let mut vault = example();
        let (secret, code) = (secret(), code());
        let old = vault.save(env).unwrap().file;
        let password = Credential::Password {
            password: PASSWORD,
            secret: &secret,
        };
        let strict = KitKind::Strict;
        for (credential, file) in [
            (Credential::Recovery(&code), None),
            (Credential::Recovery(&code), Some(&old[..])),
            // It can be the password from before another device changed it.
            (password, Some(&old[..])),
        ] {
            let approval = vault.approve(credential, file).unwrap();
            let refused = vault.new_kit(env, approval, strict).err();
            assert_eq!(refused, Some(Error::WrongCredential));
        }
        let approval = vault.approve(Credential::Recovery(&code), None).unwrap();
        vault.new_kit(env, approval, KitKind::Normal).unwrap();
        let approval = vault.approve(password, None).unwrap();
        assert!(vault.new_kit(env, approval, strict).is_ok());
    }
}
