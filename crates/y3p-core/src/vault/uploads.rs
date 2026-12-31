//! What a device saves beside its file, and the state of its uploads (sections 7
//! and 9 of merging). The client does the uploading, and holds the upload lock
//! from reading its own file in storage until the upload is marked as finished.

use std::fmt;

use super::{Approval, Report, StoredFile, Vault};
use crate::file::short;
use crate::limits::MAX_UPLOAD_BYTES;
use crate::{
    DeviceId, Env, Error, Pairing, Storage, Upload, content_digest, fingerprint, read_header,
    read_storage_update,
};

/// What a device saves, always all of it in one transaction.
#[derive(Clone, PartialEq, Eq)]
pub struct Saved {
    /// The last file that this device sealed.
    pub file: Vec<u8>,
    pub state: SavedState,
}

/// Leaves out the bytes of the file.
impl fmt::Debug for Saved {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Saved")
            .field("length", &self.file.len())
            .field("state", &self.state)
            .finish_non_exhaustive()
    }
}

/// What a device saves beside its file, because the file cannot contain it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SavedState {
    /// The fingerprint of the file that `mark` is about. Beside another file, the mark
    /// counts as none.
    pub file: [u8; 32],
    /// A newly sealed file has none. An exported one counts as started.
    pub mark: UploadMark,
    /// Whether another device removed this one. Then this device never uploads again, and
    /// its vault takes no more edits.
    pub removed: bool,
    pub last_finished: Option<FinishedUpload>,
}

/// The upload status of the file identified by [`SavedState::file`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum UploadMark {
    #[default]
    None,
    Started,
    Finished,
}

/// The last upload that finished, of this file or an earlier one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FinishedUpload {
    pub content_digest: [u8; 32],
    /// The clock when it finished.
    pub at_ms: u64,
    /// How many uploads before it had the same contents, one after the other.
    pub repeats: u32,
}

/// Whether this device needs to upload its saved file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UploadNeed {
    /// Storage has these contents already.
    No,
    Now,
    /// Storage did not return what it was given. An automatic upload waits until
    /// the clock reaches this time in milliseconds. If the user asks for a sync or
    /// a pairing code, there is no wait.
    After(u64),
    /// The vault has changes that are not saved yet. The client saves it and asks again.
    SaveFirst,
    /// The saved file is over 4 MiB.
    TooLarge,
    /// This device was removed. It can only export, or join as a new device.
    Removed,
}

/// What to do about an upload, by what storage has as the file of this device. See
/// [`Vault::check_before_upload`].
#[derive(Debug, PartialEq, Eq)]
pub enum UploadCheck {
    /// Go on with [`Vault::upload_started`].
    Continue(ReadyUpload),
    /// This device does not know the file. First run a round with it and with all
    /// others in storage. If it is not complete, the upload stops. Otherwise save what
    /// it gives, and check again: a round that found nothing new is not needed twice.
    RoundFirst,
    /// Stop, as after [`Report::NotRecognised`]. Uploading would overwrite something
    /// that this version cannot read.
    NotRecognised,
    /// The same, for a genuine file that only a later version can read.
    NeedsNewerVersion,
}

/// Shows that the own file in storage was looked at, for one upload of the file that was
/// saved then. Only [`Vault::check_before_upload`] gives it.
#[derive(Debug, PartialEq, Eq)]
pub struct ReadyUpload {
    /// None if nothing was saved.
    file: Option<[u8; 32]>,
}

/// The result of [`Vault::upload_started`].
#[derive(Debug, PartialEq, Eq)]
pub enum UploadStart {
    /// The client saves this state beside the file, in the same transaction. If that
    /// works, it uploads the file, and calls [`Vault::upload_finished`].
    Upload(SavedState, StartedUpload),
    /// Another file is saved since the check. Nothing changed. The upload starts again,
    /// with that one.
    OtherFile,
    /// This device was removed. Nothing changed, and the upload stops.
    Removed,
}

/// An upload that was marked as started.
#[derive(Debug, PartialEq, Eq)]
pub struct StartedUpload {
    file: [u8; 32],
}

/// The longest wait for an automatic upload, in minutes.
const MAX_WAIT_MINUTES: u64 = 60;

const MINUTE_MS: u64 = 60_000;

/// What a vault remembers of a file that is saved, or that the client got to save.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SavedFile {
    /// After a split this is still the old id, until the first file of the new one is
    /// saved.
    pub device: DeviceId,
    pub upload: Upload,
    length: usize,
    content_digest: [u8; 32],
    /// With the fingerprint of the file.
    pub state: SavedState,
    /// `Vault::changes` when it was sealed or unlocked.
    pub changes: u64,
    /// Whether it has a notice, so that it belongs in the storage that this device leaves.
    pub has_notice: bool,
}

impl SavedFile {
    fn is_too_large(&self) -> bool {
        self.length > MAX_UPLOAD_BYTES
    }
}

impl Saved {
    /// The state without a mark that is about another file.
    pub(super) fn known_state(&self) -> SavedState {
        let file = fingerprint(&self.file);
        let mark = if self.state.file == file {
            self.state.mark
        } else {
            UploadMark::None
        };
        SavedState {
            file,
            mark,
            ..self.state
        }
    }

    /// The state to save beside this file before the user gets a copy of it, a backup:
    /// its mark becomes started, but finished stays. The client saves it in the
    /// transaction in which it read this.
    ///
    /// Only for a vault that is locked or open read-only. An open one has to know it too:
    /// [`Vault::export_started`].
    pub fn exported(&self) -> SavedState {
        let mut state = self.known_state();
        if state.mark == UploadMark::None {
            state.mark = UploadMark::Started;
        }
        state
    }
}

impl FinishedUpload {
    /// Until when an automatic upload of the same contents waits, if it does.
    fn wait_end(&self, now_ms: u64) -> Option<u64> {
        let minutes = 1_u64.checked_shl(self.repeats).unwrap_or(MAX_WAIT_MINUTES);
        let wait = minutes.min(MAX_WAIT_MINUTES).saturating_mul(MINUTE_MS);
        // Not if the clock was set back to before that upload.
        let passed = now_ms.checked_sub(self.at_ms)?;
        (passed < wait).then_some(self.at_ms.saturating_add(wait))
    }
}

impl Vault {
    /// Describes a file with the contents of this vault. `last_tick` is the one in the
    /// notes of the file.
    pub(super) fn saved_as(
        &self,
        file: &[u8],
        sequence: u64,
        last_tick: u64,
        state: SavedState,
    ) -> Result<SavedFile, Error> {
        Ok(SavedFile {
            device: self.device,
            upload: Upload {
                sequence,
                short_fingerprint: short(&state.file),
                tick: last_tick,
            },
            length: file.len(),
            content_digest: content_digest(&self.shared, &self.slots)?,
            state,
            changes: self.changes,
            has_notice: false,
        })
    }

    /// What this vault knows beside the file with this fingerprint.
    pub(super) fn state_of(&self, file: [u8; 32], mark: UploadMark) -> SavedState {
        SavedState {
            file,
            mark,
            removed: self.removed,
            last_finished: self.last_finished,
        }
    }

    /// The state for the client to save beside the saved file.
    pub(super) fn new_state(&mut self, saved: SavedFile, mark: UploadMark) -> SavedState {
        let state = self.state_of(saved.state.file, mark);
        self.to_confirm = Some(SavedFile { state, ..saved });
        state
    }

    /// The saved file, unless it is still the one under an earlier id.
    pub(super) fn saved_file(&self) -> Option<SavedFile> {
        self.saved.filter(|file| file.device == self.device)
    }

    /// The files that can be the saved one: the last one that the client got to save, as
    /// long as it is not known whether that worked, and the one before it.
    ///
    /// Only for finding one of them in what others have. If the last one was never saved,
    /// nobody can know it, so it is never found.
    pub(super) fn possibly_saved(&self) -> impl Iterator<Item = SavedFile> {
        let files = self.to_confirm.into_iter().chain(self.saved);
        files.filter(|file| file.device == self.device)
    }

    pub(super) fn is_saved_file(&self, file: &[u8]) -> bool {
        let file = fingerprint(file);
        self.possibly_saved().any(|saved| saved.state.file == file)
    }

    /// Puts what the mark of the saved file says into the notes ("The saved
    /// vault", section 7 of merging).
    pub(super) fn follow_mark(&mut self, saved: &SavedFile, mark: UploadMark) {
        if mark != UploadMark::None {
            self.notes.add_upload(saved.upload);
        }
        if mark == UploadMark::Finished {
            self.notes.uploaded = Some((saved.upload.sequence, saved.content_digest));
        }
    }

    /// The upload that notes 7 names, which is the last one that finished. None also if
    /// it is no longer in notes 1.
    pub(super) fn finished_upload(&self) -> Option<&Upload> {
        let (sequence, _) = self.notes.uploaded?;
        let mut uploads = self.notes.uploads.iter();
        uploads.find(|upload| upload.sequence == sequence)
    }

    /// Whether the contents differ from the last upload that finished.
    pub fn needs_upload(&self, env: &dyn Env) -> Result<UploadNeed, Error> {
        self.check_not_read_only()?;
        if self.is_removed() {
            return Ok(UploadNeed::Removed);
        }
        if self.needs_saving() {
            return Ok(UploadNeed::SaveFirst);
        }
        let digest = content_digest(&self.shared, &self.slots)?;
        if self.notes.uploaded.is_some_and(|(_, last)| last == digest) {
            return Ok(UploadNeed::No);
        }
        if self.saved_file().is_some_and(|file| file.is_too_large()) {
            return Ok(UploadNeed::TooLarge);
        }
        let end = self
            .last_finished
            .filter(|last| last.content_digest == digest)
            .and_then(|last| last.wait_end(env.now_ms()));
        Ok(end.map_or(UploadNeed::Now, UploadNeed::After))
    }

    /// Step 1 of an upload: looks at this device's own file, which the client has just
    /// read from storage again. `None` if storage says that there is none. Changes
    /// nothing.
    ///
    /// If the download failed, the client does not call this: nobody knows then what
    /// the upload would overwrite. It stops, and tries again later. The same after
    /// `OutOfMemory`.
    pub fn check_before_upload(&self, stored: Option<&[u8]>) -> Result<UploadCheck, Error> {
        self.check_not_read_only()?;
        let ready = ReadyUpload {
            file: self.saved_file().map(|file| file.state.file),
        };
        let Some(bytes) = stored else {
            return Ok(UploadCheck::Continue(ready));
        };
        let device = self.device;
        let short_fingerprint = short(&fingerprint(bytes));
        Ok(match self.read_stored(&StoredFile { device, bytes })? {
            // Exactly the saved file: a copy of this device uploaded it.
            Ok(_) if self.is_saved_file(bytes) => UploadCheck::Continue(ready),
            Ok(_) if self.is_own_upload(short_fingerprint) => UploadCheck::Continue(ready),
            // It has nothing that this vault does not have.
            Ok(_) if self.merged_own == Some(short_fingerprint) => UploadCheck::Continue(ready),
            Ok(_) => UploadCheck::RoundFirst,
            Err(Report::Unreadable(_)) => UploadCheck::Continue(ready),
            Err(Report::NotRecognised(_)) => UploadCheck::NotRecognised,
            // The only other reason.
            Err(_) => UploadCheck::NeedsNewerVersion,
        })
    }

    /// Whether a file with this short fingerprint is in notes 1.
    pub(super) fn is_own_upload(&self, short_fingerprint: [u8; 8]) -> bool {
        let mut uploads = self.notes.uploads.iter();
        uploads.any(|upload| upload.short_fingerprint == short_fingerprint)
    }

    /// Step 2 of an upload, *started*: right before the client uploads the saved file.
    ///
    /// `TooLarge` for a file over 4 MiB.
    ///
    /// If this file was marked as finished before, this vault still says that
    /// storage has it, but the state to save does not.
    pub fn upload_started(
        &mut self,
        saved: &Saved,
        ready: ReadyUpload,
    ) -> Result<UploadStart, Error> {
        self.check_not_read_only()?;
        self.check_saved(Some(saved))?;
        if self.is_removed() {
            return Ok(UploadStart::Removed);
        }
        let file = self.saved_file();
        let Some(file) = file.filter(|file| ready.file == Some(file.state.file)) else {
            return Ok(UploadStart::OtherFile);
        };
        if file.is_too_large() {
            return Err(Error::TooLarge);
        }
        let state = self.new_state(file, UploadMark::Started);
        self.follow_mark(&file, state.mark);
        let file = state.file;
        Ok(UploadStart::Upload(state, StartedUpload { file }))
    }

    /// Step 4 of an upload, *finished*: storage has the file now. Gives the state to save
    /// beside it, or `None` if another file was saved meanwhile. Then nothing changed, and
    /// that one still needs an upload. Also `None` for a file with a notice
    /// ([`Vault::seal_notice`]): it is in the storage that this device leaves.
    ///
    /// After `SavedVaultChanged`, the client unlocks what is saved, and calls this on that
    /// vault with the same `upload`. The file can still be the one that was uploaded.
    ///
    /// This also works if the device was removed meanwhile, because the upload is
    /// not taken back. An upload whose end is never marked does no harm: a later round
    /// finds the file in storage.
    pub fn upload_finished(
        &mut self,
        env: &dyn Env,
        saved: &Saved,
        upload: &StartedUpload,
    ) -> Result<Option<SavedState>, Error> {
        self.check_not_read_only()?;
        self.check_saved(Some(saved))?;
        let file = self.saved_file();
        let is_it = |file: &SavedFile| file.state.file == upload.file && !file.has_notice;
        let Some(file) = file.filter(is_it) else {
            return Ok(None);
        };
        let content_digest = file.content_digest;
        let last = self.last_finished;
        let same = last.filter(|last| last.content_digest == content_digest);
        self.last_finished = Some(FinishedUpload {
            content_digest,
            at_ms: env.now_ms(),
            repeats: same.map_or(0, |last| last.repeats.saturating_add(1)),
        });
        let state = self.new_state(file, UploadMark::Finished);
        self.follow_mark(&file, state.mark);
        Ok(Some(state))
    }

    /// Marks the saved file as started, because the user gets a copy of it: a backup.
    /// The client saves the state in the same transaction, before it gives the copy
    /// away. Without this, the device would not know its own backup once that is
    /// restored elsewhere, and would take a new id.
    ///
    /// The copy has only what is saved. If [`Vault::needs_saving`] is true, the client
    /// saves the vault first.
    ///
    /// This uploads nothing. It is also for a file over 4 MiB and for a removed device. A
    /// finished upload stays finished. For a vault that is locked or open read-only there
    /// is [`Saved::exported`].
    pub fn export_started(&mut self, saved: &Saved) -> Result<SavedState, Error> {
        self.check_not_read_only()?;
        self.check_saved(Some(saved))?;
        let file = self.saved.ok_or(Error::SavedVaultChanged)?;
        let mark = saved.exported().mark;
        // An upload under an earlier id is none of this device.
        if file.device == self.device {
            self.follow_mark(&file, mark);
        }
        Ok(self.new_state(file, mark))
    }

    /// The contents of a pairing code, for [`write_pairing`](crate::write_pairing)
    /// ("Contents" in section 4 of the codes). The client uploads first if that is
    /// needed, then reads the file of this device from storage again: `stored`. Needs an
    /// [`Approval`].
    ///
    /// `StorageChanged` if that is not the file whose upload finished last. Unless
    /// [`Vault::needs_upload`] gives `No`, this gives `TooLarge` if that does, and otherwise
    /// `InvalidValue`: also if the vault must be saved first or this device was removed.
    pub fn pairing(
        &self,
        env: &dyn Env,
        approval: Approval,
        stored: &[u8],
        storage: Storage,
    ) -> Result<Pairing, Error> {
        approval.check(self)?;
        match self.needs_upload(env)? {
            UploadNeed::No => {}
            UploadNeed::TooLarge => return Err(Error::TooLarge),
            _ => return Err(Error::InvalidValue),
        }
        let short_fingerprint = short(&fingerprint(stored));
        let own = self
            .finished_upload()
            .filter(|last| last.short_fingerprint == short_fingerprint)
            .ok_or(Error::StorageChanged)?;

        let others = self.notes.known.keys().filter_map(|device| {
            let file = self.notes.newest_known(*device)?;
            let is_removed = self.shared.is_removed(*device);
            (!is_removed).then_some((*device, file.sequence, file.short_fingerprint))
        });
        let own = (self.device, own.sequence, own.short_fingerprint);
        let mut devices: Vec<_> = others.chain([own]).collect();
        devices.sort_unstable();
        Ok(Pairing {
            vault: self.id,
            secret: self.secret(),
            storage,
            slots: read_header(stored)?.slots.fingerprint(),
            devices,
        })
    }

    /// Reads a storage update code for this vault. One for another vault gives
    /// `WrongCredential`, as a wrong password does. `WrongPlace` only if its writer had the
    /// key of this vault, and named another one.
    pub fn read_storage_update(&self, code: &str, password: &str) -> Result<Storage, Error> {
        let (vault, storage) = read_storage_update(code, password, Some(&self.key))?;
        if vault != self.id {
            return Err(Error::WrongPlace);
        }
        Ok(storage)
    }

    /// Whether another device removed this one: that is saved, or the vault says
    /// it.
    ///
    /// Then this vault is only shown and exported. Every edit gives `ReadOnly`, but what
    /// was edited before can still be saved. The client offers to join as a new device
    /// ([`Vault::join`]), beside this vault.
    pub fn is_removed(&self) -> bool {
        self.removed || self.shared.is_removed(self.device)
    }
}

#[cfg(test)]
mod tests {
    use super::{
        FinishedUpload, Saved, SavedState, UploadCheck, UploadMark, UploadNeed, UploadStart,
    };
    use crate::cbor::{Value, decode, encode};
    use crate::crypto::{HashSetting, VaultKey};
    use crate::limits::MAX_UPLOAD_BYTES;
    use crate::testing::{A, B, BODY, C, N, at, example_slots, hex, with_lock};
    use crate::vault::testing::{
        DAY, Machine, NOW, Other, PASSWORD, World, entry, example, file, key, name, open, place,
        ready, secret, snapshot,
    };
    use crate::{
        Answers, Approval, ClockReport, DeviceId, Error, Field, Known, NewVault, Notice, Record,
        Report, Storage, StoredFile, ToSave, Upload, Vault, VaultId, content_digest, decode_body,
        fingerprint, open_file, read_header, read_pairing, write_pairing, write_storage_update,
    };
    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    const MINUTE: u64 = 60_000;

    fn digest(vault: &Vault) -> [u8; 32] {
        content_digest(&vault.shared, &vault.slots).unwrap()
    }

    fn storage() -> Storage {
        Storage::Server {
            address: "https://sync.example".to_owned().into(),
            device_code: "code-1".to_owned().into(),
        }
    }

    fn uploads(vault: &Vault) -> Vec<u64> {
        let uploads = vault.notes.uploads.iter();
        uploads.map(|upload| upload.sequence).collect()
    }

    /// The laptop moves to another storage. The phone still reads the old one.
    #[test]
    fn only_one_file_has_the_notice() {
        let (mut old, mut laptop) = World::new();
        let mut phone = old.join();
        old.sync(&mut laptop);
        let saved = laptop.save(&mut old.env).unwrap();
        let stored = laptop.finish_upload(&old.env, &saved);
        let digest = laptop.notes.uploaded;

        for notice in [Notice::StorageMoved, Notice::FreshKeys] {
            old.env.now += 1000;
            let env = &mut old.env;
            let base = laptop.save(env).unwrap();
            let sealed = laptop.seal_notice(env, Some(&base), notice).unwrap();
            laptop.confirm_saved(&sealed).unwrap();
            assert!(laptop.needs_saving(), "the next file is without it");
            let (started, upload) = laptop.start_upload(&sealed);
            let uploads = laptop.notes.uploads.clone();
            let finished = laptop.upload_finished(&old.env, &started, &upload);
            assert_eq!(finished, Ok(None), "it is in the old storage");
            assert_eq!(laptop.notes.uploaded, digest);

            // The same after a crash.
            let mut opened = open(&old.env, &started).unwrap();
            assert!(opened.needs_saving());
            assert_eq!(opened.notes.moved, None);
            assert_eq!(opened.notes.uploads, uploads);
            let finished = opened.upload_finished(&old.env, &started, &upload);
            assert_eq!(finished, Ok(None));
            let next = opened.save(&mut old.env).unwrap();
            assert!(!opened.needs_saving());
            let (_, body) = open_file(&next.file, &key(), None).unwrap();
            let (_, notes) = decode_body(&body, 1, opened.device).unwrap();
            assert_eq!(notes.moved, None);

            old.stored.insert(laptop.device, started.file);
            let kind = if notice == Notice::StorageMoved { 1 } else { 2 };
            let date_ms = old.env.now;
            let reports = old.sync(&mut phone);
            assert_eq!(
                reports,
                [Report::Moved {
                    device: laptop.device,
                    kind,
                    date_ms
                }]
            );
        }

        // The phone moves too. It knows the file with the notice, and nobody was copied.
        let next = laptop.save(&mut old.env).unwrap();
        let next = laptop.finish_upload(&old.env, &next);
        let mut new = World {
            env: old.env,
            stored: [(laptop.device, next.file)].into(),
        };
        let (device, reports) = (phone.device, new.sync(&mut phone));
        assert!(
            reports
                .iter()
                .all(|report| matches!(report, Report::Missing(_))),
            "{reports:?}"
        );
        new.upload(&mut phone);
        assert_eq!(new.sync(&mut laptop), []);
        assert_eq!((phone.device, laptop.device), (device, place().1));
        assert_ne!(stored.state.file, [0; 32]);
    }

    /// The device connects to a storage in which its own notice still is.
    #[test]
    fn own_file_with_a_notice_is_no_finished_upload() {
        let (mut world, mut laptop) = World::new();
        let env = &mut world.env;
        laptop.edit(env, entry(), vec![name("new")]).unwrap();
        let base = laptop.save(env).unwrap();
        let sealed = laptop.seal_notice(env, Some(&base), Notice::StorageMoved);
        let sealed = sealed.unwrap();
        laptop.confirm_saved(&sealed).unwrap();
        let (started, _) = laptop.start_upload(&sealed);
        world.stored.insert(laptop.device, started.file.clone());

        let mut opened = open(&world.env, &started).unwrap();
        world.round(&mut opened);
        assert_eq!(opened.device, laptop.device, "nobody was copied");
        assert_eq!(opened.notes.uploaded, None);
        let base = opened.save(&mut world.env).unwrap();
        assert_eq!(opened.needs_upload(&world.env), Ok(UploadNeed::Now));

        // Nor does it say that the storage lost the upload after it.
        let (saved, upload) = opened.start_upload(&base);
        opened.upload_finished(&world.env, &saved, &upload).unwrap();
        assert!(opened.notes.uploaded.is_some());
        let (reports, _) = world.round(&mut opened);
        assert!(!reports.contains(&Report::StorageWentBack), "{reports:?}");
        assert_eq!(opened.notes.uploaded, None);
    }

    #[test]
    fn a_removed_device_leaves_no_notice() {
        let (mut world, mut laptop) = World::new();
        let mut phone = world.join();
        world.sync(&mut laptop);
        let device = phone.device;
        world.remove(&mut laptop, device);
        world.upload(&mut laptop);
        let saved = phone.save(&mut world.env).unwrap();
        let saved = world.learn_removal(&mut phone, &saved);
        let env = &mut world.env;
        let sealed = phone.seal_notice(env, Some(&saved), Notice::StorageMoved);
        assert_eq!(sealed, Err(Error::ReadOnly));
    }

    #[test]
    fn finished_upload_ends_the_need() {
        let env = &mut Machine::at(NOW);
        let mut vault = example();
        assert_eq!(vault.needs_upload(env), Ok(UploadNeed::Now));
        let sealed = vault.save(env).unwrap();
        assert_eq!(vault.needs_upload(env), Ok(UploadNeed::Now));

        let (started, upload) = vault.start_upload(&sealed);
        let mark = UploadMark::Started;
        assert_eq!(
            started.state,
            SavedState {
                mark,
                ..sealed.state
            }
        );
        let last = *vault.notes.uploads.last().unwrap();
        assert_eq!(last.sequence, 2);
        assert_eq!(last.short_fingerprint, fingerprint(&sealed.file)[..8]);
        assert_eq!(last.tick, vault.notes.last_tick);
        assert_eq!(vault.notes.uploaded, None);
        assert_eq!(vault.needs_upload(env), Ok(UploadNeed::Now));

        env.now += 7;
        let finished = vault.upload_finished(env, &started, &upload).unwrap();
        let finished = finished.unwrap();
        let last_finished = FinishedUpload {
            content_digest: digest(&vault),
            at_ms: NOW + 7,
            repeats: 0,
        };
        assert_eq!(
            finished,
            SavedState {
                file: fingerprint(&sealed.file),
                mark: UploadMark::Finished,
                removed: false,
                last_finished: Some(last_finished),
            }
        );
        assert_eq!(vault.notes.uploaded, Some((2, digest(&vault))));
        assert_eq!(vault.needs_upload(env), Ok(UploadNeed::No));
        // The marks are saved beside the file, so it needs no new one.
        assert!(!vault.needs_saving());

        // Opened again, it is the same.
        let saved = Saved {
            file: sealed.file,
            state: finished,
        };
        let opened = open(env, &saved).unwrap();
        assert_eq!(opened.notes.uploads, vault.notes.uploads);
        assert_eq!(opened.notes.uploaded, vault.notes.uploaded);
        assert_eq!(opened.needs_upload(env), Ok(UploadNeed::No));

        // Changed notes alone never cause an upload, a changed name does.
        let resealed = vault.save(env).unwrap();
        assert_eq!(vault.needs_upload(env), Ok(UploadNeed::No));
        assert_eq!(resealed.state.mark, UploadMark::None);
        assert_eq!(resealed.state.last_finished, Some(last_finished));
        vault.edit(env, entry(), vec![name("new")]).unwrap();
        vault.save(env).unwrap();
        assert_eq!(vault.needs_upload(env), Ok(UploadNeed::Now));
    }

    /// Also a changed slot causes an upload: another device needs the password.
    #[test]
    fn new_kit_needs_an_upload() {
        let env = &mut Machine::at(NOW);
        let mut vault = example();
        let sealed = vault.save(env).unwrap();
        vault.finish_upload(env, &sealed);
        let mut only_slot = vault.slots.clone();
        let stamp = at(vault.device, vault.notes.last_tick + 1);
        only_slot
            .set_recovery(env, vault.id, stamp, None, with_lock(&vault.key))
            .unwrap();
        vault.slots = only_slot;
        assert_eq!(vault.needs_upload(env), Ok(UploadNeed::Now));
    }

    /// The example in section 9 of merging: file 7 is marked as started, then the
    /// upload fails.
    #[test]
    fn failed_upload_is_needed_again() {
        let env = &mut Machine::at(NOW);
        let mut vault = example();
        let mut sealed = vault.save(env).unwrap();
        for _ in 3..=6 {
            sealed = vault.save(env).unwrap();
        }
        let sixth = vault.finish_upload(env, &sealed);
        let digest_of_6 = digest(&vault);
        vault.edit(env, entry(), vec![name("new")]).unwrap();
        sealed = vault.save(env).unwrap();
        let (saved, _) = vault.start_upload(&sealed);
        assert_eq!(saved.state.last_finished, sixth.state.last_finished);

        let mut opened = open(env, &saved).unwrap();
        assert_eq!(uploads(&opened), [6, 7]);
        assert_eq!(opened.notes.uploaded, Some((6, digest_of_6)));
        assert_eq!(opened.needs_upload(env), Ok(UploadNeed::Now));
        // Trying it again does not list it twice.
        opened.finish_upload(env, &saved);
        assert_eq!(uploads(&opened), [6, 7]);
        assert_eq!(opened.needs_upload(env), Ok(UploadNeed::No));
    }

    #[test]
    fn edit_during_an_upload_is_uploaded_later() {
        let env = &mut Machine::at(NOW);
        let mut vault = example();
        let sealed = vault.save(env).unwrap();
        let uploaded = digest(&vault);
        let (saved, upload) = vault.start_upload(&sealed);
        // Not saved yet: the saved file is still the uploaded one.
        vault.edit(env, entry(), vec![name("new")]).unwrap();
        let state = vault.upload_finished(env, &saved, &upload).unwrap();
        let last = state.unwrap().last_finished.unwrap();
        assert_eq!(last.content_digest, uploaded);
        assert_eq!(vault.notes.uploaded, Some((2, uploaded)));
        assert_eq!(vault.needs_upload(env), Ok(UploadNeed::SaveFirst));
        vault.save(env).unwrap();
        assert_eq!(vault.needs_upload(env), Ok(UploadNeed::Now));
    }

    /// Unsaved changes are in no file that could be uploaded, also if storage has all other
    /// contents.
    #[test]
    fn vault_with_changes_is_saved_before_an_upload() {
        let env = &mut Machine::at(NOW);
        let new = NewVault {
            password: PASSWORD,
            setting: HashSetting::LowMemory,
            vault_name: "Home",
            device_name: "Laptop",
            kit: None,
        };
        let (never_saved, _) = Vault::create(env, &new, ClockReport::default()).unwrap();
        assert_eq!(never_saved.needs_upload(env), Ok(UploadNeed::SaveFirst));

        let (mut world, mut vault) = World::new();
        assert_eq!(vault.needs_upload(&world.env), Ok(UploadNeed::No));
        vault.edit(&world.env, entry(), vec![name("new")]).unwrap();
        assert_eq!(vault.needs_upload(&world.env), Ok(UploadNeed::SaveFirst));
        // Sealing alone does not save it.
        vault.seal_next(&mut world.env, None).unwrap();
        assert_eq!(vault.needs_upload(&world.env), Ok(UploadNeed::SaveFirst));
        vault.save(&mut world.env).unwrap();
        assert_eq!(vault.needs_upload(&world.env), Ok(UploadNeed::Now));
    }

    /// A second save between looking at storage and uploading, or during the upload.
    #[test]
    fn only_the_file_that_was_checked_is_uploaded() {
        let env = &mut Machine::at(NOW);
        let mut vault = example();
        vault.save(env).unwrap();
        let ready = ready(&vault);
        let second = vault.save(env).unwrap();
        let before = snapshot(&vault);
        let started = vault.upload_started(&second, ready);
        assert_eq!(started, Ok(UploadStart::OtherFile));
        assert_eq!(snapshot(&vault), before);

        let (_, upload) = vault.start_upload(&second);
        let mut third = vault.save(env).unwrap();
        assert_eq!(uploads(&vault), [3]);
        // The user got a copy of the third file, so it has a mark, but not by this upload.
        third.state = vault.export_started(&third).unwrap();
        vault.confirm_saved(&third).unwrap();
        let before = snapshot(&vault);
        assert_eq!(vault.upload_finished(env, &third, &upload), Ok(None));
        assert_eq!(snapshot(&vault), before);
        assert_eq!(vault.needs_upload(env), Ok(UploadNeed::Now));

        // The second one may have arrived. The vault still knows it.
        vault.finish_upload(env, &third);
        assert_eq!(uploads(&vault), [3, 4]);
    }

    /// Another vault can have looked at storage, under another id.
    #[test]
    fn check_of_another_vault_does_not_count() {
        let env = &mut Machine::at(NOW);
        let mut vault = example();
        let saved = vault.save(env).unwrap();
        let mut never_saved = example();
        never_saved.saved = None;
        for other in [&example(), &never_saved] {
            let started = vault.upload_started(&saved, ready(other));
            assert_eq!(started, Ok(UploadStart::OtherFile));
        }
    }

    /// The first upload arrived, so what this vault still says is true. After a
    /// restart the device uploads once more.
    #[test]
    fn starting_a_finished_upload_again_can_only_cause_one_more() {
        let env = &mut Machine::at(NOW);
        let mut vault = example();
        let sealed = vault.save(env).unwrap();
        let saved = vault.finish_upload(env, &sealed);
        let (saved, _) = vault.start_upload(&saved);
        assert_eq!(saved.state.mark, UploadMark::Started);
        assert_eq!(vault.needs_upload(env), Ok(UploadNeed::No));

        let opened = open(env, &saved).unwrap();
        assert_eq!(uploads(&opened), [2]);
        let wait = UploadNeed::After(NOW + MINUTE);
        assert_eq!(opened.needs_upload(env), Ok(wait));
    }

    // Exports.

    /// Like a started upload, but it can also be too large for one, and the device can
    /// be removed.
    #[test]
    fn exported_file_is_noted() {
        let env = &mut Machine::at(NOW);
        let filler = Field::Single(at(A, 1), Value::Bytes(vec![7; MAX_UPLOAD_BYTES]));
        for (is_large, is_removed) in [(false, false), (true, false), (false, true)] {
            let mut vault = example();
            if is_large {
                vault.shared.settings.insert(99, filler.clone());
            }
            vault.removed = is_removed;
            let sealed = vault.save(env).unwrap();
            // A client without an open vault does the same.
            let alone = sealed.exported();
            let exported = vault.export_started(&sealed).unwrap();
            assert_eq!(exported, alone);
            let mark = UploadMark::Started;
            assert_eq!(
                exported,
                SavedState {
                    mark,
                    ..sealed.state
                }
            );
            assert_eq!(uploads(&vault), [2]);
            assert_eq!(vault.notes.uploaded, None);
            // Again after a restart.
            let file = sealed.file;
            let mut opened = open(
                env,
                &Saved {
                    file,
                    state: exported,
                },
            )
            .unwrap();
            assert_eq!(uploads(&opened), [2]);
            let again = opened.save(env).unwrap();
            let exported = opened.export_started(&again).unwrap();
            assert_eq!(exported, again.exported());
            assert_eq!(exported.mark, mark);
            assert_eq!(uploads(&opened), [2, 3]);
        }
    }

    #[test]
    fn finished_upload_stays_finished_after_an_export() {
        let env = &mut Machine::at(NOW);
        let mut vault = example();
        let sealed = vault.save(env).unwrap();
        let saved = vault.finish_upload(env, &sealed);
        let before = vault.notes.clone();
        assert_eq!(vault.export_started(&saved), Ok(saved.state));
        assert_eq!(vault.notes, before);
        assert_eq!(saved.exported(), saved.state);
        // A mark that is about another file is none.
        let other = Saved {
            file: vault.save(env).unwrap().file,
            ..saved
        };
        assert_eq!(other.exported().mark, UploadMark::Started);
        assert_eq!(other.exported().file, fingerprint(&other.file));
    }

    /// Only the notes are newer than the last upload, so nothing has to be uploaded
    /// for a pairing code. A round changes nothing either.
    #[test]
    fn exported_file_does_not_hide_the_last_upload() {
        let (mut world, mut vault) = World::new();
        let file = world.stored[&vault.device].clone();
        let uploaded = vault.notes.uploaded;
        world.export(&mut vault);
        assert!(
            vault
                .pairing(&world.env, Approval::for_tests(&vault), &file, storage())
                .is_ok()
        );
        assert_eq!(world.round(&mut vault), (vec![], ToSave::Nothing));
        assert_eq!(vault.notes.uploaded, uploaded);
        assert_eq!(vault.needs_upload(&world.env), Ok(UploadNeed::No));

        // An older file is still an older one.
        vault.edit(&world.env, entry(), vec![name("new")]).unwrap();
        world.upload(&mut vault);
        world.export(&mut vault);
        let changed = vault.pairing(&world.env, Approval::for_tests(&vault), &file, storage());
        assert_eq!(changed.err(), Some(Error::StorageChanged));
        world.stored.insert(vault.device, file);
        let went_back = (vec![Report::StorageWentBack], ToSave::File);
        assert_eq!(world.round(&mut vault), went_back);
        assert_eq!(vault.notes.uploaded, None);
    }

    /// Many local saves without an upload are not uploads.
    #[test]
    fn saves_are_not_noted_as_uploads() {
        let env = &mut Machine::at(NOW);
        let mut vault = example();
        for _ in 0..25 {
            vault.save(env).unwrap();
        }
        assert!(uploads(&vault).is_empty());
        let sealed = vault.save(env).unwrap();
        vault.finish_upload(env, &sealed);
        assert_eq!(uploads(&vault), [27]);
    }

    #[test]
    fn removed_device_never_uploads() {
        let env = &mut Machine::at(NOW);
        let mark = Value::Array(vec![
            Value::Uint(0),
            Value::Bytes(vec![0; 8]),
            Value::Uint(NOW),
        ]);
        let by_state = |vault: &mut Vault| vault.removed = true;
        let by_mark = |vault: &mut Vault| {
            let id = vault.device.0.to_vec();
            let record = vault.shared.devices.get_mut(&id).unwrap();
            record.insert(4, Field::Mark(mark.clone()));
        };
        let removals: [&dyn Fn(&mut Vault); 2] = [&by_state, &by_mark];
        for remove in removals {
            let mut vault = example();
            let sealed = vault.save(env).unwrap();
            assert!(!vault.is_removed());

            // The upload that was running may finish.
            let mut running = open(env, &sealed).unwrap();
            let (saved, upload) = running.start_upload(&sealed);
            remove(&mut running);
            let finished = running.upload_finished(env, &saved, &upload).unwrap();
            assert_eq!(finished.unwrap().mark, UploadMark::Finished);

            remove(&mut vault);
            assert!(vault.is_removed());
            assert_eq!(vault.needs_upload(env), Ok(UploadNeed::Removed));
            let ready = ready(&vault);
            let mut unsaved = open(env, &sealed).unwrap();
            unsaved.edit(env, entry(), vec![name("new")]).unwrap();
            remove(&mut unsaved);
            assert_eq!(unsaved.needs_upload(env), Ok(UploadNeed::Removed));
            let before = snapshot(&vault);
            let started = vault.upload_started(&sealed, ready);
            assert_eq!(started, Ok(UploadStart::Removed));
            assert_eq!(snapshot(&vault), before);
            // It can still be saved, and opened to export it.
            let sealed = vault.save(env).unwrap();
            assert!(open(env, &sealed).unwrap().is_removed());
        }

        // Removing another device changes nothing here.
        let mut vault = example();
        let record: Record = [(4, Field::Mark(mark.clone()))].into();
        vault.shared.devices.insert(B.0.to_vec(), record);
        assert!(!vault.is_removed());
    }

    /// Storage keeps returning a wrong file, so notes 7 is removed after every
    /// upload.
    #[test]
    fn repeated_uploads_wait_longer() {
        let env = &mut Machine::at(NOW);
        let mut vault = example();
        let mut sealed = vault.save(env).unwrap();
        for (repeats, minutes) in [(0, 1), (1, 2), (2, 4), (3, 8), (4, 16), (5, 32), (6, 60)] {
            sealed = vault.finish_upload(env, &sealed);
            let last = sealed.state.last_finished.unwrap();
            assert_eq!((last.repeats, last.at_ms), (repeats, env.now));
            assert_eq!(vault.needs_upload(env), Ok(UploadNeed::No));

            vault.notes.uploaded = None;
            let end = env.now + minutes * MINUTE;
            let wait = Ok(UploadNeed::After(end));
            assert_eq!(vault.needs_upload(env), wait, "{repeats}");
            assert_eq!(vault.needs_upload(&Machine::at(end - 1)), wait);
            assert_eq!(vault.needs_upload(&Machine::at(end)), Ok(UploadNeed::Now));
            // The clock was set back.
            let earlier = &Machine::at(env.now - 1);
            assert_eq!(vault.needs_upload(earlier), Ok(UploadNeed::Now));

            env.now = end;
            sealed = vault.save(env).unwrap();
        }
        // Other contents do not wait, and count from 0 again.
        vault.edit(env, entry(), vec![name("new")]).unwrap();
        sealed = vault.save(env).unwrap();
        assert_eq!(vault.needs_upload(env), Ok(UploadNeed::Now));
        sealed = vault.finish_upload(env, &sealed);
        assert_eq!(sealed.state.last_finished.unwrap().repeats, 0);
    }

    #[test]
    fn waiting_survives_every_number() {
        let env = &mut Machine::at(u64::MAX);
        let mut vault = example();
        let last = FinishedUpload {
            content_digest: digest(&vault),
            at_ms: u64::MAX,
            repeats: u32::MAX,
        };
        vault.last_finished = Some(last);
        vault.pretend_saved();
        let need = vault.needs_upload(env);
        assert_eq!(need, Ok(UploadNeed::After(u64::MAX)));
        // It cannot count further.
        vault.check_clock(
            env,
            ClockReport {
                jumped_ms: u64::MAX,
                ..ClockReport::default()
            },
        );
        let sealed = vault.save(env).unwrap();
        let sealed = vault.finish_upload(env, &sealed);
        assert_eq!(sealed.state.last_finished, Some(last));
    }

    /// Files are 101 bytes, the slots, whole blocks of 32 KiB and a tag: the
    /// largest one that is uploaded has 127 blocks.
    #[test]
    fn files_over_4_mib_are_not_uploaded() {
        let env = &mut Machine::at(NOW);
        for (blocks, fits) in [(127, true), (128, false)] {
            let mut vault = example();
            let filler = Value::Bytes(vec![7; blocks * 32_768 - 1000]);
            let filler = Field::Single(at(A, 1), filler);
            vault.shared.settings.insert(99, filler);
            let sealed = vault.save(env).unwrap();
            assert_eq!(sealed.file.len(), 101 + 427 + blocks * 32_768 + 16);
            assert_eq!(sealed.file.len() <= MAX_UPLOAD_BYTES, fits);
            if fits {
                assert_eq!(vault.needs_upload(env), Ok(UploadNeed::Now));
                vault.finish_upload(env, &sealed);
                continue;
            }
            assert_eq!(vault.needs_upload(env), Ok(UploadNeed::TooLarge));
            let ready = ready(&vault);
            let before = snapshot(&vault);
            let started = vault.upload_started(&sealed, ready);
            assert_eq!(started, Err(Error::TooLarge));
            assert!(snapshot(&vault) == before);
            let pairing = vault.pairing(env, Approval::for_tests(&vault), &sealed.file, storage());
            assert_eq!(pairing.err(), Some(Error::TooLarge));

            // Contents that storage has already need no upload, whatever the size.
            vault.notes.uploaded = Some((1, digest(&vault)));
            assert_eq!(vault.needs_upload(env), Ok(UploadNeed::No));
        }
    }

    // Step 1 of an upload.

    #[test]
    fn own_file_in_storage_decides_how_an_upload_goes_on() {
        let env = &mut Machine::at(NOW);
        let mut vault = example();
        let sealed = vault.save(env).unwrap();
        let first = vault.finish_upload(env, &sealed).file;
        vault.edit(env, entry(), vec![name("new")]).unwrap();
        let sealed = vault.save(env).unwrap();
        let last = vault.finish_upload(env, &sealed).file;
        // An upload whose reply was lost.
        vault.edit(env, entry(), vec![name("newer")]).unwrap();
        let started = vault.save(env).unwrap();
        let started = vault.start_upload(&started).0.file;
        // Saved once, but storage never got it from this device.
        vault.edit(env, entry(), vec![name("newest")]).unwrap();
        let only_saved = vault.save(env).unwrap().file;
        let saved = vault.save(env).unwrap();
        let is_saved = saved.file.clone();

        let changed = |at: usize, byte: u8| {
            let mut file = last.clone();
            file[at] = byte;
            file
        };
        let large = |mut file: Vec<u8>| {
            file.resize(MAX_UPLOAD_BYTES + 1, 0);
            file
        };
        let own = Other::new(place().1, 9);
        let newer = own.file_for(2, place().0, &key());
        // This device can have had a later version, and gone back.
        let known_newer = Other::new(place().1, 10).file_for(2, place().0, &key());
        vault.notes.uploads.push(Upload {
            sequence: 10,
            short_fingerprint: *fingerprint(&known_newer).first_chunk().unwrap(),
            tick: 1,
        });
        let mut later_body = decode(&hex(BODY)).unwrap().into_map().unwrap();
        later_body.push((6, Value::Null));
        let later_body = encode(&Value::Map(later_body)).unwrap();
        let later_body = file(1, 9, example_slots(), &later_body);
        let other_key = VaultKey::from_bytes(&[7; 32]).unwrap();

        // By name, because each comes with something else.
        const CONTINUE: &str = "Continue";
        const NEEDS_NEWER_VERSION: &str = "NeedsNewerVersion";
        const NOT_RECOGNISED: &str = "NotRecognised";
        const ROUND_FIRST: &str = "RoundFirst";
        for (what, stored, expected) in [
            ("nothing", None, CONTINUE),
            ("the last upload", Some(last.clone()), CONTINUE),
            ("an earlier upload", Some(first), CONTINUE),
            ("a started upload", Some(started), CONTINUE),
            // A copy uploaded it, and has nothing that this device does not have.
            ("the saved file", Some(is_saved), CONTINUE),
            ("a file that was only saved", Some(only_saved), ROUND_FIRST),
            ("a file of a copy", Some(own.file()), ROUND_FIRST),
            // Unreadable.
            ("empty", Some(vec![]), CONTINUE),
            ("something else", Some(b"no vault".to_vec()), CONTINUE),
            ("cut short", Some(last[..last.len() - 1].to_vec()), CONTINUE),
            ("damaged", Some(changed(300, last[300] ^ 1)), CONTINUE),
            ("another device", Some(Other::new(B, 1).file()), CONTINUE),
            (
                "another vault",
                Some(own.file_for(1, VaultId([7; 16]), &key())),
                CONTINUE,
            ),
            (
                "another key",
                Some(own.file_for(1, place().0, &other_key)),
                CONTINUE,
            ),
            ("another format", Some(changed(5, 3)), NOT_RECOGNISED),
            ("another type", Some(changed(6, 2)), NOT_RECOGNISED),
            // Over 4 MiB, only the start decides.
            ("too large", Some(large(last.clone())), NOT_RECOGNISED),
            ("large, other", Some(large(vec![7])), CONTINUE),
            (
                "large, another format",
                Some(large(changed(5, 3))),
                NOT_RECOGNISED,
            ),
            (
                "large, another type",
                Some(large(changed(6, 2))),
                NOT_RECOGNISED,
            ),
            ("a later version", Some(newer), NEEDS_NEWER_VERSION),
            ("later contents", Some(later_body), NEEDS_NEWER_VERSION),
            // This is decided before looking at the uploads.
            ("a known one", Some(known_newer), NEEDS_NEWER_VERSION),
        ] {
            let check = vault.check_before_upload(stored.as_deref()).unwrap();
            let shown = format!("{check:?}");
            assert_eq!(shown.split('(').next(), Some(expected), "{what}");
            let UploadCheck::Continue(ready) = check else {
                continue;
            };
            let mut vault = open(env, &saved).unwrap();
            let started = vault.upload_started(&saved, ready);
            assert!(matches!(started, Ok(UploadStart::Upload(..))), "{what}");
        }
    }

    /// This device has uploaded so often that it no longer knows its old file in storage,
    /// which has nothing new. After one round it can upload.
    #[test]
    fn round_for_an_unknown_file_is_needed_only_once() {
        let (mut world, mut vault) = World::new();
        let old = world.stored[&vault.device].clone();
        let mut upload = vault.notes.uploads[0];
        vault.notes.uploads = (5..1005_u32)
            .map(|number| {
                upload.sequence = number.into();
                upload.short_fingerprint[..4].clone_from_slice(&number.to_be_bytes());
                upload
            })
            .collect();
        vault.edit(&world.env, entry(), vec![name("new")]).unwrap();
        vault.save(&mut world.env).unwrap();
        let check = |vault: &Vault| vault.check_before_upload(Some(&old)).unwrap();
        assert_eq!(check(&vault), UploadCheck::RoundFirst);

        // It has to be a complete round with this file, after which nothing has to be saved.
        let mut b = Other::new(B, 1);
        b.shared.settings.insert(99, Field::Mark(Value::Null));
        world.stored.insert(B, b.file());
        let files = [
            StoredFile {
                device: vault.device,
                bytes: &old,
            },
            StoredFile {
                device: B,
                bytes: &world.stored[&B],
            },
        ];
        for (files, stops) in [(&files[..0], false), (&files[..1], true), (&files, false)] {
            let round = vault.prepare_round(&mut world.env, files, None, Answers::default());
            let round = round.unwrap();
            let to_save = if stops {
                vault.stop(round)
            } else {
                vault.finish(round)
            };
            // The stopped one removes what the notes say about the last upload, and the
            // last one has news of B.
            if !files.is_empty() {
                assert_eq!(to_save, Ok(ToSave::File));
                vault.save(&mut world.env).unwrap();
            }
            assert_eq!(check(&vault), UploadCheck::RoundFirst);
        }
        let (reports, to_save) = world.round(&mut vault);
        assert_eq!((reports, to_save), (vec![], ToSave::Nothing));
        assert!(matches!(check(&vault), UploadCheck::Continue(_)));
        // Another unknown file is another question.
        let other = Other::new(vault.device, 4).file();
        let other = vault.check_before_upload(Some(&other));
        assert_eq!(other, Ok(UploadCheck::RoundFirst));
        let saved = vault.save(&mut world.env).unwrap();
        let UploadCheck::Continue(ready) = check(&vault) else {
            panic!("asks for a round again");
        };
        let started = vault.upload_started(&saved, ready);
        assert!(matches!(started, Ok(UploadStart::Upload(..))));
    }

    /// The copy finds the file of the other one, and the round gives it an id of its
    /// own.
    #[test]
    fn upload_after_a_copy_overwrites_nothing() {
        let (mut world, mut vault) = World::new();
        let env = &mut world.env;
        let saved = vault.save(env).unwrap();
        let mut copy = open(env, &saved).unwrap();
        vault
            .edit(env, entry(), vec![name("of the first")])
            .unwrap();
        world.upload(&mut vault);

        copy.edit(&world.env, entry(), vec![name("of the copy")])
            .unwrap();
        let check = |world: &World, vault: &Vault| {
            let stored = world.stored.get(&vault.device);
            vault.check_before_upload(stored.map(|file| &file[..]))
        };
        let continues = |check| matches!(check, Ok(UploadCheck::Continue(_)));
        assert!(continues(check(&world, &vault)));
        assert_eq!(check(&world, &copy), Ok(UploadCheck::RoundFirst));
        world.round(&mut copy);
        assert_ne!(copy.device, vault.device);
        // There is no file under the new id.
        assert!(continues(check(&world, &copy)));
    }

    // Pairing and storage update codes.

    #[test]
    fn pairing_describes_the_file_in_storage() {
        let env = &mut Machine::at(NOW);
        let mut vault = example();
        let known = |sequence, number| Known {
            sequence,
            short_fingerprint: [number; 8],
            latest_date: 0,
            recent: vec![],
        };
        let low = DeviceId([1; 8]);
        vault.notes.known = [
            (low, vec![known(4, 1)]),
            // The device was copied: the greatest sequence counts, then the
            // greatest fingerprint.
            (B, vec![known(9, 1), known(9, 2), known(8, 3)]),
            (C, vec![known(7, 7)]),
            // A record of a backup is about no file in storage.
            (N, vec![known(2, 5), known(0, 6)]),
            (DeviceId([0xff; 8]), vec![known(0, 6)]),
        ]
        .into();
        // C is removed.
        let mark = Value::Array(vec![
            Value::Uint(7),
            Value::Bytes(vec![7; 8]),
            Value::Uint(5),
        ]);
        let record: Record = [(4, Field::Mark(mark))].into();
        vault.shared.devices.insert(C.0.to_vec(), record);

        let sealed = vault.save(env).unwrap();
        let early = vault.pairing(env, Approval::for_tests(&vault), &sealed.file, storage());
        assert_eq!(early.err(), Some(Error::InvalidValue));
        let saved = vault.finish_upload(env, &sealed);

        let pairing = vault
            .pairing(env, Approval::for_tests(&vault), &saved.file, storage())
            .unwrap();
        assert_eq!(pairing.vault, place().0);
        assert_eq!(pairing.secret.as_bytes(), secret().as_bytes());
        assert_eq!(pairing.storage, storage());
        assert_eq!(
            pairing.slots,
            read_header(&saved.file).unwrap().slots.fingerprint()
        );
        let own = *fingerprint(&saved.file).first_chunk().unwrap();
        assert_eq!(
            pairing.devices,
            [
                (low, 4, [1; 8]),
                (vault.device, 2, own),
                (B, 9, [2; 8]),
                (N, 2, [5; 8]),
            ]
        );
        // It makes a code that another device can read.
        let (code, password) = write_pairing(env, &pairing).unwrap();
        let read = read_pairing(&code, &password).unwrap();
        assert_eq!(read.devices, pairing.devices);
    }

    #[test]
    fn pairing_needs_the_last_upload() {
        let env = &mut Machine::at(NOW);
        let mut vault = example();
        let sealed = vault.save(env).unwrap();
        let first = vault.finish_upload(env, &sealed);
        vault.edit(env, entry(), vec![name("new")]).unwrap();
        let sealed = vault.save(env).unwrap();
        // Storage has the file, but this device has not uploaded the edit.
        let early = vault.pairing(env, Approval::for_tests(&vault), &first.file, storage());
        assert_eq!(early.err(), Some(Error::InvalidValue));
        let second = vault.finish_upload(env, &sealed);
        for stored in [&first.file[..], &second.file[1..], b""] {
            let changed = vault.pairing(env, Approval::for_tests(&vault), stored, storage());
            assert_eq!(changed.err(), Some(Error::StorageChanged));
        }
        assert!(
            vault
                .pairing(env, Approval::for_tests(&vault), &second.file, storage())
                .is_ok()
        );

        // The saved file can be a newer one, with only other notes.
        vault.save(&mut Machine::at(NOW + DAY)).unwrap();
        assert!(
            vault
                .pairing(env, Approval::for_tests(&vault), &second.file, storage())
                .is_ok()
        );
    }

    #[test]
    fn storage_update_is_for_this_vault() {
        let env = &mut Machine::at(NOW);
        let vault = example();
        let written = write_storage_update(env, vault.id(), vault.key(), &storage());
        let (code, password) = written.unwrap();
        assert_eq!(vault.read_storage_update(&code, &password), Ok(storage()));
        let typo = vault.read_storage_update(&code, "short");
        assert_eq!(typo, Err(Error::TypingMistake));
        let (id, key) = (VaultId([7; 16]), VaultKey::from_bytes(&[7; 32]).unwrap());
        for (id, key, error) in [
            (id, &key, Error::WrongCredential),
            // Whoever has only the vault id cannot make one.
            (vault.id(), &key, Error::WrongCredential),
            (id, vault.key(), Error::WrongPlace),
        ] {
            let written = write_storage_update(env, id, key, &storage());
            let (code, password) = written.unwrap();
            let result = vault.read_storage_update(&code, &password);
            assert_eq!(result, Err(error));
        }
    }

    #[test]
    fn debug_of_a_saved_file_is_short() {
        let sealed = example().save(&mut Machine::at(NOW)).unwrap();
        assert!(format!("{sealed:?}").starts_with("Saved { length: 33312, state: "));
    }
}
