//! What the core gives to JavaScript, as plain objects. Their types are in
//! `packages/core/src/types.ts`.

use js_sys::{Array, Object, Reflect, Uint8Array};
use wasm_bindgen::JsValue;
use y3p_core::{
    Already, Copied, DeviceId, DeviceInfo, EntryId, EntrySummary, FinishedUpload, RemovedEntries,
    RevealedVersion, RoundOutcome, SavedState, SitePasskeyInfo, Stamp, ToSave, UploadNeed,
    write_kit,
};
use zeroize::Zeroizing;

use crate::input::{Algorithm, EntryRemoval, HistoryField, KitKind, UploadMark};
use crate::{Code, tagged};

pub fn object<'a>(fields: impl IntoIterator<Item = (&'a str, JsValue)>) -> JsValue {
    let object = Object::new();
    for (name, value) in fields {
        // This cannot fail for a new object.
        let _ = Reflect::set(&object, &name.into(), &value);
    }
    object.into()
}

pub fn bytes(bytes: &[u8]) -> JsValue {
    Uint8Array::from(bytes).into()
}

/// `null` stands for `None`.
pub fn or_null<T: Into<JsValue>>(value: Option<T>) -> JsValue {
    value.map_or(JsValue::NULL, Into::into)
}

pub fn text(text: &Zeroizing<String>) -> JsValue {
    JsValue::from_str(text)
}

pub fn array<T>(items: impl IntoIterator<Item = T>, value: impl Fn(T) -> JsValue) -> JsValue {
    items.into_iter().map(value).collect::<Array>().into()
}

pub fn saved(saved: &y3p_core::Saved) -> JsValue {
    object([("file", bytes(&saved.file)), ("state", state(&saved.state))])
}

pub fn state(state: &SavedState) -> JsValue {
    let last_finished = |last: FinishedUpload| {
        object([
            ("contentDigest", bytes(&last.content_digest)),
            ("atMs", last.at_ms.into()),
            ("repeats", last.repeats.into()),
        ])
    };
    object([
        ("file", bytes(&state.file)),
        ("mark", UploadMark::name(state.mark)),
        ("removed", state.removed.into()),
        (
            "lastFinished",
            or_null(state.last_finished.map(last_finished)),
        ),
    ])
}

pub fn storage(storage: &y3p_core::Storage) -> JsValue {
    match storage {
        y3p_core::Storage::Server {
            address,
            device_code,
        } => tagged(
            "server",
            [
                ("address", text(address)),
                ("deviceCode", text(device_code)),
            ],
        ),
        y3p_core::Storage::S3 {
            address,
            region,
            bucket,
            folder,
            key_id,
            secret,
            path_style,
        } => tagged(
            "s3",
            [
                ("address", text(address)),
                ("region", text(region)),
                ("bucket", text(bucket)),
                ("folder", text(folder)),
                ("keyId", text(key_id)),
                ("secret", text(secret)),
                ("pathStyle", (*path_style).into()),
            ],
        ),
        y3p_core::Storage::GoogleDrive {
            account_id,
            account_name,
            folder_id,
        } => tagged(
            "googleDrive",
            [
                ("accountId", text(account_id)),
                ("accountName", text(account_name)),
                ("folderId", text(folder_id)),
            ],
        ),
        y3p_core::Storage::OneDrive {
            account_id,
            account_name,
        } => tagged(
            "oneDrive",
            [
                ("accountId", text(account_id)),
                ("accountName", text(account_name)),
            ],
        ),
    }
}

pub fn code_with_password((code, password): (String, Zeroizing<String>)) -> JsValue {
    object([
        ("code", JsValue::from_str(&code)),
        ("password", text(&password)),
    ])
}

pub fn new_kit(new: &y3p_core::NewKit) -> JsValue {
    let kind = match new.kit {
        y3p_core::Kit::Normal(_) => y3p_core::KitKind::Normal,
        y3p_core::Kit::Strict(_) => y3p_core::KitKind::Strict,
    };
    object([
        ("id", text(&new.id)),
        ("kind", KitKind::name(kind)),
        ("code", text(&write_kit(&new.kit))),
    ])
}

pub fn kit_info(kit: &y3p_core::KitInfo) -> JsValue {
    object([
        ("id", text(&kit.id)),
        ("kind", KitKind::name(kit.kind)),
        ("createdMs", kit.created_ms.into()),
    ])
}

pub fn already(already: Already) -> JsValue {
    let id = |id: EntryId| [("id", bytes(&id.0))];
    match already {
        Already::No => tagged("no", []),
        Already::Same(entry) => tagged("same", id(entry)),
        Already::SameName(entry) => tagged("sameName", id(entry)),
        Already::Repeated(index) => tagged("repeated", [("index", index.into())]),
        Already::Invalid(error) => tagged("invalid", [("error", Code(error).into())]),
    }
}

pub fn copied(copied: &Copied) -> JsValue {
    let ids = |ids: &[EntryId]| array(ids, |id| bytes(&id.0));
    let entry =
        |(from, to): &(EntryId, EntryId)| object([("from", bytes(&from.0)), ("to", bytes(&to.0))]);
    object([
        ("entries", array(&copied.entries, entry)),
        ("refused", ids(&copied.refused)),
        ("conflicts", ids(&copied.conflicts)),
    ])
}

pub fn summary(entry: &EntrySummary) -> JsValue {
    let kind = match entry.kind {
        1 => "code".into(),
        2 => "password".into(),
        3 => "token".into(),
        _ => JsValue::NULL,
    };
    let website = |(address, subdomains): &(_, bool)| {
        object([
            ("address", text(address)),
            ("subdomains", (*subdomains).into()),
        ])
    };
    let last_change = |(at_ms, device): (u64, DeviceId)| {
        object([("atMs", at_ms.into()), ("device", bytes(&device.0))])
    };
    object([
        ("id", bytes(&entry.id.0)),
        ("kind", kind),
        ("name", text(&entry.name)),
        ("account", or_null(entry.account.as_ref().map(text))),
        ("icon", or_null(entry.icon.as_ref().map(text))),
        ("iconHue", or_null(entry.icon_hue)),
        ("tokenExpiry", or_null(entry.token_expiry)),
        ("websites", array(&entry.websites, website)),
        ("inTrash", or_null(entry.in_trash)),
        (
            "conflicts",
            array(entry.conflicts.iter().copied(), HistoryField::name),
        ),
        ("hasCode", entry.has_code.into()),
        ("hasPassword", entry.has_password.into()),
        ("hasRecoveryCodes", entry.has_recovery_codes.into()),
        ("hasUnknownFields", entry.has_unknown_fields.into()),
        ("lastChange", or_null(entry.last_change.map(last_change))),
        ("size", entry.size.into()),
        ("locked", entry.locked.into()),
        ("partlyLocked", entry.partly_locked.into()),
        (
            "sealed",
            array(entry.sealed.iter().copied(), HistoryField::name),
        ),
        (
            "sitePasskey",
            or_null(entry.site_passkey.as_ref().map(site_passkey)),
        ),
    ])
}

fn site_passkey(info: &SitePasskeyInfo) -> JsValue {
    object(site_passkey_fields(info))
}

pub fn site_passkey_fields(info: &SitePasskeyInfo) -> [(&'static str, JsValue); 7] {
    [
        ("credentialId", bytes(&info.credential_id)),
        ("algorithm", info.algorithm.into()),
        ("rpId", info.rp_id.as_str().into()),
        ("userHandle", bytes(&info.user_handle)),
        ("userName", text(&info.user_name)),
        ("displayName", text(&info.display_name)),
        ("createdMs", info.created_ms.into()),
    ]
}

pub fn one_time_code(code: &y3p_core::Code) -> JsValue {
    object([
        ("code", text(&code.code)),
        ("validSeconds", code.valid_seconds.into()),
        ("period", code.period.into()),
    ])
}

pub fn stamp(stamp: Stamp) -> JsValue {
    object([
        ("tick", stamp.tick.into()),
        ("device", bytes(&stamp.device.0)),
    ])
}

pub fn revealed(version: &RevealedVersion) -> JsValue {
    let otp = version.otp.map(|(algorithm, digits, period)| {
        object([
            ("algorithm", Algorithm::name(algorithm)),
            ("digits", digits.into()),
            ("period", period.into()),
        ])
    });
    object([
        ("stamp", stamp(version.stamp)),
        ("value", text(&version.value)),
        ("otp", or_null(otp)),
        (
            "sitePasskey",
            or_null(version.site_passkey.as_ref().map(site_passkey)),
        ),
        (
            "recoveryCodes",
            or_null(version.recovery_codes.as_ref().map(|codes| {
                array(codes, |code| {
                    object([
                        ("id", bytes(&code.id)),
                        ("text", text(&code.text)),
                        ("used", code.used.into()),
                    ])
                })
            })),
        ),
        ("current", version.current.into()),
        ("conflicting", version.conflicting.into()),
        ("unreadable", version.unreadable.into()),
        ("locked", version.locked.into()),
    ])
}

pub fn device(device: &DeviceInfo) -> JsValue {
    object([
        ("id", bytes(&device.id.0)),
        ("name", text(&device.name)),
        ("addedMs", or_null(device.added_ms)),
        ("removed", device.removed.into()),
        ("this", device.this.into()),
    ])
}

pub fn report(report: y3p_core::Report) -> JsValue {
    use y3p_core::Report;
    let about = |name, device: DeviceId| tagged(name, [("device", bytes(&device.0))]);
    let change = |name, device: DeviceId, date_ms: u64| {
        let date = ("dateMs", date_ms.into());
        tagged(name, [("device", bytes(&device.0)), date])
    };
    match report {
        Report::Unreadable(device) => about("unreadable", device),
        Report::NotRecognised(device) => about("notRecognised", device),
        Report::NeedsNewerVersion(device) => about("needsNewerVersion", device),
        Report::OlderThanKnown(device) => about("olderThanKnown", device),
        Report::DifferentThanKnown(device) => about("differentThanKnown", device),
        Report::Missing(device) => about("missing", device),
        Report::StorageWentBack => tagged("storageWentBack", []),
        Report::RemovedHere => tagged("removedHere", []),
        Report::SlotsNotExpected => tagged("slotsNotExpected", []),
        Report::Moved {
            device,
            kind,
            date_ms,
        } => tagged(
            "moved",
            [
                ("device", bytes(&device.0)),
                ("kind", kind.into()),
                ("dateMs", date_ms.into()),
            ],
        ),
        Report::RemovedDeviceChanged(device) => about("removedDeviceChanged", device),
        Report::PasswordChanged { device, date_ms } => change("passwordChanged", device, date_ms),
        Report::KitChanged { device, date_ms } => change("kitChanged", device, date_ms),
        Report::EntryCameBack(id) => tagged("entryCameBack", [("id", bytes(&id.0))]),
    }
}

pub fn outcome(outcome: &RoundOutcome) -> JsValue {
    let entries = |entries: &RemovedEntries| {
        let entry = |(id, removal): (&y3p_core::EntryId, &y3p_core::EntryRemoval)| {
            object([
                ("id", bytes(&id.0)),
                ("removal", EntryRemoval::name(*removal)),
            ])
        };
        [("entries", array(entries, entry))]
    };
    match outcome {
        RoundOutcome::Complete => tagged("complete", []),
        RoundOutcome::Removed => tagged("removed", []),
        RoundOutcome::Ask(shown) => tagged("ask", entries(shown)),
        RoundOutcome::TooLargeToKeep(shown) => tagged("tooLargeToKeep", entries(shown)),
        RoundOutcome::Refused(error) => tagged("refused", [("error", Code(*error).into())]),
    }
}

pub fn to_save(to_save: &ToSave) -> JsValue {
    match to_save {
        ToSave::Nothing => tagged("nothing", []),
        ToSave::State(new) => tagged("state", [("state", state(new))]),
        ToSave::File => tagged("file", []),
        ToSave::AsNewDevice { old, new } => tagged(
            "asNewDevice",
            [("old", bytes(&old.0)), ("new", bytes(&new.0))],
        ),
    }
}

pub fn upload_need(need: UploadNeed) -> JsValue {
    match need {
        UploadNeed::No => tagged("no", []),
        UploadNeed::Now => tagged("now", []),
        UploadNeed::After(ms) => tagged("after", [("atMs", ms.into())]),
        UploadNeed::SaveFirst => tagged("saveFirst", []),
        UploadNeed::TooLarge => tagged("tooLarge", []),
        UploadNeed::Removed => tagged("removed", []),
    }
}
