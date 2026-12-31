//! The extra lock of single entries (`spec/lock.md`): their secrets are encrypted once more, with
//! a key that an open vault does not have.

use std::collections::BTreeMap;
use std::mem::take;

use zeroize::Zeroizing;

use crate::body::is_entry_value;
use crate::cbor::{Value, compare, decode_inside, encode};
use crate::crypto::{
    Derived, LABEL_PREFIX, LockKey, TAG_BYTES, VaultKey, clear_stack_after, derive, open,
    seal_in_place,
};
use crate::edit::{can_have_any_value, is_secret};
use crate::limits::MAX_CBOR_DEPTH;
use crate::{
    Entry, EntryId, Env, Error, Field, History, HistoryField, Shared, VaultId, fingerprint,
};

/// The field of an entry that says whether it is locked.
pub(crate) const LOCKED: u64 = 16;

/// Without the id of the device, because that can change while nobody gives the key.
const DRAFT: &[u8] = b"y3p/1/lock/draft";

const NONCE_BYTES: usize = 24;

/// The length of the value, before it.
const LENGTH_BYTES: usize = 4;

/// The plain bytes are one or more of these, so that their number says little about a password.
const BLOCK_BYTES: usize = 64;

/// How many arrays and maps can be nested in a sealed value. A plain one has no more room at its
/// place in a file.
const MAX_DEPTH: usize = 8;

/// The key that opens every locked entry of one vault. Only the master password, the recovery kit
/// or a passkey gives it. The client drops it as soon as the action of the user is done.
#[derive(Debug)]
#[must_use]
pub struct Lock {
    pub(crate) vault: VaultHash,
    pub(crate) key: LockKey,
}

/// Which vault a key belongs to. Anybody can write the id of another vault into a file, but not
/// with its key: a lock key from there would seal secrets for whoever made the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct VaultHash {
    pub(crate) id: VaultId,
    key: [u8; 32],
}

impl VaultHash {
    pub(crate) fn of(id: VaultId, key: &VaultKey) -> Self {
        let key = clear_stack_after(|| fingerprint(key.as_bytes()));
        Self { id, key }
    }
}

/// Opens and seals the secrets of one entry. For a form that the user has open: it says nothing
/// about the other entries.
#[derive(Debug)]
#[must_use]
pub struct EntryLock {
    pub(crate) vault: VaultHash,
    pub(crate) entry: EntryId,
    key: Derived,
}

impl Lock {
    pub fn entry(&self, entry: EntryId) -> EntryLock {
        let info = [LABEL_PREFIX, b"lock", &self.vault.id.0, &entry.0];
        EntryLock {
            vault: self.vault,
            entry,
            key: derive(&[self.key.as_bytes()], &[], &info),
        }
    }
}

impl EntryLock {
    /// Encrypts what the user typed for a locked entry and has not saved, before the client stores
    /// it with [`seal_local`](crate::seal_local). Takes 24 random bytes, the nonce.
    pub fn seal_draft(&self, env: &mut dyn Env, plain: &[u8]) -> Result<Vec<u8>, Error> {
        self.seal_padded(env, DRAFT, plain)
    }

    /// The reverse of [`EntryLock::seal_draft`]. `Damaged` for anything else, and for the draft of
    /// another entry.
    pub fn open_draft(&self, sealed: &[u8]) -> Result<Zeroizing<Vec<u8>>, Error> {
        self.open_padded(DRAFT, sealed)
    }

    /// Encrypts a value of a field. Takes 24 random bytes, the nonce.
    pub(crate) fn seal(
        &self,
        env: &mut dyn Env,
        field: u64,
        value: &Value,
    ) -> Result<Value, Error> {
        let sealed = self.seal_padded(env, &aad(field), &encode(value)?)?;
        Ok(Value::Bytes(sealed))
    }

    fn seal_padded(
        &self,
        env: &mut dyn Env,
        aad: &[u8],
        contents: &[u8],
    ) -> Result<Vec<u8>, Error> {
        let length = u32::try_from(contents.len()).map_err(|_| Error::TooLarge)?;
        let padded = padded_length(contents.len()).ok_or(Error::TooLarge)?;
        let all = padded.checked_add(NONCE_BYTES + TAG_BYTES);
        // Encrypted where it is. Until then it is wiped if anything fails.
        let mut sealed = Zeroizing::new(Vec::new());
        sealed
            .try_reserve_exact(all.ok_or(Error::TooLarge)?)
            .map_err(|_| Error::OutOfMemory)?;
        let mut nonce = [0; NONCE_BYTES];
        env.fill_random(&mut nonce)?;
        sealed.extend_from_slice(&nonce);
        sealed.extend_from_slice(&length.to_be_bytes());
        sealed.extend_from_slice(contents);
        sealed.resize(NONCE_BYTES.saturating_add(padded), 0);
        let (_, plain) = sealed.split_at_mut(NONCE_BYTES);
        let tag = seal_in_place(&self.key, &nonce, aad, plain)?;
        sealed.extend_from_slice(&tag);
        Ok(take(&mut *sealed))
    }

    fn open_padded(&self, aad: &[u8], sealed: &[u8]) -> Result<Zeroizing<Vec<u8>>, Error> {
        let (nonce, sealed) = sealed.split_first_chunk().ok_or(Error::Damaged)?;
        let mut plain = open(&self.key, nonce, aad, sealed)?;
        let (length, rest) = plain.split_first_chunk().ok_or(Error::InvalidContents)?;
        let length =
            usize::try_from(u32::from_be_bytes(*length)).map_err(|_| Error::InvalidContents)?;
        let (_, padding) = rest
            .split_at_checked(length)
            .ok_or(Error::InvalidContents)?;
        if padded_length(length) != Some(plain.len()) || padding.iter().any(|byte| *byte != 0) {
            return Err(Error::InvalidContents);
        }
        // In the same memory: dropping it wipes also what is behind the contents.
        plain.copy_within(LENGTH_BYTES.., 0);
        plain.truncate(length);
        Ok(plain)
    }

    /// The plain value in a sealed one. One that is plain already is given back.
    ///
    /// `Damaged` if it does not open, and `InvalidContents` if something else is in it than a
    /// value of this field. From field 17 on, that is any value which can be sealed.
    pub(crate) fn open(&self, field: u64, value: &Value) -> Result<Value, Error> {
        let Value::Bytes(sealed) = value else {
            return Ok(value.clone());
        };
        let encoded = self.open_padded(&aad(field), sealed)?;
        let value = decode_inside(&encoded, MAX_CBOR_DEPTH - MAX_DEPTH);
        let value = value.map_err(|error| match error {
            Error::OutOfMemory => error,
            _ => Error::InvalidContents,
        })?;
        if needs_seal(&value) && (can_have_any_value(field) || is_entry_value(field, &value)) {
            Ok(value)
        } else {
            Err(Error::InvalidContents)
        }
    }

    /// Seals every value of the entry that is still plain, in place: no stamp changes. Gives
    /// whether there was one.
    ///
    /// Values that were plain in `before` already and are equal get the same sealed value, or two
    /// versions with one value would become a conflict. A plain value is never compared with a
    /// sealed or a new one: whoever put it there could see from the result whether it is right.
    ///
    /// Takes 24 random bytes for each value that it encrypts, by ascending field and then stamp.
    pub(crate) fn seal_all(
        &self,
        env: &mut dyn Env,
        entry: &mut Entry,
        before: Option<&Entry>,
    ) -> Result<bool, Error> {
        let mut any = false;
        for (field, history) in secrets_mut(entry) {
            let before = before.and_then(|before| before.history_at(field));
            // A forged file can have so many versions that comparing each with all others takes
            // minutes.
            let mut known = BTreeMap::<InOrder, Value>::new();
            for (stamp, version) in &mut history.versions {
                if !needs_seal(&version.value) {
                    continue;
                }
                any = true;
                let was_plain = before.is_some_and(|before| before.versions.contains_key(stamp));
                let plain = InOrder(take(&mut version.value));
                let equal = known.get(&plain).filter(|_| was_plain);
                let sealed = if let Some(sealed) = equal {
                    sealed.clone()
                } else {
                    let sealed = self.seal(env, field, &plain.0)?;
                    // It takes the place of the only one that can be read.
                    if self.open(field, &sealed)? != plain.0 {
                        return Err(Error::Damaged);
                    }
                    sealed
                };
                version.value = sealed.clone();
                if was_plain {
                    known.insert(plain, sealed);
                }
            }
        }
        Ok(any)
    }

    /// Opens every value of the entry, only to compare or to copy it. One that does not open stays
    /// as it is.
    pub(crate) fn open_all(&self, entry: &mut Entry) -> Result<(), Error> {
        for (field, history) in secrets_mut(entry) {
            for version in history.versions.values_mut() {
                match self.open(field, &version.value) {
                    Ok(value) => version.value = value,
                    Err(Error::OutOfMemory) => return Err(Error::OutOfMemory),
                    Err(_) => {}
                }
            }
        }
        Ok(())
    }
}

/// As [`Entry::secrets`], to change their values.
fn secrets_mut(entry: &mut Entry) -> impl Iterator<Item = (u64, &mut History)> {
    let fields = entry.fields.iter_mut();
    fields.filter_map(|(number, field)| match field {
        Field::History(history) if is_secret(*number) => Some((*number, history)),
        _ => None,
    })
}

/// A value as a key of a map.
#[derive(PartialEq, Eq)]
struct InOrder(Value);

impl Ord for InOrder {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        compare(&self.0, &other.0)
    }
}

impl PartialOrd for InOrder {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

/// The length with its own 4 bytes and the zeros after the value, or `None` if it is too much to
/// count.
fn padded_length(value: usize) -> Option<usize> {
    value
        .checked_add(LENGTH_BYTES)?
        .checked_next_multiple_of(BLOCK_BYTES)
}

/// What a sealed value belongs to, beside the entry in its key.
fn aad(field: u64) -> [u8; 1] {
    let [.., number] = field.to_be_bytes();
    [number]
}

/// That a value is missing is no secret.
fn is_empty(value: &Value) -> bool {
    matches!(value, Value::Text(text) if text.is_empty())
}

pub(crate) fn is_sealed(value: &Value) -> bool {
    matches!(value, Value::Bytes(_))
}

/// Whether a locked entry must not have this value.
pub(crate) fn needs_seal(value: &Value) -> bool {
    !is_sealed(value) && !is_empty(value)
}

/// Whether a file can have this as a sealed value. Nobody can check more without the key.
pub(crate) fn can_be_sealed(value: &Value) -> bool {
    let plain = match value {
        Value::Bytes(bytes) => bytes
            .len()
            .checked_sub(NONCE_BYTES.saturating_add(TAG_BYTES)),
        _ => None,
    };
    plain.is_some_and(|plain| plain >= BLOCK_BYTES && plain.is_multiple_of(BLOCK_BYTES))
}

impl Entry {
    /// Whether it has the extra lock: the user has put it on, or a value in use is sealed. So
    /// changing the field alone does not take the lock off.
    pub(crate) fn is_locked(&self) -> bool {
        let mut secrets = self.own_secrets();
        self.has_lock_on() || secrets.any(|(_, history)| is_sealed_now(history))
    }

    /// What the field says.
    pub(crate) fn has_lock_on(&self) -> bool {
        self.single(LOCKED) == Some(&Value::Uint(1))
    }

    /// Whether a version of a secret has a value like this.
    fn has_secret(&self, is: impl Fn(&Value) -> bool) -> bool {
        let versions = self.secrets().map(|(_, history)| history.versions.values());
        versions.flatten().any(|version| is(&version.value))
    }

    pub(crate) fn has_sealed(&self) -> bool {
        self.has_secret(is_sealed)
    }

    /// Whether its copy in another place is locked: an earlier value can be sealed after the lock
    /// was taken off, and only that, whoever did it, never makes it plain.
    pub(crate) fn is_copied_locked(&self) -> bool {
        self.has_lock_on() || self.has_sealed()
    }

    /// Whether another device brought a value that the lock is not on yet.
    pub(crate) fn is_partly_locked(&self) -> bool {
        self.is_locked() && self.has_secret(needs_seal)
    }

    /// The secrets that this version knows and whose value in use is sealed.
    pub(crate) fn sealed_now(&self) -> Vec<HistoryField> {
        let is_sealed = |field: &HistoryField| self.history(*field).is_some_and(is_sealed_now);
        HistoryField::ALL.into_iter().filter(is_sealed).collect()
    }
}

/// Whether the value in use is sealed.
pub(crate) fn is_sealed_now(history: &History) -> bool {
    let current = history.current();
    current.is_some_and(|(_, version)| is_sealed(&version.value))
}

/// The keys for a call that looks into two vaults, or two copies of one. Only what has sealed
/// values needs one.
#[derive(Clone, Copy, Debug, Default)]
pub struct Locks<'a> {
    pub here: Option<&'a Lock>,
    /// For the other copy, or the vault that entries are copied to.
    pub there: Option<&'a Lock>,
}

impl Shared {
    /// A copy with every sealed value open, or `None` if nothing is sealed. One that does not open
    /// stays sealed. `Locked` without a key, and `WrongPlace` for that of another vault.
    pub(crate) fn opened(
        &self,
        vault: VaultHash,
        lock: Option<&Lock>,
    ) -> Result<Option<Self>, Error> {
        if lock.is_some_and(|lock| lock.vault != vault) {
            return Err(Error::WrongPlace);
        }
        if !self.entries.values().any(Entry::has_sealed) {
            return Ok(None);
        }
        let lock = lock.ok_or(Error::Locked)?;
        let mut opened = self.clone();
        for (id, entry) in &mut opened.entries {
            if entry.has_sealed() {
                lock.entry(*id).open_all(entry)?;
            }
        }
        Ok(Some(opened))
    }
}

#[cfg(test)]
#[allow(
    clippy::disallowed_methods,
    clippy::indexing_slicing,
    clippy::panic,
    clippy::unwrap_used
)]
mod tests {
    use super::{EntryLock, Lock, can_be_sealed};
    use crate::cbor::{Value, encode};
    use crate::crypto::{VaultKey, seal};
    use crate::testing::{Bytes, hex, up};
    use crate::{EntryId, Error, VaultId};
    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    const PASSWORD: u64 = 7;

    // The example in section 10 of the lock.
    const ENTRY_LOCK: &str = "f4930d601cd125aeecf6345410f150880113dc06a7a784679387aaff7391aa86";
    const SEALED: &str = "
        101112131415161718191a1b1c1d1e1f2021222324252627ec593dc281c63e38
        08362ea2cb0a0b6d0aedd85d0d4de8187ef1415d701d3e1dfcb52085efaec739
        bd7df823191de0d41910dc7e541506af6e4ce8ac5376cfbbdf19b95d9162ea3b
        9585102a8b75fd67";

    fn text(text: &str) -> Value {
        Value::Text(text.into())
    }

    fn vault() -> VaultId {
        VaultId(up(0, 16).try_into().unwrap())
    }

    fn entry() -> EntryId {
        EntryId(up(0xf0, 16).try_into().unwrap())
    }

    fn lock(vault: VaultId) -> Lock {
        let key = crate::test_tools::example_lock();
        let vault = super::VaultHash::of(vault, &VaultKey::from_bytes(&up(0x20, 32)).unwrap());
        Lock { vault, key }
    }

    fn key() -> EntryLock {
        lock(vault()).entry(entry())
    }

    /// Any plain bytes, sealed with the right key.
    fn sealed(plain: &[u8]) -> Value {
        let nonce = up(0x10, 24).try_into().unwrap();
        let sealed = seal(&key().key, &nonce, &[7], plain).unwrap();
        Value::Bytes([&nonce[..], &sealed].concat())
    }

    #[test]
    fn worked_example() {
        let key = key();
        assert_eq!(key.key[..], hex(ENTRY_LOCK));
        let env = &mut Bytes(up(0x10, 24));
        let value = key.seal(env, PASSWORD, &text("hunter22"));
        assert_eq!(value, Ok(Value::Bytes(hex(SEALED))));
        assert!(env.0.is_empty());
        let opened = key.open(PASSWORD, &value.unwrap());
        assert_eq!(opened, Ok(text("hunter22")));
        // A plain one stays.
        let opened = key.open(PASSWORD, &text("a"));
        assert_eq!(opened, Ok(text("a")));
    }

    #[test]
    fn a_draft_opens_only_with_the_lock_of_its_entry() {
        let key = key();
        let sealed = key.seal_draft(&mut Bytes(up(0x10, 24)), b"typed").unwrap();
        let nonce = up(0x10, 24).try_into().unwrap();
        let plain = [&[0, 0, 0, 5][..], b"typed", &[0; 55]].concat();
        let by_hand = seal(&key.key, &nonce, b"y3p/1/lock/draft", &plain).unwrap();
        assert_eq!(sealed, [&nonce[..], &by_hand].concat());
        assert_eq!(**key.open_draft(&sealed).unwrap(), b"typed"[..]);
        let other = lock(vault()).entry(EntryId([7; 16]));
        assert_eq!(other.open_draft(&sealed).err(), Some(Error::Damaged));
        for end in [0, 23, 24, sealed.len() - 1] {
            assert_eq!(key.open_draft(&sealed[..end]).err(), Some(Error::Damaged));
        }
        // It is no value of a field.
        let opened = key.open(PASSWORD, &Value::Bytes(sealed));
        assert_eq!(opened, Err(Error::Damaged));
    }

    #[test]
    fn a_value_opens_only_where_it_belongs() {
        let value = Value::Bytes(hex(SEALED));
        let damaged = Err(Error::Damaged);
        let other_vault = lock(VaultId([7; 16])).entry(entry());
        assert_eq!(other_vault.open(PASSWORD, &value), damaged);
        let other_entry = lock(vault()).entry(EntryId([7; 16]));
        assert_eq!(other_entry.open(PASSWORD, &value), damaged);
        for field in [5, 6, 8, 17, 18] {
            assert_eq!(key().open(field, &value), damaged);
        }
        for at in 0..hex(SEALED).len() {
            let mut changed = hex(SEALED);
            changed[at] ^= 1;
            let opened = key().open(PASSWORD, &Value::Bytes(changed));
            assert_eq!(opened, damaged, "byte {at}");
        }
    }

    /// Only a client with a mistake makes these.
    #[test]
    fn what_is_inside_follows_the_rules() {
        let with = |value: &Value, padding: usize, last: u8| {
            let value = encode(value).unwrap();
            let length = u32::try_from(value.len()).unwrap().to_be_bytes();
            let mut plain = [&length[..], &value].concat();
            plain.resize(padding, 0);
            *plain.last_mut().unwrap() |= last;
            sealed(&plain)
        };
        let open = |value| key().open(PASSWORD, &value);
        assert_eq!(open(with(&text("a"), 64, 0)), Ok(text("a")));
        for (what, value) in [
            ("padding", with(&text("a"), 64, 1)),
            ("a block too many", with(&text("a"), 128, 0)),
            ("another kind", with(&Value::Uint(1), 64, 0)),
            ("null", with(&Value::Null, 64, 0)),
            ("empty text", with(&text(""), 64, 0)),
            ("a sealed value", with(&Value::Bytes(hex(SEALED)), 128, 0)),
            ("too long", sealed(&[0xff; 64])),
            ("no value", sealed(&[0; 64])),
        ] {
            assert_eq!(open(value), Err(Error::InvalidContents), "{what}");
        }
    }

    /// 4 bytes for the length, and a head of 1, 2 or 3 bytes before the text.
    #[test]
    fn the_length_says_little() {
        for (length, plain) in [
            (1, 64),
            (57, 64),
            (58, 64),
            (59, 128),
            (122, 128),
            (123, 192),
        ] {
            let env = &mut Bytes(up(1, 24));
            let value = text(&"x".repeat(length));
            let sealed = key().seal(env, PASSWORD, &value).unwrap();
            assert!(can_be_sealed(&sealed));
            let Value::Bytes(bytes) = &sealed else {
                panic!("plain");
            };
            assert_eq!(bytes.len(), 40 + plain, "{length}");
            assert_eq!(key().open(PASSWORD, &sealed), Ok(value));
        }
        for length in [0, 39, 40, 103, 105, 167] {
            assert!(!can_be_sealed(&Value::Bytes(vec![0; length])), "{length}");
        }
        assert!(can_be_sealed(&Value::Bytes(vec![0; 168])));
        assert!(!can_be_sealed(&text("a")));
    }

    #[test]
    fn debug_shows_no_key() {
        let (all, one) = (lock(vault()), key());
        let shown = format!("{all:?} {one:?}");
        assert!(!shown.contains("64, 65"), "{shown}");
        assert!(!shown.contains("244, 147"), "{shown}");
    }
}
