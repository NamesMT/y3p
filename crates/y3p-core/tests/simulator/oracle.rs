//! What must be true, kept outside the core: which edits every vault has really seen, and
//! what came to every place. An edit has a number here, so it stays the same one when two
//! copies of a device use the same stamp, or when a stamp gets a new device id.
//!
//! The checks that run on the way are here. Those at the end of a run are in `end`.

use std::collections::{BTreeMap, BTreeSet};
use std::rc::Rc;

use y3p_core::cbor::Value;
use y3p_core::{
    ClockReport, DeviceId, Difference, Entry, EntryId, Field, FieldName, Here, HistoryField,
    ItemKey, Notes, Pairing, Pick, Report, Saved, Seen, Shared, Slot, Slots, Stamp, content_digest,
    read_header,
};

use crate::client::View;
use crate::locks::{Keys, LOCKED, Seal};
use crate::user::{CODES, FIELDS, PASSKEY};
use crate::world::{DAY, Disk, tag};

pub type Snapshot = (Shared, Slots, Notes);

/// The start of a fingerprint.
pub type Tag = [u8; 8];

/// What a vault has seen. It is not in the core, so a mistake there does not change it.
#[derive(Clone, Default)]
pub struct Knowledge {
    /// The numbers of edits. One that a merge hid without anybody having seen it is not
    /// here.
    pub edits: BTreeSet<usize>,
    /// The stamps with which edits came into it, also those that are gone since. When this
    /// device takes a new id, its own edits have only that: another copy can have used the old
    /// stamp for something else.
    stamps: BTreeSet<(usize, Stamp)>,
    /// The numbers of what put entries in the trash, erased them or cleared versions.
    pub removals: BTreeSet<usize>,
    /// Every version that came into it sealed, also what is gone since.
    pub seals: BTreeSet<Seal>,
    /// All files whose contents are in it.
    pub files: BTreeSet<Tag>,
    /// Those of them that its notes have to remember.
    remembered: BTreeSet<Tag>,
}

/// What an edit wrote to.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Spot {
    /// A field of an entry, by its first id, and the key of an item.
    Field(EntryId, u64, Option<ItemKey>),
    /// An edit without a value: restoring or keeping an entry, clearing a history.
    Entry(EntryId),
    Setting(u64),
    DeviceName(DeviceId),
    PasswordSlot,
    RecoverySlot,
}

impl File {
    /// What is in it, with its locks.
    pub fn raw(&self) -> Rc<Shared> {
        Rc::clone(&self.raw)
    }

    pub fn digest(&self) -> [u8; 32] {
        self.digest
    }
}

impl Spot {
    pub fn entry(&self) -> Option<EntryId> {
        match self {
            Self::Field(entry, ..) | Self::Entry(entry) => Some(*entry),
            _ => None,
        }
    }

    pub fn is_history(&self) -> bool {
        matches!(self, Self::Field(_, 5..=8 | PASSKEY | CODES, _))
    }
}

pub struct Edit {
    pub spot: Spot,
    /// The one it was made with.
    pub stamp: Stamp,
    pub value: Value,
    /// The edits that its author had seen.
    pub saw: BTreeSet<usize>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum How {
    Trashed,
    Erased,
    /// A version that was replaced: by hand, or because there were too many.
    Cleared,
}

pub struct Removal {
    pub how: How,
    pub entry: EntryId,
    /// The edits that the user had seen in it.
    pub saw: BTreeSet<usize>,
    /// Its included list then.
    included: Seen,
    /// The removals before it that this vault knew, in all entries.
    pub knew: BTreeSet<usize>,
}

/// A device id that took the place of another one, with the edits that were in the vault.
pub struct Rename {
    pub old: DeviceId,
    pub new: DeviceId,
    pub knew: BTreeSet<usize>,
    /// The removals that were in it. Their lists have the new id too.
    pub removals: BTreeSet<usize>,
    /// After a split, those that have the old id still.
    pub kept: BTreeSet<usize>,
    /// The files with the old id that this device knew when it split.
    pub others: BTreeSet<Tag>,
    /// The last tick that surely counts as known to others. Only later edits can have the
    /// new id.
    pub common: u64,
    /// The entries that had a later tick of the old id in their included
    /// list. Only in these, the split leaves the old id with `common`.
    split: BTreeSet<EntryId>,
}

/// A file that was sealed.
pub struct File {
    pub place: DeviceId,
    pub sequence: u64,
    pub knows: Knowledge,
    /// The saved file that it replaces.
    before: Option<Tag>,
    pub notes: Notes,
    /// With every sealed value open.
    pub shared: Rc<Shared>,
    raw: Rc<Shared>,
    digest: [u8; 32],
    pub was_stored: bool,
    /// What was in storage when the client looked, before it uploaded this file.
    looked_at: BTreeSet<Tag>,
    exported: bool,
    /// Whose uploads or exports it was: see `Device::identity`.
    left: BTreeSet<u64>,
    /// Copied without the library knowing.
    pub by_hand: bool,
}

/// A round that was finished or stopped.
pub struct Merged<'a> {
    /// See `Device::identity`.
    pub identity: u64,
    pub view: &'a View,
    pub reports: &'a BTreeSet<Report>,
    /// The device id before and after it.
    pub was: DeviceId,
    pub now: DeviceId,
    pub was_removed: bool,
    pub saved: (&'a Saved, DeviceId),
    /// The entries that the user wants to keep.
    pub keep: &'a BTreeSet<EntryId>,
    /// The removed devices whose late files the user wants.
    pub merge_removed: &'a BTreeSet<DeviceId>,
    pub before: &'a Snapshot,
    pub after: &'a Snapshot,
    pub is_complete: bool,
}

pub struct Oracle {
    /// Opens what is sealed in this vault.
    pub keys: Rc<Keys>,
    /// Every version that was ever sealed on some device.
    pub seals: BTreeSet<Seal>,
    /// Edits that somebody with the vault key wrote by hand, against all rules.
    pub forged: BTreeSet<usize>,
    pub edits: Vec<Edit>,
    pub removals: Vec<Removal>,
    pub renames: Vec<Rename>,
    pub files: BTreeMap<Tag, File>,
    /// Everything that was on a disk, and is not only on one that is lost.
    pub kept: Knowledge,
    pub removed_devices: BTreeSet<DeviceId>,
    /// Files that others in storage took the place of without having what is in them. Their
    /// clients could not see that: they had looked at storage before, or storage had lost or
    /// damaged the file.
    pub overwritten: BTreeSet<Tag>,
    /// Device ids that two devices had.
    pub copied: BTreeSet<DeviceId>,
    /// How often they were copied.
    pub copies: BTreeMap<DeviceId, u32>,
    /// The last saved files of devices that never come back, and the old ones of removed
    /// devices.
    pub lost_disks: BTreeSet<Tag>,
    pub restored_backups: BTreeSet<Tag>,
    /// Files with a notice.
    pub notices: BTreeSet<Tag>,
    /// Edits that brought a value back, with the stamp that it has in the other copy.
    brought: Vec<(usize, Stamp)>,
    /// The kit id and the code of each recovery slot.
    pub kits: Vec<(Vec<u8>, String, Option<[u8; 16]>)>,
    pub passwords: Vec<String>,
    names: Vec<DeviceId>,
    entries: Vec<EntryId>,
    counts: BTreeMap<&'static str, u32>,
}

/// More than one change ever takes.
const MOST_TICKS: usize = 1000;

/// How many replaced versions a history keeps when a new one is written.
const MOST_REPLACED: usize = 10;

/// Every value in the shared contents and slots, with its stamp.
pub fn values(shared: &Shared, slots: &Slots) -> Vec<(Spot, Stamp, Value)> {
    let mut all = vec![];
    for (id, entry) in &shared.entries {
        for (field, stamp, key, value) in entry_values(entry) {
            all.push((Spot::Field(*id, field, key), stamp, value));
        }
    }
    if let Some(Field::Single(stamp, value)) = shared.settings.get(&1) {
        all.push((Spot::Setting(1), *stamp, value.clone()));
    }
    for (id, record) in &shared.devices {
        if let Some(Field::Single(stamp, value)) = record.get(&1) {
            let id = DeviceId(id[..].try_into().unwrap());
            all.push((Spot::DeviceName(id), *stamp, value.clone()));
        }
    }
    let slots = [
        (Spot::PasswordSlot, slots.password()),
        (Spot::RecoverySlot, slots.recovery()),
    ];
    for (spot, slot) in slots {
        let slot = slot.unwrap();
        all.push((spot, slot.stamp, Value::Bytes(slot.contents.clone())));
    }
    all
}

/// The values of an entry, with their field and item.
pub fn entry_values(entry: &Entry) -> Vec<(u64, Stamp, Option<ItemKey>, Value)> {
    let mut all = vec![];
    for (number, field) in &entry.fields {
        match field {
            Field::Single(stamp, value) => all.push((*number, *stamp, None, value.clone())),
            Field::History(_) => {
                let versions = versions(field).into_iter();
                all.extend(versions.map(|(stamp, value)| (*number, stamp, None, value)));
            }
            Field::Items(items) => {
                for (key, (stamp, value)) in items {
                    all.push((*number, *stamp, Some(key.clone()), value.clone()));
                }
            }
            Field::Mark(_) => panic!("an entry has no marks"),
        }
    }
    all
}

/// The versions in a history, by ascending stamp, read from its encoding.
pub fn versions(field: &Field) -> Vec<(Stamp, Value)> {
    let versions = seen_versions(field).into_iter();
    versions.map(|(stamp, value, _)| (stamp, value)).collect()
}

/// Where a vault has an entry, for messages.
pub fn place(vault: &Shared, id: &EntryId) -> &'static str {
    match vault.entries.get(id) {
        Some(entry) if entry.in_trash() => "in the trash",
        Some(_) => "visible",
        None if vault.erased.contains_key(id) => "erased",
        None => "missing",
    }
}

/// Those that no other version has seen, by the definition in section 3 of merging.
pub fn unreplaced(field: &Field) -> Vec<(Stamp, Value)> {
    let all = seen_versions(field);
    let is_replaced = |stamp: &Stamp| {
        let mut others = all.iter().filter(|(other, ..)| other != stamp);
        others.any(|(_, _, seen)| {
            let mut seen = seen.iter();
            seen.any(|last| last.device == stamp.device && last.tick >= stamp.tick)
        })
    };
    let versions = all.iter().filter(|(stamp, ..)| !is_replaced(stamp));
    versions
        .map(|(stamp, value, _)| (*stamp, value.clone()))
        .collect()
}

/// Each version with its seen list.
fn seen_versions(field: &Field) -> Vec<(Stamp, Value, Vec<Stamp>)> {
    let mut parts = field.to_value().into_array().unwrap();
    let versions = parts.pop().unwrap().into_array().unwrap();
    let version = |version: Value| match &version.into_array().unwrap()[..] {
        [Value::Array(stamp), value, Value::Array(seen)] => {
            let seen = seen.iter().map(|last| match last {
                Value::Array(last) => stamp_in(last),
                _ => panic!("not a list"),
            });
            (stamp_in(stamp), value.clone(), seen.collect())
        }
        _ => panic!("not a version"),
    };
    versions.into_iter().map(version).collect()
}

fn stamp_in(parts: &[Value]) -> Stamp {
    match parts {
        // In a list, the device comes first.
        [Value::Uint(tick), Value::Bytes(device)] | [Value::Bytes(device), Value::Uint(tick)] => {
            Stamp {
                tick: *tick,
                device: DeviceId(device[..].try_into().unwrap()),
            }
        }
        _ => panic!("not a stamp"),
    }
}

/// The values of an entry that are in use and not empty, by field and item.
fn values_now(entry: &Entry) -> BTreeMap<(u64, Option<ItemKey>), Value> {
    let values = entry_values(entry).into_iter();
    // Of a history, the last one counts.
    let mut now: BTreeMap<_, _> = values
        .map(|(field, _, key, value)| ((field, key), value))
        .collect();
    // The lock is no value that people compare.
    now.retain(|(field, _), _| *field != LOCKED);
    now.retain(|_, value| *value != Value::Null && *value != Value::Text(String::new()));
    now
}

/// What bringing back writes to a history, by section 12 of merging: each value, and the
/// version of the copy that it is from. `had` is the history here before that.
fn brought_versions(
    history: &Field,
    had: Option<&Field>,
    field: HistoryField,
    pick: &Pick,
    difference: &Difference,
) -> Vec<(Option<Stamp>, Value)> {
    let all = versions(history);
    let is_here = matches!(difference.here, Here::Live | Here::InTrash);
    let newest = all.last().map(|(stamp, _)| *stamp);
    if !is_here {
        let shown = unreplaced(history);
        let mut kept = all;
        kept.sort_by_key(|version| {
            (
                Some(version.0) == newest,
                shown.contains(version),
                version.0,
            )
        });
        let mut kept = kept.split_off(kept.len().saturating_sub(MOST_REPLACED + 1));
        kept.sort_by_key(|(stamp, _)| *stamp);
        let kept = kept.into_iter();
        return kept.map(|(stamp, value)| (Some(stamp), value)).collect();
    }
    let listed = difference.fields.iter();
    let listed = listed.map(|listed| (&listed.field, listed.version));
    let picked = pick.fields.iter().flatten();
    let picked = picked.map(|(field, version)| (field, *version));
    let chosen: BTreeSet<Stamp> = if pick.fields.is_some() {
        let picked = picked.filter(|(name, _)| **name == FieldName::Secret(field));
        picked.filter_map(|(_, version)| version).collect()
    } else {
        let listed = listed.filter(|(name, _)| **name == FieldName::Secret(field));
        listed.filter_map(|(_, version)| version).collect()
    };
    let is_filled = |(_, value): &&(Stamp, Value)| *value != Value::Text(String::new());
    let mut written: Vec<_> = all
        .iter()
        .filter(|(stamp, _)| chosen.contains(stamp))
        .collect();
    // The whole entry ends with what is current in the copy, or here if that is empty. If both
    // are, it ends empty.
    let mut last = None;
    if pick.fields.is_none() && !written.is_empty() {
        let ours = had.and_then(|had| versions(had).pop());
        let ours = ours.filter(|ours| is_filled(&ours));
        match all.last() {
            Some(theirs) if is_filled(&theirs) || ours.is_none() => {
                if !chosen.contains(&theirs.0) {
                    written.push(theirs);
                }
            }
            _ => last = ours,
        }
    }
    let written = written.into_iter().cloned();
    let written = written.map(|(stamp, value)| (Some(stamp), value));
    written
        .chain(last.map(|(_, value)| (None, value)))
        .collect()
}

/// The sequence and date of the mark with which `shared` removes a device.
fn mark(shared: &Shared, device: DeviceId) -> Option<(u64, u64)> {
    match shared.devices.get(&device.0[..])?.get(&4)? {
        Field::Mark(Value::Array(parts)) => match parts[..] {
            [Value::Uint(sequence), _, Value::Uint(date)] => Some((sequence, date)),
            _ => panic!("not a removal mark"),
        },
        _ => panic!("not a removal mark"),
    }
}

/// Whether notes have a record of this file, or of a later one that lists it. After a round
/// they do, unless the file was dropped because its device was removed.
fn is_in_notes(notes: &Notes, device: DeviceId, file: Tag) -> bool {
    let known = notes.known.get(&device).into_iter().flatten();
    known.into_iter().any(|known| {
        let mut recent = known.recent.iter();
        known.short_fingerprint == file || recent.any(|upload| upload.short_fingerprint == file)
    })
}

/// The first two rules in section 2 of merging: the clock is not that of storage, or it
/// jumped. The third one needs the dates of others: only unit tests check that.
pub fn looks_wrong(report: ClockReport, now: u64) -> bool {
    let from_storage = report.storage_ms.map_or(0, |storage| storage.abs_diff(now));
    from_storage.max(report.jumped_ms) > DAY
}

fn check(is_right: bool, problem: impl FnOnce() -> String) -> Result<(), String> {
    if is_right { Ok(()) } else { Err(problem()) }
}

impl Oracle {
    /// The first saved vault is there already.
    pub fn new(saved: &Saved, place: DeviceId, keys: Keys) -> Self {
        let file = tag(&saved.file);
        let header = read_header(&saved.file).unwrap();
        let mut oracle = Self {
            keys: Rc::new(keys),
            seals: BTreeSet::new(),
            forged: BTreeSet::new(),
            edits: vec![],
            removals: vec![],
            renames: vec![],
            files: BTreeMap::new(),
            kept: Knowledge::default(),
            removed_devices: BTreeSet::new(),
            overwritten: BTreeSet::new(),
            copied: BTreeSet::new(),
            copies: BTreeMap::new(),
            lost_disks: BTreeSet::new(),
            restored_backups: BTreeSet::new(),
            notices: BTreeSet::new(),
            brought: vec![],
            kits: vec![],
            passwords: vec![crate::world::PASSWORD.to_owned()],
            names: vec![],
            entries: vec![],
            counts: BTreeMap::new(),
        };
        let knows = Knowledge {
            files: [file].into(),
            ..Knowledge::default()
        };
        oracle.files.insert(
            file,
            File {
                place,
                sequence: header.sequence,
                knows,
                before: None,
                notes: Notes::default(),
                shared: Rc::default(),
                raw: Rc::default(),
                digest: [0; 32],
                was_stored: false,
                looked_at: BTreeSet::new(),
                exported: false,
                left: BTreeSet::new(),
                by_hand: false,
            },
        );
        oracle
    }

    pub fn count(&mut self, what: &'static str) {
        *self.counts.entry(what).or_default() += 1;
    }

    pub fn counts(&self) -> &BTreeMap<&'static str, u32> {
        &self.counts
    }

    /// Short names for device ids, in the order in which they come up.
    pub fn name(&mut self, device: DeviceId) -> String {
        let found = self.names.iter().position(|name| *name == device);
        let number = found.unwrap_or_else(|| {
            self.names.push(device);
            self.names.len() - 1
        });
        format!("id {}", number + 1)
    }

    /// A text for the list of steps, with these names for the ids in it.
    pub fn with_names(&self, text: &str) -> String {
        let names = (1..).zip(&self.names);
        names.fold(text.to_owned(), |text, (number, device)| {
            text.replace(&format!("{device:?}"), &format!("id {number}"))
        })
    }

    fn short(&self, device: DeviceId) -> String {
        let found = self.names.iter().position(|name| *name == device);
        found.map_or("a device".to_owned(), |at| format!("id {}", at + 1))
    }

    pub fn file(&self, file: &[u8]) -> &File {
        &self.files[&tag(file)]
    }

    pub fn has_removals(&self) -> bool {
        !self.removed_devices.is_empty()
    }

    // Edits.

    /// The user changed something in the vault of `device`. `now` is the clock of the device,
    /// and the last time is that of storage at the last check of the clock, if it was known.
    pub fn changed(
        &mut self,
        knows: &mut Knowledge,
        device: DeviceId,
        before: &Snapshot,
        after: &Snapshot,
        (now, storage_ms): (u64, Option<u64>),
    ) -> Result<(), String> {
        let last = before.2.last_tick;
        let saw = knows.edits.clone();
        let mut new = values(&after.0, &after.1);
        new.retain(|(_, stamp, _)| stamp.device == device && stamp.tick > last);
        let newest = Stamp {
            tick: after.2.last_tick,
            device,
        };
        for (id, entry) in &after.0.entries {
            let spot = Spot::Entry(*id);
            let has_value = new.iter().any(|(new, ..)| new.entry() == spot.entry());
            // Bringing back can restore several entries, one after the other.
            let stamps = (last + 1..=newest.tick).rev().take(MOST_TICKS);
            let mut stamps = stamps.map(|tick| Stamp { tick, ..newest });
            let stamp = stamps.find(|stamp| entry.included.covers(stamp));
            if let Some(stamp) = stamp.filter(|_| !has_value) {
                new.push((spot, stamp, Value::Null));
            }
        }

        for (id, entry) in &before.0.entries {
            if let Some(after) = after.0.entries.get(id) {
                self.clears(knows, *id, entry, after)?;
            }
        }
        let mut is_early = false;
        for (id, entry) in &before.0.entries {
            let how = match after.0.entries.get(id) {
                None => How::Erased,
                Some(after) if after.in_trash() && !entry.in_trash() => {
                    // It is never before the clock, and a slow clock does not make it earlier
                    // than what this vault knows.
                    let known = knows.files.iter();
                    let known = known.map(|file| self.files[file].notes.latest_date);
                    let date = after.trash.as_ref().map(|(date, _)| *date);
                    is_early |= known.chain(storage_ms).chain([now]).max() > date;
                    How::Trashed
                }
                Some(_) => continue,
            };
            let seen = knows.edits.iter().copied();
            let saw = seen.filter(|edit| self.has(knows, *id, entry, *edit));
            let saw = saw.collect();
            self.removes_from(knows, how, (*id, entry), saw);
        }
        for (spot, stamp, value) in new {
            knows.edits.insert(self.edits.len());
            knows.stamps.insert((self.edits.len(), stamp));
            let saw = saw.clone();
            self.edits.push(Edit {
                spot,
                stamp,
                value,
                saw,
            });
        }
        check(!is_early, || {
            "the trash date is before the clock or a date that the vault knows".to_owned()
        })
    }

    fn removes_from(
        &mut self,
        knows: &mut Knowledge,
        how: How,
        (entry, before): (EntryId, &Entry),
        saw: BTreeSet<usize>,
    ) {
        let knew = knows.removals.clone();
        knows.removals.insert(self.removals.len());
        self.removals.push(Removal {
            how,
            entry,
            saw,
            included: before.included.clone(),
            knew,
        });
    }

    /// Versions that are in a history before an edit, but not after it. Only these may go:
    /// what was replaced before, if the user clears the history, and the oldest versions
    /// if there are more than 10 beside the last one that the user writes.
    fn clears(
        &mut self,
        knows: &mut Knowledge,
        id: EntryId,
        before: &Entry,
        after: &Entry,
    ) -> Result<(), String> {
        for (field, history) in &before.fields {
            if !matches!(history, Field::History(_)) {
                continue;
            }
            let old = versions(history);
            let left = after.fields.get(field).map(versions).unwrap_or_default();
            let mut gone = old.clone();
            gone.retain(|version| !left.contains(version));
            if gone.is_empty() {
                continue;
            }
            let written = left.iter().filter(|version| !old.contains(version));
            let written = written.count();
            let shown = unreplaced(history);
            let may_go = |version: &(Stamp, Value)| {
                if written > 0 {
                    let too_many = (old.len() + written - 1).saturating_sub(MOST_REPLACED);
                    let is_open = shown.contains(version);
                    !is_open && old[..too_many.min(old.len())].contains(version)
                } else {
                    !shown.contains(version)
                }
            };
            check(gone.iter().all(may_go), || {
                format!("an edit removes versions of field {field} that it must keep")
            })?;
            if written > 0 {
                self.count("oldest version removed");
            }
            let is_it = |number: &usize| {
                let spot = Spot::Field(id, *field, None);
                let mut gone = gone.iter();
                gone.any(|(stamp, value)| self.wrote_in(knows, *number, &spot, stamp, value))
            };
            let saw = knows.edits.iter().copied().filter(is_it).collect();
            self.removes_from(knows, How::Cleared, (id, before), saw);
        }
        Ok(())
    }

    /// All edits from this one on came from another vault in one change. The later versions of
    /// a history replace the earlier ones, and an entry can be in the trash from the start.
    pub fn copied(&mut self, knows: &mut Knowledge, first: usize, after: &Shared) {
        for edit in first..self.edits.len() {
            let is_same = |other: &usize| self.edits[*other].spot == self.edits[edit].spot;
            let before: Vec<_> = (first..edit).filter(is_same).collect();
            self.edits[edit].saw.extend(before);
        }
        for (id, entry) in &after.entries {
            if entry.in_trash() {
                self.count("entry copied into the trash");
                let entry_id = Some(*id);
                let new = first..self.edits.len();
                let saw = new.filter(|edit| self.edits[*edit].spot.entry() == entry_id);
                let saw = saw.collect();
                self.removes_from(knows, How::Trashed, (*id, entry), saw);
            }
        }
    }

    /// Whether some edit that was saved wrote this secret.
    pub fn was_written(&self, first: EntryId, field: u64, value: &Value) -> bool {
        let spot = Spot::Field(first, field, None);
        let mut edits = self.kept.edits.iter().map(|edit| &self.edits[*edit]);
        edits.any(|edit| edit.spot == spot && edit.value == *value)
    }

    // Another copy of the vault.

    /// Whether a value of a copied device was brought back whose author had not seen this
    /// edit, which has the same device id. Its stamp covers both.
    pub fn is_hidden_by_brought_value(&self, number: usize) -> bool {
        let stamps = self.stamps(number);
        self.brought.iter().any(|(brought, from)| {
            let edit = &self.edits[*brought];
            let mut stamps = stamps.iter();
            edit.spot == self.edits[number].spot
                && !edit.saw.contains(&number)
                && self.copied.contains(&from.device)
                && stamps.any(|at| at.device == from.device && at.tick <= from.tick)
        })
    }

    /// Whether one of these edits brought back this one, which another copy of its own device
    /// had made. The device then took a new id, and with it all in its lists that has the old
    /// one, so it does not name this edit any more.
    pub fn is_unknown_after_split(&self, brought: &BTreeSet<usize>, number: usize) -> bool {
        let stamps = self.stamps(number);
        self.brought.iter().any(|(edit, from)| {
            let mut renames = self.renames.iter();
            brought.contains(edit)
                && stamps.iter().any(|stamp| stamp.device == from.device)
                && renames.any(|to| to.old == from.device && to.knew.contains(edit))
        })
    }

    /// The comparison lists every entry of the copy that is not the same here, with every
    /// secret that this vault does not have. Of an entry in the trash of the copy that is here,
    /// it lists only such secrets.
    pub fn compared(
        &self,
        here: &Shared,
        there: &Shared,
        found: &[Difference],
    ) -> Result<(), String> {
        for (id, theirs) in &there.entries {
            let listed = found.iter().find(|found| found.id == *id);
            let missing = |what: &str| {
                let (here, there) = (place(here, id), place(there, id));
                format!(
                    "the comparison of {id:?} does not say {what} (here: {here}, there: {there})"
                )
            };
            let is_right = listed.is_none_or(|found| {
                found.here
                    == match here.entries.get(id) {
                        Some(entry) if entry.in_trash() => Here::InTrash,
                        Some(_) => Here::Live,
                        None if here.erased.contains_key(id) => Here::Erased,
                        None => Here::Missing,
                    }
            });
            check(is_right, || missing("where it is"))?;
            let Some(ours) = here.entries.get(id) else {
                check(listed.is_some(), || missing("that it is only there"))?;
                continue;
            };
            let (current, now) = (values_now(theirs), values_now(ours));
            let is_same = current
                .iter()
                .all(|(spot, value)| now.get(spot) == Some(value));
            let is_same = is_same && !ours.in_trash() || theirs.in_trash();
            check(listed.is_some() || is_same, || missing("that it differs"))?;
            for (field, number, _) in FIELDS {
                let Some(history) = theirs.fields.get(&number) else {
                    continue;
                };
                let held = ours.fields.get(&number).map(versions).unwrap_or_default();
                let is_held = |value: &Value| held.iter().any(|(_, held)| held == value);
                let newest = versions(history).pop();
                let mut open = unreplaced(history);
                open.retain(|(_, value)| !is_held(value));
                let is_current =
                    now.get(&(number, None)) == newest.as_ref().map(|(_, value)| value);
                open.extend(newest.filter(|_| !is_current));
                open.retain(|(_, value)| *value != Value::Text(String::new()));
                let fields = listed.into_iter().flat_map(|found| &found.fields);
                let shown = fields.filter(|shown| shown.field == FieldName::Secret(field));
                if theirs.in_trash() && open.iter().all(|(_, value)| is_held(value)) {
                    check(shown.count() == 0, || missing("only what would be lost"))?;
                    continue;
                }
                for (stamp, value) in open {
                    let mut shown = shown.clone().filter_map(|shown| shown.version);
                    // The same value can be there twice.
                    let is_shown = shown.any(|shown| {
                        let versions = versions(history);
                        shown == stamp || versions.contains(&(shown, value.clone()))
                    });
                    check(is_shown, || missing("which secrets are only in the copy"))?;
                }
            }
            if let Some(found) = listed.filter(|_| theirs.in_trash()) {
                let mut fields = found.fields.iter();
                let is_secret = fields.all(|shown| matches!(shown.field, FieldName::Secret(_)));
                check(is_secret && !found.fields.is_empty(), || {
                    missing("only what would be lost")
                })?;
            }
        }
        Ok(())
    }

    /// After bringing back these differences: the edits from `first` on have seen the versions
    /// of the copy that they are from, and what is here is what the user picked. All other
    /// entries are as they were.
    pub fn brought_back(
        &mut self,
        (there, knows): (&Shared, Option<&Knowledge>),
        first: usize,
        (before, after): (&Shared, &Shared),
        picked: &[(Pick, Difference)],
    ) -> Result<(), String> {
        let different: BTreeSet<_> = picked.iter().map(|(pick, _)| pick.id).collect();
        for id in before.entries.keys().chain(after.entries.keys()) {
            let is_same = before.entries.get(id) == after.entries.get(id);
            check(different.contains(id) || is_same, || {
                format!("{id:?} was not picked, but is changed")
            })?;
        }
        for (pick, difference) in picked {
            let id = &pick.id;
            let theirs = &there.entries[&pick.id];
            self.count(if pick.fields.is_none() {
                "whole entry brought back"
            } else {
                "value brought back"
            });
            if matches!(difference.here, Here::Erased | Here::Missing) {
                self.count("erased or missing entry brought back");
            }
            let ours = after.entries.get(id).filter(|entry| !entry.in_trash());
            let Some(ours) = ours else {
                return Err(format!("{id:?} was brought back, but is not visible"));
            };
            let is_here = matches!(difference.here, Here::Live | Here::InTrash);
            let is_only_secrets = theirs.in_trash() && is_here;
            if is_only_secrets {
                self.count("secret from the trash of a copy brought back");
            }
            if pick.fields.is_none() {
                let now = values_now(ours);
                let mut theirs = values_now(theirs);
                if is_only_secrets {
                    theirs.retain(|(number, _), _| {
                        let mut fields = FIELDS.iter().filter(|(_, other, _)| other == number);
                        fields.any(|(field, ..)| {
                            let mut listed = difference.fields.iter();
                            listed.any(|listed| listed.field == FieldName::Secret(*field))
                        })
                    });
                }
                let is_here = theirs
                    .iter()
                    .all(|(spot, value)| now.get(spot) == Some(value));
                check(is_here, || {
                    format!("{id:?} does not have what it has in the copy")
                })?;
            }
            for (field, number, _) in FIELDS {
                let spot = Spot::Field(*id, number, None);
                let new = first..self.edits.len();
                let new: Vec<_> = new.filter(|edit| self.edits[*edit].spot == spot).collect();
                let Some(history) = theirs.fields.get(&number).filter(|_| !new.is_empty()) else {
                    continue;
                };
                let had = before
                    .entries
                    .get(id)
                    .and_then(|entry| entry.fields.get(&number));
                let held = ours.fields.get(&number).map(versions).unwrap_or_default();
                let is_in_it = |edit: &usize| {
                    let mut held = held.iter();
                    held.any(|(stamp, _)| *stamp == self.edits[*edit].stamp)
                };
                let new: Vec<_> = new.into_iter().filter(is_in_it).collect();
                let from = brought_versions(history, had, field, pick, difference);
                check(from.len() == new.len(), || {
                    format!(
                        "{} versions of {field:?} are written, not {}",
                        new.len(),
                        from.len()
                    )
                })?;
                let mut written = vec![];
                for (edit, (stamp, value)) in new.into_iter().zip(from) {
                    check(self.edits[edit].value == value, || {
                        format!("{} is not the value of the copy", self.describe(edit))
                    })?;
                    // Each one replaces those before it.
                    self.edits[edit].saw.extend(&written);
                    written.push(edit);
                    let Some(stamp) = stamp else {
                        continue;
                    };
                    let mut others = versions(history);
                    others.pop();
                    others.retain(|version| unreplaced(history).contains(version));
                    if others.iter().any(|(other, _)| *other == stamp) {
                        self.count("losing value of a conflict brought back");
                    }
                    // The stamps of another vault mean nothing here.
                    let Some(knows) = knows else {
                        continue;
                    };
                    self.brought.push((edit, stamp));
                    // The stamp stands for this version and all of its device before it: what
                    // the copy has of these, and what their authors had seen.
                    let mut held = versions(history);
                    held.retain(|(at, _)| at.device == stamp.device && at.tick <= stamp.tick);
                    let is_held = |number: &usize| {
                        let mut held = held.iter();
                        held.any(|(at, value)| self.wrote_in(knows, *number, &spot, at, value))
                    };
                    let held: Vec<_> = knows.edits.iter().copied().filter(is_held).collect();
                    let before = held.iter().flat_map(|edit| &self.edits[*edit].saw);
                    let before = before.copied().filter(|number| {
                        let mut stamps = self.stamps_in(knows, *number);
                        self.edits[*number].spot == spot
                            && stamps.any(|at| at.device == stamp.device && at.tick <= stamp.tick)
                    });
                    let seen: Vec<_> = before.chain(held.iter().copied()).collect();
                    self.edits[edit].saw.extend(seen);
                }
            }
        }
        Ok(())
    }

    /// The stamps that an edit can have: its own, and with the new ids of devices that had
    /// it in their vault when they got them. What others surely had keeps its stamp.
    pub fn stamps(&self, number: usize) -> Vec<Stamp> {
        let edit = &self.edits[number];
        let mut stamps = vec![edit.stamp];
        for rename in &self.renames {
            let had_old_id = stamps.iter().any(|stamp| stamp.device == rename.old);
            if had_old_id && rename.knew.contains(&number) && edit.stamp.tick > rename.common {
                let device = rename.new;
                stamps.push(Stamp {
                    device,
                    ..edit.stamp
                });
            }
        }
        stamps
    }

    /// Those with which it came into this vault.
    fn stamps_in(&self, knows: &Knowledge, number: usize) -> impl Iterator<Item = Stamp> {
        let stamps = self.stamps(number).into_iter();
        stamps.filter(move |stamp| knows.stamps.contains(&(number, *stamp)))
    }

    /// Whether a vault that is left at the end got this edit with another device id than `old`.
    /// That a file with it was stored or restored is not enough: storage can lose the file before
    /// anybody reads it, and the restored device can be lost before it syncs.
    pub fn has_come_with_new_id(&self, number: usize, old: DeviceId) -> bool {
        let mut stamps = self.stamps(number);
        stamps.retain(|stamp| stamp.device != old);
        let mut stamps = stamps.into_iter();
        stamps.any(|stamp| self.kept.stamps.contains(&(number, stamp)))
    }

    /// Whether others can have an edit with another device id: it got a new one, and a file
    /// with the old id had left the device. Or two devices had that id, and both gave the
    /// edit a new one.
    pub fn has_two_ids(&self, number: usize) -> bool {
        let stamps = self.stamps(number);
        let has = |device: DeviceId| stamps.iter().any(|stamp| stamp.device == device);
        let renames = self.renames.iter().filter(|rename| has(rename.new));
        let old: Vec<_> = renames.map(|rename| rename.old).collect();
        let different: BTreeSet<_> = old.iter().collect();
        let mut files = self.files.values();
        different.len() < old.len()
            || files.any(|file| {
                let has_left = file.was_stored || file.exported || file.by_hand;
                let old = Stamp {
                    device: file.place,
                    ..self.edits[number].stamp
                };
                has_left
                    && different.contains(&file.place)
                    && file.knows.stamps.contains(&(number, old))
            })
    }

    /// The same, and this entry has it with an id that the list of a removal can lack. The
    /// lists in a vault get the new id too, so it is not one that came after the removal.
    pub fn is_unknown_to(&self, removal: usize, entry: &Entry, number: usize) -> bool {
        let is_in_list = |stamp: &Stamp| {
            let mut renames = self.renames.iter();
            renames.any(|to| to.new == stamp.device && to.removals.contains(&removal))
        };
        let stamps = self.stamps(number).into_iter();
        let mut there = stamps.filter(|stamp| entry.included.covers(stamp));
        there.any(|stamp| !is_in_list(&stamp)) && self.has_two_ids(number)
    }

    /// Whether this entry is only visible because of what a split left in its included list:
    /// the old id with the last tick that both copies had in common, also if nobody had edited
    /// the entry with that id. Whoever removed it had seen all edits, but did not have that. A
    /// split does this only to entries that had a later tick of the old id.
    pub fn is_only_unknown_by_split(&self, removal: usize, entry: &Entry) -> bool {
        let mut known = self.removals[removal].included.clone();
        let first = self.removals[removal].entry;
        let renames = self.renames.iter();
        let left = renames.filter(|rename| rename.common > 0 && rename.split.contains(&first));
        let left = left.map(|rename| Stamp {
            tick: rename.common,
            device: rename.old,
        });
        let left = left.filter(|stamp| entry.included.covers(stamp) && !known.covers(stamp));
        let left: Vec<_> = left.collect();
        left.iter().for_each(|stamp| known.add(stamp));
        !left.is_empty() && known.includes(&entry.included)
    }

    /// Whether this value in a vault is that edit.
    pub fn wrote(&self, number: usize, spot: &Spot, stamp: &Stamp, value: &Value) -> bool {
        let edit = &self.edits[number];
        edit.spot == *spot && edit.value == *value && self.stamps(number).contains(stamp)
    }

    /// The same in a vault that knows this. Another copy can have written the same text with
    /// the same tick.
    fn wrote_in(
        &self,
        knows: &Knowledge,
        number: usize,
        spot: &Spot,
        stamp: &Stamp,
        value: &Value,
    ) -> bool {
        knows.stamps.contains(&(number, *stamp)) && self.wrote(number, spot, stamp, value)
    }

    /// Whether an edit is in this entry of a vault that knows this, as far as its included
    /// list can say. That also covers what another copy of the same device wrote with these
    /// ticks, but only if the vault has it with the same device id.
    pub fn has(&self, knows: &Knowledge, id: EntryId, entry: &Entry, number: usize) -> bool {
        let mut stamps = self.stamps_in(knows, number);
        self.edits[number].spot.entry() == Some(id)
            && stamps.any(|stamp| entry.included.covers(&stamp))
    }

    /// Whether an edit is still somewhere in the contents: a version by its value, all
    /// others by the included list, with any stamp that they can have. What is not held counts
    /// as hidden, and nobody misses it, so this must not say it too soon.
    pub fn is_held(&self, shared: &Shared, number: usize) -> bool {
        let edit = &self.edits[number];
        let Some(id) = edit.spot.entry() else {
            return true;
        };
        let entry = shared.entries.get(&id);
        entry.is_some_and(|entry| match &edit.spot {
            Spot::Field(_, field, None) if edit.spot.is_history() => {
                let field = entry.fields.get(field);
                let versions = field.map(versions).unwrap_or_default();
                let mut versions = versions.iter();
                versions.any(|(stamp, value)| self.wrote(number, &edit.spot, stamp, value))
            }
            _ => {
                let stamps = self.stamps(number);
                stamps.iter().any(|stamp| entry.included.covers(stamp))
            }
        })
    }

    /// Whether somebody who had seen the edit cleared it, or erased the entry.
    pub fn is_gone_on_purpose(&self, removals: &BTreeSet<usize>, number: usize) -> bool {
        let mut removals = removals.iter().map(|removal| &self.removals[*removal]);
        removals.any(|removal| removal.how != How::Trashed && removal.saw.contains(&number))
    }

    // Files.

    pub fn sealed(
        &mut self,
        saved: &Saved,
        before: Option<&Saved>,
        snapshot: &Snapshot,
        knows: &mut Knowledge,
    ) {
        let file = tag(&saved.file);
        let header = read_header(&saved.file).unwrap();
        knows.files.insert(file);
        self.note_seals(knows, &snapshot.0);
        self.files.insert(
            file,
            File {
                place: header.device,
                sequence: header.sequence,
                knows: knows.clone(),
                before: before.map(|before| tag(&before.file)),
                notes: snapshot.2.clone(),
                shared: Rc::new(self.keys.open_all(&snapshot.0)),
                raw: Rc::new(snapshot.0.clone()),
                digest: content_digest(&snapshot.0, &snapshot.1).unwrap(),
                was_stored: false,
                looked_at: BTreeSet::new(),
                exported: false,
                left: BTreeSet::new(),
                by_hand: false,
            },
        );
    }

    /// A saved vault was opened.
    pub fn opened(&self, snapshot: &Snapshot, saved: &Saved) -> Result<(), String> {
        let digest = content_digest(&snapshot.0, &snapshot.1).unwrap();
        let file = self.file(&saved.file);
        check(file.before.is_none() || file.digest == digest, || {
            "a saved vault opens with other contents".to_owned()
        })
    }

    /// A disk has something new.
    pub fn saved(&mut self, old: Option<&Disk>, new: &Disk) -> Result<(), String> {
        let file = &self.files[&tag(&new.saved.file)];
        self.kept.edits.extend(&file.knows.edits);
        self.kept.removals.extend(&file.knows.removals);
        self.kept.seals.extend(&file.knows.seals);
        let Some(old) = old.filter(|old| old.saved.file != new.saved.file) else {
            return Ok(());
        };
        let old_tag = tag(&old.saved.file);
        check(file.knows.files.contains(&old_tag), || {
            "saving overwrites what another tab saved".to_owned()
        })?;
        let expected = if old.place == new.place {
            self.files[&old_tag].sequence + 1
        } else {
            1
        };
        check(file.sequence == expected, || {
            format!("file {} is saved, not {expected}", file.sequence)
        })
    }

    /// The saved file of a device at the end.
    pub fn ends_with(&mut self, file: &[u8]) {
        let stamps = &self.files[&tag(file)].knows.stamps;
        self.kept.stamps.extend(stamps);
    }

    /// From now on, two devices have this id.
    pub fn copies(&mut self, device: DeviceId) {
        self.copied.insert(device);
        *self.copies.entry(device).or_default() += 1;
    }

    /// The user got a copy of this file, and the client has saved that.
    pub fn leaves(&mut self, identity: u64, file: &[u8]) {
        let file = self.files.get_mut(&tag(file)).unwrap();
        file.exported = true;
        file.left.insert(identity);
    }

    /// Before the upload of `file`: `own` is what the client looked at, and `stored` what
    /// it overwrites.
    pub fn uploads(
        &mut self,
        identity: u64,
        own: Option<&[u8]>,
        stored: Option<&[u8]>,
        file: &[u8],
    ) -> Result<(), String> {
        let new = self.files.get_mut(&tag(file)).unwrap();
        new.left.insert(identity);
        new.looked_at.extend(own.map(tag));
        // What is damaged can be overwritten.
        let stored = stored.filter(|stored| self.files.contains_key(&tag(stored)));
        let Some(stored) = stored else {
            return Ok(());
        };
        if own != Some(stored) {
            self.count("two uploads at once");
            return Ok(());
        }
        let knows = &self.file(file).knows;
        check(knows.files.contains(&tag(stored)), || {
            "an upload overwrites a file of a copy that it does not have".to_owned()
        })
    }

    /// A file is in storage now, in place of `before`.
    pub fn arrives(
        &mut self,
        place: DeviceId,
        file: &[u8],
        before: Option<&[u8]>,
    ) -> Result<(), String> {
        let number = tag(file);
        let File {
            knows, looked_at, ..
        } = &self.files[&number];
        let before = before.map(tag);
        let before = before.filter(|before| self.files.contains_key(before));
        let before =
            before.filter(|before| !knows.files.contains(before) && !looked_at.contains(before));
        self.overwritten.extend(before);
        self.files.get_mut(&number).unwrap().was_stored = true;
        let sequence = self.files[&number].sequence;
        let is_same = self
            .stored(place)
            .any(|(other, file)| other != number && file.sequence == sequence);
        check(!is_same || self.copied.contains(&place), || {
            format!("two files with sequence {sequence} of a device that was not copied")
        })
    }

    /// Storage has lost or damaged this file. For everybody who has not read it, that is as
    /// if another one had taken its place.
    pub fn spoiled(&mut self, file: &[u8]) {
        let file = tag(file);
        if self.files.contains_key(&file) {
            self.overwritten.insert(file);
        }
    }

    /// The files of a device that were in storage at some time.
    fn stored(&self, place: DeviceId) -> impl Iterator<Item = (Tag, &File)> {
        let files = self.files.iter();
        let files = files.filter(move |(_, file)| file.was_stored && file.place == place);
        files.map(|(tag, file)| (*tag, file))
    }

    /// The vault says that storage has everything. `stored` is the own file that is there
    /// now, if the vault has really seen that.
    pub fn needs_no_upload(
        &self,
        device: DeviceId,
        snapshot: &Snapshot,
        stored: Option<Option<Tag>>,
    ) -> Result<(), String> {
        let digest = content_digest(&snapshot.0, &snapshot.1).unwrap();
        if let Some(stored) = stored {
            let file = stored.and_then(|stored| self.files.get(&stored));
            return check(file.is_some_and(|file| file.digest == digest), || {
                "the vault needs no upload, but knows that storage does not have it".to_owned()
            });
        }
        check(
            self.stored(device).any(|(_, file)| file.digest == digest),
            || "the vault needs no upload, but storage never had it".to_owned(),
        )
    }

    /// This file, and the saved files before it.
    pub fn line(&self, last: Tag) -> BTreeSet<Tag> {
        let before = |file: &Tag| self.files.get(file)?.before;
        std::iter::successors(Some(last), before).collect()
    }

    // Rounds.

    /// Checks a round, and notes what the vault has seen after it.
    pub fn round(&mut self, round: &Merged<'_>, knows: &mut Knowledge) -> Result<(), String> {
        if round.was_removed {
            let only = [Report::RemovedHere].into();
            return check(*round.reports == only, || {
                "a removed device goes on".to_owned()
            });
        }
        self.reports(round.view, round.reports, Some(round.was))?;
        self.older_files(round)?;
        self.removed_first(round)?;
        self.changes(round)?;
        if !round.is_complete {
            return Ok(());
        }
        if round.now != round.was {
            self.splits(round, knows)?;
        }
        self.merges(knows, Some(round.was), round.now, round.view, round.after);
        self.remembers(knows, round.now, &round.after.2)?;
        self.late_files(round)?;
        self.moved(round)?;
        self.keeps(round, knows)
    }

    /// Another password or kit, and entries that came back, are reported by a complete round
    /// and by no other one.
    fn changes(&self, round: &Merged<'_>) -> Result<(), String> {
        let (before, after) = (round.before, round.after);
        let slot = |slot: &dyn Fn(&Slots) -> Slot| {
            let (old, new) = (slot(&before.1), slot(&after.1));
            let are_empty = old.contents.is_empty() && new.contents.is_empty();
            let is_other = old != new && !are_empty;
            is_other.then_some((new.stamp.device, new.stamp.tick / 65_536))
        };
        let password = slot(&|slots| slots.password().unwrap().clone());
        let kit = slot(&|slots| slots.recovery().unwrap().clone());
        let password =
            password.map(|(device, date_ms)| Report::PasswordChanged { device, date_ms });
        let kit = kit.map(|(device, date_ms)| Report::KitChanged { device, date_ms });

        let ids = after.0.entries.keys();
        let new = ids.filter(|id| !before.0.entries.contains_key(id));
        let back: Vec<_> = new.filter(|id| after.0.erased.contains_key(id)).collect();
        let expected = password.into_iter().chain(kit);
        let expected = expected.chain(back.into_iter().map(|id| Report::EntryCameBack(*id)));
        let expected: BTreeSet<_> = expected.filter(|_| round.is_complete).collect();
        let is_change = |report: &&Report| {
            matches!(
                report,
                Report::PasswordChanged { .. }
                    | Report::KitChanged { .. }
                    | Report::EntryCameBack(_)
            )
        };
        let given: BTreeSet<_> = round.reports.iter().filter(is_change).copied().collect();
        check(given == expected, || {
            format!("the round changes {expected:?}, but reports {given:?}")
        })
    }

    /// After a complete round, the vault knows every file of a removed device that was left
    /// out, or reports it. What the user wants is not left out.
    fn late_files(&self, round: &Merged<'_>) -> Result<(), String> {
        let is_known = |device: DeviceId| {
            let mut files = round
                .view
                .files
                .iter()
                .filter(|(place, _)| *place == device);
            let mut files = files.by_ref().map(|(_, file)| tag(file));
            files.all(|file| {
                !self.files.contains_key(&file) || is_in_notes(&round.after.2, device, file)
            })
        };
        for device in round.merge_removed {
            check(is_known(*device), || {
                "the late file of a removed device is not merged".to_owned()
            })?;
        }
        let dropped = self
            .dropped(round.view, Some(&round.before.0), round.merge_removed)
            .into_iter();
        let expected: BTreeSet<_> = dropped.filter(|device| !is_known(*device)).collect();
        let given = round.reports.iter().filter_map(|report| match report {
            Report::RemovedDeviceChanged(device) => Some(*device),
            _ => None,
        });
        let given: BTreeSet<_> = given.collect();
        check(given == expected, || {
            format!("removed devices have changed: {expected:?}, not {given:?}")
        })
    }

    /// Every notice in a file that was merged is reported.
    fn moved(&self, round: &Merged<'_>) -> Result<(), String> {
        let dropped = self.dropped(round.view, Some(&round.before.0), round.merge_removed);
        let files = round.view.files.iter();
        let mut files = files.filter(|(place, _)| !dropped.contains(place));
        let has_notice = files.any(|(_, file)| self.notices.contains(&tag(file)));
        let mut reports = round.reports.iter();
        let is_reported = reports.any(|report| matches!(report, Report::Moved { .. }));
        check(is_reported == has_notice, || {
            "a notice is not reported".to_owned()
        })
    }

    /// Every report has a cause, and every damaged file has its report.
    fn reports(
        &self,
        view: &View,
        reports: &BTreeSet<Report>,
        own: Option<DeviceId>,
    ) -> Result<(), String> {
        for damaged in &view.damaged {
            check(reports.contains(damaged), || {
                format!("no report {damaged:?}")
            })?;
        }
        let sequence = |device: DeviceId| {
            let file = view.files.iter().find(|(place, _)| *place == device);
            file.and_then(|(_, file)| Some(self.files.get(&tag(file))?.sequence))
        };
        let is_unlisted = |device| {
            let listed = view.listed.as_ref();
            listed.is_some_and(|listed| !listed.contains(&device))
        };
        for report in reports {
            let has_cause = match *report {
                Report::Unreadable(_) | Report::NotRecognised(_) => view.damaged.contains(report),
                Report::OlderThanKnown(device) => self
                    .stored(device)
                    .any(|(_, file)| Some(file.sequence) > sequence(device)),
                Report::StorageWentBack => own.is_some_and(|own| {
                    self.stored(own)
                        .any(|(_, file)| Some(file.sequence) > sequence(own))
                }),
                Report::DifferentThanKnown(device) => {
                    let same = self.stored(device);
                    let same = same.filter(|(_, file)| Some(file.sequence) == sequence(device));
                    same.count() > 1
                }
                Report::Missing(device) => {
                    is_unlisted(device) && self.stored(device).next().is_some()
                }
                Report::RemovedHere => own.is_some_and(|own| self.removed_devices.contains(&own)),
                Report::SlotsNotExpected => own.is_none(),
                Report::RemovedDeviceChanged(device) => {
                    self.removed_devices.contains(&device) && sequence(device).is_some()
                }
                // See `changes`. A new device can have opened the file with the older one.
                Report::PasswordChanged { .. } | Report::KitChanged { .. } => true,
                Report::EntryCameBack(_) => own.is_some(),
                Report::Moved { device, kind, .. } => {
                    let mut files = view.files.iter().filter(|(from, _)| *from == device);
                    kind == 1 && files.any(|(_, file)| self.notices.contains(&tag(file)))
                }
                Report::NeedsNewerVersion(_) => false,
            };
            check(has_cause, || format!("{report:?} has no cause"))?;
        }
        Ok(())
    }

    /// A file that is older than one this vault has merged is reported.
    fn older_files(&self, round: &Merged<'_>) -> Result<(), String> {
        for (device, file) in &round.view.files {
            let Some(found) = self.files.get(&tag(file)).filter(|_| round.is_complete) else {
                continue;
            };
            let known = round.before.2.known.get(device).into_iter().flatten();
            let is_older = known
                .into_iter()
                .any(|known| known.sequence > found.sequence);
            let is_removed = mark(&round.after.0, *device).is_some();
            let report = Report::OlderThanKnown(*device);
            check(
                !is_older || is_removed || *device == round.was || round.reports.contains(&report),
                || format!("no report {report:?}"),
            )?;
        }
        Ok(())
    }

    /// If devices removed each other, the earliest removal wins.
    fn removed_first(&self, round: &Merged<'_>) -> Result<(), String> {
        let own = round.was;
        let is_removed = round.reports.contains(&Report::RemovedHere);
        let mut can_be_removed = false;
        for (device, file) in &round.view.files {
            let Some(File {
                sequence, shared, ..
            }) = self.files.get(&tag(file))
            else {
                continue;
            };
            let Some((_, date)) = mark(shared, own).filter(|_| *device != own) else {
                continue;
            };
            // Whoever wrote this file was removed first, by this vault, and before the file.
            let ours = mark(&round.before.0, *device);
            let is_ignored = ours.is_some_and(|(last, removed)| *sequence > last && removed < date);
            can_be_removed |= !is_ignored;
            // Nobody removed the writer of this file before that.
            let others = round.view.files.iter();
            let others = others.filter_map(|(_, file)| self.files.get(&tag(file)));
            let marks = others
                .filter_map(|file| mark(&file.shared, *device))
                .chain(ours);
            let is_first = marks
                .into_iter()
                .all(|(last, removed)| *sequence <= last || removed > date);
            check(is_removed || !is_first, || {
                "a device that was removed first goes on".to_owned()
            })?;
        }
        check(!is_removed || can_be_removed, || {
            "a removed device removes the one that had removed it before".to_owned()
        })
    }

    /// The devices whose files a removal drops, by step 3 of a round: the earliest removal
    /// comes first, and what a dropped file says does not count any more. What the user wants
    /// is not dropped. A new device has nothing before.
    pub fn dropped(
        &self,
        view: &View,
        before: Option<&Shared>,
        merge_removed: &BTreeSet<DeviceId>,
    ) -> BTreeSet<DeviceId> {
        let files = view.files.iter();
        let files = files.filter_map(|(_, file)| self.files.get(&tag(file)));
        let files: Vec<&File> = files.collect();
        let sources = files.iter().map(|file| (&*file.shared, Some(file.place)));
        let mut marks = vec![];
        for (shared, source) in sources.chain(before.map(|before| (before, None))) {
            let others = files.iter().filter(|file| Some(file.place) != source);
            marks.extend(others.filter_map(|file| {
                let (last, date) = mark(shared, file.place)?;
                Some((date, file.place, last, file.sequence, source))
            }));
        }
        marks.sort();
        let mut dropped = BTreeSet::new();
        for (_, removed, last, sequence, source) in marks {
            let counts = source.is_none_or(|source| !dropped.contains(&source));
            if counts && sequence > last {
                dropped.insert(removed);
            }
        }
        &dropped - merge_removed
    }

    /// This device took a new id, because a file is from a copy of it.
    fn splits(&mut self, round: &Merged<'_>, knows: &mut Knowledge) -> Result<(), String> {
        self.count("copy becomes a new device");
        let (old, new) = (round.was, round.now);
        let line = self.line(tag(&round.saved.0.file));
        let own = round.view.files.iter().find(|(device, _)| *device == old);
        let own = own
            .map(|(_, file)| tag(file))
            .filter(|file| self.files.contains_key(file));
        let others = round.view.files.iter().filter(|(device, _)| *device != old);
        // What a dropped file says does not count.
        let dropped = self.dropped(round.view, Some(&round.before.0), round.merge_removed);
        let others = others.filter_map(|(_, file)| self.files.get(&tag(file)));
        let others = others.filter(|file| !dropped.contains(&file.place));
        let known = others
            .filter_map(|file| file.notes.known.get(&old))
            .flatten();
        // With the uploads that each of them lists.
        let lists: Vec<(Tag, Vec<Tag>)> = known
            .map(|known| {
                let uploads = known.recent.iter();
                let uploads = uploads.map(|upload| upload.short_fingerprint);
                (known.short_fingerprint, uploads.collect())
            })
            .collect();
        let known: Vec<Tag> = lists.iter().map(|(file, _)| *file).collect();

        let is_foreign = |number: &Tag| {
            let file = &self.files[number];
            // A copy can also have uploaded what both had saved.
            let is_saved = *number == tag(&round.saved.0.file);
            let is_copied = self.copied.contains(&old) && !is_saved;
            let by_copy = is_copied && !file.left.contains(&round.identity);
            !line.contains(number) || file.by_hand || by_copy
        };
        let foreign: Vec<Tag> = own
            .iter()
            .chain(&known)
            .copied()
            .filter(is_foreign)
            .collect();
        check(!foreign.is_empty(), || {
            "a device that was not copied takes a new id".to_owned()
        })?;

        // What both copies have uploaded keeps its stamps, if storage has the newest file of
        // the other one, with all its uploads.
        let ours: Vec<_> = round.before.2.uploads.iter().collect();
        let is_ours = |file: &Tag| ours.iter().any(|upload| upload.short_fingerprint == *file);
        let last_in = |uploads: &[Tag]| {
            let both = ours.iter();
            let both = both.filter(|upload| uploads.contains(&upload.short_fingerprint));
            both.map(|upload| upload.tick).max().unwrap_or(0)
        };
        let of_own = own.map(|own| {
            let theirs = self.files[&own].notes.uploads.iter();
            theirs
                .map(|upload| upload.short_fingerprint)
                .collect::<Vec<_>>()
        });
        let is_newest = |theirs: &Vec<Tag>| {
            let mut known = known.iter();
            known.all(|file| Some(*file) == own || theirs.contains(file) || is_ours(file))
        };
        let common = match of_own.as_ref().filter(|theirs| is_newest(theirs)) {
            Some(theirs) => last_in(theirs),
            // Each file that is not ours says at least what it lists itself.
            None => {
                let lists = lists.iter().filter(|(file, _)| !is_ours(file));
                let lists = lists.map(|(_, uploads)| last_in(uploads));
                let last = lists.chain(of_own.as_deref().map(last_in)).min();
                last.unwrap_or(0)
            }
        };
        let is_new = |stamp: Stamp| stamp.device == new && stamp.tick <= common;
        let mut values = self.values(&round.after.0).into_iter();
        check(!values.any(|(_, stamp, _)| is_new(stamp)), || {
            "an edit that both copies had uploaded gets a new id".to_owned()
        })?;
        // The last file of each other copy that this round knows.
        let is_last = |file: &&Tag| {
            let mut others = foreign.iter().filter(|other| other != file);
            !others.any(|other| self.line(*other).contains(*file))
        };
        let copies: Vec<Tag> = foreign.iter().filter(is_last).copied().collect();
        let others_have = |edit| {
            let mut copies = copies.iter();
            copies.all(|file| self.files[file].knows.edits.contains(&edit))
        };
        let kept = self.keeps_stamps(
            (old, new),
            (&round.before.0, &round.after.0),
            knows,
            others_have,
        )?;
        let is_later = |(_, stamp): &&(usize, Stamp)| stamp.device == old && stamp.tick > common;
        let later: Vec<_> = knows.stamps.iter().filter(is_later).copied().collect();
        for (edit, stamp) in later {
            let device = new;
            knows.stamps.insert((edit, Stamp { device, ..stamp }));
            // `common` can be too low here, but only for what the others have.
            if !others_have(edit) {
                knows.stamps.remove(&(edit, stamp));
            }
        }
        let later = Stamp {
            tick: common + 1,
            device: old,
        };
        let entries = round.before.0.entries.iter();
        let split = entries.filter(|(_, entry)| entry.included.covers(&later));
        let split = split.map(|(id, _)| *id).collect();
        self.renames.push(Rename {
            old,
            new,
            knew: knows.edits.clone(),
            removals: knows.removals.clone(),
            kept,
            others: own.into_iter().chain(known).collect(),
            common,
            split,
        });
        Ok(())
    }

    /// The values of entries.
    fn values(&self, shared: &Shared) -> Vec<(Spot, Stamp, Value)> {
        let entries = shared.entries.iter();
        let values = entries.flat_map(|(id, entry)| {
            let values = entry_values(entry).into_iter();
            values
                .map(move |(field, stamp, key, value)| (Spot::Field(*id, field, key), stamp, value))
        });
        values.collect()
    }

    /// An edit keeps its stamp with the old device id only if the other copies have it.
    /// Otherwise they can have made another edit with that stamp. Gives those that keep it.
    fn keeps_stamps(
        &self,
        (old, new): (DeviceId, DeviceId),
        (before, after): (&Shared, &Shared),
        knows: &Knowledge,
        others_have: impl Fn(usize) -> bool,
    ) -> Result<BTreeSet<usize>, String> {
        let mut kept = BTreeSet::new();
        let shared = after;
        let after = self.values(after);
        let before = self.values(before).into_iter();
        // Of a single value with two ids, only one is left.
        for value in before.filter(|(spot, ..)| spot.is_history()) {
            let (spot, stamp, content) = &value;
            // Others can have brought it with the old id too.
            let has_new_id = |(other, at, text): &(Spot, Stamp, Value)| {
                at.device == new && (other, at.tick, text) == (spot, stamp.tick, content)
            };
            if stamp.device != old || !after.contains(&value) || after.iter().any(has_new_id) {
                continue;
            }
            // The same, but then two who had erased the entry had together seen all of our copy. Only
            // that of the others is left.
            let ours = Stamp {
                device: new,
                ..*stamp
            };
            let is_erased = spot.entry().is_some_and(|id| {
                let erased = shared.erased.get(&id);
                erased.is_some_and(|erased| erased.covers(&ours))
                    && !shared.entries[&id].included.covers(&ours)
            });
            if is_erased {
                continue;
            }
            let is_it = |number: &usize| self.wrote(*number, spot, stamp, content);
            let mut same = knows.edits.iter().copied().filter(is_it).peekable();
            let Some(edit) = same.peek().copied() else {
                continue;
            };
            check(same.any(&others_have), || {
                let edit = self.describe(edit);
                format!("{edit} keeps its stamp, but another copy does not have it")
            })?;
            kept.insert(edit);
        }
        Ok(kept)
    }

    /// Those files that the notes of the vault know now, and its own.
    pub fn merged_files(&self, own: Option<DeviceId>, view: &View, after: &Snapshot) -> Vec<Tag> {
        let files = view.files.iter().map(|(device, file)| (*device, tag(file)));
        let files = files.filter(|(device, file)| {
            self.files.contains_key(file)
                && (is_in_notes(&after.2, *device, *file) || own == Some(*device))
        });
        files.map(|(_, file)| file).collect()
    }

    /// The vault has merged these files.
    fn merges(
        &mut self,
        knows: &mut Knowledge,
        own: Option<DeviceId>,
        now: DeviceId,
        view: &View,
        after: &Snapshot,
    ) {
        for number in self.merged_files(own, view, after) {
            let file = &self.files[&number];
            let device = &file.place;
            knows.edits.extend(&file.knows.edits);
            knows.stamps.extend(&file.knows.stamps);
            knows.removals.extend(&file.knows.removals);
            knows.seals.extend(&file.knows.seals);
            // A file of a removed device can be known only through others.
            let is_removed = mark(&after.0, *device).is_some();
            if !knows.files.contains(&number) && !is_removed {
                let theirs = file.knows.remembered.iter().chain([&number]);
                let theirs = theirs.filter(|file| self.files[*file].place != now);
                knows.remembered.extend(theirs);
            }
            knows.files.extend(&file.knows.files);
        }
        let hidden = |edit: &usize| {
            !self.is_held(&after.0, *edit) && !self.is_gone_on_purpose(&knows.removals, *edit)
        };
        let hidden: Vec<_> = knows.edits.iter().copied().filter(hidden).collect();
        for edit in hidden {
            self.count("edit without a trace after a merge");
            knows.edits.remove(&edit);
        }
    }

    /// For every file that was merged, the notes have a record of it, or of one that
    /// includes it. By these a copy finds out that there is another one.
    fn remembers(&self, knows: &Knowledge, own: DeviceId, notes: &Notes) -> Result<(), String> {
        for number in &knows.remembered {
            let place = self.files[number].place;
            let records = notes.known.get(&place).into_iter().flatten();
            let is_remembered = records.into_iter().any(|record| {
                let record = record.short_fingerprint;
                record == *number || self.files[&record].knows.files.contains(number)
            });
            check(is_remembered || place == own, || {
                let sequence = self.files[number].sequence;
                format!(
                    "file {sequence} of {} was merged, but is not remembered",
                    self.short(place)
                )
            })?;
        }
        Ok(())
    }

    /// Every entry that the user wants to keep is visible, with a new edit if it would not
    /// be otherwise.
    fn keeps(&mut self, round: &Merged<'_>, knows: &mut Knowledge) -> Result<(), String> {
        let after = round.after;
        let last = after.2.last_tick;
        let count = u64::try_from(round.keep.len()).unwrap();
        for id in round.keep {
            let was_visible = round.before.0.entries.get(id);
            if !was_visible.is_some_and(|entry| !entry.in_trash()) {
                continue;
            }
            let there = after.0.entries.get(id).filter(|entry| !entry.in_trash());
            let there = there.ok_or("an entry that the user keeps is not visible")?;
            let ticks = (last.saturating_sub(count)..=last).rev();
            let mut ticks = ticks.filter(|tick| *tick > round.before.2.last_tick);
            let tick = ticks.find(|tick| {
                there.included.covers(&Stamp {
                    tick: *tick,
                    device: round.now,
                })
            });
            if let Some(tick) = tick {
                self.count("entry kept");
                let saw = knows.edits.clone();
                let stamp = Stamp {
                    tick,
                    device: round.now,
                };
                knows.edits.insert(self.edits.len());
                knows.stamps.insert((self.edits.len(), stamp));
                self.edits.push(Edit {
                    spot: Spot::Entry(*id),
                    stamp,
                    value: Value::Null,
                    saw,
                });
            }
        }
        Ok(())
    }

    // New and removed devices.

    /// What a new device has seen, that was made from these files.
    pub fn starts(&mut self, device: DeviceId, view: &View, after: &Snapshot) -> Knowledge {
        let mut knows = Knowledge::default();
        self.merges(&mut knows, None, device, view, after);
        knows
    }

    pub fn joined(
        &self,
        view: &View,
        reports: &BTreeSet<Report>,
        pairing: Option<&Pairing>,
    ) -> Result<(), String> {
        self.reports(view, reports, None)?;
        let is_expected = |file: &[u8]| {
            let slots = read_header(file).map(|header| header.slots.fingerprint());
            pairing.is_none_or(|pairing| slots == Ok(pairing.slots))
        };
        // A removal can drop the file that has them.
        let mut files = view.files.iter();
        let has_slots =
            files.any(|(_, file)| self.files.contains_key(&tag(file)) && is_expected(file));
        let is_reported = reports.contains(&Report::SlotsNotExpected);
        check(is_reported != has_slots || self.has_removals(), || {
            "the slots of the pairing code are there, or not, but the report is wrong".to_owned()
        })
    }

    /// A device was removed by one whose vault has seen `knows`. `stored` is the file that
    /// the client had just read.
    pub fn removes(
        &mut self,
        target: DeviceId,
        stored: Option<&[u8]>,
        knows: &Knowledge,
    ) -> Result<(), String> {
        self.count("device removed");
        self.removed_devices.insert(target);
        // Nobody can read a damaged one.
        let stored = stored.map(tag).filter(|file| self.files.contains_key(file));
        let is_known = stored.is_none_or(|file| knows.files.contains(&file));
        check(is_known, || {
            "a device is removed without a look at its last file".to_owned()
        })
    }

    /// The code of the kit that opens the newest of these files, if there is one.
    pub fn kit_in(&self, view: &View) -> Option<[u8; 16]> {
        let files = view.files.iter();
        let files = files.filter(|(_, file)| self.files.contains_key(&tag(file)));
        let slots = files.filter_map(|(_, file)| {
            let slot = read_header(file).ok()?.slots.recovery()?.clone();
            Some((slot.stamp, slot.contents))
        });
        let (_, contents) = slots.max()?;
        self.kits.iter().find(|(slot, ..)| *slot == contents)?.2
    }

    /// `e1` for the first entry.
    pub fn entry_name(&mut self, id: EntryId) -> String {
        let found = self.entries.iter().position(|entry| *entry == id);
        let number = found.unwrap_or_else(|| {
            self.entries.push(id);
            self.entries.len() - 1
        });
        format!("e{}", number + 1)
    }

    pub fn describe_file(&self, file: &[u8]) -> String {
        let File {
            place, sequence, ..
        } = self.file(file);
        format!("file {sequence} of {}", self.short(*place))
    }

    pub fn describe(&self, number: usize) -> String {
        let Edit {
            spot, stamp, value, ..
        } = &self.edits[number];
        let tick = stamp.tick;
        // The values here are no secrets.
        let value = match value {
            Value::Text(text) => text.clone(),
            other => format!("{other:?}"),
        };
        let device = self.short(stamp.device);
        format!("edit {number} ({spot:?} = {value}, tick {tick} by {device})")
    }
}
