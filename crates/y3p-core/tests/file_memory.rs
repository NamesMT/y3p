//! Alone in its binary: see `memory/mod.rs`.

#![allow(clippy::arithmetic_side_effects, clippy::unwrap_used)]

mod memory;

use y3p_core::crypto::VaultKey;
use y3p_core::limits::MAX_LOCAL_FILE_BYTES;
use y3p_core::{DeviceId, Error, NewHeader, Slots, VaultId, open_file, read_header, seal_file};

use crate::memory::{Zeros, memory_bytes};

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

/// Room for the slots, padding and rounding.
const LITTLE: usize = 256 * 1024;

/// A password slot, an empty recovery slot, and an unknown one of this type.
fn slots(unknown: u8, length: u32) -> Slots {
    let mut bytes = Vec::new();
    for (kind, length) in [(1, 153), (2, 0), (unknown, length)] {
        bytes.push(kind);
        bytes.extend([0; 16]);
        bytes.extend(1_u64.to_be_bytes());
        bytes.extend([0; 8]);
        bytes.extend(length.to_be_bytes());
        bytes.resize(bytes.len() + usize::try_from(length).unwrap(), 1);
    }
    Slots::from_bytes(&bytes).unwrap()
}

/// What a call gives, and how much memory it needed beyond what there was.
fn measure<T>(call: impl FnOnce() -> T) -> (T, usize) {
    let before = memory_bytes();
    let result = call();
    (result, memory_bytes() - before)
}

#[test]
fn a_large_file_is_copied_once() {
    let key = VaultKey::from_bytes(&[1; 32]).unwrap();
    let mut header = NewHeader {
        min_reader: 1,
        vault: VaultId([0; 16]),
        device: DeviceId([0; 8]),
        sequence: 1,
        slots: (3..23).fold(Slots::default(), |merged, unknown| {
            merged.merge(&slots(unknown, 200 * 1024))
        }),
    };

    // Merging gave slots of 4 MB together. They are refused before they are
    // copied.
    let result = measure(|| seal_file(&mut Zeros, &header, &key, b""));
    assert_eq!(result, (Err(Error::TooLarge), 0));
    header.slots = slots(3, 0);

    let large = vec![7; MAX_LOCAL_FILE_BYTES + 1];

    // Refused before anything is reserved: the result or the file is too long,
    // or the length of the slots is.
    let result = measure(|| seal_file(&mut Zeros, &header, &key, &large));
    assert_eq!(result, (Err(Error::TooLarge), 0));
    let result = measure(|| open_file(&large, &key, None).err());
    assert_eq!(result, (Some(Error::TooLarge), 0));
    let mut hostile = vec![1; 101];
    hostile[..7].clone_from_slice(b"Y3PV\0\x01\x01");
    hostile[97..].fill(0xff);
    let result = measure(|| read_header(&hostile));
    assert_eq!(result, (Err(Error::TooLarge), 0));

    // 511 blocks: the largest body that fits.
    let body = &large[..511 * 32_768 - 4];
    let copy = if cfg!(target_arch = "wasm32") {
        body.len()..body.len() + LITTLE
    } else {
        0..1
    };
    let (file, used) = measure(|| seal_file(&mut Zeros, &header, &key, body).unwrap());
    assert!(copy.contains(&used), "sealing used {used} bytes");
    let ((_, opened), used) = measure(|| open_file(&file, &key, None).unwrap());
    assert!(copy.contains(&used), "opening used {used} bytes");
    assert!(**opened == *body);
}
