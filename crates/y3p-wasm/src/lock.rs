//! The keys of the extra lock. They stay in the memory of the core, and JavaScript frees them.

use std::rc::Rc;

use js_sys::Uint8Array;
use wasm_bindgen::prelude::*;
use y3p_core::{DeviceId, EntryId, Stamp};

use crate::Result;
use crate::host::Host;
use crate::input::{Credential, Edits, HistoryField, bytes, fixed, local_file, passkey_secret};
use crate::output::{self, array, or_null};
use crate::vault::Vault;

#[wasm_bindgen]
pub struct Lock(Rc<y3p_core::Lock>);

#[wasm_bindgen]
impl Lock {
    pub fn entry(&self, id: &Uint8Array) -> Result<EntryLock> {
        Ok(EntryLock(Rc::new(self.0.entry(EntryId(fixed(id)?)))))
    }
}

#[wasm_bindgen]
pub struct EntryLock(pub(crate) Rc<y3p_core::EntryLock>);

#[wasm_bindgen]
impl EntryLock {
    #[wasm_bindgen(js_name = sealDraft, unchecked_return_type = "Bytes")]
    pub fn seal_draft(&self, plain: &Uint8Array) -> Result<JsValue> {
        let sealed = self.0.seal_draft(&mut Host, &bytes(plain)?)?;
        Ok(output::bytes(&sealed))
    }

    #[wasm_bindgen(js_name = openDraft, unchecked_return_type = "Bytes")]
    pub fn open_draft(&self, sealed: &Uint8Array) -> Result<JsValue> {
        Ok(output::bytes(&self.0.open_draft(&bytes(sealed)?)?))
    }
}

/// Those of several entries of one vault.
#[wasm_bindgen]
#[derive(Default)]
pub struct EntryLocks(Vec<Rc<y3p_core::EntryLock>>);

#[wasm_bindgen]
impl EntryLocks {
    #[wasm_bindgen(constructor)]
    pub fn new() -> EntryLocks {
        Self::default()
    }

    pub fn add(&mut self, key: &EntryLock) {
        self.0.push(Rc::clone(&key.0));
    }
}

/// See [`y3p_core::Locks`].
#[wasm_bindgen]
#[derive(Default)]
pub struct Locks {
    here: Option<Rc<y3p_core::Lock>>,
    there: Option<Rc<y3p_core::Lock>>,
}

#[wasm_bindgen]
impl Locks {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Locks {
        Self::default()
    }

    pub fn here(&mut self, lock: &Lock) {
        self.here = Some(Rc::clone(&lock.0));
    }

    pub fn there(&mut self, lock: &Lock) {
        self.there = Some(Rc::clone(&lock.0));
    }
}

impl Locks {
    pub fn get(&self) -> y3p_core::Locks<'_> {
        y3p_core::Locks {
            here: self.here.as_deref(),
            there: self.there.as_deref(),
        }
    }
}

/// See [`y3p_core::OtherCopy::open_lock`].
#[wasm_bindgen(js_name = openLockOf)]
pub fn open_lock_of(file: &Uint8Array, credential: &Credential) -> Result<Lock> {
    let lock = y3p_core::OtherCopy::open_lock(&local_file(file)?, credential.get())?;
    Ok(Lock(Rc::new(lock)))
}

/// What needs the key of an entry.
#[wasm_bindgen]
impl Vault {
    #[wasm_bindgen(js_name = openLock)]
    pub fn open_lock(&self, credential: &Credential, old: Option<Uint8Array>) -> Result<Lock> {
        let old = old.as_ref().map(local_file).transpose()?;
        let lock = self.0.open_lock(credential.get(), old.as_deref())?;
        Ok(Lock(Rc::new(lock)))
    }

    #[wasm_bindgen(js_name = openLockWithPasskey)]
    pub fn open_lock_with_passkey(&self, secret: &Uint8Array, sealed: &Uint8Array) -> Result<Lock> {
        let (secret, sealed) = (bytes(secret)?, bytes(sealed)?);
        let lock = self
            .0
            .open_lock_with_passkey(passkey_secret(&secret)?, &sealed)?;
        Ok(Lock(Rc::new(lock)))
    }

    #[wasm_bindgen(js_name = lockEntry)]
    pub fn lock_entry(&mut self, key: &EntryLock) -> Result<()> {
        Ok(self.0.lock_entry(&mut Host, &key.0)?)
    }

    #[wasm_bindgen(js_name = unlockEntry)]
    pub fn unlock_entry(&mut self, key: &EntryLock) -> Result<()> {
        Ok(self.0.unlock_entry(&mut Host, &key.0)?)
    }

    #[wasm_bindgen(js_name = editLocked)]
    pub fn edit_locked(&mut self, key: &EntryLock, edits: Edits) -> Result<()> {
        Ok(self.0.edit_locked(&mut Host, &key.0, edits.all())?)
    }

    #[wasm_bindgen(js_name = chooseVersionLocked)]
    pub fn choose_version_locked(
        &mut self,
        key: &EntryLock,
        field: HistoryField,
        tick: u64,
        device: &Uint8Array,
    ) -> Result<()> {
        let device = DeviceId(fixed(device)?);
        let pick = Stamp { tick, device };
        Ok(self
            .0
            .choose_version_locked(&mut Host, &key.0, field.read()?, pick)?)
    }

    #[wasm_bindgen(js_name = revealLocked, unchecked_return_type = "RevealedVersion[]")]
    pub fn reveal_locked(&self, key: &EntryLock, field: HistoryField) -> Result<JsValue> {
        let versions = self.0.reveal_locked(&key.0, field.read()?)?;
        Ok(array(&versions, output::revealed))
    }

    #[wasm_bindgen(js_name = codeLocked, unchecked_return_type = "OneTimeCode")]
    pub fn code_locked(&self, key: &EntryLock) -> Result<JsValue> {
        Ok(output::one_time_code(&self.0.code_locked(&Host, &key.0)?))
    }

    #[wasm_bindgen(js_name = sealCopy, unchecked_return_type = "Bytes | null")]
    pub fn seal_copy(&self, keys: EntryLocks, file: &Uint8Array) -> Result<JsValue> {
        let keys: Vec<_> = keys.0.iter().map(Rc::as_ref).collect();
        let copy = self.0.seal_copy(&mut Host, &keys, &local_file(file)?)?;
        Ok(or_null(copy.as_deref().map(output::bytes)))
    }
}
