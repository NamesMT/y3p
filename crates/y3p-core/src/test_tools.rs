//! What only tests may use. The feature `test-tools` is off in a normal build.

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;

use crate::crypto::{Derived, HashSetting, MasterPassword, VaultKey, derive};
use crate::{DeviceId, Error, Notes, Pairing, Shared, Slots, Storage, Vault, VaultId, carry};

thread_local! {
    static ARGON2ID_RUNS: Cell<u64> = const { Cell::new(0) };
    static SKIP_ARGON2ID: Cell<bool> = const { Cell::new(false) };
    static TAKES_SHORTCUTS: Cell<bool> = const { Cell::new(false) };
    static DECODED: RefCell<Decoded> = const { RefCell::new(BTreeMap::new()) };
}

type Contents = (Shared, Notes);

/// What each body has in it, by what its header says about it.
type Decoded = BTreeMap<Vec<u8>, Vec<((u16, DeviceId), Contents)>>;

/// From now on, this thread decodes the same contents only once, pads files to 512 bytes
/// instead of 32 KiB, and skips Argon2id as [`skip_argon2id`] does. For tests that read the
/// same small files again and again. Forgets the contents from before.
///
/// Files that were made without this do not open with it, and the other way round. A thread
/// cannot stop it, and in WebAssembly all tests of a file share one: only for test files of
/// their own, never for unit tests.
pub fn take_shortcuts() {
    skip_argon2id(true);
    TAKES_SHORTCUTS.set(true);
    DECODED.take();
}

/// To how many bytes the body of a file is padded instead of this.
pub(crate) fn block_bytes(bytes: usize) -> usize {
    if TAKES_SHORTCUTS.get() {
        bytes >> 6
    } else {
        bytes
    }
}

/// Compares all bytes with those from before, so no other body ever gets the same result.
/// An error is found again every time.
pub(crate) fn decode_once(
    body: &[u8],
    header: (u16, DeviceId),
    decode: impl FnOnce() -> Result<Contents, Error>,
) -> Result<Contents, Error> {
    if !TAKES_SHORTCUTS.get() {
        return decode();
    }
    let known = DECODED.with_borrow(|decoded| {
        let mut known = decoded.get(body)?.iter();
        let found = known.find(|(of, _)| *of == header);
        found.map(|(_, contents)| contents.clone())
    });
    if let Some(contents) = known {
        return Ok(contents);
    }
    let contents = decode()?;
    DECODED.with_borrow_mut(|decoded| {
        let known = decoded.entry(body.to_vec()).or_default();
        known.push((header, contents.clone()));
    });
    Ok(contents)
}

/// How often this thread has run Argon2id.
pub fn argon2id_runs() -> u64 {
    ARGON2ID_RUNS.get()
}

/// While this is on, this thread hashes passwords in no time and without Argon2id. For
/// fuzzing and the simulator. What was sealed that way opens nowhere else.
pub fn skip_argon2id(skip: bool) {
    SKIP_ARGON2ID.set(skip);
}

/// A copy of everything in an open vault, to compare it with what should be there. Changing
/// it changes nothing in the vault.
pub fn test_snapshot(vault: &Vault) -> (Shared, Slots, Notes) {
    vault.parts()
}

/// The password as it is hashed: NFKC, as UTF-8.
pub fn password_bytes(password: &MasterPassword) -> Vec<u8> {
    password.as_bytes().to_vec()
}

/// The steps of reading a pairing code after the encrypted part was opened, for its CBOR.
/// They need no Argon2id.
pub fn pairing_from_contents(plain: &[u8]) -> Result<Pairing, Error> {
    carry::read_pairing_contents(plain)
}

/// The same for a storage update code.
pub fn storage_update_from_contents(plain: &[u8]) -> Result<(VaultId, Storage), Error> {
    carry::read_update_contents(plain)
}

/// What replaces Argon2id while it is skipped.
pub(crate) fn quick_hash(
    password: &[u8],
    salt: &[u8; 16],
    setting: HashSetting,
) -> Option<Derived> {
    let quick = || derive(&[password], salt, &[&[setting.byte()]]);
    SKIP_ARGON2ID.get().then(quick)
}

pub(crate) fn count_argon2id() {
    ARGON2ID_RUNS.set(ARGON2ID_RUNS.get().saturating_add(1));
}

/// The lock key of the example, which [`Approval::of`](crate::Approval::of) has.
#[allow(clippy::unwrap_used, clippy::missing_panics_doc)]
pub fn example_lock() -> crate::crypto::LockKey {
    let bytes: Vec<u8> = (0x40..0x60).collect();
    crate::crypto::LockKey::from_bytes(&bytes).unwrap()
}

/// As [`Vault::open_lock_with_passkey`], for a test vector that has no vault.
#[allow(clippy::missing_errors_doc)]
pub fn open_lock_of_vector(
    vault: VaultId,
    lock_secret: &[u8; 32],
    sealed: &[u8],
) -> Result<crate::crypto::LockKey, Error> {
    crate::vault::open_lock_key(vault, lock_secret, sealed)
}

/// A lock key that a test vector names.
#[allow(clippy::unwrap_used, clippy::missing_panics_doc)]
pub fn lock_of(vault: crate::VaultId, vault_key: &VaultKey, key: &[u8]) -> crate::Lock {
    let vault = crate::lock::VaultHash::of(vault, vault_key);
    let key = crate::crypto::LockKey::from_bytes(key).unwrap();
    crate::Lock { vault, key }
}

#[cfg(test)]
mod tests {
    use super::{argon2id_runs, password_bytes, skip_argon2id};
    use crate::crypto::{HashSetting, MasterPassword, argon2id};
    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    #[test]
    fn skipping_argon2id_hashes_quickly_until_it_ends() {
        let hash = |password: &[u8], salt, setting| argon2id(password, &[salt; 16], setting);
        let low = HashSetting::LowMemory;
        let slow = hash(b"1234", 1, low).unwrap();

        let runs = argon2id_runs();
        skip_argon2id(true);
        let quick = hash(b"1234", 1, low).unwrap();
        // Everything that Argon2id takes still counts.
        let others = [
            hash(b"1235", 1, low),
            hash(b"1234", 2, low),
            hash(b"1234", 1, HashSetting::Standard),
        ];
        let again = hash(b"1234", 1, low);
        skip_argon2id(false);
        assert_eq!(argon2id_runs(), runs);

        assert_ne!(quick, slow);
        assert_eq!(again.unwrap(), quick);
        assert!(others.iter().all(|other| other.as_ref() != Ok(&quick)));
        assert_eq!(hash(b"1234", 1, low).unwrap(), slow);
    }

    #[test]
    fn password_bytes_are_the_ones_that_are_hashed() {
        let password = MasterPassword::new("e\u{301}１２３").unwrap();
        assert_eq!(password_bytes(&password), "\u{e9}123".as_bytes());
    }
}
