//! Merging the files in storage into an open vault ("One round", section 7 of
//! merging). Preparing a round changes nothing. Finishing it applies what the
//! round leads to.

use std::collections::BTreeSet;

use super::found::{Contents, Found, Removals};
use super::large::{Answers, Decision, RemovedEntries, decide};
use super::{
    DEVICE_NAME, FinishedUpload, Saved, SavedState, StoredFile, Ticks, Vault, device_record,
    greatest_tick,
};
use crate::body::body_length;
use crate::carry::KnownFile;
use crate::file::file_length;
use crate::{
    ClockCheck, DeviceId, EntryId, Env, Error, Field, Known, Notes, Pairing, Shared, Slot, Slots,
    Upload, VaultId, content_digest, read_header,
};

/// Something about a round that the user should know. The device is the one under
/// whose id the file is stored.
///
/// That this device took a new id is not here, because it is only true once the round
/// is finished: see [`ToSave::AsNewDevice`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Report {
    /// The file is damaged, does not belong there, or cannot be read for another
    /// reason.
    Unreadable(DeviceId),
    /// The file says that it is of another format version or type, or it is one of ours
    /// but over 4 MiB. Nothing proves that. The client suggests updating.
    NotRecognised(DeviceId),
    /// The file is genuine, but only a later version can read it.
    NeedsNewerVersion(DeviceId),
    /// Storage gave an older file than someone has seen, of a device that was not
    /// removed. It is merged all the same.
    OlderThanKnown(DeviceId),
    /// Another file with the same sequence is known. It is merged all the same.
    DifferentThanKnown(DeviceId),
    /// A known file is no longer in storage.
    Missing(DeviceId),
    /// The file of this device in storage is an older one.
    StorageWentBack,
    /// Another device removed this one.
    RemovedHere,
    /// Joining only: no file has the slots that the pairing code names.
    SlotsNotExpected,
    /// A device says that storage moved (kind 1) or that it made fresh keys (2).
    Moved {
        device: DeviceId,
        kind: u64,
        date_ms: u64,
    },
    /// A removed device has a file in storage that is newer than its removal, and that
    /// this vault does not know. It was left out, and it can have changes that nobody else
    /// has. The client asks the user. If the user trusts that device, the next round merges
    /// the file: see [`Answers::merge_removed`]. For a stolen device, the answer is fresh
    /// keys. The client does not delete the file without asking.
    RemovedDeviceChanged(DeviceId),
    /// The round brought another master password, which this device set. The old one does
    /// not open the vault any more, unless they are the same.
    ///
    /// The date is about right, not exact. The client shows this while the vault is still
    /// unlocked. It asks for the new password, or offers to set another one
    /// ([`Vault::approve`] takes what opens the kept file). Until one of these has
    /// worked, it keeps the saved file from before the round. Then it writes its earlier
    /// copies again: see [`Vault::rewrite_copy`].
    PasswordChanged { device: DeviceId, date_ms: u64 },
    /// The same for the recovery kit: the old one does not open the vault any more.
    KitChanged { device: DeviceId, date_ms: u64 },
    /// An entry that was erased is back, because somebody had changed it whom the erasing
    /// device had not heard of. Not given for an entry that only left the
    /// trash: the client sees that in the list.
    EntryCameBack(EntryId),
}

impl Report {
    /// Whether it is about what the round changes in the vault. That is only true once the
    /// round is finished.
    fn is_change(self) -> bool {
        matches!(
            self,
            Self::PasswordChanged { .. } | Self::KitChanged { .. } | Self::EntryCameBack(_)
        )
    }
}

/// What a round leads to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RoundOutcome {
    /// Every file that counts is merged.
    Complete,
    /// Another device removed this one. Nothing is merged.
    Removed,
    /// The round would remove many entries at once: the client asks about these.
    /// See [`Answers`].
    Ask(RemovedEntries),
    /// With the entries that the user wants to keep, the vault would be too large.
    /// The client shows these again, and the user can accept their removal instead.
    /// Otherwise the round is refused.
    TooLargeToKeep(RemovedEntries),
    /// `TooLarge` if the merged vault would be over a limit. `ClockExhausted` and
    /// `OutOfMemory` are possible too.
    Refused(Error),
}

/// What the client has to save after a round, in one transaction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToSave {
    Nothing,
    /// This state, beside the file that is saved already.
    State(SavedState),
    /// A new file: the client seals the vault and saves the result.
    File,
    /// The same, and this device was copied, so it has a new id now. In the same
    /// transaction, the client moves its local secrets from the old id to the new
    /// one, and deletes the mark of its last backup ([`Vault::changed_since`]).
    /// Afterwards it gets access to storage for the new id.
    ///
    /// Until that is saved, everything saved is still for the old id. No later round
    /// says this again.
    AsNewDevice {
        old: DeviceId,
        new: DeviceId,
    },
}

/// A prepared round, for the vault that it was prepared from.
#[derive(Debug)]
pub struct Round {
    base: Base,
    reports: BTreeSet<Report>,
    outcome: RoundOutcome,
    /// What stays also if the round is not completed: a removal, notes 7, the repeats,
    /// and the saved file as a new upload in notes 1.
    removed: bool,
    last_finished: Option<FinishedUpload>,
    left: Option<Upload>,
    uploaded: Option<(u64, [u8; 32])>,
    /// The merged vault, only in a complete round.
    merged: Option<Draft>,
    /// The own file in storage, if it could be read.
    own: Option<[u8; 8]>,
    answers: Option<Answers>,
    /// Whether the client gets the answers back.
    gives_answers: bool,
}

impl Round {
    /// Each report once, in a fixed order that has no meaning. The client shows them after
    /// it has finished or stopped the round: what the round would change is not reported
    /// any more if it is stopped or refused.
    pub fn reports(&self) -> impl Iterator<Item = Report> {
        self.reports.iter().copied()
    }

    pub fn outcome(&self) -> &RoundOutcome {
        &self.outcome
    }

    /// Gives back the answers that this round was prepared with, for the next one.
    ///
    /// Only once, and only if the outcome is [`RoundOutcome::Ask`] or
    /// [`RoundOutcome::TooLargeToKeep`], if [`Vault::stop_round`] stopped a complete round,
    /// or if that call or [`Vault::finish_round`] gave an error. Otherwise the question is
    /// over.
    pub fn take_answers(&mut self) -> Option<Answers> {
        self.answers.take_if(|_| self.gives_answers)
    }

    /// It is not finished, so it changes nothing for the user. The next one starts with the
    /// same answers.
    fn give_up(&mut self) {
        self.gives_answers = true;
        self.reports.retain(|report| !report.is_change());
    }
}

/// What a round starts from. Any change since then makes it useless.
#[derive(Debug, PartialEq)]
struct Base {
    vault: VaultId,
    device: DeviceId,
    content_digest: [u8; 32],
    notes: Notes,
    /// The last file that this vault was unlocked from or sealed as.
    file: Option<[u8; 32]>,
    removed: bool,
    last_finished: Option<FinishedUpload>,
    clock: ClockCheck,
}

/// What a round merges.
#[derive(Clone, Copy)]
pub(super) struct Input<'a> {
    pub files: &'a [StoredFile<'a>],
    pub listed: Option<&'a [DeviceId]>,
    pub answers: &'a Answers,
    /// Only when joining with a pairing code.
    pub pairing: Option<&'a Pairing>,
    /// Only when joining: the slot that the credential opened.
    pub opened: Option<&'a Slot>,
    /// Whether the only file is one to restore, and not from storage.
    pub is_backup: bool,
}

/// What steps 2 to 6 found out about the files.
struct Files<'a> {
    /// Those to merge, in this order.
    found: &'a [Found<'a>],
    /// Those of removed devices that were left out, by device and short fingerprint.
    dropped: &'a [(DeviceId, [u8; 8])],
    known: &'a BTreeSet<KnownFile>,
}

/// The parts of a vault that a round changes.
#[derive(Clone, Debug)]
struct Draft {
    device: DeviceId,
    shared: Shared,
    slots: Slots,
    notes: Notes,
}

impl Draft {
    /// `split` in "Copied devices", section 7 of merging.
    fn split(&mut self, new: DeviceId, common: u64, mut ticks: Ticks) -> Result<(), Error> {
        let old = self.device;
        self.shared.reidentify(old, new, common);
        self.device = new;
        self.notes.uploads.clear();
        self.notes.uploaded = None;

        ticks.device = new;
        let record = self.shared.devices.get(&old.0[..]);
        let name = match record.and_then(|record| record.get(&DEVICE_NAME)) {
            Some(Field::Single(_, name)) => Some(name.clone()),
            _ => None,
        };
        let record = device_record(&mut ticks, name)?;
        self.shared.devices.insert(new.0.to_vec(), record);
        self.notes.last_tick = ticks.last;
        Ok(())
    }

    /// Step 8 for one file: 1 to 3.
    fn merge(&mut self, file: &Found<'_>, contents: Contents, is_backup: bool) {
        let Contents {
            header,
            mut shared,
            notes,
        } = contents;
        let device = file.stored.device;
        shared.clear_removal(device);
        for device in &file.skipped_marks {
            shared.clear_removal(*device);
        }
        self.shared = self.shared.merge(&shared);
        self.slots = self.slots.merge(&header.slots);
        let tick = greatest_tick(&notes, &shared, &header.slots);
        self.notes.last_tick = self.notes.last_tick.max(tick);

        // The notes never remember a file of this device. After a split, its own file is
        // that of another device.
        let itself = Known {
            sequence: if is_backup { 0 } else { file.sequence },
            short_fingerprint: file.short_fingerprint,
            latest_date: notes.latest_date,
            recent: notes.uploads,
        };
        self.notes.remember(self.device, device, itself);
        for (device, files) in notes.known {
            for known in files {
                self.notes.remember(self.device, device, known);
            }
        }
    }

    /// Step 9: `TooLarge` if no file could hold this.
    fn check_size(&self) -> Result<(), Error> {
        vault_length(&self.shared, &self.slots, &self.notes).map(|_| ())
    }
}

/// How long a file with these contents can get, or `TooLarge` over a limit. There is always
/// room for notes 7, so that an upload that finishes can be noted.
pub(super) fn vault_length(shared: &Shared, slots: &Slots, notes: &Notes) -> Result<usize, Error> {
    let notes = Notes {
        uploaded: Some((u64::MAX, [0; 32])),
        ..notes.clone()
    };
    file_length(slots, body_length(shared, &notes)?)
}

/// The slots of every genuine file with the slot that the credential opened, when joining.
fn slots_with(slot: &Slot, found: &[Found<'_>]) -> Vec<Slots> {
    let slots = found.iter().filter_map(|file| {
        let slots = read_header(file.stored.bytes).ok()?.slots;
        let has_it = [slots.password(), slots.recovery()].contains(&Some(slot));
        has_it.then_some(slots)
    });
    slots.collect()
}

/// Reports the password and the kit if there is another one than before. A new device has
/// none before. A slot with a new stamp alone counts too: the stamp is authenticated, so
/// nothing opens that slot any more. Only from one strict kit to another nothing changes.
fn replaced_slots(before: &Slots, after: &Slots) -> impl Iterator<Item = Report> {
    let change = |before: Option<&Slot>, after: Option<&Slot>| {
        let before = before?;
        let is_empty = |slot: &Slot| slot.contents.is_empty() && before.contents.is_empty();
        after
            .filter(|slot| *slot != before && !is_empty(slot))
            .map(|slot| slot.stamp)
    };
    let password = change(before.password(), after.password());
    let password = password.map(|stamp| Report::PasswordChanged {
        device: stamp.device,
        date_ms: stamp.date_ms(),
    });
    let kit = change(before.recovery(), after.recovery());
    let kit = kit.map(|stamp| Report::KitChanged {
        device: stamp.device,
        date_ms: stamp.date_ms(),
    });
    password.into_iter().chain(kit)
}

/// The new entries that somebody had erased.
fn came_back(before: &Shared, after: &Shared) -> impl Iterator<Item = EntryId> {
    let new = after.entries.keys();
    let new = new.filter(|id| !before.entries.contains_key(id));
    new.filter(|id| after.erased.contains_key(id)).copied()
}

impl Vault {
    /// Prepares merging the files that the client read from storage, and changes
    /// nothing in the vault. Then the client calls [`Vault::finish_round`] or
    /// [`Vault::stop_round`].
    ///
    /// `files` has at most one file for each device, otherwise this gives
    /// `InvalidValue`. If downloading one fails, it is left out. A client that cannot
    /// hold all of them gives only some, and tells the user. Their order makes no
    /// difference. `listed` are all devices that have a file in storage, also those whose
    /// file is left out, or `None` if the client does not know them.
    ///
    /// The client holds the upload lock from reading storage until the result is
    /// saved. When a round asks, or waits because another one has asked, the client
    /// lets go of the lock, and starts again from reading storage: see
    /// [`Answers`].
    ///
    /// The round keeps the answers: see [`Round::take_answers`]. After an error they
    /// are gone, and the next round asks again.
    ///
    /// Takes 8 random bytes if this device was copied, for its new id.
    pub fn prepare_round(
        &self,
        env: &mut dyn Env,
        files: &[StoredFile<'_>],
        listed: Option<&[DeviceId]>,
        answers: Answers,
    ) -> Result<Round, Error> {
        let now_ms = env.now_ms();
        let input = Input {
            files,
            listed,
            answers: &answers,
            pairing: None,
            opened: None,
            is_backup: false,
        };
        let mut round = self.plan_round(env, now_ms, &input)?;
        round.answers = Some(answers);
        round.gives_answers = match round.outcome {
            RoundOutcome::Ask(_) | RoundOutcome::TooLargeToKeep(_) => true,
            RoundOutcome::Complete | RoundOutcome::Removed | RoundOutcome::Refused(_) => false,
        };
        Ok(round)
    }

    /// Applies a round. If it is complete, this merges the files. In every other
    /// case it does the same as [`Vault::stop_round`].
    ///
    /// `InvalidValue` if the vault changed since the round was prepared. After that, and
    /// after `SavedVaultChanged`, the client prepares the round again, with the answers
    /// from [`Round::take_answers`].
    pub fn finish_round(
        &mut self,
        round: &mut Round,
        saved: Option<&Saved>,
    ) -> Result<ToSave, Error> {
        self.check_round(round, saved)?;
        Ok(self.apply_round(round))
    }

    /// Applies only what a round leaves behind when it does not get to its end: that
    /// this device was removed, and what the round found out about its uploads.
    ///
    /// For a round that asks and one that was refused, and for a complete one that
    /// has to wait because another round of this vault has an open question.
    ///
    /// The errors are those of [`Vault::finish_round`].
    pub fn stop_round(
        &mut self,
        round: &mut Round,
        saved: Option<&Saved>,
    ) -> Result<ToSave, Error> {
        self.check_round(round, saved)?;
        Ok(self.leave_round(round))
    }

    fn check_round(&mut self, round: &mut Round, saved: Option<&Saved>) -> Result<(), Error> {
        let checked = self.check_saved(saved);
        let checked = checked.and_then(|()| self.check_base(round));
        if checked.is_err() {
            round.give_up();
        }
        checked
    }

    pub(super) fn check_base(&self, round: &Round) -> Result<(), Error> {
        if self.base()? != round.base {
            return Err(Error::InvalidValue);
        }
        Ok(())
    }

    pub(super) fn apply_round(&mut self, round: &mut Round) -> ToSave {
        let Some(mut merged) = round.merged.take() else {
            return self.leave_round(round);
        };
        round.answers = None;

        // The latest date alone does not cause a new file.
        let latest_date = merged.notes.latest_date;
        merged.notes.latest_date = self.notes.latest_date;
        let is_copy = merged.device != self.device;
        let changed = is_copy
            || merged.notes != self.notes
            || merged.slots != self.slots
            || merged.shared != self.shared;
        merged.notes.latest_date = latest_date;

        let old = std::mem::replace(&mut self.device, merged.device);
        self.shared = merged.shared;
        self.slots = merged.slots;
        self.notes = merged.notes;
        let to_save = self.after_round(round, changed);
        if is_copy {
            let new = self.device;
            return ToSave::AsNewDevice { old, new };
        }
        if to_save == ToSave::Nothing {
            self.merged_own = round.own;
        }
        to_save
    }

    /// What stays of a round that does not get to its end.
    pub(super) fn leave_round(&mut self, round: &mut Round) -> ToSave {
        if round.merged.take().is_some() {
            round.give_up();
        }
        let changed = self.notes.uploaded != round.uploaded || round.left.is_some();
        self.notes.uploaded = round.uploaded;
        if let Some(upload) = round.left {
            self.notes.add_upload(upload);
        }
        self.after_round(round, changed)
    }

    fn after_round(&mut self, round: &Round, changed: bool) -> ToSave {
        self.removed = round.removed;
        self.last_finished = round.last_finished;
        if changed {
            self.count_change();
        }
        // A vault that needs no saving has a saved file.
        let Some(saved) = self.saved.filter(|_| !self.needs_saving()) else {
            return ToSave::File;
        };
        let mark = saved.state.mark;
        if self.state_of(saved.state.file, mark) == saved.state {
            return ToSave::Nothing;
        }
        ToSave::State(self.new_state(saved, mark))
    }

    fn base(&self) -> Result<Base, Error> {
        Ok(Base {
            vault: self.id,
            device: self.device,
            content_digest: content_digest(&self.shared, &self.slots)?,
            notes: self.notes.clone(),
            file: self.to_confirm.or(self.saved).map(|file| file.state.file),
            removed: self.removed,
            last_finished: self.last_finished,
            clock: self.clock,
        })
    }

    /// Steps 1 to 10 of a round. An error before step 7 leaves nothing behind.
    pub(super) fn plan_round(
        &self,
        env: &mut dyn Env,
        now_ms: u64,
        input: &Input<'_>,
    ) -> Result<Round, Error> {
        self.check_not_read_only()?;
        let devices: BTreeSet<_> = input.files.iter().map(|file| file.device).collect();
        if devices.len() < input.files.len() {
            return Err(Error::InvalidValue);
        }
        let mut round = Round {
            base: self.base()?,
            reports: BTreeSet::new(),
            outcome: RoundOutcome::Removed,
            removed: self.removed,
            last_finished: self.last_finished,
            left: None,
            uploaded: self.notes.uploaded,
            merged: None,
            own: None,
            answers: None,
            gives_answers: false,
        };

        // Step 1.
        if self.is_removed() {
            round.reports.insert(Report::RemovedHere);
            return Ok(round);
        }

        // Step 2.
        let mut found = vec![];
        for file in input.files {
            match self.look_at(*file, input.is_backup)? {
                Ok(file) => found.push(file),
                Err(report) => {
                    round.reports.insert(report);
                }
            }
        }
        // The order in which step 8 merges them.
        found.sort_by_key(|file| (file.stored.device != self.device, file.stored.device));
        let slots_before = match input.opened {
            Some(slot) => slots_with(slot, &found),
            None => vec![self.slots.clone()],
        };

        // Step 3.
        let Removals { marks, dropped } = self.take_marks(&mut found, input.answers);

        // Step 4.
        if marks.iter().any(|(device, _)| *device == self.device) {
            round.removed = true;
            round.reports.insert(Report::RemovedHere);
            return Ok(round);
        }
        let mut before = Draft {
            device: self.device,
            shared: self.shared.clone(),
            slots: self.slots.clone(),
            notes: self.notes.clone(),
        };
        before.notes.note_date(self.clock_ms(now_ms));
        for (device, mark) in marks {
            let joined = before.shared.removal(device).max(Some(mark));
            before.shared.set_removal(device, joined.unwrap_or(mark));
        }

        // Step 5.
        round.left = self.saved_file_left(&found);
        if let Some(upload) = round.left {
            before.notes.add_upload(upload);
        }
        // Its entries name the new device where those of this vault name the old one.
        let mut split = None;
        if let Some(common) = self.find_copy(&found, &before.notes.uploads)? {
            let new = DeviceId::random(env)?;
            before.split(new, common, self.ticks(now_ms))?;
            split = Some(before.shared.clone());
            round.uploaded = None;
        }

        // Step 6.
        let known = self.known_files(&found, input.pairing);
        let replays = self.replays(&found, &known, &before.shared);
        round.reports.extend(replays);

        // Step 7.
        if before.device == self.device {
            self.check_own_file(&mut round, &before.notes, &found, input.listed);
            before.notes.uploaded = round.uploaded;
        }

        // From here on, an error refuses the round, and what step 7 found out stays.
        let files = Files {
            found: &found,
            dropped: &dropped,
            known: &known,
        };
        let visible = split.as_ref().unwrap_or(&self.shared);
        let merged = self.merge_files(&mut round.reports, before, visible, &files, input, now_ms);
        match merged {
            Ok((outcome, merged)) => {
                if let Some(merged) = &merged {
                    for before in &slots_before {
                        let slots = replaced_slots(before, &merged.slots);
                        round.reports.extend(slots);
                    }
                    let back = came_back(&self.shared, &merged.shared);
                    round.reports.extend(back.map(Report::EntryCameBack));
                }
                round.outcome = outcome;
                round.merged = merged;
            }
            Err(error) => round.outcome = RoundOutcome::Refused(error),
        }
        Ok(round)
    }

    /// Step 7 of a round, if this device did not take a new id.
    fn check_own_file(
        &self,
        round: &mut Round,
        notes: &Notes,
        found: &[Found<'_>],
        listed: Option<&[DeviceId]>,
    ) {
        let own = self.device;
        let had = notes.uploaded;
        let file = found.iter().find(|file| file.stored.device == own);
        round.own = file.map(|file| file.short_fingerprint);
        let last = notes.uploads.last();
        if listed.is_some_and(|listed| !listed.contains(&own)) {
            if had.is_some() {
                round.reports.insert(Report::Missing(own));
            }
            round.uploaded = None;
        } else if round.reports.contains(&Report::Unreadable(own)) {
            round.uploaded = None;
        } else if file.is_some_and(|file| file.has_notice) {
            // It belongs in the storage that this device left.
            round.uploaded = None;
        } else if let Some(file) = file {
            // The last one in notes 1 can also be an export, which nobody uploaded.
            let mut arrived = last.into_iter().chain(self.finished_upload());
            let is_it = arrived.any(|upload| upload.short_fingerprint == file.short_fingerprint);
            if is_it {
                round.uploaded = file.content_digest.map(|digest| (file.sequence, digest));
                if let Some(last) = &mut round.last_finished {
                    last.repeats = 0;
                }
            } else {
                if had.is_some_and(|(sequence, _)| sequence > file.sequence) {
                    round.reports.insert(Report::StorageWentBack);
                }
                round.uploaded = None;
            }
        }
        // Not recognised, not downloaded, or for a later version: notes 7 stays.
    }

    /// Steps 8 to 10 of a round. `merged` is the vault after step 7, and `visible` has the
    /// entries from before the round.
    fn merge_files(
        &self,
        reports: &mut BTreeSet<Report>,
        mut merged: Draft,
        visible: &Shared,
        files: &Files<'_>,
        input: &Input<'_>,
        now_ms: u64,
    ) -> Result<(RoundOutcome, Option<Draft>), Error> {
        for file in files.found {
            // It could be read before.
            let Ok(contents) = self.read_file(&file.stored, input.is_backup)? else {
                return Err(Error::Damaged);
            };
            if let Some((kind, date_ms)) = contents.notes.moved {
                let device = file.stored.device;
                reports.insert(Report::Moved {
                    device,
                    kind,
                    date_ms,
                });
            }
            merged.merge(file, contents, input.is_backup);
        }
        if let Some(listed) = input.listed {
            let missing = files
                .known
                .iter()
                .map(|(device, ..)| *device)
                .filter(|device| {
                    *device != self.device
                        && !listed.contains(device)
                        && !merged.shared.is_removed(*device)
                });
            reports.extend(missing.map(Report::Missing));
        }
        let unknown = files.dropped.iter().filter(|(device, short_fingerprint)| {
            // Everything in a backup was merged too.
            !merged.notes.includes(*device, *short_fingerprint)
        });
        reports.extend(unknown.map(|(device, _)| Report::RemovedDeviceChanged(*device)));
        if let Some(pairing) = input.pairing
            && !files.found.iter().any(|file| file.slots == pairing.slots)
        {
            reports.insert(Report::SlotsNotExpected);
        }

        merged.check_size()?;

        let kept = match decide(visible, &merged.shared, input.answers) {
            Decision::Ask(entries) => return Ok((RoundOutcome::Ask(entries), None)),
            Decision::Keep(entries) => entries,
        };
        if !kept.is_empty() {
            let mut ticks = Ticks {
                last: merged.notes.last_tick,
                device: merged.device,
                ..self.ticks(now_ms)
            };
            for id in kept.keys() {
                merged.shared.keep(*id, visible, ticks.next_stamp()?);
            }
            merged.notes.last_tick = ticks.last;
            match merged.check_size() {
                Err(Error::TooLarge) => return Ok((RoundOutcome::TooLargeToKeep(kept), None)),
                result => result?,
            }
        }
        Ok((RoundOutcome::Complete, Some(merged)))
    }
}

#[cfg(test)]
mod tests {
    use super::{Report, Round, RoundOutcome, ToSave};
    use crate::body::body_length;
    use crate::cbor::{Value, encode};
    use crate::crypto::{HashSetting, VaultKey};
    use crate::limits::{MAX_LOCAL_FILE_BYTES, MAX_UPLOAD_BYTES};
    use crate::shared::RemovalMark;
    use crate::testing::{A, B, C, N, at, example_slots, seen, with_lock};
    use crate::vault::testing::{
        Machine, NOW, Other, T, World, code, entry, example, example_saved, key, name, open, place,
        replaced, short_of, single, slots, snapshot, text,
    };
    use crate::vault::uploads::FinishedUpload;
    use crate::{
        Answer, Answers, Approval, ClockReport, DeviceId, Edit, Entry, EntryId, EntryType, Env,
        Error, Field, HistoryField, KitKind, Known, NewHeader, Saved, SavedState, Shared, Slots,
        StoredFile, Upload, UploadNeed, Vault, VaultId, content_digest, seal_file, unwrap_recovery,
    };
    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    const HOUR: u64 = 3_600_000;

    /// The device of the example.
    fn own() -> DeviceId {
        place().1
    }

    fn prepare(
        vault: &Vault,
        files: &[(DeviceId, &[u8])],
        listed: Option<&[DeviceId]>,
    ) -> Result<Round, Error> {
        prepare_with(vault, files, listed, Answers::default())
    }

    fn prepare_with(
        vault: &Vault,
        files: &[(DeviceId, &[u8])],
        listed: Option<&[DeviceId]>,
        answers: Answers,
    ) -> Result<Round, Error> {
        let files = files.iter();
        let files: Vec<_> = files
            .map(|(device, bytes)| StoredFile {
                device: *device,
                bytes,
            })
            .collect();
        let env = &mut Machine::at(NOW);
        vault.prepare_round(env, &files, listed, answers)
    }

    fn finish(vault: &mut Vault, round: Round) -> (RoundOutcome, Vec<Report>, ToSave) {
        let (outcome, reports) = (round.outcome().clone(), round.reports().collect());
        (outcome, reports, vault.finish(round).unwrap())
    }

    /// Beside the file that is saved already.
    fn state_to_save(vault: &Vault) -> SavedState {
        let saved = vault.saved.unwrap().state;
        vault.state_of(saved.file, saved.mark)
    }

    /// A round without the list of storage.
    fn merge(vault: &mut Vault, files: &[&Other]) -> (RoundOutcome, Vec<Report>, ToSave) {
        merge_with(vault, files, Answers::default())
    }

    fn merge_with(
        vault: &mut Vault,
        files: &[&Other],
        answers: Answers,
    ) -> (RoundOutcome, Vec<Report>, ToSave) {
        let bytes: Vec<_> = files
            .iter()
            .map(|file| (file.device, file.file()))
            .collect();
        let files: Vec<_> = bytes.iter().map(|(id, bytes)| (*id, &bytes[..])).collect();
        let round = prepare_with(vault, &files, None, answers).unwrap();
        finish(vault, round)
    }

    /// The user wants the late files of this device.
    fn trusting(device: DeviceId) -> Answers {
        let mut answers = Answers::default();
        answers.merge_removed(device);
        answers
    }

    /// Something by which a merged file can be told: a settings field that this
    /// version does not know.
    fn tagged(device: DeviceId, sequence: u64) -> Other {
        let mut other = Other::new(device, sequence);
        let field = Field::Single(at(device, sequence), Value::Null);
        other.shared.settings.insert(tag(device), field);
        other
    }

    fn tag(device: DeviceId) -> u64 {
        u64::from(device.0[0])
    }

    fn has(vault: &Vault, device: DeviceId) -> bool {
        vault.shared.settings.contains_key(&tag(device))
    }

    fn mark(shared: &mut Shared, device: DeviceId, sequence: u64, date_ms: u64) {
        let mark = RemovalMark {
            sequence,
            short_fingerprint: [1; 8],
            date_ms,
        };
        shared.set_removal(device, mark);
    }

    fn upload(sequence: u64, number: u8, tick: u64) -> Upload {
        Upload {
            sequence,
            short_fingerprint: [number; 8],
            tick,
        }
    }

    // A whole round.

    #[test]
    fn idle_devices_stop_after_one_exchange() {
        let (mut world, mut a) = World::new();
        let mut b = world.join();
        assert_eq!(b.needs_upload(&world.env), Ok(UploadNeed::No));
        // A learns of B, and notes its file.
        assert_eq!(world.sync(&mut a), []);
        let stored = world.stored.clone();
        assert_eq!(world.round(&mut b), (vec![], ToSave::File));
        b.save(&mut world.env).unwrap();
        assert_eq!(b.needs_upload(&world.env), Ok(UploadNeed::No));

        for _ in 0..2 {
            for vault in [&mut a, &mut b] {
                assert_eq!(world.round(vault), (vec![], ToSave::Nothing));
                assert_eq!(vault.needs_upload(&world.env), Ok(UploadNeed::No));
            }
        }
        assert_eq!(world.stored, stored);
        assert_eq!(a.shared, b.shared);
        assert_eq!(a.shared.devices.len(), 2);
    }

    /// Without raising the clock, B's edits would lose to those it received.
    #[test]
    fn slow_device_wins_over_what_it_has_received() {
        let (mut world, mut a) = World::new();
        let password = |text: &str| Edit::Password(text.to_owned().into());
        let env = &mut world.env;
        let edits = vec![password("start")];
        let id = a.add_entry(env, EntryType::Password, edits).unwrap();
        world.upload(&mut a);
        let mut b = world.join();

        let setting = HashSetting::LowMemory;
        for (vault, now, text) in [(&mut a, NOW + HOUR, "of a"), (&mut b, NOW, "of b")] {
            world.env.now = now;
            world.sync(vault);
            let env = &mut world.env;
            vault.edit(env, id, vec![password(text)]).unwrap();
            vault.edit(env, id, vec![name(text)]).unwrap();
            vault.rename_vault(env, text).unwrap();
            vault
                .change_password(env, Approval::for_tests(vault), text, setting)
                .unwrap();
            vault
                .new_kit(env, Approval::for_tests(vault), KitKind::Strict)
                .unwrap();
            world.upload(vault);
        }
        let (slots, kit) = (b.slots.clone(), b.kit());
        world.env.now = NOW + HOUR;
        world.sync(&mut a);
        world.env.now = NOW;
        world.sync(&mut b);
        for vault in [&a, &b] {
            assert_eq!(*vault.list()[0].name, "of b");
            assert_eq!(vault.list()[0].conflicts, []);
            let versions = vault.reveal(id, HistoryField::Password).unwrap();
            let current = versions.iter().find(|version| version.current).unwrap();
            assert_eq!(*current.value, "of b");
            assert_eq!(single(&vault.shared.settings, 1).1, text("of b"));
            assert_eq!(vault.slots, slots);
            assert_eq!(vault.kit(), kit);
        }
    }

    #[test]
    fn clock_is_raised_by_every_part_of_a_file() {
        let high = T + 1000;
        let raise: [fn(&mut Other, u64); 3] = [
            |file, tick| file.notes.last_tick = tick,
            |file, tick| {
                let erased = [(entry(), seen(&[at(B, tick)]))].into();
                file.shared.entries.clear();
                file.shared.erased = erased;
            },
            |file, tick| file.slots = slots(9, tick, 10),
        ];
        for change in raise {
            let mut b = Other::new(B, 1);
            change(&mut b, high);
            let mut vault = example();
            assert_eq!(merge(&mut vault, &[&b]).0, RoundOutcome::Complete);
            assert_eq!(vault.notes.last_tick, high);
        }
        // A file that is skipped raises nothing.
        let mut b = Other::new(B, 1);
        b.notes.last_tick = high;
        let bytes = b.file_for(2, place().0, &key());
        let mut vault = example();
        let round = prepare(&vault, &[(B, &bytes)], None).unwrap();
        finish(&mut vault, round);
        assert_eq!(vault.notes.last_tick, T + 8);
    }

    #[test]
    fn preparing_changes_nothing() {
        let mut vault = example();
        let before = snapshot(&vault);
        let mut b = tagged(B, 3);
        b.notes.known = [(own(), vec![Other::new(own(), 5).known()])].into();
        let round = prepare(&vault, &[(B, &b.file())], Some(&[B])).unwrap();
        assert_eq!(snapshot(&vault), before);
        let to_save = finish(&mut vault, round).2;
        let (old, new) = (own(), vault.device);
        assert_eq!(to_save, ToSave::AsNewDevice { old, new });
        assert!(has(&vault, B));
        assert_ne!(new, old);
    }

    #[test]
    fn round_is_only_for_the_vault_it_was_prepared_from() {
        let env = &mut Machine::at(NOW);
        let b = tagged(B, 1).file();
        let changes: [fn(&mut Vault, &mut Machine); 7] = [
            |vault, env| vault.edit(env, entry(), vec![name("new")]).unwrap(),
            |vault, env| vault.trash(env, entry()).unwrap(),
            |vault, env| drop(vault.save(env).unwrap()),
            |vault, _| vault.notes.uploads.push(upload(1, 1, 1)),
            |vault, _| vault.removed = true,
            |vault, _| vault.device = A,
            |vault, env| {
                let jumped_ms = u64::MAX;
                let report = ClockReport {
                    jumped_ms,
                    ..ClockReport::default()
                };
                vault.check_clock(env, report);
            },
        ];
        for change in changes {
            for apply in [Vault::finish, Vault::stop] {
                let mut vault = example();
                let round = prepare(&vault, &[(B, &b)], None).unwrap();
                change(&mut vault, env);
                let before = snapshot(&vault);
                assert_eq!(apply(&mut vault, round), Err(Error::InvalidValue));
                assert_eq!(snapshot(&vault), before);
            }
        }
        // The same vault, opened again, is still the same.
        let round = prepare(&example(), &[(B, &b)], None).unwrap();
        assert_eq!(example().finish(round), Ok(ToSave::File));
    }

    #[test]
    fn wrong_input_is_refused() {
        let b = tagged(B, 1).file();
        let twice = prepare(&example(), &[(B, &b), (C, &b), (B, b"")], None);
        assert_eq!(twice.err(), Some(Error::InvalidValue));
        let mut vault = example();
        vault.read_only = true;
        let round = prepare(&vault, &[(B, &b)], None);
        assert_eq!(round.err(), Some(Error::ReadOnly));
        // Without random bytes there is no new id.
        let mut b = tagged(B, 1);
        b.notes.known = [(own(), vec![Other::new(own(), 5).known()])].into();
        let env = &mut Machine::at(NOW);
        env.fills = 0;
        let file = b.file();
        let files = [StoredFile {
            device: B,
            bytes: &file,
        }];
        let round = example().prepare_round(env, &files, None, Answers::default());
        assert_eq!(round.err(), Some(Error::RandomFailed));
    }

    /// The latest date alone does not cause a new file.
    #[test]
    fn round_without_files_notes_only_the_date() {
        let mut vault = example();
        let env = &mut Machine::at(NOW + 5);
        let round = vault.prepare_round(env, &[], None, Answers::default());
        let result = finish(&mut vault, round.unwrap());
        assert_eq!(result, (RoundOutcome::Complete, vec![], ToSave::Nothing));
        assert_eq!(vault.notes.latest_date, NOW + 5);
        assert_eq!(env.reads.get(), 1);
        assert!(!vault.needs_saving());

        // What was changed before is still to be saved.
        vault.edit(env, entry(), vec![name("new")]).unwrap();
        let round = prepare(&vault, &[], None).unwrap();
        assert_eq!(finish(&mut vault, round).2, ToSave::File);
    }

    /// The notes can stay as they are, if they know a newer file that lists this one.
    #[test]
    fn every_change_of_contents_or_slots_is_saved() {
        let same = Other::new(B, 1);
        let mut other_slots = same.clone();
        other_slots.slots = slots(9, 5, 10);
        for (b, to_save) in [
            (same, ToSave::Nothing),
            (other_slots, ToSave::File),
            (tagged(B, 1), ToSave::File),
        ] {
            let mut newer = Other::new(B, 2).known();
            newer.recent = vec![Upload {
                sequence: 1,
                short_fingerprint: short_of(&b.file()),
                tick: 0,
            }];
            let mut vault = example();
            vault.notes.known = [(B, vec![newer])].into();
            assert_eq!(merge(&mut vault, &[&b]).2, to_save);
        }
    }

    // Step 2.

    #[test]
    fn each_file_that_cannot_be_merged_is_reported() {
        let b = tagged(B, 1);
        let good = b.file();
        let changed = |at: usize, byte: u8| {
            let mut file = good.clone();
            file[at] = byte;
            file
        };
        let body = |min_reader, body: &Value| {
            let header = NewHeader {
                min_reader,
                vault: place().0,
                device: B,
                sequence: 1,
                slots: example_slots(),
            };
            let env = &mut Machine::at(0);
            seal_file(env, &header, &key(), &encode(body).unwrap()).unwrap()
        };
        let empty = || Value::Array(vec![]);
        let notes = Value::Map(vec![(1, empty()), (2, empty()), (3, empty())]);
        let newer = Value::Map(vec![
            (1, empty()),
            (2, empty()),
            (3, empty()),
            (4, empty()),
            (5, notes),
            (6, empty()),
        ]);
        let other_key = VaultKey::from_bytes(&[7; 32]).unwrap();
        let c = Other::new(C, 1).file();
        const LARGE: usize = MAX_UPLOAD_BYTES + 1;
        const HUGE: usize = MAX_LOCAL_FILE_BYTES + 1;
        let large = |start: &[u8], length| {
            let mut file = start.to_vec();
            file.resize(length, 0);
            file
        };
        let mut genuine_but_large = b.clone();
        let filler = Field::Single(at(B, 1), Value::Bytes(vec![7; MAX_UPLOAD_BYTES]));
        genuine_but_large.shared.settings.insert(99, filler);
        let genuine_but_large = genuine_but_large.file();
        let (unreadable, not_recognised, newer_version) = (
            Report::Unreadable(B),
            Report::NotRecognised(B),
            Report::NeedsNewerVersion(B),
        );
        for (bytes, report) in [
            (vec![], unreadable),
            (good[..1000].to_vec(), unreadable),
            (changed(0, b'X'), unreadable),
            (changed(good.len() - 1, !good[good.len() - 1]), unreadable),
            // The minimum reader version and the sequence are authenticated.
            (changed(40, 2), unreadable),
            (changed(38, 9), unreadable),
            (c, unreadable),
            (b.file_for(1, VaultId([7; 16]), &key()), unreadable),
            (b.file_for(1, place().0, &other_key), unreadable),
            (body(1, &Value::Null), unreadable),
            (changed(4, 1), not_recognised),
            (changed(5, 3), not_recognised),
            (changed(6, 2), not_recognised),
            (body(1, &newer), newer_version),
            (b.file_for(2, place().0, &key()), newer_version),
            // Its contents do not matter.
            (body(2, &Value::Null), newer_version),
            // Over the size of an upload, only the first 7 bytes matter.
            (genuine_but_large, not_recognised),
            (large(&changed(4, 1)[..6], LARGE), not_recognised),
            (large(&changed(6, 2)[..7], LARGE), not_recognised),
            (large(&good[..7], LARGE), not_recognised),
            (large(b"X3PV\0\0\x02", LARGE), unreadable),
            (large(&changed(5, 3), HUGE), not_recognised),
            (large(&good, HUGE), not_recognised),
        ] {
            let mut vault = example();
            let n = tagged(N, 1).file();
            let files = [(B, &bytes[..]), (N, &n)];
            let round = prepare(&vault, &files, None).unwrap();
            let (outcome, reports, to_save) = finish(&mut vault, round);
            assert_eq!(outcome, RoundOutcome::Complete);
            assert_eq!(reports, [report]);
            // The others are merged.
            assert_eq!(to_save, ToSave::File);
            assert!(has(&vault, N) && !has(&vault, B));
            assert_eq!(vault.notes.known.keys().collect::<Vec<_>>(), [&N]);
            assert!(!vault.is_read_only());
        }
    }

    #[test]
    fn moved_notices_are_reported_once() {
        let mut files = [A, B, C, N].map(|device| Other::new(device, 1));
        files[0].notes.moved = Some((1, 7));
        files[1].notes.moved = Some((1, 7));
        files[2].notes.moved = Some((2, 5));
        // Only the notice of a genuine file counts.
        files[3].notes.moved = Some((1, 1));
        let bytes: Vec<_> = files.iter().map(Other::file).collect();
        let mut forged = bytes[3].clone();
        forged[200] ^= 1;
        let mut vault = example();
        let files = [
            (A, &bytes[0][..]),
            (B, &bytes[1]),
            (C, &bytes[2]),
            (N, &forged),
        ];
        let round = prepare(&vault, &files, None).unwrap();
        let moved = |device, kind, date_ms| Report::Moved {
            device,
            kind,
            date_ms,
        };
        assert_eq!(
            finish(&mut vault, round).1,
            [
                Report::Unreadable(N),
                moved(A, 1, 7),
                moved(B, 1, 7),
                moved(C, 2, 5)
            ]
        );
        assert_eq!(vault.notes.moved, None);
    }

    // Steps 1, 3 and 4.

    /// The first example of step 3, where D is C here.
    #[test]
    fn newer_files_of_a_removed_device_are_ignored() {
        let mut b = tagged(B, 4);
        mark(&mut b.shared, C, 7, 100);
        for (sequence, is_merged) in [(7, true), (8, false), (9, false)] {
            let c = tagged(C, sequence);
            // The mark comes in the same round, or is in the vault already.
            for before in [false, true] {
                let mut vault = example();
                if before {
                    merge(&mut vault, &[&b]);
                }
                let (outcome, reports, _) = merge(&mut vault, &[&c, &b]);
                assert_eq!(outcome, RoundOutcome::Complete);
                let changed = [Report::RemovedDeviceChanged(C)];
                assert_eq!(reports, changed[usize::from(is_merged)..]);
                assert!(vault.shared.is_removed(C) && has(&vault, B));
                assert_eq!(has(&vault, C), is_merged, "{sequence}");
                assert_eq!(vault.notes.known.contains_key(&C), is_merged);
            }
        }

        // The vault has a mark with 7, and B brings one with 9.
        let mut vault = example();
        mark(&mut vault.shared, C, 7, 100);
        mark(&mut b.shared, C, 9, 200);
        let c = tagged(C, 9);
        merge(&mut vault, &[&b, &c]);
        assert_eq!(vault.shared.removal(C).unwrap().sequence, 9);
        assert!(!has(&vault, C));
        merge(&mut vault, &[&b, &c]);
        assert!(has(&vault, C));
    }

    #[test]
    fn greater_mark_stays_although_the_other_one_is_later() {
        // A's file is dropped, so only its mark comes in.
        let mut a = tagged(A, 2);
        mark(&mut a.shared, C, 7, 200);
        let mut vault = example();
        mark(&mut vault.shared, C, 9, 100);
        mark(&mut vault.shared, A, 1, 300);
        merge(&mut vault, &[&a]);
        assert!(!has(&vault, A));
        let mark = vault.shared.removal(C).unwrap();
        assert_eq!((mark.sequence, mark.date_ms), (9, 100));
    }

    /// The second example of step 3: A removed B, and B removed A later.
    #[test]
    fn earliest_removal_wins() {
        let mut a = tagged(A, 5);
        mark(&mut a.shared, B, 7, 100);
        let mut b = tagged(B, 8);
        mark(&mut b.shared, A, 4, 150);
        let mut vault = example();
        let (outcome, reports, _) = merge(&mut vault, &[&a, &b]);
        let changed = vec![Report::RemovedDeviceChanged(B)];
        assert_eq!(
            (outcome, reports),
            (RoundOutcome::Complete, changed.clone())
        );
        assert!(has(&vault, A) && !has(&vault, B));
        assert!(vault.shared.is_removed(B) && !vault.shared.is_removed(A));

        // With the same date, the smaller device id decides: A is removed.
        mark(&mut b.shared, A, 4, 100);
        let mut vault = example();
        merge(&mut vault, &[&a, &b]);
        assert!(!has(&vault, A) && has(&vault, B));
        assert!(vault.shared.is_removed(A) && !vault.shared.is_removed(B));

        // This device removed B first, and stays.
        let mut vault = example();
        mark(&mut vault.shared, B, 7, 100);
        b.shared.clear_removal(A);
        mark(&mut b.shared, own(), 4, 150);
        assert_eq!(merge(&mut vault, &[&b]).1, changed);
        assert!(!vault.is_removed() && !has(&vault, B));

        // This device removed A, but A's removal was earlier.
        let mut vault = example();
        mark(&mut vault.shared, A, 4, 150);
        a.shared.clear_removal(B);
        mark(&mut a.shared, own(), 7, 100);
        let (outcome, reports, _) = merge(&mut vault, &[&a]);
        assert_eq!(outcome, RoundOutcome::Removed);
        assert_eq!(reports, [Report::RemovedHere]);
    }

    /// The marks of this vault always count, and a mark counts even if its file is
    /// dropped by a later one.
    #[test]
    fn marks_count_although_their_file_is_dropped() {
        let mut vault = example();
        mark(&mut vault.shared, A, 4, 500);
        let mut a = tagged(A, 5);
        mark(&mut a.shared, B, 7, 100);
        let b = tagged(B, 8);
        merge(&mut vault, &[&a, &b]);
        assert!(!has(&vault, A) && !has(&vault, B));
        assert!(vault.shared.is_removed(A) && vault.shared.is_removed(B));
        // Field 4 only: B had no record before.
        assert_eq!(vault.shared.devices[&B.0[..]].len(), 1);
        assert_eq!(vault.notes.known.len(), 0);
    }

    #[test]
    fn dropped_file_that_nobody_knows_is_reported() {
        let mut c = tagged(C, 8);
        c.notes.uploads = vec![Upload {
            sequence: 7,
            short_fingerprint: [7; 8],
            tick: 1,
        }];
        let changed = Report::RemovedDeviceChanged(C);
        let mut later = Other::new(C, 9);
        later.notes.uploads = vec![Upload {
            sequence: 8,
            short_fingerprint: short_of(&c.file()),
            tick: 1,
        }];
        let backup = Known {
            sequence: 0,
            ..c.known()
        };
        for (what, known, reports) in [
            ("nobody", None, vec![changed]),
            ("an older file", Some(tagged(C, 6).known()), vec![changed]),
            ("it", Some(c.known()), vec![]),
            ("a later file", Some(later.known()), vec![]),
            ("a backup of it", Some(backup), vec![]),
        ] {
            let mut b = tagged(B, 4);
            mark(&mut b.shared, C, 7, 100);
            let known = known.map(|known| (C, vec![known]));
            b.notes.known = known.into_iter().collect();
            let mut vault = example();
            // Also in the next round, and with a mark that is in the vault already.
            for _ in 0..2 {
                let (outcome, given, _) = merge(&mut vault, &[&b, &c]);
                assert_eq!((outcome, given), (RoundOutcome::Complete, reports.clone()));
                assert!(!has(&vault, C), "{what}");
            }

            // What a dropped file knows does not count.
            let mut vault = example();
            mark(&mut vault.shared, B, 1, 500);
            let both = vec![Report::RemovedDeviceChanged(B), changed];
            assert_eq!(merge(&mut vault, &[&b, &c]).1, both, "{what}");
        }
    }

    #[test]
    fn user_can_have_the_late_file_of_a_removed_device_merged() {
        let mut b = tagged(B, 4);
        mark(&mut b.shared, C, 7, 100);
        let c = tagged(C, 8);
        for before in [false, true] {
            let mut vault = example();
            if before {
                merge(&mut vault, &[&b]);
            }
            // The answer is for one device.
            let (_, reports, _) = merge_with(&mut vault, &[&b, &c], trusting(B));
            assert_eq!(reports, [Report::RemovedDeviceChanged(C)]);
            assert!(!has(&vault, C));
            let (outcome, reports, to_save) = merge_with(&mut vault, &[&b, &c], trusting(C));
            assert_eq!((outcome, reports), (RoundOutcome::Complete, vec![]));
            assert_eq!(to_save, ToSave::File);
            assert!(has(&vault, C));
            assert!(vault.notes.knows(C, short_of(&c.file())));
            assert_eq!(vault.shared.removal(C).unwrap().sequence, 7);
            // From then on it is known, and no answer is needed.
            assert_eq!(merge(&mut vault, &[&b, &c]).1, []);
        }
    }

    /// This device removed B at date 100. B's file is merged, but its marks from after that
    /// date do not count, as if it was dropped.
    #[test]
    fn later_marks_in_a_late_file_do_not_count() {
        let mut b = tagged(B, 8);
        mark(&mut b.shared, own(), 1, 150);
        mark(&mut b.shared, A, 4, 150);
        mark(&mut b.shared, C, 4, 50);
        let mut vault = example();
        mark(&mut vault.shared, B, 7, 100);
        let (a, c) = (tagged(A, 5), tagged(C, 5));
        let files = [&a, &b, &c];
        let (outcome, reports, _) = merge_with(&mut vault, &files, trusting(B));
        let changed = vec![Report::RemovedDeviceChanged(C)];
        assert_eq!((outcome, reports), (RoundOutcome::Complete, changed));
        assert!(has(&vault, A) && has(&vault, B) && !has(&vault, C));
        assert!(!vault.is_removed() && !vault.shared.is_removed(A));
        assert!(vault.shared.is_removed(B) && vault.shared.is_removed(C));
    }

    /// The question about a large removal comes after the one about the device.
    #[test]
    fn answer_about_a_removed_device_stays_until_the_round_is_complete() {
        let mut vault = example();
        mark(&mut vault.shared, B, 7, 100);
        let entry = vault.shared.entries[&entry()].clone();
        let entries = (1..=10).map(|number| (EntryId([number; 16]), entry.clone()));
        vault.shared.entries = entries.collect();
        let mut b = tagged(B, 8);
        b.shared.entries.clone_from(&vault.shared.entries);
        for number in 1..=10 {
            b.shared.trash(EntryId([number; 16]), 1000).unwrap();
        }
        let file = b.file();
        let files = [(B, &file[..])];

        let mut round = prepare_with(&vault, &files, None, trusting(B)).unwrap();
        let RoundOutcome::Ask(shown) = round.outcome().clone() else {
            panic!("no question");
        };
        assert_eq!(round.reports().count(), 0);
        let mut answers = round.take_answers().unwrap();
        vault.stop(round).unwrap();
        answers.add(&shown, Answer::Accept);

        // Another tab has asked something, so this round waits.
        let mut round = prepare_with(&vault, &files, None, answers).unwrap();
        assert_eq!(*round.outcome(), RoundOutcome::Complete);
        assert!(round.take_answers().is_none());
        vault.leave_round(&mut round);
        let answers = round.take_answers().unwrap();
        assert!(!has(&vault, B));

        let mut round = prepare_with(&vault, &files, None, answers).unwrap();
        vault.apply_round(&mut round);
        assert!(has(&vault, B) && round.take_answers().is_none());
    }

    #[test]
    fn mark_for_the_device_of_its_own_file_is_ignored() {
        let mut b = tagged(B, 5);
        mark(&mut b.shared, B, 4, 100);
        let mut ours = tagged(own(), 1);
        mark(&mut ours.shared, own(), 1, 100);
        let mut vault = example();
        vault.notes.uploads = vec![Upload {
            sequence: 1,
            short_fingerprint: short_of(&ours.file()),
            tick: 1,
        }];
        let (outcome, reports, _) = merge(&mut vault, &[&b, &ours]);
        assert_eq!((outcome, reports), (RoundOutcome::Complete, vec![]));
        assert!(has(&vault, B) && has(&vault, own()));
        assert_eq!(vault.shared.removals().count(), 0);
    }

    #[test]
    fn removed_device_saves_only_that() {
        let mut b = tagged(B, 1);
        mark(&mut b.shared, own(), 1, 100);
        // Without the removal, this device would take a new id.
        b.notes.known = [(own(), vec![Other::new(own(), 5).known()])].into();
        let mut vault = example();
        vault.notes.uploaded = Some((1, [0; 32]));
        let mut before = snapshot(&vault);
        let round = prepare(&vault, &[(B, &b.file())], Some(&[B])).unwrap();
        assert_eq!(snapshot(&vault), before);
        let (outcome, reports, to_save) = finish(&mut vault, round);
        assert_eq!(outcome, RoundOutcome::Removed);
        assert_eq!(reports, [Report::RemovedHere]);
        assert!(vault.is_removed());
        assert_eq!(to_save, ToSave::State(state_to_save(&vault)));
        assert_eq!(
            vault.needs_upload(&Machine::at(NOW)),
            Ok(UploadNeed::Removed)
        );
        before.removed = true;
        before.to_confirm = Some(state_to_save(&vault));
        assert_eq!(snapshot(&vault), before);

        // From then on, every round stops at once.
        let mut saved = example_saved();
        saved.state = state_to_save(&vault);
        vault.confirm_saved(&saved).unwrap();
        let c = tagged(C, 1);
        let result = merge(&mut vault, &[&c]);
        let stopped = (
            RoundOutcome::Removed,
            vec![Report::RemovedHere],
            ToSave::Nothing,
        );
        assert_eq!(result, stopped);
        let mut vault = example();
        mark(&mut vault.shared, own(), 1, 100);
        assert_eq!(merge(&mut vault, &[&c]), stopped);
        assert!(!has(&vault, C));
    }

    // Step 6 and missing files.

    #[test]
    fn older_and_different_files_are_reported_and_merged() {
        // This device or another one knows B's file 7, which lists file 5.
        let mut newer = Other::new(B, 7);
        let b = tagged(B, 5);
        newer.notes.uploads = vec![Upload {
            sequence: 5,
            short_fingerprint: short_of(&b.file()),
            tick: 0,
        }];
        let mut different = Other::new(B, 5);
        different
            .shared
            .settings
            .insert(99, Field::Mark(Value::Null));
        for (known, report) in [
            (newer.known(), Some(Report::OlderThanKnown(B))),
            (different.known(), Some(Report::DifferentThanKnown(B))),
            (b.known(), None),
            (Other::new(B, 4).known(), None),
        ] {
            let mut vault = example();
            vault.notes.known = [(B, vec![known.clone()])].into();
            assert_eq!(merge(&mut vault, &[&b]).1, Vec::from_iter(report));
            assert!(has(&vault, B));
            // Its files come before and after that of B.
            for device in [A, C] {
                let mut other = Other::new(device, 1);
                other.notes.known = [(B, vec![known.clone()])].into();
                let mut vault = example();
                assert_eq!(merge(&mut vault, &[&b, &other]).1, Vec::from_iter(report));
                assert!(has(&vault, B));
            }
        }
        // A backup is no known file, whatever it lists.
        let mut backup = newer.known();
        backup.sequence = 0;
        let mut vault = example();
        vault.notes.known = [(B, vec![backup])].into();
        assert_eq!(merge(&mut vault, &[&b]).1, []);
        // The first that applies: an older file is not also a different one.
        let mut vault = example();
        let mut known = vec![newer.known(), different.known()];
        known.sort_by_key(|file| file.short_fingerprint);
        vault.notes.known = [(B, known)].into();
        assert_eq!(merge(&mut vault, &[&b]).1, [Report::OlderThanKnown(B)]);
    }

    /// The older file of a removed device stays in storage, and nobody can do anything
    /// about that. Another file with the same sequence can hold edits of a copy.
    #[test]
    fn older_file_of_a_removed_device_is_not_reported() {
        let b = tagged(B, 5);
        let known = |sequence, number| Known {
            sequence,
            short_fingerprint: [number; 8],
            latest_date: 0,
            recent: vec![],
        };
        let different = Report::DifferentThanKnown(B);
        for (files, reports) in [
            (vec![known(7, 1)], vec![]),
            (vec![known(5, 1)], vec![different]),
            // The greater sequence does not hide it.
            (vec![known(5, 1), known(7, 2)], vec![different]),
        ] {
            // The mark is in the vault, or comes with the file of C.
            for before in [true, false] {
                let mut vault = example();
                vault.notes.known = [(B, files.clone())].into();
                let mut c = Other::new(C, 1);
                let shared = if before {
                    &mut vault.shared
                } else {
                    &mut c.shared
                };
                mark(shared, B, 5, 100);
                assert_eq!(merge(&mut vault, &[&b, &c]).1, reports);
                assert!(has(&vault, B));
            }
        }
    }

    /// The example of "Older and missing files", and then storage gives it again.
    #[test]
    fn old_file_without_news_changes_nothing() {
        let (mut world, mut a) = World::new();
        let mut b = world.join();
        let old = world.stored[&b.device].clone();
        b.edit(&world.env, entry(), vec![name("new")]).unwrap();
        world.upload(&mut b);
        world.sync(&mut a);
        let before = snapshot(&a);
        let new = world.stored.insert(b.device, old);
        let report = Report::OlderThanKnown(b.device);
        assert_eq!(world.round(&mut a), (vec![report], ToSave::Nothing));
        assert_eq!(snapshot(&a), before);
        world.stored.insert(b.device, new.unwrap());
        assert_eq!(world.round(&mut a), (vec![], ToSave::Nothing));
    }

    #[test]
    fn known_files_that_are_not_in_storage_are_missing() {
        let mut b = Other::new(B, 1);
        b.notes.known = [
            (A, vec![Other::new(A, 3).known()]),
            (C, vec![Other::new(C, 3).known()]),
        ]
        .into();
        let file = b.file();
        let files = [(B, &file[..])];
        let reports = |vault: &Vault, listed: Option<&[DeviceId]>| {
            let round = prepare(vault, &files, listed).unwrap();
            round.reports().collect::<Vec<_>>()
        };
        let mut vault = example();
        vault.notes.known = [(N, vec![Other::new(N, 1).known()])].into();
        assert_eq!(reports(&vault, None), []);
        assert_eq!(reports(&vault, Some(&[A, B, C, N, own()])), []);
        let missing = [A, C, N].map(Report::Missing);
        assert_eq!(reports(&vault, Some(&[B, own()])), missing);
        // A removed device is not missed, also if this round brings the mark.
        mark(&mut vault.shared, N, 1, 100);
        assert_eq!(reports(&vault, Some(&[B, own()])), missing[..2]);
        mark(&mut b.shared, A, 3, 100);
        let round = prepare(&vault, &[(B, &b.file())], Some(&[B, own()])).unwrap();
        assert_eq!(round.reports().collect::<Vec<_>>(), [Report::Missing(C)]);
    }

    // Step 7.

    /// The vault after its files 2 and 3, of which notes 7 has the last one, and what
    /// is saved.
    fn uploaded_twice() -> (Vault, Saved, [Vec<u8>; 2]) {
        let (mut world, mut vault) = World::new();
        let first = world.stored[&own()].clone();
        vault.edit(&world.env, entry(), vec![name("new")]).unwrap();
        let saved = world.upload(&mut vault);
        let files = [first, saved.file.clone()];
        (vault, saved, files)
    }

    #[test]
    fn own_file_decides_about_the_last_upload() {
        let (vault, saved, [first, last]) = uploaded_twice();
        let had = vault.notes.uploaded;
        assert_eq!(had.unwrap().0, 3);
        let mut damaged = last.clone();
        damaged[300] ^= 1;
        let mut later_format = last.clone();
        later_format[5] = 3;
        let newer = Other {
            sequence: 3,
            notes: vault.notes.clone(),
            ..Other::new(own(), 3)
        };
        let newer = newer.file_for(2, place().0, &key());

        let all: &[DeviceId] = &[own()];
        let no_file: &[u8] = &[];
        for (what, file, listed, reports, stays) in [
            ("last upload", Some(&last[..]), Some(all), vec![], true),
            ("last upload, no list", Some(&last), None, vec![], true),
            (
                "not in storage",
                None,
                Some(&[][..]),
                vec![Report::Missing(own())],
                false,
            ),
            (
                "not in the list",
                Some(&last),
                Some(&[B]),
                vec![Report::Missing(own())],
                false,
            ),
            ("not downloaded", None, Some(all), vec![], true),
            ("no list", None, None, vec![], true),
            (
                "older",
                Some(&first),
                Some(all),
                vec![Report::StorageWentBack],
                false,
            ),
            (
                "damaged",
                Some(&damaged),
                Some(all),
                vec![Report::Unreadable(own())],
                false,
            ),
            (
                "empty",
                Some(no_file),
                Some(all),
                vec![Report::Unreadable(own())],
                false,
            ),
            (
                "later format",
                Some(&later_format),
                Some(all),
                vec![Report::NotRecognised(own())],
                true,
            ),
            (
                "later version",
                Some(&newer),
                Some(all),
                vec![Report::NeedsNewerVersion(own())],
                true,
            ),
        ] {
            let mut vault = open(&Machine::at(NOW), &saved).unwrap();
            assert_eq!(vault.notes.uploaded, had);
            let files: Vec<_> = file.into_iter().map(|file| (own(), file)).collect();
            let round = prepare(&vault, &files, listed).unwrap();
            let (outcome, given, to_save) = finish(&mut vault, round);
            assert_eq!(outcome, RoundOutcome::Complete);
            assert_eq!(given, reports, "{what}");
            assert_eq!(vault.notes.uploaded, had.filter(|_| stays), "{what}");
            let env = &mut Machine::at(NOW + 24 * HOUR);
            if stays {
                assert_eq!(to_save, ToSave::Nothing, "{what}");
                assert_eq!(vault.needs_upload(env), Ok(UploadNeed::No), "{what}");
            } else {
                assert_eq!(to_save, ToSave::File, "{what}");
                let saved = vault.save(env).unwrap();
                // It is still so after a restart.
                let opened = open(&Machine::at(NOW), &saved).unwrap();
                for vault in [&vault, &opened] {
                    assert_eq!(vault.needs_upload(env), Ok(UploadNeed::Now), "{what}");
                }
            }
            assert!(!vault.notes.known.contains_key(&own()));
        }
    }

    #[test]
    fn own_file_is_only_missed_after_an_upload() {
        let mut vault = example();
        let round = prepare(&vault, &[], Some(&[])).unwrap();
        let result = finish(&mut vault, round);
        assert_eq!(result, (RoundOutcome::Complete, vec![], ToSave::Nothing));
    }

    /// The example of step 7, and the upload whose reply was lost.
    #[test]
    fn upload_without_a_reply_is_found_in_storage() {
        let (mut world, mut vault) = World::new();
        let env = &mut world.env;
        vault.edit(env, entry(), vec![name("new")]).unwrap();
        let sealed = vault.save(env).unwrap();
        vault.start_upload(&sealed);
        world.stored.insert(own(), sealed.file.clone());
        assert_eq!(vault.needs_upload(&world.env), Ok(UploadNeed::Now));
        let digest = content_digest(&vault.shared, &vault.slots).unwrap();

        // Only this one was started.
        let before = vault.notes.clone();
        assert_eq!(world.round(&mut vault), (vec![], ToSave::File));
        assert_eq!(vault.notes.uploaded, Some((3, digest)));
        vault.save(&mut world.env).unwrap();
        assert_eq!(vault.needs_upload(&world.env), Ok(UploadNeed::No));

        // Another upload was started after it, and failed.
        vault.notes = before;
        vault
            .edit(&world.env, entry(), vec![name("newer")])
            .unwrap();
        let sealed = vault.save(&mut world.env).unwrap();
        vault.start_upload(&sealed);
        assert_eq!(vault.notes.uploaded.unwrap().0, 2);
        assert_eq!(world.round(&mut vault), (vec![], ToSave::File));
        assert_eq!(vault.notes.uploaded, None);
        assert_eq!(vault.device, own());
    }

    #[test]
    fn arrived_upload_starts_the_repeats_again() {
        let (_, mut saved, [first, last]) = uploaded_twice();
        let finished = saved.state.last_finished.unwrap();
        saved.state.last_finished = Some(FinishedUpload {
            repeats: 3,
            ..finished
        });
        let env = &Machine::at(NOW);
        let mut vault = open(env, &saved).unwrap();
        let round = prepare(&vault, &[(own(), &last)], None).unwrap();
        let (.., to_save) = finish(&mut vault, round);
        assert_eq!(vault.last_finished, Some(finished));
        assert_eq!(to_save, ToSave::State(state_to_save(&vault)));

        let mut vault = open(env, &saved).unwrap();
        let round = prepare(&vault, &[(own(), &first)], None).unwrap();
        finish(&mut vault, round);
        assert_eq!(vault.last_finished.unwrap().repeats, 3);
    }

    // What a round changes for the user.

    #[test]
    fn replaced_password_and_kit_are_reported() {
        let password = |device, date_ms| Report::PasswordChanged { device, date_ms };
        let kit = |device, date_ms| Report::KitChanged { device, date_ms };
        // The tick 1 is that of the password slot in the example, and 2 that of the kit.
        for (what, kind, stamp, reports) in [
            ("password", 1, at(B, T + 65_536), vec![password(B, NOW + 1)]),
            ("kit", 2, at(B, T + 65_535), vec![kit(B, NOW)]),
            ("older password", 1, at(B, T), vec![]),
            ("older kit", 2, at(B, T + 1), vec![]),
            // Of a copy of this device, or its own file.
            (
                "own password",
                1,
                at(own(), T + 2),
                vec![password(own(), NOW)],
            ),
        ] {
            let mut b = tagged(B, 1);
            b.slots = replaced(kind, stamp);
            let mut vault = example();
            let (_, given, _) = merge(&mut vault, &[&b]);
            assert_eq!(given, reports, "{what}");
            assert_eq!(vault.slots == b.slots, !reports.is_empty(), "{what}");
            assert_eq!(merge(&mut vault, &[&b]).1, [], "{what}");
        }

        // Two devices changed them, and storage has both. Only what is left counts.
        let (mut b, mut c) = (tagged(B, 1), tagged(C, 1));
        b.slots = replaced(1, at(B, T + 65_536));
        c.slots = replaced(1, at(C, T + 3 * 65_536)).merge(&replaced(2, at(C, T + 65_536)));
        let mut vault = example();
        let (_, reports, _) = merge(&mut vault, &[&b, &c]);
        assert_eq!(reports, [password(C, NOW + 3), kit(C, NOW + 1)]);

        // With a new stamp alone, nothing opens them any more.
        let mut slots = example_slots().to_bytes();
        for slot in [0, 37 + 185] {
            slots[slot + 17..][..8].clone_from_slice(&(T + 65_536).to_be_bytes());
        }
        b.slots = Slots::from_bytes(&slots).unwrap();
        let mut vault = example();
        let (_, reports, _) = merge(&mut vault, &[&b]);
        assert_eq!(reports, [password(own(), NOW + 1), kit(own(), NOW + 1)]);
        let kit_slot = b.slots.recovery().unwrap();
        let opened = unwrap_recovery(place().0, kit_slot, &code());
        assert_eq!(opened.err(), Some(Error::Damaged));

        // From a normal kit to a strict one, and to another strict one.
        let strict = |tick| {
            let mut slots = example_slots();
            let env = &mut Machine::at(NOW);
            slots
                .set_recovery(env, place().0, at(B, tick), None, with_lock(&key()))
                .unwrap();
            slots
        };
        for (sequence, reports) in [(2, vec![kit(B, NOW + 2)]), (3, vec![])] {
            let mut b = tagged(B, sequence);
            b.slots = strict(T + sequence * 65_536);
            assert_eq!(merge(&mut vault, &[&b]).1, reports);
            assert_eq!(vault.slots.recovery(), b.slots.recovery());
        }

        // The same stamp with other contents: a copy of this device made it.
        let mut slots = example_slots().to_bytes();
        slots[37 + 184] = 0xff;
        b.slots = Slots::from_bytes(&slots).unwrap();
        let (_, reports, _) = merge(&mut example(), &[&b]);
        assert_eq!(reports, [password(own(), NOW)]);
    }

    /// A has erased the entry of the example, and did not know the edit of B.
    #[test]
    fn erased_entry_that_comes_back_is_reported() {
        let env = &Machine::at(NOW + 1);
        let mut a = tagged(A, 1);
        a.shared.trash(entry(), 1000).unwrap();
        a.shared.erase(entry()).unwrap();
        let mut b = tagged(B, 1);
        let changed = b.shared.entries.get_mut(&entry()).unwrap();
        changed.included.add(&at(B, 1));
        let mut both = tagged(B, 1);
        both.shared = a.shared.merge(&b.shared);
        for files in [&[&b][..], &[&both], &[&a, &b]] {
            let mut vault = example();
            merge(&mut vault, &[&a]);
            assert_eq!(vault.list(), []);
            let back = Report::EntryCameBack(entry());
            assert_eq!(merge(&mut vault, files).1, [back]);
            assert_eq!(merge(&mut vault, files).1, []);
            assert_eq!(vault.list().len(), 1);
        }

        // Here it was never gone.
        let mut vault = example();
        vault.edit(env, entry(), vec![name("unseen")]).unwrap();
        assert_eq!(merge(&mut vault, &[&a]).1, []);
        assert_eq!(vault.list().len(), 1);

        // Not one that is new, erased for good, or out of the trash again.
        let mut vault = example();
        let mut c = tagged(C, 1);
        let new = c.shared.entries[&entry()].clone();
        c.shared.entries.insert(EntryId([1; 16]), new);
        assert_eq!(merge(&mut vault, &[&c]).1, []);
        assert_eq!(merge(&mut vault, &[&a]).1, []);
        assert_eq!(vault.list().len(), 1);
        let mut vault = example();
        vault.trash(env, entry()).unwrap();
        let mut c = tagged(C, 1);
        let changed = c.shared.entries.get_mut(&entry()).unwrap();
        changed.included.add(&at(C, 1));
        assert_eq!(merge(&mut vault, &[&c]).1, []);
        assert_eq!(vault.list()[0].in_trash, None);
    }

    /// These change nothing, so the user keeps the password and sees no entry.
    #[test]
    fn unfinished_round_does_not_report_changes() {
        let env = &Machine::at(NOW + 1);
        let mut vault = example();
        vault.trash(env, entry()).unwrap();
        vault.erase(env, entry()).unwrap();
        let mut b = tagged(B, 1);
        let changed = b.shared.entries.get_mut(&entry()).unwrap();
        changed.included.add(&at(B, 1));
        let entry = changed.clone();
        b.slots = replaced(1, at(B, T + 65_536)).merge(&replaced(2, at(B, T + 65_536)));
        mark(&mut b.shared, C, 1, 100);
        let (file, late) = (b.file(), tagged(C, 2).file());
        let files = [(B, &file[..]), (C, &late[..])];
        let round = prepare(&vault, &files, None).unwrap();
        assert_eq!(round.reports().count(), 4);

        // The round waits.
        let mut round = prepare(&vault, &files, None).unwrap();
        vault.leave_round(&mut round);
        let left: Vec<_> = round.reports().collect();
        assert_eq!(left, [Report::RemovedDeviceChanged(C)]);
        // Something else is saved.
        let mut round = prepare(&vault, &files, None).unwrap();
        let refused = vault.finish_round(&mut round, None);
        assert_eq!(refused, Err(Error::SavedVaultChanged));
        let left: Vec<_> = round.reports().collect();
        assert_eq!(left, [Report::RemovedDeviceChanged(C)]);

        // It is refused, or it asks.
        let mut full = b.clone();
        full.slots = b.slots.merge(&slots(9, 1, 200 * 1024));
        let mut fuller = tagged(A, 1);
        fuller.slots = slots(8, 1, 200 * 1024);
        let (outcome, reports, _) = merge(&mut vault, &[&full, &fuller]);
        assert_eq!(outcome, RoundOutcome::Refused(Error::TooLarge));
        assert_eq!(reports, []);
        for number in 1..=10 {
            let id = EntryId([number; 16]);
            vault.shared.entries.insert(id, entry.clone());
            b.shared.erased.insert(id, entry.included.clone());
        }
        let (outcome, reports, _) = merge(&mut vault, &[&b]);
        assert!(matches!(outcome, RoundOutcome::Ask(_)));
        assert_eq!(reports, []);
    }

    // What a round leaves behind that does not get to its end.

    /// A complete round has to wait if another one of this vault has a question.
    #[test]
    fn stopped_round_leaves_only_what_it_found_out_about_the_upload() {
        let (vault, mut saved, [first, last]) = uploaded_twice();
        let had = vault.notes.uploaded;
        let state = saved.state;
        let mut finished = state.last_finished.unwrap();
        finished.repeats = 4;
        saved.state.last_finished = Some(finished);
        let mut copied = tagged(B, 1);
        copied.notes.known = [(own(), vec![Other::new(own(), 9).known()])].into();
        let (b, copied) = (tagged(B, 1).file(), copied.file());
        let env = &Machine::at(NOW);
        for (files, reports, uploaded, to_save) in [
            ([(own(), &last), (B, &b)], 0, had, ToSave::State(state)),
            ([(own(), &first), (B, &b)], 1, None, ToSave::File),
            // This device is a copy, but does not take the new id yet.
            ([(own(), &last), (B, &copied)], 0, None, ToSave::File),
        ] {
            let mut vault = open(env, &saved).unwrap();
            let mut expected = snapshot(&vault);
            let files = files.map(|(device, file)| (device, &file[..]));
            let round = prepare(&vault, &files, None).unwrap();
            assert_eq!(*round.outcome(), RoundOutcome::Complete);
            assert_eq!(round.reports().count(), reports);
            assert_eq!(vault.stop(round), Ok(to_save));

            if uploaded.is_some() {
                expected.last_finished = state.last_finished;
                expected.to_confirm = Some(state);
            }
            expected.notes.uploaded = uploaded;
            expected.unsaved = to_save == ToSave::File;
            assert_eq!(snapshot(&vault), expected);
        }
    }

    /// It has to start again from reading storage.
    #[test]
    fn stopped_round_is_not_finished_later() {
        let (mut vault, saved) = (example(), example_saved());
        let mut round = prepare(&vault, &[(B, &tagged(B, 1).file())], None).unwrap();
        let before = snapshot(&vault);
        for apply in [Vault::stop_round, Vault::finish_round] {
            let to_save = apply(&mut vault, &mut round, Some(&saved));
            assert_eq!(to_save, Ok(ToSave::Nothing));
            assert_eq!(snapshot(&vault), before);
        }
    }

    /// This device is a copy in each of these rounds, but takes a new id only when the
    /// round is complete and finished.
    #[test]
    fn new_id_is_given_only_when_it_is_taken() {
        let mut vault = example();
        // Nothing in them is by this device, so the split does not bring them back.
        let entry = Entry {
            kind: 2,
            included: seen(&[at(B, 1)]),
            fields: [].into(),
            trash: None,
        };
        vault.shared.entries.clear();
        let entries = (1..=10).map(|number| (EntryId([number; 16]), entry.clone()));
        vault.shared.entries.extend(entries);
        let mut b = Other::new(B, 1);
        b.shared.clone_from(&vault.shared);
        b.notes.known = [(own(), vec![Other::new(own(), 5).known()])].into();
        let complete = b.clone();
        for id in vault.shared.entries.keys() {
            b.shared.trash(*id, 1000).unwrap();
        }
        let asks = b.clone();
        b.slots = slots(8, 1, 200 << 10);
        let mut c = Other::new(C, 1);
        c.slots = slots(9, 1, 200 << 10);

        let env = &mut Machine::at(NOW);
        let saved = vault.save(env).unwrap();
        for (what, files) in [
            ("complete", vec![&complete]),
            ("asks", vec![&asks]),
            ("refused", vec![&b, &c]),
        ] {
            let files = files.iter().map(|file| (file.device, file.file()));
            let files: Vec<_> = files.collect();
            let files: Vec<_> = files.iter().map(|(id, file)| (*id, &file[..])).collect();
            for finishes in [true, false] {
                let mut vault = open(env, &saved).unwrap();
                let round = prepare(&vault, &files, None).unwrap();
                match round.outcome() {
                    RoundOutcome::Complete => assert_eq!(what, "complete"),
                    RoundOutcome::Ask(_) => assert_eq!(what, "asks"),
                    outcome => {
                        let refused = RoundOutcome::Refused(Error::TooLarge);
                        assert_eq!((what, outcome), ("refused", &refused));
                    }
                }
                // Before it is finished, nobody can say that there is a new id.
                assert_eq!(round.reports().collect::<Vec<_>>(), []);
                let to_save = if finishes {
                    vault.finish(round).unwrap()
                } else {
                    vault.stop(round).unwrap()
                };
                if finishes && what == "complete" {
                    let (old, new) = (own(), vault.device);
                    assert_eq!(to_save, ToSave::AsNewDevice { old, new });
                } else {
                    assert_eq!(to_save, ToSave::Nothing);
                    assert_eq!(vault.device, own());
                }
            }
        }
    }

    // Step 8.

    /// This device has field 50 of the entry. One file does not have it yet, but has
    /// another edit, in field 51. The other file has erased the entry, and had seen
    /// field 50 but not that edit. So the entry comes back, and field 50 comes along
    /// only if the file with the edit is merged first.
    #[test]
    fn own_file_is_merged_first_and_then_by_device_id() {
        let (low, high) = (DeviceId([1; 8]), DeviceId([0xff; 8]));
        for ((edits, is_copy), erases, comes_along) in [
            // The own file, although the other device id is lower.
            ((own(), false), low, true),
            // Also if this device then takes a new id.
            ((own(), true), low, true),
            ((low, false), high, true),
            ((high, false), low, false),
        ] {
            // Without an edit by this device, which a split would give the new id: then
            // the entry would always stay with everything in it.
            let base = Entry {
                kind: 2,
                included: seen(&[at(B, 4)]),
                fields: [].into(),
                trash: None,
            };
            let mut vault = example();
            vault.shared.entries = [(entry(), base)].into();
            let with = |shared: &mut Shared, field, stamp| {
                let entry = shared.entries.get_mut(&entry()).unwrap();
                entry.included.add(&stamp);
                let field = (field, Field::Single(stamp, Value::Null));
                entry.fields.extend([field]);
            };
            let mut edited = Other::new(edits, 7);
            edited.shared.clone_from(&vault.shared);
            with(&mut vault.shared, 50, at(B, 5));
            with(&mut edited.shared, 51, at(edits, T + 50));
            if edits == own() && !is_copy {
                vault.notes.uploads = vec![Upload {
                    sequence: 7,
                    short_fingerprint: short_of(&edited.file()),
                    tick: T + 50,
                }];
            }
            let mut erased = Other::new(erases, 1);
            erased.shared.clone_from(&vault.shared);
            erased.shared.trash(entry(), 1000).unwrap();
            erased.shared.erase(entry()).unwrap();

            let to_save = merge(&mut vault, &[&erased, &edited]).2;
            assert_eq!(vault.device != own(), is_copy);
            assert_eq!(matches!(to_save, ToSave::AsNewDevice { .. }), is_copy);
            let fields = &vault.shared.entries[&entry()].fields;
            assert!(fields.contains_key(&51));
            assert_eq!(
                fields.contains_key(&50),
                comes_along,
                "{edits:?} {erases:?}"
            );
        }
    }

    // Step 9.

    #[test]
    fn slots_over_the_limit_refuse_the_round() {
        // Together with those of the example exactly 256 KiB, then one byte more.
        let first_three = 60 * 1024;
        let last = 256 * 1024 - 427 - 4 * 37 - 3 * first_three;
        for (last, fits) in [(last, true), (last + 1, false)] {
            let lengths = [first_three, first_three, first_three, last];
            let files = [A, B, C, N].into_iter().zip(lengths).zip(10..);
            let files: Vec<_> = files
                .map(|((device, length), kind)| Other {
                    slots: slots(kind, 5, length),
                    ..tagged(device, 1)
                })
                .collect();
            let files: Vec<_> = files.iter().collect();
            let mut vault = example();
            let before = snapshot(&vault);
            let (outcome, _, to_save) = merge(&mut vault, &files);
            if fits {
                assert_eq!(outcome, RoundOutcome::Complete);
                assert!(vault.save(&mut Machine::at(NOW)).is_ok());
            } else {
                assert_eq!(outcome, RoundOutcome::Refused(Error::TooLarge));
                assert_eq!(to_save, ToSave::Nothing);
                assert_eq!(snapshot(&vault), before);
            }
        }
    }

    /// The contents that fit in the largest file with the slots of the example.
    const LARGEST_BODY: usize = 511 * 32_768 - 4;

    /// Makes the contents of the vault this long.
    fn fill(vault: &mut Vault, length: usize) {
        let filler = |length| Field::Single(at(A, 1), Value::Bytes(vec![7; length]));
        vault.shared.settings.insert(99, filler(1 << 20));
        let other = body_length(&vault.shared, &vault.notes).unwrap() - (1 << 20);
        vault.shared.settings.insert(99, filler(length - other));
        let now = body_length(&vault.shared, &vault.notes).unwrap();
        assert_eq!(now, length);
    }

    #[test]
    fn vault_over_the_limit_refuses_the_round() {
        let (vault, saved, [first, _]) = uploaded_twice();
        assert!(vault.notes.uploaded.is_some());
        let mut vault = open(&Machine::at(NOW), &saved).unwrap();
        fill(&mut vault, LARGEST_BODY);
        let mut b = tagged(B, 1);
        let field = Field::Single(at(B, 1), Value::Bytes(vec![1; 100]));
        b.shared.settings.insert(98, field);
        let files = [(own(), &first[..]), (B, &b.file()[..])];
        let round = prepare(&vault, &files, None).unwrap();
        let mut expected = snapshot(&vault);
        let (outcome, reports, to_save) = finish(&mut vault, round);
        assert_eq!(outcome, RoundOutcome::Refused(Error::TooLarge));
        // What step 7 found out stays: the edits are not in storage.
        assert_eq!(reports, [Report::StorageWentBack]);
        assert_eq!(to_save, ToSave::File);
        expected.notes.uploaded = None;
        expected.unsaved = true;
        assert!(snapshot(&vault) == expected);
    }

    /// So an upload that finishes can always be noted.
    #[test]
    fn note_about_the_last_upload_always_has_room() {
        let env = &mut Machine::at(NOW);
        let (_, saved, [_, last]) = uploaded_twice();
        for (length, fits) in [(LARGEST_BODY - 45, true), (LARGEST_BODY - 44, false)] {
            let mut vault = open(env, &saved).unwrap();
            vault.notes.uploaded = None;
            fill(&mut vault, length);
            let round = prepare(&vault, &[(own(), &last)], None).unwrap();
            let is_complete = *round.outcome() == RoundOutcome::Complete;
            assert_eq!(is_complete, fits);
            assert_eq!(vault.save(env).is_ok(), fits);
            if fits {
                vault.notes.uploaded = Some((u64::MAX, [1; 32]));
                vault.save(env).unwrap();
            }
        }
    }

    #[test]
    fn exhausted_clock_refuses_the_round_only_when_it_needs_a_tick() {
        let mut b = tagged(B, 1);
        b.notes.last_tick = crate::limits::MAX_TICK;
        let mut vault = example();
        assert_eq!(merge(&mut vault, &[&b]).0, RoundOutcome::Complete);
        let mut c = tagged(C, 1);
        c.notes.known = [(own(), vec![Other::new(own(), 5).known()])].into();
        let round = prepare(&vault, &[(C, &c.file())], None);
        assert_eq!(round.err(), Some(Error::ClockExhausted));
    }

    // Order.

    /// Files with random edits, removals, copies and notes about each other.
    #[test]
    fn order_of_the_files_never_matters() {
        for seed in 0..20 {
            let mut env = Machine::at(NOW);
            env.fills = u64::MAX - seed * 1_000_000;
            let mut random = |below: u64| {
                let mut bytes = [0; 8];
                env.fill_random(&mut bytes).unwrap();
                u64::from_be_bytes(bytes) % below
            };
            let devices = [A, own(), B, C, N];
            let mut files: Vec<Other> = vec![];
            for device in devices {
                let mut file = Other::new(device, 1 + random(4));
                for field in 50..53 {
                    let stamp = at(device, 1 + random(3));
                    let value = Value::Uint(random(9));
                    let field = (field, Field::Single(stamp, value));
                    file.shared.settings.extend([field]);
                }
                let shared = &mut file.shared;
                let id = entry();
                let entry = shared.entries.get_mut(&id).unwrap();
                entry.included.add(&at(device, 1 + random(3)));
                let list = entry.included.clone();
                match random(4) {
                    0 => entry.trash = Some((random(5), list)),
                    1 => {
                        shared.erased = [(id, list)].into();
                        shared.entries.clear();
                    }
                    _ => {}
                }
                if random(3) == 0 {
                    let other = devices[usize::try_from(random(5)).unwrap()];
                    mark(shared, other, 1 + random(3), random(3));
                }
                for other in files.iter().filter(|other| other.device != device) {
                    let mut known = other.known();
                    if random(4) == 0 {
                        known.short_fingerprint = [7; 8];
                    }
                    file.notes.known.insert(other.device, vec![known]);
                }
                files.push(file);
            }
            let mut files: Vec<_> = files
                .iter()
                .map(|file| (file.device, file.file()))
                .collect();
            let mut results = vec![];
            for _ in 0..4 {
                let last = files.len() - 1;
                files.swap(0, usize::try_from(random(5)).unwrap());
                files.swap(last, usize::try_from(random(5)).unwrap());
                let given: Vec<_> = files.iter().map(|(id, file)| (*id, &file[..])).collect();
                let mut vault = example();
                let round = prepare(&vault, &given, Some(&[A, B])).unwrap();
                let result = finish(&mut vault, round);
                results.push((result, snapshot(&vault)));
            }
            assert!(results.windows(2).all(|pair| pair[0] == pair[1]), "{seed}");
        }
    }
}
