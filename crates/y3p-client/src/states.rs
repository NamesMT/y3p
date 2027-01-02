//! A vault with two different states: the database lost it or went back, and the second copy has another
//! one. Nothing of it opens until the user has chosen.

use y3p_core::{
    ClockReport, Credential, Env, Locks, NewDevice, OtherCopy, Restored, Vault, VaultId,
    read_header,
};
use zeroize::Zeroizing;

use crate::access::OldFiles;
use crate::second::State;
use crate::store::TwoStates;
use crate::{Client, Error, Typed};

/// A vault for which the user has to choose, before it opens: see [`Client::unsettled`].
pub struct Unsettled {
    pub vault: VaultId,
    /// What the database has, or what a damaged one still had. `None` if nothing can be read.
    pub here: Option<Saved>,
    /// What the second copy has.
    pub copy: Saved,
    old: OldFiles,
}

/// One saved state of such a vault.
pub struct Saved(State);

/// Both states are open, but only in memory. [`Client::keep_restored`] saves the one that the user takes.
pub struct BothStates {
    /// `None` also if this file does not open.
    pub here: Option<OpenState>,
    pub copy: Option<OpenState>,
}

pub struct OpenState {
    pub new: NewDevice,
    /// The names of the entries that are only in this state, or not the same in the other one.
    pub only_here: Vec<Zeroizing<String>>,
}

/// What is here of the vault of a backup
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Whose {
    /// Nothing, or only states of which the user still has to choose one: then the backup can take their place.
    New,
    /// The backup is only for [`Client::compare`].
    Here,
    /// The user can put it back first.
    Removed,
}

impl<E: Env> Client<E> {
    /// # Errors
    ///
    /// Those of the database.
    pub fn whose(&self, id: VaultId) -> Result<Whose, Error> {
        match self.store.is_removed(id)? {
            true => Ok(Whose::Removed),
            false if !self.store.has(id)? => Ok(Whose::New),
            false if matches!(self.store.two_states(id), Ok(Some(_))) => Ok(Whose::New),
            false => Ok(Whose::Here),
        }
    }

    /// The vaults for which the user has to choose: the database lost them, or went back to an older
    /// state. The user takes one of the states, or has a better backup.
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
            old: OldFiles::read(&self.store, vault),
        };
        Ok(found.map(unsettled).collect())
    }
}

impl Saved {
    /// When it was saved.
    pub fn saved_at_ms(&self) -> u64 {
        self.0.saved_at.cast_unsigned()
    }

    /// This device gets a new id, because nobody knows what it did after this state. Its name stays.
    fn open(
        &self,
        env: &mut dyn Env,
        credential: Credential<'_>,
    ) -> Result<NewDevice, y3p_core::Error> {
        let State { file, .. } = &self.0;
        let clock = ClockReport::default();
        let Restored::New(mut new) = Vault::restore_backup(env, file, credential, "", clock)?
        else {
            return Err(y3p_core::Error::NeedsNewerVersion);
        };
        let device = read_header(file)?.device;
        let devices = new.vault.devices();
        if let Some(old) = devices.iter().find(|old| old.id == device) {
            new.vault.rename_device(env, &old.name)?;
        }
        Ok(*new)
    }
}

impl Unsettled {
    /// Opens both with the password or the kit of one of them: the key of a vault never changes. Takes a
    /// second or two.
    ///
    /// # Errors
    ///
    /// Those of [`Vault::restore_backup`], and `NeedsNewerVersion` for a vault of a later version.
    pub fn open(&self, env: &mut impl Env, typed: Typed<'_>) -> Result<BothStates, Error> {
        let all = [Some(&self.copy), self.here.as_ref()];
        let mut first_error = None;
        for state in all.into_iter().flatten() {
            let credential = typed.credential(&state.0.secret);
            let with = (typed, credential);
            let opened = { &self.old }.open(env, self.vault, with, |env, credential| {
                state.open(env, credential)
            });
            match opened {
                Ok((opened, _)) => {
                    let key = Credential::Key(opened.vault.key());
                    let [copy, here] = all.map(|state| state?.open(env, key).ok());
                    return Ok(self.compared(typed, here, copy));
                }
                Err(error) => drop(first_error.get_or_insert(error)),
            }
        }
        Err(first_error.unwrap_or(y3p_core::Error::Damaged).into())
    }

    fn compared(
        &self,
        typed: Typed<'_>,
        here: Option<NewDevice>,
        copy: Option<NewDevice>,
    ) -> BothStates {
        let only = |of: &Option<NewDevice>, other: &Option<NewDevice>| match (of, other) {
            (Some(of), Some(other)) => self.names_only_in(typed, &of.vault, &other.vault),
            _ => Vec::new(),
        };
        let (only_here, only_copy) = (only(&here, &copy), only(&copy, &here));
        let open = |(new, only_here)| OpenState { new, only_here };
        BothStates {
            here: here.map(|new| open((new, only_here))),
            copy: copy.map(|new| open((new, only_copy))),
        }
    }

    /// The names of what `of` has and `other` does not have, or not so.
    fn names_only_in(&self, typed: Typed<'_>, of: &Vault, other: &Vault) -> Vec<Zeroizing<String>> {
        let copy = of.as_copy();
        let mut found = other.compare(&copy, Locks::default());
        if found == Err(y3p_core::Error::Locked) {
            let states = [Some(&self.copy), self.here.as_ref()].into_iter().flatten();
            let lock = states
                .filter_map(|state| {
                    let credential = typed.credential(&state.0.secret);
                    OtherCopy::open_lock(&state.0.file, credential).ok()
                })
                .next();
            let locks = Locks {
                here: lock.as_ref(),
                there: lock.as_ref(),
            };
            found = other.compare(&copy, locks);
        }
        let found = found.unwrap_or_default().into_iter();
        found.map(|difference| difference.there.name).collect()
    }
}
