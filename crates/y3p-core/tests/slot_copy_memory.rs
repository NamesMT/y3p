//! Alone in its binary: see `memory/mod.rs`.

#![allow(clippy::arithmetic_side_effects, clippy::unwrap_used)]

mod memory;

use y3p_core::{Error, Slots};

use crate::memory::memory_bytes;

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

/// Slots bytes with one slot, whose contents are `first` and then zeros.
fn one_slot(kind: u8, tick: u64, first: u8, length: usize) -> Vec<u8> {
    let mut bytes = vec![kind];
    bytes.extend([0; 16]);
    bytes.extend(tick.to_be_bytes());
    bytes.extend([0; 8]);
    bytes.extend(u32::try_from(length).unwrap().to_be_bytes());
    bytes.push(first);
    bytes.resize(37 + length, 0);
    bytes
}

#[test]
fn a_hostile_slot_is_refused_before_it_is_copied() {
    let large = 128 * 1024;
    let hostile = [
        ("large, known setting", one_slot(1, 1, 1, large)),
        ("large recovery slot", one_slot(2, 1, 0, large)),
        ("large, tick 0", one_slot(9, 0, 0, large)),
        ("large, tick 2^63", one_slot(9, 1 << 63, 0, large)),
        ("large, unknown setting, tick 0", one_slot(1, 0, 3, large)),
        ("password slot too long", one_slot(1, 1, 1, 154)),
        ("recovery slot too long", one_slot(2, 1, 0, 137)),
    ];
    // Refused only at the end, because the other slots are missing.
    let harmless = one_slot(9, 1, 0, large);

    let read = |bytes: &[u8]| {
        let before = memory_bytes();
        let error = Slots::from_bytes(bytes).err();
        (error, memory_bytes() - before)
    };
    for (why, bytes) in &hostile {
        assert_eq!(read(bytes), (Some(Error::Damaged), 0), "{why}");
    }

    // This one is copied, and this way of measuring sees it.
    let (error, used) = read(&harmless);
    assert_eq!(error, Some(Error::Damaged));
    if cfg!(target_arch = "wasm32") {
        assert!(used >= large, "used {used} bytes");
    }
}
