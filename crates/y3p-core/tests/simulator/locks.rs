//! The extra lock of single entries (`spec/lock.md`): what people do with it, and what must be
//! true of it after each edit, after each merge and at the end.
//!
//! The oracle compares the values as if nothing were sealed. They are opened here by the text of
//! the spec, not by the core. What is still sealed is what the rules here are about.

use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use y3p_core::cbor::{Value, decode, encode};
use y3p_core::crypto::{RecoveryCode, VaultKey, derive, open};
use y3p_core::test_tools::{lock_of, test_snapshot};
use y3p_core::{
    Approval, Credential, DeviceId, Edit, Entry, EntryId, EntryLock, EntrySummary, Env, Error,
    Field, HistoryField, Lock, NewHeader, OtherCopy, Saved, SavedState, Shared, Stamp, UploadMark,
    Vault, VaultId, decode_body, encode_body, fingerprint, open_file, read_header, seal_file,
};

use crate::client::View;
use crate::oracle::{How, Knowledge, Oracle, Snapshot, Spot, Tag, versions};
use crate::user::FIELDS;
use crate::world::{At, Machine, Tab, World, tag};

/// The field that says whether an entry is locked.
pub const LOCKED: u64 = 16;

/// A version of a secret that is sealed somewhere, by entry, field and stamp, and the hash of the
/// value in it: two copies of a device can write different ones with the same stamp.
pub type Seal = (EntryId, u64, Stamp, Tag);

/// The same without its value.
type Version = (EntryId, u64, Stamp);

/// How many earlier copies a device keeps.
const MOST_COPIES: usize = 2;

/// By entry, field and sealed bytes.
type Opened = BTreeMap<(EntryId, u64, Vec<u8>), Value>;

/// Opens what is sealed in one vault.
pub struct Keys {
    vault: VaultId,
    key: [u8; 32],
    lock: [u8; 32],
    /// The same bytes are looked at again and again.
    opened: RefCell<Opened>,
}

impl Keys {
    /// With the vault key and the lock key.
    pub fn new(vault: VaultId, key: [u8; 32], lock: [u8; 32]) -> Self {
        Self {
            vault,
            key,
            lock,
            opened: RefCell::default(),
        }
    }

    pub fn lock(&self) -> Lock {
        let key = VaultKey::from_bytes(&self.key).unwrap();
        lock_of(self.vault, &key, &self.lock)
    }

    /// Whether this is the lock key of the vault, by what it seals.
    pub fn is(&self, lock: &Lock) -> bool {
        struct Nothing;
        impl Env for Nothing {
            fn now_ms(&self) -> u64 {
                0
            }
            fn fill_random(&mut self, out: &mut [u8]) -> Result<(), Error> {
                out.fill(0);
                Ok(())
            }
        }
        let draft = |lock: &Lock| {
            lock.entry(EntryId([7; 16]))
                .seal_draft(&mut Nothing, b"draft")
        };
        draft(lock) == draft(&self.lock())
    }

    /// Section 3 of the lock. Every value that anybody seals here opens.
    fn open(&self, entry: EntryId, field: u64, value: &Value) -> Value {
        let Value::Bytes(sealed) = value else {
            return value.clone();
        };
        let place = (entry, field, sealed.clone());
        if let Some(value) = self.opened.borrow().get(&place) {
            return value.clone();
        }
        let info = [&b"y3p/1/lock"[..], &self.vault.0, &entry.0];
        let key = derive(&[&self.lock], &[], &info);
        let (nonce, rest) = sealed.split_first_chunk().expect("a nonce");
        let plain = open(&key, nonce, &[field as u8], rest);
        let plain = plain.unwrap_or_else(|error| {
            panic!("a sealed value of field {field} of {entry:?} gives {error:?}")
        });
        let length = u32::from_be_bytes(plain[..4].try_into().unwrap()) as usize;
        assert_eq!(plain.len(), (4 + length).next_multiple_of(64));
        assert!(plain[4 + length..].iter().all(|byte| *byte == 0));
        let value = decode(&plain[4..4 + length]).unwrap();
        assert!(needs_seal(&value), "{value:?} is sealed");
        self.opened.borrow_mut().insert(place, value.clone());
        value
    }

    /// The same contents without any lock. Everything else stays, also the stamps.
    pub fn open_all(&self, shared: &Shared) -> Shared {
        let mut opened = shared.clone();
        for (id, entry) in &mut opened.entries {
            for (_, number, _) in FIELDS {
                let Some(field) = entry.fields.get_mut(&number) else {
                    continue;
                };
                if !versions(field).iter().any(|(_, value)| is_sealed(value)) {
                    continue;
                }
                let mut history = field.to_value();
                for version in list(&mut history, 2) {
                    let Value::Array(version) = version else {
                        panic!("not a version");
                    };
                    version[1] = self.open(*id, number, &version[1]);
                }
                *field = Field::from_value(history).unwrap();
            }
        }
        opened
    }

    pub fn open_snapshot(&self, (shared, slots, notes): &Snapshot) -> Snapshot {
        (self.open_all(shared), slots.clone(), notes.clone())
    }
}

/// A list in the encoding of a history: 1 what is cleared, 2 the versions.
fn list(history: &mut Value, at: usize) -> &mut Vec<Value> {
    match history {
        Value::Array(parts) => match &mut parts[at] {
            Value::Array(list) => list,
            _ => panic!("not a list"),
        },
        _ => panic!("not a history"),
    }
}

fn is_sealed(value: &Value) -> bool {
    matches!(value, Value::Bytes(_))
}

/// Whether a locked entry must not have this value.
fn needs_seal(value: &Value) -> bool {
    !is_sealed(value) && *value != Value::Text(String::new())
}

/// Every version of every secret.
fn secrets(entry: &Entry) -> BTreeMap<(u64, Stamp), Value> {
    let mut all = BTreeMap::new();
    for (_, number, _) in FIELDS {
        let history = entry.fields.get(&number).map(versions).unwrap_or_default();
        all.extend(
            history
                .into_iter()
                .map(|(stamp, value)| ((number, stamp), value)),
        );
    }
    all
}

fn hash(value: &Value) -> Tag {
    tag(&encode(value).unwrap())
}

fn lock_field(entry: &Entry) -> Option<u64> {
    match entry.fields.get(&LOCKED)? {
        Field::Single(_, Value::Uint(value)) => Some(*value),
        _ => panic!("field 16 is not a number"),
    }
}

/// The secrets that its type has and whose value in use is sealed.
fn sealed_now(entry: &Entry) -> Vec<HistoryField> {
    let fields = FIELDS.iter().filter(|(_, number, kind)| {
        let current = entry.fields.get(number).map(versions).unwrap_or_default();
        let is_sealed = current.last().is_some_and(|(_, value)| is_sealed(value));
        is_sealed && kind.is_none_or(|kind| kind == entry.kind)
    });
    fields.map(|(field, ..)| *field).collect()
}

/// Section 4 of the lock.
pub fn is_locked(entry: &Entry) -> bool {
    lock_field(entry) == Some(1) || !sealed_now(entry).is_empty()
}

/// Whether a copy of it has to be locked: some version is sealed, or the field says so.
pub fn is_copied_locked(entry: &Entry) -> bool {
    is_locked(entry) || secrets(entry).values().any(is_sealed)
}

pub fn is_partly_locked(entry: &Entry) -> bool {
    is_locked(entry) && secrets(entry).values().any(needs_seal)
}

fn has_sealed(shared: &Shared) -> bool {
    let mut entries = shared.entries.values();
    entries.any(|entry| secrets(entry).values().any(is_sealed))
}

/// What an edit can do with the lock.
pub enum Key {
    /// None is given.
    None,
    Lock(EntryId),
    Unlock(EntryId),
    Edit(EntryId),
    Pick(EntryId),
    /// The entries that are brought back, and what each of them is in the copy.
    BringBack(BTreeMap<EntryId, Entry>),
    /// Everything of another vault goes into this one.
    Copy(Rc<Shared>),
}

impl Key {
    /// Whether it is for this entry.
    fn opens(&self, id: EntryId) -> bool {
        match self {
            Self::None => false,
            Self::Lock(of) | Self::Unlock(of) | Self::Edit(of) | Self::Pick(of) => *of == id,
            Self::BringBack(picked) => picked.contains_key(&id),
            Self::Copy(_) => true,
        }
    }
}

/// An earlier file of the vault that the client keeps on the device, for `open_copy` only.
#[derive(Clone)]
pub struct Earlier {
    pub file: Rc<[u8]>,
    /// Without any lock.
    pub shared: Rc<Shared>,
    /// As it is in the file.
    pub raw: Rc<Shared>,
    /// What its vault had seen. Nobody has seen anything of a vault with another id.
    pub knows: Option<Knowledge>,
}

fn check(is_right: bool, problem: impl FnOnce() -> String) -> Result<(), String> {
    if is_right { Ok(()) } else { Err(problem()) }
}

impl Oracle {
    /// What is sealed in this vault now.
    pub fn note_seals(&mut self, knows: &mut Knowledge, raw: &Shared) {
        for (id, entry) in &raw.entries {
            for ((field, stamp), value) in secrets(entry) {
                if is_sealed(&value) {
                    let value = self.keys.open(*id, field, &value);
                    let seal = (*id, field, stamp, hash(&value));
                    knows.seals.insert(seal);
                    self.seals.insert(seal);
                }
            }
        }
    }

    /// Whether a value was ever sealed with this stamp.
    pub fn was_sealed(&self, (id, field, stamp): Version) -> bool {
        let first = (id, field, stamp, [0; 8]);
        let mut seals = self.seals.range(first..);
        seals
            .next()
            .is_some_and(|(of, number, at, _)| (*of, *number, *at) == (id, field, stamp))
    }

    /// After an edit: what was sealed is the same, nobody has sealed anything without the key, and
    /// with it nothing plain is left in a locked entry.
    pub fn edited(&mut self, before: &Shared, after: &Shared, key: &Key) -> Result<(), String> {
        for (id, now) in &after.entries {
            let was = before.entries.get(id);
            if was == Some(now) {
                continue;
            }
            self.edited_entry(*id, was, now, key)
                .map_err(|problem| format!("{id:?}: {problem}"))?;
        }
        Ok(())
    }

    fn edited_entry(
        &mut self,
        id: EntryId,
        was: Option<&Entry>,
        now: &Entry,
        key: &Key,
    ) -> Result<(), String> {
        let has_key = key.opens(id);
        check(has_key || matches!(key, Key::None), || {
            "changed with the key of another entry".to_owned()
        })?;
        let there = match key {
            Key::BringBack(picked) => picked.get(&id),
            Key::Copy(source) => source.entries.get(&id),
            _ => None,
        };
        // Whatever is sealed there never gets plain on its way here.
        let is_locked_there = there.is_some_and(is_copied_locked);
        let was_locked = was.is_some_and(is_locked) || is_locked_there;

        let field = was.and_then(lock_field);
        let expected = match key {
            Key::Lock(_) => Some(1),
            Key::Unlock(_) => Some(0),
            _ if is_locked_there => Some(1),
            // A new entry gets every field of the copy.
            _ if was.is_none() => there.and_then(lock_field),
            _ => field,
        };
        let found = lock_field(now);
        check(found == expected, || {
            format!("field 16 is {found:?}, not {expected:?}")
        })?;

        let is_unlock = matches!(key, Key::Unlock(_));
        let must_seal = has_key && !is_unlock && (was_locked || is_locked(now));
        let old = was.map(secrets).unwrap_or_default();
        let new = secrets(now);
        if is_unlock {
            let is_kept = old.keys().all(|version| new.contains_key(version));
            check(is_kept, || "unlocking clears a version".to_owned())?;
        }
        for ((number, stamp), value) in &new {
            let problem = |what: &str| format!("the version {stamp:?} of field {number} {what}");
            let had = old.get(&(*number, *stamp));
            check(!must_seal || !needs_seal(value), || {
                problem("is plain after an edit with the key")
            })?;
            let is_new = had != Some(value);
            let Some(had) = had else {
                // Only a pick gives a sealed value to an entry that is not locked, or without a key.
                let mut of_field = old.iter().filter(|((of, _), _)| of == number);
                let is_picked = of_field.any(|(_, other)| other == value);
                let is_right = if must_seal {
                    true
                } else if is_sealed(value) {
                    is_picked && matches!(key, Key::None | Key::Pick(_))
                } else {
                    has_key || !was_locked || !needs_seal(value)
                };
                check(is_right, || problem("is written without the key"))?;
                // What only a sealed value says gets plain by unlocking alone.
                if there.is_some() && needs_seal(value) {
                    let sources = there.into_iter().chain(was).map(secrets);
                    let mut sources = sources.flatten();
                    let is_plain = sources.any(|((of, _), other)| of == *number && other == *value);
                    check(is_plain, || problem("was only sealed before"))?;
                }
                continue;
            };
            if is_new {
                check(!is_sealed(had), || problem("was sealed before"))?;
                let is_same = is_sealed(value) && self.keys.open(id, *number, value) == *had;
                check(is_same, || problem("has another value"))?;
                check(must_seal, || problem("is sealed for no reason"))?;
            }
        }
        self.says_nothing_about_guesses(&old, &new, key)
    }

    /// Of all values that this edit has sealed, only those have the same bytes that were plain
    /// and equal before it. So nobody sees whether a guess in the history is right, and two devices
    /// that had written the same get no conflict from the lock.
    fn says_nothing_about_guesses(
        &mut self,
        old: &BTreeMap<(u64, Stamp), Value>,
        new: &BTreeMap<(u64, Stamp), Value>,
        key: &Key,
    ) -> Result<(), String> {
        for (version, value) in new {
            let was = old.get(version);
            if !is_sealed(value) || was == Some(value) {
                continue;
            }
            if was.is_some() {
                self.count("plain version sealed in place");
            }
            let others = new.iter().filter(|(other, _)| *other != version);
            for (other, sealed) in others.filter(|(other, _)| other.0 == version.0) {
                let were_equal = was.is_some() && old.get(other) == was;
                // A pick takes the sealed value as it is.
                let is_pick = was.is_none() && matches!(key, Key::None | Key::Pick(_));
                check((value == sealed) == were_equal || is_pick, || {
                    format!("{version:?} and {other:?} have the same bytes, or should have")
                })?;
                if were_equal {
                    self.count("equal values sealed with the same bytes");
                }
            }
        }
        Ok(())
    }

    /// The list of entries says what is locked.
    pub fn shows_locks(&self, raw: &Shared, shown: &[EntrySummary]) -> Result<(), String> {
        for entry in shown {
            let is = &raw.entries[&entry.id];
            let expected = (is_locked(is), is_partly_locked(is), sealed_now(is));
            let given = (entry.locked, entry.partly_locked, entry.sealed.clone());
            check(given == expected, || {
                format!("{:?} is shown as {given:?}, not {expected:?}", entry.id)
            })?;
        }
        Ok(())
    }

    /// After a merge, a version is sealed if it was in one of the files, except in one whose entry
    /// was erased. Of several sealed values, the greatest one stays.
    pub fn merged_locks(
        &mut self,
        before: Option<&Shared>,
        (was, now): (Option<DeviceId>, DeviceId),
        (view, dropped): (&View, &BTreeSet<DeviceId>),
        after: &Snapshot,
    ) -> Result<(), String> {
        // The notes can know a file of a removed device from an earlier round.
        let files = self.merged_files(was, view, after).into_iter();
        let files = files.map(|file| &self.files[&file]);
        let files = files.filter(|file| !dropped.contains(&file.place));
        let files: Vec<_> = files.map(crate::oracle::File::raw).collect();
        let sources = files.iter().map(|file| (&**file, false));
        // All sealed values of a version, and the greatest one that surely stays.
        let mut sealed: BTreeMap<Version, (BTreeSet<Vec<u8>>, Vec<u8>)> = BTreeMap::new();
        let mut has_plain = BTreeSet::new();
        for (source, is_own) in sources.chain(before.map(|before| (before, true))) {
            for (id, entry) in &source.entries {
                let Some(joined) = after.0.entries.get(id) else {
                    continue;
                };
                let erased = after.0.erased.get(id);
                let is_erased = erased.is_some_and(|list| list.includes(&entry.included));
                let held = secrets(joined);
                for ((field, mut stamp), value) in secrets(entry) {
                    // This device took a new id, and its later stamps have that now.
                    let renamed = Stamp {
                        device: now,
                        ..stamp
                    };
                    if is_own && Some(stamp.device) == was && held.contains_key(&(field, renamed)) {
                        stamp = renamed;
                    }
                    let version = (*id, field, stamp);
                    if !is_sealed(&value) {
                        has_plain.insert(version);
                        continue;
                    }
                    let bytes = encode(&value).unwrap().to_vec();
                    let (all, greatest) = sealed.entry(version).or_default();
                    // One that is erased can still come along, with another copy of the entry.
                    if !is_erased && bytes > *greatest {
                        greatest.clone_from(&bytes);
                    }
                    all.insert(bytes);
                }
            }
        }
        for (id, entry) in &after.0.entries {
            for ((field, stamp), value) in secrets(entry) {
                let version = (*id, field, stamp);
                let found = sealed.get(&version);
                if !is_sealed(&value) {
                    check(
                        !found.is_some_and(|(_, greatest)| !greatest.is_empty()),
                        || format!("{version:?} is plain after a merge, but was sealed"),
                    )?;
                    continue;
                }
                let (all, greatest) = found.ok_or_else(|| {
                    format!("{version:?} is sealed after a merge, but was not before")
                })?;
                let bytes = encode(&value).unwrap().to_vec();
                check(all.contains(&bytes) && bytes >= *greatest, || {
                    format!("{version:?} has not the greatest sealed value")
                })?;
                if has_plain.contains(&version) {
                    self.count("sealed value stays, although a file has it plain");
                }
            }
            let was_partly = before.is_some_and(|before| {
                let before = before.entries.get(id);
                before.is_some_and(is_partly_locked)
            });
            if is_partly_locked(entry) && !was_partly {
                self.count("entry partly locked after a merge");
            }
        }
        Ok(())
    }

    /// The end: what somebody has sealed is sealed for all, and an entry that is locked has
    /// nothing plain but what was written by those who had not heard of that.
    pub fn end_locks(&mut self, raw: &Shared, opened: &Shared) -> Result<(), String> {
        let mut kinds = vec![];
        for (id, entry) in &raw.entries {
            let lock = Spot::Field(*id, LOCKED, None);
            let locks = match entry.fields.get(&LOCKED) {
                Some(Field::Single(stamp, on @ Value::Uint(1))) => self.who_wrote(&lock, stamp, on),
                _ => BTreeSet::new(),
            };
            let values = secrets(&opened.entries[id]);
            for ((field, stamp), value) in secrets(entry) {
                if is_sealed(&value) {
                    continue;
                }
                let spot = Spot::Field(*id, field, None);
                let writes = self.who_wrote(&spot, &stamp, &values[&(field, stamp)]);
                let is_known = |edit: &usize| {
                    let mut locks = locks.iter();
                    locks.any(|lock| {
                        let (lock, edit) = (*lock, *edit);
                        let knew = self.edits[edit].saw.contains(&lock);
                        self.edits[lock].saw.contains(&edit) || knew && !self.forged.contains(&edit)
                    })
                };
                let was_sealed = self.kept.seals.contains(&(*id, field, stamp, hash(&value)));
                // Two copies can write the same with one stamp: then nobody can say whose it is.
                let is_late =
                    !needs_seal(&value) || writes.is_empty() || !writes.iter().all(is_known);
                if is_late && !was_sealed {
                    if !locks.is_empty() && needs_seal(&value) {
                        kinds.push("plain value of a device that had not heard of the lock");
                    }
                    continue;
                }
                let why = self.why_plain((*id, field, stamp), &writes, &locks, entry);
                kinds.push(why.ok_or_else(|| {
                    let what = if was_sealed {
                        "was sealed"
                    } else {
                        "was known when the entry was locked"
                    };
                    format!("{stamp:?} in field {field} of {id:?} is plain, but {what}")
                })?);
            }
        }
        for kind in kinds {
            self.count(kind);
        }
        Ok(())
    }

    /// Three things can leave a value plain. Erasing an entry takes the lock and the sealed values
    /// with it, and an older copy can come back. And after a device took a new id, a version can be
    /// there with both, but only that of whoever locked the entry is sealed. Or whoever locked it
    /// had cleared that one, before or after, and the other one came later. Then the entry was either
    /// unlocked for good, or the user must see that a part of it is not locked. That the core says so
    /// is checked for every device (`shows_locks`).
    fn why_plain(
        &self,
        (id, field, stamp): Version,
        writes: &BTreeSet<usize>,
        locks: &BTreeSet<usize>,
        entry: &Entry,
    ) -> Option<&'static str> {
        let mut removals = self.kept.removals.iter().map(|at| &self.removals[*at]);
        let is_back = removals.any(|removal| {
            let saw = |edits: &BTreeSet<usize>| !removal.saw.is_disjoint(edits);
            removal.entry == id && removal.how == How::Erased && (saw(writes) || saw(locks))
        });
        if is_back {
            return Some("value is plain again: with an entry that came back");
        }
        let is_split = writes.iter().any(|edit| {
            let mut others = self.stamps(*edit).into_iter();
            others.any(|other| other != stamp && self.was_sealed((id, field, other)))
        });
        if is_split {
            return Some("value is plain with one device id, and sealed with another");
        }
        // Each edit that it can be was cleared by somebody who knew it.
        let is_cleared = |edit: &usize| {
            let other_ids = self
                .stamps(*edit)
                .into_iter()
                .filter(|other| *other != stamp);
            let mut removals = self.kept.removals.iter().map(|at| &self.removals[*at]);
            other_ids.count() > 0
                && removals.any(|removal| {
                    removal.entry == id && removal.how == How::Cleared && removal.saw.contains(edit)
                })
        };
        let is_cleared = !writes.is_empty() && writes.iter().all(is_cleared);
        let is_told = is_partly_locked(entry) || !is_locked(entry) && lock_field(entry) == Some(0);
        (is_cleared && is_told)
            .then_some("value is plain with one device id, and cleared with another")
    }
}

impl World {
    /// What is in an open vault, as it is, and without any lock.
    pub fn look(&mut self, at: At) -> (Snapshot, Snapshot) {
        let raw = test_snapshot(self.vault(at));
        let opened = self.oracle.keys.open_snapshot(&raw);
        (raw, opened)
    }

    fn entry(&mut self, at: At, id: EntryId) -> Entry {
        test_snapshot(self.vault(at)).0.entries[&id].clone()
    }

    // The key.

    /// What the user gives for one action: the master password, the kit, or what opens an earlier
    /// file. Whatever opens the vault gives the lock key too.
    pub fn approve(&mut self, at: At, by_password: bool) -> Approval {
        let slots = test_snapshot(self.vault(at)).1;
        let slot = &slots.recovery().unwrap().contents;
        let mut kits = self.oracle.kits.iter().filter(|(of, ..)| of == slot);
        let code = kits.find_map(|(.., code)| *code);
        let code = code.filter(|_| !by_password && self.random.percent(40));
        if let Some(code) = code {
            let code = RecoveryCode::from_bytes(&code).unwrap();
            self.oracle.count("lock key from the kit");
            let approval = self.vault(at).approve(Credential::Recovery(&code), None);
            return approval.expect("the kit gives the lock key");
        }
        let old = self.random.pick(&self.backups);
        let old = old.filter(|_| !by_password && self.random.percent(20));
        let tab = &self.devices[at.device].tabs[at.tab];
        let vault = tab.vault.as_ref().unwrap();
        let mut passwords = self.oracle.passwords.iter().rev();
        let approval = passwords.find_map(|password| {
            let secret = &self.secret;
            let credential = Credential::Password { password, secret };
            vault.approve(credential, old.as_deref()).ok()
        });
        if old.is_some() {
            self.oracle.count("lock key from an earlier file");
        }
        approval.expect("some password gives the lock key")
    }

    /// The lock key, for one action.
    pub fn lock_key(&mut self, at: At) -> Lock {
        let lock = self.approve(at, false).into_lock();
        assert!(self.oracle.keys.is(&lock), "a credential gives another key");
        lock
    }

    /// Everything that opens a file of the vault gives the lock key, also from an earlier one.
    pub fn check_lock_keys(&mut self, file: &[u8]) {
        let mut opened = 0;
        let codes = self.oracle.kits.iter().filter_map(|(.., code)| *code);
        let codes: Vec<_> = codes
            .map(|code| RecoveryCode::from_bytes(&code).unwrap())
            .collect();
        let passwords = self.oracle.passwords.iter();
        let secret = &self.secret;
        let passwords = passwords.map(|password| Credential::Password { password, secret });
        for credential in passwords.chain(codes.iter().map(Credential::Recovery)) {
            if let Ok(lock) = OtherCopy::open_lock(file, credential) {
                assert!(self.oracle.keys.is(&lock), "a file has another lock key");
                opened += 1;
            }
        }
        assert!(opened > 0, "nothing opens a file");
        let key = OtherCopy::open_lock(file, Credential::Key(&self.key));
        assert_eq!(key.err(), Some(Error::WrongCredential));
    }

    /// This must fail, and change nothing.
    pub fn refused<T>(
        &mut self,
        at: At,
        error: Error,
        attempt: impl FnOnce(&mut Vault, &mut Machine) -> Result<T, Error>,
    ) {
        let mut env = self.machine(at.device);
        let vault = self.vault(at);
        let before = (test_snapshot(vault), vault.needs_saving());
        assert_eq!(attempt(vault, &mut env).err(), Some(error));
        let after = (test_snapshot(vault), vault.needs_saving());
        assert!(before == after, "a refused edit changes something");
        if error == Error::Locked {
            self.oracle.count("refused without the key");
        }
    }

    // What the user does.

    pub fn lock_entry(&mut self, at: At, id: EntryId) {
        let before = self.entry(at, id);
        let is_on = lock_field(&before) == Some(1);
        self.oracle.count(match (is_on, is_partly_locked(&before)) {
            (true, true) => "partly locked entry locked again",
            (true, false) => "entry locked for nothing",
            _ => "entry locked",
        });
        let key = self.lock_key(at).entry(id);
        let what = format!("locks {}", self.entry_name(id));
        let needed_saving = self.vault(at).needs_saving();
        self.change_with(at, what, &Key::Lock(id), |vault, env| {
            vault.lock_entry(env, &key)
        });
        if is_on && !is_partly_locked(&before) {
            assert!(self.entry(at, id) == before, "locking again changes it");
            assert_eq!(self.vault(at).needs_saving(), needed_saving);
        }
        self.seal_copies(at, id, &key);
    }

    /// The user ends a conflict first, or leaves it.
    pub fn unlock_entry(&mut self, at: At, id: EntryId) {
        let key = self.lock_key(at).entry(id);
        let mut list = self.vault(at).list().into_iter();
        let shown = list.find(|entry| entry.id == id).unwrap();
        if !shown.locked || !shown.conflicts.is_empty() {
            self.refused(at, Error::NotAllowedForType, |vault, env| {
                vault.unlock_entry(env, &key)
            });
            if !shown.locked {
                return;
            }
            self.oracle
                .count("entry not unlocked because of a conflict");
        }
        for field in shown.conflicts {
            if field == HistoryField::SitePasskey {
                self.oracle.count("passkey of an entry in conflict");
            }
            let versions = self.vault(at).reveal_locked(&key, field).unwrap();
            self.choose(at, id, field, versions[0].stamp);
        }
        let (raw, opened) = self.look(at);
        let sealed = sealed_now(&raw.0.entries[&id]);
        let what = format!("unlocks {}", self.entry_name(id));
        self.oracle.count("entry unlocked for good");
        self.change_with(at, what, &Key::Unlock(id), |vault, env| {
            vault.unlock_entry(env, &key)
        });
        // The values in use are the same, and plain now.
        let after = self.entry(at, id);
        assert!(!is_locked(&after), "an unlocked entry counts as locked");
        for (field, number, _) in FIELDS {
            let current = |entry: &Entry| versions(entry.fields.get(&number)?).pop();
            let (before, after) = (current(&opened.0.entries[&id]), current(&after));
            if sealed.contains(&field) {
                assert_eq!(
                    before.map(|(_, value)| value),
                    after.map(|(_, value)| value)
                );
            } else {
                assert_eq!(before, after);
            }
        }
    }

    /// Writes with the key if that is needed, sometimes after a try without it.
    pub fn edit_with_key(&mut self, at: At, id: EntryId, what: String, edit: Edit) {
        let entry = self.entry(at, id);
        let needs_key = is_locked(&entry) && edit_needs_key(&entry, &edit);
        if needs_key && self.random.percent(40) {
            let edit = edit.clone();
            self.refused(at, Error::Locked, |vault, env| {
                vault.edit(env, id, vec![edit])
            });
        }
        // The key is no harm for other edits, and seals what is still plain.
        if !needs_key && !self.random.percent(10) {
            self.change(at, what, |vault, env| vault.edit(env, id, vec![edit]));
            return;
        }
        if is_locked(&entry) {
            self.oracle.count("locked entry edited with the key");
        }
        let key = self.lock_key(at).entry(id);
        self.change_with(at, what, &Key::Edit(id), |vault, env| {
            vault.edit_locked(env, &key, vec![edit])
        });
        self.seal_copies(at, id, &key);
    }

    /// Picks a version. Only a plain one of a locked entry needs the key.
    pub fn choose(&mut self, at: At, id: EntryId, field: HistoryField, pick: Stamp) {
        let entry = self.entry(at, id);
        let number = FIELDS.iter().find(|(of, ..)| *of == field).unwrap().1;
        let value = &secrets(&entry)[&(number, pick)];
        let needs_key = is_locked(&entry) && needs_seal(value);
        let what = format!("picks {pick:?} of {field:?} in {}", self.entry_name(id));
        if !needs_key && !self.random.percent(10) {
            if is_sealed(value) {
                self.oracle.count("sealed version picked without the key");
            }
            self.change(at, what, |vault, env| {
                vault.choose_version(env, id, field, pick)
            });
            return;
        }
        if needs_key {
            self.oracle.count("plain version of a locked entry picked");
            self.refused(at, Error::Locked, |vault, env| {
                vault.choose_version(env, id, field, pick)
            });
        }
        let key = self.lock_key(at).entry(id);
        self.change_with(at, what, &Key::Pick(id), |vault, env| {
            vault.choose_version_locked(env, &key, field, pick)
        });
        self.seal_copies(at, id, &key);
    }

    /// Whoever looks at an entry without the key sees nothing that is sealed.
    pub fn look_without_key(&mut self, at: At, id: EntryId) {
        let entry = self.entry(at, id);
        let env = self.machine(at.device);
        let vault = self.vault(at);
        for (field, number, _) in FIELDS {
            let history = entry.fields.get(&number).map(versions).unwrap_or_default();
            let shown = vault.reveal(id, field).unwrap();
            assert_eq!(shown.len(), history.len());
            for version in shown {
                let mut history = history.iter();
                let (_, value) = history.find(|(stamp, _)| *stamp == version.stamp).unwrap();
                assert_eq!(version.locked, is_sealed(value));
                assert!(!version.unreadable && (!version.locked || version.value.is_empty()));
            }
        }
        if entry.kind == 1 && !entry.in_trash() {
            let is_open = !sealed_now(&entry).contains(&HistoryField::Otp);
            assert_eq!(vault.code(&env, id).is_ok(), is_open);
        }
    }

    // Earlier copies on this device.

    /// A client keeps the file that it has saved last.
    pub fn keep_copy(&mut self, at: At) -> Option<()> {
        let file = self.disk(at)?.saved.file.clone();
        let copy = self.earlier(&file.into());
        self.oracle.count("earlier copy kept");
        self.say(at.device, "keeps a copy of what it has saved");
        let copies = &mut self.device(at).copies;
        copies.insert(0, copy);
        copies.truncate(MOST_COPIES);
        Some(())
    }

    /// A file that some vault had saved.
    pub fn earlier(&self, file: &Rc<[u8]>) -> Earlier {
        let saved = self.oracle.file(file);
        Earlier {
            file: Rc::clone(file),
            shared: Rc::clone(&saved.shared),
            raw: saved.raw(),
            knows: Some(saved.knows.clone()),
        }
    }

    /// Seals the secrets of an entry in every copy that the device keeps, as after each edit with
    /// the key.
    fn seal_copies(&mut self, at: At, id: EntryId, key: &EntryLock) {
        if !is_locked(&self.entry(at, id)) {
            return;
        }
        for number in 0..self.devices[at.device].copies.len() {
            let copy = self.devices[at.device].copies[number].clone();
            let entry = copy.raw.entries.get(&id);
            let has_plain = entry.is_some_and(|entry| secrets(entry).values().any(needs_seal));
            let mut env = self.machine(at.device);
            let sealed = self.vault(at).seal_copy(&mut env, &[key], &copy.file);
            let sealed = sealed.unwrap();
            assert_eq!(sealed.is_some(), has_plain);
            let Some(file) = sealed else {
                continue;
            };
            self.oracle.count("earlier copy sealed");
            let raw = self.contents(&file);
            assert!(self.oracle.keys.open_all(&raw) == *copy.shared);
            assert!(!secrets(&raw.entries[&id]).values().any(needs_seal));
            for (other, entry) in &raw.entries {
                assert!(*other == id || copy.raw.entries[other] == *entry);
            }
            for (version, value) in secrets(&copy.raw.entries[&id]) {
                let is_kept = secrets(&raw.entries[&id])[&version] == value;
                assert!(is_kept || !is_sealed(&value), "a copy is sealed again");
            }
            let of = |file: &[u8]| {
                let header = read_header(file).unwrap();
                (header.vault, header.device, header.sequence, header.slots)
            };
            assert!(of(&file) == of(&copy.file));
            let again = self.vault(at).seal_copy(&mut env, &[key], &file);
            assert!(again.unwrap().is_none());
            let (file, raw) = (file.into(), Rc::new(raw));
            self.devices[at.device].copies[number] = Earlier { file, raw, ..copy };
        }
    }

    fn contents(&self, file: &[u8]) -> Shared {
        let (header, body) = open_file(file, &self.key, None).unwrap();
        decode_body(&body, header.min_reader, header.device)
            .unwrap()
            .0
    }

    /// After a new password or kit, the copies open with that too.
    pub fn rewrite_copies(&mut self, at: At) {
        for number in 0..self.devices[at.device].copies.len() {
            let mut env = self.machine(at.device);
            let copy = self.devices[at.device].copies[number].clone();
            let file = self.vault(at).rewrite_copy(&mut env, &copy.file).unwrap();
            assert!(self.contents(&file) == *copy.raw);
            self.check_lock_keys(&file);
            let file = file.into();
            self.devices[at.device].copies[number] = Earlier { file, ..copy };
        }
    }

    // Somebody with the vault key.

    /// Writes the next file of this device by hand. The oracle takes that as an edit.
    pub fn forge(
        &mut self,
        at: At,
        id: EntryId,
        what: &str,
        change: impl FnOnce(&mut Entry, Stamp),
    ) -> Option<()> {
        // From exactly what is saved.
        self.tab(at).vault = None;
        self.open(at)?;
        let (raw, opened) = self.look(at);
        let device = self.vault(at).device();
        let mut forged = raw.clone();
        forged.2.last_tick += 1;
        let tick = forged.2.last_tick;
        let entry = forged.0.entries.get_mut(&id).unwrap();
        let stamp = Stamp { tick, device };
        change(entry, stamp);
        entry.included.add(&stamp);

        let found = self.disk(at)?.saved.clone();
        let header = read_header(&found.file).unwrap();
        let new = NewHeader {
            min_reader: 1,
            vault: self.vault,
            device,
            sequence: header.sequence + 1,
            slots: forged.1.clone(),
        };
        let body = encode_body(&forged.0, &forged.2, device).unwrap();
        let mut env = self.machine(at.device);
        let file = seal_file(&mut env, &new, &self.key, &body).unwrap();
        let state = SavedState {
            file: fingerprint(&file),
            mark: UploadMark::None,
            ..found.state
        };
        let saved = Saved { file, state };

        let now = self.now(at.device);
        let after = self.oracle.keys.open_snapshot(&forged);
        let Tab {
            knows, storage_ms, ..
        } = &mut self.devices[at.device].tabs[at.tab];
        let times = (now, *storage_ms);
        let first = self.oracle.edits.len();
        let result = self.oracle.changed(knows, device, &opened, &after, times);
        let last = self.oracle.edits.len();
        self.oracle.forged.extend(first..last);
        self.oracle.sealed(&saved, Some(&found), &forged, knows);
        let name = self.entry_name(id);
        self.say(at.device, format!("forges {what} in {name}"));
        self.must(result);
        self.write(at, saved);
        self.tab(at).vault = None;
        self.open(at)
    }

    /// Says that the entry is not locked.
    pub fn forge_unlocked(&mut self, at: At, id: EntryId) -> Option<()> {
        self.oracle.count("field 16 forged");
        self.forge(at, id, "that nothing is locked", |entry, stamp| {
            let off = Field::Single(stamp, Value::Uint(0));
            entry.fields.insert(LOCKED, off);
        })
    }

    /// Puts a plain value into the history of a secret, as its newest version.
    pub fn forge_value(&mut self, at: At, id: EntryId, number: u64, value: Value) -> Option<()> {
        self.oracle.count("plain value forged");
        self.forge(at, id, "a plain value", |entry, stamp| {
            let mut history = entry.fields[&number].to_value();
            // As `write` in section 6 of merging has it: everything in it was seen.
            let mut seen: BTreeMap<Vec<u8>, u64> = BTreeMap::new();
            let mut see = |tick: &Value, device: &Value| match (tick, device) {
                (Value::Uint(tick), Value::Bytes(device)) => {
                    let last = seen.entry(device.clone()).or_default();
                    *last = (*last).max(*tick);
                }
                _ => panic!("not a stamp"),
            };
            let mut see_list = |list: &[Value]| {
                for last in list {
                    if let Value::Array(last) = last {
                        see(&last[1], &last[0]);
                    }
                }
            };
            see_list(list(&mut history, 1));
            for version in list(&mut history, 2).iter() {
                if let Value::Array(version) = version
                    && let [Value::Array(stamp), _, Value::Array(list)] = &version[..]
                {
                    see_list(list);
                    see_list(&[Value::Array(vec![stamp[1].clone(), stamp[0].clone()])]);
                }
            }
            let seen = seen
                .into_iter()
                .map(|(device, tick)| Value::Array(vec![Value::Bytes(device), Value::Uint(tick)]));
            let seen = Value::Array(seen.collect());
            let device = Value::Bytes(stamp.device.0.to_vec());
            let stamp = Value::Array(vec![Value::Uint(stamp.tick), device]);
            list(&mut history, 2).push(Value::Array(vec![stamp, value, seen]));
            let history = Field::from_value(history).unwrap();
            entry.fields.insert(number, history);
        })
    }

    /// One of these, with a value that is the secret itself or another one.
    pub fn forge_something(&mut self, at: At, id: EntryId) -> Option<()> {
        let (raw, opened) = self.look(at);
        if self.random.percent(50) {
            return self.forge_unlocked(at, id);
        }
        let sealed = secrets(&raw.0.entries[&id]).into_iter();
        let sealed = sealed.filter(|(_, value)| is_sealed(value));
        let sealed: Vec<_> = sealed.map(|(version, _)| version).collect();
        let guessed = self.random.pick(&sealed)?;
        let value = secrets(&opened.0.entries[&id])[&guessed].clone();
        self.forge_value(at, id, guessed.0, value)
    }

    /// Whether a comparison or a copy needs the keys.
    pub fn needs_locks(here: &Shared, there: &Shared) -> bool {
        has_sealed(here) || has_sealed(there)
    }
}

/// Whether an edit of a locked entry needs the key: a secret, or a website that is new or counts
/// for its subdomains now.
fn edit_needs_key(entry: &Entry, edit: &Edit) -> bool {
    match edit {
        Edit::Notes(text) | Edit::Password(text) | Edit::Token(text) => !text.is_empty(),
        Edit::Otp(_) => true,
        Edit::SiteRecoveryCodes(codes) => !codes.is_empty(),
        Edit::AddWebsite {
            address,
            subdomains,
        } => {
            let held = match entry.fields.get(&10) {
                Some(Field::Items(items)) => items
                    .iter()
                    .find(|(key, _)| key.0 == Value::Text(address.to_string()))
                    .map(|(_, (_, value))| value.clone()),
                _ => None,
            };
            match held {
                None | Some(Value::Null) => true,
                Some(value) => *subdomains && value == Value::Uint(0),
            }
        }
        _ => false,
    }
}
