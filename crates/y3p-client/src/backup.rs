//! Backups: which file the user has, and what is not in it yet.

use y3p_core::{
    ChangedSince, EntryId, Env, KitInfo, KitKind, LocalPurpose, VaultId, open_local, seal_local,
};
use zeroize::Zeroizing;

use crate::access::{Known, answer};
use crate::{Client, Error};

/// A backup that is not written yet.
pub struct NewBackup {
    file: Vec<u8>,
    kit: Option<Zeroizing<String>>,
    /// The revision with which it began
    begun: i64,
}

impl NewBackup {
    /// What to write.
    pub fn file(&self) -> &[u8] {
        &self.file
    }
}

/// The last backup that the saved kit opens.
#[derive(Debug, PartialEq, Eq)]
pub struct Backup {
    pub written_at_ms: u64,
    /// What it does not have. `None` if nobody knows: a later backup was begun and perhaps written over it.
    pub missing: Option<ChangedSince>,
}

/// What a backup lacks, as the apps say it.
#[derive(Debug, PartialEq, Eq)]
pub enum Lacks {
    Unknown,
    /// These entries, and so many smaller changes
    Some(Vec<EntryId>, usize),
    Nothing,
}

/// So many small changes count, such as another name.
const MANY: usize = 20;

impl Backup {
    pub fn lacks(&self) -> Lacks {
        match &self.missing {
            None => Lacks::Unknown,
            Some(ChangedSince { important, others })
                if !important.is_empty() || *others >= MANY =>
            {
                Lacks::Some(important.clone(), *others)
            }
            Some(_) => Lacks::Nothing,
        }
    }
}

/// As the database has it.
pub(crate) struct Written {
    pub saved_kit: Option<String>,
    pub at: Option<i64>,
    pub kit: Option<String>,
    pub mark: Option<Vec<u8>>,
}

impl<E: Env> Client<E> {
    /// The user says that they have the kit with this id. The one before it opens nothing any more.
    ///
    /// # Errors
    ///
    /// `OtherKit` if the vault has another one now. `NotOpen`, and those of the core and the database.
    pub fn confirm_kit(&mut self, id: VaultId, kit: &str) -> Result<(), Error> {
        let known = Known {
            password: false,
            kit: true,
        };
        let is_answered = self.edit(id, |change, open, env, kept| {
            if open.vault.kit().is_none_or(|now| *now.id != *kit) {
                return Err(Error::OtherKit);
            }
            change.save_kit(id, kit)?;
            answer(change, &open.vault, env, &kept, known)
        })?;
        if is_answered {
            self.wipe(id);
        }
        Ok(())
    }

    /// Whether the user has the kit of an open vault.
    ///
    /// # Errors
    ///
    /// `NotOpen`, and those of the core and the database.
    pub fn has_kit(&mut self, id: VaultId) -> Result<bool, Error> {
        let (kit, Written { saved_kit, .. }) = self.written(id)?;
        Ok(kit.is_some_and(|kit| saved_kit.as_deref() == Some(&**kit.id)))
    }

    /// The kit of now, and what is saved about it and the backup, both of the same moment.
    pub(crate) fn written(&mut self, id: VaultId) -> Result<(Option<KitInfo>, Written), Error> {
        loop {
            let (revision, written) = self.store.backup(id)?;
            let kit = self.read(id, |vault, _| Ok(vault.kit()))?;
            let now = self.open.get(&id).and_then(|open| open.revision);
            // Another process can save in between.
            if now == Some(revision) {
                return Ok((kit, written));
            }
        }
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
            let begun = change.save(id, &kept.saved, env.now_ms())?;
            open.revision = Some(begun);
            change.begin_backup(id, begun)?;
            Ok(NewBackup {
                begun,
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
            let is_other = old.kit || kit.map(|kit| kit.id) != new.kit;
            if read != new.file || is_other || (is_strict && old.password) {
                return Err(Error::NoBackup);
            }
            let mark = Zeroizing::new(vault.mark_of(&new.file)?);
            let purpose = LocalPurpose::Draft;
            let mark = seal_local(env, vault.key(), id, kept.device, purpose, &mark)?;
            // One that began later can be written over this one.
            let is_last = change.is_last_backup(id, new.begun)?;
            let kit = new.kit.as_ref().map(|kit| kit.to_string());
            let mark = is_last.then_some(mark);
            change.save_backup(id, env.now_ms().cast_signed(), kit, mark)
        })
    }

    /// `None` if there is none that the user can open with the kit that they have.
    ///
    /// # Errors
    ///
    /// `NotOpen`, and those of the core and the database.
    pub fn backup(&mut self, id: VaultId) -> Result<Option<Backup>, Error> {
        let (now, written) = self.written(id)?;
        let now = now.map(|kit| kit.id.to_string());
        let Written { at, kit, mark, .. } = written;
        let Some(at) = at else {
            return Ok(None);
        };
        if now.is_none() || written.saved_kit != now || kit != now {
            return Ok(None);
        }
        self.read(id, |vault, _| {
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
