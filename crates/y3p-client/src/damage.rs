//! A database that is damaged or gone: what is left of each vault, and the files that were put aside.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use y3p_core::VaultId;

use crate::second::{Alone, Second};
use crate::store::{ENDS, asides, beside, numbered, remove};
use crate::{Error, Store};

/// What the user has to know before a new database is made.
#[derive(Debug, PartialEq, Eq)]
pub struct Damage {
    /// Otherwise nobody knows whether there were other vaults.
    pub is_list_whole: bool,
    pub vaults: Vec<DamagedVault>,
}

#[derive(Debug, PartialEq, Eq)]
pub struct DamagedVault {
    pub id: VaultId,
    /// As in [`VaultPlace`](crate::VaultPlace), if it can be read
    pub number: Option<i64>,
    pub name: Option<String>,
    pub fate: Fate,
    /// An old password or kit still opens it here, but not any more after that.
    pub loses_old_access: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fate {
    /// Of this time. All of it is there, or nobody knows better.
    Kept { saved_at_ms: u64 },
    /// What was saved after this time is lost.
    LacksLast { saved_at_ms: u64 },
    /// Nothing of it can be read.
    Lost,
}

/// A file that was put aside because it was damaged, with what belongs to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DamagedFile {
    /// It was the second copy, and not the database.
    pub is_copy: bool,
    pub number: u32,
    pub bytes: u64,
    /// When something was written to it last
    pub changed_at_ms: u64,
}

impl Store {
    /// What is left of each vault if the database is damaged or gone. First writes what can be read into the
    /// second copy, as each start does.
    ///
    /// # Errors
    ///
    /// `HasDatabase` if nothing is wrong, and those of [`Store::open`] that say nothing about damage.
    pub fn damage(path: &Path) -> Result<Damage, Error> {
        let store = match Self::inspect(path, None) {
            Ok((_, true)) => return Err(Error::HasDatabase),
            Ok((store, false)) => Some(store),
            Err(Error::DamagedDatabase | Error::LostDatabase) => None,
            Err(error) => return Err(error),
        };
        let second = Second::open(path, &Alone::wait(path)?)?;
        let known = store.as_ref().map(Self::vaults);
        let is_list_whole = matches!(known, Some(Ok(_)));
        let mut ids = known.and_then(Result::ok).unwrap_or_default();
        for id in second.vaults()? {
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        let vault = |id| {
            let there = second.read(id).ok().flatten();
            let here = store.as_ref().map(|store| store.remains(id));
            let here = here.unwrap_or_default();
            let fate = match there {
                // It can have both states: then the user chooses after that.
                _ if here.is_whole => Fate::Kept {
                    saved_at_ms: here.saved_at_ms,
                },
                Some(there) => {
                    let saved_at_ms = there.saved_at.cast_unsigned();
                    let is_same = here.digest.is_none_or(|digest| digest == there.digest);
                    // One that the database did not know can be a newer one.
                    let is_old = { store.as_ref() }
                        .is_some_and(|store| store.knows(id, &there.digest) != Ok(false));
                    if is_old && !is_same {
                        Fate::LacksLast { saved_at_ms }
                    } else {
                        Fate::Kept { saved_at_ms }
                    }
                }
                None => Fate::Lost,
            };
            DamagedVault {
                id,
                number: here.number,
                name: here.name,
                fate,
                loses_old_access: here.has_old_access,
            }
        };
        Ok(Damage {
            is_list_whole,
            vaults: ids.into_iter().map(vault).collect(),
        })
    }

    /// What can still be read of a vault in a damaged database.
    fn remains(&self, id: VaultId) -> Remains {
        let row = self.connection.query_row(
            "SELECT digest, number, shown_name, saved_at FROM vault WHERE id = ?",
            [id.0],
            |row| {
                Ok(Remains {
                    digest: row.get(0)?,
                    number: row.get(1)?,
                    name: row.get(2)?,
                    saved_at_ms: row.get::<_, i64>(3)?.cast_unsigned(),
                    ..Remains::default()
                })
            },
        );
        let old = self.old_access(id).unwrap_or_default();
        Remains {
            is_whole: self.state(id).is_ok(),
            has_old_access: old.password.is_some() || old.kit.is_some(),
            ..row.unwrap_or_default()
        }
    }
}

/// What a damaged database still says of a vault
#[derive(Default)]
struct Remains {
    digest: Option<[u8; 32]>,
    number: Option<i64>,
    name: Option<String>,
    saved_at_ms: u64,
    is_whole: bool,
    has_old_access: bool,
}

/// The files that were put aside beside the database at `path`. They stay until the user deletes them: a person
/// who knows more may still get something out of them, but so can whoever has an old password.
///
/// # Errors
///
/// Those of the system.
pub fn damaged_files(path: &Path) -> Result<Vec<DamagedFile>, Error> {
    let mut all = Vec::new();
    for is_copy in [false, true] {
        for number in asides(&name(path, is_copy))? {
            let parts = parts(path, is_copy, number);
            let parts = parts.iter().filter_map(|part| fs::metadata(part).ok());
            let mut file = DamagedFile {
                is_copy,
                number,
                bytes: 0,
                changed_at_ms: 0,
            };
            for part in parts {
                file.bytes = file.bytes.saturating_add(part.len());
                let changed = part.modified().ok();
                let since = changed.and_then(|time| time.duration_since(UNIX_EPOCH).ok());
                let since = since.and_then(|since| u64::try_from(since.as_millis()).ok());
                file.changed_at_ms = file.changed_at_ms.max(since.unwrap_or(0));
            }
            all.push(file);
        }
    }
    Ok(all)
}

fn name(path: &Path, is_copy: bool) -> PathBuf {
    beside(path, if is_copy { ".copy" } else { "" })
}

/// With what SQLite had beside it
fn parts(path: &Path, is_copy: bool, number: u32) -> [PathBuf; 4] {
    let name = numbered(&name(path, is_copy), number);
    ENDS.map(|end| beside(&name, end))
}

/// Deletes one of them for good.
///
/// # Errors
///
/// Those of the system.
pub fn drop_damaged_file(path: &Path, is_copy: bool, number: u32) -> Result<(), Error> {
    let parts = parts(path, is_copy, number);
    parts.iter().try_for_each(|part| remove(part))
}
