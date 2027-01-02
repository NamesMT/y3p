//! The vaults of this process. Dart and Kotlin both begin here, whichever of them starts first.

use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use y3p_client::{Backup, Client, DraftId, NewBackup, Notes, Store, System, Typed};
use y3p_core::crypto::HashSetting;
use y3p_core::{
    ClockReport, Credential, EntryId, Kit, KitInfo, KitKind, NewKit, NewVault, Vault, VaultId,
    read_header,
};
use zeroize::Zeroizing;

use crate::Problem;

type Result<T> = std::result::Result<T, Problem>;

/// Called after something was locked, opened or saved, from any thread. `false` ends it.
pub type Watcher = Arc<dyn Fn() -> bool + Send + Sync>;

struct State {
    file: PathBuf,
    /// Without one: `NoDatabase` until the first vault is saved, or what is wrong.
    client: Result<Client<System>>,
    /// Goes up with each lock, also while there is no client.
    locks: u64,
    /// The backup that is being written.
    backup: Option<(VaultId, NewBackup)>,
}

impl State {
    fn open(file: PathBuf, locks: u64) -> Self {
        let client = Store::open(&file).map(|store| Client::new(store, System));
        Self {
            file,
            client: client.map_err(Problem::from),
            locks,
            backup: None,
        }
    }
}

static STATE: Mutex<Option<State>> = Mutex::new(None);
static WATCHERS: Mutex<Vec<Watcher>> = Mutex::new(Vec::new());

/// Everybody else waits meanwhile, also the button that locks. So `work` is never slow, such as
/// hashing a password.
///
/// If it panics, nobody knows what it left behind: then everything is locked and read again.
fn with_state<T>(work: impl FnOnce(&mut Option<State>) -> Result<T>) -> Result<T> {
    let mut state = STATE.lock().unwrap_or_else(PoisonError::into_inner);
    match catch_unwind(AssertUnwindSafe(|| work(&mut state))) {
        Ok(given) => given,
        Err(panic) => {
            if let Some(State { file, locks, .. }) = state.take() {
                *state = Some(State::open(file, locks.wrapping_add(1)));
            }
            drop(state);
            tell();
            resume_unwind(panic)
        }
    }
}

fn with_client<T>(work: impl FnOnce(&mut Client<System>) -> Result<T>) -> Result<T> {
    with_state(|state| {
        let state = state.as_mut().ok_or(Problem::NoDatabase)?;
        work(state.client.as_mut().map_err(|problem| *problem)?)
    })
}

/// Opens the database in this folder, unless that is done already.
pub fn start(folder: &str) -> Result<()> {
    with_state(|state| {
        let locks = match state {
            Some(State { client: Ok(_), .. }) => return Ok(()),
            Some(State { locks, .. }) => *locks,
            None => 0,
        };
        // After a problem, it may be over now.
        *state = Some(State::open(Path::new(folder).join("vaults.db"), locks));
        Ok(())
    })
}

pub fn watch(watcher: Watcher) {
    watchers().push(watcher);
}

fn watchers() -> MutexGuard<'static, Vec<Watcher>> {
    WATCHERS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Never while `STATE` is held: a watcher may call us.
fn tell() {
    let all = watchers().clone();
    let ended: Vec<_> = all.into_iter().filter(|watcher| !watcher()).collect();
    if !ended.is_empty() {
        watchers().retain(|watcher| !ended.iter().any(|ended| Arc::ptr_eq(ended, watcher)));
    }
}

/// Each with whether it is open.
pub fn vaults() -> Result<Vec<(VaultId, bool)>> {
    with_state(
        |state| match &state.as_ref().ok_or(Problem::NoDatabase)?.client {
            Ok(client) => {
                let ids = client.vaults()?;
                Ok(ids.into_iter().map(|id| (id, client.is_open(id))).collect())
            }
            Err(Problem::NoDatabase) => Ok(Vec::new()),
            Err(problem) => Err(*problem),
        },
    )
}

pub fn unlock(id: VaultId, password: &str) -> Result<()> {
    let closed = with_client(|client| Ok(client.closed(id)?))?;
    let opened = closed.open(&System, Typed::Password(password))?;
    with_client(|client| Ok(client.enter(opened)?))?;
    tell();
    Ok(())
}

/// Locks all of them.
pub fn lock() {
    let _ = with_state(|state| {
        if let Some(state) = state {
            state.locks = state.locks.wrapping_add(1);
            if let Ok(client) = &mut state.client {
                client.lock_all();
            }
        }
        Ok(())
    });
    tell();
}

/// The number of locks until now, for [`keep`]. Before the slow part: what counts is the look when it
/// is saved. `id`: the vault, if it has one yet.
fn before_keeping(id: Option<VaultId>) -> Result<u64> {
    with_state(|state| {
        let state = state.as_ref().ok_or(Problem::NoDatabase)?;
        match &state.client {
            Ok(client) => match id {
                Some(id) if client.vaults()?.contains(&id) => Err(Problem::HasVault),
                _ => Ok(state.locks),
            },
            Err(Problem::NoDatabase | Problem::LostDatabase) => Ok(state.locks),
            Err(problem) => Err(*problem),
        }
    })
}

/// Makes a new vault without a kit, and leaves it open.
pub fn create(name: &str, device_name: &str, password: &str) -> Result<VaultId> {
    let locks = before_keeping(None)?;
    let new = NewVault {
        password,
        setting: HashSetting::Standard,
        vault_name: name,
        device_name,
        kit: None,
    };
    let (vault, _) = Vault::create(&mut System, &new, ClockReport::default())?;
    let id = vault.id();
    let kept = keep(vault, locks, None);
    // Also after an error: it can be saved all the same.
    tell();
    kept?;
    Ok(id)
}

/// A new kit in place of the old one. Only this shows it.
pub fn make_kit(id: VaultId, password: &str, kind: KitKind) -> Result<NewKit> {
    let asked = with_client(|client| Ok(client.ask(id)?))?;
    let approval = asked.approve(Typed::Password(password))?;
    change(id, None, |vault, env| vault.new_kit(env, approval, kind))
}

pub fn confirm_kit(id: VaultId, kit: &str) -> Result<()> {
    with_client(|client| Ok(client.confirm_kit(id, kit)?))?;
    tell();
    Ok(())
}

/// How far a vault can come back if this device is gone.
pub struct Safety {
    pub kit: Option<KitInfo>,
    pub has_kit: bool,
    pub backup: Option<Backup>,
}

pub fn safety(id: VaultId) -> Result<Safety> {
    with_client(|client| {
        Ok(Safety {
            kit: client.read(id, |vault, _| Ok(vault.kit()))?,
            has_kit: client.has_kit(id)?,
            backup: client.backup(id)?,
        })
    })
}

/// Gives the file to write. Only the last one that was begun can be finished.
pub fn start_backup(id: VaultId) -> Result<Vec<u8>> {
    with_state(|state| {
        let state = state.as_mut().ok_or(Problem::NoDatabase)?;
        let client = state.client.as_mut().map_err(|problem| *problem)?;
        let new = client.start_backup(id)?;
        let file = new.file().to_vec();
        state.backup = Some((id, new));
        Ok(file)
    })
}

/// `read`: what the place of the backup gives now.
pub fn finish_backup(id: VaultId, read: &[u8]) -> Result<()> {
    with_state(|state| {
        let state = state.as_mut().ok_or(Problem::NoDatabase)?;
        let client = state.client.as_mut().map_err(|problem| *problem)?;
        let new = state.backup.as_ref().filter(|(of, _)| *of == id);
        let (_, new) = new.ok_or(Problem::NoBackup)?;
        client.finish_backup(id, new, read)?;
        state.backup = None;
        Ok(())
    })?;
    tell();
    Ok(())
}

pub fn take_notes() -> Result<Notes> {
    with_client(|client| Ok(client.take_notes()))
}

/// Changes an open vault and saves it, with the end of this draft.
pub fn change<T>(
    id: VaultId,
    draft: Option<DraftId>,
    work: impl FnOnce(&mut Vault, &mut System) -> std::result::Result<T, y3p_core::Error>,
) -> Result<T> {
    let changed = with_client(|client| Ok(client.change(id, draft, work)?));
    // Also after an error: it can be saved all the same.
    tell();
    changed
}

/// Everything about drafts that is quick and changes nothing in the vault.
pub fn with_drafts<T>(work: impl FnOnce(&mut Client<System>) -> Result<T>) -> Result<T> {
    with_client(work)
}

pub struct Restored {
    pub vault: VaultId,
    /// The names of the devices that were removed, and count again.
    pub came_back: Vec<Zeroizing<String>>,
}

pub fn restore(backup: &[u8], kit: &Kit, password: &str, device_name: &str) -> Result<Restored> {
    let id = read_header(backup)?.vault;
    let locks = before_keeping(Some(id))?;
    let credential = match kit {
        Kit::Normal(code) => Credential::Recovery(code),
        Kit::Strict(secret) => Credential::Password { password, secret },
    };
    let clock = ClockReport::default();
    let new = match Vault::restore_backup(&mut System, backup, credential, device_name, clock)? {
        y3p_core::Restored::New(new) => *new,
        y3p_core::Restored::ReadOnly(_) => return Err(Problem::NeedsNewerVersion),
    };
    let devices = new.vault.devices().into_iter();
    let came_back = devices
        .filter(|device| new.not_removed.contains(&device.id))
        .map(|device| device.name)
        .collect();
    // Who typed it has it.
    let kit = new.vault.kit();
    let kept = keep(new.vault, locks, kit);
    // Also after an error: it can be saved all the same.
    tell();
    kept?;
    Ok(Restored {
        vault: id,
        came_back,
    })
}

/// Saves it. It stays open, unless something was locked since `locks` was read.
/// `kit`: the one that the user has.
fn keep(vault: Vault, locks: u64, kit: Option<KitInfo>) -> Result<()> {
    with_state(|state| {
        let state = state.as_mut().ok_or(Problem::NoDatabase)?;
        if let Err(Problem::NoDatabase | Problem::LostDatabase) = state.client {
            let store = match Store::create(&state.file) {
                // Another process was faster.
                Err(y3p_client::Error::HasDatabase) => Store::open(&state.file),
                made => made,
            };
            state.client = Ok(Client::new(store?, System));
        }
        let client = state.client.as_mut().map_err(|problem| *problem)?;
        let id = client.keep(vault)?;
        if let Some(kit) = kit {
            client.confirm_kit(id, &kit.id)?;
        }
        if locks != state.locks {
            client.lock(id);
        }
        Ok(())
    })
}

pub fn read<T>(
    id: VaultId,
    look: impl FnOnce(&Vault, &System) -> std::result::Result<T, y3p_core::Error>,
) -> Result<T> {
    with_client(|client| Ok(client.read(id, look)?))
}

pub fn write_id(id: &[u8; 16]) -> String {
    format!("{:032x}", u128::from_be_bytes(*id))
}

fn read_id(text: &str) -> Result<[u8; 16]> {
    u128::from_str_radix(text, 16)
        .map(u128::to_be_bytes)
        .map_err(|_| Problem::NotFound)
}

pub fn vault_id(text: &str) -> Result<VaultId> {
    read_id(text).map(VaultId)
}

pub fn entry_id(text: &str) -> Result<EntryId> {
    read_id(text).map(EntryId)
}

pub fn draft_id(text: &str) -> Result<DraftId> {
    read_id(text).map(DraftId)
}
