//! What the screens ask for. A generator reads this file and writes the Dart side of it.

pub mod entries;
pub mod keys;
pub mod settings;
pub mod transfer;

use flutter_rust_bridge::frb;
use y3p_core::{KitKind, read_kit};

pub use crate::Problem;
use crate::frb_generated::StreamSink;
use crate::state::{self, vault_id, write_id};

/// A vault, as it can be named while it is locked.
pub struct VaultState {
    pub id: String,
    /// For "Vault 01"
    pub number: i64,
    /// `None` while it is locked, unless the user wants to see it
    pub name: Option<String>,
    pub is_open: bool,
    /// Whether a fingerprint can open it, and whether the password has to be typed this time all the same
    pub has_fingerprint: bool,
    pub is_password_due: bool,
    /// Whether the name shows while it is locked
    pub shows_name: bool,
    pub saved_ms: i64,
    /// When the user removed it. It can still be put back.
    pub removed_ms: Option<i64>,
    pub backup: Option<LastBackup>,
}

/// What is known of the last backup of a locked vault: see `y3p_client::BackupNote`.
pub struct LastBackup {
    pub written_ms: i64,
    pub kit: Option<String>,
    pub has_kit: bool,
    pub is_whole: bool,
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

/// Also those that the user removed.
pub fn vaults() -> Result<Vec<VaultState>, Problem> {
    let places = match state::places() {
        Err(Problem::NoDatabase) => return Ok(Vec::new()),
        places => places?,
    };
    let reminder = state::settings()?.password_reminder;
    let vault = |(place, is_open): (y3p_client::Place, bool)| VaultState {
        id: write_id(&place.id.0),
        number: place.number,
        shows_name: place.name.is_some(),
        name: if is_open {
            let name = state::read(place.id, |vault, _| Ok(vault.name()));
            name.ok().map(|name| name.to_string())
        } else {
            place.name
        },
        is_open,
        has_fingerprint: place.has_fingerprint,
        is_password_due: state::is_password_due(place.typed_at_ms, reminder),
        saved_ms: place.saved_at_ms.cast_signed(),
        removed_ms: place.removed_at_ms.map(u64::cast_signed),
        backup: place.backup.map(|last| LastBackup {
            written_ms: last.written_at_ms.cast_signed(),
            kit: last.kit,
            has_kit: last.has_kit,
            is_whole: last.is_whole,
        }),
    };
    Ok(places.into_iter().map(vault).collect())
}

/// Somebody uses the app: the vaults stay open for some more time.
#[frb(sync)]
pub fn touch() {
    crate::locking::touch();
}

pub fn lock() {
    state::lock();
}

/// How far a vault can come back if this device is gone.
pub struct Safety {
    pub vault_name: String,
    /// The id of the kit that works now
    pub kit: Option<String>,
    pub is_strict: bool,
    /// The user has said that they have it.
    pub has_kit: bool,
    /// When the last backup was written that this kit opens
    pub backup_ms: Option<i64>,
    /// How many entries or changes are not in it. `None` if nobody knows.
    pub missing: Option<i64>,
}

pub fn safety(vault: String) -> Result<Safety, Problem> {
    let id = vault_id(&vault)?;
    let name = state::read(id, |vault, _| Ok(vault.name()))?;
    let now = state::safety(id)?;
    let missing = now.backup.as_ref().and_then(|last| last.missing.as_ref());
    let missing = missing.map(|missing| missing.important.len().saturating_add(missing.others));
    Ok(Safety {
        vault_name: name.to_string(),
        is_strict: matches!(&now.kit, Some(kit) if kit.kind == KitKind::Strict),
        kit: now.kit.map(|kit| kit.id.to_string()),
        has_kit: now.has_kit,
        backup_ms: now.backup.map(|last| last.written_at_ms.cast_signed()),
        missing: missing.and_then(|missing| i64::try_from(missing).ok()),
    })
}

/// Begins a backup, once the user has chosen where. Gives the file to write.
pub fn start_backup(vault: String) -> Result<Vec<u8>, Problem> {
    state::start_backup(vault_id(&vault)?)
}

/// `read`: what the place of the backup gives now. Only then does it count.
pub fn finish_backup(vault: String, read: Vec<u8>) -> Result<(), Problem> {
    state::finish_backup(vault_id(&vault)?, &read)
}

/// What the user has to hear. Each is given once. See `y3p_client::Notes`.
pub struct Notes {
    pub second_copy_failed: bool,
    pub second_copy_damaged: bool,
    pub deleted_copies: i64,
    pub old_access_left: bool,
}

pub fn take_notes() -> Result<Notes, Problem> {
    let notes = state::take_notes()?;
    Ok(Notes {
        second_copy_failed: notes.second_copy_failed,
        second_copy_damaged: notes.second_copy_damaged,
        deleted_copies: i64::try_from(notes.deleted_copies).unwrap_or(i64::MAX),
        old_access_left: notes.old_access_left,
    })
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
