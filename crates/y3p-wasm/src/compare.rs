//! Another copy of an open vault, to compare it with and to bring values back from, or a backup
//! that is only read.

use js_sys::Uint8Array;
use wasm_bindgen::prelude::*;
use y3p_core::{
    DeviceId, Difference, DifferentField, EntryId, Error, FieldName, Here, Pick, Stamp,
};

use crate::host::Host;
use crate::input::{Credential, HistoryField, bytes, entry_ids, fixed, local_file, text};
use crate::lock::{EntryLock, Locks};
use crate::output::{self, array, object, or_null};
use crate::vault::Vault;
use crate::{Result, tagged};

#[wasm_bindgen]
pub struct OtherCopy(y3p_core::OtherCopy);

#[wasm_bindgen]
impl OtherCopy {
    pub fn open(file: &Uint8Array, credential: &Credential) -> Result<OtherCopy> {
        let copy = y3p_core::OtherCopy::open(&local_file(file)?, credential.get())?;
        Ok(OtherCopy(copy))
    }

    #[wasm_bindgen(unchecked_return_type = "string")]
    pub fn name(&self) -> JsValue {
        JsValue::from_str(&self.0.name())
    }

    #[wasm_bindgen(unchecked_return_type = "EntrySummary[]")]
    pub fn list(&self) -> JsValue {
        array(&self.0.list(), output::summary)
    }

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

    #[wasm_bindgen(js_name = dateMs, unchecked_return_type = "bigint | null")]
    pub fn date_ms(&self) -> JsValue {
        or_null(self.0.date_ms())
    }

    #[wasm_bindgen(js_name = needsNewerVersion)]
    pub fn needs_newer_version(&self) -> bool {
        self.0.needs_newer_version()
    }

    #[wasm_bindgen(js_name = hasUnknownOutsideEntries)]
    pub fn has_unknown_outside_entries(&self) -> bool {
        self.0.has_unknown_outside_entries()
    }

    #[wasm_bindgen(unchecked_return_type = "RevealedVersion[]")]
    pub fn reveal(&self, id: &Uint8Array, field: HistoryField) -> Result<JsValue> {
        let versions = self.0.reveal(EntryId(fixed(id)?), field.read()?)?;
        Ok(array(&versions, output::revealed))
    }

    #[wasm_bindgen(js_name = revealLocked, unchecked_return_type = "RevealedVersion[]")]
    pub fn reveal_locked(&self, key: &EntryLock, field: HistoryField) -> Result<JsValue> {
        let versions = self.0.reveal_locked(&key.0, field.read()?)?;
        Ok(array(&versions, output::revealed))
    }
}

#[wasm_bindgen]
impl Vault {
    #[wasm_bindgen(js_name = openCopy)]
    pub fn open_copy(&self, file: &Uint8Array) -> Result<OtherCopy> {
        Ok(OtherCopy(self.0.open_copy(&local_file(file)?)?))
    }

    #[wasm_bindgen(js_name = asCopy)]
    pub fn as_copy(&self) -> OtherCopy {
        OtherCopy(self.0.as_copy())
    }

    #[wasm_bindgen(js_name = oldSlots, unchecked_return_type = "OldSlots")]
    pub fn old_slots(&self, file: &Uint8Array) -> Result<JsValue> {
        let old = self.0.old_slots(&local_file(file)?)?;
        Ok(object([
            ("password", old.password.into()),
            ("kit", old.kit.into()),
        ]))
    }

    #[wasm_bindgen(js_name = rewriteCopy, unchecked_return_type = "Bytes")]
    pub fn rewrite_copy(&self, file: &Uint8Array) -> Result<JsValue> {
        let copy = self.0.rewrite_copy(&mut Host, &local_file(file)?)?;
        Ok(output::bytes(&copy))
    }

    #[wasm_bindgen(js_name = markOf, unchecked_return_type = "Bytes")]
    pub fn mark_of(&self, file: &Uint8Array) -> Result<JsValue> {
        Ok(output::bytes(&self.0.mark_of(&local_file(file)?)?))
    }

    #[wasm_bindgen(js_name = changedSince, unchecked_return_type = "ChangedSince")]
    pub fn changed_since(&self, mark: &Uint8Array) -> Result<JsValue> {
        let changed = self.0.changed_since(&bytes(mark)?)?;
        Ok(object([
            (
                "important",
                array(&changed.important, |id| output::bytes(&id.0)),
            ),
            ("others", changed.others.into()),
        ]))
    }

    #[wasm_bindgen(unchecked_return_type = "Difference[]")]
    pub fn compare(&self, copy: &OtherCopy, locks: &Locks) -> Result<JsValue> {
        let differences = self.0.compare(&copy.0, locks.get())?;
        Ok(array(&differences, difference))
    }

    #[wasm_bindgen(js_name = bringBack)]
    pub fn bring_back(&mut self, copy: &OtherCopy, picks: Picks, locks: &Locks) -> Result<()> {
        Ok(self
            .0
            .bring_back(&mut Host, &copy.0, &picks.0, locks.get())?)
    }
}

/// What the user wants back.
#[wasm_bindgen]
#[derive(Default)]
pub struct Picks(Vec<Pick>);

/// The fields without a history, except for websites.
#[wasm_bindgen]
#[derive(Clone, Copy)]
pub enum SingleField {
    Name = "name",
    Account = "account",
    Icon = "icon",
    IconHue = "iconHue",
    TokenExpiry = "tokenExpiry",
    UsedRecoveryCodes = "usedRecoveryCodes",
}

#[wasm_bindgen]
impl Picks {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Picks {
        Self::default()
    }

    /// Those that follow are fields of this entry, unless it is picked whole.
    pub fn entry(&mut self, id: &Uint8Array, is_whole: bool) -> Result<()> {
        self.0.push(Pick {
            id: EntryId(fixed(id)?),
            fields: (!is_whole).then(Vec::new),
        });
        Ok(())
    }

    pub fn single(&mut self, field: SingleField) -> Result<()> {
        let field = match field {
            SingleField::Name => FieldName::Name,
            SingleField::Account => FieldName::Account,
            SingleField::Icon => FieldName::Icon,
            SingleField::IconHue => FieldName::IconHue,
            SingleField::TokenExpiry => FieldName::TokenExpiry,
            SingleField::UsedRecoveryCodes => FieldName::UsedRecoveryCodes,
            _ => return Err(Error::InvalidValue.into()),
        };
        self.add(field, None)
    }

    pub fn website(&mut self, address: &Uint8Array) -> Result<()> {
        self.add(FieldName::Website(text(address)?), None)
    }

    pub fn secret(&mut self, field: HistoryField, tick: u64, device: &Uint8Array) -> Result<()> {
        let device = DeviceId(fixed(device)?);
        let version = Stamp { tick, device };
        self.add(FieldName::Secret(field.read()?), Some(version))
    }
}

impl Picks {
    fn add(&mut self, field: FieldName, version: Option<Stamp>) -> Result<()> {
        let pick = self.0.last_mut().and_then(|pick| pick.fields.as_mut());
        pick.ok_or(Error::InvalidValue)?.push((field, version));
        Ok(())
    }
}

fn difference(difference: &Difference) -> JsValue {
    let here = match difference.here {
        Here::Live => "live",
        Here::InTrash => "inTrash",
        Here::Erased => "erased",
        Here::Missing => "missing",
    };
    object([
        ("id", output::bytes(&difference.id.0)),
        ("there", output::summary(&difference.there)),
        ("here", here.into()),
        ("fields", array(&difference.fields, different_field)),
        ("canTake", difference.can_take.into()),
    ])
}

fn different_field(different: &DifferentField) -> JsValue {
    let field = match &different.field {
        FieldName::Name => tagged("name", []),
        FieldName::Account => tagged("account", []),
        FieldName::Icon => tagged("icon", []),
        FieldName::IconHue => tagged("iconHue", []),
        FieldName::TokenExpiry => tagged("tokenExpiry", []),
        FieldName::UsedRecoveryCodes => tagged("usedRecoveryCodes", []),
        FieldName::Website(address) => tagged("website", [("address", output::text(address))]),
        FieldName::Secret(field) => tagged("secret", [("field", HistoryField::name(*field))]),
    };
    object([
        ("field", field),
        (
            "inHistory",
            or_null(different.in_history.map(output::stamp)),
        ),
        ("version", or_null(different.version.map(output::stamp))),
    ])
}
