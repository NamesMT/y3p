//! What every y3p app outside of a browser does with its vaults. It keeps them in one SQLite
//! database, and holds the open ones in memory. The screens and what the system offers, such as
//! a fingerprint, are not here.
//!
//! An app and a part of it that runs in another process, such as the one that fills in passwords,
//! can use the same database at the same time.

mod backup;
mod client;
mod copies;
mod device;
mod env;
mod error;
mod form;
mod link;
mod password;
mod recovery_codes;
mod second;
mod store;
#[cfg(test)]
mod tests;

pub use backup::{Backup, NewBackup};
pub use client::{Asked, Changed, Client, Closed, Draft, DraftId, Opened, Typed};
pub use copies::{CopyId, EarlierCopy, Notes, Saved, Unsettled};
pub use device::{BackupNote, FingerSecret, NewFingerprint, Place};
pub use env::System;
pub use error::Error;
pub use form::{
    Form, FormAnswer, FormDraft, FormField, IfGone, Start, Values, hue_of, saved_secret,
};
pub use link::{LinkProblem, read_setup_link};
pub use password::{PASSWORD_KINDS, Strength, strength, suggest_password, suggest_words};
pub use recovery_codes::{mark_recovery_code, recovery_codes};
pub use store::Store;
