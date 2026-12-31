//! Alone in its binary: see `memory/mod.rs`.

#![allow(
    clippy::arithmetic_side_effects,
    clippy::string_slice,
    clippy::unwrap_used
)]

mod memory;

use y3p_core::crypto::{SecretKey, VaultKey};
use y3p_core::{
    DeviceId, Error, Pairing, Storage, VaultId, read_pairing, read_storage_update, write_pairing,
    write_storage_update,
};

use crate::memory::{Zeros, memory_bytes};

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

/// What Argon2id takes with the setting that needs less.
const LEAST_ARGON2_BYTES: usize = 32 * 1024 * 1024;

/// The error of a call, and whether it took enough memory for Argon2id.
fn measure<T>(call: impl FnOnce() -> Result<T, Error>) -> (Option<Error>, bool) {
    let before = memory_bytes();
    let error = call().err();
    (error, memory_bytes() - before >= LEAST_ARGON2_BYTES)
}

/// Bytes `Y3PC`, version, purpose 1, setting 1 and then zeros: 64 in all.
fn code(header: &str) -> String {
    format!("y3p-pair:{header}{}", "A".repeat(75))
}

#[test]
fn argon2_does_not_run_before_every_other_check() {
    let good = code("WTNQQwACAQE");
    let password = "00000-00000";
    let too_long = format!("{good}{}", "A".repeat(87_382));
    for (step, text, password, error) in [
        (2, "y3p-store:", password, Error::WrongCodeKind),
        (3, &good[1..], password, Error::UnknownFormat),
        (4, &too_long, password, Error::TooLarge),
        (5, &format!("{good}="), password, Error::Damaged),
        (6, &code("XTNQQ_8BAQE"), password, Error::UnknownFormat),
        (7, "y3p-pair:WTNQQwA", password, Error::Damaged),
        (8, &code("WTNQQwADAQE"), password, Error::UnknownFormat),
        (9, &good[..good.len() - 2], password, Error::Damaged),
        (10, &code("WTNQQwACAgE"), password, Error::WrongCodeKind),
        (11, &code("WTNQQwACAQM"), password, Error::Damaged),
        (12, &good, "00000-0000", Error::TypingMistake),
    ] {
        let result = measure(|| read_pairing(text, password));
        assert_eq!(result, (Some(error), false), "step {step}");
    }
    let update = measure(|| read_storage_update("y3p-store:", password, None));
    assert_eq!(update, (Some(Error::Damaged), false));
    let update = good.replace("pair:WTNQQwACAQE", "store:WTNQQwACAgE");
    let no_vault = measure(|| read_storage_update(&update, password, None));
    assert_eq!(no_vault, (Some(Error::NotFound), false));

    // Writers refuse first, too.
    let storage = |length| Storage::Server {
        address: "a".repeat(length).into(),
        device_code: String::new().into(),
    };
    let pairing = Pairing {
        vault: VaultId([0; 16]),
        secret: SecretKey::from_bytes(&[0; 16]).unwrap(),
        storage: storage(1),
        slots: [0; 32],
        devices: vec![(DeviceId([0; 8]), 0, [0; 8])],
    };
    let result = measure(|| write_pairing(&mut Zeros, &pairing));
    assert_eq!(result, (Some(Error::InvalidContents), false));
    let key = VaultKey::from_bytes(&[0; 32]).unwrap();
    let result =
        measure(|| write_storage_update(&mut Zeros, pairing.vault, &key, &storage(65_536)));
    assert_eq!(result, (Some(Error::TooLarge), false));

    // With the right form it does run, and this way of measuring sees it.
    let result = measure(|| read_pairing(&good, password));
    let measured = cfg!(target_arch = "wasm32");
    assert_eq!(result, (Some(Error::WrongCredential), measured));
}
