//! The database.

use std::ffi::OsString;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::Duration;

use rusqlite::{
    Connection, ErrorCode, OpenFlags, OptionalExtension, Row, Transaction, TransactionBehavior,
    params,
};
use y3p_core::crypto::SecretKey;
use y3p_core::{DeviceId, FinishedUpload, Saved, SavedState, UploadMark, VaultId};

use crate::Error;
use crate::client::DraftId;

/// "y3p" and 1, in `application_id`.
const OURS: i64 = 0x7933_7001;
const VERSION: i64 = 1;

/// How long a change waits for another process that writes.
const PATIENCE: Duration = Duration::from_secs(5);

/// Never makes a file.
const FLAGS: OpenFlags = OpenFlags::SQLITE_OPEN_READ_WRITE.union(OpenFlags::SQLITE_OPEN_NO_MUTEX);

/// What was saved is still there after the power was cut. Apple needs the two with `fullfsync`.
const LASTING: &str =
    "PRAGMA synchronous = FULL; PRAGMA fullfsync = ON; PRAGMA checkpoint_fullfsync = ON;";

/// The vaults of this device, in one database.
pub struct Store {
    pub(crate) connection: Connection,
}

/// What is saved of one vault.
pub(crate) struct Kept {
    pub device: DeviceId,
    pub secret: SecretKey,
    pub revision: i64,
    pub saved: Saved,
}

pub(crate) type SealedDraft = (DraftId, DeviceId, Vec<u8>);

impl Store {
    /// Makes a new database, for the first start. It is complete or not there at all, also if the
    /// device stops meanwhile.
    ///
    /// # Errors
    ///
    /// `HasDatabase` if there is one, or what is left of one, whatever is in it. After
    /// `LostDatabase` it makes one all the same: the user has been told.
    pub fn create(path: &Path) -> Result<Self, Error> {
        // Of two processes, the second one would put its empty database in place of the first one.
        let lock = new_file().create(true).open(beside(path, ".lock"))?;
        lock.lock()?;
        if fs::exists(path)? {
            return Err(Error::HasDatabase);
        }
        let new = beside(path, ".new");
        // One that is complete may have been in use already: the power was cut before the disk had
        // its name.
        let is_complete = fs::exists(&new)?
            && match connect(&new) {
                Ok(_) => true,
                Err(Error::DamagedDatabase) => false,
                Err(error) => return Err(error),
            };
        if !is_complete {
            // The last changes can be in there, and SQLite would put them into a new database.
            if fs::exists(beside(path, "-wal"))? {
                return Err(Error::HasDatabase);
            }
            for name in [&new, &beside(&new, "-journal")] {
                match fs::remove_file(name) {
                    Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                        return Err(error.into());
                    }
                    _ => {}
                }
            }
            new_file().create_new(true).open(&new)?;
            let mut connection = Connection::open_with_flags(&new, FLAGS)?;
            connection.execute_batch(LASTING)?;
            let start = connection.transaction()?;
            start.execute_batch(include_str!("schema.sql"))?;
            start.pragma_update(None, "application_id", OURS)?;
            start.pragma_update(None, "user_version", VERSION)?;
            start.commit()?;
        }
        fs::rename(&new, path)?;
        #[cfg(unix)]
        if let Some(folder) = path.parent() {
            let is_here = folder.as_os_str().is_empty();
            let folder = if is_here { Path::new(".") } else { folder };
            fs::File::open(folder)?.sync_all()?;
        }
        mark_made(&lock)?;
        drop(lock);
        Self::open(path)
    }

    /// Opens the database. A missing or damaged one never becomes an empty one: that would look as
    /// if the user had no vaults.
    ///
    /// # Errors
    ///
    /// `NoDatabase`, `LostDatabase`, `DamagedDatabase` or `NewerDatabase`.
    pub fn open(path: &Path) -> Result<Self, Error> {
        if !fs::exists(path)? {
            let had_one = fs::metadata(beside(path, ".lock")).is_ok_and(|lock| lock.len() > 0);
            return Err(if had_one {
                Error::LostDatabase
            } else {
                Error::NoDatabase
            });
        }
        let connection = connect(path)?;
        connection.execute_batch(LASTING)?;
        connection.execute_batch(
            "PRAGMA journal_mode = WAL; PRAGMA foreign_keys = ON; PRAGMA temp_store = MEMORY;",
        )?;
        let lock = new_file().create(true).open(beside(path, ".lock"))?;
        if lock.metadata()?.len() == 0 {
            lock.lock()?;
            mark_made(&lock)?;
        }
        Ok(Self { connection })
    }

    /// The ids of the saved vaults.
    pub(crate) fn vaults(&self) -> Result<Vec<VaultId>, Error> {
        let mut found = self
            .connection
            .prepare("SELECT id FROM vault ORDER BY rowid")?;
        let ids = found.query_map([], |row| row.get(0).map(VaultId))?;
        Ok(ids.collect::<Result<_, _>>()?)
    }

    /// Begins a change. Until it ends, nobody else can begin one, so what it reads stays true.
    pub(crate) fn change(&mut self) -> Result<Change<'_>, Error> {
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        Ok(Change(transaction))
    }

    pub(crate) fn revision(&self, vault: VaultId) -> Result<i64, Error> {
        self.connection
            .prepare("SELECT revision FROM vault WHERE id = ?")?
            .query_row([vault.0], |row| row.get(0))
            .optional()?
            .ok_or(Error::NoVault)
    }

    pub(crate) fn read(&self, vault: VaultId) -> Result<Kept, Error> {
        read(&self.connection, vault)
    }

    /// Each with the device id for which it was sealed.
    pub(crate) fn drafts(&self, vault: VaultId) -> Result<Vec<SealedDraft>, Error> {
        let mut found = self
            .connection
            .prepare("SELECT id, device, sealed FROM draft WHERE vault = ? ORDER BY rowid")?;
        let drafts = found.query_map([vault.0], |row| {
            Ok((DraftId(row.get(0)?), DeviceId(row.get(1)?), row.get(2)?))
        })?;
        Ok(drafts.collect::<Result<_, _>>()?)
    }
}

/// One transaction. Nothing of it is kept without [`Change::commit`].
pub(crate) struct Change<'a>(Transaction<'a>);

impl Change<'_> {
    pub fn has(&self, vault: VaultId) -> Result<bool, Error> {
        let mut found = self.0.prepare("SELECT 1 FROM vault WHERE id = ?")?;
        Ok(found.exists([vault.0])?)
    }

    pub fn read(&self, vault: VaultId) -> Result<Kept, Error> {
        read(&self.0, vault)
    }

    pub fn add(
        &self,
        vault: VaultId,
        device: DeviceId,
        secret: &SecretKey,
        saved: &Saved,
    ) -> Result<i64, Error> {
        self.0.execute(
            "INSERT INTO vault (id, device, secret, revision, file, mark_file, mark, removed)
             VALUES (?, ?, ?, 0, x'', x'', 0, 0)",
            params![vault.0, device.0, secret.as_bytes()],
        )?;
        self.save(vault, saved)
    }

    /// Gives the new revision.
    pub fn save(&self, vault: VaultId, saved: &Saved) -> Result<i64, Error> {
        let Saved { file, state } = saved;
        let mark = match state.mark {
            UploadMark::None => 0,
            UploadMark::Started => 1,
            UploadMark::Finished => 2,
        };
        let finished = state.last_finished.as_ref();
        let revision = self.0.query_row(
            "UPDATE vault SET revision = revision + 1, file = ?, mark_file = ?, mark = ?,
             removed = ?, finished_digest = ?, finished_at = ?, finished_repeats = ? WHERE id = ?
             RETURNING revision",
            params![
                file,
                state.file,
                mark,
                state.removed,
                finished.map(|upload| upload.content_digest),
                finished.map(|upload| upload.at_ms.cast_signed()),
                finished.map(|upload| upload.repeats),
                vault.0
            ],
            |row| row.get(0),
        );
        revision.optional()?.ok_or(Error::NoVault)
    }

    pub fn add_draft(
        &self,
        vault: VaultId,
        draft: DraftId,
        device: DeviceId,
        sealed: &[u8],
    ) -> Result<(), Error> {
        self.0.execute(
            "INSERT INTO draft (vault, id, device, sealed) VALUES (?, ?, ?, ?)",
            params![vault.0, draft.0, device.0, sealed],
        )?;
        Ok(())
    }

    /// `NoDraft` if it is not there any more.
    pub fn save_draft(
        &self,
        vault: VaultId,
        draft: DraftId,
        device: DeviceId,
        sealed: &[u8],
    ) -> Result<(), Error> {
        let saved = self.0.execute(
            "UPDATE draft SET device = ?, sealed = ? WHERE vault = ? AND id = ?",
            params![device.0, sealed, vault.0, draft.0],
        )?;
        if saved == 1 {
            Ok(())
        } else {
            Err(Error::NoDraft)
        }
    }

    /// `NoDraft` if it is not there any more.
    pub fn drop_draft(&self, vault: VaultId, draft: DraftId) -> Result<(), Error> {
        let dropped = self.0.execute(
            "DELETE FROM draft WHERE vault = ? AND id = ?",
            params![vault.0, draft.0],
        )?;
        if dropped == 1 {
            Ok(())
        } else {
            Err(Error::NoDraft)
        }
    }

    /// `MaybeSaved` if the disk failed at the end: after the next start it can be there.
    pub fn commit(self) -> Result<(), Error> {
        self.0.commit().map_err(|error| {
            if error.sqlite_error_code() == Some(ErrorCode::SystemIoFailure) {
                Error::MaybeSaved
            } else {
                error.into()
            }
        })
    }
}

fn read(connection: &Connection, vault: VaultId) -> Result<Kept, Error> {
    connection
        .prepare(
            "SELECT device, secret, revision, file, mark_file, mark, removed, finished_digest,
             finished_at, finished_repeats FROM vault WHERE id = ?",
        )?
        .query_row([vault.0], |row| Ok(kept(row)))
        .optional()?
        .ok_or(Error::NoVault)?
}

fn kept(row: &Row<'_>) -> Result<Kept, Error> {
    let secret = zeroize::Zeroizing::new(row.get::<_, [u8; 16]>(1)?);
    let mark = match row.get(5)? {
        0 => UploadMark::None,
        1 => UploadMark::Started,
        2 => UploadMark::Finished,
        _ => return Err(Error::DamagedDatabase),
    };
    let last_finished = match row.get(7)? {
        Some(content_digest) => Some(FinishedUpload {
            content_digest,
            at_ms: row.get::<_, i64>(8)?.cast_unsigned(),
            repeats: row.get(9)?,
        }),
        None => None,
    };
    Ok(Kept {
        device: DeviceId(row.get(0)?),
        secret: SecretKey::from_bytes(&*secret)?,
        revision: row.get(2)?,
        saved: Saved {
            file: row.get(3)?,
            state: SavedState {
                file: row.get(4)?,
                mark,
                removed: row.get(6)?,
                last_finished,
            },
        },
    })
}

/// Opens a complete database of ours, and changes nothing in it.
fn connect(path: &Path) -> Result<Connection, Error> {
    let connection = Connection::open_with_flags(path, FLAGS)?;
    connection.busy_timeout(PATIENCE)?;
    let number = |name| connection.query_row(name, [], |row| row.get::<_, i64>(0));
    if number("PRAGMA application_id")? != OURS {
        return Err(Error::DamagedDatabase);
    }
    if number("PRAGMA user_version")? > VERSION {
        return Err(Error::NewerDatabase);
    }
    Ok(connection)
}

/// From now on, a missing database is a loss and not a first start. Only for who holds the lock:
/// Windows refuses everybody else.
fn mark_made(mut lock: &fs::File) -> Result<(), Error> {
    lock.write_all(b"made")?;
    Ok(lock.sync_all()?)
}

/// Only this user can read it.
fn new_file() -> fs::OpenOptions {
    let mut options = fs::OpenOptions::new();
    options.write(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options
}

fn beside(path: &Path, end: &str) -> PathBuf {
    let mut name = OsString::from(path);
    name.push(end);
    name.into()
}
