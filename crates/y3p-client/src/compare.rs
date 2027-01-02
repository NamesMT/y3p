//! What another copy of an open vault has that the vault does not: an earlier copy, or a backup. And bringing
//! it back.

use std::collections::BTreeSet;

use y3p_core::{
    Difference, EntryId, Env, FieldName, Lock, Locks, OtherCopy, Pick, RevealedVersion, Vault,
    VaultId,
};

use crate::copies::{Before, EarlierCopy, Replacing};
use crate::store::Change;
use crate::{Client, CopyId, Error};

/// An open copy beside the vault as it was then. It is only in memory, and the app drops it with the page and
/// with each lock.
pub struct Comparison {
    vault: VaultId,
    source: Option<CopyId>,
    copy: OtherCopy,
    differences: Vec<Difference>,
    /// For the entries with the extra lock
    lock: Option<Lock>,
    revision: Option<i64>,
}

/// What the user wants back of one difference.
pub struct Picked {
    pub entry: EntryId,
    /// Places in `fields` of the difference, or nothing for the whole entry
    pub fields: Option<Vec<usize>>,
}

impl Comparison {
    pub fn vault(&self) -> VaultId {
        self.vault
    }

    pub fn copy(&self) -> &OtherCopy {
        &self.copy
    }

    pub fn differences(&self) -> &[Difference] {
        &self.differences
    }

    fn difference(&self, entry: EntryId) -> Result<&Difference, Error> {
        let found = self.differences.iter().find(|found| found.id == entry);
        Ok(found.ok_or(y3p_core::Error::NotFound)?)
    }

    fn locks(&self) -> Locks<'_> {
        // It is the same vault, so it has the same key.
        Locks {
            here: self.lock.as_ref(),
            there: self.lock.as_ref(),
        }
    }

    /// The value of a secret in the copy.
    ///
    /// # Errors
    ///
    /// `NotFound` if this field is no secret, and those of the core.
    pub fn there(&self, entry: EntryId, field: usize) -> Result<RevealedVersion, Error> {
        let difference = self.difference(entry)?;
        let field = difference.fields.get(field);
        let field = field.ok_or(y3p_core::Error::NotFound)?;
        let FieldName::Secret(name) = field.field else {
            return Err(y3p_core::Error::NotFound.into());
        };
        let versions = match &self.lock {
            Some(lock) => self.copy.reveal_locked(&lock.entry(entry), name),
            None => self.copy.reveal(entry, name),
        };
        let mut versions = versions?.into_iter();
        let found = versions.find(|version| Some(version.stamp) == field.version);
        Ok(found.ok_or(y3p_core::Error::NotFound)?)
    }
}

impl<E: Env> Client<E> {
    /// Compares an open vault with an earlier copy of it (`source`), or with a backup.
    ///
    /// # Errors
    ///
    /// `Locked` if one of the two has an entry with the extra lock: then the key comes from an
    /// [`Approval`](y3p_core::Approval). `NotOpen`, those of [`Vault::open_copy`], and those of the database.
    pub fn compare(
        &mut self,
        id: VaultId,
        file: &[u8],
        source: Option<CopyId>,
        lock: Option<Lock>,
    ) -> Result<Comparison, Error> {
        let locks = Locks {
            here: lock.as_ref(),
            there: lock.as_ref(),
        };
        let (copy, differences) = self.read(id, |vault, _| {
            let copy = vault.open_copy(file)?;
            let differences = vault.compare(&copy, locks)?;
            Ok((copy, differences))
        })?;
        Ok(Comparison {
            vault: id,
            source,
            copy,
            differences,
            lock,
            revision: self.open.get(&id).and_then(|open| open.revision),
        })
    }

    /// The value that the vault has now in the place of this one. Nothing if it has none.
    ///
    /// # Errors
    ///
    /// As [`Comparison::there`], and those of [`Client::read`].
    pub fn here(
        &mut self,
        comparison: &Comparison,
        entry: EntryId,
        field: usize,
    ) -> Result<Option<RevealedVersion>, Error> {
        let field = comparison.difference(entry)?.fields.get(field);
        let Some(FieldName::Secret(field)) = field.map(|field| &field.field) else {
            return Err(y3p_core::Error::NotFound.into());
        };
        let versions = self.read(comparison.vault, |vault, _| match &comparison.lock {
            Some(lock) => vault.reveal_locked(&lock.entry(entry), *field),
            None => vault.reveal(entry, *field),
        })?;
        Ok(versions.into_iter().find(|version| version.current))
    }

    /// Writes the picked values as new edits. The vault of before stays as an earlier copy for 30 days. Gives
    /// how many earlier copies still have a secret without the extra lock that it has here now.
    ///
    /// # Errors
    ///
    /// `SavedSince` if the vault is another one than in the comparison, and those of [`Vault::bring_back`] and
    /// of the database. Then nothing came back.
    pub fn bring_back(
        &mut self,
        comparison: &Comparison,
        picked: &[Picked],
    ) -> Result<usize, Error> {
        let pick = |picked: &Picked| {
            let difference = comparison.difference(picked.entry)?;
            let field = |place: &usize| {
                let field = difference.fields.get(*place);
                let field = field.ok_or(y3p_core::Error::NotFound)?;
                Ok::<_, Error>((field.field.clone(), field.version))
            };
            let fields = picked.fields.as_ref();
            let fields = fields.map(|places| places.iter().map(field).collect());
            Ok::<_, Error>(Pick {
                id: picked.entry,
                fields: fields.transpose()?,
            })
        };
        let picks: Vec<_> = picked.iter().map(pick).collect::<Result<_, _>>()?;
        let how = Replacing {
            before: Some(Before::Restore),
            source: comparison.source,
            ..Replacing::default()
        };
        let revision = comparison.revision.ok_or(Error::SavedSince)?;
        let id = comparison.vault;
        let sealed: Vec<_> = self.change_at(id, Some(revision), None, &how, |vault, env| {
            let before = whole(vault);
            vault.bring_back(env, &comparison.copy, &picks, comparison.locks())?;
            Ok(whole(vault).difference(&before).copied().collect())
        })?;
        match &comparison.lock {
            Some(lock) => self.seal_copies(id, lock, &sealed),
            None => Ok(0),
        }
    }

    /// `spec/lock.md`, section 4: an entry got the extra lock, and the earlier copies still have its secrets
    /// without it. Gives how many could not be sealed.
    fn seal_copies(&mut self, id: VaultId, lock: &Lock, ids: &[EntryId]) -> Result<usize, Error> {
        if ids.is_empty() {
            return Ok(0);
        }
        let unsealed = self.edit(id, |change, open, env, _| {
            seal_copies(change, &open.vault, env, lock, ids)
        });
        self.wipe(id);
        unsealed
    }
}

/// The entries with the extra lock on every secret
fn whole(vault: &Vault) -> BTreeSet<EntryId> {
    let list = vault.list().into_iter();
    list.filter(|entry| entry.locked && !entry.partly_locked)
        .map(|entry| entry.id)
        .collect()
}

fn seal_copies(
    change: &Change<'_>,
    vault: &Vault,
    env: &mut impl Env,
    lock: &Lock,
    ids: &[EntryId],
) -> Result<usize, Error> {
    let keys: Vec<_> = ids.iter().map(|id| lock.entry(*id)).collect();
    let keys: Vec<_> = keys.iter().collect();
    let mut unsealed: usize = 0;
    for EarlierCopy { id, .. } in change.copies(vault.id())? {
        match vault.seal_copy(env, &keys, &change.copy(vault.id(), id)?) {
            Ok(Some(file)) => change.write_copy(id, &file)?,
            Ok(None) => {}
            Err(y3p_core::Error::RandomFailed) => {
                return Err(y3p_core::Error::RandomFailed.into());
            }
            // It stays: it can be the only one that has something.
            Err(_) => unsealed = unsealed.saturating_add(1),
        }
    }
    Ok(unsealed)
}
