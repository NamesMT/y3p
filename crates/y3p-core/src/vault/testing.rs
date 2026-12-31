//! Helpers for the unit tests of the vault.

use std::cell::Cell;
use std::collections::BTreeMap;

use sha2::{Digest, Sha256};

use super::{
    Answers, Credential, FinishedUpload, Join, NewDevice, ReadyUpload, Report, Restored, Round,
    RoundOutcome, Saved, SavedState, StartedUpload, StoredFile, ToSave, UploadCheck, UploadMark,
    UploadNeed, UploadStart, Vault,
};
use crate::cbor::Value;
use crate::crypto::{RecoveryCode, SecretKey, VaultKey};
use crate::file::short;
use crate::testing::{BODY, SECRET, example_slots, hex, seen, up};
use crate::{
    ClockCheck, ClockReport, DeviceId, Edit, Entry, EntryId, EntryType, Env, Error, Field, History,
    HistoryField, Known, NewHeader, Notes, Record, Shared, Slots, Stamp, VaultId, encode_body,
    fingerprint, seal_file,
};

/// The time of the worked example in section 12 of the format, and its first
/// tick.
pub const NOW: u64 = 1_798_761_600_000;
pub const T: u64 = NOW * 65_536;
pub const DAY: u64 = 86_400_000;

pub const PASSWORD: &str = "horse-battery";

/// A clock that only tests move, and random bytes that never repeat.
pub struct Machine {
    pub now: u64,
    /// These come first.
    pub given: Vec<u8>,
    /// How often random bytes can still be taken.
    pub fills: u64,
    /// How often the clock was read.
    pub reads: Cell<u64>,
}

impl Machine {
    pub fn at(now: u64) -> Self {
        Self {
            now,
            given: vec![],
            fills: u64::MAX,
            reads: Cell::new(0),
        }
    }
}

impl Env for Machine {
    fn now_ms(&self) -> u64 {
        self.reads.set(self.reads.get() + 1);
        self.now
    }

    fn fill_random(&mut self, out: &mut [u8]) -> Result<(), Error> {
        self.fills = self.fills.checked_sub(1).ok_or(Error::RandomFailed)?;
        let given = self.given.len().min(out.len());
        let (first, rest) = out.split_at_mut(given);
        first.clone_from_slice(&self.given.drain(..given).collect::<Vec<_>>());
        for (chunk, block) in rest.chunks_mut(32).zip(0_u64..) {
            let bytes = Sha256::digest([self.fills.to_be_bytes(), block.to_be_bytes()].concat());
            chunk.clone_from_slice(&bytes[..chunk.len()]);
        }
        Ok(())
    }
}

/// The entry of the example.
pub fn entry() -> EntryId {
    EntryId(up(0xf0, 16).try_into().unwrap())
}

/// The vault and device of the example.
pub fn place() -> (VaultId, DeviceId) {
    (
        VaultId(up(0, 16).try_into().unwrap()),
        DeviceId(up(0xa1, 8).try_into().unwrap()),
    )
}

pub fn key() -> VaultKey {
    VaultKey::from_bytes(&up(0x20, 32)).unwrap()
}

pub fn secret() -> SecretKey {
    SecretKey::from_bytes(&hex(SECRET)).unwrap()
}

pub fn code() -> RecoveryCode {
    RecoveryCode::from_bytes(&up(0x50, 16)).unwrap()
}

/// A file of the example's device with these contents and its key.
pub fn file(min_reader: u16, sequence: u64, slots: Slots, body: &[u8]) -> Vec<u8> {
    let (vault, device) = place();
    let header = NewHeader {
        min_reader,
        vault,
        device,
        sequence,
        slots,
    };
    seal_file(&mut Machine::at(0), &header, &key(), body).unwrap()
}

/// As if this was saved.
pub fn saved(file: Vec<u8>) -> Saved {
    marked(file, UploadMark::None)
}

/// The same with a mark about this file.
pub fn marked(file: Vec<u8>, mark: UploadMark) -> Saved {
    let state = SavedState {
        file: fingerprint(&file),
        mark,
        ..SavedState::default()
    };
    Saved { file, state }
}

/// Step 1 of an upload, with nothing in storage.
pub fn ready(vault: &Vault) -> ReadyUpload {
    match vault.check_before_upload(None) {
        Ok(UploadCheck::Continue(ready)) => ready,
        other => panic!("not ready: {other:?}"),
    }
}

/// What a client does with the results. Most tests are not about what is saved
/// meanwhile, so these do not ask for it.
impl Vault {
    pub fn save(&mut self, env: &mut Machine) -> Result<Saved, Error> {
        let saved = self.seal_next(env, None)?;
        self.confirm_saved(&saved)?;
        Ok(saved)
    }

    /// As if everything until now was saved in the last file.
    pub fn pretend_saved(&mut self) {
        self.saved.as_mut().unwrap().changes = self.changes;
    }

    pub fn finish(&mut self, mut round: Round) -> Result<ToSave, Error> {
        self.check_base(&round)?;
        Ok(self.apply_round(&mut round))
    }

    pub fn stop(&mut self, mut round: Round) -> Result<ToSave, Error> {
        self.check_base(&round)?;
        Ok(self.leave_round(&mut round))
    }

    /// Steps 1 and 2 of an upload, with nothing in storage. Gives what is saved then.
    pub fn start_upload(&mut self, saved: &Saved) -> (Saved, StartedUpload) {
        let started = self.upload_started(saved, ready(self));
        let Ok(UploadStart::Upload(state, upload)) = started else {
            panic!("not started: {started:?}");
        };
        let file = saved.file.clone();
        let saved = Saved { file, state };
        self.confirm_saved(&saved).unwrap();
        (saved, upload)
    }

    /// The whole upload.
    pub fn finish_upload(&mut self, env: &Machine, saved: &Saved) -> Saved {
        let (mut saved, upload) = self.start_upload(saved);
        let state = self.upload_finished(env, &saved, &upload);
        saved.state = state.unwrap().unwrap();
        self.confirm_saved(&saved).unwrap();
        saved
    }
}

/// Opens a file without the time that Argon2id takes.
pub fn open(env: &Machine, saved: &Saved) -> Result<Vault, Error> {
    open_as(env, saved, place().1)
}

/// The same on another device.
pub fn open_as(env: &Machine, saved: &Saved, device: DeviceId) -> Result<Vault, Error> {
    let key = key();
    let credential = Credential::Key(&key);
    let place = (place().0, device);
    Vault::unlock(env, saved, place, credential, ClockReport::default())
}

/// The vault of the example, opened on its own day.
pub fn example() -> Vault {
    open(&Machine::at(NOW), &example_saved()).unwrap()
}

/// What it is opened from.
pub fn example_saved() -> Saved {
    saved(file(1, 1, example_slots(), &hex(BODY)))
}

/// What another device has in its file.
#[derive(Clone)]
pub struct Other {
    pub device: DeviceId,
    pub sequence: u64,
    pub slots: Slots,
    pub shared: Shared,
    pub notes: Notes,
}

impl Other {
    /// With the contents of the example, and nothing in its notes.
    pub fn new(device: DeviceId, sequence: u64) -> Self {
        Self {
            device,
            sequence,
            slots: example_slots(),
            shared: example().shared,
            notes: Notes::default(),
        }
    }

    pub fn file(&self) -> Vec<u8> {
        self.file_for(1, place().0, &key())
    }

    pub fn file_for(&self, min_reader: u16, vault: VaultId, key: &VaultKey) -> Vec<u8> {
        let header = NewHeader {
            min_reader,
            vault,
            device: self.device,
            sequence: self.sequence,
            slots: self.slots.clone(),
        };
        let body = encode_body(&self.shared, &self.notes, self.device).unwrap();
        seal_file(&mut Machine::at(0), &header, key, &body).unwrap()
    }

    /// How notes remember its file.
    pub fn known(&self) -> Known {
        let recent = &self.notes.uploads;
        Known {
            sequence: self.sequence,
            short_fingerprint: short_of(&self.file()),
            latest_date: self.notes.latest_date,
            recent: recent[recent.len().saturating_sub(20)..].to_vec(),
        }
    }
}

/// The slots of the example and one of an unknown type with this many bytes.
pub fn slots(kind: u8, tick: u64, length: u32) -> Slots {
    let mut bytes = example_slots().to_bytes();
    bytes.push(kind);
    bytes.extend([7; 16]);
    bytes.extend(tick.to_be_bytes());
    bytes.extend([8; 8]);
    bytes.extend(length.to_be_bytes());
    bytes.resize(bytes.len() + usize::try_from(length).unwrap(), 9);
    Slots::from_bytes(&bytes).unwrap()
}

/// The slots of the example, as if a device had replaced the password (1) or the kit (2)
/// then.
pub fn replaced(kind: u8, stamp: Stamp) -> Slots {
    let mut bytes = example_slots().to_bytes();
    let slot = if kind == 1 { 0 } else { 37 + 185 };
    assert_eq!(bytes[slot], kind);
    bytes[slot + 17..][..8].clone_from_slice(&stamp.tick.to_be_bytes());
    bytes[slot + 25..][..8].clone_from_slice(&stamp.device.0);
    // Somewhere in the wrapped key: it is a new one.
    bytes[slot + 37 + 100] ^= 0xff;
    Slots::from_bytes(&bytes).unwrap()
}

/// The slots of the example with other contents in the password slot, which only a later version
/// knows.
pub fn later_password(stamp: Stamp, contents: &[u8]) -> Slots {
    let recovery = &example_slots().to_bytes()[37 + 185..];
    let length = u32::try_from(contents.len()).unwrap().to_be_bytes();
    let (tick, device) = (stamp.tick.to_be_bytes(), stamp.device.0);
    let bytes = [
        &[1][..],
        &[0; 16],
        &tick,
        &device,
        &length,
        contents,
        recovery,
    ];
    Slots::from_bytes(&bytes.concat()).unwrap()
}

pub fn short_of(file: &[u8]) -> [u8; 8] {
    short(&fingerprint(file))
}

/// Devices that sync through one storage.
pub struct World {
    pub env: Machine,
    pub stored: BTreeMap<DeviceId, Vec<u8>>,
}

impl World {
    /// The vault of the example, uploaded.
    pub fn new() -> (Self, Vault) {
        let mut world = Self {
            env: Machine::at(NOW),
            stored: BTreeMap::new(),
        };
        let mut vault = example();
        world.upload(&mut vault);
        (world, vault)
    }

    /// Seals and uploads. Gives what is saved then.
    pub fn upload(&mut self, vault: &mut Vault) -> Saved {
        let saved = vault.save(&mut self.env).unwrap();
        self.upload_saved(vault, &saved)
    }

    /// Uploads what the vault was unlocked from or saved as.
    pub fn upload_saved(&mut self, vault: &mut Vault, saved: &Saved) -> Saved {
        let saved = vault.finish_upload(&self.env, saved);
        self.stored.insert(vault.device, saved.file.clone());
        saved
    }

    /// Removes a device whose file in storage the vault knows.
    pub fn remove(&mut self, vault: &mut Vault, device: DeviceId) {
        let stored = self.stored.get(&device);
        let stored = stored.map(|file| &file[..]);
        vault.remove_device(&self.env, device, stored).unwrap();
    }

    /// Seals, and makes a backup of the saved file as a client does.
    pub fn export(&mut self, vault: &mut Vault) -> Vec<u8> {
        let mut saved = vault.save(&mut self.env).unwrap();
        saved.state = vault.export_started(&saved).unwrap();
        vault.confirm_saved(&saved).unwrap();
        saved.file
    }

    /// Restores a backup on a new device, without syncing.
    pub fn restore(&mut self, backup: &[u8]) -> Vault {
        let (key, clock) = (key(), ClockReport::default());
        let env = &mut self.env;
        new_device(Vault::restore_backup(
            env,
            backup,
            Credential::Key(&key),
            "Phone",
            clock,
        ))
        .vault
    }

    /// A round in which the device learns that it was removed. Gives what is saved
    /// then.
    pub fn learn_removal(&mut self, vault: &mut Vault, saved: &Saved) -> Saved {
        let round = self.prepare(vault);
        assert_eq!(*round.outcome(), RoundOutcome::Removed);
        let ToSave::State(state) = vault.finish(round).unwrap() else {
            panic!("nothing to save");
        };
        let file = saved.file.clone();
        Saved { file, state }
    }

    pub fn prepare(&mut self, vault: &Vault) -> Round {
        self.prepare_with(vault, Answers::default())
    }

    pub fn prepare_with(&mut self, vault: &Vault, answers: Answers) -> Round {
        let files = self.stored.iter();
        let files: Vec<_> = files
            .map(|(device, bytes)| StoredFile {
                device: *device,
                bytes,
            })
            .collect();
        let listed: Vec<_> = self.stored.keys().copied().collect();
        let round = vault.prepare_round(&mut self.env, &files, Some(&listed), answers);
        round.unwrap()
    }

    /// A round with every file in storage, which must be complete.
    pub fn round(&mut self, vault: &mut Vault) -> (Vec<Report>, ToSave) {
        let round = self.prepare(vault);
        assert_eq!(*round.outcome(), RoundOutcome::Complete);
        let reports = round.reports().collect();
        (reports, vault.finish(round).unwrap())
    }

    /// A round, then an upload if one is needed.
    pub fn sync(&mut self, vault: &mut Vault) -> Vec<Report> {
        let (reports, _) = self.round(vault);
        if vault.needs_saving() {
            let saved = vault.save(&mut self.env).unwrap();
            if vault.needs_upload(&self.env) == Ok(UploadNeed::Now) {
                self.upload_saved(vault, &saved);
            }
        } else if vault.needs_upload(&self.env) == Ok(UploadNeed::Now) {
            self.upload(vault);
        }
        reports
    }

    /// A new device that joins with the vault key, and uploads.
    pub fn join(&mut self) -> Vault {
        let files = self.stored.iter();
        let files: Vec<_> = files
            .map(|(device, bytes)| StoredFile {
                device: *device,
                bytes,
            })
            .collect();
        let key = key();
        let join = Join {
            vault: place().0,
            device: None,
            files: &files,
            listed: None,
            credential: Credential::Key(&key),
            device_name: "Phone",
            pairing: None,
        };
        let mut new = Vault::join(&mut self.env, &join, ClockReport::default()).unwrap();
        self.upload(&mut new.vault);
        new.vault
    }
}

/// What restoring gives, unless it is read-only.
pub fn new_device(restored: Result<Restored, Error>) -> NewDevice {
    match restored.unwrap() {
        Restored::New(device) => *device,
        Restored::ReadOnly(_) => panic!("read-only"),
    }
}

pub fn password(text: &str) -> Edit {
    Edit::Password(text.to_owned().into())
}

/// A vault with one password, uploaded, and what is saved then.
pub fn with_password() -> (World, Vault, EntryId, Saved) {
    let (mut world, mut vault) = World::new();
    let env = &mut world.env;
    let edits = vec![password("start")];
    let id = vault.add_entry(env, EntryType::Password, edits).unwrap();
    let saved = world.upload(&mut vault);
    world.env.now += 1000;
    (world, vault, id, saved)
}

/// The different values of all its versions.
pub fn passwords(vault: &Vault, id: EntryId) -> Vec<String> {
    let versions = vault.reveal(id, HistoryField::Password).unwrap();
    let mut values: Vec<_> = versions.iter().map(|v| v.value.to_string()).collect();
    values.sort();
    values.dedup();
    values
}

/// Everything in a vault that an operation can change.
#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot {
    device: DeviceId,
    slots: Slots,
    pub shared: Shared,
    pub notes: Notes,
    saved: Option<SavedState>,
    pub to_confirm: Option<SavedState>,
    pub removed: bool,
    pub last_finished: Option<FinishedUpload>,
    clock: ClockCheck,
    pub unsaved: bool,
}

pub fn snapshot(vault: &Vault) -> Snapshot {
    Snapshot {
        device: vault.device,
        slots: vault.slots.clone(),
        shared: vault.shared.clone(),
        notes: vault.notes.clone(),
        saved: vault.saved.map(|file| file.state),
        to_confirm: vault.to_confirm.map(|file| file.state),
        removed: vault.removed,
        last_finished: vault.last_finished,
        clock: vault.clock,
        unsaved: vault.needs_saving(),
    }
}

pub fn text(text: &str) -> Value {
    Value::Text(text.into())
}

pub fn name(text: &str) -> Edit {
    Edit::Name(text.to_owned().into())
}

/// The value and tick of a single.
pub fn single(record: &Record, field: u64) -> (u64, Value) {
    match &record[&field] {
        Field::Single(stamp, value) => (stamp.tick, value.clone()),
        other => panic!("another kind: {other:?}"),
    }
}

pub fn entry_of(kind: u64, fields: &[(u64, Field)]) -> Entry {
    let stamps = fields.iter().flat_map(|(_, field)| field.stamps());
    let stamps: Vec<Stamp> = stamps.copied().collect();
    Entry {
        kind,
        included: seen(&stamps),
        fields: fields.iter().cloned().collect(),
        trash: None,
    }
}

/// As if each value was written after the ones before it.
pub fn history(writes: &[(Stamp, &str)]) -> Field {
    let mut history = History::default();
    for (stamp, value) in writes {
        history.write(*stamp, text(value)).unwrap();
    }
    Field::History(history)
}

/// As if nobody had seen what the others wrote.
pub fn conflict(writes: &[(Stamp, &str)]) -> Field {
    let each = writes.iter().map(|write| history(&[*write]));
    each.reduce(|a, b| a.join(&b)).unwrap()
}

pub fn trashed(mut entry: Entry) -> Entry {
    entry.trash = Some((NOW, entry.included.clone()));
    entry
}

/// The values of a history, newest first, and whether each is in conflict.
pub fn versions(vault: &Vault, id: EntryId, field: HistoryField) -> Vec<(String, bool)> {
    let versions = vault.reveal(id, field).unwrap().into_iter();
    versions
        .map(|version| (version.value.to_string(), version.conflicting))
        .collect()
}
