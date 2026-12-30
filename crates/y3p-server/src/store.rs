//! The database. Every change is one transaction that checks everything again.

mod backup;
mod owner;

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use rusqlite::config::DbConfig;
use rusqlite::{
    Connection, OptionalExtension, Params, Row, Transaction, TransactionBehavior, params,
};

use crate::values::{DeviceId, Hash, VaultId, encode};
use crate::waits::Waits;
use crate::{Env, Error, Limits};

const VERSION: i64 = 1;

const HOUR: i64 = 3_600_000;
const DAY: i64 = 24 * HOUR;
/// How long a code for a device can be used.
const CODE: i64 = 10 * 60_000;
/// How long a change waits for another process that writes.
const PATIENCE: Duration = Duration::from_secs(5);
/// How long an invite can be used.
const INVITE: i64 = 7 * DAY;

/// How many ended codes of a device are remembered.
const REMEMBERED: i64 = 20;

// The states of a device
const ACCESS: i64 = 0;
const LEFT: i64 = 1;
const REMOVED: i64 = 2;

// The states of a code
const UNUSED: i64 = 0;
const USED: i64 = 1;
const ENDED: i64 = 2;

/// Instead of the number of the device that asks: the owner of the server does.
const OWNER: i64 = 0;

pub use backup::Restore;

pub struct Store {
    connection: Connection,
    pub(crate) env: Arc<dyn Env>,
    pub(crate) limits: Limits,
    pub(crate) waits: Arc<Waits>,
    /// Reading does not try to tidy before this time.
    tidy_after: i64,
    /// Another one after every change by another process.
    version: Option<i64>,
}

/// Who asks: the device to which a token belongs.
pub(crate) struct Access {
    /// The number of the device in the database. Unlike its id, it is never used again.
    pub number: i64,
    pub vault: VaultId,
    pub device: DeviceId,
    person: i64,
    apart: bool,
}

/// Whose limits count: a person, and whether these are the vaults that removed devices made,
/// which have the same limits again.
pub(crate) type Account = (i64, bool);

impl Access {
    pub fn account(&self) -> Account {
        (self.person, self.apart)
    }
}

/// What a request says about the file that is stored.
pub(crate) enum Expected {
    Nothing,
    File(Hash),
}

pub(crate) struct List {
    pub cursor: String,
    pub time: i64,
    pub devices: Vec<Device>,
    pub files: Vec<File>,
}

pub(crate) struct Device {
    pub device: DeviceId,
    pub added_by: Option<DeviceId>,
    pub added: i64,
    pub seen: i64,
}

pub(crate) struct File {
    pub device: DeviceId,
    pub size: i64,
    pub time: i64,
    pub hash: Hash,
}

impl Store {
    /// Opens the database, or makes a new one that only this user can read. The limits that the
    /// owner changed count instead of those in `limits`.
    pub fn open(path: &Path, env: Arc<dyn Env>, mut limits: Limits) -> Result<Self, Error> {
        let mut options = std::fs::OpenOptions::new();
        options.create(true).append(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        options.open(path).map_err(|error| {
            crate::log::problem(&format!("cannot open the database: {}", error.kind()));
            Error::Unavailable
        })?;

        let mut connection = Connection::open(path)?;
        connection.busy_timeout(PATIENCE)?;
        // Before anything is changed in it. Another process can be making it.
        connection.set_db_config(DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE, true)?;
        let start = connection.transaction_with_behavior(TransactionBehavior::Immediate)?;
        let is_new = backup::is_empty(&start)?;
        if !is_new && !backup::is_ours(&start)? {
            crate::log::problem("the database is from another version of y3p-server");
            return Err(Error::Unavailable);
        }
        if is_new {
            start.execute_batch(include_str!("schema.sql"))?;
            start.pragma_update(None, "user_version", VERSION)?;
        }
        start.commit()?;
        connection.set_db_config(DbConfig::SQLITE_DBCONFIG_NO_CKPT_ON_CLOSE, false)?;

        let mode: String =
            connection.query_row("PRAGMA journal_mode = WAL", [], |row| row.get(0))?;
        if mode != "wal" {
            crate::log::problem("the database cannot be used in WAL mode on this file system");
            return Err(Error::Unavailable);
        }
        connection.execute_batch(
            "PRAGMA synchronous = FULL; PRAGMA foreign_keys = ON; PRAGMA journal_size_limit = 16777216;
             PRAGMA temp_store = MEMORY;",
        )?;

        owner::read_limits(&connection, &mut limits)?;

        let waits = Arc::new(Waits::new(
            limits.waiting,
            limits.waiting_each,
            limits.waiting_in_all,
        ));
        Ok(Self {
            connection,
            env,
            limits,
            waits,
            tidy_after: 0,
            version: None,
        })
    }

    /// Wakes all that wait if another process changed something, such as a command of the owner.
    pub(crate) fn look(&mut self) {
        // If this fails, the next look finds the change.
        let version = self
            .connection
            .query_row("PRAGMA data_version", [], |row| row.get(0));
        if let Ok(version) = version
            && self.version.replace(version) != Some(version)
        {
            self.waits.wake_all();
        }
    }

    /// Runs `work` in one transaction, which is only kept if it succeeds.
    fn change<T>(
        &mut self,
        work: impl FnOnce(&mut Step<'_>) -> Result<T, Error>,
    ) -> Result<T, Error> {
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        let mut step = Step {
            // Only now, because another change can have taken long.
            now: self.env.now(),
            database: &transaction,
            env: self.env.as_ref(),
            limits: &self.limits,
            changed: Vec::new(),
        };
        step.tidy()?;
        let result = work(&mut step)?;
        let changed = step.changed;
        transaction.commit()?;
        self.waits.wake(&changed);
        Ok(result)
    }

    /// Runs `work`, which only reads. This also works on a full disk, or while another process
    /// writes: then nothing is tidied, and what is over counts as gone all the same.
    fn read<T>(&mut self, work: impl FnOnce(&Step<'_>) -> Result<T, Error>) -> Result<T, Error> {
        let now = self.env.now();
        let untidy: bool = self.connection.query_row(
            "SELECT EXISTS (SELECT 1 FROM devices WHERE state = 0 AND stored = 0 AND added <= ?1)
                 OR EXISTS (SELECT 1 FROM codes WHERE state <> 1 AND ends <= ?1)",
            [now.saturating_sub(DAY)],
            |row| row.get(0),
        )?;
        if untidy
            && self.tidy_after <= now
            && self.at_once(|store| store.change(|_| Ok(()))).is_err()
        {
            self.tidy_after = now.saturating_add(60_000);
        }
        let transaction = self.connection.transaction()?;
        work(&Step {
            database: &transaction,
            env: self.env.as_ref(),
            limits: &self.limits,
            now,
            changed: Vec::new(),
        })
    }

    /// Runs `work`, which does not matter enough to let everybody wait for another process.
    fn at_once<T>(&mut self, work: impl FnOnce(&mut Self) -> Result<T, Error>) -> Result<T, Error> {
        self.connection.busy_timeout(Duration::ZERO)?;
        let result = work(self);
        self.connection.busy_timeout(PATIENCE)?;
        result
    }

    /// Makes an invite for a new person. Gives the code, which is stored nowhere, and its end.
    pub fn invite(&mut self) -> Result<(String, i64), Error> {
        let mut code = [0; 32];
        self.env.random(&mut code)?;
        let ends = self.change(|step| {
            let ends = step.now.saturating_add(INVITE);
            step.database.execute(
                "INSERT INTO codes (hash, ends, state) VALUES (?1, ?2, ?3)",
                params![Hash::of(&code), ends, UNUSED],
            )?;
            Ok(ends)
        })?;
        Ok((encode(&code), ends))
    }

    /// Finds the device of a token, and remembers the hour of its request.
    pub(crate) fn ask(&mut self, token: Hash) -> Result<Access, Error> {
        let (access, hour, seen) = self.read(|step| {
            let access = step.access(token)?;
            let seen: i64 = step.database.query_row(
                "SELECT seen FROM devices WHERE id = ?1",
                [access.number],
                |row| row.get(0),
            )?;
            Ok((access, hour(step.now), seen))
        })?;
        if seen < hour {
            // A full disk must not stop somebody who only reads.
            let _ = self.at_once(|store| {
                let sql = "UPDATE devices SET seen = ?1 WHERE id = ?2";
                Ok(store
                    .connection
                    .execute(sql, params![hour, access.number])?)
            });
        }
        Ok(access)
    }

    /// Uses a code. Gives the vault that the device has now.
    pub(crate) fn join(
        &mut self,
        code: Hash,
        device: DeviceId,
        token: Hash,
        vault: Option<VaultId>,
    ) -> Result<VaultId, Error> {
        // A miss needs neither the write lock nor housekeeping. A hit is checked again in join.
        let found: bool = self.connection.query_row(
            "SELECT EXISTS (SELECT 1 FROM codes WHERE hash = ?1)",
            [code],
            |row| row.get(0),
        )?;
        if !found {
            return Err(Error::Code);
        }
        self.change(|step| step.join(code, device, token, vault))
    }

    /// Adds a vault for the person who asks.
    pub(crate) fn add_vault(
        &mut self,
        token: Hash,
        vault: VaultId,
        device: DeviceId,
        new: Hash,
    ) -> Result<(), Error> {
        self.change(|step| {
            let access = step.access(token)?;
            if let Some((made, added_by)) = step.device_of(new)? {
                let same = made.vault == vault
                    && made.device == device
                    && made.person == access.person
                    && added_by.is_none();
                return if same { Ok(()) } else { Err(Error::Taken) };
            }
            step.vault_is_free(vault)?;
            step.token_is_free(new)?;
            let vaults: i64 = step.number(
                "SELECT count(*) FROM vaults WHERE person = ?1 AND apart = ?2",
                access.account(),
            )?;
            if vaults >= step.limits.vaults {
                return Err(Error::Full);
            }
            step.new_vault(access.account(), vault, device, new, Some(access.number))?;
            Ok(())
        })
    }

    pub(crate) fn list(&mut self, token: Hash, vault: VaultId) -> Result<List, Error> {
        self.read(|step| {
            step.access_to(token, vault)?;
            Ok(List {
                cursor: step.cursor(vault)?,
                time: step.now,
                devices: step.all(
                    "SELECT devices.device, adder.device, devices.added, devices.seen
                     FROM devices LEFT JOIN devices AS adder ON adder.id = devices.added_by
                     WHERE devices.vault = ?1 AND devices.state = 0
                     AND (devices.stored = 1 OR devices.added > ?2) ORDER BY devices.device",
                    params![vault, step.now.saturating_sub(DAY)],
                    |row| {
                        Ok(Device {
                            device: row.get(0)?,
                            added_by: row.get(1)?,
                            added: row.get(2)?,
                            seen: row.get(3)?,
                        })
                    },
                )?,
                files: step.all(
                    "SELECT device, size, time, hash FROM files WHERE vault = ?1 ORDER BY device",
                    [vault],
                    |row| {
                        Ok(File {
                            device: row.get(0)?,
                            size: row.get(1)?,
                            time: row.get(2)?,
                            hash: row.get(3)?,
                        })
                    },
                )?,
            })
        })
    }

    pub(crate) fn cursor(&mut self, token: Hash, vault: VaultId) -> Result<String, Error> {
        self.read(|step| {
            step.access_to(token, vault)?;
            step.cursor(vault)
        })
    }

    /// Makes a code for another device. Gives its end.
    pub(crate) fn add_code(
        &mut self,
        token: Hash,
        vault: VaultId,
        code: Hash,
        device: Option<DeviceId>,
    ) -> Result<i64, Error> {
        self.change(|step| {
            let access = step.access_to(token, vault)?;
            let known = step.first(
                "SELECT hash, made_by, device, ends, state FROM codes WHERE hash = ?1",
                [code],
                |row| {
                    Ok((
                        row.get::<_, Hash>(0)?,
                        row.get::<_, Option<i64>>(1)?,
                        row.get::<_, Option<DeviceId>>(2)?,
                        row.get(3)?,
                        row.get::<_, i64>(4)?,
                    ))
                },
            )?;
            if let Some((hash, made_by, only, ends, state)) = known {
                let same = hash.same(&code)
                    && made_by == Some(access.number)
                    && only == device
                    && state != ENDED;
                return if same { Ok(ends) } else { Err(Error::Taken) };
            }
            if let Some(device) = device {
                step.device_is_free(vault, device, true)?;
            }
            step.database.execute(
                "UPDATE codes SET state = 2 WHERE made_by = ?1 AND device IS ?2 AND state = 0",
                params![access.number, device],
            )?;
            // Enough for a request that comes again, and not so many that they make this slow.
            step.database.execute(
                "DELETE FROM codes WHERE made_by = ?1 AND state = 2 AND hash NOT IN (
                     SELECT hash FROM codes WHERE made_by = ?1 AND state = 2
                     ORDER BY ends DESC LIMIT ?2)",
                params![access.number, REMEMBERED],
            )?;
            let codes: i64 = step.number(
                "SELECT count(*) FROM codes
                 WHERE vault = ?1 AND made_by IS NOT NULL AND state = 0 AND ends > ?2",
                params![vault, step.now],
            )?;
            if codes >= step.limits.codes {
                return Err(Error::Full);
            }
            let ends = step.now.saturating_add(CODE);
            step.database.execute(
                "INSERT INTO codes (hash, vault, device, made_by, ends, state)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![code, vault, device, access.number, ends, UNUSED],
            )?;
            Ok(ends)
        })
    }

    /// Adds the device that asks again, with another id.
    pub(crate) fn add_device(
        &mut self,
        token: Hash,
        vault: VaultId,
        device: DeviceId,
        new: Hash,
    ) -> Result<(), Error> {
        self.change(|step| {
            let access = step.access_to(token, vault)?;
            if let Some((made, added_by)) = step.device_of(new)? {
                let same =
                    made.vault == vault && made.device == device && added_by == Some(access.number);
                return if same { Ok(()) } else { Err(Error::Taken) };
            }
            step.device_is_free(vault, device, false)?;
            step.token_is_free(new)?;
            step.has_room(vault)?;
            step.new_device(vault, device, new, Some(access.number))?;
            Ok(())
        })
    }

    /// Ends the access of a device. Gives it if it had access until now.
    pub(crate) fn end_device(
        &mut self,
        token: Hash,
        vault: VaultId,
        device: DeviceId,
    ) -> Result<Vec<DeviceId>, Error> {
        self.change(|step| {
            let access = step.access_to(token, vault)?;
            // Also from the time before it came back.
            let known: i64 = step.number(
                "SELECT count(*) FROM devices WHERE vault = ?1 AND device = ?2",
                params![vault, device],
            )?;
            if known == 0 {
                return Err(Error::NotFound);
            }
            let devices = step.all(
                "SELECT id, device, state FROM devices
                 WHERE vault = ?1 AND device = ?2 AND state IN (0, 1)",
                params![vault, device],
                device_to_end,
            )?;
            step.count_apart(vault, access.number, Some(device))?;
            step.end(vault, access.number, devices)
        })
    }

    /// The same for all devices but the one that asks. Its unused codes end too,
    /// so that nobody can come in by one.
    pub(crate) fn end_others(
        &mut self,
        token: Hash,
        vault: VaultId,
    ) -> Result<Vec<DeviceId>, Error> {
        self.change(|step| {
            let access = step.access_to(token, vault)?;
            let devices = step.all(
                "SELECT id, device, state FROM devices
                 WHERE vault = ?1 AND id <> ?2 AND state IN (0, 1) ORDER BY device",
                params![vault, access.number],
                device_to_end,
            )?;
            step.count_apart(vault, access.number, None)?;
            step.end_codes(access.number)?;
            step.end(vault, access.number, devices)
        })
    }

    /// Deletes a vault with everything in it.
    pub(crate) fn delete_vault(&mut self, token: Hash, vault: VaultId) -> Result<(), Error> {
        self.change(|step| {
            let access = step.access_to(token, vault)?;
            // Nobody could find out later that they were made from here.
            step.count_apart(vault, access.number, None)?;
            step.forget_vault(access.vault, access.person)
        })
    }

    pub(crate) fn read_file(
        &mut self,
        token: Hash,
        vault: VaultId,
        device: DeviceId,
    ) -> Result<(Hash, Vec<u8>), Error> {
        self.read(|step| {
            step.access_to(token, vault)?;
            step.first(
                "SELECT hash, data FROM files WHERE vault = ?1 AND device = ?2",
                params![vault, device],
                |row| Ok((row.get(0)?, row.get(1)?)),
            )?
            .ok_or(Error::NotFound)
        })
    }

    /// Stores the file of the device that asks, if the expected one is there.
    pub(crate) fn write_file(
        &mut self,
        token: Hash,
        vault: VaultId,
        device: DeviceId,
        expected: Option<&Expected>,
        hash: Hash,
        data: &[u8],
    ) -> Result<(), Error> {
        self.change(|step| {
            let access = step.access_to(token, vault)?;
            step.known(vault, device)?.ok_or(Error::NotFound)?;
            if device != access.device {
                return Err(Error::NotYours);
            }
            let expected = expected.ok_or(Error::Condition)?;
            let stored = step.file(vault, device)?;
            if stored.is_some_and(|(stored, _)| stored.same(&hash)) {
                return Ok(());
            }
            expected.check(stored.map(|(hash, _)| hash))?;

            let size = i64::try_from(data.len()).map_err(|_| Error::TooLarge)?;
            let before = stored.map_or(0, |(_, size)| size);
            let all: i64 = step.number(
                "SELECT coalesce(sum(files.size), 0)
                 FROM files JOIN vaults ON vaults.id = files.vault WHERE vaults.person = ?1
                 AND vaults.apart = ?2",
                access.account(),
            )?;
            let all = all.saturating_sub(before).saturating_add(size);
            if all > step.limits.space && size > before {
                return Err(Error::Full);
            }
            step.database.execute(
                "INSERT OR REPLACE INTO files (vault, device, size, time, hash, data)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6)",
                params![vault, device, size, step.now, hash, data],
            )?;
            step.database.execute(
                "UPDATE devices SET stored = 1 WHERE id = ?1",
                [access.number],
            )?;
            step.touch(vault)
        })
    }

    /// Deletes the file of the device that asks, or of one without access.
    pub(crate) fn delete_file(
        &mut self,
        token: Hash,
        vault: VaultId,
        device: DeviceId,
        expected: Option<&Expected>,
    ) -> Result<(), Error> {
        self.change(|step| {
            let access = step.access_to(token, vault)?;
            let (stored, _) = step.file(vault, device)?.ok_or(Error::NotFound)?;
            let has_access = step
                .known(vault, device)?
                .is_some_and(|(_, state)| state == ACCESS);
            if has_access && device != access.device {
                return Err(Error::NotYours);
            }
            expected.ok_or(Error::Condition)?.check(Some(stored))?;
            step.database.execute(
                "DELETE FROM files WHERE vault = ?1 AND device = ?2",
                params![vault, device],
            )?;
            step.touch(vault)
        })
    }
}

impl Expected {
    fn check(&self, stored: Option<Hash>) -> Result<(), Error> {
        let right = match (self, stored) {
            (Self::Nothing, None) => true,
            (Self::File(expected), Some(stored)) => expected.same(&stored),
            _ => false,
        };
        if right {
            Ok(())
        } else {
            Err(Error::Changed(stored))
        }
    }
}

/// The hour in which a time is.
fn hour(time: i64) -> i64 {
    time.saturating_sub(time.rem_euclid(HOUR))
}

fn device_to_end(row: &Row<'_>) -> rusqlite::Result<(i64, DeviceId, i64)> {
    Ok((row.get(0)?, row.get(1)?, row.get(2)?))
}

/// One transaction.
struct Step<'a> {
    database: &'a Transaction<'a>,
    env: &'a dyn Env,
    limits: &'a Limits,
    now: i64,
    /// The vaults whose waiting requests look again after it.
    changed: Vec<VaultId>,
}

impl Step<'_> {
    fn first<T>(
        &self,
        sql: &str,
        params: impl Params,
        read: impl FnOnce(&Row<'_>) -> rusqlite::Result<T>,
    ) -> Result<Option<T>, Error> {
        Ok(self.database.query_row(sql, params, read).optional()?)
    }

    fn all<T>(
        &self,
        sql: &str,
        params: impl Params,
        read: impl FnMut(&Row<'_>) -> rusqlite::Result<T>,
    ) -> Result<Vec<T>, Error> {
        let mut statement = self.database.prepare(sql)?;
        let rows = statement.query_map(params, read)?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }

    fn number(&self, sql: &str, params: impl Params) -> Result<i64, Error> {
        Ok(self.database.query_row(sql, params, |row| row.get(0))?)
    }

    /// Ends the access of devices that stored no file in their first day, and forgets old
    /// codes. An unused code is remembered for a day after its end, so that the same
    /// request does not make it again.
    fn tidy(&mut self) -> Result<(), Error> {
        let before = self.now.saturating_sub(DAY);
        let devices = self.all(
            "SELECT id, vault FROM devices WHERE state = 0 AND stored = 0 AND added <= ?1",
            [before],
            |row| Ok((row.get::<_, i64>(0)?, row.get::<_, VaultId>(1)?)),
        )?;
        for (number, vault) in &devices {
            self.close(*number)?;
            // Its id stays used, so that an id always means the same device.
            self.database.execute(
                "UPDATE devices SET state = ?1 WHERE id = ?2",
                params![LEFT, number],
            )?;
            self.touch(*vault)?;
        }
        for (_, vault) in &devices {
            self.forget_if_empty(*vault)?;
        }
        self.database.execute(
            "DELETE FROM codes WHERE state <> 1 AND ends <= ?1",
            [before],
        )?;
        Ok(())
    }

    /// Nobody can use it any more, and nothing is in it. Its id is free again.
    fn forget_if_empty(&mut self, vault: VaultId) -> Result<(), Error> {
        let person = self.first(
            "SELECT person FROM vaults WHERE id = ?1
             AND NOT EXISTS (SELECT 1 FROM devices WHERE vault = ?1 AND state = 0)
             AND NOT EXISTS (SELECT 1 FROM files WHERE vault = ?1)",
            [vault],
            |row| row.get(0),
        )?;
        match person {
            Some(person) => self.forget_vault(vault, person),
            None => Ok(()),
        }
    }

    /// Lets the vaults that a device made count apart, or all others than the one that asks.
    /// What was made from these vaults goes with them. So a stolen device cannot
    /// use up the space of its person.
    fn count_apart(
        &self,
        vault: VaultId,
        asker: i64,
        device: Option<DeviceId>,
    ) -> Result<(), Error> {
        self.database.execute(
            "WITH RECURSIVE made (id) AS (
                 SELECT vaults.id FROM vaults JOIN devices ON vaults.made_by = devices.id
                 WHERE devices.vault = ?1
                 AND (devices.device = ?2 OR ?2 IS NULL AND devices.id <> ?3)
                 UNION
                 SELECT vaults.id FROM made JOIN devices ON devices.vault = made.id
                 JOIN vaults ON vaults.made_by = devices.id
             )
             UPDATE vaults SET apart = 1 WHERE id IN (SELECT id FROM made)",
            params![vault, device, asker],
        )?;
        Ok(())
    }

    /// Deletes a vault, and its person with the last one: nothing else leads to a person.
    fn forget_vault(&mut self, vault: VaultId, person: i64) -> Result<(), Error> {
        // What was made from it still leads back to where it came from.
        self.database.execute(
            "UPDATE vaults SET made_by = (SELECT made_by FROM vaults WHERE id = ?1)
             WHERE made_by IN (SELECT id FROM devices WHERE vault = ?1)",
            [vault],
        )?;
        self.database
            .execute("DELETE FROM vaults WHERE id = ?1", [vault])?;
        self.database.execute(
            "DELETE FROM people WHERE id = ?1
             AND NOT EXISTS (SELECT 1 FROM vaults WHERE person = ?1)",
            [person],
        )?;
        self.changed.push(vault);
        Ok(())
    }

    /// The device to which a token belongs.
    fn access(&self, token: Hash) -> Result<Access, Error> {
        self.device_of(token)?
            .map(|(access, _)| access)
            .ok_or(Error::Unauthorized)
    }

    /// The same, if it is in this vault.
    fn access_to(&self, token: Hash, vault: VaultId) -> Result<Access, Error> {
        let access = self.access(token)?;
        if access.vault == vault {
            Ok(access)
        } else {
            Err(Error::NotFound)
        }
    }

    /// The device with this token, and which one added it.
    fn device_of(&self, token: Hash) -> Result<Option<(Access, Option<i64>)>, Error> {
        let found = self.first(
            "SELECT tokens.hash, devices.id, devices.vault, devices.device, vaults.person,
                    devices.added_by, vaults.apart
             FROM tokens JOIN devices ON devices.id = tokens.device
             JOIN vaults ON vaults.id = devices.vault
             WHERE tokens.hash = ?1 AND devices.state = 0
             AND (devices.stored = 1 OR devices.added > ?2)",
            params![token, self.now.saturating_sub(DAY)],
            |row| {
                let access = Access {
                    number: row.get(1)?,
                    vault: row.get(2)?,
                    device: row.get(3)?,
                    person: row.get(4)?,
                    apart: row.get(6)?,
                };
                Ok((row.get::<_, Hash>(0)?, access, row.get(5)?))
            },
        )?;
        Ok(found
            .filter(|(hash, ..)| hash.same(&token))
            .map(|(_, access, added_by)| (access, added_by)))
    }

    /// The number and state of a device, also of one without access.
    fn known(&self, vault: VaultId, device: DeviceId) -> Result<Option<(i64, i64)>, Error> {
        self.first(
            "SELECT id, state FROM devices WHERE vault = ?1 AND device = ?2 AND state <> 3",
            params![vault, device],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
    }

    /// The hash and size of a stored file.
    fn file(&self, vault: VaultId, device: DeviceId) -> Result<Option<(Hash, i64)>, Error> {
        self.first(
            "SELECT hash, size FROM files WHERE vault = ?1 AND device = ?2",
            params![vault, device],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
    }

    fn cursor(&self, vault: VaultId) -> Result<String, Error> {
        let (cursor, over): ([u8; 16], i64) = self.database.query_row(
            "SELECT cursor, (SELECT count(*) FROM devices
                 WHERE vault = ?1 AND state = 0 AND stored = 0 AND added <= ?2)
             FROM vaults WHERE id = ?1",
            params![vault, self.now.saturating_sub(DAY)],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        let cursor = encode(&cursor);
        // The list already lacks devices that could not be tidied away yet.
        Ok(match over {
            0 => cursor,
            _ => format!("{cursor}.{over}"),
        })
    }

    fn new_cursor(&self) -> Result<[u8; 16], Error> {
        let mut cursor = [0; 16];
        self.env.random(&mut cursor)?;
        Ok(cursor)
    }

    /// The devices or files of a vault changed.
    fn touch(&mut self, vault: VaultId) -> Result<(), Error> {
        self.database.execute(
            "UPDATE vaults SET cursor = ?1 WHERE id = ?2",
            params![self.new_cursor()?, vault],
        )?;
        self.changed.push(vault);
        Ok(())
    }

    fn vault_is_free(&self, vault: VaultId) -> Result<(), Error> {
        match self.number("SELECT count(*) FROM vaults WHERE id = ?1", [vault])? {
            0 => Ok(()),
            _ => Err(Error::Taken),
        }
    }

    fn token_is_free(&self, token: Hash) -> Result<(), Error> {
        match self.number("SELECT count(*) FROM tokens WHERE hash = ?1", [token])? {
            0 => Ok(()),
            _ => Err(Error::Taken),
        }
    }

    /// Gives the number of a device that comes `back` after it ended its own access.
    fn device_is_free(
        &self,
        vault: VaultId,
        device: DeviceId,
        back: bool,
    ) -> Result<Option<i64>, Error> {
        match self.known(vault, device)? {
            None => Ok(None),
            Some((number, LEFT)) if back => Ok(Some(number)),
            Some(_) => Err(Error::Taken),
        }
    }

    /// Whether the vault can have one more device.
    fn has_room(&self, vault: VaultId) -> Result<(), Error> {
        let (with, without): (i64, i64) = self.database.query_row(
            "SELECT count(*) FILTER (WHERE state = 0), count(*) FILTER (WHERE state IN (1, 2))
             FROM devices WHERE vault = ?1",
            [vault],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        if with < self.limits.devices && without < self.limits.used_up {
            Ok(())
        } else {
            Err(Error::Full)
        }
    }

    fn join(
        &mut self,
        code: Hash,
        device: DeviceId,
        token: Hash,
        vault: Option<VaultId>,
    ) -> Result<VaultId, Error> {
        let (hash, of, only, made_by, ends, state, used_by) = self
            .first(
                "SELECT hash, vault, device, made_by, ends, state, used_by
                 FROM codes WHERE hash = ?1",
                [code],
                |row| {
                    Ok((
                        row.get::<_, Hash>(0)?,
                        row.get::<_, Option<VaultId>>(1)?,
                        row.get::<_, Option<DeviceId>>(2)?,
                        row.get::<_, Option<i64>>(3)?,
                        row.get::<_, i64>(4)?,
                        row.get::<_, i64>(5)?,
                        row.get::<_, Option<i64>>(6)?,
                    ))
                },
            )?
            .ok_or(Error::Code)?;
        if !hash.same(&code) {
            return Err(Error::Code);
        }

        if state == USED {
            let (made, _) = self.device_of(token)?.ok_or(Error::Code)?;
            let same = Some(made.number) == used_by
                && made.device == device
                && vault == of.is_none().then_some(made.vault);
            return if same {
                Ok(made.vault)
            } else {
                Err(Error::Code)
            };
        }
        if state != UNUSED || ends <= self.now || only.is_some_and(|only| only != device) {
            return Err(Error::Code);
        }

        let (vault, number) = match (of, vault) {
            (None, Some(vault)) => {
                self.vault_is_free(vault)?;
                self.token_is_free(token)?;
                self.database
                    .execute("INSERT INTO people (added) VALUES (?1)", [self.now])?;
                let person = self.database.last_insert_rowid();
                (
                    vault,
                    self.new_vault((person, false), vault, device, token, None)?,
                )
            }
            (Some(vault), None) => {
                // Whoever has a code for any device does not get the id and file of an old one.
                let may_be_back = only.is_some() || made_by.is_none();
                let back = self.device_is_free(vault, device, may_be_back)?;
                self.token_is_free(token)?;
                if made_by.is_some() {
                    self.has_room(vault)?;
                }
                if let Some(before) = back {
                    // It stays as the link between who added it then and what it added.
                    self.database
                        .execute("UPDATE devices SET state = 3 WHERE id = ?1", [before])?;
                }
                (vault, self.new_device(vault, device, token, made_by)?)
            }
            _ => return Err(Error::Invalid),
        };
        self.database.execute(
            "UPDATE codes SET state = ?1, used_by = ?2 WHERE hash = ?3",
            params![USED, number, code],
        )?;
        Ok(vault)
    }

    fn new_vault(
        &mut self,
        (person, apart): Account,
        vault: VaultId,
        device: DeviceId,
        token: Hash,
        made_by: Option<i64>,
    ) -> Result<i64, Error> {
        self.database.execute(
            "INSERT INTO vaults (id, person, cursor, made_by, apart) VALUES (?1, ?2, ?3, ?4, ?5)",
            params![vault, person, self.new_cursor()?, made_by, apart],
        )?;
        self.new_device(vault, device, token, None)
    }

    fn new_device(
        &mut self,
        vault: VaultId,
        device: DeviceId,
        token: Hash,
        added_by: Option<i64>,
    ) -> Result<i64, Error> {
        self.database.execute(
            "INSERT INTO devices (vault, device, state, added_by, added, seen, stored)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                vault,
                device,
                ACCESS,
                added_by,
                self.now,
                hour(self.now),
                // One that came back can have it from before.
                self.file(vault, device)?.is_some(),
            ],
        )?;
        let number = self.database.last_insert_rowid();
        self.new_token(number, token)?;
        self.touch(vault)?;
        Ok(number)
    }

    fn new_token(&self, device: i64, token: Hash) -> Result<(), Error> {
        self.database.execute(
            "INSERT INTO tokens (hash, device) VALUES (?1, ?2)",
            params![token, device],
        )?;
        Ok(())
    }

    /// Ends the token and the unused codes of a device.
    fn close(&self, device: i64) -> Result<(), Error> {
        self.database.execute(
            "UPDATE tokens SET device = NULL WHERE device = ?1",
            [device],
        )?;
        self.end_codes(device)
    }

    fn end_codes(&self, device: i64) -> Result<(), Error> {
        self.database.execute(
            "UPDATE codes SET state = 2 WHERE made_by = ?1 AND state = 0",
            [device],
        )?;
        Ok(())
    }

    /// Ends the access of devices. One that had already left cannot come back after this.
    fn end(
        &mut self,
        vault: VaultId,
        asker: i64,
        devices: Vec<(i64, DeviceId, i64)>,
    ) -> Result<Vec<DeviceId>, Error> {
        let mut ended = Vec::new();
        for (number, device, state) in devices {
            self.close(number)?;
            let new = if number == asker { LEFT } else { REMOVED };
            self.database.execute(
                "UPDATE devices SET state = ?1 WHERE id = ?2",
                params![new, number],
            )?;
            if state == ACCESS {
                ended.push(device);
            }
        }
        if !ended.is_empty() {
            self.touch(vault)?;
            self.forget_if_empty(vault)?;
        }
        Ok(ended)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::Store;
    use crate::{Limits, System};

    /// No test can switch the power off. This is what SQLite needs for it.
    #[test]
    fn a_confirmed_change_is_on_the_disk() {
        let name = format!("y3p-server-store-{}", std::process::id());
        let folder = std::env::temp_dir().join(name);
        std::fs::create_dir(&folder).unwrap();
        let store = Store::open(&folder.join("a"), Arc::new(System), Limits::default());
        let store = store.map_err(|error| error.parts()).unwrap();
        let value = |name: &str| -> String {
            let sql = format!("SELECT CAST({name} AS TEXT) FROM pragma_{name}");
            store
                .connection
                .query_row(&sql, [], |row| row.get(0))
                .unwrap()
        };
        assert_eq!(value("journal_mode"), "wal");
        assert_eq!(value("synchronous"), "2");
        assert_eq!(value("foreign_keys"), "1");
        drop(store);
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
