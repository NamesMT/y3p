//! Alone in its binary: see `memory/mod.rs`.

#![allow(clippy::arithmetic_side_effects, clippy::unwrap_used)]

mod memory;

use y3p_core::crypto::HashSetting;
use y3p_core::limits::MAX_LOCAL_FILE_BYTES;
use y3p_core::{ClockReport, Credential, Edit, EntryType, Error, HistoryField, NewVault, Vault};

use crate::memory::{Counter, memory_bytes};

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

/// The contents and a file are in memory all the time. While sealing, two or
/// three more copies of 16 MiB are there for a moment.
#[test]
fn largest_vault_is_sealed_and_opened_again() {
    let env = &mut Counter(0);
    let new = NewVault {
        password: "horse-battery",
        setting: HashSetting::LowMemory,
        vault_name: "Home",
        device_name: "Laptop",
        kit: None,
    };
    let clock = ClockReport::default();
    let (mut vault, _) = Vault::create(env, &new, clock).unwrap();
    let place = (vault.id(), vault.device());
    let secret = vault.secret();

    let notes = "x".repeat(64 * 1024);
    let note = || vec![Edit::Notes(notes.clone().into())];
    let entries = 255;
    for _ in 0..entries {
        vault.add_entry(env, EntryType::Password, note()).unwrap();
    }
    let saved = vault.seal(env, None).unwrap();
    vault.confirm_saved(&saved).unwrap();
    assert!(saved.file.len() > MAX_LOCAL_FILE_BYTES - 64 * 1024);
    let one_more = vault.add_entry(env, EntryType::Password, note()).unwrap();
    let too_large = vault.seal(env, Some(&saved));
    assert_eq!(too_large.err(), Some(Error::TooLarge));
    vault.trash(env, one_more).unwrap();
    vault.erase(env, one_more).unwrap();
    assert!(vault.seal(env, Some(&saved)).is_ok());
    vault.lock();

    let credential = Credential::Password {
        password: new.password,
        secret: &secret,
    };
    let mut vault = Vault::unlock(env, &saved, place, credential, clock).unwrap();
    let list = vault.list();
    assert_eq!(list.len(), entries);
    for entry in list {
        let versions = vault.reveal(entry.id, HistoryField::Notes).unwrap();
        assert_eq!(*versions[0].value, notes);
    }
    assert!(vault.seal(env, Some(&saved)).is_ok());

    let used = memory_bytes();
    assert!(used <= 96 * 1024 * 1024, "used {used} bytes");
}
