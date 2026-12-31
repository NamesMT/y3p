//! Vault files (sections 3 to 6 of the format).

use y3p_core::crypto::{MasterPassword, RecoveryCode, SecretKey, VaultKey, derive, seal};
use y3p_core::test_tools::{skip_argon2id, test_snapshot};
use y3p_core::{
    ClockReport, Credential, DeviceId, Error, NewHeader, Saved, SavedState, Slots, Vault, VaultId,
    read_header, seal_file, unwrap_password, unwrap_recovery,
};

use crate::contents::look_at;
use crate::world::{CODE, DEVICES, KEY, PASSWORD, VAULT};
use crate::{Input, Machine};

const BLOCK_BYTES: usize = 32 * 1024;
/// What both known slots end with: slot salt, nonce, wrapped key and check value.
const WRAPPED_BYTES: usize = 32 + 24 + 48 + 32;
/// Where a file has its salt and nonce, and after them the length of its slots.
const SALT_AT: usize = 41;
const SLOTS_LENGTH_AT: usize = 97;

/// A file that is written here by the format, and not by the core: also one that the core
/// would never write.
pub(crate) struct NewFile<'a> {
    pub min_reader: u16,
    pub vault: VaultId,
    pub device: DeviceId,
    pub sequence: u64,
    pub slots: &'a [u8],
}

impl NewFile<'_> {
    /// Everything before the encrypted body, with this salt and nonce.
    fn start(&self, random: &[u8]) -> Vec<u8> {
        let slots_length = u32::try_from(self.slots.len()).unwrap();
        [
            &b"Y3PV\0\x02\x01"[..],
            &self.vault.0,
            &self.device.0,
            &self.sequence.to_be_bytes(),
            &self.min_reader.to_be_bytes(),
            random,
            &slots_length.to_be_bytes(),
            self.slots,
        ]
        .concat()
    }

    /// Encrypts what should be the length of the contents, the contents and the padding.
    /// Salt and nonce are zero.
    fn seal_plain(&self, plain: &[u8]) -> Vec<u8> {
        let start = self.start(&[0; 32 + 24]);
        let info = [
            b"y3p/1/file",
            &self.vault.0[..],
            &self.device.0,
            &self.sequence.to_be_bytes(),
        ];
        let key = derive(&[&KEY], &[0; 32], &info);
        let sealed = seal(&key, &[0; 24], &start, plain).unwrap();
        [start, sealed].concat()
    }

    /// Encrypts these contents.
    pub fn seal(&self, contents: &[u8]) -> Vec<u8> {
        self.seal_plain(&pad(contents.len(), contents))
    }
}

/// A plain body that declares this length.
fn pad(length: usize, contents: &[u8]) -> Vec<u8> {
    let length = u32::try_from(length).unwrap();
    let mut plain = [&length.to_be_bytes(), contents].concat();
    plain.resize(plain.len().next_multiple_of(BLOCK_BYTES), 0);
    plain
}

pub(crate) fn key() -> VaultKey {
    VaultKey::from_bytes(&KEY).unwrap()
}

/// Slots with any contents, each with its right length.
fn slots_of_parts(mut input: Input<'_>) -> Vec<u8> {
    let mut slots = vec![];
    while !input.0.is_empty() {
        slots.push(input.byte());
        slots.extend([input.byte(); 16]);
        slots.extend(input.number::<8>().to_be_bytes());
        slots.extend([input.byte(); 8]);
        let contents = input.part();
        slots.extend(u32::try_from(contents.len()).unwrap().to_be_bytes());
        slots.extend(contents);
    }
    slots
}

/// The start of a file, or only slots for one. Gives whether it was accepted.
pub fn header(data: &[u8]) -> bool {
    skip_argon2id(true);
    let mut input = Input(data);
    let start = if input.byte() & 1 == 0 {
        input.0.to_vec()
    } else {
        let file = NewFile {
            min_reader: 1,
            vault: VAULT,
            device: DEVICES[0],
            sequence: 1,
            slots: &slots_of_parts(input),
        };
        file.start(&[0; 32 + 24])
    };
    let _ = read_header(&start);
    let bytes = [&start[..], &[0; BLOCK_BYTES + 16]].concat();
    let Ok(header) = read_header(&bytes) else {
        return false;
    };
    let file = NewFile {
        min_reader: header.min_reader,
        vault: header.vault,
        device: header.device,
        sequence: header.sequence,
        slots: &header.slots.to_bytes(),
    };
    assert!(bytes.starts_with(&file.start(&bytes[SALT_AT..SLOTS_LENGTH_AT])));
    assert_eq!(header.slots.merge(&header.slots), header.slots);

    // The search for the key opens slots before anything is authenticated.
    let password = MasterPassword::new(PASSWORD).unwrap();
    let secret = SecretKey::of(header.vault, &key());
    let code = RecoveryCode::from_bytes(&CODE).unwrap();
    let slot = header.slots.password().unwrap();
    let is_later = !matches!(slot.contents.first(), Some(1 | 2));
    assert!(is_later || slot.contents.len() == 1 + 16 + WRAPPED_BYTES);
    let with_password = unwrap_password(header.vault, slot, &password, &secret);
    let needs_newer = matches!(with_password, Err(Error::NeedsNewerVersion));
    assert_eq!(needs_newer, is_later);
    let slot = header.slots.recovery().unwrap();
    assert!([0, WRAPPED_BYTES].contains(&slot.contents.len()));
    let with_code = unwrap_recovery(header.vault, slot, &code);
    for key in [with_password, with_code] {
        let error = key.err();
        assert!(matches!(
            error,
            None | Some(Error::WrongCredential | Error::Damaged | Error::NeedsNewerVersion)
        ));
    }
    true
}

/// How the plain body of a sealed file differs from what a device writes.
pub(crate) const AS_WRITTEN: u8 = 0;
pub(crate) const OTHER_LENGTH: u8 = 1;
pub(crate) const OTHER_PADDING: u8 = 2;
pub(crate) const MORE_PADDING: u8 = 3;

/// A whole file, or parts of one that are sealed first. Gives whether the vault in it
/// opened.
pub fn open_file(data: &[u8]) -> bool {
    let mut input = Input(data);
    let is_sealed = input.byte() & 1 == 1;
    if !is_sealed {
        return open(input.0).is_ok();
    }

    let file = NewFile {
        min_reader: input.byte().into(),
        sequence: input.number::<8>(),
        vault: VaultId([1; 16]),
        device: DeviceId([2; 8]),
        slots: input.part(),
    };
    let (change, number) = (input.byte(), input.number::<4>());
    let contents = input.0;
    let mut plain = pad(contents.len(), contents);
    match change {
        OTHER_LENGTH => plain = pad(usize::try_from(number).unwrap(), contents),
        // If there is padding.
        OTHER_PADDING if plain.len() > 4 + contents.len() => {
            *plain.last_mut().unwrap() ^= number.to_be_bytes()[7];
        }
        MORE_PADDING => plain.resize(plain.len() + BLOCK_BYTES, 0),
        _ => {}
    }
    let bytes = file.seal_plain(&plain);
    let opened = open(&bytes);

    // Without the changes, only the contents can be wrong.
    let slots = Slots::from_bytes(file.slots);
    if file.min_reader > 0 && file.sequence > 0 && slots.is_ok() {
        let (_, body) = match y3p_core::open_file(&bytes, &key(), None) {
            Ok(opened) => opened,
            Err(error) => {
                assert_eq!(error, Error::Damaged);
                assert!((OTHER_LENGTH..=MORE_PADDING).contains(&change));
                return false;
            }
        };
        assert!(change == OTHER_LENGTH || **body == *contents);
    }
    opened.is_ok()
}

/// Opens a file, and everything in it as the saved vault of its device.
fn open(bytes: &[u8]) -> Result<(), Error> {
    let key = key();
    let (header, body) = y3p_core::open_file(bytes, &key, None)?;
    let place = (header.vault, header.device);
    let again = NewHeader {
        min_reader: header.min_reader,
        vault: header.vault,
        device: header.device,
        sequence: header.sequence,
        slots: header.slots,
    };
    let env = &mut Machine::giving(&bytes[SALT_AT..SLOTS_LENGTH_AT]);
    assert!(seal_file(env, &again, &key, &body).unwrap() == bytes);

    let saved = Saved {
        file: bytes.to_vec(),
        state: SavedState::default(),
    };
    let clock = ClockReport::default();
    let mut vault = Vault::unlock(env, &saved, place, Credential::Key(&key), clock)?;
    look_at(&test_snapshot(&vault).0);
    let _ = (vault.name(), vault.secret(), vault.kit(), vault.devices());
    assert_eq!(vault.is_read_only(), header.min_reader > 1);
    let sealed = vault.seal(env, Some(&saved));
    if vault.is_read_only() {
        assert_eq!(sealed, Err(Error::ReadOnly));
    } else if header.sequence == u64::MAX {
        assert_eq!(sealed, Err(Error::ClockExhausted));
    } else {
        reopen(&vault, &sealed.unwrap(), clock);
    }
    Ok(())
}

/// A sealed vault opens again, with everything in it.
pub(crate) fn reopen(vault: &Vault, sealed: &Saved, clock: ClockReport) {
    let place = (vault.id(), vault.device());
    let env = &Machine::new(&[]);
    let again = Vault::unlock(env, sealed, place, Credential::Key(vault.key()), clock);
    assert!(test_snapshot(&again.unwrap()) == test_snapshot(vault));
}
