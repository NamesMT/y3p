//! Earlier copies of a vault on this device, and the copy that is left when the database is gone.

use std::collections::BTreeSet;

use y3p_core::{ClockReport, Credential, Env, NewDevice, OldSlots, Restored, Vault, VaultId};

use crate::second::Copied;
use crate::store::{Change, Kept};
use crate::{Client, Error, Typed};

const HOUR: u64 = 3_600_000;
const DAY: u64 = 24 * HOUR;
const AGES: [u64; 3] = [HOUR, DAY, 7 * DAY];
const LAST: usize = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct CopyId(pub i64);

/// An earlier file of a vault. It is only for [`Vault::open_copy`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EarlierCopy {
    pub id: CopyId,
    /// When this file was saved.
    pub saved_at_ms: u64,
    /// Two states of the vault were found, and this is the one that was not taken. It can have
    /// something that is nowhere else.
    pub is_damage: bool,
}

/// What the user has to hear after something was saved.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Notes {
    /// The vault is saved, but its second copy is not up to date: it can still have an old password,
    /// for example. The next save or start tries again.
    pub second_copy_failed: bool,
    /// So many earlier copies could not be written again for a new password or kit, and are gone.
    pub deleted_copies: usize,
}

/// A vault that only the second copy has. See [`Client::lost`].
pub struct Lost(Copied);

/// Chooses which earlier copies stay: the last 2, and for each age the newest that is at least so
/// old. The oldest that is still younger stays too, because otherwise none would ever become a week
/// old. The last 2 states that were not taken after damage stay whatever comes after them. `copies`
/// are in the order in which they were replaced.
fn keep(copies: &[EarlierCopy], now: u64) -> BTreeSet<CopyId> {
    let last = copies.iter().rev().take(LAST);
    let damaged = copies.iter().rev().filter(|copy| copy.is_damage).take(LAST);
    // None from the future: the clock went back.
    let aged = || {
        let age = |copy| now.checked_sub(EarlierCopy::saved_at(copy));
        copies
            .iter()
            .filter_map(move |copy| age(copy).map(|age| (age, copy)))
    };
    let by_age = AGES.iter().flat_map(|limit| {
        let old = aged().filter(|(age, _)| age >= limit);
        let young = aged().filter(|(age, _)| age < limit);
        [
            old.min_by_key(|(age, _)| *age),
            young.max_by_key(|(age, _)| *age),
        ]
    });
    let by_age = by_age.flatten().map(|(_, copy)| copy);
    last.chain(damaged)
        .chain(by_age)
        .map(|copy| copy.id)
        .collect()
}

impl EarlierCopy {
    fn saved_at(&self) -> u64 {
        self.saved_at_ms
    }
}

/// Keeps the file that is replaced. If the password or the kit is another one now, all earlier copies
/// get it too, or the old one would still open them. Gives how many are gone because that failed.
pub(crate) fn keep_replaced(
    change: &Change<'_>,
    vault: &Vault,
    env: &mut impl Env,
    replaced: &Kept,
    old: OldSlots,
) -> Result<usize, Error> {
    let id = vault.id();
    let now = env.now_ms();
    let mut deleted: usize = 0;
    change.add_copy(id, &replaced.saved.file, replaced.saved_at, false)?;
    let copies = change.copies(id)?;
    let kept = keep(&copies, now);
    for EarlierCopy { id: copy, .. } in copies {
        if !kept.contains(&copy) {
            change.drop_copy(copy)?;
        } else if old.password || old.kit {
            if let Some(file) = rewritten(vault, env, &change.copy(id, copy)?)? {
                change.write_copy(copy, &file)?;
            } else {
                change.drop_copy(copy)?;
                deleted = deleted.saturating_add(1);
            }
        }
    }
    Ok(deleted)
}

/// `None` if this file cannot be written again.
fn rewritten(vault: &Vault, env: &mut impl Env, file: &[u8]) -> Result<Option<Vec<u8>>, Error> {
    use y3p_core::Error::{Damaged, NeedsNewerVersion, TooLarge, UnknownFormat, WrongPlace};
    match vault.rewrite_copy(env, file) {
        Ok(file) => Ok(Some(file)),
        Err(Damaged | NeedsNewerVersion | TooLarge | UnknownFormat | WrongPlace) => Ok(None),
        Err(error) => Err(error.into()),
    }
}

impl<E: Env> Client<E> {
    /// What to tell the user after the last saves. It is said once.
    pub fn take_notes(&mut self) -> Notes {
        std::mem::take(&mut self.notes)
    }

    /// The earlier copies of an open vault, from the oldest to the newest.
    ///
    /// # Errors
    ///
    /// `NotOpen`, and those of the database.
    pub fn copies(&mut self, id: VaultId) -> Result<Vec<EarlierCopy>, Error> {
        if !self.is_open(id) {
            return Err(Error::NotOpen);
        }
        self.store.change()?.copies(id)
    }

    /// For [`Vault::open_copy`].
    ///
    /// # Errors
    ///
    /// `NotOpen`, `NoCopy` if it is not there any more, and those of the database.
    pub fn copy(&mut self, id: VaultId, copy: CopyId) -> Result<Vec<u8>, Error> {
        if !self.is_open(id) {
            return Err(Error::NotOpen);
        }
        self.store.change()?.copy(id, copy)
    }

    /// The vaults that only the second copy has: the database was lost or damaged. The app says so, and
    /// the user opens each of them with [`Lost::open`], or has a backup that is newer.
    ///
    /// # Errors
    ///
    /// Those of the database.
    pub fn lost(&self) -> Result<Vec<Lost>, Error> {
        Ok(self.store.lost()?.into_iter().map(Lost).collect())
    }
}

impl Lost {
    pub fn vault(&self) -> VaultId {
        self.0.id
    }

    /// When it was saved.
    pub fn saved_at_ms(&self) -> u64 {
        self.0.saved_at.cast_unsigned()
    }

    /// Takes about a second. The vault is only in memory then: [`Client::keep`] saves it. This
    /// device gets a new id, because nobody knows what it saved after this copy.
    ///
    /// # Errors
    ///
    /// Those of [`Vault::restore_backup`], and `NeedsNewerVersion` for a vault of a later version.
    pub fn open(
        &self,
        env: &mut impl Env,
        typed: Typed<'_>,
        device_name: &str,
    ) -> Result<NewDevice, Error> {
        let credential = match typed {
            Typed::Password(password) => Credential::Password {
                password,
                secret: &self.0.secret,
            },
            Typed::Kit(code) => Credential::Recovery(code),
        };
        let clock = ClockReport::default();
        match Vault::restore_backup(env, &self.0.file, credential, device_name, clock)? {
            Restored::New(new) => Ok(*new),
            Restored::ReadOnly(_) => Err(y3p_core::Error::NeedsNewerVersion.into()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{CopyId, DAY, EarlierCopy, HOUR, keep};

    fn copy(id: i64, saved_at_ms: u64, is_damage: bool) -> EarlierCopy {
        EarlierCopy {
            id: CopyId(id),
            saved_at_ms,
            is_damage,
        }
    }

    /// One save each 10 minutes for 30 days
    #[test]
    fn keeps_a_few_of_each_age() {
        let start = 1_000 * DAY;
        let mut copies = vec![copy(0, start, true)];
        for id in 1_u32..30 * 24 * 6 {
            let now = start + u64::from(id) * 600_000;
            copies.push(copy(id.into(), now, false));
            let kept = keep(&copies, now);
            copies.retain(|copy| kept.contains(&copy.id));
            assert!(copies.len() <= 9);
            assert!(copies[0].is_damage);
            let ages = copies[1..].iter().map(|copy| now - copy.saved_at_ms);
            let ages = ages.collect::<Vec<_>>();
            let has = |from, to| ages.iter().any(|age| (from..=to).contains(age));
            assert!(has(0, 0));
            let since = now - start;
            assert!(since <= 2 * HOUR || has(HOUR, 2 * HOUR));
            assert!(since <= 2 * DAY || has(DAY, 2 * DAY));
            assert!(since <= 14 * DAY || has(7 * DAY, 14 * DAY));
        }
    }

    #[test]
    fn keeps_the_last_ones_whatever_the_clock_says() {
        let future = [1, 2, 3].map(|id| copy(id, 10 * DAY, false));
        let kept = keep(&future, DAY);
        assert_eq!(kept.into_iter().collect::<Vec<_>>(), [CopyId(2), CopyId(3)]);
    }
}
