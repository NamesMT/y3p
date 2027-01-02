//! Earlier copies of a vault on this device, and the copy that is left when the database is gone.

use std::collections::BTreeSet;

use y3p_core::{Env, Locks, Vault, VaultId};

use crate::access::{Known, OldAccess};
use crate::second::State;
use crate::store::{Change, Kept};
use crate::{Client, Error};

const HOUR: u64 = 3_600_000;
const DAY: u64 = 24 * HOUR;
const AGES: [u64; 3] = [HOUR, DAY, 7 * DAY];
const LAST: usize = 2;
/// For the ones from before something large
const LARGE_FOR: u64 = 30 * DAY;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct CopyId(pub i64);

/// An earlier file of a vault. It is only for [`Vault::open_copy`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct EarlierCopy {
    pub id: CopyId,
    /// When this file was saved.
    pub saved_at_ms: u64,
    /// When another one took its place.
    pub kept_at_ms: u64,
    pub before: Option<Before>,
}

/// Why an earlier copy is not from an ordinary save.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Before {
    /// Two states of the vault were found, and this is the one that was not taken. It can have
    /// something that is nowhere else.
    Damage,
    /// The user brought something back after it.
    Restore,
}

impl Before {
    pub(crate) fn name(self) -> &'static str {
        match self {
            Self::Damage => "damage",
            Self::Restore => "restore",
        }
    }

    pub(crate) fn read(name: Option<&str>) -> Option<Self> {
        let mut all = [Self::Damage, Self::Restore].into_iter();
        all.find(|before| name == Some(before.name()))
    }
}

/// What the user has to hear. It stays until they have read it, also if the app ends before.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Notes {
    /// Something is saved, but the second copy of it is not up to date. Each save tries again, and this
    /// ends when it is over.
    pub second_copy_failed: bool,
    /// The second copy was damaged, and perhaps had a vault that is nowhere else.
    pub second_copy_damaged: bool,
    /// So many earlier copies could not be written again for a new password or kit, and are gone.
    pub deleted_copies: i64,
    /// After a new password or kit, something on this device can still open with the old one: the
    /// second copy, what the system has not overwritten, or a damaged file that was put aside.
    pub old_access_left: bool,
}

/// The names of the notes that are saved
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Note {
    SecondCopyDamaged,
    DeletedCopies,
    OldAccessLeft,
}

impl Note {
    pub fn name(self) -> &'static str {
        match self {
            Self::SecondCopyDamaged => "secondCopyDamaged",
            Self::DeletedCopies => "deletedCopies",
            Self::OldAccessLeft => "oldAccessLeft",
        }
    }
}

/// Chooses which earlier copies stay: the last 2, and for each age the newest that is at least so
/// old. The oldest that is still younger stays too, because otherwise none would ever become a week
/// old. The last 2 from before something large stay for 30 days, and the last 2 states that were not taken
/// after damage whatever comes after them. `copies` are in the order in which they were replaced.
fn keep(copies: &[EarlierCopy], now: u64) -> BTreeSet<CopyId> {
    let last = copies.iter().rev().take(LAST);
    let newest = copies.iter().rev();
    let damaged = { newest.clone() }
        .filter(|copy| copy.before == Some(Before::Damage))
        .take(LAST);
    let is_new = |copy: &&EarlierCopy| now.saturating_sub(copy.kept_at_ms) <= LARGE_FOR;
    let large = newest
        .filter(|copy| copy.before == Some(Before::Restore))
        .filter(is_new)
        .take(LAST);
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
        .chain(large)
        .chain(by_age)
        .map(|copy| copy.id)
        .collect()
}

/// How a file was replaced, for [`keep_replaced`].
#[derive(Default)]
pub(crate) struct Replacing {
    pub known: Known,
    pub before: Option<Before>,
    /// The copy from which something came back. It stays this time, for a second look.
    pub source: Option<CopyId>,
}

/// Keeps the file that is replaced. If the password or the kit is another one now, all earlier copies get
/// it too, or the old one would still open them. But the last one that the user can surely open stays as it
/// is, until they have shown the new password or kit. Says whether there is a new one.
pub(crate) fn keep_replaced(
    change: &Change<'_>,
    vault: &Vault,
    env: &mut impl Env,
    replaced: &Kept,
    how: &Replacing,
) -> Result<bool, Error> {
    let id = vault.id();
    let now = env.now_ms();
    let (file, saved_at) = (&replaced.saved.file, replaced.saved_at);
    let changed = vault.old_slots(file)?;
    let mut old = replaced.old.without(how.known);
    let is_new_access = changed.password || changed.kit || old != replaced.old;
    let keeps_password = changed.password && !how.known.password && old.password.is_none();
    let keeps_kit = changed.kit && !how.known.kit && old.kit.is_none();
    let file = if is_new_access && !keeps_password && !keeps_kit {
        rewritten(vault, env, file)?
    } else {
        Some(file.clone())
    };
    let added = match file {
        Some(file) => Some(change.add_copy(id, &file, saved_at, now, how.before)?),
        None => {
            change.note(Note::DeletedCopies, 1)?;
            None
        }
    };
    if is_new_access {
        rewrite_all(change, vault, env, old, added)?;
        old.password = added.filter(|_| keeps_password).or(old.password);
        old.kit = added.filter(|_| keeps_kit).or(old.kit);
        change.save_old_access(id, old)?;
    }
    drop_old(change, id, now, |copy| {
        old.needs(copy) || how.source == Some(copy)
    })?;
    Ok(is_new_access)
}

/// Keeps the states that `vault` takes the place of, for a device that had two of them or lost one.
pub(crate) fn keep_damaged(
    change: &Change<'_>,
    vault: &Vault,
    env: &mut impl Env,
    states: &[State],
    old: OldAccess,
) -> Result<(), Error> {
    let id = vault.id();
    let now = env.now_ms();
    rewrite_all(change, vault, env, old, None)?;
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
            Some(file) => drop(change.add_copy(id, &file, *saved_at, now, Some(Before::Damage))?),
            None => change.note(Note::DeletedCopies, 1)?,
        }
    }
    drop_old(change, id, now, |copy| old.needs(copy))
}

/// All but those that `old` needs, and `but`.
pub(crate) fn rewrite_all(
    change: &Change<'_>,
    vault: &Vault,
    env: &mut impl Env,
    old: OldAccess,
    but: Option<CopyId>,
) -> Result<(), Error> {
    for EarlierCopy { id, .. } in change.copies(vault.id())? {
        if old.needs(id) || but == Some(id) {
            continue;
        }
        if let Some(file) = rewritten(vault, env, &change.copy(vault.id(), id)?)? {
            change.write_copy(id, &file)?;
        } else {
            change.drop_copy(vault.id(), id)?;
            change.note(Note::DeletedCopies, 1)?;
        }
    }
    Ok(())
}

fn drop_old(
    change: &Change<'_>,
    vault: VaultId,
    now: u64,
    is_needed: impl Fn(CopyId) -> bool,
) -> Result<(), Error> {
    let copies = change.copies(vault)?;
    let kept = keep(&copies, now);
    let mut old = { copies.iter() }.filter(|copy| !kept.contains(&copy.id) && !is_needed(copy.id));
    old.try_for_each(|copy| change.drop_copy(vault, copy.id))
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
    /// What to tell the user.
    pub fn notes(&self) -> Notes {
        let number = |note| self.store.noted(note);
        Notes {
            second_copy_failed: !self.store.behind.is_empty(),
            second_copy_damaged: number(Note::SecondCopyDamaged) > 0,
            deleted_copies: number(Note::DeletedCopies),
            old_access_left: number(Note::OldAccessLeft) > 0,
        }
    }

    /// The user has read them.
    ///
    /// # Errors
    ///
    /// Those of the database.
    pub fn notes_read(&mut self) -> Result<(), Error> {
        self.store.forget_notes()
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

    /// The user does not want this earlier copy any more.
    ///
    /// # Errors
    ///
    /// `NotConfirmed` as long as an old password or kit needs it. `NotOpen`, and those of the database.
    pub fn drop_copy(&mut self, id: VaultId, copy: CopyId) -> Result<(), Error> {
        self.edit(id, |change, _, _, kept| {
            if kept.old.needs(copy) {
                return Err(Error::NotConfirmed);
            }
            change.drop_copy(id, copy)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{Before, CopyId, DAY, EarlierCopy, HOUR, keep};

    fn copy(id: i64, saved_at_ms: u64, before: Option<Before>) -> EarlierCopy {
        EarlierCopy {
            id: CopyId(id),
            saved_at_ms,
            kept_at_ms: saved_at_ms,
            before,
        }
    }

    /// One save each 10 minutes for 30 days
    #[test]
    fn keeps_a_few_of_each_age() {
        let start = 1_000 * DAY;
        let mut copies = vec![copy(0, start, Some(Before::Damage))];
        for id in 1_u32..30 * 24 * 6 {
            let now = start + u64::from(id) * 600_000;
            copies.push(copy(id.into(), now, None));
            let kept = keep(&copies, now);
            copies.retain(|copy| kept.contains(&copy.id));
            assert!(copies.len() <= 9);
            assert_eq!(copies[0].before, Some(Before::Damage));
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
        let future = [1, 2, 3].map(|id| copy(id, 10 * DAY, None));
        let kept = keep(&future, DAY);
        assert_eq!(kept.into_iter().collect::<Vec<_>>(), [CopyId(2), CopyId(3)]);
    }

    #[test]
    fn keeps_what_was_before_something_large_for_30_days() {
        let large = |id| copy(id, DAY, Some(Before::Restore));
        let later = |id| copy(id, 2 * DAY, None);
        let copies = [large(1), large(2), large(3), later(4), later(5), later(6)];
        let kept = |now| keep(&copies, now).into_iter().map(|id| id.0);
        assert_eq!(kept(31 * DAY).collect::<Vec<_>>(), [2, 3, 4, 5, 6]);
        assert_eq!(kept(32 * DAY).collect::<Vec<_>>(), [4, 5, 6]);
    }
}
