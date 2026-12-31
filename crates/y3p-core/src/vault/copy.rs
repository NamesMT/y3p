//! Copying entries into another open vault, with new stamps (section 13 of merging).

use crate::lock::VaultHash;
use std::collections::{BTreeMap, BTreeSet};

use super::Vault;
use super::compare::{OtherCopy, empty_entry, whole_entry};
use crate::cbor::Value;
use crate::edit::{OpenVersions, Write, is_secret};
use crate::limits::MAX_LOCAL_FILE_BYTES;
use crate::lock::{LOCKED, Locks};
use crate::{Entry, EntryId, Env, Error, NextStamp, Shared};

/// What [`Vault::copy_to`] did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Copied {
    /// The old and the new id of each entry that was copied.
    pub entries: Vec<(EntryId, EntryId)>,
    /// Entries that were not copied, because only a later version understands them.
    pub refused: Vec<EntryId>,
    /// The old ids of copied entries that had been changed on two devices. In the copy, the
    /// newest value is in use and the others are earlier versions. The client says so.
    pub conflicts: Vec<EntryId>,
}

impl Vault {
    /// Copies entries into another open vault: those with these ids, or all. `trash` says whether
    /// entries in the trash go too. There they stay in the trash, with their date.
    ///
    /// The copies are new entries with new stamps. With `keep_ids` they have the same ids as here,
    /// for copying everything into a new vault with new keys: then the two can be compared later
    /// ([`Vault::as_copy`]). Otherwise the ids are new. Of each secret, at most 11 versions go along:
    /// first those that nothing replaced, then the newest. This vault does not change: to move
    /// entries, the client puts them in the trash here after it has confirmed that the target is
    /// saved.
    ///
    /// An entry that only a later version understands is left out and named. After an error,
    /// nothing is copied: `ReadOnly` if the target takes no edits. `InvalidValue` if both are the
    /// same vault, also if one is a restored backup, for an empty list, for the same id twice, or if
    /// an id that is kept is known in the target.
    /// `NotAllowedForType` for a given entry in the trash if `trash` is `false`. `TooLarge` if no
    /// file could hold the target.
    ///
    /// `locks.here` is the key of this vault, and `locks.there` that of the target: `Locked` if a
    /// copied entry needs one. Locked entries stay locked, and so does everything of an entry with
    /// a sealed earlier version. One with a value that does not open is left out and named too.
    ///
    /// For each entry that it copies, takes 16 random bytes, or none with `keep_ids`, and 24 for each
    /// value that it seals.
    #[allow(clippy::too_many_arguments)]
    pub fn copy_to(
        &self,
        env: &mut dyn Env,
        target: &mut Vault,
        ids: Option<&[EntryId]>,
        trash: bool,
        keep_ids: bool,
        locks: Locks<'_>,
    ) -> Result<Copied, Error> {
        let source = self.source();
        source.copy_to(env, target, ids, trash, keep_ids, locks)
    }

    pub(super) fn source(&self) -> Source<'_> {
        Source {
            vault: self.hash(),
            shared: &self.shared,
            needs_newer_version: self.read_only,
        }
    }

    /// The random id of an entry that is added together with `others`. Only a broken random
    /// generator gives one that is known: `InvalidValue`.
    pub(super) fn new_id(
        &self,
        env: &mut dyn Env,
        others: &BTreeMap<EntryId, Entry>,
    ) -> Result<EntryId, Error> {
        self.unknown_id(EntryId::random(env)?, others)
    }

    /// `InvalidValue` for an id that this vault or `others` has.
    fn unknown_id(&self, id: EntryId, others: &BTreeMap<EntryId, Entry>) -> Result<EntryId, Error> {
        let held = &self.shared;
        if held.entries.contains_key(&id)
            || held.erased.contains_key(&id)
            || others.contains_key(&id)
        {
            return Err(Error::InvalidValue);
        }
        Ok(id)
    }
}

impl OtherCopy {
    /// The same as [`Vault::copy_to`], out of this copy: for turning a backup into a separate vault.
    #[allow(clippy::too_many_arguments)]
    pub fn copy_to(
        &self,
        env: &mut dyn Env,
        target: &mut Vault,
        ids: Option<&[EntryId]>,
        trash: bool,
        keep_ids: bool,
        locks: Locks<'_>,
    ) -> Result<Copied, Error> {
        let source = self.source();
        source.copy_to(env, target, ids, trash, keep_ids, locks)
    }

    pub(super) fn source(&self) -> Source<'_> {
        Source {
            vault: self.vault,
            shared: &self.shared,
            needs_newer_version: self.needs_newer_version,
        }
    }
}

/// Where the entries come from.
pub(super) struct Source<'a> {
    vault: VaultHash,
    shared: &'a Shared,
    needs_newer_version: bool,
}

impl Source<'_> {
    pub(super) fn copy_to(
        &self,
        env: &mut dyn Env,
        target: &mut Vault,
        ids: Option<&[EntryId]>,
        trash: bool,
        keep_ids: bool,
        locks: Locks<'_>,
    ) -> Result<Copied, Error> {
        if locks.here.is_some_and(|lock| lock.vault != self.vault)
            || locks.there.is_some_and(|lock| lock.vault != target.hash())
        {
            return Err(Error::WrongPlace);
        }
        target.check_writable()?;
        if self.vault.id == target.id {
            return Err(Error::InvalidValue);
        }
        let mut copied = Copied::default();
        let mut entries = BTreeMap::new();
        let mut ticks = target.ticks(env.now_ms());
        let picked = self.picked(ids, trash)?;
        // Something can be missing in every entry of a file for a later version.
        let is_refused = |entry: &Entry| self.needs_newer_version || !entry.is_understood();
        if keep_ids {
            let mut kept = picked.iter().filter(|(_, there)| !is_refused(there));
            kept.try_for_each(|(id, _)| target.unknown_id(*id, &entries).map(|_| ()))?;
        }
        for (_, there) in &picked {
            if !is_refused(there)
                && (there.has_sealed() && locks.here.is_none()
                    || there.is_copied_locked() && locks.there.is_none())
            {
                return Err(Error::Locked);
            }
        }
        for (from, there) in picked {
            if is_refused(there) {
                copied.refused.push(from);
                continue;
            }
            let mut opened = there.clone();
            if let Some(lock) = locks.here.filter(|_| there.has_sealed()) {
                lock.entry(from).open_all(&mut opened)?;
            }
            if there.is_copied_locked() {
                opened.set_lock_on();
            }
            // Still sealed: it does not open.
            if opened.has_sealed() {
                copied.refused.push(from);
                continue;
            }
            let to = if keep_ids {
                from
            } else {
                target.new_id(env, &entries)?
            };
            let mut entry = copy_of(&opened, &mut || ticks.next_stamp())?;
            if let Some(lock) = locks.there.filter(|_| entry.is_locked()) {
                lock.entry(to).seal_all(env, &mut entry, None)?;
            }
            entries.insert(to, entry);
            copied.entries.push((from, to));
            if !there.conflicts().is_empty() {
                copied.conflicts.push(from);
            }
        }
        if !entries.is_empty() {
            target.replace_entries(entries, MAX_LOCAL_FILE_BYTES)?;
            target.changed(&ticks);
        }
        Ok(copied)
    }

    fn picked(
        &self,
        ids: Option<&[EntryId]>,
        trash: bool,
    ) -> Result<Vec<(EntryId, &Entry)>, Error> {
        let is_wanted = |entry: &Entry| trash || !entry.in_trash();
        let entries = &self.shared.entries;
        let Some(ids) = ids else {
            let entries = entries.iter().map(|(id, entry)| (*id, entry));
            return Ok(entries.filter(|(_, entry)| is_wanted(entry)).collect());
        };
        let found = ids.iter().map(|id| Some((*id, entries.get(id)?)));
        let found: Vec<_> = found.collect::<Option<_>>().ok_or(Error::NotFound)?;
        if !found.iter().all(|(_, entry)| is_wanted(entry)) {
            return Err(Error::NotAllowedForType);
        }
        let mut different = BTreeSet::new();
        if ids.is_empty() || !ids.iter().all(|id| different.insert(id)) {
            return Err(Error::InvalidValue);
        }
        Ok(found)
    }
}

/// A new entry with these values.
fn copy_of(there: &Entry, next: &mut NextStamp<'_>) -> Result<Entry, Error> {
    // In a new entry, nobody has to learn that a value or website is gone. In a secret, `null` can be
    // a value.
    let writes = whole_entry(there).into_iter();
    let writes = writes.filter(|write| is_secret(write.field) || write.value != Value::Null);
    // The stamps of the other vault mean nothing here.
    let writes = writes.map(|write| Write {
        copied: None,
        ..write
    });
    let mut writes: Vec<_> = writes.collect();
    let lock = writes.iter().position(|write| write.field == LOCKED);
    if let Some(lock) = lock.filter(|_| there.has_lock_on()) {
        // After the other fields (section 7 of the lock).
        let lock = writes.remove(lock);
        writes.push(lock);
    }
    let mut entry = empty_entry(there.kind);
    entry.put_all(writes, next, &OpenVersions::new())?;
    let trash = there.trash.as_ref().filter(|_| there.in_trash());
    entry.trash = trash.map(|(date, _)| (*date, entry.included.clone()));
    Ok(entry)
}

#[cfg(test)]
#[allow(
    clippy::disallowed_methods,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unwrap_used
)]
mod tests {
    use std::collections::BTreeSet;

    use super::Copied;
    use crate::Locks;
    use crate::cbor::Value;
    use crate::crypto::{HashSetting, VaultKey};
    use crate::limits::{MAX_NAME_BYTES, MAX_TICK};
    use crate::testing::{A, B, N, at, seen};
    use crate::vault::testing::{
        DAY, Machine, NOW, Other, T, World, conflict, entry, entry_of, example, history, key, open,
        open_as, password, place, saved, secret, snapshot, text, trashed, versions, with_password,
    };
    use crate::{
        Credential, Entry, EntryId, Error, Field, History, HistoryField, ItemKey, NewVault, Seen,
        Vault, VaultId,
    };
    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    const PASSWORD: HistoryField = HistoryField::Password;
    const E: EntryId = EntryId([0xe1; 16]);
    const F: EntryId = EntryId([0xe2; 16]);
    const G: EntryId = EntryId([0xe3; 16]);

    // Helpers.

    /// The example with only these entries.
    fn source(entries: &[(EntryId, Entry)]) -> Vault {
        let mut vault = example();
        vault.shared.entries = entries.iter().cloned().collect();
        vault
    }

    /// Another vault, with the entry of the example in it. It is the vault of the device N.
    fn target() -> Vault {
        let mut vault = example();
        vault.id = VaultId([9; 16]);
        vault.device = N;
        vault
    }

    fn single(tick: u64, value: &str) -> Field {
        Field::Single(at(A, tick), text(value))
    }

    fn login(tick: u64, value: &str) -> Entry {
        entry_of(2, &[(7, history(&[(at(A, tick), value)]))])
    }

    /// Its random bytes are other ones after every change of this vault.
    fn machine(to: &Vault) -> Machine {
        let mut env = Machine::at(NOW + 1000);
        env.fills = to.notes.last_tick;
        env
    }

    fn copy(from: &Vault, to: &mut Vault, ids: Option<&[EntryId]>, trash: bool) -> Copied {
        let env = &mut machine(to);
        from.copy_to(env, to, ids, trash, false, Locks::default())
            .unwrap()
    }

    /// Copies the only entry, and gives the new one.
    fn copy_one(entry: Entry) -> (Vault, EntryId) {
        let mut target = target();
        let copied = copy(&source(&[(E, entry)]), &mut target, None, true);
        let [(from, to)] = copied.entries[..] else {
            panic!("not one: {copied:?}");
        };
        assert_eq!(from, E);
        (target, to)
    }

    fn refused(from: &Vault, to: &mut Vault, ids: Option<&[EntryId]>, trash: bool) -> Error {
        let env = &mut machine(to);
        refused_with(env, from, to, ids, trash)
    }

    fn refused_with(
        env: &mut Machine,
        from: &Vault,
        to: &mut Vault,
        ids: Option<&[EntryId]>,
        trash: bool,
    ) -> Error {
        let before = snapshot(to);
        let error = from.copy_to(env, to, ids, trash, false, Locks::default());
        assert_eq!(snapshot(to), before, "{error:?}");
        error.unwrap_err()
    }

    fn values(vault: &Vault, id: EntryId) -> Vec<String> {
        let versions = versions(vault, id, PASSWORD).into_iter();
        versions.map(|(value, _)| value).collect()
    }

    // What is copied.

    #[test]
    fn all_values_get_new_ids_and_stamps() {
        let code = Value::Array(vec![
            Value::Bytes(b"12345678901234567890".to_vec()),
            Value::Uint(1),
            Value::Uint(6),
            Value::Uint(30),
        ]);
        let mut codes = History::default();
        codes.write(at(B, 14), code).unwrap();
        let site = |address: &str, tick, value| (ItemKey(text(address)), (at(A, tick), value));
        let sites = [
            site("https://a.example", 8, Value::Uint(1)),
            site("https://gone.example", 9, Value::Null),
            site("https://b.example", 7, Value::Uint(0)),
        ];
        let first = entry_of(
            1,
            &[
                (1, single(20, "Mail")),
                (2, single(5, "me")),
                (3, Field::Single(at(B, 6), Value::Null)),
                (4, Field::Single(at(B, 6), Value::Uint(7))),
                (5, history(&[(at(A, 11), "a note")])),
                (6, Field::History(codes)),
                (10, Field::Items(sites.into())),
            ],
        );
        let second = entry_of(
            3,
            &[
                (8, history(&[(at(A, 12), "old"), (at(B, 13), "new")])),
                (9, Field::Single(at(A, 14), Value::Uint(20_000))),
            ],
        );
        let source = source(&[(E, first), (F, second)]);
        let (before, mut target) = (snapshot(&source), target());
        let held = target.shared.entries.clone();
        let copied = copy(&source, &mut target, None, false);
        assert_eq!(snapshot(&source), before);
        assert_eq!((&copied.refused, &copied.conflicts), (&vec![], &vec![]));
        let [(from, one), (other_from, two)] = copied.entries[..] else {
            panic!("not two: {copied:?}");
        };
        assert_eq!((from, other_from), (E, F));
        assert!(target.needs_saving());

        // The same values in the same order.
        let list = target.list();
        assert_eq!(list.len(), 3);
        for old in source.list() {
            let id = if old.id == E { one } else { two };
            let mut new = list.iter().find(|new| new.id == id).unwrap().clone();
            assert_eq!(new.last_change.unwrap().1, N);
            (new.id, new.last_change, new.size) = (old.id, old.last_change, old.size);
            assert_eq!(new, old);
        }
        let env = &Machine::at(NOW);
        assert_eq!(target.code(env, one), source.code(env, E));
        let note = [("a note".to_owned(), false)];
        assert_eq!(versions(&target, one, HistoryField::Notes), note);
        let tokens = ["new", "old"].map(|value| (value.to_owned(), false));
        assert_eq!(versions(&target, two, HistoryField::Token), tokens);

        // Nothing of the old stamps, and nothing where there was nothing.
        let entries = &target.shared.entries;
        let mut last = T + 1000 * 65_536;
        for id in [one, two] {
            let entry = &entries[&id];
            for (number, field) in &entry.fields {
                assert_ne!(*number, 3);
                for stamp in field.stamps() {
                    assert_eq!(*stamp, at(N, last));
                    last += 1;
                }
                if let Field::History(history) = field {
                    assert_eq!(history.cleared, Seen::default());
                    let mut lists = history.versions.values().map(|version| &version.seen);
                    assert!(lists.all(|seen| seen.stamps().all(|stamp| stamp.device == N)));
                }
            }
            assert_eq!(entry.included, seen(&[at(N, last - 1)]));
            assert_eq!(entry.trash, None);
        }
        assert_eq!(target.notes.last_tick, last - 1);
        assert_eq!(entries.len(), held.len() + 2);
        assert!(held.iter().all(|(id, entry)| entries[id] == *entry));
    }

    #[test]
    fn versions_keep_their_order() {
        let mut history = History::default();
        for tick in 1..=20 {
            history
                .write(at(A, tick), text(&format!("v{tick}")))
                .unwrap();
        }
        let (target, id) = copy_one(entry_of(2, &[(7, Field::History(history))]));
        let expected: Vec<_> = (10..=20).rev().map(|tick| format!("v{tick}")).collect();
        assert_eq!(values(&target, id), expected);
    }

    #[test]
    fn conflict_ends_and_is_named() {
        let both = conflict(&[(at(A, 5), "theirs"), (at(B, 6), "ours")]);
        let same = conflict(&[(at(A, 5), "same"), (at(B, 6), "same")]);
        let empty = conflict(&[(at(A, 5), "loses"), (at(B, 6), "")]);
        // The last one is in the trash, and is named all the same.
        let source = source(&[
            (E, entry_of(2, &[(7, both)])),
            (F, entry_of(2, &[(7, same)])),
            (G, trashed(entry_of(2, &[(7, empty)]))),
        ]);
        let mut target = target();
        let copied = copy(&source, &mut target, None, true);
        assert_eq!(copied.conflicts, [E, G]);
        let expected = [["ours", "theirs"], ["same", "same"], ["", "loses"]];
        for ((_, id), expected) in copied.entries.into_iter().zip(expected) {
            // The first one is in use.
            let expected = expected.map(|value| (value.to_owned(), false));
            assert_eq!(versions(&target, id, PASSWORD), expected);
        }
        assert!(target.list().iter().all(|entry| entry.conflicts.is_empty()));
    }

    /// 15 newer versions on one device, and one on another device that nobody has seen.
    #[test]
    fn old_value_in_conflict_comes_before_newer_replaced_ones() {
        let mut ours = History::default();
        // Not trimmed, as after a merge.
        for tick in 10..25 {
            let version = crate::Version {
                value: text(&format!("v{tick}")),
                seen: seen(&[at(A, tick - 1)]),
            };
            ours.versions.insert(at(A, tick), version);
        }
        let password = Field::History(ours).join(&history(&[(at(B, 2), "theirs")]));
        let (target, id) = copy_one(entry_of(2, &[(7, password)]));
        let mut expected: Vec<_> = (15..25).rev().map(|tick| format!("v{tick}")).collect();
        expected.push("theirs".into());
        assert_eq!(values(&target, id), expected);
    }

    #[test]
    fn given_entries_are_copied_in_their_order() {
        let source = source(&[(E, login(5, "e")), (F, login(6, "f")), (G, login(7, "g"))]);
        let mut target = target();
        let copied = copy(&source, &mut target, Some(&[G, E]), false);
        let from: Vec<_> = copied.entries.iter().map(|(from, _)| *from).collect();
        assert_eq!(from, [G, E]);
        assert_eq!(values(&target, copied.entries[0].1), ["g"]);
        assert_eq!(values(&target, copied.entries[1].1), ["e"]);
        // Again: these are other entries.
        let again = copy(&source, &mut target, Some(&[G, E]), false);
        let ids = [copied.entries, again.entries].concat().into_iter();
        let ids: BTreeSet<_> = ids.map(|(_, to)| to).collect();
        assert_eq!(ids.len(), 4);
        assert_eq!(target.shared.entries.len(), 5);
    }

    /// The limits are for what the user enters.
    #[test]
    fn long_values_and_many_websites_are_copied() {
        let sites = (0..101).map(|site| {
            let address = ItemKey(text(&format!("https://{site:03}.example")));
            (address, (at(B, 9), Value::Uint(0)))
        });
        let long = "x".repeat(MAX_NAME_BYTES + 1);
        let entry = entry_of(
            2,
            &[(1, single(5, &long)), (10, Field::Items(sites.collect()))],
        );
        let (target, id) = copy_one(entry);
        let list = target.list();
        let new = list.iter().find(|new| new.id == id).unwrap();
        assert_eq!((new.name.len(), new.websites.len()), (long.len(), 101));
    }

    // The trash.

    #[test]
    fn entry_in_the_trash_stays_there() {
        let mut old = trashed(login(5, "one"));
        old.trash.as_mut().unwrap().0 = NOW - 40 * DAY;
        // One that came back, and one without any value.
        let mut back = trashed(login(6, "two"));
        back.included.add(&at(B, 7));
        let empty = trashed(entry_of(2, &[]));
        let source = source(&[(E, old), (F, back), (G, empty)]);

        let mut target = target();
        let copied = copy(&source, &mut target, None, true);
        let [one, two, three] = copied.entries[..] else {
            panic!("not three: {copied:?}");
        };
        let entries = &target.shared.entries;
        let (date, list) = entries[&one.1].trash.as_ref().unwrap();
        assert_eq!((*date, list), (NOW - 40 * DAY, &entries[&one.1].included));
        assert!(list.stamps().all(|stamp| stamp.device == N));
        assert_eq!(entries[&two.1].trash, None);
        assert!(entries[&three.1].in_trash());
        let env = &Machine::at(NOW + 2000);
        target.restore(env, one.1).unwrap();
        assert_eq!(values(&target, one.1), ["one"]);
        target.erase(env, three.1).unwrap();
    }

    #[test]
    fn trash_is_left_out_if_the_user_wants_that() {
        let source = source(&[(E, trashed(login(5, "one"))), (F, login(6, "two"))]);
        let mut target = target();
        let copied = copy(&source, &mut target, None, false);
        assert_eq!(copied.entries.len(), 1);
        assert_eq!((copied.entries[0].0, copied.refused), (F, vec![]));
        for ids in [&[E][..], &[F, E]] {
            let error = refused(&source, &mut target, Some(ids), false);
            assert_eq!(error, Error::NotAllowedForType);
        }
        assert_eq!(
            copy(&source, &mut target, Some(&[F, E]), true)
                .entries
                .len(),
            2
        );
    }

    // What cannot be copied.

    #[test]
    fn what_only_a_later_version_understands_is_named() {
        let unknown_field = entry_of(2, &[(1, single(5, "Mail")), (11, single(6, "later"))]);
        let other_type = entry_of(2, &[(8, history(&[(at(A, 5), "token")]))]);
        let source = source(&[
            (E, entry_of(4, &[(1, single(5, "Mail"))])),
            (F, unknown_field),
            (G, other_type),
            (entry(), login(5, "one")),
        ]);
        let mut target = target();
        let before = snapshot(&target);
        for ids in [&[E][..], &[G, F]] {
            let copied = copy(&source, &mut target, Some(ids), true);
            let expected = Copied {
                refused: ids.to_vec(),
                ..Copied::default()
            };
            assert_eq!(copied, expected);
            assert_eq!(snapshot(&target), before);
        }
        // The others are copied all the same.
        let copied = copy(&source, &mut target, None, true);
        assert_eq!(copied.refused, [E, F, G]);
        assert_eq!(copied.entries.len(), 1);
        assert_eq!(copied.entries[0].0, entry());
    }

    /// Something can be left out of every entry of such a file, and nobody notices.
    #[test]
    fn nothing_of_a_vault_that_needs_a_newer_version_is_copied() {
        let file = Other::new(B, 1).file_for(2, place().0, &key());
        let newer = open_as(&Machine::at(NOW), &saved(file), B).unwrap();
        let mut target = target();
        let before = snapshot(&target);
        let copied = copy(&newer, &mut target, None, true);
        assert_eq!((copied.entries, copied.refused), (vec![], vec![entry()]));
        assert_eq!(snapshot(&target), before);
    }

    #[test]
    fn empty_vault_copies_nothing() {
        let mut target = target();
        let before = snapshot(&target);
        assert_eq!(
            copy(&source(&[]), &mut target, None, true),
            Copied::default()
        );
        assert_eq!(snapshot(&target), before);
    }

    // Refusing.

    /// In the order of the checks: each case also has the mistakes of those after it.
    #[test]
    fn nothing_is_copied_after_a_mistake() {
        let source = source(&[(E, login(5, "one")), (F, trashed(login(6, "two")))]);
        let mut target = target();
        let mut same = example();
        let twice = [E, G, F, E];
        assert_eq!(
            refused(&source, &mut same, Some(&twice), false),
            Error::InvalidValue
        );
        let error = refused(&source, &mut target, Some(&twice), false);
        assert_eq!(error, Error::NotFound);
        let error = refused(&source, &mut target, Some(&[E, F, E]), false);
        assert_eq!(error, Error::NotAllowedForType);
        for ids in [&[E, F, E][..], &[]] {
            let error = refused(&source, &mut target, Some(ids), true);
            assert_eq!(error, Error::InvalidValue);
        }
    }

    #[test]
    fn removed_device_can_copy_from_its_vault_and_not_into_it() {
        let (mut world, mut laptop) = World::new();
        let mut phone = world.join();
        world.sync(&mut laptop);
        world.remove(&mut laptop, phone.device);
        world.upload(&mut laptop);
        let saved = phone.save(&mut world.env).unwrap();
        world.learn_removal(&mut phone, &saved);
        let mut other = target();
        assert_eq!(copy(&phone, &mut other, None, true).entries.len(), 1);
        assert_eq!(refused(&other, &mut phone, None, true), Error::ReadOnly);
        // Before every other check.
        assert_eq!(refused(&laptop, &mut phone, None, true), Error::ReadOnly);
    }

    #[test]
    fn nothing_is_copied_without_ticks_or_random_bytes() {
        let source = source(&[(E, login(5, "one")), (F, login(6, "two"))]);
        let mut target = target();
        target.notes.last_tick = MAX_TICK - 1;
        let error = refused(&source, &mut target, None, true);
        assert_eq!(error, Error::ClockExhausted);
        target.notes.last_tick = MAX_TICK - 2;
        copy(&source, &mut target, None, true);
        assert_eq!(target.notes.last_tick, MAX_TICK);

        let env = &mut Machine::at(NOW);
        env.fills = 1;
        let error = refused_with(env, &source, &mut self::target(), None, true);
        assert_eq!(error, Error::RandomFailed);
    }

    /// Only a broken random generator gives an id twice.
    #[test]
    fn id_that_is_known_is_refused() {
        let source = source(&[(E, login(5, "one")), (F, login(6, "two"))]);
        let mut target = target();
        target.shared.erased = [(G, Seen::default())].into();
        for given in [[entry(), F], [G, F], [F, F]] {
            let env = &mut Machine::at(NOW);
            env.given = given.map(|id| id.0).concat();
            let error = refused_with(env, &source, &mut target, None, true);
            assert_eq!(error, Error::InvalidValue);
        }
    }

    #[test]
    fn nothing_is_copied_if_no_file_could_hold_it() {
        let note = "x".repeat(9 * 1024 * 1024);
        let large = entry_of(2, &[(5, history(&[(at(A, 5), &note)]))]);
        let source = source(&[(E, login(5, "one")), (F, large)]);
        let mut target = target();
        copy(&source, &mut target, None, true);
        assert_eq!(refused(&source, &mut target, None, true), Error::TooLarge);
        copy(&source, &mut target, Some(&[E]), true);
    }

    #[test]
    fn ids_are_kept_if_the_target_does_not_know_them() {
        let mut from = source(&[(E, login(5, "one")), (F, trashed(login(6, "two")))]);
        let mut target = target();
        // Its random bytes are never asked for.
        let env = &mut Machine {
            fills: 0,
            ..Machine::at(NOW + 1000)
        };
        let copied = from
            .copy_to(env, &mut target, None, true, true, Locks::default())
            .unwrap();
        assert_eq!(copied.entries, [(E, E), (F, F)]);
        assert_eq!(values(&target, E), ["one"]);
        assert!(target.shared.entries[&F].in_trash());

        from.shared.entries = [(G, login(7, "three")), (E, login(8, "four"))].into();
        let before = snapshot(&target);
        let again = from.copy_to(env, &mut target, None, true, true, Locks::default());
        assert_eq!(again, Err(Error::InvalidValue));
        // Before the ticks are looked at
        let last = target.notes.last_tick;
        target.notes.last_tick = MAX_TICK;
        let again = from.copy_to(
            env,
            &mut target,
            Some(&[G, E]),
            true,
            true,
            Locks::default(),
        );
        assert_eq!(again, Err(Error::InvalidValue));
        target.notes.last_tick = last;
        target.erase(env, F).unwrap();
        from.shared.entries = [(F, login(9, "five"))].into();
        let again = from.copy_to(env, &mut target, None, true, true, Locks::default());
        assert_eq!(again, Err(Error::InvalidValue), "erased there");
        assert_ne!(snapshot(&target), before);
        assert_eq!(values(&target, E), ["one"]);
    }

    // Whole stories.

    #[test]
    fn everything_moves_to_a_new_vault_with_its_own_password() {
        let (mut world, mut old, id, _) = with_password();
        let env = &mut world.env;
        old.edit(env, id, vec![password("newer")]).unwrap();
        old.trash(env, entry()).unwrap();
        let new = NewVault {
            password: "brisk-magpie",
            setting: HashSetting::LowMemory,
            vault_name: "New",
            device_name: "Laptop",
            kit: None,
        };
        let (mut vault, _) = Vault::create(env, &new, Default::default()).unwrap();
        // Into a vault that was never saved.
        let copied = old
            .copy_to(env, &mut vault, None, true, false, Locks::default())
            .unwrap();
        assert_eq!(copied.entries.len(), 2);
        let sealed = vault.save(env).unwrap();

        let place = (vault.id, vault.device);
        let unlock = |password, secret: &_| {
            let credential = Credential::Password { password, secret };
            Vault::unlock(env, &sealed, place, credential, Default::default())
        };
        let opened = unlock("brisk-magpie", &vault.secret()).unwrap();
        assert_eq!(opened.shared, vault.shared);
        assert_eq!(opened.list().len(), 2);
        let (_, new_id) = copied.entries.iter().find(|(from, _)| *from == id).unwrap();
        assert_eq!(values(&opened, *new_id), ["newer", "start"]);
        assert!(unlock("horse-battery", &secret()).is_err());
    }

    /// The backup of a vault that is open too. What restoring gives is never saved.
    #[test]
    fn backup_becomes_a_separate_vault_beside_the_open_one() {
        let (mut world, mut vault, id, _) = with_password();
        let backup = world.export(&mut vault);
        let restored = world.restore(&backup);
        let error = refused(&restored, &mut vault, None, true);
        assert_eq!(error, Error::InvalidValue);
        let mut separate = target();
        let copied = copy(&restored, &mut separate, Some(&[id]), true);
        assert_eq!(values(&separate, copied.entries[0].1), ["start"]);
        let env = &mut Machine::at(NOW + 2000);
        let sealed = separate.save(env).unwrap();
        let key = VaultKey::from_bytes(separate.key.as_bytes()).unwrap();
        let place = (separate.id, separate.device);
        let credential = Credential::Key(&key);
        let opened = Vault::unlock(env, &sealed, place, credential, Default::default());
        assert_eq!(opened.unwrap().shared, separate.shared);
        // The open vault goes on as if nothing had happened.
        let kept = vault.save(&mut world.env).unwrap();
        assert_eq!(open(&world.env, &kept).unwrap().shared, vault.shared);
    }
}
