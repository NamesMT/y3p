//! What the screens ask for. A generator reads this file and writes the Dart side of it.

pub mod entries;
pub mod fresh;
pub mod keys;
pub mod safety;
pub mod settings;
pub mod sync;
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
    /// A later version has saved it, so it only opens to be read.
    pub is_read_only: bool,
    /// The devices that had been removed and count again. Only while it is open, until the user has read it.
    pub came_back: Vec<String>,
    /// Two states were found, and the user has to choose one before it opens.
    pub two: Option<TwoStates>,
}

/// When they were saved
pub struct TwoStates {
    /// What the database has, if anything
    pub here_ms: Option<i64>,
    pub copy_ms: i64,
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

/// Also those that the user removed, and those of which only the second copy knows.
pub fn vaults() -> Result<Vec<VaultState>, Problem> {
    let places = match state::places() {
        Err(Problem::NoDatabase) => return Ok(Vec::new()),
        places => places?,
    };
    let reminder = state::settings()?.password_reminder;
    // If nobody can read the second copy, the notes say so.
    let mut unsettled = state::with_found(|client| client.unsettled()).unwrap_or_default();
    let two = |found: &y3p_client::Unsettled| TwoStates {
        here_ms: { found.here.as_ref() }.map(|here| here.saved_at_ms().cast_signed()),
        copy_ms: found.copy.saved_at_ms().cast_signed(),
    };
    let last = places.iter().map(|(place, _)| place.number).max();
    let vault = |(place, is_open): (y3p_client::VaultPlace, bool)| VaultState {
        is_read_only: is_open
            && state::read(place.id, |vault, _| Ok(vault.is_read_only())) == Ok(true),
        came_back: if is_open {
            state::with_found(|client| client.came_back(place.id)).unwrap_or_default()
        } else {
            Vec::new()
        },
        two: { unsettled.iter() }
            .find(|found| found.vault == place.id)
            .map(two),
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
    let mut all: Vec<_> = places.into_iter().map(vault).collect();
    unsettled.retain(|found| all.iter().all(|vault| vault.id != write_id(&found.vault.0)));
    // No number is known of these.
    let numbers = last.unwrap_or(0).saturating_add(1)..;
    all.extend(
        { unsettled.iter().zip(numbers) }.map(|(found, number)| VaultState {
            id: write_id(&found.vault.0),
            number,
            name: None,
            is_open: false,
            has_fingerprint: false,
            is_password_due: false,
            shows_name: false,
            saved_ms: found.copy.saved_at_ms().cast_signed(),
            removed_ms: None,
            backup: None,
            is_read_only: false,
            came_back: Vec::new(),
            two: Some(two(found)),
        }),
    );
    Ok(all)
}

/// The user has read which devices count again.
pub fn came_back_read(vault: String) -> Result<(), Problem> {
    let id = vault_id(&vault)?;
    state::with_vaults(|client| Ok(client.came_back_read(id)?))
}

/// Somebody uses the app: the vaults stay open for some more time.
#[frb(sync)]
pub fn touch() {
    state::used();
}

pub fn lock() {
    state::lock();
}

/// A page shows so many, and says how many there are.
pub(crate) const MOST_NAMES: usize = 10;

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
    /// What is not in it
    pub lacks: Option<Lacks>,
    /// The kit that the user has, if it is not the one that works now. It still opens the vault on this device.
    pub old_kit: Option<OldKit>,
    /// What the user has to show, because the old one still opens the vault here
    pub waits_for: Option<Access>,
}

pub struct OldKit {
    pub id: String,
    pub is_strict: bool,
}

pub enum Access {
    Password,
    Kit,
}

/// Missing entries and other changes. None if the last backup may have been overwritten.
#[derive(Default)]
pub struct Lacks {
    pub names: Vec<String>,
    pub entries: i64,
    pub others: i64,
}

pub fn safety(vault: String) -> Result<Safety, Problem> {
    let id = vault_id(&vault)?;
    let name = state::read(id, |vault, _| Ok(vault.name()))?;
    let now = state::safety(id)?;
    let lacks =
        { now.backup.as_ref() }.map_or(y3p_client::Lacks::Nothing, y3p_client::Backup::lacks);
    let lacks = match lacks {
        y3p_client::Lacks::Nothing => Some(Lacks::default()),
        y3p_client::Lacks::Unknown => None,
        y3p_client::Lacks::Some(ids, others) => {
            let list = state::read(id, |vault, _| Ok(vault.list()))?;
            let new = list.iter().filter(|entry| ids.contains(&entry.id));
            Some(Lacks {
                names: new
                    .take(MOST_NAMES)
                    .map(|entry| entry.name.to_string())
                    .collect(),
                entries: i64::try_from(ids.len()).unwrap_or(0),
                others: i64::try_from(others).unwrap_or(0),
            })
        }
    };
    let kit = now.kit.as_ref().map(|kit| kit.id.to_string());
    let old_kit = now.in_hand.filter(|old| Some(&old.id) != kit.as_ref());
    Ok(Safety {
        vault_name: name.to_string(),
        is_strict: matches!(&now.kit, Some(kit) if kit.kind == KitKind::Strict),
        kit,
        has_kit: now.has_kit,
        backup_ms: now.backup.map(|last| last.written_at_ms.cast_signed()),
        lacks,
        old_kit: old_kit.map(|old| OldKit {
            id: old.id,
            is_strict: old.is_strict,
        }),
        waits_for: if now.pending.password {
            Some(Access::Password)
        } else {
            now.pending.kit.then_some(Access::Kit)
        },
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

/// What the user has to hear, until they have read it. See `y3p_client::Notes`.
pub struct Notes {
    pub second_copy_failed: bool,
    pub second_copy_damaged: bool,
    pub deleted_copies: i64,
    pub old_access_left: bool,
}

pub fn notes() -> Result<Notes, Problem> {
    let notes = state::with_found(|client| Ok(client.notes()))?;
    Ok(Notes {
        second_copy_failed: notes.second_copy_failed,
        second_copy_damaged: notes.second_copy_damaged,
        deleted_copies: notes.deleted_copies,
        old_access_left: notes.old_access_left,
    })
}

/// The user has read them.
pub fn notes_read() -> Result<(), Problem> {
    state::with_vaults(|client| Ok(client.notes_read()?))
}

pub struct Restored {
    pub vault: String,
    /// Otherwise a later version made the backup. Then it is open only to be read: `safety::reading`.
    pub is_saved: bool,
}

/// `kit`: the code of the kit. `password` counts only for a strict one.
pub fn restore(
    backup: Vec<u8>,
    kit: String,
    password: String,
    device_name: String,
) -> Result<Restored, Problem> {
    Ok(Restored {
        vault: write_id(&state::vault_of(&backup)?.0),
        is_saved: state::restore(&backup, &read_kit(&kit)?, &password, &device_name)?,
    })
}
