//! The four kinds of fields (section 8 of the format) and how they join
//! (sections 3 and 6 of merging). What a field means is not known here, so
//! fields that only a later version understands join in the same way.

use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::mem::{replace, take};

use crate::cbor::{Value, compare, items};
use crate::limits::MAX_TICK;
use crate::{DeviceId, Error, Seen, Stamp};

// Kinds of fields, the first number in each.
const SINGLE: u64 = 0;
const HISTORY: u64 = 1;
const MARK: u64 = 2;
const ITEMS: u64 = 3;

/// How many replaced versions [`History::write`] keeps.
pub(crate) const REPLACED_VERSIONS: usize = 10;

/// One field of a record. The values clear themselves when dropped, and `Debug`
/// prints only their shape.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Field {
    /// One value, the newest wins.
    Single(Stamp, Value),
    /// Keeps older and conflicting versions.
    History(History),
    /// Permanent, once set.
    Mark(Value),
    /// A set, where each item is like a single. `Null` means removed.
    Items(BTreeMap<ItemKey, (Stamp, Value)>),
}

/// The key of an item. Ordered, and equal, by its encoded bytes.
#[derive(Clone, Debug)]
pub struct ItemKey(pub Value);

impl Ord for ItemKey {
    fn cmp(&self, other: &Self) -> Ordering {
        compare(&self.0, &other.0)
    }
}

impl PartialOrd for ItemKey {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl PartialEq for ItemKey {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}

impl Eq for ItemKey {}

impl Field {
    /// Joins two fields with the same number in the same record. The result does
    /// not depend on the order, and joining a field again changes nothing.
    ///
    /// Joining cannot fail: "greater value" means greater encoded bytes, but
    /// [`compare`] finds it without encoding, also for values that `encode`
    /// refuses.
    #[must_use]
    pub fn join(&self, other: &Self) -> Self {
        self.join_as(other, false)
    }

    /// The same for a secret of an entry: of two versions with one stamp, a sealed value (bytes)
    /// stays, and never the plain one (section 3 of the lock).
    #[must_use]
    pub(crate) fn join_secret(&self, other: &Self) -> Self {
        self.join_as(other, true)
    }

    fn join_as(&self, other: &Self, is_secret: bool) -> Self {
        match (self, other) {
            (Self::Single(stamp, value), Self::Single(other_stamp, other_value)) => {
                let (stamp, value) = newer((stamp, value), (other_stamp, other_value));
                Self::Single(*stamp, value.clone())
            }
            (Self::History(a), Self::History(b)) => Self::History(a.join(b, is_secret)),
            (Self::Mark(a), Self::Mark(b)) => {
                Self::Mark(if compare(a, b).is_lt() { b } else { a }.clone())
            }
            (Self::Items(a), Self::Items(b)) => {
                let mut joined = BTreeMap::new();
                for (key, (stamp, value)) in a.iter().chain(b) {
                    let item = (stamp, value);
                    joined
                        .entry(key)
                        .and_modify(|held| *held = newer(*held, item))
                        .or_insert(item);
                }
                // Copies only the values that stay.
                let copy = |(key, (stamp, value)): (&ItemKey, (&Stamp, &Value))| {
                    (key.clone(), (*stamp, value.clone()))
                };
                Self::Items(joined.into_iter().map(copy).collect())
            }
            // Only unknown fields can have two kinds.
            _ if self.kind() < other.kind() => other.clone(),
            _ => self.clone(),
        }
    }

    fn kind(&self) -> u64 {
        match self {
            Self::Single(..) => SINGLE,
            Self::History(_) => HISTORY,
            Self::Mark(_) => MARK,
            Self::Items(_) => ITEMS,
        }
    }

    /// Reads a field, with all checks of section 8 of the format that need no
    /// table of known fields. Any failure gives `InvalidContents`, also an
    /// unknown kind: where the format leaves those out instead, ask
    /// [`Field::is_unknown_kind`] first.
    pub fn from_value(value: Value) -> Result<Self, Error> {
        let mut parts = value.into_array().ok_or(Error::InvalidContents)?;
        match &mut parts[..] {
            [Value::Uint(SINGLE), stamp, value] => {
                Ok(Self::Single(Stamp::from_value(take(stamp))?, take(value)))
            }
            [Value::Uint(HISTORY), cleared, versions] => {
                History::from_values(take(cleared), take(versions)).map(Self::History)
            }
            [Value::Uint(MARK), value] => Ok(Self::Mark(take(value))),
            [Value::Uint(ITEMS), list] => {
                let mut map = BTreeMap::new();
                for item in take(list).into_array().ok_or(Error::InvalidContents)? {
                    let [key, stamp, value] = items(item)?;
                    let item = (Stamp::from_value(stamp)?, value);
                    insert_last(&mut map, ItemKey(key), item)?;
                }
                Ok(Self::Items(map))
            }
            _ => Err(Error::InvalidContents),
        }
    }

    /// Whether [`Field::from_value`] would accept this field when it is written:
    /// every tick is in range, and no version is cleared. Does not look into
    /// values and keys.
    pub(crate) fn is_valid(&self) -> bool {
        self.stamps().all(Stamp::is_valid)
            && match self {
                Self::History(History { cleared, versions }) => {
                    let mut versions = versions.iter();
                    cleared.is_valid()
                        && versions.all(|(stamp, version)| {
                            !cleared.covers(stamp) && version.seen.is_valid()
                        })
                }
                _ => true,
            }
    }

    /// Every stamp in the field: of a single, a version or an item. Seen and cleared
    /// lists do not count.
    pub(crate) fn stamps(&self) -> impl Iterator<Item = &Stamp> {
        let (single, versions, items) = match self {
            Self::Single(stamp, _) => (Some(stamp), None, None),
            Self::History(history) => (None, Some(history.versions.keys()), None),
            Self::Mark(_) => (None, None, None),
            Self::Items(items) => (None, None, Some(items.values())),
        };
        let items = items.into_iter().flatten().map(|(stamp, _)| stamp);
        let versions = versions.into_iter().flatten();
        single.into_iter().chain(versions).chain(items)
    }

    /// The greatest tick in it, also in seen and cleared lists, or 0. Those in
    /// values and keys do not count.
    pub(crate) fn greatest_tick(&self) -> u64 {
        match self {
            Self::Single(stamp, _) => stamp.tick,
            Self::History(History { cleared, versions }) => {
                let versions = versions.iter();
                versions
                    .map(|(stamp, version)| stamp.tick.max(version.seen.greatest_tick()))
                    .fold(cleared.greatest_tick(), u64::max)
            }
            Self::Mark(_) => 0,
            Self::Items(items) => {
                let ticks = items.values().map(|(stamp, _)| stamp.tick);
                ticks.max().unwrap_or(0)
            }
        }
    }

    /// Whether this is a field of a kind that only a later version knows, 4 or
    /// more.
    pub fn is_unknown_kind(value: &Value) -> bool {
        let Value::Array(parts) = value else {
            return false;
        };
        matches!(parts.first(), Some(Value::Uint(kind)) if *kind > ITEMS)
    }

    /// The field in the form and order of the format, with a copy of every
    /// value.
    pub fn to_value(&self) -> Value {
        let parts = match self {
            Self::Single(stamp, value) => vec![stamp.to_value(), value.clone()],
            Self::History(history) => {
                let version = |(stamp, version): (&Stamp, &Version)| {
                    let Version { value, seen } = version;
                    Value::Array(vec![stamp.to_value(), value.clone(), seen.to_value()])
                };
                let versions = history.versions.iter().map(version).collect();
                vec![history.cleared.to_value(), Value::Array(versions)]
            }
            Self::Mark(value) => vec![value.clone()],
            Self::Items(items) => {
                let item = |(key, (stamp, value)): (&ItemKey, &(Stamp, Value))| {
                    Value::Array(vec![key.0.clone(), stamp.to_value(), value.clone()])
                };
                vec![Value::Array(items.iter().map(item).collect())]
            }
        };
        let kind = Value::Uint(self.kind());
        Value::Array([kind].into_iter().chain(parts).collect())
    }
}

/// The value with the greater stamp, or with equal stamps the greater value.
/// Most of a merged file is known already, so equal stamps with equal values are
/// the usual case.
fn newer<'a>(a: (&'a Stamp, &'a Value), b: (&'a Stamp, &'a Value)) -> (&'a Stamp, &'a Value) {
    let order = a.0.cmp(b.0).then_with(|| compare(a.1, b.1));
    if order.is_lt() { b } else { a }
}

/// Adds the next item of a list that must be in ascending order, without
/// repeats.
fn insert_last<K: Ord, V>(map: &mut BTreeMap<K, V>, key: K, value: V) -> Result<(), Error> {
    if map.keys().next_back() >= Some(&key) {
        return Err(Error::InvalidContents);
    }
    map.insert(key, value);
    Ok(())
}

/// The versions of one value, and which of them are gone for good.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct History {
    pub(crate) cleared: Seen,
    pub(crate) versions: BTreeMap<Stamp, Version>,
}

/// One version in a [`History`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Version {
    pub value: Value,
    /// The edits that its author had seen.
    pub seen: Seen,
}

impl History {
    /// All versions of both sides, but none that one side has cleared. Never
    /// trims.
    fn join(&self, other: &Self, is_secret: bool) -> Self {
        let cleared = self.cleared.join(&other.cleared);
        let mut versions = BTreeMap::new();
        for (stamp, version) in self.versions.iter().chain(&other.versions) {
            if cleared.covers(stamp) {
                continue;
            }
            // Copies of one device can have made two versions with one stamp.
            versions
                .entry(*stamp)
                .and_modify(|held: &mut &Version| {
                    if held.compare(version, is_secret).is_lt() {
                        *held = version;
                    }
                })
                .or_insert(version);
        }
        let copy = |(stamp, version): (Stamp, &Version)| (stamp, version.clone());
        Self {
            cleared,
            versions: versions.into_iter().map(copy).collect(),
        }
    }

    fn from_values(cleared: Value, list: Value) -> Result<Self, Error> {
        let cleared = Seen::from_value(cleared)?;
        let mut versions = BTreeMap::new();
        for version in list.into_array().ok_or(Error::InvalidContents)? {
            let [stamp, value, seen] = items(version)?;
            let stamp = Stamp::from_value(stamp)?;
            if cleared.covers(&stamp) {
                return Err(Error::InvalidContents);
            }
            let seen = Seen::from_value(seen)?;
            insert_last(&mut versions, stamp, Version { value, seen })?;
        }
        Ok(Self { cleared, versions })
    }

    /// Adds a version that replaces all others, and clears the oldest replaced
    /// versions if there are more than 10. Those that nothing had replaced until now
    /// stay: the user may not have seen them yet. `keep` are more that stay, in ascending order:
    /// those that were so before other writes of the same edit.
    ///
    /// The stamp must be new: from [`next_tick`](crate::next_tick), after the
    /// clock was raised above everything in the vault. One that is not greater
    /// than every version, or that this history has seen, gives `InvalidValue`
    /// and changes nothing: the new value would be hidden or lost.
    pub(crate) fn write_keeping(
        &mut self,
        stamp: Stamp,
        value: Value,
        keep: &[Stamp],
    ) -> Result<(), Error> {
        let mut seen = self.cleared.clone();
        for (stamp, version) in &self.versions {
            seen.add_all(&version.seen);
            seen.add(stamp);
        }
        let newest = self.versions.keys().next_back() < Some(&stamp);
        if !newest || seen.covers(&stamp) || !(1..=MAX_TICK).contains(&stamp.tick) {
            return Err(Error::InvalidValue);
        }
        let open = self.open();
        self.versions.insert(stamp, Version { value, seen });

        let replaced = self.replaced();
        let too_many = replaced.len().saturating_sub(REPLACED_VERSIONS);
        // One that was replaced before cannot cover an open one: what had seen it, had
        // seen all earlier ones of its device.
        let oldest = replaced.iter().take(too_many);
        // Both are sorted. A hostile file can have very many.
        let stays = |stamp: &Stamp| {
            [&open, keep]
                .iter()
                .any(|kept| kept.binary_search(stamp).is_ok())
        };
        self.clear_versions(oldest.filter(|stamp| !stays(stamp)));
        Ok(())
    }

    /// [`History::write_keeping`], for an edit with only one write.
    pub fn write(&mut self, stamp: Stamp, value: Value) -> Result<(), Error> {
        self.write_keeping(stamp, value, &[])
    }

    /// The stamps of the versions that nothing replaced, in ascending order.
    pub(crate) fn open(&self) -> Vec<Stamp> {
        let open = self.unreplaced().into_iter();
        open.map(|(stamp, _)| *stamp).collect()
    }

    /// The author of this version had seen that one too. It can be one that is not here:
    /// then it counts as replaced when it comes in.
    pub(crate) fn note_seen(&mut self, author: &Stamp, other: &Stamp) {
        if let Some(version) = self.versions.get_mut(author) {
            version.seen.add(other);
        }
    }

    /// The version with the greatest stamp.
    pub fn current(&self) -> Option<(&Stamp, &Version)> {
        self.versions.last_key_value()
    }

    /// The versions that no other version has seen, oldest first.
    pub fn unreplaced(&self) -> Vec<(&Stamp, &Version)> {
        let named = self.named();
        let versions = self.versions.iter();
        versions
            .filter(|(stamp, _)| !named.by_another(stamp))
            .collect()
    }

    /// Whether the unreplaced versions hold more than one value: it was changed
    /// on two devices.
    pub fn conflict(&self) -> bool {
        let unreplaced = self.unreplaced();
        let mut pairs = unreplaced.iter().zip(unreplaced.iter().skip(1));
        pairs.any(|((_, a), (_, b))| compare(&a.value, &b.value).is_ne())
    }

    /// Clears all replaced versions for good. Returns whether there were any:
    /// only then the caller takes a new tick, and adds its stamp to the included
    /// list of the entry. Without that stamp, a clear that an erasing device had not
    /// seen would be lost, and an entry that comes back could bring the cleared versions.
    #[must_use]
    pub fn clear(&mut self) -> bool {
        let replaced = self.replaced();
        self.clear_versions(replaced.iter());
        !replaced.is_empty()
    }

    fn clear_versions<'a>(&mut self, stamps: impl Iterator<Item = &'a Stamp>) {
        stamps.for_each(|stamp| self.cleared.add(stamp));
        let cleared = &self.cleared;
        self.versions.retain(|stamp, _| !cleared.covers(stamp));
    }

    /// The stamps of all replaced versions, oldest first.
    fn replaced(&self) -> Vec<Stamp> {
        let named = self.named();
        let stamps = self.versions.keys().copied();
        stamps.filter(|stamp| named.by_another(stamp)).collect()
    }

    fn named(&self) -> Named {
        let mut named = Named::default();
        for (author, version) in &self.versions {
            for (device, tick) in &version.seen.0 {
                let [first, second] = named.0.entry(*device).or_default();
                let entry = (*tick, Some(*author));
                if entry.0 > first.0 {
                    *second = replace(first, entry);
                } else if entry.0 > second.0 {
                    *second = entry;
                }
            }
        }
        named
    }
}

/// For each device the two greatest ticks in the seen lists of a history, each
/// with the version that has it. A version does not replace itself, so for that
/// one the second tick counts. Looking through all lists for every version
/// instead takes minutes with the most versions that fit in a file.
#[derive(Default)]
struct Named(BTreeMap<DeviceId, [(u64, Option<Stamp>); 2]>);

impl Named {
    /// Whether another version has seen the one with this stamp.
    fn by_another(&self, stamp: &Stamp) -> bool {
        let named = self.0.get(&stamp.device).into_iter().flatten();
        let mut others = named.filter(|(_, author)| *author != Some(*stamp));
        others.any(|(tick, _)| *tick >= stamp.tick)
    }
}

impl Version {
    /// Compares the encoded bytes of value and seen list. Of a secret, a sealed value is greater.
    fn compare(&self, other: &Self, is_secret: bool) -> Ordering {
        let is_sealed = |version: &Self| is_secret && matches!(version.value, Value::Bytes(_));
        let sealed = is_sealed(self).cmp(&is_sealed(other));
        sealed
            .then_with(|| compare(&self.value, &other.value))
            .then_with(|| self.seen.compare(&other.seen))
    }
}

#[cfg(test)]
mod tests {
    use super::{Field, History, ItemKey};
    use crate::cbor::{Value, decode, encode};
    use crate::testing::{A, B, C, at, hex, seen};
    use crate::{Error, Stamp};
    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    fn text(text: &str) -> Value {
        Value::Text(text.into())
    }

    fn single(stamp: Stamp, value: Value) -> Field {
        Field::Single(stamp, value)
    }

    fn items(items: &[(&str, Stamp, Value)]) -> Field {
        let item =
            |(key, stamp, value): &(&str, _, Value)| (ItemKey(text(key)), (*stamp, value.clone()));
        Field::Items(items.iter().map(item).collect())
    }

    /// Writes one value after the other.
    fn written(writes: &[(Stamp, &str)]) -> History {
        let mut history = History::default();
        for (stamp, value) in writes {
            history.write(*stamp, text(value)).unwrap();
        }
        history
    }

    /// What a device has after merging the field of another one.
    fn joined(a: &History, b: &History) -> History {
        let fields = [a, b].map(|history| Field::History(history.clone()));
        let Field::History(joined) = joins_to(&fields[0], &fields[1]) else {
            panic!("another kind");
        };
        joined
    }

    /// The join, which must be the same both ways and when done again.
    fn joins_to(a: &Field, b: &Field) -> Field {
        let joined = a.join(b);
        assert_eq!(b.join(a), joined, "the other way");
        assert_eq!(joined.join(a), joined, "again with one side");
        assert_eq!(joined.join(b), joined, "again with the other");
        joined
    }

    /// Stamp, text and seen list of every version.
    fn versions(history: &History) -> Vec<(Stamp, Value, Vec<Stamp>)> {
        let version = |(stamp, version): (&Stamp, &super::Version)| {
            let seen = version.seen.0.iter();
            let seen = seen.map(|(device, tick)| at(*device, *tick)).collect();
            (*stamp, version.value.clone(), seen)
        };
        history.versions.iter().map(version).collect()
    }

    fn stamps(history: &History) -> Vec<Stamp> {
        history.versions.keys().copied().collect()
    }

    fn unreplaced(history: &History) -> Vec<Stamp> {
        history
            .unreplaced()
            .iter()
            .map(|(stamp, _)| **stamp)
            .collect()
    }

    fn current(history: &History) -> Option<(Stamp, Value)> {
        let (stamp, version) = history.current()?;
        Some((*stamp, version.value.clone()))
    }

    fn read(bytes: &str) -> Result<Field, Error> {
        Field::from_value(decode(&hex(bytes)).unwrap())
    }

    fn bytes(field: &Field) -> Vec<u8> {
        encode(&field.to_value()).unwrap().to_vec()
    }

    #[test]
    fn newer_single_wins() {
        let old = single(at(A, 5), text("Mail"));
        let new = single(at(B, 7), text("E-mail"));
        assert_eq!(joins_to(&old, &new), new);
        // Also with a lesser value, from a lesser device, and `null`.
        let newest = single(at(A, 8), text(""));
        assert_eq!(joins_to(&newest, &new), newest);
        let null = single(at(A, 9), Value::Null);
        let last = single(at(A, 10), Value::Uint(0));
        assert_eq!(joins_to(&null, &newest), null);
        assert_eq!(joins_to(&null, &last), last);
        // The same tick: the greater device.
        let other = single(at(C, 7), text("A"));
        assert_eq!(joins_to(&other, &new), other);
    }

    #[test]
    fn equal_stamps_take_the_greater_encoded_value() {
        for (less, greater) in [
            (text("b"), text("aa")),
            (text("a"), text("b")),
            (Value::Uint(24), Value::Uint(200)),
            (Value::Uint(200), text("")),
            (text("z"), Value::Null),
        ] {
            let less = single(at(A, 5), less);
            let greater = single(at(A, 5), greater);
            assert_eq!(joins_to(&less, &greater), greater);
        }
    }

    #[test]
    fn greater_mark_wins() {
        let mark = |sequence, fingerprint, date| {
            Field::Mark(Value::Array(vec![
                Value::Uint(sequence),
                Value::Bytes(vec![fingerprint; 8]),
                Value::Uint(date),
            ]))
        };
        let (old, new) = (mark(7, 0x22, 900), mark(9, 0x11, 950));
        assert_eq!(joins_to(&old, &new), new);
        let same_file = mark(9, 0x11, 1);
        assert_eq!(joins_to(&same_file, &new), new);
    }

    #[test]
    fn different_kinds_take_the_higher() {
        // Each would win over the next one by its stamps and values.
        let kinds = [
            single(at(C, 99), Value::Null),
            Field::History(written(&[(at(B, 50), "z")])),
            Field::Mark(Value::Uint(0)),
            items(&[]),
        ];
        for (at, lower) in kinds.iter().enumerate() {
            for higher in &kinds[at..] {
                assert_eq!(joins_to(lower, higher), *higher);
            }
        }
    }

    #[test]
    fn removed_website_stays_removed() {
        let address = "https://a.example";
        let old = items(&[(address, at(A, 5), Value::Uint(0))]);
        let removed = items(&[(address, at(B, 7), Value::Null)]);
        assert_eq!(joins_to(&old, &removed), removed);
        let again = items(&[(address, at(A, 9), Value::Uint(1))]);
        assert_eq!(joins_to(&removed, &again), again);
        assert_eq!(joins_to(&old, &again), again);
    }

    #[test]
    fn items_join_one_by_one() {
        let ours = items(&[
            ("only ours", at(A, 1), Value::Uint(0)),
            ("newer here", at(A, 9), Value::Uint(0)),
            ("newer there", at(A, 2), Value::Uint(1)),
            ("equal stamps", at(A, 3), Value::Uint(1)),
        ]);
        let theirs = items(&[
            ("only theirs", at(B, 1), Value::Null),
            ("newer here", at(B, 8), Value::Null),
            ("newer there", at(B, 2), Value::Uint(0)),
            ("equal stamps", at(A, 3), Value::Uint(0)),
        ]);
        let expected = items(&[
            ("only ours", at(A, 1), Value::Uint(0)),
            ("only theirs", at(B, 1), Value::Null),
            ("newer here", at(A, 9), Value::Uint(0)),
            ("newer there", at(B, 2), Value::Uint(0)),
            ("equal stamps", at(A, 3), Value::Uint(1)),
        ]);
        assert_eq!(joins_to(&ours, &theirs), expected);
        assert_eq!(joins_to(&ours, &items(&[])), ours);
    }

    /// Steps 1 to 5 of the example in section 3 of merging, and the example of
    /// seen lists after clearing in section 6.
    #[test]
    fn worked_example_of_a_conflict() {
        let start = written(&[(at(A, 5), "old")]);
        let mut on_a = start.clone();
        on_a.write(at(A, 8), text("red")).unwrap();
        let mut on_b = start;
        on_b.write(at(B, 9), text("blue")).unwrap();
        assert!(!on_a.conflict() && !on_b.conflict());

        let mut on_b = joined(&on_a, &on_b);
        assert_eq!(
            versions(&on_b),
            [
                (at(A, 5), text("old"), vec![]),
                (at(A, 8), text("red"), vec![at(A, 5)]),
                (at(B, 9), text("blue"), vec![at(A, 5)]),
            ]
        );
        assert_eq!(unreplaced(&on_b), [at(A, 8), at(B, 9)]);
        assert!(on_b.conflict());
        assert_eq!(current(&on_b), Some((at(B, 9), text("blue"))));

        on_b.write(at(B, 12), text("red")).unwrap();
        assert_eq!(stamps(&on_b), [at(A, 5), at(A, 8), at(B, 9), at(B, 12)]);
        assert_eq!(on_b.versions[&at(B, 12)].seen, seen(&[at(A, 8), at(B, 9)]));
        assert_eq!(unreplaced(&on_b), [at(B, 12)]);
        assert!(!on_b.conflict());

        assert!(on_b.clear());
        assert_eq!(on_b.cleared, seen(&[at(A, 8), at(B, 9)]));
        let last = (at(B, 12), text("red"), vec![at(A, 8), at(B, 9)]);
        assert_eq!(versions(&on_b), [last]);
        assert_eq!(joined(&on_b, &on_a), on_b);

        on_b.write(at(A, 14), text("green")).unwrap();
        assert_eq!(on_b.versions[&at(A, 14)].seen, seen(&[at(A, 8), at(B, 12)]));
    }

    #[test]
    fn same_password_on_two_devices_is_no_conflict() {
        let start = written(&[(at(A, 5), "old")]);
        let (mut on_a, mut on_b) = (start.clone(), start);
        on_a.write(at(A, 8), text("red")).unwrap();
        on_b.write(at(B, 9), text("red")).unwrap();
        let mut both = joined(&on_a, &on_b);
        assert_eq!(unreplaced(&both), [at(A, 8), at(B, 9)]);
        assert!(!both.conflict());

        // A third device with another value: only the last one differs.
        both = joined(&both, &written(&[(at(C, 9), "blue")]));
        assert_eq!(unreplaced(&both), [at(A, 8), at(B, 9), at(C, 9)]);
        assert!(both.conflict());
    }

    /// The old copy also has a version that the clearing device never saw.
    #[test]
    fn cleared_password_does_not_return() {
        let mut history = written(&[(at(A, 1), "one"), (at(A, 2), "two")]);
        let mut old_copy = history.clone();
        old_copy.write(at(B, 3), text("three")).unwrap();
        history.write(at(A, 4), text("four")).unwrap();
        assert!(history.clear());
        assert_eq!(stamps(&history), [at(A, 4)]);

        let after = joined(&history, &old_copy);
        assert_eq!(stamps(&after), [at(B, 3), at(A, 4)]);
        assert!(after.conflict());
    }

    #[test]
    fn clear_without_replaced_versions_does_nothing() {
        let two_unseen = joined(
            &written(&[(at(A, 1), "one")]),
            &written(&[(at(B, 2), "two")]),
        );
        for mut history in [
            History::default(),
            written(&[(at(A, 1), "one")]),
            two_unseen,
        ] {
            let before = history.clone();
            assert!(!history.clear());
            assert_eq!(history, before);
        }
    }

    /// The example of trimming in section 6 of merging.
    #[test]
    fn twelve_writes_leave_eleven_versions() {
        let mut history = History::default();
        for tick in 1..=11 {
            history.write(at(A, tick), text("password")).unwrap();
        }
        assert_eq!(history.versions.len(), 11);
        assert_eq!(history.cleared, seen(&[]));

        history.write(at(A, 12), text("password")).unwrap();
        let left: Vec<_> = (2..=12).map(|tick| at(A, tick)).collect();
        assert_eq!(stamps(&history), left);
        assert_eq!(history.cleared, seen(&[at(A, 1)]));
        assert_eq!(history.versions[&at(A, 12)].seen, seen(&[at(A, 11)]));
    }

    /// Two devices each have 11 versions. Joining keeps them all, and the next
    /// write leaves the 10 newest of both.
    #[test]
    fn only_writing_trims() {
        let of =
            |device, ticks: [u64; 11]| written(&ticks.map(|tick| (at(device, tick), "password")));
        let a = of(A, [1, 3, 5, 7, 9, 11, 13, 15, 17, 19, 21]);
        let b = of(B, [2, 4, 6, 8, 10, 12, 14, 16, 18, 20, 22]);
        let mut both = joined(&a, &b);
        assert_eq!(both.versions.len(), 22);
        assert_eq!(both.cleared, seen(&[]));

        both.write(at(A, 23), text("password")).unwrap();
        let ticks: Vec<_> = both.versions.keys().map(|stamp| stamp.tick).collect();
        assert_eq!(ticks, (13..=23).collect::<Vec<_>>());
        assert_eq!(both.cleared, seen(&[at(A, 11), at(B, 12)]));
        // The trimmed versions stay in the seen list.
        let all = seen(&[at(A, 21), at(B, 22)]);
        assert_eq!(both.versions[&at(A, 23)].seen, all);
    }

    /// B was offline while A wrote 11 times. The next write ends the conflict, and
    /// B's version stays, although it is the oldest. Only the write after that drops it.
    #[test]
    fn writing_keeps_what_nothing_had_replaced() {
        let start = written(&[(at(A, 1), "start")]);
        let mut on_b = start.clone();
        on_b.write(at(B, 2), text("from B")).unwrap();
        let mut on_a = start;
        for tick in 3..=13 {
            on_a.write(at(A, tick), text("password")).unwrap();
        }
        let mut both = joined(&on_a, &on_b);
        assert_eq!(unreplaced(&both), [at(B, 2), at(A, 13)]);

        both.write(at(A, 14), text("new")).unwrap();
        let mut left = vec![at(B, 2)];
        left.extend((4..=14).map(|tick| at(A, tick)));
        assert_eq!(stamps(&both), left);
        assert!(!both.conflict());
        assert_eq!(both.cleared, seen(&[at(A, 3)]));

        both.write(at(A, 15), text("newer")).unwrap();
        let left: Vec<_> = (5..=15).map(|tick| at(A, tick)).collect();
        assert_eq!(stamps(&both), left);
    }

    /// The limit of 10 does not count for open versions, and a file can hold very many.
    #[cfg(not(target_arch = "wasm32"))]
    #[test]
    fn writing_over_many_open_versions_is_fast() {
        let versions = (1..=300_000).map(|tick| {
            let (value, seen) = (text("x"), seen(&[]));
            (at(A, tick), super::Version { value, seen })
        });
        let mut history = History {
            versions: versions.collect(),
            ..History::default()
        };
        let start = std::time::Instant::now();
        history.write(at(B, 300_001), text("new")).unwrap();
        assert_eq!(history.versions.len(), 300_001);
        // Looking through a list for each version would take three times as long as this.
        assert!(start.elapsed().as_secs() < 5, "{:?}", start.elapsed());
    }

    /// The seen list also covers what only other seen lists and the cleared list
    /// still name.
    #[test]
    fn writing_sees_everything_the_history_saw() {
        let mut history = written(&[(at(A, 1), "one"), (at(C, 2), "two"), (at(B, 3), "three")]);
        assert!(history.clear());
        history.write(at(A, 4), text("four")).unwrap();
        history.versions.remove(&at(B, 3));
        history.cleared = seen(&[at(C, 3)]);
        history.write(at(A, 5), text("five")).unwrap();
        let all = seen(&[at(A, 4), at(B, 3), at(C, 3)]);
        assert_eq!(history.versions[&at(A, 5)].seen, all);
    }

    #[test]
    fn unseen_version_survives_clearing_and_writes_elsewhere() {
        let start = written(&[(at(A, 1), "start")]);
        let mut unseen = start.clone();
        unseen.write(at(B, 2), text("unseen")).unwrap();

        let mut elsewhere = start;
        for tick in 3..13 {
            elsewhere.write(at(A, tick), text("password")).unwrap();
        }
        assert!(elsewhere.clear());
        for tick in 13..33 {
            elsewhere.write(at(A, tick), text("password")).unwrap();
        }
        assert!(elsewhere.clear());

        let mut both = joined(&elsewhere, &unseen);
        assert_eq!(unreplaced(&both), [at(B, 2), at(A, 32)]);
        assert!(both.conflict());
        // Clearing here keeps it too, because nobody has replaced it.
        assert!(!both.clear());
        both = joined(&both, &written(&[(at(C, 1), "other"), (at(C, 2), "last")]));
        assert!(both.clear());
        assert_eq!(stamps(&both), [at(B, 2), at(C, 2), at(A, 32)]);
    }

    /// Copies of one device can write different versions with the same stamp.
    #[test]
    fn versions_with_equal_stamps_take_the_greater_encoding() {
        let version = |value: &str, seen: &str| {
            let head = "83 01 80 81 83 82 05 48 a1a1a1a1a1a1a1a1";
            read(&format!("{head} {value} {seen}")).unwrap()
        };
        let (none, b1, b2) = (
            "80",
            "81 82 48 b1b1b1b1b1b1b1b1 01",
            "81 82 48 b1b1b1b1b1b1b1b1 02",
        );
        let ascending = [
            version("61 62", none), // "b"
            version("61 62", b1),
            version("61 62", b2),
            version("62 6161", none), // "aa"
            version("62 6161", b1),
            version("f6", none),
        ];
        for (at, less) in ascending.iter().enumerate() {
            for greater in &ascending[at..] {
                assert_eq!(joins_to(less, greater), *greater);
            }
        }
    }

    /// No device writes such seen lists, but a reader accepts them.
    #[test]
    fn strange_seen_lists_are_followed_as_written() {
        // A version that covers itself is not replaced by itself.
        let itself = "83 01 80 81 83 82 05 48 a1a1a1a1a1a1a1a1 00 81 82 48 a1a1a1a1a1a1a1a1 09";
        let Ok(Field::History(mut history)) = read(itself) else {
            panic!("refused");
        };
        assert_eq!(unreplaced(&history), [at(A, 5)]);
        assert!(!history.clear());

        // Each of these two replaces the other.
        let other = "83 01 80 81 83 82 06 48 b1b1b1b1b1b1b1b1 01
            82 82 48 a1a1a1a1a1a1a1a1 09 82 48 b1b1b1b1b1b1b1b1 01";
        let Ok(Field::History(other)) = read(other) else {
            panic!("refused");
        };
        history.versions.get_mut(&at(A, 5)).unwrap().seen = seen(&[at(B, 9)]);
        let both = joined(&history, &other);
        assert_eq!(unreplaced(&both), []);
        assert!(!both.conflict());
        assert_eq!(current(&both), Some((at(B, 6), Value::Uint(1))));
    }

    /// The new version would be lost, or not be the current one.
    #[test]
    fn writing_refuses_a_stamp_that_is_not_new() {
        let mut history = written(&[(at(A, 1), "one"), (at(B, 5), "two")]);
        assert!(history.clear());
        history
            .versions
            .get_mut(&at(B, 5))
            .unwrap()
            .seen
            .add(&at(C, 9));
        let before = history.clone();
        for stamp in [
            at(A, 1),       // cleared
            at(B, 5),       // there already
            at(A, 5),       // the same tick from a lesser device
            at(C, 9),       // seen by a version
            at(C, 0),       // not a tick
            at(C, 1 << 63), // not a tick
        ] {
            let result = history.write(stamp, text("new"));
            assert_eq!(result, Err(Error::InvalidValue), "{stamp:?}");
            assert_eq!(history, before);
        }
        for stamp in [at(C, 10), at(A, 6), at(B, (1 << 63) - 1)] {
            assert_eq!(before.clone().write(stamp, text("new")), Ok(()));
        }
        let zero = History::default().write(at(A, 0), text("new"));
        assert_eq!(zero, Err(Error::InvalidValue));
    }

    /// From the worked example in section 12 of the format, and an unknown mark.
    #[test]
    fn fields_read_and_write() {
        for field in [
            // The name of the vault.
            "8300821b01a2ce8bd400000048a1a2a3a4a5a6a7a864486f6d65",
            // The kit.
            "820381835820bca4408d4f5a20456ad70bf18f8c2c376059b215265eeb15a916
             fa03ef7290b4821b01a2ce8bd400000448a1a2a3a4a5a6a7a88364374b335101
             1b000001a2ce8bd400",
            // The one-time code.
            "8301808183821b01a2ce8bd400000948a1a2a3a4a5a6a7a88454313233343536
             37383930313233343536373839300106181e80",
            "8202a11863f6",
            "83018080",
            "820380",
        ] {
            assert_eq!(bytes(&read(field).unwrap()), hex(field), "{field}");
        }
    }

    #[test]
    fn everything_is_written_in_order() {
        let key = |key, stamp| (ItemKey(key), (stamp, Value::Null));
        let keys = Field::Items(
            [
                key(text("aa"), at(A, 1)),
                key(text("b"), at(A, 2)),
                key(Value::Uint(256), at(A, 3)),
                key(Value::Uint(24), at(A, 4)),
                key(Value::Bytes(vec![1; 3]), at(A, 5)),
            ]
            .into(),
        );
        let stamp = "82 05 48 a1a1a1a1a1a1a1a1";
        let item = |key: &str, tick: &str| {
            let stamp = stamp.replace("05", tick);
            format!("83 {key} {stamp} f6")
        };
        let expected = [
            "82 03 85".into(),
            item("18 18", "04"),
            item("19 0100", "03"),
            item("43 010101", "05"),
            item("61 62", "02"),
            item("62 6161", "01"),
        ];
        assert_eq!(bytes(&keys), hex(&expected.concat()));

        let history = joined(
            &written(&[(at(B, 2), "b"), (at(A, 3), "a")]),
            &written(&[(at(A, 2), "a")]),
        );
        assert_eq!(
            bytes(&Field::History(history)),
            hex("
                83 01 80 83
                83 82 02 48 a1a1a1a1a1a1a1a1 61 61 80
                83 82 02 48 b1b1b1b1b1b1b1b1 61 62 80
                83 82 03 48 a1a1a1a1a1a1a1a1 61 61 81 82 48 b1b1b1b1b1b1b1b1 02")
        );
    }

    #[test]
    fn wrong_fields_are_refused() {
        // Stamps `A:5` and `B:5`, and versions and items with them.
        let a = "82 05 48 a1a1a1a1a1a1a1a1";
        let b = "82 05 48 b1b1b1b1b1b1b1b1";
        let zero = "82 00 48 a1a1a1a1a1a1a1a1";
        let list = |tick| format!("81 82 48 a1a1a1a1a1a1a1a1 {tick}");
        for (why, bytes) in [
            ("not an array", "00".into()),
            ("empty", "80".into()),
            ("kind as text", format!("83 61 30 {a} 00")),
            ("kind null", format!("83 f6 {a} 00")),
            ("single without a value", format!("82 00 {a}")),
            ("single, one item more", format!("84 00 {a} 00 00")),
            ("single, tick 0", format!("83 00 {zero} 00")),
            ("single, no stamp", "83 00 05 00".into()),
            ("mark without a value", "81 02".into()),
            ("mark, one item more", "83 02 00 00".into()),
            ("history without versions", "82 01 80".into()),
            ("history, one item more", "84 01 80 80 80".into()),
            ("cleared list is not a list", "83 01 a0 80".into()),
            ("cleared tick 0", format!("83 01 {} 80", list("00"))),
            ("versions are not an array", "83 01 80 a0".into()),
            ("version without a list", format!("83 01 80 81 82 {a} 00")),
            (
                "version, one item more",
                format!("83 01 80 81 84 {a} 00 80 00"),
            ),
            ("version, tick 0", format!("83 01 80 81 83 {zero} 00 80")),
            (
                "seen tick 0",
                format!("83 01 80 81 83 {a} 00 {}", list("00")),
            ),
            (
                "versions repeat",
                format!("83 01 80 82 83 {a} 00 80 83 {a} 01 80"),
            ),
            (
                "order of versions",
                format!("83 01 80 82 83 {b} 00 80 83 {a} 00 80"),
            ),
            (
                "version cleared",
                format!("83 01 {} 81 83 {a} 00 80", list("05")),
            ),
            (
                "version cleared by a later one",
                format!("83 01 {} 81 83 {a} 00 80", list("06")),
            ),
            ("items are not an array", "82 03 a0".into()),
            ("no items", "81 03".into()),
            ("items, one more part", "83 03 80 80".into()),
            ("item without a value", format!("82 03 81 82 00 {a}")),
            ("item, one part more", format!("82 03 81 84 00 {a} 00 00")),
            ("item, tick 0", format!("82 03 81 83 00 {zero} 00")),
            (
                "items repeat",
                format!("82 03 82 83 00 {a} 00 83 00 {b} 00"),
            ),
            // "aa" before "b".
            (
                "order of items",
                format!("82 03 82 83 62 6161 {a} 00 83 61 62 {a} 00"),
            ),
        ] {
            let field = decode(&hex(&bytes)).unwrap();
            assert!(!Field::is_unknown_kind(&field), "{why}");
            assert_eq!(read(&bytes), Err(Error::InvalidContents), "{why}");
        }
        // Next to these, the good ones.
        for bytes in [
            format!("83 01 {} 81 83 {a} 00 80", list("04")),
            format!("83 01 {} 81 83 {b} 00 80", list("05")),
            format!("83 01 80 82 83 {a} 00 80 83 {b} 00 80"),
            format!("82 03 82 83 61 62 {a} 00 83 62 6161 {a} 00"),
        ] {
            assert!(read(&bytes).is_ok(), "{bytes}");
        }
    }

    #[test]
    fn unknown_kinds_are_told_apart() {
        for (bytes, unknown) in [
            ("81 04", true),
            ("82 04 00", true),
            ("83 1b ffffffffffffffff 80 a0", true),
            ("81 03", false),
            ("82 00 04", false),
            ("82 61 34 00", false),
            ("80", false),
            ("04", false),
            ("a1 04 00", false),
        ] {
            let field = decode(&hex(bytes)).unwrap();
            assert_eq!(Field::is_unknown_kind(&field), unknown, "{bytes}");
            assert_eq!(read(bytes), Err(Error::InvalidContents), "{bytes}");
        }
    }

    #[test]
    fn debug_shows_no_contents() {
        for (field, shape) in [
            (single(at(A, 5), text("secret")), "Text"),
            (Field::Mark(text("secret")), "Text"),
            (Field::History(written(&[(at(A, 5), "secret")])), "Text"),
            (
                items(&[("secret", at(A, 5), text("secret"))]),
                "ItemKey(Text)",
            ),
        ] {
            let debug = format!("{field:?}");
            assert!(debug.contains(shape), "{debug}");
            assert!(!debug.contains("secret"), "{debug}");
            // Nor as a list of bytes.
            assert!(!debug.contains("115"), "{debug}");
        }
    }
}
