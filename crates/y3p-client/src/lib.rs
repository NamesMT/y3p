//! What every y3p app outside of a browser does with its vaults. It keeps them in one SQLite
//! database, and holds the open ones in memory. The screens and what the system offers, such as
//! a fingerprint, are not here.
//!
//! An app and a part of it that runs in another process, such as the one that fills in passwords,
//! can use the same database at the same time.

mod asset_links;
mod backup;
mod client;
mod copies;
mod env;
mod error;
mod form;
mod passkeys;
mod password;
mod second;
mod store;
#[cfg(test)]
mod tests;
mod website;

pub use asset_links::names_app;
pub use backup::{Backup, NewBackup};
pub use client::{Asked, Client, Closed, Draft, DraftId, Opened, Typed};
pub use copies::{CopyId, EarlierCopy, Notes, Saved, Unsettled};
pub use env::System;
pub use error::Error;
pub use form::Form;
pub use passkeys::{app_request, browser_request};
pub use password::{Strength, strength, suggest_password, suggest_words};
pub use store::Store;
pub use website::{
    browser_origin, can_cover_subdomains, covers_rp_id, fits_website, website_address,
};
