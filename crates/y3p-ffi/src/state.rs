//! The vaults of this process. Dart and Kotlin both begin here, whichever of them starts first.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use y3p_client::{Client, Store, System, Typed};
use y3p_core::{ClockReport, Credential, EntryId, Kit, Restored, Vault, VaultId, read_header};

use crate::Problem;

type Result<T> = std::result::Result<T, Problem>;

/// Called after something was locked, opened or saved, from any thread. `false` ends it.
pub type Watcher = Arc<dyn Fn() -> bool + Send + Sync>;

struct State {
    file: PathBuf,
    /// `None` until the first vault is saved.
    client: Option<Client<System>>,
}

static STATE: Mutex<Option<State>> = Mutex::new(None);
static WATCHERS: Mutex<Vec<Watcher>> = Mutex::new(Vec::new());

/// Whoever holds this keeps everybody else waiting, also the button that locks. So nothing slow is
/// done with it, such as hashing a password.
fn state() -> MutexGuard<'static, Option<State>> {
    STATE.lock().unwrap_or_else(|broken| {
        // Something panicked while it changed this, so nobody knows what is in there.
        let mut state = broken.into_inner();
        *state = None;
        STATE.clear_poison();
        state
    })
}

fn client<T>(work: impl FnOnce(&mut Client<System>) -> Result<T>) -> Result<T> {
    let mut state = state();
    let client = state.as_mut().and_then(|state| state.client.as_mut());
    work(client.ok_or(Problem::NoDatabase)?)
}

/// Opens the database in this folder, unless that is done already.
pub fn start(folder: &str) -> Result<()> {
    let mut state = state();
    if state.is_none() {
        let file = Path::new(folder).join("vaults.db");
        let client = match Store::open(&file) {
            Ok(store) => Some(Client::new(store, System)),
            Err(y3p_client::Error::NoDatabase) => None,
            Err(error) => return Err(error.into()),
        };
        *state = Some(State { file, client });
    }
    Ok(())
}

pub fn watch(watcher: Watcher) {
    watchers().push(watcher);
}

fn watchers() -> MutexGuard<'static, Vec<Watcher>> {
    WATCHERS
        .lock()
        .unwrap_or_else(std::sync::PoisonError::into_inner)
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
    match client(|client| {
        let ids = client.vaults()?;
        Ok(ids.into_iter().map(|id| (id, client.is_open(id))).collect())
    }) {
        Err(Problem::NoDatabase) if state().is_some() => Ok(Vec::new()),
        vaults => vaults,
    }
}

pub fn unlock(id: VaultId, password: &str) -> Result<()> {
    let closed = client(|client| Ok(client.closed(id)?))?;
    let opened = closed.open(&System, Typed::Password(password))?;
    client(|client| Ok(client.enter(opened)?))?;
    tell();
    Ok(())
}

/// Locks all of them.
pub fn lock() {
    if let Some(client) = state().as_mut().and_then(|state| state.client.as_mut()) {
        client.lock_all();
    }
    tell();
}

pub fn restore(backup: &[u8], kit: &Kit, password: &str, device_name: &str) -> Result<VaultId> {
    let id = read_header(backup)?.vault;
    // Before the slow part. What counts is the look when it is saved.
    if vaults()?.iter().any(|(known, _)| *known == id) {
        return Err(Problem::HasVault);
    }
    let credential = match kit {
        Kit::Normal(code) => Credential::Recovery(code),
        Kit::Strict(secret) => Credential::Password { password, secret },
    };
    let clock = ClockReport::default();
    match Vault::restore_backup(&mut System, backup, credential, device_name, clock)? {
        Restored::New(new) => keep(new.vault),
        Restored::ReadOnly(_) => Err(Problem::NeedsNewerVersion),
    }
}

fn keep(vault: Vault) -> Result<VaultId> {
    let id = {
        let mut state = state();
        let state = state.as_mut().ok_or(Problem::NoDatabase)?;
        let client = match &mut state.client {
            Some(client) => client,
            none => none.insert(Client::new(Store::create(&state.file)?, System)),
        };
        client.keep(vault)?
    };
    tell();
    Ok(id)
}

pub fn read<T>(
    id: VaultId,
    look: impl FnOnce(&Vault, &System) -> std::result::Result<T, y3p_core::Error>,
) -> Result<T> {
    client(|client| Ok(client.read(id, look)?))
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
