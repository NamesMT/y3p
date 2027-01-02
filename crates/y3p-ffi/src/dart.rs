//! What the screens ask for. A generator reads this file and writes the Dart side of it.

use flutter_rust_bridge::frb;
use y3p_core::read_kit;
use zeroize::Zeroizing;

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
    pub icon: Option<String>,
    pub icon_hue: Option<u16>,
    pub has_code: bool,
    pub has_password: bool,
    pub in_trash: bool,
    /// Its secrets have the extra lock.
    pub is_locked: bool,
}

pub struct Code {
    pub digits: String,
    /// 1 to the period.
    pub valid_seconds: u16,
    pub period: u16,
}

/// `folder` is where the database is. Comes before everything else, and may come again.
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

/// `kit`: the code of the kit. `password` counts only for a strict one.
pub fn restore(
    backup: Vec<u8>,
    kit: String,
    password: String,
    device_name: String,
) -> Result<String, Problem> {
    let id = state::restore(&backup, &read_kit(&kit)?, &password, &device_name)?;
    Ok(write_id(&id.0))
}

pub fn entries(vault: String) -> Result<Vec<Entry>, Problem> {
    let text = |text: &Option<Zeroizing<String>>| text.as_deref().cloned();
    let list = state::read(vault_id(&vault)?, |vault, _| Ok(vault.list()))?;
    let entry = |entry: &y3p_core::EntrySummary| Entry {
        id: write_id(&entry.id.0),
        name: entry.name.to_string(),
        account: text(&entry.account),
        icon: text(&entry.icon),
        icon_hue: entry.icon_hue,
        has_code: entry.has_code,
        has_password: entry.has_password,
        in_trash: entry.in_trash.is_some(),
        is_locked: entry.locked,
    };
    Ok(list.iter().map(entry).collect())
}

/// The one-time code of now.
pub fn code(vault: String, entry: String) -> Result<Code, Problem> {
    let entry = entry_id(&entry)?;
    let code = state::read(vault_id(&vault)?, |vault, env| vault.code(env, entry))?;
    Ok(Code {
        digits: code.code.to_string(),
        valid_seconds: code.valid_seconds,
        period: code.period,
    })
}
