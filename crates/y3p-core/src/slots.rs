//! Key slots (section 4 of the format, section 2 of the lock). Each holds the keys of the
//! vault, wrapped with one way of unlocking.

use std::collections::BTreeMap;
use std::fmt;

use ctutils::CtEq;
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

use crate::crypto::{
    Derived, FORMAT_VERSION, HashSetting, LABEL_PREFIX, LockKey, MasterPassword, RecoveryCode,
    SecretKey, VaultKey, argon2id, expand, extract, open, seal,
};
use crate::limits::{MAX_SLOTS_READ_BYTES, MAX_TICK};
use crate::{DeviceId, Env, Error, SlotId, Stamp, VaultId};

// Slot types. Every other one is unknown, and kept as it is.
const PASSWORD: u8 = 1;
const RECOVERY: u8 = 2;

/// A slot up to its contents: type, id, stamp and the length of the contents.
const SLOT_HEAD_BYTES: usize = 37;

/// The id of the only slot of each known type.
const ONLY_ID: SlotId = SlotId([0; 16]);

/// What a slot gives.
#[derive(Debug)]
pub(crate) struct Keys {
    pub vault: VaultKey,
    pub lock: LockKey,
}

/// What goes into a slot.
#[derive(Clone, Copy)]
pub struct KeysToWrap<'a> {
    pub vault: &'a VaultKey,
    pub lock: &'a LockKey,
}

/// One slot. Until the file it came in has been opened, it is hostile.
#[derive(Clone, PartialEq, Eq)]
pub struct Slot {
    pub kind: u8,
    pub id: SlotId,
    pub stamp: Stamp,
    pub contents: Vec<u8>,
}

/// The contents of a slot, by type.
enum Contents<'a> {
    Password {
        setting: HashSetting,
        hash_salt: &'a [u8; 16],
        wrapped: Wrapped<'a>,
    },
    /// Empty, or with a setting that this version does not know.
    LaterPassword,
    Recovery(Wrapped<'a>),
    NoRecovery,
    Unknown,
}

/// What the contents of both known types end with.
struct Wrapped<'a> {
    salt: &'a [u8; 32],
    nonce: &'a [u8; 24],
    keys: &'a [u8; 80],
    check: &'a [u8; 32],
}

impl fmt::Debug for Slot {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Slot")
            .field("kind", &self.kind)
            .field("id", &self.id)
            .field("stamp", &self.stamp)
            .finish_non_exhaustive()
    }
}

impl Slot {
    fn read(&self) -> Result<Contents<'_>, Error> {
        Contents::read(self.kind, self.id, self.stamp, &self.contents)
    }
}

impl<'a> Contents<'a> {
    /// Makes every check that needs no key, and gives `Damaged` if one fails.
    fn read(kind: u8, id: SlotId, stamp: Stamp, mut rest: &'a [u8]) -> Result<Self, Error> {
        if !(1..=MAX_TICK).contains(&stamp.tick) {
            return Err(Error::Damaged);
        }
        let contents = match kind {
            PASSWORD if !matches!(rest.first(), Some(1 | 2)) => {
                rest = &[];
                Self::LaterPassword
            }
            PASSWORD => {
                let [setting] = *take(&mut rest)?;
                Self::Password {
                    setting: HashSetting::from_byte(setting)?,
                    hash_salt: take(&mut rest)?,
                    wrapped: Wrapped::read(&mut rest)?,
                }
            }
            RECOVERY if rest.is_empty() => Self::NoRecovery,
            RECOVERY => Self::Recovery(Wrapped::read(&mut rest)?),
            _ => return Ok(Self::Unknown),
        };
        if id != ONLY_ID || !rest.is_empty() {
            return Err(Error::Damaged);
        }
        Ok(contents)
    }
}

impl<'a> Wrapped<'a> {
    fn read(rest: &mut &'a [u8]) -> Result<Self, Error> {
        Ok(Self {
            salt: take(rest)?,
            nonce: take(rest)?,
            keys: take(rest)?,
            check: take(rest)?,
        })
    }
}

/// The next `N` bytes, which it removes from `rest`.
pub(crate) fn take<'a, const N: usize>(rest: &mut &'a [u8]) -> Result<&'a [u8; N], Error> {
    let (bytes, after) = rest.split_first_chunk().ok_or(Error::Damaged)?;
    *rest = after;
    Ok(bytes)
}

/// What a wrapped key belongs to. It opens nowhere else.
struct Place {
    kind: u8,
    vault: VaultId,
    stamp: Stamp,
    /// The byte of the Argon2id setting, or 0 in a recovery slot.
    setting: u8,
}

impl Place {
    /// The keys `wrap` and `check`. `ikm` is what the user has: the password
    /// hash and secret key, or the recovery code.
    fn keys(&self, salt: &[u8; 32], ikm: &[&[u8]]) -> [Derived; 2] {
        let labels: [&[u8]; 2] = if self.kind == PASSWORD {
            [b"password/wrap", b"password/check"]
        } else {
            [b"recovery/wrap", b"recovery/check"]
        };
        let root = extract(salt, ikm);
        labels.map(|label| expand(&root, &[LABEL_PREFIX, label, &self.vault.0]))
    }

    /// What the wrapped key authenticates.
    fn aad(&self) -> Vec<u8> {
        [
            &FORMAT_VERSION.to_be_bytes()[..],
            &[self.kind],
            &ONLY_ID.0,
            &self.vault.0,
            &self.stamp.tick.to_be_bytes(),
            &self.stamp.device.0,
            &[self.setting],
        ]
        .concat()
    }

    /// The contents of a slot from the slot salt to the end.
    fn wrap(
        &self,
        salt: &[u8; 32],
        nonce: &[u8; 24],
        ikm: &[&[u8]],
        keys: KeysToWrap<'_>,
    ) -> Result<Vec<u8>, Error> {
        let [wrap, check] = self.keys(salt, ikm);
        // Its size is fixed: a buffer that grows would leave copies behind.
        let mut plain = Zeroizing::new(Vec::with_capacity(64));
        plain.extend_from_slice(keys.vault.as_bytes());
        plain.extend_from_slice(keys.lock.as_bytes());
        let wrapped = seal(&wrap, nonce, &self.aad(), &plain)?;
        Ok([&salt[..], nonce, &wrapped, &check[..]].concat())
    }

    fn unwrap(&self, wrapped: &Wrapped<'_>, ikm: &[&[u8]]) -> Result<Keys, Error> {
        let [wrap, check] = self.keys(wrapped.salt, ikm);
        if !check.ct_eq(wrapped.check).to_bool() {
            return Err(Error::WrongCredential);
        }
        let keys = open(&wrap, wrapped.nonce, &self.aad(), wrapped.keys)?;
        let (vault, lock) = keys.split_at_checked(32).ok_or(Error::Damaged)?;
        Ok(Keys {
            vault: VaultKey::from_bytes(vault)?,
            lock: LockKey::from_bytes(lock)?,
        })
    }
}

/// Gets the vault key from a password slot.
///
/// `NeedsNewerVersion` for a slot that only a later version can open, and
/// `Damaged` for a malformed one, both before it hashes or reserves memory. A
/// slot from [`Slots::from_bytes`] is never malformed. For that one, `Damaged`
/// means that the check value matched and the wrapped key did not open: the
/// credentials are right, but the slot was changed. The key search (section 6
/// of the format) relies on that.
pub fn unwrap_password(
    vault: VaultId,
    slot: &Slot,
    password: &MasterPassword,
    secret: &SecretKey,
) -> Result<VaultKey, Error> {
    password_keys(vault, slot, password, secret).map(|keys| keys.vault)
}

/// The same, with the lock key.
pub(crate) fn password_keys(
    vault: VaultId,
    slot: &Slot,
    password: &MasterPassword,
    secret: &SecretKey,
) -> Result<Keys, Error> {
    let (setting, hash_salt, wrapped) = match slot.read()? {
        Contents::Password {
            setting,
            hash_salt,
            wrapped,
        } => (setting, hash_salt, wrapped),
        Contents::LaterPassword => return Err(Error::NeedsNewerVersion),
        _ => return Err(Error::Damaged),
    };
    let hash = argon2id(password.as_bytes(), hash_salt, setting)?;
    let place = Place {
        kind: PASSWORD,
        vault,
        stamp: slot.stamp,
        setting: setting.byte(),
    };
    place.unwrap(&wrapped, &[&hash[..], secret.as_bytes()])
}

/// Gets the vault key from a recovery slot. An empty one gives
/// `WrongCredential`.
///
/// For a recovery slot from [`Slots::from_bytes`], `Damaged` means the same as
/// in [`unwrap_password`].
pub fn unwrap_recovery(
    vault: VaultId,
    slot: &Slot,
    code: &RecoveryCode,
) -> Result<VaultKey, Error> {
    recovery_keys(vault, slot, code).map(|keys| keys.vault)
}

/// The same, with the lock key.
pub(crate) fn recovery_keys(
    vault: VaultId,
    slot: &Slot,
    code: &RecoveryCode,
) -> Result<Keys, Error> {
    let wrapped = match slot.read()? {
        Contents::Recovery(wrapped) => wrapped,
        Contents::NoRecovery => return Err(Error::WrongCredential),
        _ => return Err(Error::Damaged),
    };
    let place = Place {
        kind: RECOVERY,
        vault,
        stamp: slot.stamp,
        setting: 0,
    };
    place.unwrap(&wrapped, &[code.as_bytes()])
}

/// The slots of one vault or file, by type and id. A new vault starts with none
/// and must get both a password and a recovery slot before it is saved.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Slots(BTreeMap<(u8, SlotId), Slot>);

impl Slots {
    /// Reads the "slots bytes" of a file: the slots without their length.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, Error> {
        if bytes.len() > MAX_SLOTS_READ_BYTES {
            return Err(Error::TooLarge);
        }
        let mut slots = Self::default();
        let mut rest = bytes;
        while !rest.is_empty() {
            let [kind] = *take(&mut rest)?;
            let id = SlotId(*take(&mut rest)?);
            let stamp = Stamp {
                tick: u64::from_be_bytes(*take(&mut rest)?),
                device: DeviceId(*take(&mut rest)?),
            };
            let length = u32::from_be_bytes(*take(&mut rest)?);
            let (contents, after) = usize::try_from(length)
                .ok()
                .and_then(|length| rest.split_at_checked(length))
                .ok_or(Error::Damaged)?;
            rest = after;

            // Copied only after every check.
            Contents::read(kind, id, stamp, contents)?;
            if slots.0.keys().next_back() >= Some(&(kind, id)) {
                return Err(Error::Damaged);
            }
            let mut copy = Vec::new();
            copy.try_reserve_exact(contents.len())
                .map_err(|_| Error::OutOfMemory)?;
            copy.extend_from_slice(contents);
            slots.insert(Slot {
                kind,
                id,
                stamp,
                contents: copy,
            });
        }
        // There is at most one of each, because they have a fixed id.
        if slots.password().is_none() || slots.recovery().is_none() {
            return Err(Error::Damaged);
        }
        Ok(slots)
    }

    /// How many bytes [`Slots::to_bytes`] gives.
    pub(crate) fn length(&self) -> usize {
        self.0.values().fold(0, |length, slot| {
            length
                .saturating_add(SLOT_HEAD_BYTES)
                .saturating_add(slot.contents.len())
        })
    }

    /// The "slots bytes" of a file.
    pub fn to_bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(self.length());
        for slot in self.0.values() {
            // Contents are at most 256 KiB: they were read by `from_bytes`, or
            // made here.
            let length = u32::try_from(slot.contents.len()).unwrap_or(u32::MAX);
            bytes.push(slot.kind);
            bytes.extend(slot.id.0);
            bytes.extend(slot.stamp.tick.to_be_bytes());
            bytes.extend(slot.stamp.device.0);
            bytes.extend(length.to_be_bytes());
            bytes.extend(&slot.contents);
        }
        bytes
    }

    /// SHA-256 of the slots bytes.
    pub fn fingerprint(&self) -> [u8; 32] {
        Sha256::digest(self.to_bytes()).into()
    }

    /// Whether no master password opens the vault in this version.
    pub(crate) fn needs_newer_for_password(&self) -> bool {
        let slot = self.password().and_then(|slot| slot.read().ok());
        matches!(slot, Some(Contents::LaterPassword))
    }

    pub fn password(&self) -> Option<&Slot> {
        self.0.get(&(PASSWORD, ONLY_ID))
    }

    pub fn recovery(&self) -> Option<&Slot> {
        self.0.get(&(RECOVERY, ONLY_ID))
    }

    /// The greatest tick of all slots, or 0.
    pub(crate) fn greatest_tick(&self) -> u64 {
        let ticks = self.0.values().map(|slot| slot.stamp.tick);
        ticks.max().unwrap_or(0)
    }

    /// Creates or replaces the password slot. A tick out of range, or a stamp
    /// that is not greater than that of the replaced slot, gives `InvalidValue`.
    ///
    /// Takes random bytes in this order: hash salt (16), slot salt (32),
    /// nonce (24). After an error nothing has changed.
    #[allow(clippy::too_many_arguments)]
    pub fn set_password(
        &mut self,
        env: &mut dyn Env,
        vault: VaultId,
        stamp: Stamp,
        password: &MasterPassword,
        secret: &SecretKey,
        keys: KeysToWrap<'_>,
        setting: HashSetting,
    ) -> Result<(), Error> {
        check_new_stamp(stamp, self.password())?;
        let mut hash_salt = [0; 16];
        env.fill_random(&mut hash_salt)?;
        let (salt, nonce) = random_salt_and_nonce(env)?;

        let hash = argon2id(password.as_bytes(), &hash_salt, setting)?;
        let place = Place {
            kind: PASSWORD,
            vault,
            stamp,
            setting: setting.byte(),
        };
        let wrapped = place.wrap(&salt, &nonce, &[&hash[..], secret.as_bytes()], keys)?;
        self.insert(Slot {
            kind: PASSWORD,
            id: ONLY_ID,
            stamp,
            contents: [&[setting.byte()], &hash_salt[..], &wrapped].concat(),
        });
        Ok(())
    }

    /// Creates or replaces the recovery slot. Without a code the slot is empty:
    /// no recovery code opens the vault. A tick out of range, or a stamp that is
    /// not greater than that of the replaced slot, gives `InvalidValue`.
    ///
    /// With a code it takes random bytes in this order: slot salt (32),
    /// nonce (24). After an error nothing has changed.
    pub fn set_recovery(
        &mut self,
        env: &mut dyn Env,
        vault: VaultId,
        stamp: Stamp,
        code: Option<&RecoveryCode>,
        keys: KeysToWrap<'_>,
    ) -> Result<(), Error> {
        check_new_stamp(stamp, self.recovery())?;
        let contents = match code {
            Some(code) => {
                let (salt, nonce) = random_salt_and_nonce(env)?;
                let place = Place {
                    kind: RECOVERY,
                    vault,
                    stamp,
                    setting: 0,
                };
                place.wrap(&salt, &nonce, &[code.as_bytes()], keys)?
            }
            None => Vec::new(),
        };
        self.insert(Slot {
            kind: RECOVERY,
            id: ONLY_ID,
            stamp,
            contents,
        });
        Ok(())
    }

    /// Joins the slots of two genuine files. Of two with the same type and id,
    /// the one with the greater stamp stays, or with equal stamps the one with
    /// the greater contents. Does not check the size.
    pub fn merge(&self, other: &Self) -> Self {
        let mut merged = self.clone();
        for (place, slot) in &other.0 {
            let newer = merged.0.get(place).is_none_or(|current| {
                (slot.stamp, &slot.contents) > (current.stamp, &current.contents)
            });
            if newer {
                merged.insert(slot.clone());
            }
        }
        merged
    }

    fn insert(&mut self, slot: Slot) {
        self.0.insert((slot.kind, slot.id), slot);
    }
}

/// `from_bytes` would refuse a slot with a tick out of range, and one that is not
/// newer than the slot it replaces would lose in a merge.
fn check_new_stamp(stamp: Stamp, replaced: Option<&Slot>) -> Result<(), Error> {
    let newer = replaced.is_none_or(|slot| stamp > slot.stamp);
    if newer && (1..=MAX_TICK).contains(&stamp.tick) {
        Ok(())
    } else {
        Err(Error::InvalidValue)
    }
}

pub(crate) fn random_salt_and_nonce(env: &mut dyn Env) -> Result<([u8; 32], [u8; 24]), Error> {
    let (mut salt, mut nonce) = ([0; 32], [0; 24]);
    env.fill_random(&mut salt)?;
    env.fill_random(&mut nonce)?;
    Ok((salt, nonce))
}

#[cfg(test)]
mod tests {
    use super::{
        Contents, ONLY_ID, PASSWORD, Place, RECOVERY, Slot, Slots, unwrap_password, unwrap_recovery,
    };
    use crate::crypto::{
        HashSetting, MasterPassword, RecoveryCode, SecretKey, VaultKey, argon2id, extract,
    };
    use crate::limits::MAX_SLOTS_READ_BYTES;
    use crate::testing::{
        Bytes, PASSWORD_SLOT, RECOVERY_SLOT, SECRET, example_slots as example, hex, up, with_lock,
    };
    use crate::{DeviceId, Error, SlotId, Stamp, VaultId};
    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    // The worked example in section 12 of the format.
    const HASH: &str = "bfad7d75feb48ad2354e90a30150fe32e18d03cd53a8fda345fd500d11fe9535";

    fn vault() -> VaultId {
        VaultId(up(0, 16).try_into().unwrap())
    }

    fn stamp(tick: u64) -> Stamp {
        Stamp {
            tick,
            device: DeviceId(up(0xa1, 8).try_into().unwrap()),
        }
    }

    /// Tick `T + offset` of the example.
    fn example_stamp(offset: u64) -> Stamp {
        stamp(0x01a2_ce8b_d400_0000 + offset)
    }

    fn key() -> VaultKey {
        VaultKey::from_bytes(&up(0x20, 32)).unwrap()
    }

    fn secret() -> SecretKey {
        SecretKey::from_bytes(&hex(SECRET)).unwrap()
    }

    fn code() -> RecoveryCode {
        RecoveryCode::from_bytes(&up(0x50, 16)).unwrap()
    }

    fn password(text: &str) -> MasterPassword {
        MasterPassword::new(text).unwrap()
    }

    /// `unwrap_password` for the example's password, without the time that
    /// Argon2id takes.
    fn unwrap_hashed(slot: &Slot) -> Result<VaultKey, Error> {
        let (setting, wrapped) = match slot.read()? {
            Contents::Password {
                setting, wrapped, ..
            } => (setting, wrapped),
            Contents::LaterPassword => return Err(Error::NeedsNewerVersion),
            _ => return Err(Error::Damaged),
        };
        let place = Place {
            kind: PASSWORD,
            vault: vault(),
            stamp: slot.stamp,
            setting: setting.byte(),
        };
        let keys = place.unwrap(&wrapped, &[&hex(HASH), secret().as_bytes()]);
        keys.map(|keys| keys.vault)
    }

    /// What a test can compare.
    fn bytes(key: Result<VaultKey, Error>) -> Result<Vec<u8>, Error> {
        key.map(|key| key.as_bytes().to_vec())
    }

    fn slot(kind: u8, tick: u64, contents: &[u8]) -> Slot {
        Slot {
            kind,
            id: ONLY_ID,
            stamp: stamp(tick),
            contents: contents.to_vec(),
        }
    }

    /// Not checked, unlike `Slots::from_bytes`.
    fn unchecked(list: &[Slot]) -> Slots {
        let mut slots = Slots::default();
        for slot in list {
            slots.insert(slot.clone());
        }
        slots
    }

    /// The bytes of the example's slots and one more.
    fn with_slot(slot: &Slot) -> Vec<u8> {
        let mut slots = example();
        slots.insert(slot.clone());
        slots.to_bytes()
    }

    #[test]
    fn worked_example_writes_the_same_slots() {
        let random = [
            up(0x60, 16), // password slot: hash salt, slot salt, nonce
            up(0x70, 32),
            up(0x90, 24),
            up(0xb0, 32), // recovery slot: slot salt, nonce
            up(0xd0, 24),
        ];
        let env = &mut Bytes(random.concat());
        let mut slots = Slots::default();
        slots
            .set_password(
                env,
                vault(),
                example_stamp(1),
                &password("horse-battery"),
                &secret(),
                with_lock(&key()),
                HashSetting::Standard,
            )
            .unwrap();
        slots
            .set_recovery(
                env,
                vault(),
                example_stamp(2),
                Some(&code()),
                with_lock(&key()),
            )
            .unwrap();

        assert!(env.0.is_empty());
        let bytes = slots.to_bytes();
        assert_eq!(bytes[..222], hex(PASSWORD_SLOT));
        assert_eq!(bytes[222..], hex(RECOVERY_SLOT));
        assert_eq!(bytes.len(), 427);
        assert_eq!(
            slots.fingerprint()[..],
            hex("5cb7a0ce995a4508983ddd1b9759b8bb4d0e2aaaaf70d9daa8fae651ce94444d")
        );
        assert_eq!(Slots::from_bytes(&bytes), Ok(slots));
    }

    #[test]
    fn worked_example_has_the_same_steps() {
        let hash_salt = up(0x60, 16).try_into().unwrap();
        let hash = argon2id(b"horse-battery", &hash_salt, HashSetting::Standard).unwrap();
        assert_eq!(hash[..], hex(HASH));

        let salt: [u8; 32] = up(0x70, 32).try_into().unwrap();
        let ikm = [&hash[..], secret().as_bytes()].concat();
        assert_eq!(
            extract(&salt, &[&ikm])[..],
            hex("97274d4793d68e230846537656898708b6f06863031bcd3bb5aa6bb73c6135e9")
        );
        let place = Place {
            kind: PASSWORD,
            vault: vault(),
            stamp: example_stamp(1),
            setting: 1,
        };
        let [wrap, check] = place.keys(&salt, &[&ikm]);
        assert_eq!(
            wrap[..],
            hex("2646af7ac6b88a510d03e6a54be79e78a2c791b9fe7cdd2eca8e2b383bb45db5")
        );
        assert_eq!(
            check[..],
            hex("944e9849b92967dbcc0a732618871e3bf86c39b3ee4dcb28ba48269b145766f4")
        );
        assert_eq!(
            place.aad(),
            hex("
                00020100000000000000000000000000000000000102030405060708090a0b0c
                0d0e0f01a2ce8bd4000001a1a2a3a4a5a6a7a801")
        );
        let contents = place
            .wrap(
                &salt,
                &up(0x90, 24).try_into().unwrap(),
                &[&ikm],
                with_lock(&key()),
            )
            .unwrap();
        assert_eq!(
            contents[56..136],
            hex("
                0eebe73fc0716de257bd3edf97f425dec9e5114aafd27f08531b9d990055f0aa
                d83c66e488997dd11b0d3000737db2b79e6a8d53bd66f178739f4becaf34d95f
                b44382e23f30e602fdf51d6352d733d4")
        );
    }

    #[test]
    fn right_credentials_open_the_slots() {
        let slots = example();
        let from_password = unwrap_password(
            vault(),
            slots.password().unwrap(),
            &password("horse-battery"),
            &secret(),
        );
        assert_eq!(bytes(from_password), Ok(up(0x20, 32)));
        assert_eq!(
            bytes(unwrap_hashed(slots.password().unwrap())),
            Ok(up(0x20, 32))
        );
        let from_code = unwrap_recovery(vault(), slots.recovery().unwrap(), &code());
        assert_eq!(bytes(from_code), Ok(up(0x20, 32)));
    }

    #[test]
    fn wrong_credentials_do_not_open_the_slots() {
        let slots = example();
        let other_vault = VaultId([7; 16]);

        let slot = slots.password().unwrap();
        let other_secret = SecretKey::from_bytes(&[7; 16]).unwrap();
        for (vault, text, secret) in [
            (vault(), "horse-batterz", secret()),
            (vault(), "horse-battery", other_secret),
            (other_vault, "horse-battery", secret()),
        ] {
            let key = unwrap_password(vault, slot, &password(text), &secret);
            assert_eq!(key.err(), Some(Error::WrongCredential));
        }

        let slot = slots.recovery().unwrap();
        let other_code = RecoveryCode::from_bytes(&[7; 16]).unwrap();
        for (vault, code) in [(vault(), other_code), (other_vault, code())] {
            let key = unwrap_recovery(vault, slot, &code);
            assert_eq!(key.err(), Some(Error::WrongCredential));
        }
    }

    /// Reading the slots or opening one finds every flipped bit. The hash salt
    /// has its own test, because Argon2id is slow.
    #[test]
    fn every_flipped_bit_is_found() {
        let good = example().to_bytes();
        for at in 0..good.len() {
            let expected = match at {
                37 => Error::NeedsNewerVersion, // setting
                38..54 => continue,             // hash salt
                // Slot salt and check, in both slots.
                54..86 | 190..222 | 259..291 | 395..427 => Error::WrongCredential,
                _ => Error::Damaged,
            };
            for bit in 0..8 {
                let mut changed = good.clone();
                changed[at] ^= 1 << bit;
                let key = Slots::from_bytes(&changed).and_then(|slots| {
                    if at < 222 {
                        unwrap_hashed(slots.password().unwrap())
                    } else {
                        unwrap_recovery(vault(), slots.recovery().unwrap(), &code())
                    }
                });
                assert_eq!(key.err(), Some(expected), "byte {at}, bit {bit}");
            }
        }
    }

    #[test]
    fn every_flipped_byte_of_the_hash_salt_is_found() {
        let slot = example().password().unwrap().clone();
        for at in 1..17 {
            let mut slot = slot.clone();
            slot.contents[at] ^= 1;
            let key = unwrap_password(vault(), &slot, &password("horse-battery"), &secret());
            assert_eq!(key.err(), Some(Error::WrongCredential), "byte {at}");
        }
    }

    /// The other setting gives another hash. Even with the right hash, the
    /// slot does not open, because the setting is authenticated.
    #[test]
    fn changed_setting_is_found() {
        let mut slot = example().password().unwrap().clone();
        slot.contents[0] = 2;
        let key = unwrap_password(vault(), &slot, &password("horse-battery"), &secret());
        assert_eq!(key.err(), Some(Error::WrongCredential));
        assert_eq!(unwrap_hashed(&slot).err(), Some(Error::Damaged));
    }

    #[test]
    fn unwrapping_refuses_a_malformed_slot() {
        let good = example();
        let password_slot = good.password().unwrap();
        let recovery_slot = good.recovery().unwrap();
        let other_id = SlotId([1; 16]);
        let open = |slot: &Slot| unwrap_password(vault(), slot, &password("1234"), &secret()).err();
        let recover = |slot: &Slot| unwrap_recovery(vault(), slot, &code()).err();

        // Each kind in place of the other, a wrong id, a wrong tick, and
        // contents that are too short or too long.
        assert_eq!(open(recovery_slot), Some(Error::Damaged));
        assert_eq!(recover(password_slot), Some(Error::Damaged));
        let changes: [fn(&mut Slot); 5] = [
            |slot| slot.kind = 3,
            |slot| slot.stamp.tick = 0,
            |slot| slot.stamp.tick = 1 << 63,
            |slot| slot.contents.push(0),
            |slot| slot.contents.truncate(slot.contents.len() - 1),
        ];
        for (at, change) in changes.iter().enumerate() {
            let (mut a, mut b) = (password_slot.clone(), recovery_slot.clone());
            change(&mut a);
            change(&mut b);
            assert_eq!(open(&a), Some(Error::Damaged), "change {at}");
            assert_eq!(recover(&b), Some(Error::Damaged), "change {at}");
        }
        let (mut a, mut b) = (password_slot.clone(), recovery_slot.clone());
        (a.id, b.id) = (other_id, other_id);
        assert_eq!(open(&a), Some(Error::Damaged));
        assert_eq!(recover(&b), Some(Error::Damaged));
    }

    /// The test in `tests/slot_memory.rs` shows that Argon2id does not run.
    #[test]
    fn password_slot_of_a_later_version_is_kept() {
        let later = |contents: &[u8]| {
            let mut slots = example();
            slots.insert(slot(PASSWORD, 1 << 62, contents));
            slots
        };
        let lengths = |setting| [1, 185, 186, 1000].map(|length| vec![setting; length]);
        let settings = (0..=u8::MAX).filter(|setting| ![1, 2].contains(setting));
        for contents in settings.flat_map(lengths).chain([vec![]]) {
            let slots = later(&contents);
            assert_eq!(Slots::from_bytes(&slots.to_bytes()), Ok(slots.clone()));
            assert_eq!(slots.merge(&example()), slots);
            let slot = slots.password().unwrap();
            let key = unwrap_password(vault(), slot, &password("1234"), &secret());
            assert_eq!(key.err(), Some(Error::NeedsNewerVersion));
        }
        // The known settings have one length.
        for contents in lengths(1).into_iter().chain(lengths(2)) {
            let read = Slots::from_bytes(&later(&contents).to_bytes());
            let expected = (contents.len() != 185).then_some(Error::Damaged);
            assert_eq!(read.err(), expected, "{} bytes", contents.len());
        }
    }

    #[test]
    fn empty_recovery_slot_means_no_kit() {
        let mut slots = example();
        // No random bytes are needed.
        let env = &mut Bytes(vec![]);
        slots
            .set_recovery(env, vault(), example_stamp(4), None, with_lock(&key()))
            .unwrap();
        assert_eq!(slots.to_bytes().len(), 222 + 37);
        assert_eq!(Slots::from_bytes(&slots.to_bytes()), Ok(slots.clone()));

        let slot = slots.recovery().unwrap();
        assert_eq!(slot.stamp, example_stamp(4));
        let key = unwrap_recovery(vault(), slot, &code());
        assert_eq!(key.err(), Some(Error::WrongCredential));
    }

    #[test]
    fn writing_again_changes_every_salt_and_nonce() {
        let env = &mut Bytes((0..=255).collect());
        let mut slots = Slots::default();
        let mut write = |tick| {
            slots
                .set_password(
                    env,
                    vault(),
                    stamp(tick),
                    &password("1234"),
                    &secret(),
                    with_lock(&key()),
                    HashSetting::LowMemory,
                )
                .unwrap();
            slots
                .set_recovery(env, vault(), stamp(tick), Some(&code()), with_lock(&key()))
                .unwrap();
            let slot = |slot: Option<&Slot>| slot.unwrap().contents.clone();
            (slot(slots.password()), slot(slots.recovery()))
        };
        let (first, second) = (write(1), write(2));
        for fields in [1..17, 17..49, 49..73] {
            assert_ne!(first.0[fields.clone()], second.0[fields]);
        }
        for fields in [0..32, 32..56] {
            assert_ne!(first.1[fields.clone()], second.1[fields]);
        }
    }

    #[test]
    fn failed_random_source_changes_nothing() {
        for available in [0, 16, 48, 71] {
            let mut slots = example();
            let result = slots.set_password(
                &mut Bytes(vec![0; available]),
                vault(),
                example_stamp(4),
                &password("1234"),
                &secret(),
                with_lock(&key()),
                HashSetting::Standard,
            );
            assert_eq!(result, Err(Error::RandomFailed));
            assert_eq!(slots, example());
        }
        for available in [0, 32, 55] {
            let mut slots = example();
            let env = &mut Bytes(vec![0; available]);
            let result = slots.set_recovery(
                env,
                vault(),
                example_stamp(4),
                Some(&code()),
                with_lock(&key()),
            );
            assert_eq!(result, Err(Error::RandomFailed));
            assert_eq!(slots, example());
        }
    }

    /// Without random bytes, so this comes before taking any.
    #[test]
    fn slots_refuse_a_stamp_that_is_not_newer() {
        let refuses = |slots: &Slots, stamp| {
            let mut changed = slots.clone();
            let env = &mut Bytes(vec![]);
            let result = changed.set_password(
                env,
                vault(),
                stamp,
                &password("1234"),
                &secret(),
                with_lock(&key()),
                HashSetting::LowMemory,
            );
            assert_eq!(result, Err(Error::InvalidValue), "{stamp:?}");
            for code in [Some(&code()), None] {
                let result = changed.set_recovery(env, vault(), stamp, code, with_lock(&key()));
                assert_eq!(result, Err(Error::InvalidValue), "{stamp:?}");
            }
            assert_eq!(changed, *slots);
        };
        for tick in [0, 1 << 63, u64::MAX] {
            refuses(&Slots::default(), stamp(tick));
            refuses(&example(), stamp(tick));
        }
        // Older than both slots, and the same tick from a lesser device.
        refuses(&example(), example_stamp(1));
        let mut both = unchecked(&[slot(PASSWORD, 5, b"a"), slot(RECOVERY, 5, b"")]);
        refuses(&both, stamp(5));
        let mut lesser = stamp(5);
        lesser.device = DeviceId([0; 8]);
        refuses(&both, lesser);

        let mut greater = stamp(5);
        greater.device = DeviceId([0xff; 8]);
        for stamp in [greater, stamp(6), stamp((1 << 63) - 1)] {
            let result =
                both.set_recovery(&mut Bytes(vec![]), vault(), stamp, None, with_lock(&key()));
            assert_eq!(result, Ok(()), "{stamp:?}");
        }
    }

    /// Only the slot that is replaced counts.
    #[test]
    fn slots_may_be_older_than_the_other_slot() {
        let mut slots = unchecked(&[slot(PASSWORD, 5, b"a")]);
        let env = &mut Bytes(vec![]);
        assert_eq!(
            slots.set_recovery(env, vault(), stamp(1), None, with_lock(&key())),
            Ok(())
        );
    }

    /// Different ways to type the same password, and one other password.
    #[test]
    fn typed_forms_of_a_password() {
        for (set, typed, opens) in [
            ("\u{e9}abc", "e\u{301}abc", true),
            ("1234", "１２３４", true),
            ("1234", "1234 ", false),
        ] {
            let mut slots = Slots::default();
            slots
                .set_password(
                    &mut Bytes(vec![7; 72]),
                    vault(),
                    stamp(1),
                    &password(set),
                    &secret(),
                    with_lock(&key()),
                    HashSetting::LowMemory,
                )
                .unwrap();
            let slot = slots.password().unwrap();
            let key = unwrap_password(vault(), slot, &password(typed), &secret());
            let expected = if opens {
                Ok(up(0x20, 32))
            } else {
                Err(Error::WrongCredential)
            };
            assert_eq!(bytes(key), expected, "{typed:?}");
        }
    }

    /// A buffer that grows would take up to three times the memory.
    #[test]
    fn writing_reserves_the_exact_length() {
        for slots in [Slots::default(), example()] {
            let bytes = slots.to_bytes();
            assert_eq!(bytes.capacity(), bytes.len());
        }
    }

    #[test]
    fn merge_takes_the_newer_slot() {
        let old = unchecked(&[slot(PASSWORD, 1, b"z"), slot(RECOVERY, 5, b"")]);
        let new = unchecked(&[slot(PASSWORD, 2, b"a"), slot(RECOVERY, 4, b"z")]);
        let merged = unchecked(&[slot(PASSWORD, 2, b"a"), slot(RECOVERY, 5, b"")]);
        assert_eq!(old.merge(&new), merged);
        assert_eq!(new.merge(&old), merged);
        assert_eq!(merged.merge(&merged), merged);

        // The same tick from two devices: the greater device id.
        let mut other = slot(PASSWORD, 1, b"a");
        other.stamp.device = DeviceId([0xff; 8]);
        let (a, b) = (unchecked(&[slot(PASSWORD, 1, b"z")]), unchecked(&[other]));
        assert_eq!(a.merge(&b), b);
        assert_eq!(b.merge(&a), b);
    }

    #[test]
    fn merge_with_equal_stamps_takes_the_greater_contents() {
        for (less, greater) in [
            (&b"a"[..], &b"b"[..]),
            (b"", b"a"),
            (b"a", b"a\0"),
            (b"az", b"b"),
            (b"\x7f", b"\x80"),
        ] {
            let less = unchecked(&[slot(PASSWORD, 1, less)]);
            let greater = unchecked(&[slot(PASSWORD, 1, greater)]);
            assert_eq!(less.merge(&greater), greater);
            assert_eq!(greater.merge(&less), greater);
        }
    }

    /// Also a slot of type 0, and an empty one that a later version removed.
    #[test]
    fn unknown_slots_survive() {
        let mut unknown = [
            slot(0, 9, b"zero"),
            slot(3, 9, b"three"),
            slot(3, 9, b"other id"),
            slot(255, 9, b""),
        ];
        unknown[2].id = SlotId([1; 16]);

        let mut slots = example();
        for slot in &unknown {
            slots.insert(slot.clone());
        }
        assert_eq!(Slots::from_bytes(&slots.to_bytes()), Ok(slots.clone()));
        for merged in [slots.merge(&example()), example().merge(&slots)] {
            assert_eq!(merged, slots);
            for slot in &unknown {
                assert_eq!(merged.0[&(slot.kind, slot.id)], *slot);
            }
        }
    }

    #[test]
    fn reading_refuses_a_wrong_structure() {
        let (first, second) = (hex(PASSWORD_SLOT), hex(RECOVERY_SLOT));
        let zero_tick = with_slot(&slot(9, 0, b""));
        let high_tick = with_slot(&slot(9, 1 << 63, b""));
        let mut other_id = slot(RECOVERY, 1, b"");
        other_id.id = SlotId([1; 16]);
        for (why, bytes) in [
            ("no slots", vec![]),
            ("no recovery slot", first.clone()),
            ("no password slot", second.clone()),
            ("wrong order", [&second[..], &first].concat()),
            ("repeat", [&first[..], &first, &second].concat()),
            ("repeat at the end", [&first[..], &second, &second].concat()),
            ("another recovery slot", with_slot(&other_id)),
            ("tick 0", zero_tick),
            ("tick 2^63", high_tick),
            ("trailing byte", [&first[..], &second, &[0]].concat()),
        ] {
            assert_eq!(Slots::from_bytes(&bytes), Err(Error::Damaged), "{why}");
        }
        let highest_tick = with_slot(&slot(9, (1 << 63) - 1, b""));
        assert!(Slots::from_bytes(&highest_tick).is_ok());

        let good = example().to_bytes();
        for length in 0..good.len() {
            let cut = Slots::from_bytes(&good[..length]);
            assert_eq!(cut, Err(Error::Damaged), "{length} bytes");
        }
        // A declared length far beyond the input.
        let mut long = good.clone();
        long[33..37].fill(0xff);
        assert_eq!(Slots::from_bytes(&long), Err(Error::Damaged));
    }

    #[test]
    fn reading_refuses_too_many_bytes_first() {
        let room = MAX_SLOTS_READ_BYTES - with_slot(&slot(9, 1, b"")).len();
        let full = with_slot(&slot(9, 1, &vec![7; room]));
        assert_eq!(full.len(), 256 * 1024);
        assert!(Slots::from_bytes(&full).is_ok());

        let over = with_slot(&slot(9, 1, &vec![7; room + 1]));
        assert_eq!(Slots::from_bytes(&over), Err(Error::TooLarge));
        let junk = vec![0xff; MAX_SLOTS_READ_BYTES + 1];
        assert_eq!(Slots::from_bytes(&junk), Err(Error::TooLarge));
    }

    #[test]
    fn debug_shows_no_contents() {
        let slots = unchecked(&[slot(PASSWORD, 1, b"MMMM")]);
        assert_eq!(
            format!("{slots:?}"),
            "Slots({(1, SlotId(00000000000000000000000000000000)): \
             Slot { kind: 1, id: SlotId(00000000000000000000000000000000), \
             stamp: Stamp { tick: 1, device: DeviceId(a1a2a3a4a5a6a7a8) }, .. }})"
        );
    }
}
