//! Alone in its binary: see `memory/mod.rs`.

#![allow(clippy::arithmetic_side_effects)]

mod memory;

use y3p_core::crypto::{MasterPassword, SecretKey};
use y3p_core::{DeviceId, Error, Slot, SlotId, Stamp, VaultId, unwrap_password};

use crate::memory::memory_bytes;

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

#[test]
fn argon2_does_not_run_with_an_unknown_setting() {
    let open = |setting| {
        let mut contents = vec![7; 153];
        contents[0] = setting;
        let slot = Slot {
            kind: 1,
            id: SlotId([0; 16]),
            stamp: Stamp {
                tick: 1,
                device: DeviceId([0; 8]),
            },
            contents,
        };
        let password = MasterPassword::new("1234").unwrap();
        let secret = SecretKey::from_bytes(&[0; 16]).unwrap();
        let before = memory_bytes();
        let error = unwrap_password(VaultId([0; 16]), &slot, &password, &secret).err();
        (error, memory_bytes() - before)
    };

    for setting in (0..=u8::MAX).filter(|setting| ![1, 2].contains(setting)) {
        assert_eq!(
            open(setting),
            (Some(Error::NeedsNewerVersion), 0),
            "{setting}"
        );
    }

    // With setting 2 it does run, and this way of measuring sees it.
    let (error, used) = open(2);
    assert_eq!(error, Some(Error::WrongCredential));
    if cfg!(target_arch = "wasm32") {
        assert!(used >= 32 * 1024 * 1024, "used {used} bytes");
    }
}
