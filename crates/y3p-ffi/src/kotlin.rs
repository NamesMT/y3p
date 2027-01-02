//! What Android asks for through Kotlin, also while Flutter does not run.

use std::sync::Arc;

use y3p_core::HistoryField;

use crate::Problem;
use crate::state::{self, entry_id, vault_id, write_id};

/// A login that can be filled in. Without its password.
#[derive(uniffi::Record)]
pub struct Login {
    pub vault: String,
    pub entry: String,
    pub name: String,
    pub account: Option<String>,
}

#[uniffi::export(with_foreign)]
pub trait Watcher: Send + Sync {
    /// Something was locked, opened or saved, here or by Dart. Called from any thread.
    fn changed(&self);
}

/// See `dart::start`. Whichever comes first opens the database.
#[uniffi::export]
pub fn start(folder: &str) -> Result<(), Problem> {
    state::start(folder)
}

#[uniffi::export]
pub fn watch(watcher: Arc<dyn Watcher>) {
    state::watch(Arc::new(move || {
        watcher.changed();
        true
    }));
}

#[uniffi::export]
pub fn is_open() -> bool {
    state::vaults().is_ok_and(|vaults| vaults.iter().any(|(_, is_open)| *is_open))
}

#[uniffi::export]
pub fn lock() {
    state::lock();
}

/// The vaults that are saved here. Empty if there are none yet.
#[uniffi::export]
pub fn vaults() -> Result<Vec<String>, Problem> {
    let vaults = state::vaults()?;
    Ok(vaults.iter().map(|(id, _)| write_id(&id.0)).collect())
}

/// See `dart::unlock`.
#[uniffi::export]
pub fn unlock(vault: &str, password: &str) -> Result<(), Problem> {
    state::unlock(vault_id(vault)?, password)
}

/// Those of all open vaults for exactly this origin, such as `https://example.com`. Entries that count
/// for subdomains too are only found on their own address: that needs the Public Suffix List.
#[uniffi::export]
pub fn logins(origin: &str) -> Result<Vec<Login>, Problem> {
    let mut all = Vec::new();
    for (id, _) in state::vaults()?.into_iter().filter(|(_, is_open)| *is_open) {
        let list = state::read(id, |vault, _| Ok(vault.list()))?;
        let can_fill = |entry: &&y3p_core::EntrySummary| {
            entry.has_password
                && entry.in_trash.is_none()
                && !entry.locked
                && entry
                    .websites
                    .iter()
                    .any(|(address, _)| **address == *origin)
        };
        all.extend(list.iter().filter(can_fill).map(|entry| Login {
            vault: write_id(&id.0),
            entry: write_id(&entry.id.0),
            name: entry.name.to_string(),
            account: entry.account.as_deref().cloned(),
        }));
    }
    Ok(all)
}

/// The password that is in use.
#[uniffi::export]
pub fn password(vault: &str, entry: &str) -> Result<String, Problem> {
    let entry = entry_id(entry)?;
    state::read(vault_id(vault)?, |vault, _| {
        let versions = vault.reveal(entry, HistoryField::Password)?;
        let current = versions.iter().find(|version| version.current);
        Ok(current.ok_or(y3p_core::Error::NotFound)?.value.to_string())
    })
}
