//! Alone in its binary: see `memory/mod.rs`.

#![allow(clippy::arithmetic_side_effects, clippy::unwrap_used)]

mod memory;

use y3p_core::Error;
use y3p_core::cbor::decode;
use y3p_core::limits::MAX_LOCAL_FILE_BYTES;

use crate::memory::memory_bytes;

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

/// 16 arrays inside each other that each declare all but the first 80 bytes of
/// the largest file as items, then `filler`.
fn nested_counts(filler: u8) -> Vec<u8> {
    let count = u32::try_from(MAX_LOCAL_FILE_BYTES - 80).unwrap();
    let mut bytes = Vec::with_capacity(MAX_LOCAL_FILE_BYTES);
    for _ in 0..16 {
        bytes.push(0x9a);
        bytes.extend(count.to_be_bytes());
    }
    bytes.resize(MAX_LOCAL_FILE_BYTES, filler);
    bytes
}

#[test]
fn nested_counts_do_not_reserve_memory() {
    // Refused at the first item, and only after 4,000,000 items.
    for (filler, error) in [(0xff, Error::Damaged), (0x00, Error::TooLarge)] {
        let bytes = nested_counts(filler);
        let before = memory_bytes();
        assert_eq!(decode(&bytes), Err(error));
        let used = memory_bytes() - before;
        assert!(used <= 64 * 1024 * 1024, "used {used} bytes");
    }
}
