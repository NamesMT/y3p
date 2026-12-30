//! A whole copy of the database, and the way back.

use std::fs::{File, hard_link, remove_file, rename};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use rusqlite::backup::{Backup, StepResult};
use rusqlite::config::DbConfig;
use rusqlite::{Connection, OpenFlags, Row, params};

use super::{DAY, PATIENCE, Store, VERSION};
use crate::data::{is_database, make};
use crate::values::{Hash, encode};
use crate::{Env, Error};

/// What is in the database, in a few words.
const CONTENTS: &str =
    "SELECT format('%d people, %d vaults and %d files (%,d KiB), the newest of %s UTC',
         (SELECT count(*) FROM people), (SELECT count(*) FROM vaults), count(*),
         (coalesce(sum(size), 0) + 1023) / 1024,
         coalesce(strftime('%Y-%m-%d %H:%M', max(time) / 1000, 'unixepoch'), 'no time,'))
     FROM files";

/// Ends all access that the database that is replaced does not give: `live` has what it gives. The
/// same token must be for the same device of the same vault.
const END: &str = "
    UPDATE devices SET state = 1 WHERE state = 0 AND NOT EXISTS (
        SELECT 1 FROM tokens JOIN live USING (hash) WHERE tokens.device = devices.id
        AND live.vault = devices.vault AND live.device = devices.device);
    UPDATE tokens SET device = NULL WHERE device NOT IN (SELECT id FROM devices WHERE state = 0);
    UPDATE codes SET state = 2 WHERE state = 0;
    UPDATE vaults SET cursor = randomblob(16);";

/// Takes over what else the database that is replaced knows: every token that was ever used, the
/// ids that are used up, and which vaults count apart. That and the lost link to a maker are only
/// for a vault that was not deleted and made again since: then both have one of its devices.
const TAKE_OVER: &str = "
    UPDATE devices SET stored = 1 WHERE state = 0 AND id IN (
        SELECT tokens.device FROM tokens JOIN live USING (hash) WHERE live.stored = 1);
    INSERT OR IGNORE INTO tokens (hash) SELECT hash FROM now.tokens;
    UPDATE vaults SET apart = other.apart, made_by = iif(other.made_by IS NULL, NULL, vaults.made_by)
        FROM now.vaults AS other WHERE other.id = vaults.id AND EXISTS (
            SELECT 1 FROM main.devices AS here JOIN now.devices AS there USING (id, vault, device, added)
            WHERE here.vault = other.id);
    UPDATE devices SET state = 2 WHERE state = 1 AND (vault, device) IN (
        SELECT vault, device FROM now.devices WHERE state = 2);
    INSERT INTO devices (vault, device, state, added, seen, stored)
        SELECT vault, device, state, added, seen, stored FROM now.devices AS gone
        WHERE state IN (1, 2) AND vault IN (SELECT id FROM main.vaults)
        AND NOT EXISTS (SELECT 1 FROM main.devices AS here
            WHERE here.vault = gone.vault AND here.device = gone.device AND here.state <> 3);";

/// Stands under the name of the database while old logs beside it are taken away. No command
/// takes it for a database.
const CUT_OFF: &[u8] = b"A restore of y3p-server was cut off. Run it again.\n";

impl Store {
    /// Writes a copy to a new file, also while the server works. Gives what is in it.
    pub(crate) fn backup(&self, file: &Path) -> Result<String, String> {
        let exists = |file: &Path| format!("{} exists already", file.display());
        // SQLite would take it for its own.
        let name = file.file_name().and_then(|name| name.to_str());
        if name.is_some_and(|name| name.starts_with("y3p.sqlite-")) {
            return Err("this name belongs to the database: take another one".to_owned());
        }
        if file.symlink_metadata().is_ok() {
            return Err(exists(file));
        }
        // It gets its name only when it is whole.
        let part = with_end(file, ".part");
        make(&part).map_err(|error| match error.kind() {
            io::ErrorKind::AlreadyExists => format!(
                "{}: another backup writes it, or was cut off: then delete it",
                exists(&part)
            ),
            kind => format!("cannot write {}: {kind}", part.display()),
        })?;
        let result = copy(&self.connection, &part)
            .and_then(|copy| {
                if is_sound(&copy) && files_are_whole(&copy)? {
                    contents(&copy)
                } else {
                    crate::log::problem("the database is damaged");
                    Err(Error::Unavailable)
                }
            })
            .map_err(|_| "no backup was made".to_owned())
            .and_then(|contents| {
                // Unlike a rename, a second name never replaces a file.
                hard_link(&part, file).map_err(|error| match error.kind() {
                    io::ErrorKind::AlreadyExists => exists(file),
                    kind => format!(
                        "cannot give the backup its name: {kind}. Not every disk can do this: \
                         write it to the folder of the data, and copy it from there"
                    ),
                })?;
                let _ = remove_file(&part);
                save_names(file)
                    .map_err(|error| format!("cannot save the backup: {}", error.kind()))?;
                Ok(contents)
            });
        if result.is_err() {
            let _ = remove_file(&part);
        }
        result
    }
}

/// A checked backup that waits to become the database.
pub struct Restore {
    database: PathBuf,
    new: PathBuf,
    replaces: bool,
    /// Whether the database that it replaces can be read.
    readable: bool,
    /// What the owner should know before.
    pub(crate) about: String,
}

impl Restore {
    /// Copies the backup beside the database, checks it, and ends all access in it that the
    /// database does not give any more. Nobody else can use the folder until this is dropped.
    pub(crate) fn prepare(database: PathBuf, file: &Path, env: &dyn Env) -> Result<Self, String> {
        let replaces = database.symlink_metadata().is_ok();
        let from = open(file, OpenFlags::SQLITE_OPEN_READ_ONLY)
            .map_err(|_| format!("cannot open {}", file.display()))?;
        // A new name each time, so that it is never a file of somebody else.
        let mut name = [0; 8];
        env.random(&mut name).map_err(|_| "no random numbers")?;
        let new = with_end(&database, &format!(".new-{}", encode(&name)));
        make(&new).map_err(|error| format!("cannot copy it: {}", error.kind()))?;
        let mut restore = Self {
            new,
            database,
            replaces,
            readable: false,
            about: String::new(),
        };
        let mut new = copy(&from, &restore.new).map_err(|_| "cannot copy the backup")?;
        drop(from);
        let damaged = || "this is no whole backup of this version of y3p-server".to_owned();
        if !is_sound(&new) || !files_are_whole(&new).map_err(|_| damaged())? {
            return Err(damaged());
        }

        restore.readable = replaces
            && is_database(&restore.database).unwrap_or(false)
            && open(&restore.database, OpenFlags::SQLITE_OPEN_READ_WRITE)
                .is_ok_and(|old| is_sound(&old));
        restore.about = restore
            .merge(&mut new, env.now())
            .map_err(|_| "cannot prepare the backup")?;
        new.close().map_err(|_| "cannot save the backup")?;
        Ok(restore)
    }

    fn merge(&self, new: &mut Connection, now: i64) -> Result<String, Error> {
        let readable = self.readable;
        if readable {
            let path = self.database.to_str().ok_or_else(|| {
                crate::log::problem("the path of the folder is not UTF-8");
                Error::Unavailable
            })?;
            new.execute("ATTACH DATABASE ?1 AS now", [path])?;
        }
        let contents = contents(new)?;
        let step = new.transaction()?;
        let with_access = |step: &Connection| -> rusqlite::Result<i64> {
            step.query_row("SELECT count(*) FROM devices WHERE state = 0", [], |row| {
                row.get(0)
            })
        };
        let before = with_access(&step)?;
        step.execute_batch("CREATE TEMP TABLE live (hash BLOB PRIMARY KEY, vault BLOB, device BLOB, stored INTEGER)",
        )?;
        if readable {
            step.execute(
                "INSERT INTO live SELECT tokens.hash, devices.vault, devices.device, devices.stored
                 FROM now.tokens JOIN now.devices ON devices.id = tokens.device
                 WHERE devices.state = 0 AND (devices.stored = 1 OR devices.added > ?1)",
                [now.saturating_sub(DAY)],
            )?;
        }
        step.execute_batch(END)?;
        let mut about = format!("The backup has {contents}.\n");
        if readable {
            step.execute_batch(TAKE_OVER)?;
            let missing: i64 = step.query_row(
                "SELECT count(*) FROM now.vaults WHERE id NOT IN (SELECT id FROM main.vaults)",
                [],
                |row| row.get(0),
            )?;
            about += &format!(
                "It replaces the database that is there, and all changes since the backup go.\n\
                 Vaults of now that are not in the backup: {missing}.\n"
            );
        } else if self.replaces {
            about += "It replaces the database that is there, which cannot be read.\n";
        }
        let after = with_access(&step)?;
        step.commit()?;
        about += &if readable {
            let ended = before.saturating_sub(after);
            format!(
                "Devices that keep their access: {after}. Devices in the backup that lose it, \
                 because it ended since: {ended}. Devices that are not in the backup have none."
            )
        } else {
            "Nobody can know which access ended since the backup, so all access ends: each \
             device needs a code of `device-code`."
                .to_owned()
        };
        about += " Codes and invites that were not used end.";
        Ok(about)
    }

    pub(crate) fn replaces(&self) -> bool {
        self.replaces
    }

    /// Makes it the database. Gives the new name of what was there before, if there was something.
    pub(crate) fn finish(self, now: i64) -> Result<Option<PathBuf>, String> {
        let old = with_end(&self.database, &format!(".before-{now}"));
        let keeps = self.replaces || !self.logs().is_empty();
        self.install(&old, &mut || {}).map_err(|problem| {
            format!(
                "cannot replace the database: {problem}. What was there is {}, or still has its name",
                old.display()
            )
        })?;
        Ok(keeps.then_some(old))
    }

    /// Calls `step` after each change of a name. Whoever is stopped there finds the old database
    /// with all its changes, or the new one, or `CUT_OFF`, or what was left without a database:
    /// never none if there was one, and never the log of one beside the other.
    fn install(&self, old: &Path, step: &mut dyn FnMut()) -> Result<(), String> {
        if self.readable {
            self.close_log()?;
        }
        let mut save = |result: io::Result<()>| {
            result
                .and_then(|()| save_names(&self.database))
                .map_err(|error| error.kind().to_string())?;
            step();
            Ok::<(), String>(())
        };
        let logs = self.logs();
        for end in &logs {
            save(hard_link(with_end(&self.database, end), with_end(old, end)))?;
        }
        if self.replaces {
            save(hard_link(&self.database, old))?;
        }
        if !logs.is_empty() {
            let cut_off = with_end(&self.new, ".txt");
            let written = make(&cut_off).and_then(|mut file| {
                file.write_all(CUT_OFF)?;
                file.sync_all()
            });
            save(written.and_then(|()| rename(&cut_off, &self.database)))?;
            for end in &logs {
                save(remove_file(with_end(&self.database, end)))?;
            }
        }
        // Only an index of the log, which SQLite makes again.
        let _ = remove_file(with_end(&self.database, "-shm"));
        save(rename(&self.new, &self.database))
    }

    /// What SQLite left beside the name of the database, also if there is no database any more.
    fn logs(&self) -> Vec<&'static str> {
        let mut ends = vec!["-wal", "-journal"];
        ends.retain(|end| with_end(&self.database, end).symlink_metadata().is_ok());
        ends
    }

    /// Brings all changes of the database that is replaced into its one file.
    fn close_log(&self) -> Result<(), String> {
        let mode = open(&self.database, OpenFlags::SQLITE_OPEN_READ_WRITE).and_then(|old| {
            old.query_row("PRAGMA journal_mode = DELETE", [], |row| {
                row.get::<_, String>(0)
            })
        });
        if mode.is_ok_and(|mode| mode == "delete") {
            Ok(())
        } else {
            Err("its last changes cannot be brought into its file".to_owned())
        }
    }
}

impl Drop for Restore {
    fn drop(&mut self) {
        for end in ["-journal", ".txt", ""] {
            let _ = remove_file(with_end(&self.new, end));
        }
    }
}

fn with_end(path: &Path, end: &str) -> PathBuf {
    let mut path = path.as_os_str().to_owned();
    path.push(end);
    path.into()
}

/// The names in the folder of this file are on the disk too.
fn save_names(file: &Path) -> io::Result<()> {
    #[cfg(unix)]
    if let Some(folder) = file.parent() {
        File::open(folder)?.sync_all()?;
    }
    Ok(())
}

fn open(file: &Path, access: OpenFlags) -> rusqlite::Result<Connection> {
    let connection = Connection::open_with_flags(file, access | OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
    connection.busy_timeout(PATIENCE)?;
    // Looking at a database changes nothing in it.
    connection.set_db_config(DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE, true)?;
    // There can be no folder for temporary files, as in the container.
    connection.execute_batch(
        "PRAGMA foreign_keys = ON; PRAGMA synchronous = FULL; PRAGMA temp_store = MEMORY",
    )?;
    Ok(connection)
}

/// Copies everything as it is in this moment into an empty file, which needs no other beside it.
fn copy(from: &Connection, to: &Path) -> Result<Connection, Error> {
    let mut to = open(to, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
    // In one step, or every change of the server would begin it again.
    if Backup::new(from, &mut to)?.step(-1)? != StepResult::Done {
        crate::log::problem("the database is busy");
        return Err(Error::Unavailable);
    }
    to.query_row("PRAGMA journal_mode = DELETE", [], |_| Ok(()))?;
    Ok(to)
}

/// Whether SQLite finds no damage, and it is a database of this version.
fn is_sound(database: &Connection) -> bool {
    let check = || -> rusqlite::Result<bool> {
        let sound: String = database.query_row("PRAGMA integrity_check", [], |row| row.get(0))?;
        let mut keys = database.prepare("PRAGMA foreign_key_check")?;
        Ok(is_ours(database)? && sound == "ok" && !keys.exists([])?)
    };
    check().unwrap_or(false)
}

fn version(database: &Connection) -> rusqlite::Result<i64> {
    database.query_row("PRAGMA user_version", [], |row| row.get(0))
}

/// Whether nobody made anything in it yet.
pub(super) fn is_empty(database: &Connection) -> rusqlite::Result<bool> {
    let tables = "SELECT count(*) FROM sqlite_schema";
    let tables: i64 = database.query_row(tables, [], |row| row.get(0))?;
    Ok(tables == 0 && version(database)? == 0)
}

/// Whether it has this version, and everything in it was made by `schema.sql`.
pub(super) fn is_ours(database: &Connection) -> rusqlite::Result<bool> {
    let tables = |database: &Connection| -> rusqlite::Result<Vec<(String, Option<String>)>> {
        // SQLite makes these two for `ANALYZE`.
        let mut all = database.prepare(
            "SELECT format('%s %s %s', type, name, tbl_name), sql FROM sqlite_schema
             WHERE NOT (type = 'table' AND name IN ('sqlite_stat1', 'sqlite_stat4')) ORDER BY 1",
        )?;
        let read = |row: &Row<'_>| Ok((row.get(0)?, row.get(1)?));
        all.query_map([], read)?.collect()
    };
    let ours = Connection::open_in_memory()?;
    ours.execute_batch(include_str!("../schema.sql"))?;
    Ok(version(database)? == VERSION && tables(database)? == tables(&ours)?)
}

/// Whether every file is the one that was stored.
fn files_are_whole(database: &Connection) -> Result<bool, Error> {
    let mut files = database.prepare("SELECT hash, size, data FROM files")?;
    let mut rows = files.query([])?;
    while let Some(row) = rows.next()? {
        let (hash, size, data): (Hash, i64, Vec<u8>) = (row.get(0)?, row.get(1)?, row.get(2)?);
        if !Hash::of(&data).same(&hash) || i64::try_from(data.len()) != Ok(size) {
            return Ok(false);
        }
    }
    Ok(true)
}

fn contents(database: &Connection) -> Result<String, Error> {
    Ok(database.query_row(CONTENTS, params![], |row| row.get(0))?)
}

#[cfg(all(test, unix))]
mod tests;
