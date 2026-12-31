//! Opening files: one file, or the first of several whose key can be found
//! (section 6 of the format).

use crate::lock::VaultHash;
use std::cmp::Reverse;

use super::Vault;
use crate::body::READER_VERSION;
use crate::crypto::{LockKey, MasterPassword, RecoveryCode, SecretKey, VaultKey};
use crate::file::open_body;
use crate::limits::MAX_UPLOAD_BYTES;
use crate::slots::{password_keys, recovery_keys};
use crate::{
    DeviceId, Error, Header, Lock, Notes, Shared, Slot, Slots, Stamp, VaultId, decode_body,
    open_file, read_header,
};

/// How many files the search tries.
const MAX_FILES: usize = 64;

/// How many password slots the search opens. Each takes one run of Argon2id.
const MAX_PASSWORD_SLOTS: usize = 16;

/// What a vault is opened with.
#[derive(Clone, Copy)]
pub enum Credential<'a> {
    /// The master password as it was typed.
    Password {
        password: &'a str,
        secret: &'a SecretKey,
    },
    Recovery(&'a RecoveryCode),
    /// The key itself, if the client holds it.
    Key(&'a VaultKey),
}

/// Shows that the user has just given the master password or the recovery kit of this vault.
/// Only [`Vault::approve`] makes one, never from the key of the vault, and it is good for one
/// change. So whoever finds an open vault can't use this core to lock the owner out, or to let
/// another device in.
///
/// It has the lock key, because the credential gives that too.
#[derive(Debug)]
#[must_use]
pub struct Approval {
    vault: VaultHash,
    lock: LockKey,
    /// Given by the master password that opens this vault now.
    by_password: bool,
}

impl Approval {
    /// Uses it up, and gives the lock key.
    pub(super) fn check(self, vault: &Vault) -> Result<LockKey, Error> {
        if self.vault == vault.hash() {
            Ok(self.lock)
        } else {
            Err(Error::WrongPlace)
        }
    }

    /// Whether the user knows the master password. A kit or an old password does not show that.
    pub(super) fn is_by_password(&self) -> bool {
        self.by_password
    }

    /// For one action of the user on locked entries.
    pub fn into_lock(self) -> Lock {
        Lock {
            vault: self.vault,
            key: self.lock,
        }
    }

    /// For tests of something else, in a vault with the lock key of the example.
    #[cfg(any(test, feature = "test-tools"))]
    pub fn for_tests(vault: &Vault) -> Self {
        Self {
            vault: vault.hash(),
            lock: crate::test_tools::example_lock(),
            by_password: true,
        }
    }
}

impl Vault {
    /// Checks the master password or the recovery kit, before a change that needs it.
    ///
    /// `old`: a file of this vault that is kept because another device changed the password or
    /// the kit since. Then what opened that file is enough. Otherwise only what opens this vault.
    /// The core takes any earlier file, so the client gives only the one that it kept itself, and
    /// none once the user has shown the new password or kit.
    ///
    /// `WrongCredential` if it is wrong, and always for [`Credential::Key`]: whoever has the
    /// vault open has that. Runs Argon2id once for a password.
    pub fn approve(
        &self,
        credential: Credential<'_>,
        old: Option<&[u8]>,
    ) -> Result<Approval, Error> {
        if matches!(credential, Credential::Key(_)) {
            return Err(Error::WrongCredential);
        }
        let by_password = matches!(credential, Credential::Password { .. }) && old.is_none();
        let keys = if let Some(file) = old {
            let credential = Prepared::new(credential)?;
            let header = read_header(file)?;
            // Every device can have made it. Before the slow part.
            let place = Some((self.id, header.device));
            let opened = open_prepared(file, header, place, &credential)?;
            (opened.key, opened.lock)
        } else {
            let credential = Prepared::new(credential)?;
            credential.keys(self.id, credential.slot(&self.slots))?
        };
        self.check_key(&keys.0)?;
        Ok(Approval {
            vault: self.hash(),
            lock: keys.1.ok_or(Error::WrongCredential)?,
            by_password,
        })
    }
}

/// A file in storage, and the device id under which it is stored.
///
/// One over 4 MiB is not opened, and only its first bytes say how it is reported. So a
/// client can stop a download right after 4 MiB, and give what it has.
#[derive(Clone, Copy)]
pub struct StoredFile<'a> {
    pub device: DeviceId,
    pub bytes: &'a [u8],
}

/// A credential in the form that opens slots.
pub(super) enum Prepared<'a> {
    Password(MasterPassword, &'a SecretKey),
    Recovery(&'a RecoveryCode),
    Key(&'a VaultKey),
}

impl<'a> Prepared<'a> {
    pub(super) fn new(credential: Credential<'a>) -> Result<Self, Error> {
        Ok(match credential {
            Credential::Password { password, secret } => {
                Self::Password(MasterPassword::new(password)?, secret)
            }
            Credential::Recovery(code) => Self::Recovery(code),
            Credential::Key(key) => Self::Key(key),
        })
    }

    /// The slot that it opens. A held key needs none.
    pub(super) fn slot<'s>(&self, slots: &'s Slots) -> Option<&'s Slot> {
        match self {
            Self::Password(..) => slots.password(),
            Self::Recovery(_) => slots.recovery(),
            Self::Key(_) => None,
        }
    }

    /// The vault key, from the slot that [`Prepared::slot`] gave.
    pub(super) fn vault_key(&self, vault: VaultId, slot: Option<&Slot>) -> Result<VaultKey, Error> {
        self.keys(vault, slot).map(|(key, _)| key)
    }

    /// Both keys from it. A held vault key gives only itself.
    fn keys(
        &self,
        vault: VaultId,
        slot: Option<&Slot>,
    ) -> Result<(VaultKey, Option<LockKey>), Error> {
        let keys = match (self, slot) {
            (Self::Password(password, secret), Some(slot)) => {
                password_keys(vault, slot, password, secret)
            }
            (Self::Recovery(code), Some(slot)) => recovery_keys(vault, slot, code),
            (Self::Key(key), _) => return Ok((VaultKey::from_bytes(key.as_bytes())?, None)),
            // Every header that can be read has both slots.
            (_, None) => Err(Error::Damaged),
        }?;
        Ok((keys.vault, Some(keys.lock)))
    }
}

/// A genuine file, open.
pub(super) struct Opened {
    pub header: Header,
    pub key: VaultKey,
    /// Only for an [`Approval`] or a [`Lock`](crate::Lock). Everything else drops it.
    pub lock: Option<LockKey>,
    pub shared: Shared,
    pub notes: Notes,
}

/// "Opening one file" in section 6 of the format. A backup has no expected place.
pub(super) fn open_one(
    bytes: &[u8],
    place: Option<(VaultId, DeviceId)>,
    credential: Credential<'_>,
) -> Result<Opened, Error> {
    let credential = Prepared::new(credential)?;
    open_prepared(bytes, read_header(bytes)?, place, &credential)
}

/// The rest of [`open_one`]. `header` is that of the file.
fn open_prepared(
    bytes: &[u8],
    header: Header,
    place: Option<(VaultId, DeviceId)>,
    credential: &Prepared<'_>,
) -> Result<Opened, Error> {
    // Before the slow part.
    header.check_place(place)?;
    let (key, lock) = credential.keys(header.vault, credential.slot(&header.slots))?;
    let body = open_body(bytes, &header, &key)?;
    let (shared, notes) = decode_body(&body, header.min_reader, header.device)?;
    Ok(Opened {
        header,
        key,
        lock,
        shared,
        notes,
    })
}

/// A file that the search can try.
struct Candidate<'a> {
    file: StoredFile<'a>,
    /// The one that fits the credential. Files with the same one are a group.
    slot: Option<Slot>,
    /// Whether it has the slots that the pairing code names.
    expected: bool,
}

impl Candidate<'_> {
    /// Groups go by this, the greatest first.
    fn slot_order(&self) -> Option<(Stamp, &[u8])> {
        let slot = self.slot.as_ref();
        slot.map(|slot| (slot.stamp, &slot.contents[..]))
    }

    fn same_group(&self, other: &Self) -> bool {
        self.slot == other.slot
    }
}

/// Finds the vault key for a new device, and the slot that it was in (none if the
/// credential is the key) ("Finding the key among several files",
/// section 6 of the format). Any file can be forged, so one that does not open
/// never stops the search, and at most 16 password slots and 64 files are tried.
///
/// `slots` is the slots fingerprint in the pairing code: files with those slots
/// are tried first. If there is none, a credential that opens nothing gives
/// `StorageChanged`. Two files of one device give `InvalidValue`, and no file that
/// could belong to this vault gives `NotFound`.
///
/// The credential can fit only an older slot than the one that counts after all
/// files are merged. The caller checks that (section 10 of merging, step 4).
pub(super) fn find_key(
    vault: VaultId,
    files: &[StoredFile<'_>],
    credential: Credential<'_>,
    slots: Option<[u8; 32]>,
) -> Result<(VaultKey, Option<Slot>), Error> {
    let mut devices: Vec<_> = files.iter().map(|file| file.device).collect();
    devices.sort_unstable();
    if !devices.is_sorted_by(|a, b| a < b) {
        return Err(Error::InvalidValue);
    }
    let credential = Prepared::new(credential)?;

    let mut candidates = vec![];
    let can_be_uploaded = |file: &&StoredFile<'_>| file.bytes.len() <= MAX_UPLOAD_BYTES;
    for file in files.iter().filter(can_be_uploaded) {
        let header = read_header(file.bytes);
        let header = header.and_then(|header| {
            header.check_place(Some((vault, file.device)))?;
            Ok(header)
        });
        match header {
            Ok(header) => candidates.push(Candidate {
                file: *file,
                slot: credential.slot(&header.slots).cloned(),
                expected: slots.is_some_and(|slots| slots == header.slots.fingerprint()),
            }),
            Err(Error::OutOfMemory) => return Err(Error::OutOfMemory),
            Err(_) => {}
        }
    }
    if candidates.is_empty() {
        return Err(Error::NotFound);
    }

    // Steps 4 and 5: which files are tried, in which order.
    candidates.sort_by(|a, b| {
        let by_slot = b.slot_order().cmp(&a.slot_order());
        let by_expected = b.expected.cmp(&a.expected);
        by_slot
            .then(by_expected)
            .then(a.file.device.cmp(&b.file.device))
    });
    let mut groups: Vec<_> = candidates.chunk_by(Candidate::same_group).collect();
    // The expected files of a group are its first ones. This keeps the order of
    // all others.
    groups.sort_by_key(|group| Reverse(group.first().is_some_and(|file| file.expected)));
    let files = groups.into_iter().flatten().take(MAX_FILES);
    let kept: Vec<&Candidate<'_>> = files.collect();
    let most_slots = match credential {
        Prepared::Password(..) => MAX_PASSWORD_SLOTS,
        _ => MAX_FILES,
    };
    let groups = || kept.chunk_by(|a, b| a.same_group(b));
    let left_out = kept.len() < candidates.len() || groups().count() > most_slots;

    let (mut newer, mut matched) = (false, false);
    let mut tried: Vec<VaultKey> = vec![];
    for group in groups().take(most_slots) {
        let slot = group.first().and_then(|file| file.slot.as_ref());
        let key = match credential.vault_key(vault, slot) {
            Ok(key) => key,
            // The check value matched, but the slot was changed.
            Err(Error::Damaged) => {
                matched = true;
                continue;
            }
            Err(Error::WrongCredential) => continue,
            // Only a later version can open it, and the credential can be right.
            Err(Error::NeedsNewerVersion) => {
                newer = true;
                continue;
            }
            Err(error) => return Err(error),
        };
        matched = true;
        // The same key would fail again, and copy every file once more.
        if tried.iter().any(|other| other.as_bytes() == key.as_bytes()) {
            continue;
        }
        for candidate in &kept {
            match try_file(vault, &candidate.file, &key) {
                Ok(()) => return Ok((key, slot.cloned())),
                Err(Error::NeedsNewerVersion) => newer = true,
                Err(Error::OutOfMemory) => return Err(Error::OutOfMemory),
                Err(_) => {}
            }
        }
        tried.push(key);
    }
    Err(if newer {
        Error::NeedsNewerVersion
    } else if left_out {
        Error::TooLarge
    } else if matched {
        Error::Damaged
    } else if slots.is_some() && !candidates.iter().any(|file| file.expected) {
        // The writer of the pairing code saw other files, so nobody knows whether the
        // credential is wrong.
        Error::StorageChanged
    } else {
        Error::WrongCredential
    })
}

/// Whether this version can read all of a file with this key.
fn try_file(vault: VaultId, file: &StoredFile<'_>, key: &VaultKey) -> Result<(), Error> {
    let (header, body) = open_file(file.bytes, key, Some((vault, file.device)))?;
    if header.min_reader > READER_VERSION {
        return Err(Error::NeedsNewerVersion);
    }
    decode_body(&body, header.min_reader, header.device).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::{Credential, StoredFile, find_key};
    use crate::cbor::Value;
    use crate::crypto::{HashSetting, MasterPassword, RecoveryCode, SecretKey, VaultKey};
    use crate::limits::MAX_UPLOAD_BYTES;
    use crate::test_tools::argon2id_runs;
    use crate::testing::{BODY, at, example_slots, hex, with_lock};
    use crate::vault::testing::{Machine, PASSWORD, code, key, place, secret};
    use crate::vault::testing::{Other, example};
    use crate::{
        DeviceId, Error, Field, NewHeader, Notes, OtherCopy, Shared, Slots, VaultId, decode_body,
        encode_body, seal_file,
    };
    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    /// The `number`th device: ascending in byte order.
    fn device(number: u64) -> DeviceId {
        DeviceId(number.to_be_bytes())
    }

    /// The example's contents.
    fn contents() -> (Shared, Notes) {
        decode_body(&hex(BODY), 1, place().1).unwrap()
    }

    /// A file of the example's vault, by another device.
    fn file_with(number: u64, min_reader: u16, slots: Slots, key: &VaultKey) -> Vec<u8> {
        let (shared, notes) = contents();
        let body = encode_body(&shared, &notes, device(number)).unwrap();
        file_of(number, min_reader, slots, key, &body)
    }

    fn file_of(number: u64, min_reader: u16, slots: Slots, key: &VaultKey, body: &[u8]) -> Vec<u8> {
        let header = NewHeader {
            min_reader,
            vault: place().0,
            device: device(number),
            sequence: 1,
            slots,
        };
        seal_file(&mut Machine::at(0), &header, key, body).unwrap()
    }

    /// A genuine file.
    fn good(number: u64, slots: Slots) -> Vec<u8> {
        file_with(number, 1, slots, &key())
    }

    /// The example's slots, with the password slot changed in its bytes: the
    /// stamp at 17, the setting at 37, the wrapped key at 110, the check at 158.
    fn forged(change: impl FnOnce(&mut [u8])) -> Slots {
        let mut bytes = example_slots().to_bytes();
        change(&mut bytes);
        Slots::from_bytes(&bytes).unwrap()
    }

    /// The example's slots with this tick in the password slot. It no longer opens
    /// there, because the stamp is authenticated.
    fn raised(tick: u64) -> Slots {
        forged(|bytes| bytes[17..25].clone_from_slice(&tick.to_be_bytes()))
    }

    /// The example's slots with a new password slot at this tick.
    fn with_password(tick: u64, password: &str, key: &VaultKey) -> Slots {
        let mut slots = example_slots();
        slots
            .set_password(
                &mut Machine::at(0),
                place().0,
                at(device(9), tick),
                &MasterPassword::new(password).unwrap(),
                &secret(),
                with_lock(key),
                HashSetting::LowMemory,
            )
            .unwrap();
        slots
    }

    /// A tick after those of the example.
    const LATER: u64 = 1 << 60;

    /// The result, and how often Argon2id ran.
    fn search(
        files: &[(u64, Vec<u8>)],
        credential: Credential<'_>,
        expected: Option<[u8; 32]>,
    ) -> (Result<Vec<u8>, Error>, u64) {
        let files: Vec<_> = files
            .iter()
            .map(|(number, bytes)| StoredFile {
                device: device(*number),
                bytes,
            })
            .collect();
        let runs = argon2id_runs();
        let key = find_key(place().0, &files, credential, expected);
        let key = key.map(|(key, _)| key.as_bytes().to_vec());
        (key, argon2id_runs() - runs)
    }

    fn by_password<'a>(password: &'a str, secret: &'a SecretKey) -> Credential<'a> {
        Credential::Password { password, secret }
    }

    fn found() -> Result<Vec<u8>, Error> {
        Ok(key().as_bytes().to_vec())
    }

    #[test]
    fn each_credential_finds_the_key() {
        let files = [(1, good(1, example_slots())), (2, good(2, example_slots()))];
        let (secret, code, key) = (secret(), code(), key());
        let password = by_password(PASSWORD, &secret);
        assert_eq!(search(&files, password, None), (found(), 1));
        assert_eq!(
            search(&files, Credential::Recovery(&code), None),
            (found(), 0)
        );
        assert_eq!(search(&files, Credential::Key(&key), None), (found(), 0));

        // Files with the same slot need one run for all.
        let wrong = by_password("wrong password", &secret);
        let refused = Err(Error::WrongCredential);
        assert_eq!(search(&files, wrong, None), (refused.clone(), 1));
        let other = RecoveryCode::from_bytes(&[7; 16]).unwrap();
        assert_eq!(
            search(&files, Credential::Recovery(&other), None),
            (refused, 0)
        );
        let other = VaultKey::from_bytes(&[7; 32]).unwrap();
        assert_eq!(
            search(&files, Credential::Key(&other), None),
            (Err(Error::Damaged), 0)
        );
        let short = by_password("abc", &secret);
        assert_eq!(
            search(&files, short, None),
            (Err(Error::PasswordTooShort), 0)
        );
    }

    #[test]
    fn either_password_of_two_different_slots_is_found() {
        let files = [
            (1, good(1, example_slots())),
            (2, good(2, with_password(LATER, "new password", &key()))),
        ];
        let secret = secret();
        // The newer slot is opened first.
        let new = by_password("new password", &secret);
        assert_eq!(search(&files, new, None), (found(), 1));
        let old = by_password(PASSWORD, &secret);
        assert_eq!(search(&files, old, None), (found(), 2));
        let wrong = by_password("wrong password", &secret);
        assert_eq!(
            search(&files, wrong, None),
            (Err(Error::WrongCredential), 2)
        );
    }

    #[test]
    fn empty_recovery_slots_are_passed_over() {
        let mut strict = example_slots();
        strict
            .set_recovery(
                &mut Machine::at(0),
                place().0,
                at(device(9), LATER),
                None,
                with_lock(&key()),
            )
            .unwrap();
        let code = code();
        let code = Credential::Recovery(&code);
        let new = (1, good(1, strict));
        let result = search(std::slice::from_ref(&new), code, None);
        assert_eq!(result.0, Err(Error::WrongCredential));
        let result = search(&[new, (2, good(2, example_slots()))], code, None);
        assert_eq!(result.0, found());
    }

    /// Whatever someone without the key puts in storage, the genuine file is
    /// found after it.
    #[test]
    fn forged_files_do_not_stop_the_search() {
        let secret = secret();
        let credential = by_password(PASSWORD, &secret);
        let genuine = good(5, example_slots());
        let stranger = VaultKey::from_bytes(&[7; 32]).unwrap();
        let random = forged(|bytes| {
            bytes[17..25].clone_from_slice(&LATER.to_be_bytes());
            bytes[38..222].fill(0x5a);
        });
        let flipped = forged(|bytes| bytes[110] ^= 1);
        for (what, slots, alone, runs) in [
            ("random slot", random, Error::WrongCredential, 2),
            ("raised stamp", raised(LATER), Error::Damaged, 2),
            // Equal stamps: the greater contents go first.
            ("flipped wrapped key", flipped, Error::Damaged, 2),
            ("genuine slots", example_slots(), Error::Damaged, 1),
        ] {
            let bad = (1, file_with(1, 1, slots, &stranger));
            let result = search(std::slice::from_ref(&bad), credential, None);
            assert_eq!(result, (Err(alone), 1), "{what}");
            let result = search(&[bad, (5, genuine.clone())], credential, None);
            assert_eq!(result.0, found(), "{what}");
            assert!((1..=runs).contains(&result.1), "{what}");
        }
    }

    /// None of these is hashed.
    #[test]
    fn files_in_the_wrong_place_are_dropped_first() {
        let secret = secret();
        let credential = by_password(PASSWORD, &secret);
        let nothing = (Err(Error::NotFound), 0);
        assert_eq!(search(&[], credential, None), nothing);
        let elsewhere = (2, good(1, example_slots()));
        let mut other_vault = good(3, example_slots());
        other_vault[7] ^= 1;
        let mut other_format = good(4, example_slots());
        other_format[5] ^= 1;
        let cut = good(5, example_slots())[..1000].to_vec();
        let mut files = vec![
            elsewhere,
            (3, other_vault),
            (4, other_format),
            (5, cut),
            (6, vec![]),
        ];
        assert_eq!(search(&files, credential, None), nothing);
        files.push((7, good(7, example_slots())));
        assert_eq!(search(&files, credential, None), (found(), 1));
        // Their number does not count either.
        files.extend((10..80).map(|number| (number, vec![])));
        let wrong = by_password("wrong password", &secret);
        assert_eq!(
            search(&files, wrong, None),
            (Err(Error::WrongCredential), 1)
        );
    }

    #[test]
    fn device_has_one_file() {
        let file = good(1, example_slots());
        let key = key();
        for second in [file.clone(), vec![]] {
            let files = [(1, file.clone()), (2, vec![]), (1, second)];
            let result = search(&files, Credential::Key(&key), None);
            assert_eq!(result.0, Err(Error::InvalidValue));
        }
    }

    #[test]
    fn at_most_16_password_slots_are_opened() {
        let secret = secret();
        let credential = by_password(PASSWORD, &secret);
        // 16 wrong ones, newer than the genuine slot.
        let forged = |count: u64| -> Vec<(u64, Vec<u8>)> {
            let file = |number: u64| {
                let slots = forged(|bytes| {
                    bytes[17..25].clone_from_slice(&(LATER + number).to_be_bytes());
                    bytes[37] = 2;
                });
                (number, good(number, slots))
            };
            (100..100 + count).map(file).collect()
        };
        let genuine = (1, good(1, example_slots()));

        let mut files = forged(15);
        files.push(genuine.clone());
        assert_eq!(search(&files, credential, None), (found(), 16));
        let mut files = forged(16);
        files.push(genuine);
        assert_eq!(search(&files, credential, None), (Err(Error::TooLarge), 16));
        // Its slot is not opened, but a key from another group fits the file.
        files[15] = (115, good(115, with_password(LATER + 1, PASSWORD, &key())));
        assert_eq!(search(&files, credential, None), (found(), 16));
        // The slots that the pairing code expects go first.
        let expected = Some(example_slots().fingerprint());
        assert_eq!(search(&files, credential, expected), (found(), 1));
        // Opening a recovery slot is fast, so there is no such limit.
        let code = code();
        files[15] = (115, vec![]);
        let result = search(&files, Credential::Recovery(&code), None);
        assert_eq!(result, (found(), 0));
    }

    /// The key from the slot of one file opens another file, whose own slot is
    /// never tried.
    #[test]
    fn key_is_tried_on_the_files_of_all_groups() {
        let secret = secret();
        let stranger = VaultKey::from_bytes(&[7; 32]).unwrap();
        let mut files: Vec<_> = (100..115)
            .map(|number| (number, good(number, raised(LATER + number))))
            .collect();
        // The 16th group has the right slot in a file that does not open.
        files.push((
            1,
            file_with(
                1,
                1,
                with_password(LATER, "new password", &key()),
                &stranger,
            ),
        ));
        let last = with_password(1 << 59, "another password", &key());
        files.push((2, good(2, last)));
        // All others are damaged after the header.
        for (_, bytes) in &mut files[..15] {
            let end = bytes.len() - 1;
            bytes[end] ^= 1;
        }
        let result = search(&files, by_password("new password", &secret), None);
        assert_eq!(result, (found(), 16));
    }

    #[test]
    fn at_most_64_files_are_tried() {
        let (secret, key, code) = (secret(), key(), code());
        let stranger = VaultKey::from_bytes(&[7; 32]).unwrap();
        let damaged = file_with(1, 1, example_slots(), &stranger);
        let bad = |number: u64| {
            let mut bytes = damaged.clone();
            bytes[23..31].clone_from_slice(&number.to_be_bytes());
            (number, bytes)
        };
        for credential in [
            by_password(PASSWORD, &secret),
            Credential::Recovery(&code),
            Credential::Key(&key),
        ] {
            // In one group, by ascending device id.
            let mut files: Vec<_> = (1..=63).map(bad).collect();
            files.push((64, good(64, example_slots())));
            assert_eq!(search(&files, credential, None).0, found());
            files[63] = bad(64);
            assert_eq!(search(&files, credential, None).0, Err(Error::Damaged));
            files.push((65, good(65, example_slots())));
            assert_eq!(search(&files, credential, None).0, Err(Error::TooLarge));
            // The order in which they are given does not matter.
            files.reverse();
            assert_eq!(search(&files, credential, None).0, Err(Error::TooLarge));
        }
    }

    /// In one group the files with the expected slots go first, so another
    /// recovery slot decides here.
    #[test]
    fn expected_files_go_first() {
        let (secret, key) = (secret(), key());
        let mut slots = example_slots();
        slots
            .set_recovery(
                &mut Machine::at(0),
                place().0,
                at(device(9), LATER),
                None,
                with_lock(&key),
            )
            .unwrap();
        let expected = Some(slots.fingerprint());
        let genuine = (99, good(99, slots));
        let stranger = VaultKey::from_bytes(&[7; 32]).unwrap();
        let bad = file_with(1, 1, example_slots(), &stranger);
        let mut files: Vec<_> = (1..=64)
            .map(|number: u64| {
                let mut bytes = bad.clone();
                bytes[23..31].clone_from_slice(&number.to_be_bytes());
                (number, bytes)
            })
            .collect();
        files.push(genuine);
        for credential in [by_password(PASSWORD, &secret), Credential::Key(&key)] {
            let without = search(&files, credential, None);
            assert_eq!(without.0, Err(Error::TooLarge));
            assert_eq!(search(&files, credential, expected).0, found());
        }
    }

    #[test]
    fn a_thousand_forged_files_cause_16_runs() {
        let secret = secret();
        let mut files: Vec<_> = (0..1000_u64)
            .map(|number| {
                let slots = forged(|bytes| {
                    bytes[17..25].clone_from_slice(&(LATER + number).to_be_bytes());
                    bytes[158] ^= 1;
                });
                (number, good(number, slots))
            })
            .collect();
        let credential = by_password(PASSWORD, &secret);
        let result = search(&files, credential, None);
        assert_eq!(result, (Err(Error::TooLarge), 16));
        files.push((1000, good(1000, example_slots())));
        let expected = Some(example_slots().fingerprint());
        assert_eq!(search(&files, credential, expected), (found(), 1));
    }

    /// Only one password slot is allowed, so such a header is not even read.
    #[test]
    fn header_full_of_password_slots_causes_no_run() {
        let slot = example_slots().to_bytes()[..222].to_vec();
        let mut slots = vec![];
        for number in 0..1379_u16 {
            let mut slot = slot.clone();
            slot[1..3].clone_from_slice(&number.to_be_bytes());
            slots.extend(slot);
        }
        let genuine = good(1, example_slots());
        let length = u32::try_from(slots.len()).unwrap().to_be_bytes();
        let file = [&genuine[..97], &length, &slots, &genuine[101 + 427..]].concat();
        let secret = secret();
        let result = search(&[(1, file)], by_password(PASSWORD, &secret), None);
        assert_eq!(result, (Err(Error::NotFound), 0));
    }

    /// No file fits the pairing code, so storage gave other ones than the writer saw.
    #[test]
    fn code_for_other_files_is_not_a_wrong_password() {
        let (secret, key) = (secret(), key());
        let wrong = by_password("wrong password", &secret);
        let other_code = RecoveryCode::from_bytes(&[7; 16]).unwrap();
        let (good, expected) = (good(1, example_slots()), example_slots().fingerprint());
        let mut large = good.clone();
        large.resize(MAX_UPLOAD_BYTES + 1, 0);
        let other = with_password(LATER, "other", &key);
        let files = |second: &[u8]| {
            [
                (2, file_with(2, 1, other.clone(), &key)),
                (1, second.to_vec()),
            ]
        };
        for (files, code, error) in [
            (files(&good), None, Error::WrongCredential),
            (files(&good), Some(expected), Error::WrongCredential),
            (files(&good), Some([7; 32]), Error::StorageChanged),
            // The file that would fit cannot be read.
            (files(&large), Some(expected), Error::StorageChanged),
        ] {
            for credential in [wrong, Credential::Recovery(&other_code)] {
                assert_eq!(search(&files, credential, code).0, Err(error));
            }
        }
        // The errors before it stay.
        assert_eq!(search(&[], wrong, Some([7; 32])).0, Err(Error::NotFound));
        let stranger = VaultKey::from_bytes(&[7; 32]).unwrap();
        let files = files(&good);
        let held = Credential::Key(&stranger);
        assert_eq!(search(&files, held, Some([7; 32])).0, Err(Error::Damaged));
        let found = search(&files, Credential::Key(&key), Some([7; 32]));
        assert_eq!(found.0, self::found());
    }

    /// The largest file has 127 blocks of 32 KiB.
    #[test]
    fn files_over_4_mib_are_dropped_first() {
        let key = key();
        for (blocks, result) in [(127, found()), (128, Err(Error::NotFound))] {
            let (mut shared, notes) = contents();
            let filler = Value::Bytes(vec![7; blocks * 32_768 - 1000]);
            let filler = Field::Single(at(device(1), 1), filler);
            shared.settings.insert(99, filler);
            let body = encode_body(&shared, &notes, device(1)).unwrap();
            let file = file_of(1, 1, example_slots(), &key, &body);
            assert_eq!(file.len() > MAX_UPLOAD_BYTES, result.is_err());
            assert_eq!(search(&[(1, file)], Credential::Key(&key), None).0, result);
        }
    }

    /// The first reason in the list of step 7 that applies.
    #[test]
    fn reasons_have_an_order() {
        let (secret, key) = (secret(), key());
        let stranger = VaultKey::from_bytes(&[7; 32]).unwrap();
        let credential = by_password(PASSWORD, &secret);
        let newer = file_with(1, 2, example_slots(), &key);
        // A genuine file whose contents need a newer version.
        let (shared, notes) = contents();
        let mut body = encode_body(&shared, &notes, device(2)).unwrap().to_vec();
        body[0] = 0xa6;
        body.extend([6, 0]);
        let newer_contents = file_of(2, 1, example_slots(), &key, &body);
        let invalid = file_of(3, 1, example_slots(), &key, b"\xa0");
        let damaged = file_with(4, 1, example_slots(), &stranger);
        let too_many = |first: Vec<(u64, Vec<u8>)>| {
            let more = (100..165).map(|number| {
                let mut bytes = damaged.clone();
                bytes[23..31].clone_from_slice(&u64::to_be_bytes(number));
                (number, bytes)
            });
            first.into_iter().chain(more).collect::<Vec<_>>()
        };
        let newer = (1, newer);
        let newer_contents = (2, newer_contents);
        let invalid = (3, invalid);
        for (files, error) in [
            (too_many(vec![newer.clone()]), Error::NeedsNewerVersion),
            (
                too_many(vec![newer_contents.clone()]),
                Error::NeedsNewerVersion,
            ),
            (too_many(vec![invalid.clone()]), Error::TooLarge),
            (vec![invalid, (4, damaged.clone())], Error::Damaged),
        ] {
            for credential in [credential, Credential::Key(&key)] {
                assert_eq!(search(&files, credential, None).0, Err(error));
            }
        }
        // They do not stop the search either.
        let files = [newer, newer_contents, (9, good(9, example_slots()))];
        assert_eq!(search(&files, credential, None), (found(), 1));
    }

    /// Anybody can give the user a file, so nothing is hashed for one of another vault.
    #[test]
    fn a_file_of_another_vault_approves_nothing_and_costs_no_hash() {
        let vault = example();
        let secret = secret();
        let credential = |password| Credential::Password {
            password,
            secret: &secret,
        };
        let own = Other::new(device(9), 7);
        let other = own.file_for(1, VaultId([9; 16]), &key());
        let runs = argon2id_runs();
        let refused = vault.approve(credential(PASSWORD), Some(&other)).err();
        assert_eq!(refused, Some(Error::WrongPlace));
        // The credential itself comes first.
        let refused = vault.approve(credential("a"), Some(&other)).err();
        assert_eq!(refused, Some(Error::PasswordTooShort));
        assert_eq!(argon2id_runs(), runs);
        let approved = vault.approve(credential(PASSWORD), Some(&own.file()));
        assert!(approved.is_ok());
        assert_eq!(argon2id_runs(), runs + 1);
    }

    #[test]
    fn a_vault_key_gives_no_lock_key_whatever_the_file_is() {
        let file = Other::new(device(9), 7).file();
        let wrong = VaultKey::from_bytes(&[7; 32]).unwrap();
        let right = key();
        for (key, file) in [
            (&right, &file[..]),
            (&wrong, &file[..]),
            (&wrong, &file[..50]),
            (&right, &[]),
        ] {
            let refused = OtherCopy::open_lock(file, Credential::Key(key)).err();
            assert_eq!(refused, Some(Error::WrongCredential));
        }
    }
}
