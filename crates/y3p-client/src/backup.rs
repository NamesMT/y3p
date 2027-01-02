//! Backups: which file the user has, and what is not in it yet.

use y3p_core::{ChangedSince, Env, KitKind, LocalPurpose, VaultId, open_local, seal_local};
use zeroize::Zeroizing;

use crate::{Client, Error};

/// A backup that is not written yet.
pub struct NewBackup {
    /// What to write.
    pub file: Vec<u8>,
    kit: Option<Zeroizing<String>>,
}

/// The last backup that the saved kit opens.
#[derive(Debug, PartialEq, Eq)]
pub struct Backup {
    pub written_at_ms: u64,
    /// What it does not have. `None` if nobody knows: a later backup was begun and perhaps written over it.
    pub missing: Option<ChangedSince>,
}

/// As the database has it.
pub(crate) struct Written {
    pub at: i64,
    pub kit: Option<String>,
    pub mark: Option<Vec<u8>>,
}

impl<E: Env> Client<E> {
    /// The user says that they have the kit with this id.
    ///
    /// # Errors
    ///
    /// `OtherKit` if the vault has another one now. `NotOpen`, and those of the core and the database.
    pub fn confirm_kit(&mut self, id: VaultId, kit: &str) -> Result<(), Error> {
        self.edit(id, |change, open, _, _| {
            if open.vault.kit().is_none_or(|now| *now.id != *kit) {
                return Err(Error::OtherKit);
            }
            change.save_kit(id, kit)
        })
    }

    /// Whether the user has the kit of an open vault.
    ///
    /// # Errors
    ///
    /// `NotOpen`, and those of the core and the database.
    pub fn has_kit(&mut self, id: VaultId) -> Result<bool, Error> {
        let kit = self.read(id, |vault, _| Ok(vault.kit()))?;
        let saved = self.store.saved_kit(id)?;
        Ok(kit.is_some_and(|kit| saved.as_deref() == Some(&*kit.id)))
    }

    /// Begins a backup, once the user has chosen where. That can be the place of the last one, which
    /// counts only after [`Client::finish_backup`] then.
    ///
    /// # Errors
    ///
    /// `NotOpen`, and those of the core and the database.
    pub fn start_backup(&mut self, id: VaultId) -> Result<NewBackup, Error> {
        self.edit(id, |change, open, env, mut kept| {
            kept.saved.state = if open.vault.is_read_only() {
                kept.saved.exported()
            } else {
                open.vault.export_started(&kept.saved)?
            };
            open.revision = Some(change.save(id, &kept.saved, env.now_ms())?);
            change.doubt_backup(id)?;
            Ok(NewBackup {
                kit: open.vault.kit().map(|kit| kit.id),
                file: kept.saved.file,
            })
        })
    }

    /// The backup is written. `read` is what the place gives now.
    ///
    /// # Errors
    ///
    /// `NoBackup` if that is another file, or if it does not open any more as the vault does, because
    /// the password or the kit was changed meanwhile. `NotOpen`, and those of the core and the database.
    pub fn finish_backup(
        &mut self,
        id: VaultId,
        new: &NewBackup,
        read: &[u8],
    ) -> Result<(), Error> {
        self.edit(id, |change, open, env, kept| {
            let vault = &open.vault;
            let old = vault.old_slots(&new.file)?;
            let kit = vault.kit();
            let is_strict = kit.as_ref().is_some_and(|kit| kit.kind == KitKind::Strict);
            if read != new.file || kit.map(|kit| kit.id) != new.kit || (is_strict && old.password) {
                return Err(Error::NoBackup);
            }
            let mark = Zeroizing::new(vault.mark_of(&new.file)?);
            let purpose = LocalPurpose::Draft;
            let mark = seal_local(env, vault.key(), id, kept.device, purpose, &mark)?;
            let written = Written {
                at: env.now_ms().cast_signed(),
                kit: new.kit.as_ref().map(|kit| kit.to_string()),
                mark: Some(mark),
            };
            change.save_backup(id, &written)
        })
    }

    /// `None` if there is none that the user can open with the kit that they have.
    ///
    /// # Errors
    ///
    /// `NotOpen`, and those of the core and the database.
    pub fn backup(&mut self, id: VaultId) -> Result<Option<Backup>, Error> {
        if !self.has_kit(id)? {
            return Ok(None);
        }
        let Some(Written { at, kit, mark }) = self.store.backup(id)? else {
            return Ok(None);
        };
        self.read(id, |vault, _| {
            if vault.kit().map(|kit| kit.id.to_string()) != kit {
                return Ok(None);
            }
            let missing = mark.and_then(|mark| {
                let purpose = LocalPurpose::Draft;
                let mark = open_local(vault.key(), id, vault.device(), purpose, &mark).ok()?;
                vault.changed_since(&mark).ok()
            });
            Ok(Some(Backup {
                written_at_ms: at.cast_unsigned(),
                missing,
            }))
        })
    }
}
