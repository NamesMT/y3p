//! Section 14 of merging: the vault moves to another storage. One device begins, the others
//! follow late or not at all before the old storage is closed, and somebody finishes it.

use std::collections::BTreeMap;
use std::rc::Rc;

use y3p_core::{DeviceId, Error, Notice, Saved, UploadCheck, UploadStart};

use crate::client::{Asked, NOW, Next, Sync, View};
use crate::world::{At, Fate, Request, World, tag};

pub type Files = BTreeMap<DeviceId, Rc<[u8]>>;

impl World {
    /// What the storage that this device uses has. `None` if it lost access.
    pub fn files_of(&self, device: usize) -> Option<&Files> {
        match self.epoch - self.devices[device].epoch {
            0 => Some(&self.storage),
            1 if !self.is_old_closed => self.old_storage.as_ref(),
            _ => None,
        }
    }

    pub fn stored_file(&self, device: usize, place: DeviceId) -> Option<Rc<[u8]>> {
        self.files_of(device)?.get(&place).cloned()
    }

    fn uses_storage(&mut self, device: usize, epoch: u32) {
        self.devices[device].epoch = epoch;
        for tab in &mut self.devices[device].tabs {
            tab.stored = None;
        }
    }

    /// Runs something under the upload lock, if that is free.
    fn with_lock(&mut self, at: At, run: impl FnOnce(&mut Self) -> Option<()>) -> Option<()> {
        self.open(at)?;
        if self.device(at).lock.is_some() || self.vault(at).is_removed() {
            return Some(());
        }
        self.device(at).lock = Some(at.tab);
        let result = run(self);
        let device = self.device(at);
        device.lock.take_if(|tab| *tab == at.tab);
        device.question.take_if(|tab| *tab == at.tab);
        result
    }

    /// Steps 1 to 3 of a move.
    pub fn begin_move(&mut self, at: At) -> Option<()> {
        if self.old_storage.is_some() || self.devices[at.device].epoch != self.epoch {
            return Some(());
        }
        self.with_lock(at, |world| {
            world.sync_with_lock(at, NOW)?;
            world.pause(at)?;
            // Another device was faster, or this one has asked its user something.
            let is_locked = world.device(at).lock == Some(at.tab);
            let is_removed = world.vault(at).is_removed();
            if world.old_storage.is_some() || !is_locked || is_removed {
                return Some(());
            }
            world.oracle.count("move to another storage");
            world.say(at.device, "moves the vault to another storage");
            let old = std::mem::take(&mut world.storage);
            world.old_conditions = world.conditions;
            world.old_storage = Some(old);
            world.is_old_closed = false;
            world.epoch += 1;
            world.choose_conditions();
            world.uses_storage(at.device, world.epoch);
            world.devices[at.device].notice_due = true;
            world.pause(at)?;
            world.sync_with_lock(at, NOW)?;
            world.leave_notice(at)
        })
    }

    /// Step 4: this device got a storage update code.
    pub fn follow(&mut self, at: At) -> Option<()> {
        if self.devices[at.device].epoch == self.epoch {
            return self.with_lock(at, |world| world.leave_notice(at));
        }
        self.with_lock(at, |world| {
            world.oracle.count("device follows to another storage");
            if world.files_of(at.device).is_none() {
                world
                    .oracle
                    .count("device follows after its storage was closed");
            }
            world.say(at.device, "follows to the other storage");
            world.uses_storage(at.device, world.epoch);
            // The spec does not say that only the first one leaves a notice.
            world.devices[at.device].notice_due = world.random.percent(30);
            world.pause(at)?;
            world.sync_with_lock(at, NOW)?;
            world.leave_notice(at)
        })
    }

    /// The files of the old storage: no list, and the own file only if this device does not
    /// know it.
    fn read_old(&mut self, at: At) -> Option<View> {
        let files = self.old_storage.clone()?;
        let mut view = self.read_files(at, &files, self.epoch - 1, None);
        let own = self.vault(at).device();
        let vault = self.tab(at).vault.as_ref()?;
        view.files.retain(|(place, file)| {
            let is_unknown = || {
                let check = vault.check_before_upload(Some(file)).unwrap();
                check == UploadCheck::RoundFirst
            };
            *place != own || is_unknown()
        });
        let is_read = |place| view.files.iter().any(|(other, _)| *other == place);
        if !is_read(own) {
            view.damaged.retain(|report| !report_is_of(report, own));
        }
        view.listed = None;
        view.is_real = false;
        Some(view)
    }

    /// Merges what the old storage has. Gives whether the round was complete.
    fn merge_old(&mut self, at: At) -> Option<bool> {
        let mut asked = Asked::default();
        for _ in 0..40 {
            let Some(view) = self.read_old(at) else {
                return Some(false);
            };
            match self.round(at, &view, &mut asked)? {
                Next::Upload => return Some(true),
                Next::Done => return Some(false),
                Next::Again => {}
            }
        }
        panic!("reading the old storage does not end");
    }

    /// From time to time, a device looks what the others still write there.
    pub fn look_at_old(&mut self, at: At) -> Option<()> {
        if self.old_storage.is_none() || self.devices[at.device].epoch != self.epoch {
            return Some(());
        }
        self.with_lock(at, |world| {
            world.oracle.count("old storage read");
            world.say(at.device, "reads the old storage");
            if !world.merge_old(at)? {
                return Some(());
            }
            let how = Sync {
                by_user: true,
                upload_only: true,
            };
            world.sync_with_lock(at, how)
        })
    }

    /// The notice in the old storage, after the new one has a file of this device.
    fn leave_notice(&mut self, at: At) -> Option<()> {
        for _ in 0..3 {
            let place = self.vault(at).device();
            let is_locked = self.device(at).lock == Some(at.tab);
            if !self.devices[at.device].notice_due || !is_locked {
                return Some(());
            }
            if self.old_storage.is_none() || self.is_old_closed || self.vault(at).is_removed() {
                self.devices[at.device].notice_due = false;
                return Some(());
            }
            if !self.storage.contains_key(&place) {
                return Some(());
            }
            if self.vault(at).needs_saving() && !self.save(at) {
                return Some(());
            }
            let own = self.old_storage.as_ref()?.get(&place).cloned();
            let check = self.vault(at).check_before_upload(own.as_deref());
            if check.unwrap() == UploadCheck::RoundFirst {
                self.oracle.count("copy found before the notice");
                if !self.merge_old(at)? {
                    return Some(());
                }
                self.sync_with_lock(at, NOW)?;
                continue;
            }

            let found = self.disk(at)?.saved.clone();
            let mut env = self.machine(at.device);
            let notice = Notice::StorageMoved;
            let saved = match self.vault(at).seal_notice(&mut env, Some(&found), notice) {
                Ok(saved) => saved,
                Err(Error::SavedVaultChanged) => {
                    self.reopen(at);
                    continue;
                }
                Err(error) => panic!("sealing a notice gives {error:?}"),
            };
            self.sealed(at, &saved, Some(&found));
            self.oracle.notices.insert(tag(&saved.file));
            if !self.write(at, saved.clone()) {
                return Some(());
            }
            self.vault(at).confirm_saved(&saved).unwrap();
            if self.upload_notice(at)? {
                self.devices[at.device].notice_due = false;
                self.oracle.count("notice in the old storage");
            }
            self.pause(at)?;
            if self.vault(at).needs_saving() {
                self.save(at);
            }
            return Some(());
        }
        Some(())
    }

    /// Steps 1 to 3 of an upload, to the old storage. Gives whether the client knows that the
    /// notice is there.
    fn upload_notice(&mut self, at: At) -> Option<bool> {
        self.pause(at)?;
        let place = self.vault(at).device();
        let own = self.old_storage.as_ref()?.get(&place).cloned();
        let check = self.vault(at).check_before_upload(own.as_deref());
        let UploadCheck::Continue(ready) = check.unwrap() else {
            return Some(false);
        };
        self.pause(at)?;
        let found = self.disk(at)?.saved.clone();
        let state = match self.vault(at).upload_started(&found, ready) {
            Ok(UploadStart::Upload(state, _)) => state,
            Ok(UploadStart::OtherFile | UploadStart::Removed) => return Some(false),
            Err(Error::SavedVaultChanged) => {
                self.reopen(at);
                return Some(false);
            }
            Err(error) => panic!("starting an upload gives {error:?}"),
        };
        let file: Rc<[u8]> = found.file.clone().into();
        let started = Saved {
            file: found.file,
            state,
        };
        if !self.write(at, started) {
            return Some(false);
        }
        self.pause(at)?;
        let Some(files) = self.old_storage.as_ref() else {
            return Some(false);
        };
        let stored = files.get(&place).cloned();
        let identity = self.device(at).identity;
        let result = self
            .oracle
            .uploads(identity, own.as_deref(), stored.as_deref(), &file);
        self.must(result);
        let fate = self.fate(Request::Upload);
        self.say(at.device, "leaves a notice in the old storage");
        let is_there = self.send(fate, self.epoch - 1, place, file, own.as_deref());
        Some(is_there && fate == Fate::Worked)
    }

    /// Step 5. Nobody else can write to the old storage from here on. It goes when all that
    /// is in it was merged, and the result is in the new one.
    pub fn finish_move(&mut self, at: At) -> Option<()> {
        if self.old_storage.is_none() || self.devices[at.device].epoch != self.epoch {
            return Some(());
        }
        self.with_lock(at, |world| {
            world.is_old_closed = true;
            world.say(at.device, "closes the old storage, and reads it once more");
            if !world.merge_old(at)? {
                return Some(());
            }
            world.sync_with_lock(at, NOW)?;
            if world.unmerged(at)?.is_empty() {
                world.oracle.count("move finished");
                world.say(at.device, "deletes the old storage");
                world.old_storage = None;
            }
            Some(())
        })
    }

    /// The files of the old storage that this device has not merged. All of them, if the new
    /// storage does not have what this device has. Notes alone are never uploaded.
    fn unmerged(&self, at: At) -> Option<Vec<(DeviceId, Rc<[u8]>)>> {
        let disk = self.disk(at)?;
        let ours = self.oracle.file(&disk.saved.file);
        let new = self.storage.get(&disk.place);
        let new = new.and_then(|file| self.oracle.files.get(&tag(file)));
        let is_there = new.is_some_and(|new| new.digest() == ours.digest());
        let files = self.old_storage.iter().flatten();
        let files = files.filter(|(place, file)| {
            // A damaged file or a notice can be the own one here: nobody needs these.
            !is_there || !ours.knows.files.contains(&tag(file)) && **place != disk.place
        });
        let files = files.map(|(place, file)| (*place, file.clone()));
        Some(files.collect())
    }

    /// At the end all devices follow, and one of them finishes the move. Only what nobody can
    /// read or wants may be left in the old storage.
    pub fn end_move(&mut self) {
        for _ in 0..3 {
            for device in 0..self.devices.len() {
                self.uses_storage(device, self.epoch);
            }
            for device in 0..self.devices.len() {
                if self.old_storage.is_none() {
                    return;
                }
                if !self.devices[device].gone {
                    let at = At { device, tab: 0 };
                    self.finish_move(at);
                    if self.has_only_useless_files(at) {
                        self.old_storage = None;
                        return;
                    }
                }
            }
            // Everybody left was removed, and has to join from there.
            for device in 0..self.devices.len() {
                self.uses_storage(device, self.epoch - 1);
            }
            self.is_old_closed = false;
            self.exchange();
        }
        panic!("nobody can finish the move");
    }

    fn has_only_useless_files(&mut self, at: At) -> bool {
        if self.disk(at).is_none() || self.tab(at).vault.is_none() || self.vault(at).is_removed() {
            return false;
        }
        let Some(left) = self.unmerged(at) else {
            return false;
        };
        for (place, file) in left {
            let is_whole = self.oracle.files.contains_key(&tag(&file));
            let is_removed = self.oracle.removed_devices.contains(&place);
            assert!(
                !is_whole || is_removed,
                "{} is left in the old storage, but a round could have merged it",
                self.oracle.describe_file(&file)
            );
            self.oracle.spoiled(&file);
        }
        true
    }
}

fn report_is_of(report: &y3p_core::Report, device: DeviceId) -> bool {
    use y3p_core::Report::{NotRecognised, Unreadable};
    matches!(report, Unreadable(other) | NotRecognised(other) if *other == device)
}
