//! A second copy of each vault, in a database file of its own. It is written after each save, so it
//! is never ahead of the first one, unless that one lost something.

use std::fs;
use std::path::Path;

use rusqlite::{Connection, OptionalExtension, params};
use y3p_core::VaultId;
use y3p_core::crypto::SecretKey;

use crate::Error;
use crate::store::{FLAGS, LASTING, PATIENCE, beside, new_file};

const VERSION: i64 = 1;

pub(crate) struct Second(Connection);

/// What the second copy has of one vault: enough to take it from there, as a new device.
pub(crate) struct Copied {
    pub id: VaultId,
    pub secret: SecretKey,
    pub revision: i64,
    pub saved_at: i64,
    pub file: Vec<u8>,
}

impl Second {
    /// A damaged one is put aside, and a new one begins. Only for who could read the first one.
    pub fn open(path: &Path) -> Result<Self, Error> {
        let path = beside(path, ".copy");
        match Self::connect(&path) {
            Err(Error::DamagedDatabase) => {
                fs::rename(&path, beside(&path, ".damaged"))?;
                Self::connect(&path)
            }
            opened => opened,
        }
    }

    fn connect(path: &Path) -> Result<Self, Error> {
        drop(new_file().create(true).open(path)?);
        let mut connection = Connection::open_with_flags(path, FLAGS)?;
        connection.busy_timeout(PATIENCE)?;
        connection.execute_batch(LASTING)?;
        let start = connection.transaction()?;
        let version = start.query_row("PRAGMA user_version", [], |row| row.get::<_, i64>(0))?;
        if version > VERSION {
            return Err(Error::NewerDatabase);
        }
        start.execute_batch(
            "CREATE TABLE IF NOT EXISTS vault (
               id BLOB PRIMARY KEY NOT NULL,
               secret BLOB NOT NULL,
               revision INTEGER NOT NULL,
               saved_at INTEGER NOT NULL,
               file BLOB NOT NULL
             ) STRICT",
        )?;
        start.pragma_update(None, "user_version", VERSION)?;
        start.commit()?;
        Ok(Self(connection))
    }

    pub fn revisions(&self) -> Result<Vec<(VaultId, i64)>, Error> {
        let mut found = self
            .0
            .prepare("SELECT id, revision FROM vault ORDER BY rowid")?;
        let rows = found.query_map([], |row| Ok((VaultId(row.get(0)?), row.get(1)?)))?;
        Ok(rows.collect::<Result<_, _>>()?)
    }

    pub fn read(&self, id: VaultId) -> Result<Option<Copied>, Error> {
        let found = self
            .0
            .prepare("SELECT secret, revision, saved_at, file FROM vault WHERE id = ?")?
            .query_row([id.0], |row| {
                let secret = zeroize::Zeroizing::new(row.get::<_, [u8; 16]>(0)?);
                Ok((secret, row.get(1)?, row.get(2)?, row.get(3)?))
            })
            .optional()?;
        let Some((secret, revision, saved_at, file)) = found else {
            return Ok(None);
        };
        Ok(Some(Copied {
            id,
            secret: SecretKey::from_bytes(&*secret)?,
            revision,
            saved_at,
            file,
        }))
    }

    /// Nothing, if another process has written a later one.
    pub fn write(&self, copied: &Copied) -> Result<(), Error> {
        self.0.execute(
            "INSERT INTO vault (id, secret, revision, saved_at, file) VALUES (?, ?, ?, ?, ?)
             ON CONFLICT (id) DO UPDATE SET secret = excluded.secret, revision = excluded.revision,
             saved_at = excluded.saved_at, file = excluded.file
             WHERE excluded.revision > vault.revision",
            params![
                copied.id.0,
                copied.secret.as_bytes(),
                copied.revision,
                copied.saved_at,
                copied.file
            ],
        )?;
        Ok(())
    }
}
