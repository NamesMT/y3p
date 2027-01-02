//! After a new password or kit: `spec/merging.md`, section 7. The user may not have the new one, because
//! another device made it, or because the app ended before the new kit was on paper. So the last file that
//! opens with a known one stays as it is, and unlocks the vault too, until the user has shown the new one.
//! The password and the kit each have their own.

use y3p_core::{
    ClockReport, Credential, Env, KitKind, Saved, SavedState, Vault, VaultId, read_header,
};

use crate::client::Asked;
use crate::copies::rewrite_all;
use crate::store::{Change, Kept};
use crate::{Client, CopyId, Error, Store, Typed};

/// What the user has shown, or has just chosen.
#[derive(Clone, Copy, Default)]
pub(crate) struct Known {
    pub password: bool,
    pub kit: bool,
}

/// The earlier copies that are still needed to open the vault.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct OldAccess {
    pub password: Option<CopyId>,
    pub kit: Option<CopyId>,
}

impl OldAccess {
    pub fn needs(self, copy: CopyId) -> bool {
        [self.password, self.kit].contains(&Some(copy))
    }

    pub fn without(self, known: Known) -> Self {
        Self {
            password: self.password.filter(|_| !known.password),
            kit: self.kit.filter(|_| !known.kit),
        }
    }
}

/// What these copies have
#[derive(Default)]
pub(crate) struct OldFiles {
    password: Option<Vec<u8>>,
    kit: Option<Vec<u8>>,
}

impl OldFiles {
    /// One that cannot be read is no reason to keep the vault closed.
    pub fn read(store: &Store, id: VaultId) -> Self {
        let OldAccess { password, kit } = store.old_access(id).unwrap_or_default();
        let read = |copy: Option<CopyId>| copy.and_then(|copy| store.copy(id, copy).ok());
        Self {
            password: read(password),
            kit: read(kit),
        }
    }

    /// For what was typed and did not open the vault as it is now.
    pub fn of(&self, typed: Typed<'_>, error: y3p_core::Error) -> Option<&[u8]> {
        use y3p_core::Error::{NeedsNewerVersion, WrongCredential};
        // A later version can have changed the password.
        if !matches!(error, WrongCredential | NeedsNewerVersion) {
            return None;
        }
        match typed {
            Typed::Kit(_) => self.kit.as_deref(),
            Typed::Password(_) | Typed::StrictKit(..) => self.password.as_deref(),
        }
    }

    /// Calls `open` with what was typed. If only the file that is kept for it opens, then once more with the
    /// key from there, which never changes. Also says whether it was so.
    pub fn open<T>(
        &self,
        env: &mut impl Env,
        id: VaultId,
        (typed, credential): (Typed<'_>, Credential<'_>),
        mut open: impl FnMut(&mut dyn Env, Credential<'_>) -> Result<T, y3p_core::Error>,
    ) -> Result<(T, bool), y3p_core::Error> {
        let error = match open(env, credential) {
            Ok(opened) => return Ok((opened, false)),
            Err(error) => error,
        };
        let file = self.of(typed, error).ok_or(error)?;
        // Of the wrong password, the user hears what the vault of now says.
        let old = unlock_file(env, id, file, credential).map_err(|_| error)?;
        Ok((open(env, Credential::Key(old.key()))?, true))
    }
}

/// Opens a file of this vault that is not the one of now.
pub(crate) fn unlock_file(
    env: &dyn Env,
    id: VaultId,
    file: &[u8],
    credential: Credential<'_>,
) -> Result<Vault, y3p_core::Error> {
    // This device can have taken a new id since.
    let place = (id, read_header(file)?.device);
    let saved = Saved {
        file: file.to_vec(),
        state: SavedState::default(),
    };
    Vault::unlock(env, &saved, place, credential, ClockReport::default())
}

/// The user has just typed what opens the vault as it is now. See [`Client::confirm_access`].
pub struct Shown {
    /// The id of the kit
    kit: Option<String>,
    /// The revision that the password opened
    password: Option<i64>,
}

impl Shown {
    pub(crate) fn new(vault: &Vault, revision: i64, typed: Typed<'_>) -> Self {
        let kit = vault.kit().filter(|kit| match typed {
            Typed::Password(_) => false,
            Typed::Kit(_) => true,
            // It opens the vault also after a normal one took its place.
            Typed::StrictKit(..) => kit.kind == KitKind::Strict,
        });
        Self {
            kit: kit.map(|kit| kit.id.to_string()),
            password: (!matches!(typed, Typed::Kit(_))).then_some(revision),
        }
    }
}

/// The user knows these. So their old files open only as the vault does now, like all others but for those
/// that are still needed. Says whether there was something to do.
pub(crate) fn answer(
    change: &Change<'_>,
    vault: &Vault,
    env: &mut impl Env,
    kept: &Kept,
    known: Known,
) -> Result<bool, Error> {
    let left = kept.old.without(known);
    let has_changed = left != kept.old;
    if has_changed {
        change.save_old_access(vault.id(), left)?;
        rewrite_all(change, vault, env, left, None)?;
    }
    Ok(has_changed)
}

/// What still opens the vault although there is a new one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Pending {
    pub password: bool,
    pub kit: bool,
}

/// A kit that the user says they have, and that opens the vault on this device.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KitInHand {
    pub id: String,
    pub is_strict: bool,
}

impl Asked {
    /// As [`Asked::approve`], but an old password or kit is not enough.
    ///
    /// # Errors
    ///
    /// Those of [`Vault::approve`].
    pub fn show(&self, typed: Typed<'_>) -> Result<Shown, Error> {
        drop(self.vault.approve(typed.credential(&self.secret), None)?);
        Ok(Shown::new(&self.vault, self.revision, typed))
    }
}

impl<E: Env> Client<E> {
    /// # Errors
    ///
    /// `NotOpen`, and those of the database.
    pub fn pending(&self, id: VaultId) -> Result<Pending, Error> {
        self.check_open(id)?;
        let OldAccess { password, kit } = self.store.old_access(id)?;
        Ok(Pending {
            password: password.is_some(),
            kit: kit.is_some(),
        })
    }

    /// The kit that the user has. A newer one can be there that they have not confirmed.
    ///
    /// # Errors
    ///
    /// `NotOpen`, and those of the core and the database.
    pub fn kit_in_hand(&mut self, id: VaultId) -> Result<Option<KitInHand>, Error> {
        let is_pending = self.pending(id)?.kit;
        let (now, written) = self.written(id)?;
        Ok(written.saved_kit.map(|id| KitInHand {
            is_strict: match now {
                Some(now) if *now.id == *id => now.kind == KitKind::Strict,
                // A normal one works only as long as its file is here.
                _ => !is_pending,
            },
            id,
        }))
    }

    /// The old password or kit opens nothing on this device any more. `shown`: from [`Asked::show`].
    /// Unlocking does this by itself.
    ///
    /// # Errors
    ///
    /// `SavedSince` if the password can be another one again, and those of [`Client::confirm_kit`]. Then the
    /// old one goes on working.
    pub fn confirm_access(&mut self, id: VaultId, shown: &Shown) -> Result<(), Error> {
        if let Some(kit) = &shown.kit {
            self.confirm_kit(id, kit)?;
        }
        if let Some(revision) = shown.password {
            self.confirm_password(id, revision)?;
        }
        Ok(())
    }

    fn confirm_password(&mut self, id: VaultId, revision: i64) -> Result<(), Error> {
        let known = Known {
            password: true,
            kit: false,
        };
        let is_answered = self.edit(id, |change, open, env, kept| {
            if kept.old.password.is_some() && kept.revision != revision {
                return Err(Error::SavedSince);
            }
            answer(change, &open.vault, env, &kept, known)
        })?;
        if is_answered {
            self.wipe(id);
        }
        Ok(())
    }
}
