//! A second copy of each vault, in a database file of its own, written after each save. The database
//! knows every state that it has saved (`sent`). If this file has another one, the database lost
//! something: then nothing is written over it until the user has chosen.

use std::fs;
use std::path::{Path, PathBuf};

use rusqlite::{Connection, OptionalExtension, Row, Transaction, TransactionBehavior, params};
use y3p_core::crypto::SecretKey;
use y3p_core::{VaultId, fingerprint};

use crate::Error;
use crate::store::{
    FLAGS, LASTING, PATIENCE, beside, exists, free_name, move_file, new_file, remove,
};

const VERSION: i64 = 1;

pub(crate) struct Second(Connection);

/// One saved state of a vault, as the database or the second copy has it.
pub(crate) struct State {
    pub vault: VaultId,
    pub digest: [u8; 32],
    pub secret: SecretKey,
    pub saved_at: i64,
    pub file: Vec<u8>,
}

/// For `State::read`, from either file.
pub(crate) const STATE: &str = "SELECT digest, secret, saved_at, file FROM vault WHERE id = ?";

impl State {
    /// `DamagedDatabase` if the file is not what was written.
    pub fn read(connection: &Connection, vault: VaultId) -> Result<Option<Self>, Error> {
        let found = connection.prepare(STATE)?.query_row([vault.0], read);
        found.optional()?.map(|read| read.check(vault)).transpose()
    }
}

/// A state as it is in a file, not checked yet.
struct Read {
    digest: [u8; 32],
    secret: zeroize::Zeroizing<[u8; 16]>,
    saved_at: i64,
    file: Vec<u8>,
}

fn read(row: &Row<'_>) -> rusqlite::Result<Read> {
    Ok(Read {
        digest: row.get(0)?,
        secret: zeroize::Zeroizing::new(row.get(1)?),
        saved_at: row.get(2)?,
        file: row.get(3)?,
    })
}

impl Read {
    fn check(self, vault: VaultId) -> Result<State, Error> {
        if fingerprint(&self.file) != self.digest {
            return Err(Error::DamagedDatabase);
        }
        Ok(State {
            vault,
            digest: self.digest,
            secret: SecretKey::from_bytes(&*self.secret)?,
            saved_at: self.saved_at,
            file: self.file,
        })
    }
}

fn name(path: &Path) -> PathBuf {
    beside(path, ".copy")
}

/// Whoever opens, writes or replaces the second copy has this. Otherwise one process could write into a
/// file that another one has just put aside. Who has it never begins a change of the database: whoever
/// changes that can be waiting for this.
pub(crate) struct Alone(#[allow(dead_code)] fs::File);

impl Alone {
    pub fn wait(path: &Path) -> Result<Self, Error> {
        let lock = new_file().create(true).open(beside(&name(path), ".lock"))?;
        lock.lock()?;
        Ok(Self(lock))
    }
}

impl Second {
    /// `path` is that of the database. Makes a new one if there is none.
    pub fn open(path: &Path, _alone: &Alone) -> Result<Self, Error> {
        let name = name(path);
        if !exists(&name)? {
            let new = beside(&name, ".new");
            // `replace` was cut off between its last two steps, or this one was.
            if !exists(&new)? || version(&connect(&new)?)? == 0 {
                drop(Self::make(&new)?);
            }
            move_file(&new, &name)?;
        }
        let connection = connect(&name)?;
        match version(&connection)? {
            VERSION => Ok(Self(connection)),
            // It was cut off, or is none of ours: an empty one would say that nothing is lost.
            ..VERSION => Err(Error::DamagedDatabase),
            _ => Err(Error::NewerDatabase),
        }
    }

    fn make(new: &Path) -> Result<Self, Error> {
        for name in [new, &beside(new, "-journal")] {
            remove(name)?;
        }
        drop(new_file().create_new(true).open(new)?);
        let connection = connect(new)?;
        let start = Transaction::new_unchecked(&connection, TransactionBehavior::Immediate)?;
        // `other`: what a damaged database still had, if that was not the same as in `vault`.
        start.execute_batch(
            "CREATE TABLE vault (
               id BLOB PRIMARY KEY NOT NULL,
               digest BLOB NOT NULL,
               secret BLOB NOT NULL,
               saved_at INTEGER NOT NULL,
               file BLOB NOT NULL
             ) STRICT;
             CREATE TABLE other (
               vault BLOB NOT NULL,
               digest BLOB NOT NULL,
               secret BLOB NOT NULL,
               saved_at INTEGER NOT NULL,
               file BLOB NOT NULL,
               PRIMARY KEY (vault, digest)
             ) STRICT;",
        )?;
        start.pragma_update(None, "user_version", VERSION)?;
        start.commit()?;
        Ok(Self(connection))
    }

    pub fn vaults(&self) -> Result<Vec<VaultId>, Error> {
        let mut found = self.0.prepare("SELECT id FROM vault ORDER BY rowid")?;
        let ids = found.query_map([], |row| row.get(0).map(VaultId))?;
        Ok(ids.collect::<Result<_, _>>()?)
    }

    pub fn read(&self, vault: VaultId) -> Result<Option<State>, Error> {
        State::read(&self.0, vault)
    }

    /// The fingerprint of the state that it has.
    pub fn digest(&self, vault: VaultId) -> Result<Option<[u8; 32]>, Error> {
        let mut found = self.0.prepare("SELECT digest FROM vault WHERE id = ?")?;
        Ok(found.query_row([vault.0], |row| row.get(0)).optional()?)
    }

    /// All of it, or nothing.
    pub fn change(&self) -> Result<Transaction<'_>, Error> {
        Ok(Transaction::new_unchecked(
            &self.0,
            TransactionBehavior::Immediate,
        )?)
    }

    pub fn write(connection: &Connection, state: &State) -> Result<(), Error> {
        connection.execute(
            "INSERT OR REPLACE INTO vault (id, digest, secret, saved_at, file)
             VALUES (?, ?, ?, ?, ?)",
            params![
                state.vault.0,
                state.digest,
                state.secret.as_bytes(),
                state.saved_at,
                state.file
            ],
        )?;
        Ok(())
    }

    /// What damaged databases still had of a vault, from the oldest to the newest. Until the user has chosen.
    pub fn others(&self, vault: VaultId) -> Result<Vec<State>, Error> {
        let mut found = self.0.prepare(
            "SELECT digest, secret, saved_at, file FROM other WHERE vault = ? ORDER BY saved_at",
        )?;
        let found = found.query_map([vault.0], read)?;
        found.map(|read| read?.check(vault)).collect()
    }

    pub fn write_other(connection: &Connection, state: &State) -> Result<(), Error> {
        connection.execute(
            "INSERT OR REPLACE INTO other (vault, digest, secret, saved_at, file)
             VALUES (?, ?, ?, ?, ?)",
            params![
                state.vault.0,
                state.digest,
                state.secret.as_bytes(),
                state.saved_at,
                state.file
            ],
        )?;
        Ok(())
    }

    /// The user has chosen, and the database has all of them.
    pub fn drop_others(connection: &Connection, vault: VaultId) -> Result<(), Error> {
        connection.execute("DELETE FROM other WHERE vault = ?", [vault.0])?;
        Ok(())
    }

    /// The user wants nothing of this vault any more.
    pub fn drop_vault(connection: &Connection, vault: VaultId) -> Result<(), Error> {
        connection.execute("DELETE FROM vault WHERE id = ?", [vault.0])?;
        Self::drop_others(connection, vault)
    }

    /// Puts a damaged second copy aside, and makes a new one with `states` and `others`.
    pub fn replace(
        path: &Path,
        alone: &Alone,
        states: &[State],
        others: &[State],
    ) -> Result<(), Error> {
        let name = name(path);
        let new = beside(&name, ".new");
        let made = Self::make(&new)?;
        let start = made.change()?;
        for state in states {
            Self::write(&start, state)?;
        }
        for state in others {
            Self::write_other(&start, state)?;
        }
        start.commit()?;
        drop(made);
        let aside = free_name(&name)?;
        // First: SQLite would put the changes in it into the new file.
        move_file(&beside(&name, "-journal"), &beside(&aside, "-journal"))?;
        move_file(&name, &aside)?;
        move_file(&new, &name)?;
        Self::open(path, alone).map(drop)
    }
}

fn connect(name: &Path) -> Result<Connection, Error> {
    let connection = Connection::open_with_flags(name, FLAGS)?;
    connection.busy_timeout(PATIENCE)?;
    connection.execute_batch(LASTING)?;
    Ok(connection)
}

/// 0 if it was never finished.
fn version(connection: &Connection) -> Result<i64, Error> {
    Ok(connection.query_row("PRAGMA user_version", [], |row| row.get(0))?)
}
