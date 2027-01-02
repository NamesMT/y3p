//! What the screens ask for. A generator reads this file and writes the Dart side of it.

use flutter_rust_bridge::frb;
use y3p_core::{Env, read_kit};

pub use crate::Problem;
use crate::frb_generated::StreamSink;
use crate::state::{self, entry_id, vault_id, write_id};

pub struct VaultState {
    pub id: String,
    pub is_open: bool,
}

/// An entry in the list. It has no secrets.
pub struct Entry {
    pub id: String,
    pub name: String,
    pub account: Option<String>,
    pub has_code: bool,
    pub in_trash: bool,
    /// Its secrets have the extra lock.
    pub is_locked: bool,
}

pub struct Code {
    pub digits: String,
    /// When the next one comes, in milliseconds since 1970.
    pub end_ms: i64,
    /// In seconds.
    pub period: u16,
}

/// `folder` is where the database is. Comes before everything else, and may come again. What is wrong
/// with the database, [`vaults`] says.
pub fn start(folder: String) -> Result<(), Problem> {
    state::start(&folder)
}

/// Says each time that something was locked, opened or saved, here or by Kotlin.
#[frb(stream_dart_await)]
pub fn watch(changes: StreamSink<()>) {
    state::watch(std::sync::Arc::new(move || changes.add(()).is_ok()));
}

pub fn vaults() -> Result<Vec<VaultState>, Problem> {
    let vault = |(id, is_open): (y3p_core::VaultId, bool)| VaultState {
        id: write_id(&id.0),
        is_open,
    };
    Ok(state::vaults()?.into_iter().map(vault).collect())
}

/// Takes about a second.
pub fn unlock(vault: String, password: String) -> Result<(), Problem> {
    state::unlock(vault_id(&vault)?, &password)
}

pub fn lock() {
    state::lock();
}

pub struct Restored {
    pub vault: String,
    /// The devices that were removed, and count again. The user has to hear of it.
    pub came_back: Vec<String>,
}

/// `kit`: the code of the kit. `password` counts only for a strict one.
pub fn restore(
    backup: Vec<u8>,
    kit: String,
    password: String,
    device_name: String,
) -> Result<Restored, Problem> {
    let restored = state::restore(&backup, &read_kit(&kit)?, &password, &device_name)?;
    Ok(Restored {
        vault: write_id(&restored.vault.0),
        came_back: restored
            .came_back
            .iter()
            .map(|name| name.to_string())
            .collect(),
    })
}

pub fn entries(vault: String) -> Result<Vec<Entry>, Problem> {
    let list = state::read(vault_id(&vault)?, |vault, _| Ok(vault.list()))?;
    let entry = |entry: &y3p_core::EntrySummary| Entry {
        id: write_id(&entry.id.0),
        name: entry.name.to_string(),
        account: entry.account.as_deref().cloned(),
        has_code: entry.has_code,
        in_trash: entry.in_trash.is_some(),
        is_locked: entry.locked,
    };
    Ok(list.iter().map(entry).collect())
}

/// The one-time code of now.
pub fn code(vault: String, entry: String) -> Result<Code, Problem> {
    let entry = entry_id(&entry)?;
    let (now, code) = state::read(vault_id(&vault)?, |vault, env| {
        // First: if a second begins in between, the end is too early and not too late.
        Ok((env.now_ms(), vault.code(env, entry)?))
    })?;
    let second = now.checked_div(1000).unwrap_or(0);
    let end = second.saturating_add(u64::from(code.valid_seconds));
    Ok(Code {
        digits: code.code.to_string(),
        end_ms: end.saturating_mul(1000).cast_signed(),
        period: code.period,
    })
}
