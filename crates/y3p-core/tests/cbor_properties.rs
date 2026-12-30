//! Properties of the CBOR subset over random values and bytes.

#![allow(clippy::arithmetic_side_effects, clippy::unwrap_used)]

use cbor2::{SimplePolicy, TagPolicy, ValidateOptions};
use proptest::collection::{btree_map, vec};
use proptest::prelude::*;
use y3p_core::Error;
use y3p_core::cbor::{Value, compare, decode, encode};

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

/// Numbers of every encoded length.
fn number() -> impl Strategy<Value = u64> {
    (any::<u64>(), 0..64_u32).prop_map(|(number, shift)| number >> shift)
}

/// Values up to the deepest nesting, 16.
fn value() -> impl Strategy<Value = Value> {
    let leaf = prop_oneof![
        number().prop_map(Value::Uint),
        vec(any::<u8>(), 0..40).prop_map(Value::Bytes),
        vec(any::<char>(), 0..20).prop_map(|chars| Value::Text(chars.into_iter().collect())),
        any::<bool>().prop_map(Value::Bool),
        Just(Value::Null),
    ];
    let tree = leaf.prop_recursive(5, 32, 4, |inner| {
        prop_oneof![
            vec(inner.clone(), 0..5).prop_map(Value::Array),
            btree_map(number(), inner, 0..5).prop_map(|map| Value::Map(map.into_iter().collect())),
        ]
    });
    // Random trees stay flat, so go deeper through single items.
    (tree, vec(prop::option::of(number()), 0..=11)).prop_map(|(tree, around)| {
        around.into_iter().fold(tree, |inner, key| match key {
            Some(key) => Value::Map(vec![(key, inner)]),
            None => Value::Array(vec![inner]),
        })
    })
}

/// Values that are often equal, or equal up to their last part.
fn alike() -> impl Strategy<Value = Value> {
    let leaf = prop_oneof![
        prop::sample::select(vec![0, 1, 23, 24, 255, 256]).prop_map(Value::Uint),
        "[ab]{0,2}".prop_map(Value::Text),
        "[ab]{0,2}".prop_map(|text| Value::Bytes(text.into_bytes())),
        any::<bool>().prop_map(Value::Bool),
        Just(Value::Null),
    ];
    leaf.prop_recursive(2, 8, 2, |inner| {
        let keys = prop::sample::select(vec![1, 2, 24]);
        prop_oneof![
            vec(inner.clone(), 0..3).prop_map(Value::Array),
            btree_map(keys, inner, 0..3).prop_map(|map| Value::Map(map.into_iter().collect())),
        ]
    })
}

/// Random bytes are rarely CBOR, so most of these start from a good encoding
/// and change, add or drop a few bytes and add outer arrays, or are built from
/// short items.
fn bytes() -> impl Strategy<Value = Vec<u8>> {
    let edits = vec((any::<prop::sample::Index>(), 0..4_u8, any::<u8>()), 0..3);
    let edited = (value(), 0..8_usize, edits).prop_map(|(value, around, edits)| {
        let mut bytes = vec![0x81; around];
        bytes.extend(&**encode(&value).unwrap());
        for (at, edit, byte) in edits {
            let at = at.index(bytes.len() + 1);
            match edit {
                0 => bytes.insert(at, byte),
                1 => bytes.truncate(at.max(1)),
                _ if at == bytes.len() => {}
                2 => drop(bytes.remove(at)),
                _ => bytes.splice(at..=at, [byte]).for_each(drop),
            }
        }
        bytes
    });
    let short = prop::sample::select(vec![
        0x00, 0x01, 0x02, 0x17, 0x18, 0x20, 0x40, 0x41, 0x60, 0x61, 0x80, 0x81, 0x82, 0xa0, 0xa1,
        0xa2, 0xc0, 0xf4, 0xf5, 0xf6, 0xf7, 0xf9,
    ]);
    prop_oneof![
        1 => vec(any::<u8>(), 0..40),
        2 => vec(short, 0..12),
        4 => edited,
    ]
}

/// What `cbor2` makes of the same bytes: a value if they are deterministic and
/// hold nothing outside our subset.
fn reference(bytes: &[u8]) -> Option<Value> {
    // Its depth counts from 0, and an empty array has no depth of its own.
    const RULES: ValidateOptions = ValidateOptions::canonical()
        .with_max_depth(16)
        .with_tags(TagPolicy::Forbid)
        .with_simples(SimplePolicy::BoolAndNull);

    cbor2::validate_slice_with(bytes, &RULES).ok()?;
    in_subset(cbor2::from_slice(bytes).ok()?, 0)
}

/// `depth` is the number of arrays and maps around the value.
fn in_subset(value: cbor2::Value, depth: usize) -> Option<Value> {
    let number = |value| match value {
        cbor2::Value::Integer(number) => u64::try_from(number).ok(),
        _ => None,
    };
    match value {
        cbor2::Value::Array(_) | cbor2::Value::Map(_) if depth == 16 => None,
        cbor2::Value::Array(items) => items
            .into_iter()
            .map(|item| in_subset(item, depth + 1))
            .collect::<Option<_>>()
            .map(Value::Array),
        cbor2::Value::Map(pairs) => pairs
            .into_iter()
            .map(|(key, value)| Some((number(key)?, in_subset(value, depth + 1)?)))
            .collect::<Option<_>>()
            .map(Value::Map),
        cbor2::Value::Bytes(bytes) => Some(Value::Bytes(bytes)),
        cbor2::Value::Text(text) => Some(Value::Text(text)),
        cbor2::Value::Bool(bool) => Some(Value::Bool(bool)),
        cbor2::Value::Null => Some(Value::Null),
        value => number(value).map(Value::Uint),
    }
}

/// Puts the pairs of every map in an order that depends on `seed`.
fn shuffle(value: &mut Value, seed: u64) {
    match value {
        Value::Array(items) => items.iter_mut().for_each(|item| shuffle(item, seed)),
        Value::Map(pairs) => {
            // Times an odd number, different keys stay different.
            pairs.sort_by_key(|(key, _)| key.wrapping_mul(seed | 1));
            pairs.iter_mut().for_each(|(_, value)| shuffle(value, seed));
        }
        _ => {}
    }
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 20_000,
        failure_persistence: None,
        ..ProptestConfig::default()
    })]

    #[test]
    fn values_round_trip(value in value()) {
        prop_assert_eq!(decode(&encode(&value)?), Ok(value));
    }

    #[test]
    fn the_order_of_pairs_does_not_matter(value in value(), seed in any::<u64>()) {
        let mut shuffled = value.clone();
        shuffle(&mut shuffled, seed);
        prop_assert_eq!(&**encode(&shuffled)?, &**encode(&value)?);
    }

    #[test]
    fn compares_like_encoded_bytes(
        (a, b) in prop_oneof![(alike(), alike()), (value(), value())],
        seed in any::<u64>(),
    ) {
        let expected = (**encode(&a)?).cmp(&**encode(&b)?);
        prop_assert_eq!(compare(&a, &b), expected);
        let mut shuffled = a;
        shuffle(&mut shuffled, seed);
        prop_assert_eq!(compare(&shuffled, &b), expected);
    }

    #[test]
    fn accepted_bytes_encode_to_themselves(bytes in bytes()) {
        if let Ok(value) = decode(&bytes) {
            prop_assert_eq!(&**encode(&value)?, &bytes);
        }
    }

    #[test]
    fn accepts_the_same_as_cbor2(bytes in bytes()) {
        prop_assert_eq!(decode(&bytes), reference(&bytes).ok_or(Error::Damaged));
    }
}
