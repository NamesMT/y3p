//! Earlier copies of a vault on this device, and the copy that is left when the database is gone.

use std::collections::BTreeSet;

use y3p_core::{
    ClockReport, Credential, Env, Locks, NewDevice, OldSlots, Restored, Vault, VaultId, read_header,
};

use crate::second::State;
use crate::store::{Change, Kept, OldAccess, TwoStates};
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

/// What the user has to hear after the start and after something was saved.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Notes {
    /// Something is saved, but the second copy of it is not up to date. Each save tries again.
    pub second_copy_failed: bool,
    /// The second copy was damaged, and perhaps had a vault that is nowhere else.
    pub second_copy_damaged: bool,
    /// So many earlier copies could not be written again for a new password or kit, and are gone.
    pub deleted_copies: usize,
    /// After a new password or kit, something on this device can still open with the old one: the
    /// second copy, what the system has not overwritten, or a damaged file that was put aside.
    pub old_access_left: bool,
}

/// A vault for which the user has to choose, before it opens: see [`Client::unsettled`].
pub struct Unsettled {
    pub vault: VaultId,
    /// What the database has, or what a damaged one still had. `None` if nothing can be read.
    pub here: Option<Saved>,
    /// What the second copy has.
    pub copy: Saved,
}

/// One saved state of such a vault.
pub struct Saved(State);

/// Chooses which earlier copies stay: the last 2, and for each age the newest that is at least so
/// old. The oldest that is still younger stays too, because otherwise none would ever become a week
/// old. The last 2 states that were not taken after damage stay whatever comes after them. `copies`
/// are in the order in which they were replaced.
fn keep(copies: &[EarlierCopy], now: u64) -> BTreeSet<CopyId> {
    let last = copies.iter().rev().take(LAST);
    let damaged = copies.iter().rev().filter(|copy| copy.is_damage).take(LAST);
    // None from the future: the clock went back.
    let aged = || {
        copies.iter().filter_map(|copy| {
            let age = now.checked_sub(copy.saved_at_ms)?;
            Some((age, copy))
        })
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

/// Keeps the file that is replaced. If the password or the kit is another one now (`new_access`), all
/// earlier copies get it too, or the old one would still open them. Gives how many are gone because
/// that failed.
///
/// If another device changed it, the user may not know the new one. Then the copies stay as they are,
/// and this file is the one that the old one still opens, unless there is one already: the user may
/// know only the first.
pub(crate) fn keep_replaced(
    change: &Change<'_>,
    vault: &Vault,
    env: &mut impl Env,
    replaced: &Kept,
    new_access: OldSlots,
    is_from_others: bool,
) -> Result<usize, Error> {
    let id = vault.id();
    let mut deleted = 0;
    let mut file = Some(replaced.saved.file.clone());
    let mut old = replaced.old_access;
    let OldSlots { password, kit } = new_access;
    if (password || kit) && !is_from_others {
        old.password = old.password.filter(|_| !password);
        old.kit = old.kit.filter(|_| !kit);
        deleted = rewrite_all(change, vault, env, old)?;
        file = rewritten(vault, env, &replaced.saved.file)?;
    }
    match file {
        Some(file) => {
            let copy = change.add_copy(id, &file, replaced.saved_at, false)?;
            if is_from_others {
                old.password = old.password.or(password.then_some(copy));
                old.kit = old.kit.or(kit.then_some(copy));
            }
        }
        None => deleted = deleted.saturating_add(1),
    }
    if old != replaced.old_access {
        change.save_old_access(id, old)?;
    }
    drop_old(change, id, env.now_ms(), old)?;
    Ok(deleted)
}

/// Keeps the states that `vault` takes the place of, for a device that had two of them or lost one.
/// Gives how many earlier copies are gone.
pub(crate) fn keep_damaged(
    change: &Change<'_>,
    vault: &Vault,
    env: &mut impl Env,
    states: &[State],
) -> Result<usize, Error> {
    let id = vault.id();
    // What is typed now opened one of these states, or a file of the same vault.
    let old = OldAccess::default();
    change.save_old_access(id, old)?;
    let mut deleted = rewrite_all(change, vault, env, old)?;
    for State { file, saved_at, .. } in states {
        // It is the one that was taken.
        let is_same = vault
            .open_copy(file)
            .and_then(|copy| vault.compare(&copy, Locks::default()))
            .is_ok_and(|differences| differences.is_empty());
        if is_same {
            continue;
        }
        match rewritten(vault, env, file)? {
            Some(file) => drop(change.add_copy(id, &file, *saved_at, true)?),
            None => deleted = deleted.saturating_add(1),
        }
    }
    drop_old(change, id, env.now_ms(), old)?;
    Ok(deleted)
}

/// But for those that the old password or kit still has to open.
fn rewrite_all(
    change: &Change<'_>,
    vault: &Vault,
    env: &mut impl Env,
    old: OldAccess,
) -> Result<usize, Error> {
    let mut deleted: usize = 0;
    for EarlierCopy { id, .. } in change.copies(vault.id())? {
        if old.has(id) {
            continue;
        }
        if let Some(file) = rewritten(vault, env, &change.copy(vault.id(), id)?)? {
            change.write_copy(id, &file)?;
        } else {
            change.drop_copy(id)?;
            deleted = deleted.saturating_add(1);
        }
    }
    Ok(deleted)
}

/// The user knows the new password or has the new kit. Gives how many copies are gone.
pub(crate) fn end_old_access(
    change: &Change<'_>,
    vault: &Vault,
    env: &mut impl Env,
    left: OldAccess,
) -> Result<usize, Error> {
    change.save_old_access(vault.id(), left)?;
    rewrite_all(change, vault, env, left)
}

fn drop_old(
    change: &Change<'_>,
    vault: VaultId,
    now: u64,
    old_access: OldAccess,
) -> Result<(), Error> {
    let copies = change.copies(vault)?;
    let kept = keep(&copies, now);
    let mut old = copies
        .iter()
        .filter(|copy| !kept.contains(&copy.id) && !old_access.has(copy.id));
    old.try_for_each(|copy| change.drop_copy(copy.id))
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
    /// What to tell the user. Each is said once, but for `second_copy_failed`, which ends when it is
    /// over.
    pub fn take_notes(&mut self) -> Notes {
        let notes = std::mem::take(&mut self.notes);
        Notes {
            second_copy_failed: !self.store.behind.is_empty(),
            second_copy_damaged: std::mem::take(&mut self.store.is_copy_damaged),
            ..notes
        }
    }

    /// The earlier copies of an open vault, from the oldest to the newest.
    ///
    /// # Errors
    ///
    /// `NotOpen`, and those of the database.
    pub fn copies(&self, id: VaultId) -> Result<Vec<EarlierCopy>, Error> {
        self.check_open(id)?;
        self.store.copies(id)
    }

    /// For [`Vault::open_copy`].
    ///
    /// # Errors
    ///
    /// `NotOpen`, `NoCopy` if it is not there any more, and those of the database.
    pub fn copy(&self, id: VaultId, copy: CopyId) -> Result<Vec<u8>, Error> {
        self.check_open(id)?;
        self.store.copy(id, copy)
    }

    /// The vaults for which the user has to choose: the database lost them, or went back to an older
    /// state. The app asks at the start, also if there is no vault at all. The user takes one of the
    /// states with [`Saved::open`], or has a better backup. [`Client::keep`] ends it.
    ///
    /// # Errors
    ///
    /// Why the second copy cannot be read: then there can be some that nobody knows of.
    pub fn unsettled(&self) -> Result<Vec<Unsettled>, Error> {
        let found = self.store.unsettled()?.into_iter();
        let unsettled = |TwoStates { vault, here, copy }| Unsettled {
            vault,
            here: here.into_iter().next_back().map(Saved),
            copy: Saved(copy),
        };
        Ok(found.map(unsettled).collect())
    }
}

impl Saved {
    /// When it was saved.
    pub fn saved_at_ms(&self) -> u64 {
        self.0.saved_at.cast_unsigned()
    }

    /// Takes about a second. The vault is only in memory then: [`Client::keep`] saves it. This device
    /// gets a new id, because nobody knows what it did after this state. Its name stays.
    ///
    /// # Errors
    ///
    /// Those of [`Vault::restore_backup`], and `NeedsNewerVersion` for a vault of a later version.
    pub fn open(&self, env: &mut impl Env, typed: Typed<'_>) -> Result<NewDevice, Error> {
        let State { file, secret, .. } = &self.0;
        let credential = match typed {
            Typed::Password(password) => Credential::Password { password, secret },
            Typed::Kit(code) => Credential::Recovery(code),
        };
        let clock = ClockReport::default();
        let Restored::New(mut new) = Vault::restore_backup(env, file, credential, "", clock)?
        else {
            return Err(y3p_core::Error::NeedsNewerVersion.into());
        };
        let device = read_header(file)?.device;
        let devices = new.vault.devices();
        if let Some(old) = devices.iter().find(|old| old.id == device) {
            new.vault.rename_device(env, &old.name)?;
        }
        Ok(*new)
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
