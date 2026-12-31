//! The laws of joining and merging, over random fields and shared contents that a
//! reader accepts. Many of them are ones that no device would write: equal
//! stamps with different values, seen lists that name later versions, and keys
//! and values of any kind.

#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::unwrap_used
)]

use std::collections::BTreeMap;

use proptest::collection::{btree_map, vec};
use proptest::prelude::*;
use y3p_core::cbor::{Value, decode, encode};
use y3p_core::limits::MAX_TICK;
use y3p_core::{DeviceId, Entry, EntryId, Field, Record, Seen, Shared, Stamp};

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

/// A stamp or list as tick and device id: all of it, without y3p's own types.
type Plain = (u64, Vec<u8>);

type List = BTreeMap<Vec<u8>, u64>;

/// Few devices and ticks, so that stamps are often equal or covered.
fn device() -> impl Strategy<Value = Vec<u8>> {
    prop::sample::select(vec![[0; 8], [1, 0, 0, 0, 0, 0, 0, 0], [0xff; 8]]).prop_map(Vec::from)
}

fn tick() -> impl Strategy<Value = u64> {
    prop_oneof![8 => 1..6_u64, 1 => MAX_TICK - 1..=MAX_TICK]
}

fn stamp() -> impl Strategy<Value = Plain> {
    (tick(), device())
}

fn stamp_value((tick, device): &Plain) -> Value {
    Value::Array(vec![Value::Uint(*tick), Value::Bytes(device.clone())])
}

fn list() -> impl Strategy<Value = List> {
    btree_map(device(), tick(), 0..3)
}

fn list_value(list: &List) -> Value {
    let pair = |(device, tick): (&Vec<u8>, &u64)| {
        Value::Array(vec![Value::Bytes(device.clone()), Value::Uint(*tick)])
    };
    Value::Array(list.iter().map(pair).collect())
}

fn covers(list: &List, (tick, device): &Plain) -> bool {
    list.get(device).is_some_and(|seen| seen >= tick)
}

/// Any key or value. Often equal, or in another order when encoded than as text
/// or numbers.
fn value() -> impl Strategy<Value = Value> {
    let leaf = prop_oneof![
        Just(Value::Null),
        any::<bool>().prop_map(Value::Bool),
        prop::sample::select(vec![0, 1, 24, 256]).prop_map(Value::Uint),
        "[ab]{0,2}".prop_map(Value::Text),
        "[ab]{0,1}".prop_map(|text| Value::Bytes(text.into_bytes())),
    ];
    leaf.prop_recursive(2, 4, 2, |inner| {
        prop_oneof![
            vec(inner.clone(), 0..3).prop_map(Value::Array),
            btree_map(1..3_u64, inner, 0..3).prop_map(|map| Value::Map(map.into_iter().collect())),
        ]
    })
}

fn bytes(value: &Value) -> Vec<u8> {
    encode(value).unwrap().to_vec()
}

fn array(first: u64, rest: Vec<Value>) -> Value {
    Value::Array([vec![Value::Uint(first)], rest].concat())
}

/// A field of this kind, encoded by the rules of section 8 of the format.
fn field(kind: u8) -> BoxedStrategy<Value> {
    match kind {
        0 => (stamp(), value())
            .prop_map(|(stamp, value)| array(0, vec![stamp_value(&stamp), value]))
            .boxed(),
        1 => (list(), btree_map(stamp(), (value(), list()), 0..5))
            .prop_map(|(cleared, versions)| {
                let versions = versions
                    .iter()
                    .filter(|(stamp, _)| !covers(&cleared, stamp))
                    .map(|(stamp, (value, seen))| {
                        Value::Array(vec![stamp_value(stamp), value.clone(), list_value(seen)])
                    });
                let versions = Value::Array(versions.collect());
                array(1, vec![list_value(&cleared), versions])
            })
            .boxed(),
        2 => value().prop_map(|value| array(2, vec![value])).boxed(),
        _ => vec((value(), stamp(), value()), 0..5)
            .prop_map(|items| {
                let item = |(key, stamp, value): (Value, Plain, Value)| {
                    let parts = vec![key.clone(), stamp_value(&stamp), value];
                    (bytes(&key), Value::Array(parts))
                };
                let items: BTreeMap<_, _> = items.into_iter().map(item).collect();
                array(3, vec![Value::Array(items.into_values().collect())])
            })
            .boxed(),
    }
}

/// Three fields, mostly of the same kind.
fn fields() -> impl Strategy<Value = [Value; 3]> {
    let kinds = prop_oneof![
        1 => [0..4_u8, 0..4_u8, 0..4_u8],
        1 => Just([0; 3]),
        3 => Just([1; 3]),
        1 => Just([2; 3]),
        2 => Just([3; 3]),
    ];
    kinds.prop_flat_map(|kinds| kinds.map(field))
}

fn read(value: &Value) -> Field {
    Field::from_value(value.clone()).unwrap()
}

fn parts(value: &Value) -> &[Value] {
    match value {
        Value::Array(parts) => parts,
        _ => &[],
    }
}

fn plain_stamp(value: &Value) -> Plain {
    match parts(value) {
        [Value::Uint(tick), Value::Bytes(device)] => (*tick, device.clone()),
        _ => (0, vec![]),
    }
}

/// Section 3 of merging in the plainest form: works on CBOR values, and
/// compares by really encoding them.
fn join_by_the_spec(a: &Value, b: &Value) -> Value {
    join_as(a, b, false)
}

/// In the fields 5 to 8 of an entry, a byte string stays (section 3 of the lock).
fn join_as(a: &Value, b: &Value, is_secret: bool) -> Value {
    let greater = |a: &Value, b: &Value| if bytes(a) > bytes(b) { a } else { b }.clone();
    let newer = |a: &[Value], b: &[Value], stamp: usize| {
        let order = |parts: &[Value]| (plain_stamp(&parts[stamp]), bytes(&parts[stamp + 1]));
        Value::Array(if order(a) > order(b) { a } else { b }.to_vec())
    };
    let (left, right) = (parts(a), parts(b));
    match (&left[0], &right[0]) {
        (Value::Uint(a_kind), Value::Uint(b_kind)) if a_kind != b_kind => {
            if a_kind > b_kind { a } else { b }.clone()
        }
        (Value::Uint(0), _) => newer(left, right, 1),
        (Value::Uint(1), _) => {
            let mut cleared = BTreeMap::new();
            for pair in parts(&left[1]).iter().chain(parts(&right[1])) {
                if let [Value::Bytes(device), Value::Uint(tick)] = parts(pair) {
                    let held = cleared.entry(device.clone()).or_insert(*tick);
                    *held = (*held).max(*tick);
                }
            }
            let mut versions = BTreeMap::new();
            for version in parts(&left[2]).iter().chain(parts(&right[2])) {
                let stamp = plain_stamp(&parts(version)[0]);
                let held = versions.entry(stamp).or_insert_with(|| version.clone());
                let is_bytes = |version| matches!(parts(version)[1], Value::Bytes(_));
                *held = match (is_bytes(held), is_bytes(version)) {
                    (true, false) if is_secret => held.clone(),
                    (false, true) if is_secret => version.clone(),
                    _ => greater(held, version),
                };
            }
            versions.retain(|stamp, _| !covers(&cleared, stamp));
            let versions = Value::Array(versions.into_values().collect());
            array(1, vec![list_value(&cleared), versions])
        }
        (Value::Uint(2), _) => greater(a, b),
        _ => {
            let mut items = BTreeMap::new();
            for item in parts(&left[1]).iter().chain(parts(&right[1])) {
                let key = bytes(&parts(item)[0]);
                let held = items.entry(key).or_insert_with(|| item.clone());
                *held = newer(parts(held), parts(item), 1);
            }
            array(3, vec![Value::Array(items.into_values().collect())])
        }
    }
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 20_000,
        failure_persistence: None,
        ..ProptestConfig::default()
    })]

    #[test]
    fn fields_join_in_any_order_and_any_number_of_times(fields in fields()) {
        let [a, b, c] = fields.map(|field| read(&field));
        let joined = a.join(&b);
        prop_assert_eq!(&b.join(&a), &joined);
        prop_assert_eq!(joined.join(&c), a.join(&b.join(&c)));
        prop_assert_eq!(&a.join(&a), &a);
        prop_assert_eq!(&joined.join(&b), &joined);
    }

    #[test]
    fn fields_join_as_the_spec_says([a, b, _] in fields()) {
        let joined = read(&a).join(&read(&b)).to_value();
        prop_assert_eq!(joined, join_by_the_spec(&a, &b));
    }

    #[test]
    fn joined_fields_encode_and_decode([a, b, _] in fields()) {
        let joined = read(&a).join(&read(&b));
        let encoded = encode(&joined.to_value())?;
        prop_assert_eq!(Field::from_value(decode(&encoded)?), Ok(joined));
    }

    /// The definition in section 3 of merging: compares every version with every
    /// other.
    #[test]
    fn unreplaced_versions_are_those_no_other_has_seen(history in field(1)) {
        let Field::History(read) = read(&history) else {
            return Err(TestCaseError::fail("another kind"));
        };
        let versions = parts(&parts(&history)[2]);
        let replaces = |other: &Value, stamp: &Plain| {
            let named = parts(&parts(other)[2]).iter().any(|pair| match parts(pair) {
                [Value::Bytes(device), Value::Uint(tick)] => *device == stamp.1 && *tick >= stamp.0,
                _ => false,
            });
            named && plain_stamp(&parts(other)[0]) != *stamp
        };
        let stamps = versions.iter().map(|version| plain_stamp(&parts(version)[0]));
        let expected: Vec<_> = stamps
            .filter(|stamp| !versions.iter().any(|other| replaces(other, stamp)))
            .collect();
        let plain = |stamp: &Stamp| (stamp.tick, stamp.device.0.to_vec());
        let found: Vec<_> = read.unreplaced().iter().map(|(stamp, _)| plain(stamp)).collect();
        prop_assert_eq!(found, expected);
    }

    /// Writing and clearing, on whatever a merge gave.
    #[test]
    fn edited_histories_encode_and_decode(
        [a, b] in [field(1), field(1)],
        device in device(),
        clear_first in any::<bool>(),
    ) {
        let Field::History(mut history) = read(&a).join(&read(&b)) else {
            return Err(TestCaseError::fail("another kind"));
        };
        if clear_first {
            let before = history.clone();
            prop_assert_eq!(history.clear(), history != before);
        }
        let stamp = Stamp { tick: MAX_TICK, device: DeviceId(device.try_into().unwrap()) };
        let before = history.clone();
        let new = Value::Text("new".into());
        if history.write(stamp, new.clone()).is_ok() {
            let current = history.current().map(|(stamp, version)| (*stamp, &version.value));
            prop_assert_eq!(current, Some((stamp, &new)));
            prop_assert_eq!(history.unreplaced().len(), 1);
            prop_assert!(!history.conflict());
        } else {
            prop_assert_eq!(&history, &before);
        }
        let history = Field::History(history);
        let encoded = encode(&history.to_value())?;
        prop_assert_eq!(Field::from_value(decode(&encoded)?), Ok(history));
    }
}

/// The shared contents without y3p's own types for stamps, lists and fields.
#[derive(Clone, Debug)]
struct PlainShared {
    settings: PlainRecord,
    devices: PlainCollection,
    entries: BTreeMap<EntryId, PlainEntry>,
    erased: BTreeMap<EntryId, List>,
    unknown: BTreeMap<u64, PlainCollection>,
}

type PlainRecord = BTreeMap<u64, Value>;
type PlainCollection = BTreeMap<Vec<u8>, PlainRecord>;

#[derive(Clone, Debug)]
struct PlainEntry {
    kind: u64,
    included: List,
    fields: PlainRecord,
    trash: Option<(u64, List)>,
}

/// One of two entries, so that they meet often.
fn entry_id() -> impl Strategy<Value = EntryId> {
    prop::sample::select(vec![EntryId([7; 16]), EntryId([8; 16])])
}

/// A known field of each kind, and one that is only sometimes the same kind.
fn record() -> impl Strategy<Value = PlainRecord> {
    let numbers = vec![
        (1, 0),
        (7, 1),
        (10, 3),
        (17, 1),
        (90, 2),
        (99, 0),
        (99, 1),
        (255, 1),
        (256, 1),
    ];
    let number = prop::sample::select(numbers);
    let field = number.prop_flat_map(|(number, kind)| (Just(number), field(kind)));
    vec(field, 0..4).prop_map(|fields| fields.into_iter().collect())
}

fn collection() -> impl Strategy<Value = PlainCollection> {
    btree_map(device(), record(), 0..2)
}

fn add(list: &mut List, (tick, device): &Plain) {
    let held = list.entry(device.clone()).or_insert(*tick);
    *held = (*held).max(*tick);
}

fn join_lists(a: &List, b: &List) -> List {
    let mut joined = a.clone();
    b.iter()
        .for_each(|(device, tick)| add(&mut joined, &(*tick, device.clone())));
    joined
}

fn includes(list: &List, other: &List) -> bool {
    other
        .iter()
        .all(|(device, tick)| covers(list, &(*tick, device.clone())))
}

fn plain_list(value: &Value) -> List {
    let pair = |pair: &Value| match parts(pair) {
        [Value::Bytes(device), Value::Uint(tick)] => (device.clone(), *tick),
        _ => (vec![], 0),
    };
    parts(value).iter().map(pair).collect()
}

/// The stamps that the included list of an entry must cover.
fn stamps(field: &Value) -> Vec<Plain> {
    let field = parts(field);
    let stamps_at = |list: &Value, at: usize| {
        let stamp = |item: &Value| plain_stamp(&parts(item)[at]);
        parts(list).iter().map(stamp).collect()
    };
    match &field[0] {
        Value::Uint(0) => vec![plain_stamp(&field[1])],
        Value::Uint(1) => stamps_at(&field[2], 0),
        Value::Uint(2) => vec![],
        _ => stamps_at(&field[1], 1),
    }
}

fn entry() -> impl Strategy<Value = PlainEntry> {
    let trash = proptest::option::of((0..3_u64, list(), any::<bool>()));
    (0..5_u64, list(), record(), trash).prop_map(|(kind, mut included, fields, trash)| {
        let stamps = fields.values().flat_map(stamps);
        stamps.for_each(|stamp| add(&mut included, &stamp));
        let trash = trash.map(|(date, list, all)| {
            let list = if all {
                join_lists(&list, &included)
            } else {
                list
            };
            (date, list)
        });
        PlainEntry {
            kind,
            included,
            fields,
            trash,
        }
    })
}

fn shared() -> impl Strategy<Value = PlainShared> {
    let entries = btree_map(entry_id(), entry(), 0..4);
    let erased = btree_map(entry_id(), list(), 0..4);
    let unknown = btree_map(16..18_u64, collection(), 0..2);
    (record(), collection(), entries, erased, unknown).prop_map(
        |(settings, devices, mut entries, erased, unknown)| {
            entries.retain(|id, entry| !is_erased(&erased, *id, entry));
            PlainShared {
                settings,
                devices,
                entries,
                erased,
                unknown,
            }
        },
    )
}

fn read_list(list: &List) -> Seen {
    let mut seen = Seen::default();
    for (device, tick) in list {
        let device = DeviceId(device.clone().try_into().unwrap());
        seen.add(&Stamp {
            tick: *tick,
            device,
        });
    }
    seen
}

fn read_record(record: &PlainRecord) -> Record {
    let field = |(number, field): (&u64, &Value)| (*number, read(field));
    record.iter().map(field).collect()
}

fn read_shared(shared: &PlainShared) -> Shared {
    let collection = |records: &PlainCollection| {
        let record = |(id, record): (&Vec<u8>, _)| (id.clone(), read_record(record));
        records.iter().map(record).collect()
    };
    let entry = |(id, entry): (&EntryId, &PlainEntry)| {
        let trash = entry.trash.as_ref();
        let entry = Entry {
            kind: entry.kind,
            included: read_list(&entry.included),
            fields: read_record(&entry.fields),
            trash: trash.map(|(date, list)| (*date, read_list(list))),
        };
        (*id, entry)
    };
    let erased = shared.erased.iter();
    let unknown = shared.unknown.iter();
    Shared {
        settings: read_record(&shared.settings),
        devices: collection(&shared.devices),
        entries: shared.entries.iter().map(entry).collect(),
        erased: erased.map(|(id, list)| (*id, read_list(list))).collect(),
        unknown: unknown
            .map(|(key, records)| (*key, collection(records)))
            .collect(),
    }
}

fn join_maps<K: Ord + Clone, V: Clone>(
    a: &BTreeMap<K, V>,
    b: &BTreeMap<K, V>,
    join: impl Fn(&V, &V) -> V,
) -> BTreeMap<K, V> {
    let mut joined = a.clone();
    for (key, value) in b {
        let new = a
            .get(key)
            .map_or_else(|| value.clone(), |held| join(held, value));
        joined.insert(key.clone(), new);
    }
    joined
}

/// The histories with these numbers in an entry, by section 8 of the format.
fn is_secret(number: u64) -> bool {
    (5..=8).contains(&number) || (17..=255).contains(&number)
}

fn join_entry_fields(a: &PlainRecord, b: &PlainRecord) -> PlainRecord {
    let mut joined = join_records(a, b);
    for (number, field) in &mut joined {
        if let (Some(a), Some(b)) = (a.get(number), b.get(number)) {
            *field = join_as(a, b, is_secret(*number));
        }
    }
    joined
}

fn join_records(a: &PlainRecord, b: &PlainRecord) -> PlainRecord {
    join_maps(a, b, join_by_the_spec)
}

fn join_collections(a: &PlainCollection, b: &PlainCollection) -> PlainCollection {
    join_maps(a, b, join_records)
}

fn join_entries(a: &PlainEntry, b: &PlainEntry) -> PlainEntry {
    PlainEntry {
        kind: a.kind.max(b.kind),
        included: join_lists(&a.included, &b.included),
        fields: join_entry_fields(&a.fields, &b.fields),
        trash: match (&a.trash, &b.trash) {
            (Some(a), Some(b)) => Some((a.0.max(b.0), join_lists(&a.1, &b.1))),
            (one, None) | (None, one) => one.clone(),
        },
    }
}

fn is_erased(erased: &BTreeMap<EntryId, List>, id: EntryId, entry: &PlainEntry) -> bool {
    let list = erased.get(&id);
    list.is_some_and(|list| includes(list, &entry.included))
}

/// Sections 4 and 5 of merging, step by step.
fn merge_by_the_spec(a: &PlainShared, b: &PlainShared) -> PlainShared {
    let erased = join_maps(&a.erased, &b.erased, join_lists);
    let [ours, theirs] = [a, b].map(|side| {
        let mut entries = side.entries.clone();
        entries.retain(|id, entry| !is_erased(&erased, *id, entry));
        entries
    });
    PlainShared {
        settings: join_records(&a.settings, &b.settings),
        devices: join_collections(&a.devices, &b.devices),
        entries: join_maps(&ours, &theirs, join_entries),
        erased,
        unknown: join_maps(&a.unknown, &b.unknown, join_collections),
    }
}

/// The new id of a copied device. It sorts between the others.
const NEW: DeviceId = DeviceId([0x80; 8]);

/// Step 1 of `split` in section 7 of merging.
struct Split {
    old: Vec<u8>,
    common: u64,
}

impl Split {
    fn stamp(&self, (tick, device): Plain) -> Plain {
        if device == self.old && tick > self.common {
            (tick, NEW.0.to_vec())
        } else {
            (tick, device)
        }
    }

    fn list(&self, list: &List) -> List {
        let mut split = List::new();
        for (device, tick) in list {
            let stamp = self.stamp((*tick, device.clone()));
            if stamp.1 != *device && self.common > 0 {
                split.insert(device.clone(), self.common);
            }
            split.insert(stamp.1, stamp.0);
        }
        split
    }

    fn field(&self, field: &Value) -> Value {
        let list = |value: &Value| list_value(&self.list(&plain_list(value)));
        let stamp = |value: &Value| stamp_value(&self.stamp(plain_stamp(value)));
        let mut field = parts(field).to_vec();
        match field[0] {
            Value::Uint(0) => field[1] = stamp(&field[1]),
            Value::Uint(1) => {
                field[1] = list(&field[1]);
                let version = |version: &Value| {
                    let [old, value, seen] = parts(version) else {
                        return Value::Null;
                    };
                    Value::Array(vec![stamp(old), value.clone(), list(seen)])
                };
                let mut versions: Vec<_> = parts(&field[2]).iter().map(version).collect();
                versions.sort_by_key(|version| plain_stamp(&parts(version)[0]));
                field[2] = Value::Array(versions);
            }
            Value::Uint(2) => {}
            _ => {
                let item = |item: &Value| {
                    let mut item = parts(item).to_vec();
                    item[1] = stamp(&item[1]);
                    Value::Array(item)
                };
                field[1] = Value::Array(parts(&field[1]).iter().map(item).collect());
            }
        }
        Value::Array(field)
    }

    fn record(&self, record: &PlainRecord) -> PlainRecord {
        let field = |(number, field): (&u64, &Value)| (*number, self.field(field));
        record.iter().map(field).collect()
    }

    fn shared(&self, shared: &PlainShared) -> PlainShared {
        let mut split = shared.clone();
        split.settings = self.record(&split.settings);
        let collections = split.unknown.values_mut().chain([&mut split.devices]);
        collections
            .flat_map(BTreeMap::values_mut)
            .for_each(|record| *record = self.record(record));
        for entry in split.entries.values_mut() {
            entry.included = self.list(&entry.included);
            entry.fields = self.record(&entry.fields);
            entry.trash = entry
                .trash
                .as_ref()
                .map(|(date, list)| (*date, self.list(list)));
        }
        let lists = split.erased.values_mut();
        lists.for_each(|list| *list = self.list(list));
        split
    }
}

/// The checks in section 8 of the format that merging could break.
fn check(shared: &Shared) -> Result<(), TestCaseError> {
    let records = shared.unknown.values().chain([&shared.devices]);
    let records = records.flat_map(BTreeMap::values);
    for field in records.chain([&shared.settings]).flat_map(BTreeMap::values) {
        prop_assert_eq!(&Field::from_value(field.to_value())?, field);
    }
    for (id, entry) in &shared.entries {
        prop_assert!(
            shared
                .erased
                .get(id)
                .is_none_or(|list| !list.includes(&entry.included))
        );
        for field in entry.fields.values() {
            prop_assert_eq!(&Field::from_value(field.to_value())?, field);
            for (tick, device) in stamps(&field.to_value()) {
                let device = DeviceId(device.try_into().unwrap());
                let stamp = Stamp { tick, device };
                prop_assert!(entry.included.covers(&stamp));
            }
        }
    }
    Ok(())
}

/// Merges all three, starting with the first two of the order.
fn merge_all(vaults: &[Shared; 3], order: [usize; 3]) -> Shared {
    let [a, b, c] = order.map(|at| &vaults[at]);
    a.merge(b).merge(c)
}

const ORDERS: [[usize; 3]; 3] = [[0, 1, 2], [1, 2, 0], [2, 0, 1]];

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 2_000,
        failure_persistence: None,
        ..ProptestConfig::default()
    })]

    #[test]
    fn vaults_merge_both_ways_and_any_number_of_times([a, b] in [shared(), shared()]) {
        let [a, b] = [a, b].map(|vault| read_shared(&vault));
        let merged = a.merge(&b);
        check(&merged)?;
        prop_assert_eq!(&b.merge(&a), &merged);
        prop_assert_eq!(&a.merge(&a), &a);
        prop_assert_eq!(&merged.merge(&a), &merged);
        prop_assert_eq!(&merged.merge(&b), &merged);
    }

    #[test]
    fn vaults_merge_as_the_spec_says([a, b] in [shared(), shared()]) {
        let merged = read_shared(&a).merge(&read_shared(&b));
        prop_assert_eq!(merged, read_shared(&merge_by_the_spec(&a, &b)));
    }

    /// The order in which each device got the files of the others can leave them
    /// with different contents, but only until they exchange files once more.
    #[test]
    fn three_devices_agree_after_they_exchange_files(vaults in [shared(), shared(), shared()]) {
        let vaults = vaults.map(|vault| read_shared(&vault));
        let once = ORDERS.map(|order| merge_all(&vaults, order));
        let twice = ORDERS.map(|order| merge_all(&once, order));
        prop_assert_eq!(&twice[0], &twice[1]);
        prop_assert_eq!(&twice[0], &twice[2]);
        // Nothing else is left to learn from an old file.
        for old in vaults.iter().chain(&once) {
            prop_assert_eq!(&twice[0].merge(old), &twice[0]);
        }
    }

    /// Whatever the order: a password is there afterwards, unless somebody who had
    /// seen it erased the entry or cleared the password.
    #[test]
    fn unseen_versions_are_never_lost(vaults in [shared(), shared(), shared()]) {
        const PASSWORD: u64 = 7;
        let histories = |vault: &PlainShared| -> Vec<(EntryId, Value)> {
            let entries = vault.entries.iter();
            entries
                .filter_map(|(id, entry)| Some((*id, entry.fields.get(&PASSWORD)?.clone())))
                .collect()
        };
        let mut seen = List::new();
        for vault in &vaults {
            for (_, history) in histories(vault) {
                seen = join_lists(&seen, &plain_list(&parts(&history)[1]));
            }
            for list in vault.erased.values() {
                seen = join_lists(&seen, list);
            }
        }
        let read = vaults.clone().map(|vault| read_shared(&vault));
        for merged in ORDERS.map(|order| merge_all(&read, order)) {
            for (id, history) in vaults.iter().flat_map(histories) {
                for stamp in stamps(&history).iter().filter(|stamp| !covers(&seen, stamp)) {
                    let field = merged.entries.get(&id).and_then(|entry| entry.fields.get(&PASSWORD));
                    let found = field.is_some_and(|field| stamps(&field.to_value()).contains(stamp));
                    prop_assert!(found, "{:?} of {:?}", stamp, id);
                }
            }
        }
    }

    /// Whatever the order: a version that is sealed in one of the vaults is so afterwards, unless
    /// its copy of the entry was erased.
    #[test]
    fn sealed_versions_stay_sealed(vaults in [shared(), shared(), shared()]) {
        let all = merge_by_the_spec(&merge_by_the_spec(&vaults[0], &vaults[1]), &vaults[2]);
        let read = vaults.clone().map(|vault| read_shared(&vault));
        for merged in ORDERS.map(|order| merge_all(&read, order)) {
            let entries = vaults.iter().flat_map(|vault| &vault.entries);
            for (id, entry) in entries.filter(|(id, entry)| !is_erased(&all.erased, **id, entry)) {
                let is_history = |field: &Value| parts(field)[0] == Value::Uint(1);
                let secrets = entry.fields.iter();
                let secrets = secrets.filter(|(number, field)| is_secret(**number) && is_history(field));
                for (number, history) in secrets {
                    let field = merged.entries[id].fields[number].to_value();
                    let is_bytes = |version: &&Value| matches!(parts(version)[1], Value::Bytes(_));
                    for version in parts(&parts(history)[2]).iter().filter(is_bytes) {
                        let stamp = &parts(version)[0];
                        let mut held = parts(&parts(&field)[2]).iter();
                        let held = held.find(|held| parts(held)[0] == *stamp);
                        prop_assert!(held.as_ref().is_none_or(is_bytes), "{:?} of {:?}", stamp, id);
                    }
                }
            }
        }
    }

    /// Also: what a list covers does not change, so nothing is trashed, restored,
    /// replaced or cleared by it.
    #[test]
    fn vaults_reidentify_as_the_spec_says(
        vault in shared(),
        old in device(),
        common in prop_oneof![0..6_u64, Just(MAX_TICK - 1)],
    ) {
        let before = read_shared(&vault);
        let mut after = before.clone();
        let old_id = DeviceId(old.clone().try_into().unwrap());
        after.reidentify(old_id, NEW, common);
        check(&after)?;
        let split = Split { old, common };
        prop_assert_eq!(&after, &read_shared(&split.shared(&vault)));

        for (before, after) in before.entries.values().zip(after.entries.values()) {
            prop_assert_eq!(before.in_trash(), after.in_trash());
            for fields in before.fields.values().zip(after.fields.values()) {
                if let (Field::History(before), Field::History(after)) = fields {
                    let values = |history: &y3p_core::History| {
                        let versions = history.unreplaced().into_iter();
                        let mut values: Vec<_> = versions.map(|(_, version)| bytes(&version.value)).collect();
                        values.sort();
                        values
                    };
                    prop_assert_eq!(values(before), values(after));
                }
            }
        }
    }
}
