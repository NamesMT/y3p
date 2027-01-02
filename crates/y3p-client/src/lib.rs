//! What every y3p app outside of a browser does with its vaults. It keeps them in one SQLite
//! database, and holds the open ones in memory. The screens and what the system offers, such as
//! a fingerprint, are not here.
//!
//! An app and a part of it that runs in another process, such as the one that fills in passwords,
//! can use the same database at the same time.

mod access;
mod asset_links;
mod backup;
mod client;
mod compare;
mod copies;
mod damage;
mod device;
mod env;
mod error;
mod form;
mod import;
mod link;
mod passkeys;
mod password;
mod plain;
mod recovery_codes;
mod second;
mod states;
mod store;
mod sync;
#[cfg(test)]
mod tests;
mod website;

pub use access::{KitInHand, Pending, Shown};
pub use asset_links::names_app;
pub use backup::{Backup, Lacks, NewBackup};
pub use client::{Asked, Changed, Client, Closed, Draft, DraftId, Opened, Typed};
pub use compare::{Comparison, Picked};
pub use copies::{Before, CopyId, EarlierCopy, Notes};
pub use damage::{Damage, DamagedFile, DamagedVault, Fate, damaged_files, drop_damaged_file};
pub use device::{BackupNote, FingerSecret, NewFingerprint, Place as VaultPlace};
pub use env::System;
pub use error::Error;
pub use form::{
    Form, FormAnswer, FormDraft, FormField, IfGone, Start, Values, hue_of, saved_secret,
};
pub use import::{Detail, HasPasskey, Here, Import, Input, Outcome as ImportOutcome, Row, Why};
pub use link::{LinkProblem, read_setup_link};
pub use passkeys::{app_request, browser_request};
pub use password::{PASSWORD_KINDS, Strength, strength, suggest_password, suggest_words};
pub use plain::{PlainExport, PlainFormat, PlainParts};
pub use recovery_codes::{mark_recovery_code, recovery_codes};
pub use states::{BothStates, OpenState, Saved, Unsettled, Whose};
pub use store::Store;
pub use sync::{
    Access, DriveSettings, KnownFile, NextPlace, Note, OldPlace, OneDriveSettings, Outcome, Place,
    Problem, ReadBack, S3Settings, Saving, SealedPlace, Sent, Stopped, StorageKind, SyncNotes,
    SyncState, new_secret,
};
pub use website::{
    browser_origin, can_cover_subdomains, covers_rp_id, fits_website, website_address,
};
/// What a file says about an entry
pub use y3p_import::{Lack, Reason};
