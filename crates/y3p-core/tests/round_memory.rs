//! Alone in its binary: see `memory/mod.rs`.

#![allow(clippy::arithmetic_side_effects, clippy::unwrap_used)]

mod memory;

use y3p_core::crypto::HashSetting;
use y3p_core::limits::MAX_UPLOAD_BYTES;
use y3p_core::{
    Answers, ClockReport, DeviceId, Edit, EntryType, HistoryField, NewHeader, NewVault,
    RoundOutcome, Stamp, StoredFile, ToSave, Vault, decode_body, encode_body, open_file, seal_file,
};

use crate::memory::{Counter, memory_bytes};

#[cfg(target_arch = "wasm32")]
use wasm_bindgen_test::wasm_bindgen_test as test;

/// 16 devices with the largest file that can be uploaded. All files are in memory,
/// because the client gives them all, but the contents of only one at a time.
#[test]
fn round_with_16_large_files() {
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
    let mut entries = vec![];
    for _ in 0..63 {
        let notes = Edit::Notes("x".repeat(64 * 1024).into());
        let entry = vault.add_entry(env, EntryType::Password, vec![notes]);
        entries.push(entry.unwrap());
    }

    // The same contents by 15 other devices, each with a password of its own.
    let own = vault.seal(env, None).unwrap();
    let saved = vault.seal(env, Some(&own)).unwrap();
    vault.confirm_saved(&saved).unwrap();
    let own = own.file;
    let (header, body) = open_file(&own, vault.key(), None).unwrap();
    let (mut shared, notes) = decode_body(&body, 1, vault.device()).unwrap();
    drop(body);
    let mut files = vec![(vault.device(), own)];
    for (entry, number) in entries[..15].iter().zip(1..) {
        let device = DeviceId([number; 8]);
        let stamp = || {
            Ok(Stamp {
                tick: 1 << 62,
                device,
            })
        };
        let before = shared.entries[entry].clone();
        let password = Edit::Password("new".to_owned().into());
        shared.edit(*entry, &mut { stamp }, vec![password]).unwrap();
        let header = NewHeader {
            min_reader: 1,
            vault: vault.id(),
            device,
            sequence: 1,
            slots: header.slots.clone(),
        };
        let body = encode_body(&shared, &notes, device).unwrap();
        files.push((device, seal_file(env, &header, vault.key(), &body).unwrap()));
        shared.entries.insert(*entry, before);
    }
    drop(shared);
    let sizes = files.iter().map(|(_, file)| file.len());
    let blocks = 3 * 32 * 1024;
    assert!(sizes.clone().all(|size| size <= MAX_UPLOAD_BYTES));
    assert!(sizes.clone().all(|size| size > MAX_UPLOAD_BYTES - blocks));

    let before = memory_bytes();
    let stored: Vec<_> = files
        .iter()
        .map(|(device, bytes)| StoredFile {
            device: *device,
            bytes,
        })
        .collect();
    let round = vault.prepare_round(env, &stored, None, Answers::default());
    let mut round = round.unwrap();
    assert_eq!(*round.outcome(), RoundOutcome::Complete);
    // The vault did not mark its own file as uploaded, and saved another one since. So it
    // takes a new id as well.
    let to_save = vault.finish_round(&mut round, Some(&saved)).unwrap();
    assert!(matches!(to_save, ToSave::AsNewDevice { .. }));
    assert!(vault.seal(env, Some(&saved)).is_ok());
    for entry in &entries[..15] {
        let versions = vault.reveal(*entry, HistoryField::Password).unwrap();
        assert_eq!(*versions[0].value, "new");
    }

    let used = memory_bytes();
    let round = used - before;
    assert!(
        used <= 144 * 1024 * 1024,
        "used {used} bytes, {round} of them in the round"
    );
}
