//! The contents that all devices share, and how two copies of them merge
//! (section 8 of the format, sections 4, 5 and 7 of merging).

use std::collections::BTreeMap;
use std::fmt;
use std::mem::take;

use crate::cbor::Value;
use crate::edit::is_secret;
use crate::{DeviceId, EntryId, Field, Seen, Stamp};

/// The field of a device that says that it was removed (section 8 of the format).
const REMOVED: u64 = 4;

/// The fields of one entry, device or other thing, by field number.
pub type Record = BTreeMap<u64, Field>;

/// Says that a device was removed. In the order of the encoded values, by which
/// two marks of one device join.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct RemovalMark {
    /// Of the newest known file of the device. 0 if there is none, and then the
    /// fingerprint is zero too.
    pub sequence: u64,
    pub short_fingerprint: [u8; 8],
    pub date_ms: u64,
}

impl RemovalMark {
    fn from_field(field: &Field) -> Option<Self> {
        let Field::Mark(Value::Array(parts)) = field else {
            return None;
        };
        let [
            Value::Uint(sequence),
            Value::Bytes(fingerprint),
            Value::Uint(date_ms),
        ] = &parts[..]
        else {
            return None;
        };
        Some(Self {
            sequence: *sequence,
            short_fingerprint: fingerprint[..].try_into().ok()?,
            date_ms: *date_ms,
        })
    }

    fn to_field(self) -> Field {
        Field::Mark(Value::Array(vec![
            Value::Uint(self.sequence),
            Value::Bytes(self.short_fingerprint.to_vec()),
            Value::Uint(self.date_ms),
        ]))
    }
}

/// One password, code or token.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// What it is for: 1 code, 2 password, 3 token. Later versions can add more.
    pub kind: u64,
    /// Covers every edit in the entry, also edits whose values were replaced
    /// since. Trash and erase lists are compared with it, so an edit that is
    /// missing here can be lost.
    pub included: Seen,
    pub fields: Record,
    /// The date and included list from when it was put in the trash. Stays after
    /// a restore.
    pub trash: Option<(u64, Seen)>,
}

impl Entry {
    /// Whether whoever put it in the trash had seen every edit in it.
    pub fn in_trash(&self) -> bool {
        let trash = self.trash.as_ref();
        trash.is_some_and(|(_, list)| list.includes(&self.included))
    }

    /// Joins two copies of an entry. The result does not depend on the order,
    /// and joining a copy again changes nothing.
    #[must_use]
    pub fn join(&self, other: &Self) -> Self {
        Self {
            kind: self.kind.max(other.kind),
            included: self.included.join(&other.included),
            fields: join_maps_by(&self.fields, &other.fields, |number, a, b| {
                if is_secret(*number) {
                    a.join_secret(b)
                } else {
                    a.join(b)
                }
            }),
            trash: match (&self.trash, &other.trash) {
                (Some((date, list)), Some((other_date, other_list))) => {
                    Some((*date.max(other_date), list.join(other_list)))
                }
                (trash, None) | (None, trash) => trash.clone(),
            },
        }
    }
}

/// Everything in a vault file except the notes and the slots.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Shared {
    pub settings: Record,
    /// By device id. Ids of different lengths have another order in the file, but
    /// a valid device id always has 8 bytes.
    pub devices: BTreeMap<Vec<u8>, Record>,
    /// One that is also in `erased` has an edit that its list there does not cover.
    pub entries: BTreeMap<EntryId, Entry>,
    /// The included list that each erased entry had.
    pub erased: BTreeMap<EntryId, Seen>,
    /// Collections that only a later version understands, by their key in the
    /// body, and in them by id. The order here is not the one in the file: ids
    /// can have any length there, and a shorter one comes first.
    pub unknown: BTreeMap<u64, BTreeMap<Vec<u8>, Record>>,
}

/// Leaves out the ids in unknown collections: a later version can use names or
/// addresses there.
impl fmt::Debug for Shared {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let unknown = self.unknown.iter();
        let unknown: BTreeMap<_, Vec<_>> = unknown
            .map(|(key, records)| (key, records.values().collect()))
            .collect();
        f.debug_struct("Shared")
            .field("settings", &self.settings)
            .field("devices", &self.devices)
            .field("entries", &self.entries)
            .field("erased", &self.erased)
            .field("unknown", &unknown)
            .finish()
    }
}

impl Shared {
    /// Joins two copies. An erased entry stays if it has an edit that nobody who
    /// erased it had seen.
    ///
    /// Which side is which makes no difference, and merging a copy again changes
    /// nothing. With three or more copies, the order can decide how much already
    /// erased content comes along with such an entry, until the devices have
    /// exchanged files.
    #[must_use]
    pub fn merge(&self, other: &Self) -> Self {
        let erased = join_maps(&self.erased, &other.erased, Seen::join);
        // Each side by itself: a copy that is erased must not bring its old values back
        // into the other one.
        let left = |side: &Self| {
            let entries = side.entries.iter();
            let left = entries.filter(|(id, entry)| !is_erased(&erased, **id, entry));
            left.map(|(id, entry)| (*id, entry.clone())).collect()
        };
        Self {
            settings: join_records(&self.settings, &other.settings),
            devices: join_collections(&self.devices, &other.devices),
            entries: join_maps(&left(self), &left(other), Entry::join),
            erased,
            unknown: join_maps(&self.unknown, &other.unknown, join_collections),
        }
    }

    /// The greatest tick of all stamps and lists, also in what only a later version
    /// understands, or 0. For raising the clock (section 2 of merging).
    pub(crate) fn greatest_tick(&self) -> u64 {
        let entries = || self.entries.values();
        let unknown = self.unknown.values().flat_map(BTreeMap::values);
        let records = [&self.settings].into_iter().chain(self.devices.values());
        let records = records
            .chain(unknown)
            .chain(entries().map(|entry| &entry.fields));
        let fields = records.flat_map(BTreeMap::values);

        let trash = entries().filter_map(|entry| entry.trash.as_ref());
        let lists = entries().map(|entry| &entry.included);
        let lists = lists
            .chain(trash.map(|(_, list)| list))
            .chain(self.erased.values());
        let ticks = fields.map(Field::greatest_tick);
        ticks
            .chain(lists.map(Seen::greatest_tick))
            .max()
            .unwrap_or(0)
    }

    /// Whether the record of this device says that it was removed.
    pub(crate) fn is_removed(&self, device: DeviceId) -> bool {
        let record = self.devices.get(&device.0[..]);
        record.is_some_and(|record| record.contains_key(&REMOVED))
    }

    /// The mark of a removed device.
    pub(crate) fn removal(&self, device: DeviceId) -> Option<RemovalMark> {
        let record = self.devices.get(&device.0[..])?;
        record.get(&REMOVED).and_then(RemovalMark::from_field)
    }

    /// The marks of all removed devices, by ascending device id.
    pub(crate) fn removals(&self) -> impl Iterator<Item = (DeviceId, RemovalMark)> {
        self.devices.iter().filter_map(|(id, record)| {
            let mark = RemovalMark::from_field(record.get(&REMOVED)?)?;
            Some((DeviceId(id[..].try_into().ok()?), mark))
        })
    }

    /// Replaces the mark of a device, in a new record if it has none. The caller
    /// joins it with the old one.
    pub(crate) fn set_removal(&mut self, device: DeviceId, mark: RemovalMark) {
        let record = self.devices.entry(device.0.to_vec()).or_default();
        record.insert(REMOVED, mark.to_field());
    }

    /// Takes the mark of a device away. Its record stays.
    pub(crate) fn clear_removal(&mut self, device: DeviceId) {
        if let Some(record) = self.devices.get_mut(&device.0[..]) {
            record.remove(&REMOVED);
        }
    }

    /// Keeps an entry that a merge has put in the trash or erased (`keep` in section 8
    /// of merging). `before` is the vault before the merge, and the stamp is new.
    pub(crate) fn keep(&mut self, id: EntryId, before: &Self, stamp: Stamp) {
        let entry = self.entries.get(&id).or_else(|| before.entries.get(&id));
        if let Some(mut entry) = entry.cloned() {
            entry.included.add(&stamp);
            self.entries.insert(id, entry);
        }
    }

    /// Gives this copy's edits after the tick `common` to the device id `new`,
    /// because another copy of the device `old` made other edits with the same
    /// stamps. This is step 1 of `split` in section 7 of merging.
    ///
    /// `new` must be a new random id: edits by it that are there already could
    /// get equal stamps, and be lost.
    pub fn reidentify(&mut self, old: DeviceId, new: DeviceId, common: u64) {
        let split = Split { old, new, common };
        split.record(&mut self.settings);
        let collections = self.unknown.values_mut().chain([&mut self.devices]);
        let records = collections.flat_map(BTreeMap::values_mut);
        records.for_each(|record| split.record(record));
        for entry in self.entries.values_mut() {
            split.list(&mut entry.included);
            split.record(&mut entry.fields);
            if let Some((_, list)) = &mut entry.trash {
                split.list(list);
            }
        }
        let erased = self.erased.values_mut();
        erased.for_each(|list| split.list(list));
    }
}

/// Whether whoever erased the entry had seen every edit in this copy of it.
pub(crate) fn is_erased(erased: &BTreeMap<EntryId, Seen>, id: EntryId, entry: &Entry) -> bool {
    let list = erased.get(&id);
    list.is_some_and(|list| list.includes(&entry.included))
}

fn join_records(a: &Record, b: &Record) -> Record {
    join_maps(a, b, Field::join)
}

fn join_collections(
    a: &BTreeMap<Vec<u8>, Record>,
    b: &BTreeMap<Vec<u8>, Record>,
) -> BTreeMap<Vec<u8>, Record> {
    join_maps(a, b, join_records)
}

/// All keys of both sides. What is on both sides is joined.
fn join_maps<K: Ord + Clone, V: Clone>(
    a: &BTreeMap<K, V>,
    b: &BTreeMap<K, V>,
    join: impl Fn(&V, &V) -> V,
) -> BTreeMap<K, V> {
    join_maps_by(a, b, |_, a, b| join(a, b))
}

fn join_maps_by<K: Ord + Clone, V: Clone>(
    a: &BTreeMap<K, V>,
    b: &BTreeMap<K, V>,
    join: impl Fn(&K, &V, &V) -> V,
) -> BTreeMap<K, V> {
    let ours = a.iter().map(|(key, value)| {
        let theirs = b.get(key);
        let value = theirs.map_or_else(|| value.clone(), |theirs| join(key, value, theirs));
        (key.clone(), value)
    });
    let theirs = b.iter().filter(|(key, _)| !a.contains_key(key));
    ours.chain(theirs.map(|(key, value)| (key.clone(), value.clone())))
        .collect()
}

/// Moves the edits of the device `old` after the tick `common` to the id `new`.
/// A list covers a stamp afterwards exactly if it did before.
struct Split {
    old: DeviceId,
    new: DeviceId,
    common: u64,
}

impl Split {
    fn stamp(&self, stamp: &mut Stamp) {
        if stamp.device == self.old && stamp.tick > self.common {
            stamp.device = self.new;
        }
    }

    fn list(&self, list: &mut Seen) {
        let tick = list.0.get(&self.old).copied();
        let Some(tick) = tick.filter(|tick| *tick > self.common) else {
            return;
        };
        list.0.remove(&self.old);
        if self.common > 0 {
            list.0.insert(self.old, self.common);
        }
        list.add(&Stamp {
            tick,
            device: self.new,
        });
    }

    fn record(&self, record: &mut Record) {
        record.values_mut().for_each(|field| self.field(field));
    }

    fn field(&self, field: &mut Field) {
        match field {
            Field::Single(stamp, _) => self.stamp(stamp),
            Field::History(history) => {
                self.list(&mut history.cleared);
                // The new id can change the order of versions with equal ticks.
                let versions = take(&mut history.versions).into_iter();
                history.versions = versions
                    .map(|(mut stamp, mut version)| {
                        self.stamp(&mut stamp);
                        self.list(&mut version.seen);
                        (stamp, version)
                    })
                    .collect();
            }
            Field::Mark(_) => {}
            Field::Items(items) => {
                let stamps = items.values_mut().map(|(stamp, _)| stamp);
                stamps.for_each(|stamp| self.stamp(stamp));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::{Entry, Record, RemovalMark, Shared};
    use crate::cbor::Value;
    use crate::testing::{A, B, C, N, at, seen};
    use crate::{EntryId, Field, History, ItemKey, Seen, Stamp};
    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    // Fields of an entry.
    const NAME: u64 = 1;
    const ACCOUNT: u64 = 2;
    const PASSWORD: u64 = 7;
    const WEBSITES: u64 = 10;

    /// The entry in the examples of the spec, and another one.
    const E: EntryId = EntryId([0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15]);
    const F: EntryId = EntryId([15; 16]);

    fn text(text: &str) -> Value {
        Value::Text(text.into())
    }

    fn single(stamp: Stamp, value: &str) -> Field {
        Field::Single(stamp, text(value))
    }

    fn item(key: Value, stamp: Stamp, value: Value) -> Field {
        Field::Items([(ItemKey(key), (stamp, value))].into())
    }

    // The edits of section 6 of merging, as far as these tests need them.
    impl Entry {
        fn new(stamp: Stamp, name: &str) -> Self {
            Self {
                kind: 2,
                included: seen(&[stamp]),
                fields: [(NAME, single(stamp, name))].into(),
                trash: None,
            }
        }

        fn set(mut self, field: u64, stamp: Stamp, value: &str) -> Self {
            self.fields.insert(field, single(stamp, value));
            self.included.add(&stamp);
            self
        }

        fn write_password(mut self, stamp: Stamp, value: &str) -> Self {
            let mut history = self.password();
            history.write(stamp, text(value)).unwrap();
            self.fields.insert(PASSWORD, Field::History(history));
            self.included.add(&stamp);
            self
        }

        fn clear_passwords(mut self, stamp: Stamp) -> Self {
            let mut history = self.password();
            assert!(history.clear());
            self.fields.insert(PASSWORD, Field::History(history));
            self.included.add(&stamp);
            self
        }

        fn password(&self) -> History {
            match self.fields.get(&PASSWORD) {
                None => History::default(),
                Some(Field::History(history)) => history.clone(),
                Some(_) => panic!("another kind"),
            }
        }

        fn passwords(&self) -> Vec<(Stamp, Value)> {
            let versions = self.password().versions;
            let version =
                |(stamp, version): (&Stamp, &crate::Version)| (*stamp, version.value.clone());
            versions.iter().map(version).collect()
        }

        fn put_in_trash(mut self, date: u64) -> Self {
            let (old_date, old) = self.trash.take().unwrap_or_default();
            self.trash = Some((date.max(old_date), old.join(&self.included)));
            self
        }

        fn restore(mut self, stamp: Stamp) -> Self {
            assert!(self.in_trash());
            self.included.add(&stamp);
            self
        }
    }

    fn vault(entries: &[(EntryId, Entry)]) -> Shared {
        Shared {
            entries: entries.iter().cloned().collect(),
            ..Shared::default()
        }
    }

    fn erased(lists: &[(EntryId, Seen)]) -> Shared {
        Shared {
            erased: lists.iter().cloned().collect(),
            ..Shared::default()
        }
    }

    /// The merge, which must be the same both ways and when done again.
    fn merged(a: &Shared, b: &Shared) -> Shared {
        let merged = a.merge(b);
        assert_eq!(b.merge(a), merged, "the other way");
        assert_eq!(merged.merge(a), merged, "again with one side");
        assert_eq!(merged.merge(b), merged, "again with the other");
        assert_eq!(merged.merge(&merged), merged, "with itself");
        merged
    }

    /// The first example in section 5 of merging.
    #[test]
    fn unseen_edit_brings_entry_back_from_trash() {
        let start = Entry::new(at(A, 5), "Mail");
        assert!(!start.in_trash());
        let on_b = start.clone().put_in_trash(1000);
        assert_eq!(on_b.trash, Some((1000, seen(&[at(A, 5)]))));
        assert!(on_b.in_trash());

        // Without another edit it stays in the trash.
        let still = merged(&vault(&[(E, start.clone())]), &vault(&[(E, on_b.clone())]));
        assert_eq!(still, vault(&[(E, on_b.clone())]));

        let on_a = start.set(NAME, at(A, 8), "Post");
        let both = merged(&vault(&[(E, on_a)]), &vault(&[(E, on_b)]));
        let entry = &both.entries[&E];
        assert_eq!(entry.included, seen(&[at(A, 8)]));
        assert_eq!(entry.trash, Some((1000, seen(&[at(A, 5)]))));
        assert!(!entry.in_trash());
        assert_eq!(entry.fields[&NAME], single(at(A, 8), "Post"));

        let again = entry.clone().put_in_trash(1500);
        assert_eq!(again.trash, Some((1500, seen(&[at(A, 8)]))));
        assert!(again.in_trash());
    }

    /// B's newer name hides A's, but B put the entry in the trash without having
    /// seen that A still used it.
    #[test]
    fn replaced_unseen_edit_still_brings_entry_back() {
        let start = Entry::new(at(A, 5), "Mail");
        let on_a = start.clone().set(NAME, at(A, 47), "from A");
        let on_b = start.set(NAME, at(B, 63), "from B").put_in_trash(1000);
        let both = merged(&vault(&[(E, on_a)]), &vault(&[(E, on_b)]));
        let entry = &both.entries[&E];
        assert_eq!(entry.fields[&NAME], single(at(B, 63), "from B"));
        assert_eq!(entry.included, seen(&[at(A, 47), at(B, 63)]));
        assert!(!entry.in_trash());
    }

    /// Restoring writes no values, so it cannot win over the edits of others.
    #[test]
    fn restore_keeps_other_devices_newer_name() {
        let start = Entry::new(at(A, 5), "Mail");
        let on_c = start.clone().set(NAME, at(C, 7), "Post");
        let on_b = start.put_in_trash(1000).restore(at(B, 9));
        assert!(!on_b.in_trash());
        assert_eq!(on_b.included, seen(&[at(A, 5), at(B, 9)]));

        let both = merged(&vault(&[(E, on_b)]), &vault(&[(E, on_c)]));
        let entry = &both.entries[&E];
        assert_eq!(entry.fields[&NAME], single(at(C, 7), "Post"));
        assert_eq!(entry.trash, Some((1000, seen(&[at(A, 5)]))));
        assert!(!entry.in_trash());
    }

    #[test]
    fn restored_entry_stays_visible_when_the_old_trash_comes_in_again() {
        let trashed = Entry::new(at(A, 5), "Mail").put_in_trash(1000);
        let restored = vault(&[(E, trashed.clone().restore(at(B, 9)))]);
        assert_eq!(merged(&restored, &vault(&[(E, trashed)])), restored);
    }

    #[test]
    fn retrash_uses_later_date() {
        let first = Entry::new(at(A, 5), "Mail").put_in_trash(2000);
        let again = first.clone().restore(at(B, 9)).put_in_trash(1500);
        let on_c = first.clone().set(NAME, at(C, 7), "Post").put_in_trash(3000);
        let all = [at(A, 5), at(B, 9), at(C, 7)];
        for (other, date, list) in [(&first, 2000, &all[..2]), (&on_c, 3000, &all[..])] {
            let both = merged(&vault(&[(E, again.clone())]), &vault(&[(E, other.clone())]));
            let entry = &both.entries[&E];
            assert_eq!(entry.trash, Some((date, seen(list))));
            assert!(entry.in_trash());
        }
    }

    #[test]
    fn erase_wins_over_seen_edits() {
        let old = Entry::new(at(A, 5), "Mail");
        let known = old.clone().set(NAME, at(A, 8), "Post");
        let gone = erased(&[(E, known.included.clone())]);
        let trashed = known.clone().put_in_trash(1000);
        for copy in [old, known, trashed] {
            assert_eq!(merged(&vault(&[(E, copy)]), &gone), gone);
        }
    }

    #[test]
    fn erased_lists_join() {
        let other = EntryId([9; 16]);
        let both = merged(
            &erased(&[(E, seen(&[at(A, 5), at(B, 3)]))]),
            &erased(&[(E, seen(&[at(A, 4), at(C, 2)])), (other, seen(&[]))]),
        );
        let joined = seen(&[at(A, 5), at(B, 3), at(C, 2)]);
        assert_eq!(both, erased(&[(E, joined), (other, seen(&[]))]));
    }

    /// The second example in section 5 of merging.
    #[test]
    fn unseen_edit_brings_erased_entry_back() {
        let start = Entry::new(at(A, 5), "Mail");
        let on_b = erased(&[(E, start.included.clone())]);
        let renamed = start.clone().set(NAME, at(A, 8), "Post");
        assert_eq!(renamed.included, seen(&[at(A, 8)]));

        let mut on_b = merged(&vault(&[(E, renamed.clone())]), &on_b);
        assert_eq!(on_b.entries, [(E, renamed.clone())].into());
        assert_eq!(on_b.erased, [(E, seen(&[at(A, 5)]))].into());

        // B erases it again.
        let entry = on_b.entries.get_mut(&E).unwrap();
        *entry = entry.clone().put_in_trash(1000);
        on_b.erase(E).unwrap();
        assert_eq!(on_b.erased, [(E, seen(&[at(A, 8)]))].into());
        let edited = start.clone().set(ACCOUNT, at(C, 9), "me");
        assert_eq!(edited.included, seen(&[at(A, 5), at(C, 9)]));
        let with_c = merged(&on_b, &vault(&[(E, edited.clone())]));
        assert_eq!(with_c.entries, [(E, edited)].into());
        assert_eq!(with_c.erased, on_b.erased);

        let old = start.set(NAME, at(A, 7), "older");
        assert_eq!(merged(&on_b, &vault(&[(E, old.clone())])), on_b);
        assert_eq!(merged(&with_c, &vault(&[(E, old)])), with_c);
    }

    /// What two devices had seen together is seen, also if neither had seen all of it.
    #[test]
    fn erased_lists_count_together() {
        let start = Entry::new(at(A, 5), "Mail");
        let both = start
            .set(NAME, at(B, 6), "Post")
            .set(ACCOUNT, at(C, 7), "me");
        let one = erased(&[(E, seen(&[at(A, 5), at(B, 6)]))]);
        let other = erased(&[(E, seen(&[at(A, 5), at(C, 7)]))]);
        let back = merged(&vault(&[(E, both.clone())]), &one);
        assert_eq!(back.entries, [(E, both)].into());
        assert_eq!(merged(&back, &other).entries, [].into());
    }

    #[test]
    fn entry_that_comes_back_is_whole() {
        let mut entry = Entry::new(at(A, 5), "Mail")
            .put_in_trash(1000)
            .restore(at(B, 6))
            .write_password(at(B, 7), "one")
            .write_password(at(B, 8), "two");
        entry.kind = 3;
        for entry in [entry.clone(), entry.put_in_trash(2000)] {
            let gone = erased(&[(E, seen(&[at(A, 5), at(B, 7)]))]);
            let back = merged(&vault(&[(E, entry.clone())]), &gone);
            assert_eq!(back.entries, [(E, entry)].into());
        }
    }

    #[test]
    fn two_unseen_edits_bring_one_entry_back() {
        let start = Entry::new(at(A, 5), "Mail");
        let gone = erased(&[(E, start.included.clone())]);
        let on_a = vault(&[(E, start.clone().set(NAME, at(A, 8), "Post"))]);
        let on_c = vault(&[(E, start.set(ACCOUNT, at(C, 9), "me"))]);

        let both = merged(&merged(&on_a, &gone), &merged(&on_c, &gone));
        let copy = Entry::new(at(A, 8), "Post").set(ACCOUNT, at(C, 9), "me");
        assert_eq!(both.entries, [(E, copy)].into());
        // Also if only one of them had to.
        assert_eq!(merged(&merged(&on_a, &gone), &on_c), both);
        assert_eq!(merged(&merged(&on_a, &on_c), &gone), both);
    }

    /// The copy with the account is erased. The one with an unseen edit must not take the
    /// account along.
    #[test]
    fn erased_copy_brings_nothing_into_the_other_one() {
        let start = Entry::new(at(A, 5), "Mail");
        let covered = start.clone().set(ACCOUNT, at(B, 6), "erased");
        let gone = erased(&[(E, covered.included.clone())]);
        let unseen = start.set(WEBSITES, at(C, 9), "unseen");
        let expected = Shared {
            entries: [(E, unseen.clone())].into(),
            ..gone.clone()
        };
        assert_eq!(merged(&gone, &vault(&[(E, unseen)])), expected);
        assert_eq!(merged(&expected, &vault(&[(E, covered)])), expected);
    }

    /// B erased the entry, and C has an unseen edit with the old password still
    /// in it. The stamp of the clearing is what brings A's copy along.
    #[test]
    fn cleared_password_stays_cleared_if_the_entry_comes_back() {
        let start = Entry::new(at(A, 1), "Mail")
            .write_password(at(A, 2), "old")
            .write_password(at(A, 3), "new");
        let gone = erased(&[(E, start.included.clone())]);
        let on_a = vault(&[(E, start.clone().clear_passwords(at(A, 4)))]);
        let on_c = vault(&[(E, start.set(ACCOUNT, at(C, 5), "me"))]);

        let (a_first, c_first) = (merged(&on_a, &gone), merged(&on_c, &gone));
        assert_eq!(c_first.entries[&E].passwords().len(), 2);
        let both = merged(&a_first, &c_first);
        assert_eq!(merged(&a_first, &on_c), both);
        assert_eq!(merged(&c_first, &on_a), both);
        assert_eq!(both.entries.len(), 1);
        let entry = &both.entries[&E];
        assert_eq!(entry.passwords(), [(at(A, 3), text("new"))]);
        assert_eq!(entry.password().cleared, seen(&[at(A, 2)]));
        assert_eq!(entry.included, seen(&[at(A, 4), at(C, 5)]));
    }

    /// The exception in section 5 of merging. X erased the newer name, and Z has
    /// an edit that X had not seen.
    #[test]
    fn erased_content_can_come_along_until_files_are_exchanged() {
        let start = Entry::new(at(A, 5), "Mail");
        let newer = start.clone().set(NAME, at(A, 8), "Post");
        let x = erased(&[(E, newer.included.clone())]);
        let y = vault(&[(E, newer)]);
        let z = vault(&[(E, start.write_password(at(B, 6), "unseen"))]);

        let without = merged(&merged(&x, &y), &z);
        let with = merged(&merged(&y, &z), &x);
        let name = |vault: &Shared| vault.entries[&E].fields[&NAME].clone();
        assert_eq!(name(&without), single(at(A, 5), "Mail"));
        assert_eq!(name(&with), single(at(A, 8), "Post"));
        for vault in [&without, &with] {
            let passwords = vault.entries[&E].passwords();
            assert_eq!(passwords, [(at(B, 6), text("unseen"))]);
        }
        assert_eq!(merged(&without, &with), with);
    }

    #[test]
    fn settings_and_devices_join_field_by_field() {
        let ours = Shared {
            settings: [(1, single(at(A, 5), "Home")), (2, single(at(A, 1), "a"))].into(),
            devices: [
                (vec![1], [(1, single(at(A, 9), "Laptop"))].into()),
                (vec![2], Record::new()),
            ]
            .into(),
            ..Shared::default()
        };
        let theirs = Shared {
            settings: [(1, single(at(B, 7), "Ours")), (3, single(at(B, 1), "b"))].into(),
            devices: [
                (
                    vec![1],
                    [(1, single(at(B, 3), "PC")), (4, Field::Mark(text("m")))].into(),
                ),
                (vec![3], [(1, single(at(B, 4), "Phone"))].into()),
            ]
            .into(),
            ..Shared::default()
        };
        let both = merged(&ours, &theirs);
        let settings = [
            (1, single(at(B, 7), "Ours")),
            (2, single(at(A, 1), "a")),
            (3, single(at(B, 1), "b")),
        ];
        assert_eq!(both.settings, settings.into());
        let devices = [
            (
                vec![1],
                [(1, single(at(A, 9), "Laptop")), (4, Field::Mark(text("m")))].into(),
            ),
            (vec![2], Record::new()),
            (vec![3], [(1, single(at(B, 4), "Phone"))].into()),
        ];
        assert_eq!(both.devices, devices.into());
    }

    /// What a later version wrote.
    #[test]
    fn unknown_fields_entry_types_and_collections_survive_merge_trash_and_erase() {
        let mut history = History::default();
        history.write(at(C, 21), text("a")).unwrap();
        history.write(at(C, 22), text("b")).unwrap();
        let unknown: Record = [
            (90, single(at(C, 20), "x")),
            (91, Field::History(history)),
            (92, Field::Mark(Value::Uint(7))),
            (93, item(text("key"), at(C, 23), Value::Null)),
        ]
        .into();

        let start = Entry::new(at(A, 5), "Mail");
        let mut later = start.clone();
        later.kind = 9;
        later.fields.extend(unknown.clone());
        later.included.add(&at(C, 23));
        let with_unknown = |entries: &[(EntryId, Entry)]| Shared {
            unknown: [
                (16, [(vec![1, 2, 3], unknown.clone())].into()),
                (40, BTreeMap::new()),
            ]
            .into(),
            ..vault(entries)
        };
        let on_c = with_unknown(&[(E, later.clone())]);

        // Merged with a copy that has none of it, then with the trash.
        let renamed = start.clone().set(NAME, at(B, 30), "Post");
        let both = merged(&on_c, &vault(&[(E, renamed)]));
        let entry = &both.entries[&E];
        assert_eq!(entry.kind, 9);
        assert_eq!(entry.fields.len(), 5);
        unknown
            .iter()
            .for_each(|(number, field)| assert_eq!(entry.fields[number], *field));
        assert_eq!(both.unknown, on_c.unknown);
        let trashed = vault(&[(E, entry.clone().put_in_trash(1000))]);
        assert!(merged(&trashed, &on_c).entries[&E].in_trash());
        assert_eq!(merged(&trashed, &on_c).entries[&E].fields, entry.fields);

        // The erasing device had not seen the unknown fields.
        let back = merged(&on_c, &erased(&[(E, start.included)]));
        assert_eq!(back.entries, [(E, later)].into());
        assert_eq!(back.unknown, on_c.unknown);

        // Collections join like the known ones.
        let record = |stamp, value| Record::from([(1, single(stamp, value))]);
        let collection = |records: &[(Vec<u8>, Record)]| Shared {
            unknown: [(16, records.iter().cloned().collect())].into(),
            ..Shared::default()
        };
        let both = merged(
            &collection(&[(vec![1], record(at(A, 5), "old")), (vec![], Record::new())]),
            &collection(&[
                (vec![1], record(at(B, 7), "new")),
                (vec![2; 40], Record::new()),
            ]),
        );
        let expected = collection(&[
            (vec![], Record::new()),
            (vec![1], record(at(B, 7), "new")),
            (vec![2; 40], Record::new()),
        ]);
        assert_eq!(both, expected);
    }

    #[test]
    fn higher_entry_type_wins() {
        let password = Entry::new(at(A, 5), "Mail");
        let token = Entry {
            kind: 3,
            ..password.clone()
        };
        assert_eq!(password.join(&token), token);
        assert_eq!(token.join(&password), token);
    }

    #[test]
    fn entry_without_a_trash_list_is_visible() {
        let mut entry = Entry {
            kind: 1,
            included: Seen::default(),
            fields: Record::new(),
            trash: None,
        };
        assert!(!entry.in_trash());
        entry.trash = Some((0, Seen::default()));
        assert!(entry.in_trash());
    }

    /// Covering is enough: the lists need not be equal.
    #[test]
    fn trash_list_can_be_ahead_of_the_entry() {
        let mut entry = Entry::new(at(A, 5), "Mail");
        entry.trash = Some((1000, seen(&[at(A, 6), at(B, 1)])));
        assert!(entry.in_trash());
    }

    /// The original and its clone both know the upload with last tick 60. B saw
    /// only the edit of the original.
    #[test]
    fn clone_edit_survives_trash_by_third_device() {
        let start = Entry::new(at(A, 50), "Mail");
        let on_clone = start.clone().write_password(at(A, 100), "from the clone");
        let trashed = start.set(NAME, at(A, 200), "Post").put_in_trash(300);
        let on_b = vault(&[(E, trashed)]);

        let mut on_clone = vault(&[(E, on_clone)]);
        assert!(merged(&on_clone, &on_b).entries[&E].in_trash());

        on_clone.reidentify(A, N, 60);
        let both = merged(&on_clone, &on_b);
        let entry = &both.entries[&E];
        assert!(!entry.in_trash());
        assert_eq!(entry.fields[&NAME], single(at(A, 200), "Post"));
        assert_eq!(entry.passwords(), [(at(N, 100), text("from the clone"))]);
        assert_eq!(entry.included, seen(&[at(A, 200), at(N, 100)]));
    }

    /// Both tables of the example in section 7 of merging, and the merge after
    /// them.
    #[test]
    fn worked_example_of_a_split() {
        // The password by B:70 was cleared before.
        let mut history = History {
            cleared: seen(&[at(B, 70)]),
            ..History::default()
        };
        history.write(at(A, 90), text("x")).unwrap();
        let known = Entry {
            kind: 2,
            included: seen(&[at(A, 90), at(B, 70)]),
            fields: [
                (NAME, single(at(A, 60), "Mail")),
                (PASSWORD, Field::History(history)),
            ]
            .into(),
            trash: None,
        };
        let before = Shared {
            entries: [(E, known.clone().write_password(at(A, 120), "y"))].into(),
            erased: [(F, seen(&[at(A, 110)]))].into(),
            ..Shared::default()
        };
        let entry = &before.entries[&E];
        assert_eq!(entry.included, seen(&[at(A, 120), at(B, 70)]));
        let y_seen = seen(&[at(A, 90), at(B, 70)]);
        assert_eq!(entry.password().versions[&at(A, 120)].seen, y_seen);

        let mut after = before.clone();
        after.reidentify(A, N, 100);
        let entry = &after.entries[&E];
        assert_eq!(entry.fields[&NAME], single(at(A, 60), "Mail"));
        assert_eq!(
            entry.passwords(),
            [(at(A, 90), text("x")), (at(N, 120), text("y"))]
        );
        assert_eq!(entry.password().versions[&at(N, 120)].seen, y_seen);
        assert_eq!(entry.included, seen(&[at(A, 100), at(B, 70), at(N, 120)]));
        let list = seen(&[at(A, 100), at(N, 110)]);
        assert_eq!(after.erased, [(F, list)].into());

        let on_b = known
            .set(NAME, at(A, 200), "Post")
            .set(ACCOUNT, at(B, 210), "me")
            .put_in_trash(1000);
        assert_eq!(on_b.included, seen(&[at(A, 200), at(B, 210)]));
        let on_b = vault(&[(E, on_b)]);
        let both = merged(&after, &on_b);
        let entry = &both.entries[&E];
        let all = seen(&[at(A, 200), at(B, 210), at(N, 120)]);
        assert_eq!(entry.included, all);
        assert!(!entry.in_trash());
        assert_eq!(entry.fields[&NAME], single(at(A, 200), "Post"));
        let password = entry.password();
        let (stamp, version) = password.current().unwrap();
        assert_eq!((*stamp, &version.value), (at(N, 120), &text("y")));
        assert!(!password.conflict());

        // Without the split.
        assert!(merged(&before, &on_b).entries[&E].in_trash());
    }

    /// B erased the entry after an edit of a copy of A, but never saw the edit of A.
    #[test]
    fn split_keeps_an_unseen_edit_from_an_erasure() {
        let known = Entry::new(at(A, 10), "Mail");
        let before = vault(&[(E, known.clone().write_password(at(A, 11), "x"))]);
        assert_eq!(before.entries[&E].included, seen(&[at(A, 11)]));
        // B has seen the edit of the copy, and erased the entry.
        let mut on_b = vault(&[(E, known.set(NAME, at(A, 12), "Post").put_in_trash(1000))]);
        on_b.erase(E).unwrap();
        assert_eq!(on_b.erased, [(E, seen(&[at(A, 12)]))].into());

        let mut after = before.clone();
        after.reidentify(A, N, 10);
        let entry = &after.entries[&E];
        assert_eq!(entry.passwords(), [(at(N, 11), text("x"))]);
        assert_eq!(entry.included, seen(&[at(A, 10), at(N, 11)]));
        let both = merged(&after, &on_b);
        assert_eq!(both.entries.keys().collect::<Vec<_>>(), [&E]);
        assert_eq!(both.entries[&E], *entry);
        // With the old stamp it is gone.
        assert!(merged(&before, &on_b).entries.is_empty());
    }

    /// Every place that has stamps or lists, with ticks around `common`.
    #[test]
    fn reidentify_changes_every_stamp_and_list_and_nothing_else() {
        let list = |device, tick| match device {
            A => seen(&[at(A, tick), at(B, 9)]),
            _ => seen(&[at(A, 7), at(B, 9), at(device, tick)]),
        };
        // The same contents by the old id, and by the new one after `common`.
        let record = |new| {
            let version = |tick, value| crate::Version {
                value: Value::Uint(value),
                seen: list(new, tick),
            };
            let history = History {
                cleared: seen(&[at(A, 5)]),
                versions: [
                    (at(A, 7), version(20, 1)),
                    (at(new, 8), version(21, 2)),
                    (at(B, 8), version(22, 3)),
                ]
                .into(),
            };
            let cleared = History {
                cleared: list(new, 20),
                versions: [(at(new, 25), version(24, 4))].into(),
            };
            let old_id = || Value::Bytes(A.0.to_vec());
            Record::from([
                (1, single(at(new, 8), "after")),
                (2, single(at(A, 7), "common")),
                (3, single(at(B, 8), "of another device")),
                (4, Field::Mark(Value::Array(vec![old_id(), Value::Uint(8)]))),
                (5, Field::History(history)),
                (
                    6,
                    Field::Items(
                        [
                            (ItemKey(old_id()), (at(new, 9), old_id())),
                            (ItemKey(text("b")), (at(A, 6), Value::Null)),
                        ]
                        .into(),
                    ),
                ),
                (8, Field::History(cleared)),
                (99, single(at(new, 29), "unknown")),
            ])
        };
        let shared = |new| Shared {
            settings: record(new),
            devices: [(A.0.to_vec(), record(new)), (B.0.to_vec(), Record::new())].into(),
            entries: [(
                E,
                Entry {
                    kind: 2,
                    included: list(new, 30),
                    fields: record(new),
                    trash: Some((8, list(new, 31))),
                },
            )]
            .into(),
            erased: [
                (F, list(new, 32)),
                (EntryId([1; 16]), seen(&[at(A, 7)])),
                (EntryId([0; 16]), seen(&[at(B, 32)])),
            ]
            .into(),
            unknown: [(16, [(A.0.to_vec(), record(new))].into())].into(),
        };
        // The new id sorts after B, and the old one before it: the versions with
        // tick 8 change places.
        let mut changed = shared(A);
        changed.reidentify(A, N, 7);
        assert_eq!(changed, shared(N));
        // Another split has nothing left to change.
        changed.reidentify(A, C, 7);
        assert_eq!(changed, shared(N));
    }

    #[test]
    fn reidentify_without_common_uploads_leaves_the_old_id_out() {
        let mut shared = vault(&[(E, Entry::new(at(A, 1), "Mail"))]);
        shared.erased = [(F, seen(&[at(A, 1), at(B, 2)]))].into();
        shared.reidentify(A, N, 0);
        let mut expected = vault(&[(E, Entry::new(at(N, 1), "Mail"))]);
        expected.erased = [(F, seen(&[at(N, 1), at(B, 2)]))].into();
        assert_eq!(shared, expected);
    }

    #[test]
    fn debug_shows_no_contents() {
        let secret = || text("secret");
        let entry = Entry::new(at(A, 5), "secret").write_password(at(A, 6), "secret");
        let record = Record::from([
            (1, item(secret(), at(A, 5), secret())),
            (2, Field::Mark(secret())),
        ]);
        let shared = Shared {
            settings: record.clone(),
            devices: [(vec![7; 8], record.clone())].into(),
            unknown: [(16, [(b"secret".to_vec(), record)].into())].into(),
            ..vault(&[(E, entry.clone())])
        };
        for debug in [format!("{entry:?}"), format!("{shared:?}")] {
            assert!(debug.contains("Text"), "{debug}");
            assert!(!debug.contains("secret"), "{debug}");
            // Nor as a list of bytes.
            assert!(!debug.contains("115"), "{debug}");
        }
        let debug = format!("{shared:?}");
        for part in ["settings", "devices", "entries", "erased", "unknown", "16"] {
            assert!(debug.contains(part), "{part}: {debug}");
        }
    }

    /// Two marks of one device join as fields do: by their encoded bytes.
    #[test]
    fn removal_marks_are_in_the_order_of_their_encoding() {
        let numbers = [0, 1, 23, 24, 255, 256, 65_536, 1 << 32, u64::MAX];
        let prints = [[0; 8], [1, 0, 0, 0, 0, 0, 0, 0], [0, 0, 0, 0, 0, 0, 0, 2]];
        let marks = numbers.iter().flat_map(|sequence| {
            let dates = numbers.iter();
            dates.flat_map(move |date_ms| {
                prints.map(|short_fingerprint| RemovalMark {
                    sequence: *sequence,
                    short_fingerprint,
                    date_ms: *date_ms,
                })
            })
        });
        let marks: Vec<_> = marks.collect();
        for a in &marks {
            assert_eq!(RemovalMark::from_field(&a.to_field()), Some(*a));
            for b in &marks {
                assert_eq!(a.to_field().join(&b.to_field()), a.max(b).to_field());
            }
        }
    }
}
