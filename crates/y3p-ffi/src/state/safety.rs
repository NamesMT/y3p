//! What is beside the open vaults: earlier copies, backups that are only read, two states of one vault, and
//! files that are damaged.

use std::path::PathBuf;

use y3p_client::{
    Comparison, CopyId, Damage, DamagedFile, EarlierCopy, Picked, Store, Typed, Whose,
    damaged_files as damaged, drop_damaged_file,
};
use y3p_core::{Vault, VaultId, read_header};

use super::{
    BothStates, Client, Problem, Result, State, System, before_keeping, keep, look_at_time, tell,
    touch, try_typed, watch_time, with_client, with_state,
};

pub fn vault_of(backup: &[u8]) -> Result<VaultId> {
    Ok(read_header(backup)?.vault)
}

/// What is here of the vault of this backup.
pub fn whose(backup: &[u8]) -> Result<(VaultId, Whose)> {
    let id = vault_of(backup)?;
    with_state(|state| {
        let state = state.as_ref().ok_or(Problem::NoDatabase)?;
        match &state.client {
            Ok(client) => Ok((id, client.whose(id)?)),
            Err(Problem::NoDatabase) => Ok((id, Whose::New)),
            Err(problem) => Err(*problem),
        }
    })
}

/// A backup that is open only to be read, unless something was locked since `locks`.
pub(super) fn read_only(vault: Vault, locks: u64) -> Result<()> {
    with_state(|state| {
        let state = state.as_mut().ok_or(Problem::NoDatabase)?;
        if state.locks != locks {
            return Err(Problem::NotOpen);
        }
        touch();
        state.reading = Some(vault);
        Ok(())
    })?;
    watch_time(look_at_time);
    tell();
    Ok(())
}

/// The backup that is being read.
pub fn reading<T>(look: impl FnOnce(&Vault) -> T) -> Result<Option<T>> {
    with_state(|state| Ok({ state.as_ref() }.and_then(|state| state.reading.as_ref().map(look))))
}

pub fn close_reading() {
    let _ = with_state(|state| {
        if let Some(state) = state {
            state.reading = None;
        }
        Ok(())
    });
    tell();
}

pub fn copies(id: VaultId) -> Result<Vec<EarlierCopy>> {
    with_client(|client| Ok(client.copies(id)?))
}

pub fn drop_copy(id: VaultId, copy: CopyId) -> Result<()> {
    with_client(|client| Ok(client.drop_copy(id, copy)?))?;
    tell();
    Ok(())
}

/// What an open vault is compared with
pub enum Source<'a> {
    Copy(CopyId),
    Backup(&'a [u8]),
}

/// `password`: the user gives it after `Locked`, which takes about a second.
pub fn compare(id: VaultId, source: &Source<'_>, password: Option<&str>) -> Result<()> {
    let lock = match password {
        Some(password) => {
            let typed = Typed::Password(password);
            let asked = with_client(|client| Ok(client.ask(id)?))?;
            let approval = try_typed(id, &typed, || Ok(asked.approve(typed)?))?;
            Some(approval.into_lock())
        }
        None => None,
    };
    with_state(|state| {
        let state = state.as_mut().ok_or(Problem::NoDatabase)?;
        state.compared = None;
        let client = state.client.as_mut().map_err(|problem| *problem)?;
        let compared = match source {
            Source::Copy(copy) => {
                let file = client.copy(id, *copy)?;
                client.compare(id, &file, Some(*copy), lock)
            }
            Source::Backup(file) => client.compare(id, file, None, lock),
        };
        state.compared = Some(compared?);
        Ok(())
    })
}

/// `NotOpen` after a lock.
pub fn with_compared<T>(
    work: impl FnOnce(&mut Client<System>, &Comparison) -> Result<T>,
) -> Result<T> {
    with_state(|state| {
        let state = state.as_mut().ok_or(Problem::NoDatabase)?;
        let client = state.client.as_mut().map_err(|problem| *problem)?;
        let compared = state.compared.as_ref().ok_or(Problem::NotOpen)?;
        if client.is_open(compared.vault()) {
            work(client, compared)
        } else {
            Err(Problem::NotOpen)
        }
    })
}

/// Gives how long earlier copies still have a secret without the extra lock.
pub fn bring_back(picked: &[Picked]) -> Result<usize> {
    let mut vault_id = None;
    let unsealed = with_compared(|client, compared| {
        vault_id = Some(compared.vault());
        Ok(client.bring_back(compared, picked)?)
    });
    if unsealed.is_ok()
        && let Some(id) = vault_id
    {
        crate::sync::on_vault_edited(id);
    }
    // Also after an error: it can be saved all the same.
    tell();
    unsealed
}

pub fn close_comparison() {
    let _ = with_state(|state| {
        if let Some(state) = state {
            state.compared = None;
        }
        Ok(())
    });
}

/// Opens both states of a vault with what opens one of them. Takes a second or two.
pub fn open_both(id: VaultId, typed: Typed<'_>) -> Result<()> {
    let locks = before_keeping(Some(id))?;
    let found = with_client(|client| {
        let mut all = client.unsettled()?.into_iter();
        all.find(|found| found.vault == id).ok_or(Problem::NoVault)
    })?;
    // There can be no row that counts the tries.
    let both = match super::wait(id) {
        Err(Problem::NoVault) => found.open(&mut System, typed)?,
        _ => try_typed(id, &typed, || Ok(found.open(&mut System, typed)?))?,
    };
    with_state(|state| {
        let state = state.as_mut().ok_or(Problem::NoDatabase)?;
        if state.locks != locks {
            return Err(Problem::NotOpen);
        }
        touch();
        state.both = Some((id, both));
        Ok(())
    })?;
    watch_time(look_at_time);
    tell();
    Ok(())
}

pub fn with_both<T>(id: VaultId, look: impl FnOnce(&BothStates) -> T) -> Result<Option<T>> {
    with_state(|state| {
        let both = state.as_ref().and_then(|state| state.both.as_ref());
        Ok(both.filter(|(of, _)| *of == id).map(|(_, both)| look(both)))
    })
}

/// Goes on with one of them, and leaves the vault open. The other one becomes an earlier copy.
pub fn take_state(id: VaultId, takes_copy: bool) -> Result<()> {
    let (locks, new) = with_state(|state| {
        let state = state.as_mut().ok_or(Problem::NoDatabase)?;
        let both = state.both.take_if(|(of, _)| *of == id);
        let (_, BothStates { here, copy }) = both.ok_or(Problem::NotOpen)?;
        let taken = if takes_copy { copy } else { here };
        Ok((state.locks, taken.ok_or(Problem::Damaged)?.new))
    })?;
    let kept = keep(|client| client.keep_restored(new), locks, false, None);
    if kept.is_ok() {
        crate::sync::on_vault_opened(id);
    }
    tell();
    kept
}

fn file_of(state: &Option<State>) -> Result<PathBuf> {
    let state = state.as_ref().ok_or(Problem::NoDatabase)?;
    Ok(state.file.clone())
}

/// What is left of each vault, after `DamagedDatabase` or `LostDatabase`.
pub fn damage() -> Result<Damage> {
    let file = with_state(|state| file_of(state))?;
    Ok(Store::damage(&file)?)
}

/// Puts the damaged database aside and makes a new one. The user has read what is lost.
pub fn replace_database() -> Result<()> {
    with_state(|state| {
        let file = file_of(state)?;
        let state = state.as_mut().ok_or(Problem::NoDatabase)?;
        match &state.client {
            Err(Problem::DamagedDatabase | Problem::LostDatabase) => {}
            Err(error) => return Err(*error),
            Ok(_) => return Err(Problem::HasDatabase),
        }
        Store::set_aside(&file)?;
        let mut client = Client::new(Store::create(&file)?, System);
        client.save_settings(&state.settings.write())?;
        state.client = Ok(client);
        Ok(())
    })?;
    tell();
    Ok(())
}

pub fn damaged_files() -> Result<Vec<DamagedFile>> {
    let file = with_state(|state| file_of(state))?;
    Ok(damaged(&file)?)
}

pub fn delete_damaged_file(is_copy: bool, number: u32) -> Result<()> {
    let file = with_state(|state| file_of(state))?;
    drop_damaged_file(&file, is_copy, number)?;
    tell();
    Ok(())
}

/// The user types the new password or kit, so that the old one opens nothing any more. Takes about a second.
pub fn confirm_access(id: VaultId, typed: Typed<'_>) -> Result<()> {
    let asked = with_client(|client| Ok(client.ask(id)?))?;
    let shown = try_typed(id, &typed, || Ok(asked.show(typed)?))?;
    with_client(|client| Ok(client.confirm_access(id, &shown)?))?;
    tell();
    Ok(())
}
