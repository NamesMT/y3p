//! Reading, writing and merging random contents of a vault.

#![allow(
    clippy::arithmetic_side_effects,
    clippy::indexing_slicing,
    clippy::unwrap_used
)]

mod bodies;

use std::collections::BTreeSet;

use proptest::collection::vec;
use proptest::prelude::*;
use sha2::{Digest, Sha256};
use y3p_core::cbor::{Value, encode};
use y3p_core::{DeviceId, Error, Slots, content_digest, decode_body, encode_body};

use crate::bodies::{OWN, Pairs, anything, body, encoded, map, notes};

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

/// A password slot, and a recovery slot of this many bytes.
fn slots(recovery: u32) -> Vec<u8> {
    let mut bytes = Vec::new();
    for (kind, length) in [(1, 185), (2, recovery)] {
        bytes.push(kind);
        bytes.extend([0; 16]);
        bytes.extend(1_u64.to_be_bytes());
        bytes.extend([0; 8]);
        bytes.extend(length.to_be_bytes());
        bytes.resize(bytes.len() + usize::try_from(length).unwrap(), 1);
    }
    bytes
}

/// How many values there are in this one, itself included.
fn count(value: &Value) -> usize {
    1 + match value {
        Value::Array(items) => items.iter().map(count).sum(),
        Value::Map(pairs) => pairs.iter().map(|(_, value)| count(value)).sum(),
        _ => 0,
    }
}

/// The value at this place in the order of `count`. Lowers `at` on the way.
fn nth<'a>(value: &'a mut Value, at: &mut usize) -> Option<&'a mut Value> {
    if *at == 0 {
        return Some(value);
    }
    *at -= 1;
    match value {
        Value::Array(items) => items.iter_mut().find_map(|item| nth(item, at)),
        Value::Map(pairs) => pairs.iter_mut().find_map(|(_, value)| nth(value, at)),
        _ => None,
    }
}

/// Changes one value into something close to it.
fn change(value: &mut Value, how: u8, other: &Value) {
    match value {
        Value::Uint(number) if how < 3 => {
            *number = [number.wrapping_add(1), number.wrapping_sub(1), 0][usize::from(how)];
        }
        Value::Bytes(bytes) if how < 3 => match how {
            0 => bytes.push(0),
            1 => drop(bytes.pop()),
            _ => bytes.iter_mut().for_each(|byte| *byte ^= 1),
        },
        Value::Text(text) if how < 2 => text.push('a'),
        Value::Array(items) if how < 5 && !items.is_empty() => match how {
            0 => drop(items.pop()),
            1 => items.reverse(),
            2 => items.push(items[0].clone()),
            3 => items.push(other.clone()),
            _ => drop(items.remove(0)),
        },
        Value::Map(pairs) if how < 5 => {
            let used: BTreeSet<u64> = pairs.iter().map(|(key, _)| *key).collect();
            let free = (0..).find(|key| !used.contains(key)).unwrap();
            match how {
                0 => drop(pairs.pop()),
                1 => pairs.push((free, other.clone())),
                2 if !pairs.is_empty() => drop(pairs.remove(0)),
                _ if !pairs.is_empty() => {
                    let copy = pairs[0].1.clone();
                    pairs.push((free, copy));
                }
                _ => {}
            }
        }
        _ => *value = other.clone(),
    }
}

proptest! {
    #![proptest_config(ProptestConfig {
        cases: 1_000,
        failure_persistence: None,
        ..ProptestConfig::default()
    })]

    #[test]
    fn contents_read_and_write_the_same_bytes(body in body()) {
        let bytes = encoded(&body);
        let (shared, notes) = decode_body(&bytes, 1, OWN)?;
        prop_assert!(**encode_body(&shared, &notes, OWN)? == *bytes);
        prop_assert!(decode_body(&bytes, 2, OWN) == Ok((shared, notes)));
    }

    #[test]
    fn digest_is_that_of_the_spec(mut body in body(), other_notes in notes(), kit in any::<bool>()) {
        let slots = slots(if kit { 168 } else { 0 });
        let digest = |body: &Pairs| -> Result<[u8; 32], Error> {
            let (shared, _) = decode_body(&encoded(body), 1, OWN)?;
            content_digest(&shared, &Slots::from_bytes(&slots)?)
        };
        let found = digest(&body)?;
        body.insert(5, other_notes);
        prop_assert_eq!(digest(&body)?, found);

        body.remove(&5);
        let parts = [&b"y3p/1/digest"[..], &encoded(&body), &slots].concat();
        prop_assert_eq!(found[..].to_vec(), Sha256::digest(parts).to_vec());
    }

    /// Merging and splitting never make contents that nobody can read.
    #[test]
    fn merged_and_split_contents_can_be_read([a, b] in [body(), body()], common in 0..6_u64) {
        let (a, notes) = decode_body(&encoded(&a), 1, OWN)?;
        let (b, _) = decode_body(&encoded(&b), 1, OWN)?;
        let mut merged = a.merge(&b);
        for _ in 0..2 {
            let bytes = encode_body(&merged, &notes, OWN)?;
            prop_assert!(decode_body(&bytes, 1, OWN)? == (merged.clone(), notes.clone()));
            merged.reidentify(DeviceId([0; 8]), OWN, common);
        }
    }

    /// One or two values changed, removed, repeated or added anywhere. What is
    /// still accepted is written as the same bytes, so nothing is dropped or
    /// corrected in silence.
    #[test]
    fn changed_contents_are_refused_or_kept(
        body in body(),
        changes in vec((any::<prop::sample::Index>(), 0..6_u8, anything()), 1..3),
    ) {
        let mut body = map(body);
        for (at, how, other) in &changes {
            let mut at = at.index(count(&body));
            change(nth(&mut body, &mut at).unwrap(), *how, other);
        }
        // A changed body can have repeated keys inside of it, or be too deep.
        let Ok(bytes) = encode(&body) else {
            return Ok(());
        };
        let strict = decode_body(&bytes, 1, OWN);
        let newer = decode_body(&bytes, 2, OWN);
        match strict {
            Ok((shared, notes)) => {
                prop_assert!(encode_body(&shared, &notes, OWN)? == bytes);
                prop_assert!(newer == Ok((shared, notes)));
            }
            Err(error) => {
                prop_assert!(matches!(error, Error::InvalidContents | Error::NeedsNewerVersion));
                prop_assert!(matches!(newer, Ok(_) | Err(Error::InvalidContents)));
            }
        }
    }
}
