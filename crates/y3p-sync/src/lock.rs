//! What only one process or thread may do at a time. The locks are files beside the database, one
//! for each vault, and end with the process.

use std::fs::{File, OpenOptions, TryLockError};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use y3p_core::VaultId;

use crate::http::{Result, Stop};
use crate::names::vault_name;

/// Somebody else can be sending a file.
const PATIENCE: Duration = Duration::from_secs(150);
const PAUSE: Duration = Duration::from_millis(25);

#[derive(Clone, Copy)]
pub(crate) enum What {
    /// Rounds, uploads and changes of the storage share it.
    Upload,
    /// While the user is asked which entries stay, no other round of the vault may end:
    /// `spec/merging.md`, section 8. With one more entry here, the same removals could be few enough to
    /// need no question. Whoever asks has this first, then the other.
    Question,
}

/// Until it is dropped.
pub(crate) struct Lock(#[allow(dead_code)] File);

fn name(database: &Path, vault: VaultId, what: What) -> PathBuf {
    let end = match what {
        What::Upload => "lock",
        What::Question => "question.lock",
    };
    let mut name = database.as_os_str().to_owned();
    name.push(format!(".sync-{}.{end}", vault_name(vault)));
    name.into()
}

/// `None` if somebody else has it.
pub(crate) fn try_lock(database: &Path, vault: VaultId, what: What) -> Result<Option<Lock>> {
    let mut options = OpenOptions::new();
    options.write(true).create(true).truncate(false);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    let file = options.open(name(database, vault, what));
    let file = file.map_err(y3p_client::Error::from)?;
    match file.try_lock() {
        Ok(()) => Ok(Some(Lock(file))),
        Err(TryLockError::WouldBlock) => Ok(None),
        Err(TryLockError::Error(error)) => Err(y3p_client::Error::from(error).into()),
    }
}

/// `Busy` of the client after a long time.
pub(crate) fn wait(database: &Path, vault: VaultId, what: What, stop: &Stop) -> Result<Lock> {
    let mut waited = Duration::ZERO;
    loop {
        stop.check()?;
        if let Some(lock) = try_lock(database, vault, what)? {
            return Ok(lock);
        }
        if waited >= PATIENCE {
            return Err(y3p_client::Error::Busy.into());
        }
        thread::sleep(PAUSE);
        waited = waited.saturating_add(PAUSE);
    }
}
