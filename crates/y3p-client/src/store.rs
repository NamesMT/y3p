//! The database.

use std::collections::{BTreeMap, BTreeSet};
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
use y3p_core::{DeviceId, FinishedUpload, Saved, SavedState, UploadMark, VaultId, fingerprint};

use crate::access::OldAccess;
use crate::backup::Written;
use crate::client::DraftId;
use crate::copies::{Before, Note};
use crate::second::{Alone, Second, State};
use crate::{CopyId, EarlierCopy, Error, SyncState};

/// "y3p" and 1, in `application_id`.
const OURS: i64 = 0x7933_7001;
const VERSION: i64 = 1;

/// How long a change waits for another process that writes.
pub(crate) const PATIENCE: Duration = Duration::from_secs(5);

/// Never makes a file.
pub(crate) const FLAGS: OpenFlags =
    OpenFlags::SQLITE_OPEN_READ_WRITE.union(OpenFlags::SQLITE_OPEN_NO_MUTEX);

/// What was saved is still there after the power was cut. Apple needs the two with `fullfsync`.
/// What is replaced, perhaps with an old password, is overwritten: see `Store::wipe`.
pub(crate) const LASTING: &str = "PRAGMA synchronous = FULL; PRAGMA fullfsync = ON;
    PRAGMA checkpoint_fullfsync = ON; PRAGMA secure_delete = ON;";

/// The vaults of this device, in one database.
pub struct Store {
    pub(crate) connection: Connection,
    path: PathBuf,
    /// The vaults whose second copy is not up to date, and why.
    pub(crate) behind: BTreeMap<VaultId, Error>,
    /// Notes that could not be saved
    untold: BTreeMap<Note, i64>,
}

/// A vault of which the second copy has a state that the database does not know.
pub(crate) struct TwoStates {
    pub vault: VaultId,
    /// From the oldest to the newest: what the database has, or what damaged ones had that are put aside.
    pub here: Vec<State>,
    pub copy: State,
}

/// What is saved of one vault.
pub(crate) struct Kept {
    pub device: DeviceId,
    pub secret: SecretKey,
    pub revision: i64,
    pub saved_at: i64,
    pub saved: Saved,
    pub old: OldAccess,
    pub sync: Option<SyncState>,
}

pub(crate) struct SealedDraft {
    pub id: DraftId,
    /// The device id for which it was sealed
    pub device: DeviceId,
    /// In milliseconds since 1970
    pub saved_at: i64,
    pub sealed: Vec<u8>,
}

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
                remove(name)?;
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
        move_file(&new, path)?;
        mark_made(&lock)?;
        drop(lock);
        Self::open(path)
    }

    /// Opens the database, and brings the second copy up to date. A missing or damaged one never
    /// becomes an empty one: that would look as if the user had no vaults.
    ///
    /// # Errors
    ///
    /// `NoDatabase`, `LostDatabase`, `DamagedDatabase` or `NewerDatabase`.
    pub fn open(path: &Path) -> Result<Self, Error> {
        match Self::inspect(path, None)? {
            (store, true) => Ok(store),
            (_, false) => Err(Error::DamagedDatabase),
        }
    }

    /// Also says whether all of it can be read. `lock`: if the caller has it already.
    pub(crate) fn inspect(path: &Path, lock: Option<&fs::File>) -> Result<(Self, bool), Error> {
        if !exists(path)? {
            let had_one = fs::metadata(beside(path, ".lock")).is_ok_and(|lock| lock.len() > 0)
                || exists(&beside(path, ".copy"))?;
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
        let own = new_file().create(true).open(beside(path, ".lock"))?;
        if own.metadata()?.len() == 0 {
            if lock.is_none() {
                own.lock()?;
            }
            mark_made(lock.unwrap_or(&own))?;
        }
        drop(own);
        let mut store = Self {
            connection,
            path: path.to_owned(),
            behind: BTreeMap::new(),
            untold: BTreeMap::new(),
        };
        let is_whole = store.compare()?;
        Ok((store, is_whole))
    }

    /// Puts a damaged database aside, so that [`Store::create`] can make a new one. It is never
    /// deleted. What can still be read of its vaults is in the second copy then, and
    /// [`Client::unsettled`](crate::Client::unsettled) gives it. Drafts and earlier copies are lost, and
    /// the app has said so.
    ///
    /// # Errors
    ///
    /// `HasDatabase` if nothing is wrong with it. `Full` or `Unavailable` if it has a vault that could not
    /// be written into the second copy. And those of [`Store::open`] that say nothing about damage.
    pub fn set_aside(path: &Path) -> Result<(), Error> {
        let lock = new_file().create(true).open(beside(path, ".lock"))?;
        lock.lock()?;
        match Self::inspect(path, Some(&lock)) {
            Ok((_, true)) => return Err(Error::HasDatabase),
            Ok((store, false)) => {
                for (vault, error) in &store.behind {
                    match error {
                        Error::TwoStates => {}
                        Error::Full => return Err(Error::Full),
                        _ => return Err(Error::Unavailable),
                    }
                    // The second copy has another state, and keeps this one beside it.
                    let state = store.state(*vault)?;
                    let second = store.second()?;
                    let change = second.change()?;
                    Second::write_other(&change, &state)?;
                    change.commit()?;
                }
            }
            Err(Error::DamagedDatabase | Error::LostDatabase) => {}
            Err(error) => return Err(error),
        }
        // If this was cut off before, the database has its name already.
        let last = last_name(path)?;
        let is_cut_off = !exists(path)? && exists(&last)? && !exists(&beside(&last, "-wal"))?;
        let aside = if is_cut_off { last } else { free_name(path)? };
        // The database first. If this is cut off, `create` still refuses, and this can run again.
        for end in ["", "-wal", "-shm"] {
            move_file(&beside(path, end), &beside(&aside, end))?;
        }
        Ok(())
    }

    /// Reads all of it, and writes what the second copy lacks. `false` if something is damaged here.
    fn compare(&mut self) -> Result<bool, Error> {
        let mut is_whole = self
            .connection
            .query_row("PRAGMA quick_check(1)", [], |row| row.get::<_, String>(0))
            .is_ok_and(|answer| answer == "ok");
        let Ok(vaults) = self.vaults() else {
            return Ok(false);
        };
        self.check_second();
        for vault in vaults {
            if self.state(vault).is_ok() {
                self.copy_out(vault);
            } else {
                is_whole = false;
            }
        }
        Ok(is_whole)
    }

    /// As it is now: another process can have replaced it.
    pub(crate) fn second(&self) -> Result<Second, Error> {
        Second::open(&self.path, &Alone::wait(&self.path)?)
    }

    /// If something in the second copy is damaged, it gets a new one, with everything that can still be
    /// read.
    fn check_second(&mut self) {
        let Ok(alone) = Alone::wait(&self.path) else {
            return;
        };
        // Another process can have done it meanwhile.
        let old = Second::open(&self.path, &alone);
        let check = |second: &Second| {
            second.vaults()?.into_iter().try_for_each(|vault| {
                second.read(vault)?;
                second.others(vault)?;
                Ok(())
            })
        };
        if old.as_ref().map_or_else(|error| Err(*error), check) != Err(Error::DamagedDatabase) {
            return;
        }
        let (mut states, mut others) = (Vec::new(), Vec::new());
        let mut is_lost = false;
        match old
            .as_ref()
            .map_err(|error| *error)
            .and_then(|old| Ok((old, old.vaults()?)))
        {
            Ok((old, vaults)) => {
                for vault in vaults {
                    match old.others(vault) {
                        Ok(found) => others.extend(found),
                        Err(_) => is_lost = true,
                    }
                    // What the database has is enough, unless that is damaged too.
                    let is_known = matches!(old.digest(vault), Ok(Some(digest))
                        if self.knows(vault, &digest).unwrap_or(false));
                    if is_known && self.state(vault).is_ok() {
                        continue;
                    }
                    match old.read(vault) {
                        Ok(Some(state)) => states.push(state),
                        _ => is_lost = true,
                    }
                }
            }
            Err(_) => is_lost = true,
        }
        if is_lost {
            self.note(Note::SecondCopyDamaged);
        }
        for vault in self.vaults().unwrap_or_default() {
            if !states.iter().any(|state| state.vault == vault)
                && let Ok(state) = self.state(vault)
            {
                states.push(state);
            }
        }
        drop(old);
        // If this fails, the next save finds the damage again.
        let _ = Second::replace(&self.path, &alone, &states, &others);
    }

    /// What is saved here of a vault, if it is whole.
    pub(crate) fn state(&self, vault: VaultId) -> Result<State, Error> {
        State::read(&self.connection, vault)?.ok_or(Error::NoVault)
    }

    /// Whether the database has saved this state once.
    pub(crate) fn knows(&self, vault: VaultId, digest: &[u8; 32]) -> Result<bool, Error> {
        knows(&self.connection, vault, digest)
    }

    /// Writes what is saved now into the second copy, also of the vaults for which that failed before.
    /// What goes wrong is in `behind`.
    pub(crate) fn copy_out(&mut self, vault: VaultId) {
        self.behind.entry(vault).or_insert(Error::Unavailable);
        let all: Vec<_> = self.behind.keys().copied().collect();
        for vault in all {
            let mut done = self.try_copy_out(vault);
            if done == Err(Error::DamagedDatabase) {
                self.check_second();
                done = self.try_copy_out(vault);
            }
            match done {
                Ok(()) => self.behind.remove(&vault),
                Err(error) => self.behind.insert(vault, error),
            };
        }
    }

    fn try_copy_out(&self, vault: VaultId) -> Result<(), Error> {
        let alone = Alone::wait(&self.path)?;
        let second = Second::open(&self.path, &alone)?;
        // After the lock, so that it is never older than what is there. Damage here is not damage there.
        let here = self.state(vault).map_err(|_| Error::Unavailable)?;
        let there = second.digest(vault)?;
        if let Some(there) = there.filter(|there| *there != here.digest) {
            match self.knows(vault, &there) {
                Ok(true) => {}
                // If the list is damaged, nobody knows which is the newer one.
                Ok(false) | Err(Error::DamagedDatabase) => return Err(Error::TwoStates),
                Err(error) => return Err(error),
            }
        }
        let change = second.change()?;
        if there != Some(here.digest) {
            Second::write(&change, &here)?;
        }
        Second::drop_others(&change, vault)?;
        change.commit()?;
        drop(alone);
        // Nobody needs the ones before it any more. If this fails, the next one does it.
        let _ = self.connection.execute(
            "DELETE FROM sent WHERE vault = ?1
             AND id < (SELECT max(id) FROM sent WHERE vault = ?1 AND digest = ?2)",
            params![vault.0, here.digest],
        );
        Ok(())
    }

    /// The two states of a vault, if the second copy has one that the database does not know.
    pub(crate) fn two_states(&self, vault: VaultId) -> Result<Option<TwoStates>, Error> {
        look_for_two(&self.connection, &self.second()?, vault)
    }

    /// All vaults of which the second copy has a state that the database does not know.
    pub(crate) fn unsettled(&self) -> Result<Vec<TwoStates>, Error> {
        let second = self.second()?;
        let all = second.vaults()?.into_iter();
        all.filter_map(|vault| look_for_two(&self.connection, &second, vault).transpose())
            .collect()
    }

    /// After a new password or kit: nothing of what it replaced stays in the file or beside it. `false` if
    /// that failed, or if a damaged file was put aside once, which still has it.
    pub(crate) fn wipe(&self) -> bool {
        let busy = self
            .connection
            .query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |row| {
                row.get::<_, i64>(0)
            });
        let has_aside = |path: &Path| asides(path).map_or(true, |all| !all.is_empty());
        busy == Ok(0) && !has_aside(&self.path) && !has_aside(&beside(&self.path, ".copy"))
    }

    /// For the user, until they have read it. If it cannot be saved, this process says it all the same.
    pub(crate) fn note(&mut self, note: Note) {
        if add_note(&self.connection, note, 1).is_err() {
            self.untold.insert(note, 1);
        }
    }

    pub(crate) fn noted(&self, note: Note) -> i64 {
        let saved = self.connection.query_row(
            "SELECT number FROM note WHERE what = ?",
            [note.name()],
            |row| row.get(0),
        );
        let untold = self.untold.get(&note).copied();
        saved.unwrap_or(0).max(untold.unwrap_or(0))
    }

    pub(crate) fn forget_notes(&mut self) -> Result<(), Error> {
        self.connection.execute("DELETE FROM note", [])?;
        self.untold.clear();
        Ok(())
    }

    pub(crate) fn old_access(&self, vault: VaultId) -> Result<OldAccess, Error> {
        let found = self
            .connection
            .prepare("SELECT old_password, old_kit FROM vault WHERE id = ?")?
            .query_row([vault.0], |row| old_access(row, 0));
        found.optional()?.ok_or(Error::NoVault)
    }

    /// What is saved about kit and backup, and the revision to which it belongs.
    pub(crate) fn backup(&self, vault: VaultId) -> Result<(i64, Written), Error> {
        self.connection
            .prepare(
                "SELECT revision, saved_kit, backup_at, backup_kit, backup_mark FROM vault
                 WHERE id = ?",
            )?
            .query_row([vault.0], |row| {
                let written = Written {
                    saved_kit: row.get(1)?,
                    at: row.get(2)?,
                    kit: row.get(3)?,
                    mark: row.get(4)?,
                };
                Ok((row.get(0)?, written))
            })
            .optional()?
            .ok_or(Error::NoVault)
    }

    /// From the oldest to the newest.
    pub(crate) fn copies(&self, vault: VaultId) -> Result<Vec<EarlierCopy>, Error> {
        copies(&self.connection, vault)
    }

    pub(crate) fn copy(&self, vault: VaultId, copy: CopyId) -> Result<Vec<u8>, Error> {
        read_copy(&self.connection, vault, copy)
    }

    /// The ids of the saved vaults.
    pub(crate) fn vaults(&self) -> Result<Vec<VaultId>, Error> {
        let mut found = self
            .connection
            .prepare("SELECT id FROM vault ORDER BY rowid")?;
        let ids = found.query_map([], |row| row.get(0).map(VaultId))?;
        Ok(ids.collect::<Result<_, _>>()?)
    }

    /// Where the database is. The files beside it begin with its name.
    pub(crate) fn path(&self) -> &Path {
        &self.path
    }

    /// Begins a change. Until it ends, nobody else can begin one, so what it reads stays true.
    pub(crate) fn change(&mut self) -> Result<Change<'_>, Error> {
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)?;
        Ok(Change(transaction, &self.path))
    }

    pub(crate) fn is_removed(&self, vault: VaultId) -> Result<bool, Error> {
        is_removed(&self.connection, vault)
    }

    pub(crate) fn has(&self, vault: VaultId) -> Result<bool, Error> {
        has(&self.connection, vault)
    }

    /// `Removed` also for who still has the vault open.
    pub(crate) fn revision(&self, vault: VaultId) -> Result<i64, Error> {
        let found = self
            .connection
            .prepare("SELECT revision, removed_at IS NOT NULL FROM vault WHERE id = ?")?
            .query_row([vault.0], |row| Ok((row.get(0)?, row.get(1)?)))
            .optional()?;
        match found.ok_or(Error::NoVault)? {
            (_, true) => Err(Error::Removed),
            (revision, false) => Ok(revision),
        }
    }

    pub(crate) fn read(&self, vault: VaultId) -> Result<Kept, Error> {
        read(&self.connection, vault)
    }

    /// The newest first
    pub(crate) fn drafts(&self, vault: VaultId) -> Result<Vec<SealedDraft>, Error> {
        let mut found = self.connection.prepare(
            "SELECT id, device, saved_at, sealed FROM draft WHERE vault = ?
             ORDER BY saved_at DESC, rowid DESC",
        )?;
        let drafts = found.query_map([vault.0], |row| {
            Ok(SealedDraft {
                id: DraftId(row.get(0)?),
                device: DeviceId(row.get(1)?),
                saved_at: row.get(2)?,
                sealed: row.get(3)?,
            })
        })?;
        Ok(drafts.collect::<Result<_, _>>()?)
    }
}

/// One transaction. Nothing of it is kept without [`Change::commit`].
pub(crate) struct Change<'a>(Transaction<'a>, &'a Path);

impl Change<'_> {
    pub fn has(&self, vault: VaultId) -> Result<bool, Error> {
        has(&self.0, vault)
    }

    pub fn is_removed(&self, vault: VaultId) -> Result<bool, Error> {
        is_removed(&self.0, vault)
    }

    /// As [`Store::two_states`]. Nobody else can settle them until this ends.
    pub fn two_states(&self, vault: VaultId) -> Result<Option<TwoStates>, Error> {
        let second = Second::open(self.1, &Alone::wait(self.1)?)?;
        look_for_two(&self.0, &second, vault)
    }

    /// Nobody else writes the second copy meanwhile.
    pub fn with_second(
        &self,
        work: impl FnOnce(&Second) -> Result<(), Error>,
    ) -> Result<(), Error> {
        let alone = Alone::wait(self.1)?;
        work(&Second::open(self.1, &alone)?)
    }

    pub fn run(&self, sql: &str, values: impl rusqlite::Params) -> Result<(), Error> {
        self.count(sql, values).map(drop)
    }

    /// Gives how many rows it changed.
    pub fn count(&self, sql: &str, values: impl rusqlite::Params) -> Result<usize, Error> {
        Ok(self.0.execute(sql, values)?)
    }

    pub fn read(&self, vault: VaultId) -> Result<Kept, Error> {
        read(&self.0, vault)
    }

    pub fn state(&self, vault: VaultId) -> Result<Option<State>, Error> {
        State::read(&self.0, vault)
    }

    /// Saves a vault for a new device id: a new one, or in place of what is here. Drafts stay, and each
    /// has the id for which it was sealed.
    pub fn put(
        &self,
        vault: VaultId,
        device: DeviceId,
        secret: &SecretKey,
        saved: &Saved,
        now_ms: u64,
    ) -> Result<i64, Error> {
        if !self.has(vault)? {
            self.run("UPDATE numbers SET last = last + 1", [])?;
        }
        // If the vault was here before and erased, no revision of that time comes again.
        self.0.execute(
            "INSERT INTO vault
             (id, device, secret, number, revision, saved_at, digest, file, mark_file, mark, removed)
             VALUES (?, ?, ?, (SELECT last FROM numbers),
             (SELECT coalesce(max(seq), 0) FROM sqlite_sequence WHERE name = 'sent'),
             0, x'', x'', x'', 0, 0)
             ON CONFLICT (id) DO UPDATE SET device = excluded.device, secret = excluded.secret,
             backup_mark = NULL, backup_begun = NULL, finger_secret = NULL, finger_key = NULL,
             finger_lock = NULL, removed_at = NULL",
            params![vault.0, device.0, secret.as_bytes()],
        )?;
        self.save(vault, saved, now_ms)
    }

    /// The database knows this state from now on, so the second copy of it can be replaced.
    pub fn learn(&self, vault: VaultId, digest: &[u8; 32]) -> Result<(), Error> {
        self.0.execute(
            "INSERT INTO sent (vault, digest) VALUES (?, ?)",
            params![vault.0, digest],
        )?;
        Ok(())
    }

    /// Gives the new revision.
    pub fn save(&self, vault: VaultId, saved: &Saved, now_ms: u64) -> Result<i64, Error> {
        let Saved { file, state } = saved;
        let mark = match state.mark {
            UploadMark::None => 0,
            UploadMark::Started => 1,
            UploadMark::Finished => 2,
        };
        let finished = state.last_finished.as_ref();
        let digest = fingerprint(file);
        let revision = self.0.query_row(
            "UPDATE vault SET revision = revision + 1,
             saved_at = iif(digest = ?1, saved_at, ?2), digest = ?1, file = ?, mark_file = ?,
             mark = ?,
             removed = ?, finished_digest = ?, finished_at = ?, finished_repeats = ? WHERE id = ?
             RETURNING revision",
            params![
                digest,
                now_ms.cast_signed(),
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
        let revision = revision.optional()?.ok_or(Error::NoVault)?;
        self.learn(vault, &digest)?;
        Ok(revision)
    }

    pub fn add_copy(
        &self,
        vault: VaultId,
        file: &[u8],
        saved_at: i64,
        now_ms: u64,
        before: Option<Before>,
    ) -> Result<CopyId, Error> {
        let before = before.map(Before::name);
        self.0.execute(
            "INSERT INTO copy (vault, saved_at, kept_at, before, file) VALUES (?, ?, ?, ?, ?)",
            params![vault.0, saved_at, now_ms.cast_signed(), before, file],
        )?;
        Ok(CopyId(self.0.last_insert_rowid()))
    }

    pub fn save_sync(&self, vault: VaultId, sync: Option<&SyncState>) -> Result<(), Error> {
        let Some(sync) = sync else {
            self.0
                .execute("DELETE FROM sync WHERE vault = ?", [vault.0])?;
            return Ok(());
        };
        let state = serde_json::to_string(sync).map_err(|_| Error::Unavailable)?;
        self.0.execute(
            "INSERT OR REPLACE INTO sync (vault, state) VALUES (?, ?)",
            params![vault.0, state],
        )?;
        Ok(())
    }

    pub fn save_old_access(&self, vault: VaultId, old: OldAccess) -> Result<(), Error> {
        let [password, kit] = [old.password, old.kit].map(|copy| copy.map(|copy| copy.0));
        self.run(
            "UPDATE vault SET old_password = ?, old_kit = ? WHERE id = ?",
            params![password, kit, vault.0],
        )
    }

    /// For the user, until they have read it.
    pub fn note(&self, note: Note, number: i64) -> Result<(), Error> {
        add_note(&self.0, note, number)
    }

    /// From the oldest to the newest.
    pub fn copies(&self, vault: VaultId) -> Result<Vec<EarlierCopy>, Error> {
        copies(&self.0, vault)
    }

    pub fn copy(&self, vault: VaultId, copy: CopyId) -> Result<Vec<u8>, Error> {
        read_copy(&self.0, vault, copy)
    }

    pub fn write_copy(&self, copy: CopyId, file: &[u8]) -> Result<(), Error> {
        self.0.execute(
            "UPDATE copy SET file = ? WHERE id = ?",
            params![file, copy.0],
        )?;
        Ok(())
    }

    /// `NoCopy` if it is not there any more.
    pub fn drop_copy(&self, vault: VaultId, copy: CopyId) -> Result<(), Error> {
        let sql = "DELETE FROM copy WHERE vault = ? AND id = ?";
        match self.count(sql, params![vault.0, copy.0])? {
            0 => Err(Error::NoCopy),
            _ => Ok(()),
        }
    }

    pub fn save_kit(&self, vault: VaultId, kit: &str) -> Result<(), Error> {
        self.0.execute(
            "UPDATE vault SET saved_kit = ? WHERE id = ?",
            params![kit, vault.0],
        )?;
        Ok(())
    }

    pub fn save_backup(
        &self,
        vault: VaultId,
        at: i64,
        kit: Option<String>,
        mark: Option<Vec<u8>>,
    ) -> Result<(), Error> {
        self.0.execute(
            "UPDATE vault SET backup_at = ?, backup_kit = ?, backup_mark = ? WHERE id = ?",
            params![at, kit, mark, vault.0],
        )?;
        Ok(())
    }

    /// Another backup begins with this revision. Nobody knows whether the last one is still whole.
    pub fn begin_backup(&self, vault: VaultId, revision: i64) -> Result<(), Error> {
        self.0.execute(
            "UPDATE vault SET backup_mark = NULL, backup_begun = ? WHERE id = ?",
            params![revision, vault.0],
        )?;
        Ok(())
    }

    /// Whether it is the last one that began.
    pub fn is_last_backup(&self, vault: VaultId, revision: i64) -> Result<bool, Error> {
        let mut found = self
            .0
            .prepare("SELECT 1 FROM vault WHERE id = ? AND backup_begun = ?")?;
        Ok(found.exists(params![vault.0, revision])?)
    }

    pub fn drop_backup(&self, vault: VaultId) -> Result<(), Error> {
        self.0.execute(
            "UPDATE vault SET backup_at = NULL, backup_kit = NULL, backup_mark = NULL WHERE id = ?",
            [vault.0],
        )?;
        Ok(())
    }

    pub fn add_draft(&self, vault: VaultId, draft: &SealedDraft) -> Result<(), Error> {
        let SealedDraft {
            id,
            device,
            saved_at,
            sealed,
        } = draft;
        self.0.execute(
            "INSERT INTO draft (vault, id, device, saved_at, sealed) VALUES (?, ?, ?, ?, ?)",
            params![vault.0, id.0, device.0, saved_at, sealed],
        )?;
        Ok(())
    }

    /// `NoDraft` if it is not there any more.
    pub fn save_draft(&self, vault: VaultId, draft: &SealedDraft) -> Result<(), Error> {
        let SealedDraft {
            id,
            device,
            saved_at,
            sealed,
        } = draft;
        let saved = self.0.execute(
            "UPDATE draft SET device = ?, saved_at = ?, sealed = ? WHERE vault = ? AND id = ?",
            params![device.0, saved_at, sealed, vault.0, id.0],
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

fn look_for_two(
    connection: &Connection,
    second: &Second,
    vault: VaultId,
) -> Result<Option<TwoStates>, Error> {
    match second.digest(vault)? {
        Some(there) if !knows(connection, vault, &there)? => {}
        _ => return Ok(None),
    }
    let Some(copy) = second.read(vault)? else {
        return Ok(None);
    };
    let mut here = second.others(vault)?;
    if let Ok(Some(state)) = State::read(connection, vault) {
        here.push(state);
    }
    Ok(Some(TwoStates { vault, here, copy }))
}

fn knows(connection: &Connection, vault: VaultId, digest: &[u8; 32]) -> Result<bool, Error> {
    let mut found = connection.prepare("SELECT 1 FROM sent WHERE vault = ? AND digest = ?")?;
    Ok(found.exists(params![vault.0, digest])?)
}

fn has(connection: &Connection, vault: VaultId) -> Result<bool, Error> {
    let mut found = connection.prepare("SELECT 1 FROM vault WHERE id = ?")?;
    Ok(found.exists([vault.0])?)
}

fn is_removed(connection: &Connection, vault: VaultId) -> Result<bool, Error> {
    let mut found =
        connection.prepare("SELECT 1 FROM vault WHERE id = ? AND removed_at IS NOT NULL")?;
    Ok(found.exists([vault.0])?)
}

fn copies(connection: &Connection, vault: VaultId) -> Result<Vec<EarlierCopy>, Error> {
    let mut found = connection
        .prepare("SELECT id, saved_at, kept_at, before FROM copy WHERE vault = ? ORDER BY id")?;
    let copies = found.query_map([vault.0], |row| {
        let before: Option<String> = row.get(3)?;
        Ok(EarlierCopy {
            id: CopyId(row.get(0)?),
            saved_at_ms: row.get::<_, i64>(1)?.cast_unsigned(),
            kept_at_ms: row.get::<_, i64>(2)?.cast_unsigned(),
            before: Before::read(before.as_deref()),
        })
    })?;
    Ok(copies.collect::<Result<_, _>>()?)
}

fn read_copy(connection: &Connection, vault: VaultId, copy: CopyId) -> Result<Vec<u8>, Error> {
    connection
        .prepare("SELECT file FROM copy WHERE vault = ? AND id = ?")?
        .query_row(params![vault.0, copy.0], |row| row.get(0))
        .optional()?
        .ok_or(Error::NoCopy)
}

fn read(connection: &Connection, vault: VaultId) -> Result<Kept, Error> {
    connection
        .prepare(
            "SELECT device, secret, revision, file, mark_file, mark, removed, finished_digest,
             finished_at, finished_repeats, saved_at, old_password, old_kit, removed_at IS NOT NULL,
             state FROM vault LEFT JOIN sync ON sync.vault = vault.id WHERE id = ?",
        )?
        .query_row([vault.0], |row| Ok(kept(row)))
        .optional()?
        .ok_or(Error::NoVault)?
}

fn add_note(connection: &Connection, note: Note, number: i64) -> Result<(), Error> {
    connection.execute(
        "INSERT INTO note (what, number) VALUES (?, ?)
         ON CONFLICT (what) DO UPDATE SET number = number + excluded.number",
        params![note.name(), number],
    )?;
    Ok(())
}

/// From two columns that follow each other
fn old_access(row: &Row<'_>, first: usize) -> rusqlite::Result<OldAccess> {
    let copy = |column| Ok::<_, rusqlite::Error>(row.get::<_, Option<i64>>(column)?.map(CopyId));
    Ok(OldAccess {
        password: copy(first)?,
        kit: copy(first.saturating_add(1))?,
    })
}

fn kept(row: &Row<'_>) -> Result<Kept, Error> {
    if row.get(13)? {
        return Err(Error::Removed);
    }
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
        saved_at: row.get(10)?,
        old: old_access(row, 11)?,
        sync: match row.get::<_, Option<String>>(14)? {
            Some(state) => Some(serde_json::from_str(&state).map_err(|_| Error::DamagedDatabase)?),
            None => None,
        },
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
pub(crate) fn new_file() -> fs::OpenOptions {
    let mut options = fs::OpenOptions::new();
    options.write(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options
}

pub(crate) fn beside(path: &Path, end: &str) -> PathBuf {
    let mut name = OsString::from(path);
    name.push(end);
    name.into()
}

pub(crate) fn exists(path: &Path) -> Result<bool, Error> {
    Ok(fs::exists(path)?)
}

/// Nothing if there is none.
pub(crate) fn remove(path: &Path) -> Result<(), Error> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error.into()),
        _ => Ok(()),
    }
}

/// Nothing if there is none. The new name is still there after the power was cut.
pub(crate) fn move_file(from: &Path, to: &Path) -> Result<(), Error> {
    match fs::rename(from, to) {
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        moved => moved?,
    }
    #[cfg(unix)]
    fs::File::open(folder_of(to))?.sync_all()?;
    Ok(())
}

/// What SQLite has beside a database
pub(crate) const ENDS: [&str; 4] = ["", "-wal", "-shm", "-journal"];

const DAMAGED: &str = ".damaged-";

pub(crate) fn numbered(path: &Path, number: u32) -> PathBuf {
    beside(path, &format!("{DAMAGED}{number}"))
}

/// The numbers of the damaged files that were put aside, also of one of which only a part is left. The user can
/// have deleted any of them.
pub(crate) fn asides(path: &Path) -> Result<BTreeSet<u32>, Error> {
    let start = path.file_name().unwrap_or_default().to_string_lossy();
    let start = format!("{start}{DAMAGED}");
    let mut found = BTreeSet::new();
    for file in fs::read_dir(folder_of(path))? {
        let name = file?.file_name();
        let name = name.to_string_lossy();
        let number = name.strip_prefix(&*start).and_then(|rest| {
            let end = rest.find('-').unwrap_or(rest.len());
            let (number, end) = rest.split_at_checked(end)?;
            { number.parse::<u32>().ok() }.filter(|_| ENDS.contains(&end))
        });
        found.extend(number);
    }
    Ok(found)
}

/// For a damaged file. Nothing has this name yet.
pub(crate) fn free_name(path: &Path) -> Result<PathBuf, Error> {
    let last = asides(path)?.last().copied().unwrap_or(0);
    Ok(numbered(path, last.saturating_add(1)))
}

/// The name that the last damaged file got.
fn last_name(path: &Path) -> Result<PathBuf, Error> {
    Ok(numbered(path, asides(path)?.last().copied().unwrap_or(1)))
}

fn folder_of(path: &Path) -> &Path {
    let folder = path
        .parent()
        .filter(|folder| !folder.as_os_str().is_empty());
    folder.unwrap_or(Path::new("."))
}
