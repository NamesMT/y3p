//! What this device keeps beside the contents of a vault, and its settings. None of it is in a backup.

use std::collections::BTreeMap;

use rusqlite::{OptionalExtension, params};
use y3p_core::{
    DeviceId, Env, LocalPurpose, Lock, SealedForPasskey, Vault, VaultId, open_local,
    open_with_passkey, seal_local,
};
use zeroize::Zeroizing;

use crate::client::{Asked, Closed, Opened};
use crate::copies::Note;
use crate::second::Second;
use crate::store::Change;
use crate::{Client, Error, Store};

/// A saved vault, as it can be named while it is locked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub id: VaultId,
    /// For "Vault 01"
    pub number: i64,
    /// Only if the user wants to see it
    pub name: Option<String>,
    /// How many wrong passwords were typed in a row
    pub tries: u32,
    /// When the master password was typed last, in milliseconds since 1970
    pub typed_at_ms: u64,
    pub has_fingerprint: bool,
    pub saved_at_ms: u64,
    /// The user removed it, and can still put it back.
    pub removed_at_ms: Option<u64>,
    /// What is known of the last backup without the keys
    pub backup: Option<BackupNote>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BackupNote {
    pub written_at_ms: u64,
    /// The kit that opens it. Without one, it opens only here.
    pub kit: Option<String>,
    /// The user has confirmed that kit.
    pub has_kit: bool,
    /// Nobody has begun to write over it since.
    pub is_whole: bool,
}

/// What a fingerprint gives: one secret for the vault, and one for the entries with the extra lock.
pub type FingerSecret = Zeroizing<[u8; 64]>;

/// For [`Client::keep_fingerprint`], once the system has sealed the secret of it.
pub struct NewFingerprint {
    /// The vault of the time when the password was asked for
    file: Vec<u8>,
    sealed: SealedForPasskey,
    secret: FingerSecret,
}

impl Asked {
    /// Only the current password can give lasting access, even while an earlier one still opens the vault.
    ///
    /// # Errors
    ///
    /// Those of the core, including `WrongCredential`.
    pub fn new_fingerprint(
        self,
        env: &mut impl Env,
        password: &str,
    ) -> Result<NewFingerprint, Error> {
        let typed = crate::Typed::Password(password);
        let approval = self.vault.approve(typed.credential(&self.secret), None)?;
        let mut secret = FingerSecret::new([0; 64]);
        env.fill_random(&mut *secret)?;
        let (first, second) = halves(&secret)?;
        let sealed = self.vault.seal_for_passkey(env, approval, first, second)?;
        Ok(NewFingerprint {
            file: self.file,
            sealed,
            secret,
        })
    }
}

impl NewFingerprint {
    /// The system seals it with a key that only a fingerprint frees.
    pub fn secret(&self) -> &FingerSecret {
        &self.secret
    }
}

fn halves(secret: &FingerSecret) -> Result<(&[u8; 32], &[u8; 32]), Error> {
    let (vault, lock) = secret
        .split_first_chunk()
        .ok_or(y3p_core::Error::InvalidValue)?;
    let lock = lock.first_chunk().ok_or(y3p_core::Error::InvalidValue)?;
    Ok((vault, lock))
}

impl Store {
    fn places(&self) -> Result<Vec<Place>, Error> {
        let mut found = self.connection.prepare(
            "SELECT id, number, shown_name, tries, typed_at, finger_secret IS NOT NULL, saved_at,
             removed_at, backup_at, backup_kit, coalesce(backup_kit = saved_kit, 0), backup_mark IS NOT NULL
             FROM vault ORDER BY number",
        )?;
        let places = found.query_map([], |row| {
            let backup = match row.get::<_, Option<i64>>(8)? {
                Some(at) => Some(BackupNote {
                    written_at_ms: at.cast_unsigned(),
                    kit: row.get(9)?,
                    has_kit: row.get(10)?,
                    is_whole: row.get(11)?,
                }),
                None => None,
            };
            Ok(Place {
                backup,
                id: VaultId(row.get(0)?),
                number: row.get(1)?,
                name: row.get(2)?,
                tries: row.get(3)?,
                typed_at_ms: row.get::<_, i64>(4)?.cast_unsigned(),
                has_fingerprint: row.get(5)?,
                saved_at_ms: row.get::<_, i64>(6)?.cast_unsigned(),
                removed_at_ms: row.get::<_, Option<i64>>(7)?.map(i64::cast_unsigned),
            })
        })?;
        Ok(places.collect::<Result<_, _>>()?)
    }

    /// A column that can be empty. Nothing of a vault that was removed.
    fn sealed(&self, id: VaultId, column: &str) -> Result<Option<Vec<u8>>, Error> {
        let found = self
            .connection
            .prepare(&format!(
                "SELECT {column} FROM vault WHERE id = ? AND removed_at IS NULL"
            ))?
            .query_row([id.0], |row| row.get(0));
        Ok(found.optional()?.flatten())
    }

    fn update(&self, id: VaultId, what: &str, value: impl rusqlite::ToSql) -> Result<(), Error> {
        let text = format!("UPDATE vault SET {what} WHERE id = ?");
        match self.connection.execute(&text, params![value, id.0])? {
            1 => Ok(()),
            _ => Err(Error::NoVault),
        }
    }
}

impl Change<'_> {
    /// If the name can be read while the vault is locked, it is always the one of now.
    pub fn follow_name(&self, vault: &Vault) -> Result<(), Error> {
        self.run(
            "UPDATE vault SET shown_name = ? WHERE id = ? AND shown_name IS NOT NULL",
            params![vault.name().as_str(), vault.id().0],
        )
    }

    /// See [`Client::came_back`].
    pub fn save_came_back(
        &self,
        vault: &Vault,
        env: &mut impl Env,
        devices: &[DeviceId],
    ) -> Result<(), Error> {
        let (id, device) = (vault.id(), vault.device());
        let known = vault.devices();
        let name = |id: &DeviceId| {
            let found = known.iter().find(|known| known.id == *id);
            // The separator is never part of one: a name is a line.
            found.map_or_else(String::new, |found| found.name.replace('\0', " "))
        };
        let names: Vec<_> = devices.iter().map(name).collect();
        let sealed = if names.is_empty() {
            None
        } else {
            let names = names.join("\0");
            let purpose = LocalPurpose::Draft;
            Some(seal_local(
                env,
                vault.key(),
                id,
                device,
                purpose,
                names.as_bytes(),
            )?)
        };
        self.run(
            "UPDATE vault SET came_back = ? WHERE id = ?",
            params![sealed, id.0],
        )
    }

    /// A new password ends it: the user would forget the new one, and whoever knew the old one could have added a
    /// finger of their own.
    pub fn drop_fingerprint(&self, id: VaultId) -> Result<(), Error> {
        self.run(
            "UPDATE vault SET finger_secret = NULL, finger_key = NULL, finger_lock = NULL WHERE id = ?",
            params![id.0],
        )
    }
}

impl<E: Env> Client<E> {
    /// All that are saved here but for those that the user removed, locked or open.
    ///
    /// # Errors
    ///
    /// Those of the database.
    pub fn vaults(&self) -> Result<Vec<VaultId>, Error> {
        let here = self.places()?.into_iter();
        let here = here.filter(|place| place.removed_at_ms.is_none());
        Ok(here.map(|place| place.id).collect())
    }

    /// All that are saved here, also those that the user removed.
    ///
    /// # Errors
    ///
    /// Those of the database.
    pub fn places(&self) -> Result<Vec<Place>, Error> {
        self.store.places()
    }

    /// The names of the devices that had been removed, and count again since this vault came from a backup or
    /// from another state: section 10 of merging. Until [`Client::came_back_read`].
    ///
    /// # Errors
    ///
    /// `NotOpen`, and those of the database.
    pub fn came_back(&self, id: VaultId) -> Result<Vec<String>, Error> {
        let vault = &self.open.get(&id).ok_or(Error::NotOpen)?.vault;
        let Some(sealed) = self.store.sealed(id, "came_back")? else {
            return Ok(Vec::new());
        };
        let names = open_local(
            vault.key(),
            id,
            vault.device(),
            LocalPurpose::Draft,
            &sealed,
        )?;
        let names = String::from_utf8_lossy(&names);
        Ok(names.split('\0').map(str::to_owned).collect())
    }

    /// # Errors
    ///
    /// Those of the database.
    pub fn came_back_read(&mut self, id: VaultId) -> Result<(), Error> {
        self.store.update(id, "came_back = ?", None::<Vec<u8>>)
    }

    /// What the user has chosen for this device. The app gives each its name and its form.
    ///
    /// # Errors
    ///
    /// Those of the database.
    pub fn settings(&self) -> Result<BTreeMap<String, String>, Error> {
        let mut found = self
            .store
            .connection
            .prepare("SELECT name, value FROM setting")?;
        let all = found.query_map([], |row| Ok((row.get(0)?, row.get(1)?)))?;
        Ok(all.collect::<Result<_, _>>()?)
    }

    /// Without a value, one is not chosen any more.
    ///
    /// # Errors
    ///
    /// Those of the database.
    pub fn save_settings(&mut self, all: &[(&str, Option<String>)]) -> Result<(), Error> {
        let change = self.store.change()?;
        for (name, value) in all {
            match value {
                Some(value) => change.run(
                    "INSERT OR REPLACE INTO setting (name, value) VALUES (?, ?)",
                    [name, value.as_str()],
                )?,
                None => change.run("DELETE FROM setting WHERE name = ?", [name])?,
            }
        }
        change.commit()
    }

    /// Whether the name can be read while the vault is locked.
    ///
    /// # Errors
    ///
    /// `NotOpen`, and those of the core and the database.
    pub fn show_name(&mut self, id: VaultId, is_shown: bool) -> Result<(), Error> {
        self.edit(id, |change, open, _, _| {
            let name = is_shown.then(|| open.vault.name());
            let name = name.as_ref().map(|name| name.as_str());
            change.run(
                "UPDATE vault SET shown_name = ? WHERE id = ?",
                params![name, id.0],
            )
        })
    }

    /// Somebody typed a wrong password or a right one.
    ///
    /// # Errors
    ///
    /// Those of the database.
    pub fn count_try(&mut self, id: VaultId, is_right: bool) -> Result<(), Error> {
        let what = if is_right {
            "tries = ? * 0"
        } else {
            "tries = tries + ?"
        };
        self.store.update(id, what, 1)
    }

    /// The user has just typed the master password.
    ///
    /// # Errors
    ///
    /// Those of the database.
    pub fn password_typed(&mut self, id: VaultId) -> Result<(), Error> {
        let now = self.env().now_ms().cast_signed();
        self.store.update(id, "typed_at = ?", now)
    }

    /// Takes a vault away. Nothing of it is deleted until [`Client::erase_vault`].
    ///
    /// # Errors
    ///
    /// Those of the database.
    pub fn remove_vault(&mut self, id: VaultId) -> Result<(), Error> {
        let now = self.env().now_ms().cast_signed();
        self.store.update(id, "removed_at = ?", now)?;
        self.lock(id);
        Ok(())
    }

    /// # Errors
    ///
    /// Those of the database.
    pub fn put_back_vault(&mut self, id: VaultId) -> Result<(), Error> {
        self.store.update(id, "removed_at = ?", None::<i64>)
    }

    /// Deletes a removed vault for good, with its second copy, earlier copies and drafts.
    ///
    /// # Errors
    ///
    /// `NoVault` if it is not there or not removed, and those of the database.
    pub fn erase_vault(&mut self, id: VaultId) -> Result<(), Error> {
        let change = self.store.change()?;
        change.erase(id)?;
        // First: a vault that only the second copy has would look lost. If this is cut off, all is still there.
        change.erase_second(id)?;
        change.commit()?;
        self.store.behind.remove(&id);
        if !self.store.wipe() {
            self.store.note(Note::OldAccessLeft);
        }
        Ok(())
    }

    /// `secret`: as the system has sealed it.
    ///
    /// # Errors
    ///
    /// `WrongCredential` if the vault got a new password meanwhile. `NotOpen`, and those of the core and the
    /// database.
    pub fn keep_fingerprint(
        &mut self,
        id: VaultId,
        new: &NewFingerprint,
        secret: &[u8],
    ) -> Result<(), Error> {
        self.edit(id, |change, open, _, _| {
            if open.vault.old_slots(&new.file)?.password {
                return Err(y3p_core::Error::WrongCredential.into());
            }
            change.run(
                "UPDATE vault SET finger_secret = ?, finger_key = ?, finger_lock = ? WHERE id = ?",
                params![secret, new.sealed.key, new.sealed.lock, id.0],
            )
        })
    }

    /// # Errors
    ///
    /// Those of the database.
    pub fn drop_fingerprint(&mut self, id: VaultId) -> Result<(), Error> {
        let change = self.store.change()?;
        change.drop_fingerprint(id)?;
        change.commit()
    }

    /// The secret as the system has sealed it, if a fingerprint opens this vault.
    ///
    /// # Errors
    ///
    /// Those of the database.
    pub fn fingerprint(&self, id: VaultId) -> Result<Option<Vec<u8>>, Error> {
        self.store.sealed(id, "finger_secret")
    }

    /// Opens a vault with what the fingerprint gave. Quick: nothing is hashed.
    ///
    /// # Errors
    ///
    /// `WrongCredential` if a new password ended it, and those of [`Client::closed`].
    pub fn open_with_fingerprint(
        &mut self,
        id: VaultId,
        secret: &FingerSecret,
    ) -> Result<(), Error> {
        let closed: Closed = self.closed(id)?;
        let sealed = self.store.sealed(id, "finger_key")?;
        let sealed = sealed.ok_or(y3p_core::Error::WrongCredential)?;
        let key = open_with_passkey(id, halves(secret)?.0, &sealed)?;
        let opened: Opened = closed.open_with_key(self.env(), &key)?;
        self.enter(opened)
    }

    /// The key of the entries with the extra lock, for one action.
    ///
    /// # Errors
    ///
    /// `NotOpen`, `WrongCredential` if a new password ended the fingerprint, and those of the database.
    pub fn lock_with_fingerprint(
        &mut self,
        id: VaultId,
        secret: &FingerSecret,
    ) -> Result<Lock, Error> {
        self.check_open(id)?;
        let sealed = self.store.sealed(id, "finger_lock")?;
        let sealed = sealed.ok_or(y3p_core::Error::WrongCredential)?;
        let (_, second) = halves(secret)?;
        self.read(id, |vault, _| vault.open_lock_with_passkey(second, &sealed))
    }
}

impl Change<'_> {
    fn erase(&self, id: VaultId) -> Result<(), Error> {
        let sql = "DELETE FROM vault WHERE id = ? AND removed_at IS NOT NULL";
        match self.count(sql, params![id.0])? {
            1 => Ok(()),
            _ => Err(Error::NoVault),
        }
    }

    fn erase_second(&self, id: VaultId) -> Result<(), Error> {
        self.with_second(|second| {
            let change = second.change()?;
            Second::drop_vault(&change, id)?;
            change.commit()?;
            Ok(())
        })
    }
}
