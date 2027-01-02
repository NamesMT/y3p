//! A second copy of each vault, in a database file of its own, written after each save. The database
//! knows every state that it has saved (`sent`). If this file has another one, the database lost
//! something: then nothing is written over it until the user has chosen.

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
        let read = |row: &Row<'_>| {
            let secret = zeroize::Zeroizing::new(row.get::<_, [u8; 16]>(1)?);
            Ok((row.get(0)?, secret, row.get(2)?, row.get::<_, Vec<u8>>(3)?))
        };
        let found = connection.prepare(STATE)?.query_row([vault.0], read);
        let Some((digest, secret, saved_at, file)) = found.optional()? else {
            return Ok(None);
        };
        if fingerprint(&file) != digest {
            return Err(Error::DamagedDatabase);
        }
        Ok(Some(Self {
            vault,
            digest,
            secret: SecretKey::from_bytes(&*secret)?,
            saved_at,
            file,
        }))
    }
}

fn name(path: &Path) -> PathBuf {
    beside(path, ".copy")
}

impl Second {
    /// `path` is that of the database.
    pub fn open(path: &Path) -> Result<Self, Error> {
        let name = name(path);
        // `replace` was cut off between its last two steps.
        if !exists(&name)? && exists(&beside(&name, ".new"))? {
            move_file(&beside(&name, ".new"), &name)?;
        }
        Self::connect(&name)
    }

    fn connect(name: &Path) -> Result<Self, Error> {
        drop(new_file().create(true).open(name)?);
        let connection = Connection::open_with_flags(name, FLAGS)?;
        connection.busy_timeout(PATIENCE)?;
        connection.execute_batch(LASTING)?;
        let version = |connection: &Connection| {
            connection.query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0))
        };
        // Only the first time: a start writes nothing, also if the disk is full.
        if version(&connection)? == 0 {
            let start = Transaction::new_unchecked(&connection, TransactionBehavior::Immediate)?;
            start.execute_batch(
                "CREATE TABLE IF NOT EXISTS vault (
                   id BLOB PRIMARY KEY NOT NULL,
                   digest BLOB NOT NULL,
                   secret BLOB NOT NULL,
                   saved_at INTEGER NOT NULL,
                   file BLOB NOT NULL
                 ) STRICT",
            )?;
            start.pragma_update(None, "user_version", VERSION)?;
            start.commit()?;
        }
        if version(&connection)? > VERSION {
            return Err(Error::NewerDatabase);
        }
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

    /// Nobody else writes here until this ends. So what is read from the database after it began is
    /// never older than what is here.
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

    /// Puts a damaged second copy aside, and makes a new one with `states`.
    pub fn replace(path: &Path, states: &[State]) -> Result<Self, Error> {
        let name = name(path);
        let new = beside(&name, ".new");
        for name in [&new, &beside(&new, "-journal")] {
            remove(name)?;
        }
        let made = Self::connect(&new)?;
        let start = made.change()?;
        for state in states {
            Self::write(&start, state)?;
        }
        start.commit()?;
        drop(made);
        let aside = free_name(&name)?;
        // First: SQLite would put the changes in it into the new file.
        move_file(&beside(&name, "-journal"), &beside(&aside, "-journal"))?;
        move_file(&name, &aside)?;
        move_file(&new, &name)?;
        Self::connect(&name)
    }
}
