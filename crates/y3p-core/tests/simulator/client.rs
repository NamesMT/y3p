//! What a right client does: each step of sections 7, 9 and 10 of merging, with everything
//! that can go wrong between two of them. Several tabs of a device share one saved vault,
//! and nothing else but a lock.
//!
//! These functions give `None` when the tab was closed in the middle.

use std::collections::BTreeSet;
use std::rc::Rc;

use y3p_core::crypto::RecoveryCode;
use y3p_core::test_tools::test_snapshot;
use y3p_core::{
    Answer, Answers, Approval, Credential, DeviceId, EntryId, Error, Join, NewDevice, Pairing,
    RemovedEntries, Report, Restored, RoundOutcome, Saved, Storage, StoredFile, ToSave,
    UploadCheck, UploadNeed, UploadStart, Vault, read_header,
};

use crate::moves::Files;
use crate::oracle::Merged;
use crate::world::{At, Disk, Fate, Request, Tab, World, tag};

/// What a client read from storage.
pub struct View {
    pub files: Vec<(DeviceId, Rc<[u8]>)>,
    pub listed: Option<Vec<DeviceId>>,
    /// What a round must say about files that are damaged.
    pub damaged: BTreeSet<Report>,
    /// Whether this is exactly what storage has.
    pub is_real: bool,
}

impl View {
    fn restored(place: DeviceId, file: Rc<[u8]>) -> Self {
        Self {
            files: vec![(place, file)],
            listed: None,
            damaged: BTreeSet::new(),
            is_real: false,
        }
    }

    pub fn stored(&self) -> Vec<StoredFile<'_>> {
        let files = self.files.iter();
        let stored = files.map(|(device, bytes)| StoredFile {
            device: *device,
            bytes,
        });
        stored.collect()
    }
}

/// Why a device syncs.
#[derive(Clone, Copy)]
pub struct Sync {
    /// The user wants it now. Otherwise an upload can have to wait.
    pub by_user: bool,
    /// Uploads without looking at the files of others first.
    pub upload_only: bool,
}

pub const NOW: Sync = Sync {
    by_user: true,
    upload_only: false,
};

/// How a sync goes on.
#[derive(PartialEq, Eq)]
pub enum Next {
    Upload,
    /// From reading storage.
    Again,
    Done,
}

/// The answers of the user in one sync.
#[derive(Default)]
pub struct Asked {
    answers: Answers,
    keep: BTreeSet<EntryId>,
    /// The removed devices whose late files the user wants.
    merge_removed: BTreeSet<DeviceId>,
}

impl World {
    /// Opens the saved vault in this tab, if it is not open. `None` if there is none.
    pub fn open(&mut self, at: At) -> Option<()> {
        if self.tab(at).vault.is_some() {
            return Some(());
        }
        let Disk { saved, place } = self.disk(at)?.clone();
        let (env, report) = (self.machine(at.device), self.clock_report(at));
        let place = (self.vault, place);
        let vault = Vault::unlock(&env, &saved, place, Credential::Key(&self.key), report);
        let knows = self.oracle.file(&saved.file).knows.clone();
        let vault = vault.expect("every saved vault opens");
        let result = self.oracle.opened(&test_snapshot(&vault), &saved);
        self.must(result);
        let tab = self.tab(at);
        (tab.vault, tab.knows) = (Some(vault), knows);
        self.note_clock(at);
        Some(())
    }

    /// Another tab saved something else: its vault counts, and changes that are only in
    /// this one are gone.
    pub fn reopen(&mut self, at: At) {
        self.oracle.count("stale tab");
        self.say(at.device, format!("tab {} was stale", at.tab + 1));
        self.tab(at).vault = None;
        self.open(at);
    }

    /// Seals the vault and saves it in the transaction in which it reads what is saved.
    /// Gives whether the client knows that this worked.
    pub fn save(&mut self, at: At) -> bool {
        let found = self.disk(at).map(|disk| disk.saved.clone());
        let mut env = self.machine(at.device);
        match self.vault(at).seal(&mut env, found.as_ref()) {
            Ok(saved) => {
                self.sealed(at, &saved, found.as_ref());
                let worked = self.write(at, saved.clone());
                if worked {
                    self.vault(at).confirm_saved(&saved).unwrap();
                }
                worked
            }
            Err(Error::SavedVaultChanged) => {
                self.reopen(at);
                false
            }
            Err(error) => panic!("sealing gives {error:?}"),
        }
    }

    pub fn sealed(&mut self, at: At, saved: &Saved, before: Option<&Saved>) {
        let Tab { vault, knows, .. } = &mut self.devices[at.device].tabs[at.tab];
        let snapshot = test_snapshot(vault.as_ref().unwrap());
        self.oracle.sealed(saved, before, &snapshot, knows);
    }

    /// Writes to the disk, in the same transaction as whatever calls it. Gives whether the
    /// client knows that this worked.
    pub fn write(&mut self, at: At, saved: Saved) -> bool {
        let fate = self.fate(Request::Save);
        if fate != Fate::Failed {
            let place = read_header(&saved.file).unwrap().device;
            let old = self.device(at).disk.clone();
            let new = Disk { saved, place };
            let result = self.oracle.saved(old.as_ref(), &new);
            self.must(result);
            self.device(at).disk = Some(new);
        }
        if fate != Fate::Worked {
            self.oracle.count("save without a reply, or failed");
            let what = if fate == Fate::Failed {
                "fails"
            } else {
                "gives no reply"
            };
            self.say(at.device, format!("saving {what}"));
        }
        fate == Fate::Worked
    }

    // Syncing (sections 7 and 9 of merging).

    /// Merges what is in storage, and uploads if that is needed.
    pub fn sync(&mut self, at: At, how: Sync) -> Option<()> {
        self.open(at)?;
        if self.device(at).lock.is_some() {
            return Some(());
        }
        self.device(at).lock = Some(at.tab);
        self.say(at.device, format!("tab {} syncs", at.tab + 1));
        let result = self.sync_with_lock(at, how);
        // If the tab was closed, the lock and the question went with it.
        let device = self.device(at);
        device.lock.take_if(|tab| *tab == at.tab);
        device.question.take_if(|tab| *tab == at.tab);
        result
    }

    pub fn sync_with_lock(&mut self, at: At, how: Sync) -> Option<()> {
        self.check_clock(at);
        self.tab(at).stored = None;
        let mut asked = Asked::default();
        let mut next = if how.upload_only {
            Next::Upload
        } else {
            Next::Again
        };
        // The own file, if the upload has just read it.
        let mut own = false;
        for _ in 0..40 {
            if self.files_of(at.device).is_none() {
                self.oracle.count("storage is closed");
                return Some(());
            }
            if next == Next::Again {
                let device = self.vault(at).device();
                let view = self.read_storage(at, own.then_some(device));
                next = self.round(at, &view, &mut asked)?;
            }
            if next == Next::Upload {
                (next, own) = self.upload(at, how)?;
            }
            if next == Next::Done {
                return Some(());
            }
            // Storage can show something else every time.
            if !self.calm && self.random.percent(10) {
                return Some(());
            }
        }
        panic!("a sync does not end");
    }

    /// Reads all files. Without `calm`, storage can give something else than it has, except
    /// for the file of the device `real`.
    pub fn read_storage(&mut self, at: At, real: Option<DeviceId>) -> View {
        let files = self.files_of(at.device).cloned().unwrap_or_default();
        let epoch = self.devices[at.device].epoch;
        self.read_files(at, &files, epoch, real)
    }

    pub fn read_files(
        &mut self,
        at: At,
        files: &Files,
        epoch: u32,
        real: Option<DeviceId>,
    ) -> View {
        let mut view = View {
            files: vec![],
            listed: Some(vec![]),
            damaged: BTreeSet::new(),
            is_real: true,
        };
        let all: Vec<_> = files
            .iter()
            .map(|(device, file)| (*device, file.clone()))
            .collect();
        let mut wrong = vec![];
        // A client that cannot hold all files begins with its own.
        let chance = self.profile.partial_rounds;
        let is_partial = !self.calm && chance > 0 && self.random.percent(chance);
        let own = self.disk(at).map(|disk| disk.place);
        for (device, file) in all {
            let chance = self.profile.wrong_reads;
            let is_wrong = !self.calm && real != Some(device) && self.random.percent(chance);
            view.is_real &= !is_wrong;
            let listed = view.listed.as_mut().unwrap();
            let name = self.oracle.name(device);
            let is_needed = real == Some(device) || own == Some(device);
            if is_partial && !is_needed && self.random.percent(60) {
                self.oracle.count("file left out of a round");
                listed.push(device);
                view.is_real = false;
                wrong.push(format!("is not asked for the file of {name}"));
                continue;
            }
            match self.random.below(5) {
                0 if is_wrong => {
                    wrong.push(format!("does not list the file of {name}"));
                    continue;
                }
                1 if is_wrong => {
                    listed.push(device);
                    wrong.push(format!("does not give the file of {name}"));
                }
                2 if is_wrong => {
                    listed.push(device);
                    let is_whole = self.oracle.files.contains_key(&tag(&file));
                    let (file, report) = if is_whole && self.random.percent(25) {
                        // The format version. Nothing proves that it is one.
                        let mut file = file.to_vec();
                        file[5] ^= 0x10;
                        (file.into(), Report::NotRecognised(device))
                    } else {
                        (self.damage(&file), Report::Unreadable(device))
                    };
                    wrong.push(format!("gives a damaged file of {name}: {report:?}"));
                    view.files.push((device, file));
                    view.damaged.insert(report);
                }
                _ if is_wrong => {
                    listed.push(device);
                    let old = self
                        .random
                        .pick(&self.stored_before[&(epoch, device)])
                        .unwrap();
                    let sequence = self.oracle.file(&old).sequence;
                    wrong.push(format!("gives file {sequence} of {name}"));
                    view.files.push((device, old));
                }
                _ => {
                    listed.push(device);
                    if !self.oracle.files.contains_key(&tag(&file)) {
                        // It was damaged for good.
                        view.damaged.insert(Report::Unreadable(device));
                    }
                    view.files.push((device, file));
                }
            }
        }
        if !view.is_real {
            self.oracle.count("wrong answer of storage");
            if self.random.percent(10) {
                view.listed = None;
                wrong.push("does not give the whole list".to_owned());
            }
            let wrong = self.oracle.with_names(&wrong.join(", and "));
            self.say(at.device, format!("storage {wrong}"));
        }
        // The order makes no difference.
        if self.random.percent(50) {
            view.files.reverse();
        }
        view
    }

    fn say_reports(&mut self, at: At, reports: &BTreeSet<Report>) {
        if !reports.is_empty() {
            let reports: Vec<_> = reports.iter().map(|report| format!("{report:?}")).collect();
            let reports = self.oracle.with_names(&reports.join(", "));
            self.say(at.device, format!("the round reports {reports}"));
        }
    }

    /// One round, with files that were read under the lock.
    pub fn round(&mut self, at: At, view: &View, asked: &mut Asked) -> Option<Next> {
        self.pause(at)?;
        let mut env = self.machine(at.device);
        let (stored, listed) = (view.stored(), view.listed.as_deref());
        let answers = std::mem::take(&mut asked.answers);
        let round = self
            .vault(at)
            .prepare_round(&mut env, &stored, listed, answers);
        let mut round = round.unwrap();
        self.pause(at)?;

        // Another tab has asked: every other round waits.
        let question = self.device(at).question;
        let waits = question.is_some_and(|tab| tab != at.tab);
        let (raw_before, before) = self.look(at);
        let (was, was_removed) = (self.vault(at).device(), self.vault(at).is_removed());
        let Disk {
            saved: found,
            place,
            ..
        } = self.disk(at)?.clone();
        let to_save = if waits {
            self.vault(at).stop_round(&mut round, Some(&found))
        } else {
            self.vault(at).finish_round(&mut round, Some(&found))
        };
        let to_save = match to_save {
            Ok(to_save) => to_save,
            Err(Error::SavedVaultChanged) => {
                asked.answers = round.take_answers().unwrap_or_default();
                self.reopen(at);
                return Some(Next::Again);
            }
            Err(error) => panic!("finishing a round gives {error:?}"),
        };

        let reports: BTreeSet<Report> = round.reports().collect();
        let all = reports.iter().map(|report| (at.device, *report));
        self.reports.extend(all);
        self.say_reports(at, &reports);
        let is_back = |report: &&Report| matches!(report, Report::EntryCameBack(_));
        for _ in reports.iter().filter(is_back) {
            self.oracle.count("erased entry is back");
        }
        let (raw_after, after) = self.look(at);
        let is_complete = *round.outcome() == RoundOutcome::Complete && !waits;
        let merged = Merged {
            identity: self.devices[at.device].identity,
            view,
            reports: &reports,
            was,
            now: self.vault(at).device(),
            was_removed,
            saved: (&found, place),
            keep: &asked.keep,
            merge_removed: &asked.merge_removed,
            before: &before,
            after: &after,
            is_complete,
        };
        let mut own = view.files.iter().filter(|(place, _)| *place == merged.now);
        let own = own.next().map(|(_, file)| tag(file));
        let Tab { knows, stored, .. } = &mut self.devices[at.device].tabs[at.tab];
        *stored = view.is_real.then_some(own);
        let result = self.oracle.round(&merged, knows);
        self.must(result);
        if is_complete && !was_removed {
            let ids = (Some(was), merged.now);
            let before = Some(&raw_before.0);
            let dropped = self.oracle.dropped(view, before, &asked.merge_removed);
            let files = (view, &dropped);
            let result = self.oracle.merged_locks(before, ids, files, &raw_after);
            self.must(result);
            let list = self.vault(at).list();
            let result = self.oracle.shows_locks(&raw_after.0, &list);
            self.must(result);
        }

        match to_save {
            ToSave::Nothing => {}
            ToSave::State(state) => {
                let file = found.file;
                self.write(at, Saved { file, state });
            }
            ToSave::File => {
                self.save(at);
            }
            ToSave::AsNewDevice { new, .. } => {
                let new = self.oracle.name(new);
                self.say(at.device, format!("is a copy, and becomes {new}"));
                self.save(at);
            }
        }
        match round.outcome().clone() {
            _ if waits => {
                self.oracle
                    .count("round waits for an answer in another tab");
                Some(Next::Done)
            }
            RoundOutcome::Complete => {
                // The answers counted for this round only, also if another one follows.
                asked.keep.clear();
                if !std::mem::take(&mut asked.merge_removed).is_empty() {
                    self.oracle.count("late file of a removed device merged");
                }
                Some(self.ask_about_removed(at, &reports, asked))
            }
            RoundOutcome::Removed => {
                self.say(at.device, "was removed");
                Some(Next::Done)
            }
            RoundOutcome::Ask(shown) => {
                asked.answers = round.take_answers().unwrap();
                self.ask(at, &shown, asked)
            }
            outcome => panic!("a round gives {outcome:?}"),
        }
    }

    /// Asks the user about removed devices that have uploaded once more. Sometimes the user
    /// trusts one, and wants what it has.
    fn ask_about_removed(&mut self, at: At, reports: &BTreeSet<Report>, asked: &mut Asked) -> Next {
        for report in reports {
            if let Report::RemovedDeviceChanged(device) = *report
                && self.random.percent(40)
            {
                let name = self.oracle.name(device);
                self.say(at.device, format!("wants the late file of {name}"));
                asked.answers.merge_removed(device);
                asked.merge_removed.insert(device);
            }
        }
        if asked.merge_removed.is_empty() {
            Next::Upload
        } else {
            Next::Again
        }
    }

    /// Asks the user about a large removal. The question stays open until the sync ends.
    fn ask(&mut self, at: At, shown: &RemovedEntries, asked: &mut Asked) -> Option<Next> {
        self.oracle.count("large removal");
        if self.oracle.has_removals() {
            self.oracle
                .count("large removal after a device was removed");
        }
        self.device(at).question = Some(at.tab);
        self.device(at).lock = None;
        for _ in 0..3 {
            self.pause(at)?;
        }
        if !self.calm && self.random.percent(10) {
            self.say(at.device, "gets no answer");
            return Some(Next::Done);
        }
        // Mostly one answer for all, sometimes one each.
        let one_answer = self.random.percent(50);
        let is_mixed = self.random.percent(20);
        for (id, removal) in shown {
            let keep = if is_mixed {
                self.random.percent(50)
            } else {
                one_answer
            };
            let answer = if keep { Answer::Keep } else { Answer::Accept };
            asked.answers.add(&[(*id, *removal)].into(), answer);
            if keep {
                asked.keep.insert(*id);
            } else {
                asked.keep.remove(id);
            }
        }
        let (all, kept) = (shown.len(), asked.keep.len());
        self.say(at.device, format!("keeps {kept} of {all} entries"));
        if self.device(at).lock.is_some() {
            return Some(Next::Done);
        }
        self.device(at).lock = Some(at.tab);
        Some(Next::Again)
    }

    /// The four steps of an upload. Also gives whether the round that follows needs the own
    /// file as it is in storage.
    fn upload(&mut self, at: At, how: Sync) -> Option<(Next, bool)> {
        let env = self.machine(at.device);
        match self.vault(at).needs_upload(&env).unwrap() {
            UploadNeed::SaveFirst => {
                self.save(at);
                return Some((Next::Upload, false));
            }
            UploadNeed::No => {
                let snapshot = test_snapshot(self.vault(at));
                let device = self.vault(at).device();
                let stored = self.stored_file(at.device, device);
                let stored = stored.map(|file| tag(&file));
                let is_known = self.tab(at).stored == Some(stored);
                let stored = is_known.then_some(stored);
                let result = self.oracle.needs_no_upload(device, &snapshot, stored);
                self.must(result);
                return Some((Next::Done, false));
            }
            UploadNeed::After(_) if !how.by_user => {
                self.oracle.count("upload waits");
                return Some((Next::Done, false));
            }
            UploadNeed::Now | UploadNeed::After(_) => {}
            UploadNeed::Removed => return Some((Next::Done, false)),
            UploadNeed::TooLarge => panic!("the vault is small"),
        }

        // Step 1. The download can fail, but this file is never an old one.
        if self.fate(Request::Read) == Fate::Failed {
            return Some((Next::Done, false));
        }
        let place = self.vault(at).device();
        let epoch = self.devices[at.device].epoch;
        let own = self.stored_file(at.device, place);
        self.pause(at)?;
        let ready = match self.vault(at).check_before_upload(own.as_deref()).unwrap() {
            UploadCheck::Continue(ready) => ready,
            UploadCheck::RoundFirst => {
                self.oracle.count("round before an upload");
                return Some((Next::Again, true));
            }
            check => panic!("the own file gives {check:?}"),
        };
        self.pause(at)?;

        // Step 2.
        let found = self.disk(at)?.saved.clone();
        let (state, upload) = match self.vault(at).upload_started(&found, ready) {
            Ok(UploadStart::Upload(state, upload)) => (state, upload),
            Ok(UploadStart::OtherFile) => return Some((Next::Upload, false)),
            Ok(UploadStart::Removed) => return Some((Next::Done, false)),
            Err(Error::SavedVaultChanged) => {
                self.reopen(at);
                return Some((Next::Upload, false));
            }
            Err(error) => panic!("starting an upload gives {error:?}"),
        };
        let file: Rc<[u8]> = found.file.clone().into();
        let started = Saved {
            file: found.file,
            state,
        };
        if !self.write(at, started) {
            return Some((Next::Done, false));
        }
        self.pause(at)?;

        // Step 3.
        let sequence = read_header(&file).unwrap().sequence;
        let identity = self.device(at).identity;
        let stored = self.stored_file(at.device, place);
        let result = self
            .oracle
            .uploads(identity, own.as_deref(), stored.as_deref(), &file);
        self.must(result);
        let fate = self.fate(Request::Upload);
        let what = match fate {
            Fate::Worked => "",
            Fate::Failed => ", which fails",
            Fate::ReplyLost => ", without a reply",
            Fate::Late => ", which arrives later",
        };
        let name = self.oracle.name(place);
        self.say(
            at.device,
            format!("uploads file {sequence} of {name}{what}"),
        );
        let new = tag(&file);
        let is_there = self.send(fate, epoch, place, file, own.as_deref());
        if fate == Fate::Worked && !is_there {
            // The condition of the upload was wrong: again from step 1.
            return Some((Next::Upload, false));
        }
        if is_there {
            self.tab(at).stored = (fate == Fate::Worked).then_some(Some(new));
        }
        if fate != Fate::Worked {
            self.oracle.count("upload without a reply, or failed");
            return Some((Next::Done, false));
        }
        self.pause(at)?;

        // Step 4. If another tab saved something, its vault is asked with the same upload.
        for _ in 0..2 {
            let found = self.disk(at)?.saved.clone();
            let env = self.machine(at.device);
            match self.vault(at).upload_finished(&env, &found, &upload) {
                Ok(Some(state)) => {
                    let file = found.file;
                    self.write(at, Saved { file, state });
                    break;
                }
                Ok(None) => break,
                Err(Error::SavedVaultChanged) => self.reopen(at),
                Err(error) => panic!("finishing an upload gives {error:?}"),
            }
        }
        Some((Next::Upload, false))
    }

    // New devices (section 10 of merging).

    /// Joins from what is in storage, with a pairing code or without.
    pub fn join(&mut self, at: At, pairing: Option<&Pairing>) -> Option<()> {
        let view = self.read_storage(at, None);
        self.others_act();
        let (mut env, clock) = (self.machine(at.device), self.clock_report(at));
        let recovery = self
            .random
            .percent(50)
            .then(|| self.oracle.kit_in(&view))
            .flatten();
        let code = recovery.map(|code| RecoveryCode::from_bytes(&code).unwrap());
        let credential = match &code {
            Some(code) => Credential::Recovery(code),
            None => Credential::Key(&self.key),
        };
        let (stored, listed) = (view.stored(), view.listed.as_deref());
        let join = Join {
            vault: self.vault,
            device: None,
            files: &stored,
            listed,
            credential,
            device_name: "joined",
            pairing,
        };
        let joined = Vault::join(&mut env, &join, clock);
        let new = match joined {
            Ok(new) => new,
            Err(error) => {
                // Storage can have lost everything. Removed devices can have had the newest kit.
                let is_expected = !view.is_real
                    || view.files.is_empty()
                    || !view.damaged.is_empty()
                    || code.is_some() && self.oracle.has_removals();
                assert!(is_expected, "joining gives {error:?}");
                return None;
            }
        };
        if code.is_some() {
            self.oracle.count("device joined with a kit");
        }
        let reports: BTreeSet<Report> = new.reports.iter().copied().collect();
        let result = self.oracle.joined(&view, &reports, pairing);
        self.must(result);
        self.say_reports(at, &reports);
        self.become_device(at, new, &view)
    }

    /// Restores a backup as a new device. Storage is not read.
    pub fn restore_backup(&mut self, at: At, file: Rc<[u8]>) -> Option<()> {
        self.oracle.restored_backups.insert(tag(&file));
        let mut env = self.machine(at.device);
        let (credential, clock) = (Credential::Key(&self.key), self.clock_report(at));
        let restored = Vault::restore_backup(&mut env, &file, credential, "restored", clock);
        let new = is_new(restored.unwrap());
        let place = read_header(&file).unwrap().device;
        let view = View::restored(place, file);
        let mut reports = new.reports.iter();
        assert!(reports.all(|report| matches!(report, Report::Moved { .. })));
        self.become_device(at, new, &view)
    }

    /// The new vault is open in this tab, and is saved if no other tab was faster.
    fn become_device(&mut self, at: At, new: NewDevice, view: &View) -> Option<()> {
        self.check_secret(&new);
        let raw = test_snapshot(&new.vault);
        let after = self.oracle.keys.open_snapshot(&raw);
        let device = new.vault.device();
        let dropped = self.oracle.dropped(view, None, &BTreeSet::new());
        let files = (view, &dropped);
        let result = self.oracle.merged_locks(None, (None, device), files, &raw);
        self.must(result);
        let knows = self.oracle.starts(device, view, &after);
        let name = self.oracle.name(device);
        let tab = self.tab(at);
        (tab.vault, tab.knows) = (Some(new.vault), knows);
        self.note_clock(at);
        self.say(at.device, format!("tab {} becomes {name}", at.tab + 1));
        self.pause(at)?;
        self.save(at);
        Some(())
    }

    /// If this device was removed, it joins as a new one, beside its old vault. That one
    /// is only shown from then on.
    pub fn join_again(&mut self, at: At) -> Option<()> {
        self.open(at)?;
        // What was edited before the removal can still be saved.
        if self.vault(at).is_removed() && self.vault(at).needs_saving() && !self.save(at) {
            return None;
        }
        if !self.vault(at).is_removed() {
            return Some(());
        }
        let old = self.disk(at)?.saved.file.clone();
        self.old_vaults.push(old.into());
        self.put_aside(at.device);
        self.join(at, None)?;
        self.oracle.count("removed device joined");
        Some(())
    }

    /// A new device stores the same secret key as the first one.
    fn check_secret(&self, new: &NewDevice) {
        assert_eq!(new.secret.as_bytes(), self.secret.as_bytes());
    }

    // The rest of what gives something to save.

    /// Gives the user a copy of the saved file.
    pub fn export(&mut self, at: At) -> Option<()> {
        self.open(at)?;
        if self.vault(at).needs_saving() && !self.save(at) {
            return None;
        }
        self.pause(at)?;
        let found = self.disk(at)?.saved.clone();
        // A locked vault can be exported too.
        let state = if self.random.percent(30) {
            self.tab(at).vault = None;
            found.exported()
        } else {
            match self.vault(at).export_started(&found) {
                Ok(state) => state,
                Err(Error::SavedVaultChanged) => {
                    self.reopen(at);
                    return Some(());
                }
                Err(error) => panic!("exporting gives {error:?}"),
            }
        };
        let file = found.file.clone();
        if self.write(at, Saved { state, ..found }) {
            let identity = self.device(at).identity;
            self.oracle.leaves(identity, &file);
            self.backups.push(file.into());
            let number = self.backups.len();
            self.say(at.device, format!("exports backup {number}"));
        }
        self.open(at)
    }

    /// Removes another device, after a round with its file if that is needed.
    pub fn remove(&mut self, at: At, target: DeviceId) -> Option<()> {
        for _ in 0..3 {
            self.open(at)?;
            let devices = self.vault(at).devices();
            let is_there = |device: &y3p_core::DeviceInfo| device.id == target;
            let can_be_removed = devices
                .iter()
                .any(|device| is_there(device) && !device.this && !device.removed);
            if self.vault(at).is_removed() || !can_be_removed {
                return Some(());
            }
            let stored = self.stored_file(at.device, target);
            self.pause(at)?;
            let env = self.machine(at.device);
            match self
                .vault(at)
                .remove_device(&env, target, stored.as_deref())
            {
                Ok(()) => {
                    let Tab { knows, .. } = &self.devices[at.device].tabs[at.tab];
                    let result = self.oracle.removes(target, stored.as_deref(), knows);
                    self.must(result);
                    let target = self.oracle.name(target);
                    self.say(at.device, format!("removes {target}"));
                    self.pause(at)?;
                    self.save(at);
                    self.stored_files_changed();
                    return Some(());
                }
                Err(Error::StorageChanged) => {
                    self.oracle.count("round before a removal");
                    self.sync(at, NOW)?;
                }
                Err(error) => panic!("removing a device gives {error:?}"),
            }
        }
        Some(())
    }

    /// The contents of a pairing code, if this device can give one now.
    pub fn pairing(&mut self, at: At) -> Option<Pairing> {
        self.open(at)?;
        let env = self.machine(at.device);
        let place = self.vault(at).device();
        let stored = self.stored_file(at.device, place)?;
        let server = Storage::Server {
            address: "https://sync.example".to_owned().into(),
            device_code: "code".to_owned().into(),
        };
        let vault = self.vault(at);
        vault
            .pairing(&env, Approval::for_tests(vault), &stored, server)
            .ok()
    }
}

fn is_new(restored: Restored) -> NewDevice {
    match restored {
        Restored::New(new) => *new,
        Restored::ReadOnly(_) => panic!("every file is of this version"),
    }
}
