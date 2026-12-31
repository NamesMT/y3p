//! An open vault, and the handles that belong to its rounds and uploads.

use js_sys::Uint8Array;
use wasm_bindgen::prelude::*;
use y3p_core::{
    Approval, DeviceId, EntryId, NewVault, Restored, Stamp, UploadCheck, VaultId, open_local,
    seal_local, write_pairing, write_storage_update,
};

use crate::host::Host;
use crate::input::{
    Answer, Clock, ClockCheck, Credential, Edits, EntryRemoval, EntryType, Files, HashSetting,
    HistoryField, KitKind, LocalPurpose, NewEntries, Notice, Saved, Storage, bytes, device_ids,
    entry_ids, fixed, local_file, passkey_secret, stored_file, text,
};
use crate::lock::Locks;
use crate::output::{self, array, object, or_null};
use crate::{Pairing, Result, tagged};

#[wasm_bindgen]
pub struct Vault(pub(crate) y3p_core::Vault);

impl Vault {
    pub(crate) fn approve(
        &self,
        credential: &Credential,
        old: Option<&Uint8Array>,
    ) -> Result<Approval> {
        let old = old.map(local_file).transpose()?;
        Ok(self.0.approve(credential.get(), old.as_deref())?)
    }
}

#[wasm_bindgen]
pub struct Round(y3p_core::Round);

#[wasm_bindgen]
pub struct Answers(y3p_core::Answers);

#[wasm_bindgen]
pub struct ReadyUpload(y3p_core::ReadyUpload);

#[wasm_bindgen]
pub struct StartedUpload(y3p_core::StartedUpload);

/// Making and opening vaults.
#[wasm_bindgen]
impl Vault {
    #[wasm_bindgen(unchecked_return_type = "{ vault: Vault, kit: NewKit | null }")]
    pub fn create(
        password: &Uint8Array,
        setting: HashSetting,
        vault_name: &Uint8Array,
        device_name: &Uint8Array,
        kit: Option<KitKind>,
        clock: Clock,
    ) -> Result<JsValue> {
        let new = NewVault {
            password: &text(password)?,
            setting: setting.read()?,
            vault_name: &text(vault_name)?,
            device_name: &text(device_name)?,
            kit: kit.map(KitKind::read).transpose()?,
        };
        let (vault, kit) = y3p_core::Vault::create(&mut Host, &new, clock.report())?;
        Ok(object([
            ("vault", Self(vault).into()),
            ("kit", or_null(kit.as_ref().map(output::new_kit))),
        ]))
    }

    pub fn unlock(
        saved: Saved,
        vault: &Uint8Array,
        device: &Uint8Array,
        credential: &Credential,
        clock: Clock,
    ) -> Result<Vault> {
        let vault = y3p_core::Vault::unlock(
            &Host,
            &saved.0,
            place(vault, device)?,
            credential.get(),
            clock.report(),
        )?;
        Ok(Self(vault))
    }

    #[wasm_bindgen(
        unchecked_return_type = "{ vault: Vault, secretKey: Bytes, reports: Report[], notRemoved: Bytes[] }"
    )]
    // Each is named in `core.ts`.
    #[allow(clippy::too_many_arguments)]
    pub fn join(
        vault: &Uint8Array,
        device: Option<Uint8Array>,
        files: Files,
        listed: Option<Uint8Array>,
        credential: &Credential,
        device_name: &Uint8Array,
        pairing: Option<Pairing>,
        clock: Clock,
    ) -> Result<JsValue> {
        let listed = listed.as_ref().map(device_ids).transpose()?;
        let device = device.as_ref().map(fixed).transpose()?;
        let join = y3p_core::Join {
            vault: VaultId(fixed(vault)?),
            device: device.map(DeviceId),
            files: &files.stored(),
            listed: listed.as_deref(),
            credential: credential.get(),
            device_name: &text(device_name)?,
            pairing: pairing.as_ref().map(|pairing| &*pairing.0),
        };
        let new = y3p_core::Vault::join(&mut Host, &join, clock.report())?;
        Ok(new_device(new))
    }

    #[wasm_bindgen(
        js_name = restoreBackup,
        unchecked_return_type = "{ type: 'new', vault: Vault, secretKey: Bytes, reports: Report[], notRemoved: Bytes[] } | { type: 'readOnly', vault: Vault }"
    )]
    pub fn restore_backup(
        file: &Uint8Array,
        credential: &Credential,
        device_name: &Uint8Array,
        clock: Clock,
    ) -> Result<JsValue> {
        let restored = y3p_core::Vault::restore_backup(
            &mut Host,
            &local_file(file)?,
            credential.get(),
            &text(device_name)?,
            clock.report(),
        )?;
        Ok(match restored {
            Restored::New(new) => tagged("new", new_device_fields(*new)),
            Restored::ReadOnly(vault) => tagged("readOnly", [("vault", Vault(*vault).into())]),
        })
    }

    /// Wipes everything.
    pub fn lock(self) {
        self.0.lock();
    }
}

fn place(vault: &Uint8Array, device: &Uint8Array) -> Result<(VaultId, DeviceId)> {
    Ok((VaultId(fixed(vault)?), DeviceId(fixed(device)?)))
}

fn new_device_fields(new: y3p_core::NewDevice) -> [(&'static str, JsValue); 4] {
    [
        ("vault", Vault(new.vault).into()),
        ("secretKey", output::bytes(new.secret.as_bytes())),
        ("reports", array(new.reports, output::report)),
        (
            "notRemoved",
            array(&new.not_removed, |id| output::bytes(&id.0)),
        ),
    ]
}

fn new_device(new: y3p_core::NewDevice) -> JsValue {
    object(new_device_fields(new))
}

/// The vault as a whole.
#[wasm_bindgen]
impl Vault {
    #[wasm_bindgen(unchecked_return_type = "Bytes")]
    pub fn id(&self) -> JsValue {
        output::bytes(&self.0.id().0)
    }

    #[wasm_bindgen(unchecked_return_type = "Bytes")]
    pub fn device(&self) -> JsValue {
        output::bytes(&self.0.device().0)
    }

    #[wasm_bindgen(js_name = sessionKey, unchecked_return_type = "Bytes")]
    pub fn session_key(&self) -> JsValue {
        output::bytes(self.0.key().as_bytes())
    }

    #[wasm_bindgen(js_name = secretKey, unchecked_return_type = "Bytes")]
    pub fn secret_key(&self) -> JsValue {
        output::bytes(self.0.secret().as_bytes())
    }

    #[wasm_bindgen(js_name = isReadOnly)]
    pub fn is_read_only(&self) -> bool {
        self.0.is_read_only()
    }

    #[wasm_bindgen(js_name = hasUnknownOutsideEntries)]
    pub fn has_unknown_outside_entries(&self) -> bool {
        self.0.has_unknown_outside_entries()
    }

    #[wasm_bindgen(js_name = needsSaving)]
    pub fn needs_saving(&self) -> bool {
        self.0.needs_saving()
    }

    #[wasm_bindgen(unchecked_return_type = "string")]
    pub fn name(&self) -> JsValue {
        JsValue::from_str(&self.0.name())
    }

    #[wasm_bindgen(unchecked_return_type = "ClockCheck")]
    pub fn clock(&self) -> JsValue {
        ClockCheck::name(self.0.clock())
    }

    #[wasm_bindgen(js_name = checkClock, unchecked_return_type = "ClockCheck")]
    pub fn check_clock(&mut self, clock: Clock) -> JsValue {
        ClockCheck::name(self.0.check_clock(&Host, clock.report()))
    }

    #[wasm_bindgen(unchecked_return_type = "SavedVault")]
    pub fn seal(&mut self, saved: Option<Saved>) -> Result<JsValue> {
        let saved = saved.as_ref().map(|saved| &saved.0);
        Ok(output::saved(&self.0.seal(&mut Host, saved)?))
    }

    #[wasm_bindgen(js_name = sealNotice, unchecked_return_type = "SavedVault")]
    pub fn seal_notice(&mut self, saved: Option<Saved>, notice: Notice) -> Result<JsValue> {
        let saved = saved.as_ref().map(|saved| &saved.0);
        let sealed = self.0.seal_notice(&mut Host, saved, notice.read()?)?;
        Ok(output::saved(&sealed))
    }

    #[wasm_bindgen(js_name = confirmSaved)]
    pub fn confirm_saved(&mut self, saved: Saved) -> Result<()> {
        Ok(self.0.confirm_saved(&saved.0)?)
    }

    #[wasm_bindgen(js_name = renameVault)]
    pub fn rename_vault(&mut self, name: &Uint8Array) -> Result<()> {
        Ok(self.0.rename_vault(&Host, &text(name)?)?)
    }

    #[wasm_bindgen(js_name = renameDevice)]
    pub fn rename_device(&mut self, name: &Uint8Array) -> Result<()> {
        Ok(self.0.rename_device(&Host, &text(name)?)?)
    }

    /// Only checks. `credential` and `old` are those of `Vault::approve`, here and below.
    #[wasm_bindgen(js_name = approve)]
    pub fn check_approval(&self, credential: &Credential, old: Option<Uint8Array>) -> Result<()> {
        self.approve(credential, old.as_ref()).map(|_| ())
    }

    #[wasm_bindgen(js_name = sealForPasskey, unchecked_return_type = "SealedForPasskey")]
    pub fn seal_for_passkey(
        &self,
        credential: &Credential,
        old: Option<Uint8Array>,
        secret: &Uint8Array,
        lock_secret: &Uint8Array,
    ) -> Result<JsValue> {
        let (secret, lock_secret) = (bytes(secret)?, bytes(lock_secret)?);
        let (secret, lock_secret) = (passkey_secret(&secret)?, passkey_secret(&lock_secret)?);
        let approval = self.approve(credential, old.as_ref())?;
        let sealed = self
            .0
            .seal_for_passkey(&mut Host, approval, secret, lock_secret)?;
        Ok(object([
            ("key", output::bytes(&sealed.key)),
            ("lock", output::bytes(&sealed.lock)),
        ]))
    }

    #[wasm_bindgen(js_name = changePassword)]
    pub fn change_password(
        &mut self,
        credential: &Credential,
        old: Option<Uint8Array>,
        password: &Uint8Array,
        setting: HashSetting,
    ) -> Result<()> {
        let (password, setting) = (text(password)?, setting.read()?);
        let approval = self.approve(credential, old.as_ref())?;
        Ok(self
            .0
            .change_password(&mut Host, approval, &password, setting)?)
    }

    #[wasm_bindgen(js_name = newKit, unchecked_return_type = "NewKit")]
    pub fn new_kit(
        &mut self,
        credential: &Credential,
        old: Option<Uint8Array>,
        kind: KitKind,
    ) -> Result<JsValue> {
        let kind = kind.read()?;
        let approval = self.approve(credential, old.as_ref())?;
        let kit = self.0.new_kit(&mut Host, approval, kind)?;
        Ok(output::new_kit(&kit))
    }

    #[wasm_bindgen(unchecked_return_type = "KitInfo | null")]
    pub fn kit(&self) -> JsValue {
        or_null(self.0.kit().as_ref().map(output::kit_info))
    }

    #[wasm_bindgen(unchecked_return_type = "DeviceInfo[]")]
    pub fn devices(&self) -> JsValue {
        array(&self.0.devices(), output::device)
    }

    #[wasm_bindgen(js_name = removeDevice)]
    pub fn remove_device(&mut self, device: &Uint8Array, stored: Option<Uint8Array>) -> Result<()> {
        let device = DeviceId(fixed(device)?);
        let stored = stored.as_ref().map(stored_file).transpose()?;
        Ok(self.0.remove_device(&Host, device, stored.as_deref())?)
    }

    #[wasm_bindgen(js_name = isRemoved)]
    pub fn is_removed(&self) -> bool {
        self.0.is_removed()
    }

    #[wasm_bindgen(js_name = sealLocal, unchecked_return_type = "Bytes")]
    pub fn seal_local(
        &self,
        device: &Uint8Array,
        purpose: LocalPurpose,
        plain: &Uint8Array,
    ) -> Result<JsValue> {
        let (key, vault, device) = (self.0.key(), self.0.id(), DeviceId(fixed(device)?));
        let (purpose, plain) = (purpose.read()?, bytes(plain)?);
        let sealed = seal_local(&mut Host, key, vault, device, purpose, &plain)?;
        Ok(output::bytes(&sealed))
    }

    #[wasm_bindgen(js_name = openLocal, unchecked_return_type = "Bytes")]
    pub fn open_local(
        &self,
        device: &Uint8Array,
        purpose: LocalPurpose,
        sealed: &Uint8Array,
    ) -> Result<JsValue> {
        let (key, vault, device) = (self.0.key(), self.0.id(), DeviceId(fixed(device)?));
        let plain = open_local(key, vault, device, purpose.read()?, &bytes(sealed)?)?;
        Ok(output::bytes(&plain))
    }
}

/// Entries.
#[wasm_bindgen]
impl Vault {
    #[wasm_bindgen(js_name = addEntry, unchecked_return_type = "Bytes")]
    pub fn add_entry(&mut self, kind: EntryType, edits: Edits) -> Result<JsValue> {
        let id = self.0.add_entry(&mut Host, kind.read()?, edits.all())?;
        Ok(output::bytes(&id.0))
    }

    #[wasm_bindgen(js_name = lookFor, unchecked_return_type = "Already[]")]
    pub fn look_for(&self, entries: NewEntries) -> Result<JsValue> {
        Ok(array(self.0.look_for(&entries.0)?, output::already))
    }

    #[wasm_bindgen(js_name = addEntries, unchecked_return_type = "Bytes[]")]
    pub fn add_entries(&mut self, entries: NewEntries) -> Result<JsValue> {
        let ids = self.0.add_entries(&mut Host, entries.0)?;
        Ok(array(&ids, |id| output::bytes(&id.0)))
    }

    pub fn edit(&mut self, id: &Uint8Array, edits: Edits) -> Result<()> {
        Ok(self.0.edit(&Host, EntryId(fixed(id)?), edits.all())?)
    }

    #[wasm_bindgen(js_name = chooseVersion)]
    pub fn choose_version(
        &mut self,
        id: &Uint8Array,
        field: HistoryField,
        tick: u64,
        device: &Uint8Array,
    ) -> Result<()> {
        let (id, field) = (EntryId(fixed(id)?), field.read()?);
        let device = DeviceId(fixed(device)?);
        let pick = Stamp { tick, device };
        Ok(self.0.choose_version(&Host, id, field, pick)?)
    }

    #[wasm_bindgen(js_name = clearHistory)]
    pub fn clear_history(&mut self, id: &Uint8Array, field: HistoryField) -> Result<()> {
        let (id, field) = (EntryId(fixed(id)?), field.read()?);
        Ok(self.0.clear_history(&Host, id, field)?)
    }

    pub fn trash(&mut self, id: &Uint8Array) -> Result<()> {
        Ok(self.0.trash(&Host, EntryId(fixed(id)?))?)
    }

    pub fn restore(&mut self, id: &Uint8Array) -> Result<()> {
        Ok(self.0.restore(&Host, EntryId(fixed(id)?))?)
    }

    pub fn erase(&mut self, id: &Uint8Array) -> Result<()> {
        Ok(self.0.erase(&Host, EntryId(fixed(id)?))?)
    }

    /// The same vault must not be both: that would stop this instance.
    #[wasm_bindgen(js_name = copyTo, unchecked_return_type = "Copied")]
    pub fn copy_to(
        &self,
        target: &mut Vault,
        ids: Option<Uint8Array>,
        trash: bool,
        keep_ids: bool,
        locks: &Locks,
    ) -> Result<JsValue> {
        let ids = ids.as_ref().map(entry_ids).transpose()?;
        let copied = self.0.copy_to(
            &mut Host,
            &mut target.0,
            ids.as_deref(),
            trash,
            keep_ids,
            locks.get(),
        )?;
        Ok(output::copied(&copied))
    }

    #[wasm_bindgen(unchecked_return_type = "EntrySummary[]")]
    pub fn list(&self) -> JsValue {
        array(&self.0.list(), output::summary)
    }

    #[wasm_bindgen(unchecked_return_type = "RevealedVersion[]")]
    pub fn reveal(&self, id: &Uint8Array, field: HistoryField) -> Result<JsValue> {
        let versions = self.0.reveal(EntryId(fixed(id)?), field.read()?)?;
        Ok(array(&versions, output::revealed))
    }

    #[wasm_bindgen(unchecked_return_type = "OneTimeCode")]
    pub fn code(&self, id: &Uint8Array) -> Result<JsValue> {
        let code = self.0.code(&Host, EntryId(fixed(id)?))?;
        Ok(output::one_time_code(&code))
    }
}

/// Rounds and uploads.
#[wasm_bindgen]
impl Vault {
    #[wasm_bindgen(js_name = prepareRound)]
    pub fn prepare_round(
        &self,
        files: Files,
        listed: Option<Uint8Array>,
        answers: Option<Answers>,
    ) -> Result<Round> {
        let listed = listed.as_ref().map(device_ids).transpose()?;
        let answers = answers.map(|answers| answers.0).unwrap_or_default();
        let files = files.stored();
        let round = self
            .0
            .prepare_round(&mut Host, &files, listed.as_deref(), answers)?;
        Ok(Round(round))
    }

    #[wasm_bindgen(js_name = finishRound, unchecked_return_type = "ToSave")]
    pub fn finish_round(&mut self, round: &mut Round, saved: Option<Saved>) -> Result<JsValue> {
        let saved = saved.as_ref().map(|saved| &saved.0);
        let to_save = self.0.finish_round(&mut round.0, saved)?;
        Ok(output::to_save(&to_save))
    }

    #[wasm_bindgen(js_name = stopRound, unchecked_return_type = "ToSave")]
    pub fn stop_round(&mut self, round: &mut Round, saved: Option<Saved>) -> Result<JsValue> {
        let saved = saved.as_ref().map(|saved| &saved.0);
        let to_save = self.0.stop_round(&mut round.0, saved)?;
        Ok(output::to_save(&to_save))
    }

    #[wasm_bindgen(js_name = needsUpload, unchecked_return_type = "UploadNeed")]
    pub fn needs_upload(&self) -> Result<JsValue> {
        Ok(output::upload_need(self.0.needs_upload(&Host)?))
    }

    #[wasm_bindgen(
        js_name = checkBeforeUpload,
        unchecked_return_type = "{ type: 'continue', ready: ReadyUpload } | { type: 'roundFirst' } | { type: 'notRecognised' } | { type: 'needsNewerVersion' }"
    )]
    pub fn check_before_upload(&self, stored: Option<Uint8Array>) -> Result<JsValue> {
        let stored = stored.as_ref().map(stored_file).transpose()?;
        Ok(match self.0.check_before_upload(stored.as_deref())? {
            UploadCheck::Continue(ready) => {
                tagged("continue", [("ready", ReadyUpload(ready).into())])
            }
            UploadCheck::RoundFirst => tagged("roundFirst", []),
            UploadCheck::NotRecognised => tagged("notRecognised", []),
            UploadCheck::NeedsNewerVersion => tagged("needsNewerVersion", []),
        })
    }

    #[wasm_bindgen(
        js_name = uploadStarted,
        unchecked_return_type = "{ type: 'upload', state: SavedState, upload: StartedUpload } | { type: 'otherFile' } | { type: 'removed' }"
    )]
    pub fn upload_started(&mut self, saved: Saved, ready: ReadyUpload) -> Result<JsValue> {
        Ok(match self.0.upload_started(&saved.0, ready.0)? {
            y3p_core::UploadStart::Upload(state, upload) => tagged(
                "upload",
                [
                    ("state", output::state(&state)),
                    ("upload", StartedUpload(upload).into()),
                ],
            ),
            y3p_core::UploadStart::OtherFile => tagged("otherFile", []),
            y3p_core::UploadStart::Removed => tagged("removed", []),
        })
    }

    #[wasm_bindgen(js_name = uploadFinished, unchecked_return_type = "SavedState | null")]
    pub fn upload_finished(&mut self, saved: Saved, upload: &StartedUpload) -> Result<JsValue> {
        let state = self.0.upload_finished(&Host, &saved.0, &upload.0)?;
        Ok(or_null(state.as_ref().map(output::state)))
    }

    #[wasm_bindgen(js_name = exportStarted, unchecked_return_type = "SavedState")]
    pub fn export_started(&mut self, saved: Saved) -> Result<JsValue> {
        Ok(output::state(&self.0.export_started(&saved.0)?))
    }

    #[wasm_bindgen(unchecked_return_type = "CodeWithPassword")]
    pub fn pairing(
        &self,
        credential: &Credential,
        old: Option<Uint8Array>,
        stored: &Uint8Array,
        storage: Storage,
    ) -> Result<JsValue> {
        let stored = stored_file(stored)?;
        let approval = self.approve(credential, old.as_ref())?;
        let pairing = self.0.pairing(&Host, approval, &stored, storage.0)?;
        let code = write_pairing(&mut Host, &pairing)?;
        Ok(output::code_with_password(code))
    }

    #[wasm_bindgen(js_name = readStorageUpdate, unchecked_return_type = "StorageLogin")]
    pub fn read_storage_update(&self, code: &Uint8Array, password: &Uint8Array) -> Result<JsValue> {
        let (code, password) = (text(code)?, text(password)?);
        let storage = self.0.read_storage_update(&code, &password)?;
        Ok(output::storage(&storage))
    }

    #[wasm_bindgen(js_name = writeStorageUpdate, unchecked_return_type = "CodeWithPassword")]
    pub fn write_storage_update(
        &self,
        credential: &Credential,
        old: Option<Uint8Array>,
        storage: Storage,
    ) -> Result<JsValue> {
        let _ = self.approve(credential, old.as_ref())?;
        let (id, key) = (self.0.id(), self.0.key());
        let code = write_storage_update(&mut Host, id, key, &storage.0)?;
        Ok(output::code_with_password(code))
    }
}

#[wasm_bindgen]
impl Round {
    #[wasm_bindgen(unchecked_return_type = "Report[]")]
    pub fn reports(&self) -> JsValue {
        array(self.0.reports(), output::report)
    }

    #[wasm_bindgen(unchecked_return_type = "RoundOutcome")]
    pub fn outcome(&self) -> JsValue {
        output::outcome(self.0.outcome())
    }

    #[wasm_bindgen(js_name = takeAnswers)]
    pub fn take_answers(&mut self) -> Option<Answers> {
        self.0.take_answers().map(Answers)
    }
}

#[wasm_bindgen]
impl Answers {
    pub fn create() -> Answers {
        Self(y3p_core::Answers::default())
    }

    /// Merges the late file of this removed device.
    #[wasm_bindgen(js_name = mergeRemoved)]
    pub fn merge_removed(&mut self, device: &Uint8Array) -> Result<()> {
        self.0.merge_removed(DeviceId(fixed(device)?));
        Ok(())
    }

    /// Adds the answer for one entry that was shown.
    pub fn add(&mut self, id: &Uint8Array, removal: EntryRemoval, answer: Answer) -> Result<()> {
        let shown = [(EntryId(fixed(id)?), removal.read()?)].into();
        self.0.add(&shown, answer.read()?);
        Ok(())
    }
}
