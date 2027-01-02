//! The y3p vault core. It does no I/O: time and random bytes come through [`Env`].

#![cfg_attr(test, allow(clippy::arithmetic_side_effects))]

mod body;
mod carry;
pub mod cbor;
mod clock;
mod codes;
pub mod crypto;
mod edit;
mod env;
mod error;
mod field;
mod file;
mod ids;
pub mod limits;
mod lock;
mod shared;
mod site_passkey;
mod site_recovery_codes;
mod slots;
mod stamp;
#[cfg(feature = "test-tools")]
pub mod test_tools;
#[cfg(test)]
mod testing;
mod totp;
mod vault;
mod webauthn;

pub use body::{Known, Notes, Upload, content_digest, decode_body, encode_body};
pub use carry::{
    LocalPurpose, Pairing, Storage, open_local, read_pairing, read_storage_update, seal_local,
    write_pairing, write_storage_update,
};
pub use clock::{ClockCheck, ClockReport, check_clock};
pub use codes::{Grid, Kit, draw_kit, random_symbols, read_kit, write_kit};
pub use edit::{Code, Edit, EntrySummary, EntryType, HistoryField, NextStamp, RevealedVersion};
pub use env::Env;
pub use error::Error;
pub use field::{Field, History, ItemKey, Version};
pub use file::{Header, NewHeader, fingerprint, open_file, read_header, seal_file};
pub use ids::{DeviceId, EntryId, SlotId, VaultId};
pub use lock::{EntryLock, Lock, Locks};
pub use shared::{Entry, Record, Shared};
pub use site_passkey::{SitePasskey, SitePasskeyInfo};
pub use site_recovery_codes::SiteRecoveryCode;
pub use slots::{KeysToWrap, Slot, Slots, unwrap_password, unwrap_recovery};
pub use stamp::{Seen, Stamp, next_tick};
pub use totp::{Algorithm, OtpSettings, base32, read_setup_key, totp};
pub use vault::{
    Already, Answer, Answers, Approval, ChangedSince, Copied, Credential, DeviceInfo, Difference,
    DifferentField, EntryRemoval, FieldName, FinishedUpload, Here, Join, KitInfo, KitKind,
    NewDevice, NewEntry, NewKit, NewVault, Notice, OldSlots, OtherCopy, Pick, ReadyUpload,
    RemovedEntries, Report, Restored, Round, RoundOutcome, Saved, SavedState, SealedForPasskey,
    SitePasskeyExport, StartedUpload, StoredFile, ToSave, UploadCheck, UploadMark, UploadNeed,
    UploadStart, Vault, open_with_passkey,
};
pub use webauthn::{
    AppCeremony, Assertion, Attestation, BrowserCeremony, Ceremony, NewSitePasskey, PrfInputs,
    PrfResults, SiteRequest,
};
