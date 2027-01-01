//! Random contents of a vault, made as CBOR by the tables in section 8 of the format. The
//! test in `crates/y3p-vectors/tests/cross.rs` uses this file too.

#![allow(dead_code, reason = "no test uses everything")]

use std::collections::BTreeMap;

use proptest::collection::{btree_map, vec};
use proptest::option;
use proptest::prelude::*;
use y3p_core::DeviceId;
use y3p_core::cbor::{Value, encode};
use y3p_core::limits::MAX_TICK;

pub type Device = [u8; 8];
type List = BTreeMap<Device, u64>;
pub type Stamp = (u64, Device);
pub type Pairs = BTreeMap<u64, Value>;

/// The device whose file it is. [`device`] never gives this one.
pub const OWN: DeviceId = DeviceId([0x80; 8]);

/// Few devices and ticks, so that stamps are often equal or covered.
fn device() -> impl Strategy<Value = Device> {
    prop::sample::select(vec![[0; 8], [1, 0, 0, 0, 0, 0, 0, 0], [0xff; 8]])
}

fn tick() -> impl Strategy<Value = u64> {
    prop_oneof![8 => 1..6_u64, 1 => MAX_TICK - 1..=MAX_TICK]
}

pub fn stamp() -> impl Strategy<Value = Stamp> {
    (tick(), device())
}

fn list() -> impl Strategy<Value = List> {
    btree_map(device(), tick(), 0..3)
}

fn date() -> impl Strategy<Value = u64> {
    prop_oneof![0..3_u64, any::<u64>()]
}

fn array(items: impl IntoIterator<Item = Value>) -> Value {
    Value::Array(items.into_iter().collect())
}

pub fn map(pairs: Pairs) -> Value {
    Value::Map(pairs.into_iter().collect())
}

fn id(bytes: &[u8]) -> Value {
    Value::Bytes(bytes.to_vec())
}

fn stamp_value((tick, device): &Stamp) -> Value {
    array([Value::Uint(*tick), id(device)])
}

fn list_value(list: &List) -> Value {
    array(
        list.iter()
            .map(|(device, tick)| array([id(device), Value::Uint(*tick)])),
    )
}

fn number(range: impl Strategy<Value = u64> + 'static) -> BoxedStrategy<Value> {
    range.prop_map(Value::Uint).boxed()
}

fn text() -> BoxedStrategy<Value> {
    "[ab]{0,3}|é".prop_map(Value::Text).boxed()
}

fn some_bytes(length: usize) -> BoxedStrategy<Value> {
    (0..3_u8)
        .prop_map(move |byte| Value::Bytes(vec![byte; length]))
        .boxed()
}

fn or_null(value: BoxedStrategy<Value>) -> BoxedStrategy<Value> {
    prop_oneof![4 => value, 1 => Just(Value::Null)].boxed()
}

fn tuple<const N: usize>(parts: [BoxedStrategy<Value>; N]) -> BoxedStrategy<Value> {
    Vec::from(parts).prop_map(Value::Array).boxed()
}

/// Any key or value.
pub fn anything() -> BoxedStrategy<Value> {
    let leaf = prop_oneof![
        Just(Value::Null),
        any::<bool>().prop_map(Value::Bool),
        any::<u64>().prop_map(Value::Uint),
        text(),
        vec(any::<u8>(), 0..3).prop_map(Value::Bytes),
    ];
    leaf.prop_recursive(2, 4, 2, |inner| {
        prop_oneof![
            vec(inner.clone(), 0..3).prop_map(Value::Array),
            btree_map(0..30_u64, inner, 0..3).prop_map(map),
        ]
    })
    .boxed()
}

/// A field, and the stamps in it that an included list must cover.
type Field = (Value, Vec<Stamp>);

fn single(value: BoxedStrategy<Value>) -> BoxedStrategy<Field> {
    (stamp(), value)
        .prop_map(|(stamp, value)| {
            let field = array([Value::Uint(0), stamp_value(&stamp), value]);
            (field, vec![stamp])
        })
        .boxed()
}

fn history(value: BoxedStrategy<Value>) -> BoxedStrategy<Field> {
    (list(), btree_map(stamp(), (value, list()), 0..4))
        .prop_map(|(cleared, mut versions)| {
            versions.retain(|(tick, device), _| cleared.get(device).is_none_or(|seen| seen < tick));
            let version = |(stamp, (value, seen)): (&Stamp, &(Value, List))| {
                array([stamp_value(stamp), value.clone(), list_value(seen)])
            };
            let values = array(versions.iter().map(version));
            let field = array([Value::Uint(1), list_value(&cleared), values]);
            (field, versions.into_keys().collect())
        })
        .boxed()
}

fn mark(value: BoxedStrategy<Value>) -> BoxedStrategy<Field> {
    value
        .prop_map(|value| (array([Value::Uint(2), value]), vec![]))
        .boxed()
}

fn items(key: BoxedStrategy<Value>, value: BoxedStrategy<Value>) -> BoxedStrategy<Field> {
    vec((key, stamp(), value), 0..4)
        .prop_map(|items| {
            let items = items.into_iter();
            // In ascending order of the encoded key.
            let items: BTreeMap<_, _> = items
                .map(|(key, stamp, value)| (encode(&key).unwrap().to_vec(), (key, stamp, value)))
                .collect();
            let stamps = items.values().map(|(_, stamp, _)| *stamp).collect();
            let items = items.into_values();
            let items = items.map(|(key, stamp, value)| array([key, stamp_value(&stamp), value]));
            (array([Value::Uint(3), array(items)]), stamps)
        })
        .boxed()
}

fn any_field() -> BoxedStrategy<Field> {
    prop_oneof![
        single(anything()),
        history(anything()),
        mark(anything()),
        items(anything(), anything()),
    ]
    .boxed()
}

/// Some of these fields, and sometimes unknown ones.
fn record(known: Vec<(u64, BoxedStrategy<Field>)>) -> BoxedStrategy<BTreeMap<u64, Field>> {
    let first_unknown = known
        .iter()
        .map(|(number, _)| number + 1)
        .max()
        .unwrap_or(1);
    let field = |(number, field)| option::of(field).prop_map(move |field| (number, field));
    let known: Vec<_> = known.into_iter().map(field).collect();
    let numbers = prop_oneof![
        Just(0),
        first_unknown..first_unknown + 3,
        first_unknown..=u64::MAX
    ];
    (known, btree_map(numbers, any_field(), 0..2))
        .prop_map(|(known, unknown)| {
            let known = known
                .into_iter()
                .filter_map(|(number, field)| Some((number, field?)));
            known.chain(unknown).collect()
        })
        .boxed()
}

fn record_value(record: &BTreeMap<u64, Field>) -> Value {
    let field = |(number, (field, _)): (&u64, &Field)| (*number, field.clone());
    map(record.iter().map(field).collect())
}

fn settings() -> impl Strategy<Value = Value> {
    let kit = tuple([
        "[0-9A-HJKMNP-TV-Z]{4}".prop_map(Value::Text).boxed(),
        number(1..3_u64),
        number(date()),
    ]);
    record(vec![
        (1, single(text())),
        // No version knows these.
        (2, any_field()),
        (3, items(some_bytes(32), or_null(kit))),
        (4, any_field()),
    ])
    .prop_map(|fields| record_value(&fields))
}

fn device_record() -> BoxedStrategy<Value> {
    let known_file = tuple([number(1..=u64::MAX), some_bytes(8), number(date())]);
    let no_file = tuple([
        Just(Value::Uint(0)).boxed(),
        Just(id(&[0; 8])).boxed(),
        number(date()),
    ]);
    record(vec![
        (1, single(text())),
        (2, single(number(date()))),
        (3, single(number(0..65_536_u64))),
        (4, mark(prop_oneof![known_file, no_file].boxed())),
    ])
    .prop_map(|record| record_value(&record))
    .boxed()
}

/// Any plain value, or something with the form of a sealed one.
fn any_secret() -> BoxedStrategy<Value> {
    let plain = anything().prop_map(|value| match value {
        Value::Bytes(_) => Value::Null,
        value => value,
    });
    let sealed = prop::sample::select(vec![104, 168]).prop_flat_map(some_bytes);
    prop_oneof![plain, sealed].boxed()
}

/// What field 257 has of a passkey, and sometimes field 17 with it.
fn passkey_info() -> BoxedStrategy<Value> {
    tuple([
        number(1..=65_535_u64),
        (1..=20_usize).prop_flat_map(some_bytes).boxed(),
        "[a-z]{1,9}".prop_map(Value::Text).boxed(),
        (0..=64_usize).prop_flat_map(some_bytes).boxed(),
        text(),
        text(),
        number(date()),
    ])
}

/// Fields with a number that is reserved for secrets of a later version. A history there has no byte
/// strings but sealed ones, which nobody can open here.
fn later_secrets() -> impl Strategy<Value = BTreeMap<u64, Field>> {
    let field = prop_oneof![
        4 => history(any_secret()),
        1 => single(anything()),
        1 => mark(anything()),
        1 => items(anything(), anything()),
    ];
    btree_map(prop::sample::select(vec![19, 20, 255]), field, 0..3)
}

/// Its included list too.
fn entry() -> impl Strategy<Value = (List, Value)> {
    let name = || single(or_null(text()));
    let code = tuple([
        (1..=128_usize).prop_flat_map(some_bytes).boxed(),
        number(1..=3_u64),
        number(6..=8_u64),
        number(1..=300_u64),
    ]);
    let fields = record(vec![
        (1, name()),
        (2, name()),
        (3, name()),
        (4, single(or_null(number(0..360_u64)))),
        (5, history(text())),
        (6, history(code)),
        (7, history(text())),
        (8, history(text())),
        (9, single(or_null(number(any::<u64>())))),
        (10, items(text(), or_null(number(0..2_u64)))),
        (17, history(any_secret())),
        (18, history(any_secret())),
        (257, single(passkey_info())),
        (258, items(some_bytes(16), number(1..2_u64))),
    ]);
    let lock = option::of(single(number(0..2_u64)));
    let fields = (fields, lock, later_secrets()).prop_map(|(mut fields, lock, later)| {
        fields.extend(lock.map(|lock| (16, lock)));
        fields.extend(later);
        fields
    });
    // Often with everything in the entry: only then it is in the trash.
    let trash = option::of((date(), list(), any::<bool>()));
    (0..5_u64, list(), fields, trash).prop_map(|(kind, mut included, fields, trash)| {
        for (tick, device) in fields.values().flat_map(|(_, stamps)| stamps) {
            let held = included.entry(*device).or_insert(*tick);
            *held = (*held).max(*tick);
        }
        let mut entry = Pairs::from([
            (1, Value::Uint(kind)),
            (2, list_value(&included)),
            (3, record_value(&fields)),
        ]);
        if let Some((date, mut list, is_all)) = trash {
            for (device, tick) in included.iter().filter(|_| is_all) {
                let held = list.entry(*device).or_insert(*tick);
                *held = (*held).max(*tick);
            }
            entry.insert(4, array([Value::Uint(date), list_value(&list)]));
        }
        (included, map(entry))
    })
}

/// `[[id, value], ...]`: shorter ids first, as when they are encoded.
fn by_id(values: impl IntoIterator<Item = (Vec<u8>, Value)>) -> Value {
    let mut values: Vec<_> = values.into_iter().collect();
    values.sort_by(|(a, _), (b, _)| (a.len(), a).cmp(&(b.len(), b)));
    array(
        values
            .into_iter()
            .map(|(key, value)| array([id(&key), value])),
    )
}

fn uploads(most: usize) -> BoxedStrategy<Value> {
    let last_tick = prop_oneof![Just(0), tick()];
    btree_map(1..=u64::MAX, (some_bytes(8), last_tick), 0..=most)
        .prop_map(|uploads| {
            let uploads = uploads.into_iter();
            array(uploads.map(|(sequence, (fingerprint, tick))| {
                array([Value::Uint(sequence), fingerprint, Value::Uint(tick)])
            }))
        })
        .boxed()
}

pub fn notes() -> impl Strategy<Value = Value> {
    let known_file = (1..=u64::MAX, date(), uploads(3));
    let known = btree_map((device(), 0..3_u8), known_file, 0..4).prop_map(|known| {
        let known = known.into_iter();
        array(
            known.map(|((device, fingerprint), (sequence, date, uploads))| {
                array([
                    id(&device),
                    Value::Uint(sequence),
                    id(&[fingerprint; 8]),
                    Value::Uint(date),
                    uploads,
                ])
            }),
        )
    });
    let moved = tuple([number(1..3_u64), number(date())]);
    let uploaded = tuple([number(1..=u64::MAX), some_bytes(32)]);
    let required = (uploads(5), known, prop_oneof![Just(0), tick()], date());
    let unknown = btree_map(16..=u64::MAX, anything(), 0..3);
    (required, option::of(moved), option::of(uploaded), unknown).prop_map(
        |((uploads, known, last_tick, date), moved, uploaded, unknown)| {
            let mut notes = Pairs::from([
                (1, uploads),
                (2, known),
                (3, Value::Uint(last_tick)),
                (4, Value::Uint(date)),
            ]);
            notes.extend(moved.map(|moved| (6, moved)));
            notes.extend(uploaded.map(|uploaded| (7, uploaded)));
            notes.extend(unknown);
            map(notes)
        },
    )
}

/// The keys of the body, each with its value.
pub fn body() -> impl Strategy<Value = Pairs> {
    let devices = btree_map(device(), device_record(), 0..3);
    let entries = btree_map(0..6_u8, entry(), 0..4);
    // Often everything that an entry can have.
    let all = btree_map(device(), Just(MAX_TICK), 3);
    let erased = btree_map(0..6_u8, prop_oneof![list(), all], 0..3);
    let unknown_record = record(vec![]).prop_map(|record| record_value(&record));
    let collection = btree_map(vec(0..3_u8, 0..4), unknown_record, 0..4);
    let unknown = btree_map(prop_oneof![16..19_u64, 16..=u64::MAX], collection, 0..3);
    (settings(), devices, entries, erased, notes(), unknown).prop_map(
        |(settings, devices, mut entries, erased, notes, unknown)| {
            entries.retain(|id, (included, _)| {
                let list = erased.get(id);
                let covers = |list: &List| {
                    let mut ticks = included.iter();
                    ticks.all(|(device, tick)| list.get(device) >= Some(tick))
                };
                !list.is_some_and(covers)
            });
            let id = |at: u8| vec![at; 16];
            let entries = entries.into_iter().map(|(at, (_, entry))| (id(at), entry));
            let erased = erased.iter().map(|(at, list)| (id(*at), list_value(list)));
            let devices = devices
                .into_iter()
                .map(|(id, record)| (id.to_vec(), record));
            let mut body = Pairs::from([
                (1, settings),
                (2, by_id(devices)),
                (3, by_id(entries)),
                (4, by_id(erased)),
                (5, notes),
            ]);
            body.extend(
                unknown
                    .into_iter()
                    .map(|(key, records)| (key, by_id(records))),
            );
            body
        },
    )
}

pub fn encoded(body: &Pairs) -> Vec<u8> {
    encode(&map(body.clone())).unwrap().to_vec()
}
