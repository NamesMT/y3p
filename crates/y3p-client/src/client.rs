//! The open vaults, and everything that changes them.

use std::collections::BTreeMap;
use std::fmt;

use y3p_core::crypto::RecoveryCode;
use y3p_core::{
    ClockReport, Credential, DeviceId, Env, LocalPurpose, NewDevice, NewKit, NewVault, Report,
    Vault, VaultId, open_local, read_header, seal_local,
};
use zeroize::Zeroizing;

use crate::store::Kept;
use crate::{Error, Store};

/// What the user types to open a vault.
#[derive(Clone, Copy)]
pub enum Typed<'a> {
    Password(&'a str),
    Kit(&'a RecoveryCode),
}

/// One form that is not saved.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct DraftId(pub [u8; 16]);

/// What is kept of a form. Only the app knows what the bytes mean.
pub struct Draft {
    pub id: DraftId,
    /// `None` if it cannot be read. It stays, until the user drops it.
    pub contents: Option<Zeroizing<Vec<u8>>>,
}

impl fmt::Debug for Draft {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Draft")
            .field("id", &self.id)
            .finish_non_exhaustive()
    }
}

/// A backup that was opened.
#[derive(Debug)]
pub enum Restored {
    /// It is saved and open.
    New {
        vault: VaultId,
        reports: Vec<Report>,
        /// See [`NewDevice::not_removed`]: the app names them.
        not_removed: Vec<DeviceId>,
    },
    /// It needs a later version, so it is only shown, and nothing is saved.
    ReadOnly(Box<Vault>),
}

struct Open {
    vault: Vault,
    /// Of what was saved when the vault was read or saved last. `None` while nobody knows whether
    /// that is what is in memory.
    revision: Option<i64>,
}

/// The vaults of this device. The app and its services share one in a process, so that locking
/// reaches all of them.
pub struct Client<E> {
    pub(crate) store: Store,
    env: E,
    open: BTreeMap<VaultId, Open>,
}

impl<E: Env> Client<E> {
    pub fn new(store: Store, env: E) -> Self {
        Self {
            store,
            env,
            open: BTreeMap::new(),
        }
    }

    /// All that are saved here, locked or open, from the oldest to the newest.
    ///
    /// # Errors
    ///
    /// Those of the database.
    pub fn vaults(&self) -> Result<Vec<VaultId>, Error> {
        self.store.vaults()
    }

    /// Makes a vault, and leaves it open. The kit opens it from now on, because it is saved.
    ///
    /// # Errors
    ///
    /// Those of [`Vault::create`] and of the database. Then there is no vault, except after
    /// `MaybeSaved`: one that is there then needs a new kit, because nobody has seen this one.
    pub fn create(&mut self, new: &NewVault<'_>) -> Result<(VaultId, Option<NewKit>), Error> {
        let (vault, kit) = Vault::create(&mut self.env, new, ClockReport::default())?;
        Ok((self.keep(vault)?, kit))
    }

    /// Restores a backup on this device, and leaves the vault open.
    ///
    /// # Errors
    ///
    /// Those of [`Vault::restore_backup`] and of the database. `HasVault` if the vault is here:
    /// a backup never replaces it.
    pub fn restore(
        &mut self,
        backup: &[u8],
        credential: Credential<'_>,
        device_name: &str,
    ) -> Result<Restored, Error> {
        let id = read_header(backup)?.vault;
        // Before the slow part. What counts is the look in `keep`.
        if self.store.vaults()?.contains(&id) {
            return Err(Error::HasVault(id));
        }
        let clock = ClockReport::default();
        match Vault::restore_backup(&mut self.env, backup, credential, device_name, clock)? {
            y3p_core::Restored::ReadOnly(vault) => Ok(Restored::ReadOnly(vault)),
            y3p_core::Restored::New(new) => {
                let NewDevice {
                    vault,
                    reports,
                    not_removed,
                    ..
                } = *new;
                Ok(Restored::New {
                    vault: self.keep(vault)?,
                    reports,
                    not_removed,
                })
            }
        }
    }

    /// Saves a vault that exists only in memory.
    fn keep(&mut self, mut vault: Vault) -> Result<VaultId, Error> {
        let id = vault.id();
        let change = self.store.change()?;
        if change.has(id)? {
            return Err(Error::HasVault(id));
        }
        let saved = vault.seal(&mut self.env, None)?;
        let revision = change.add(id, vault.device(), &vault.secret(), &saved)?;
        change.commit()?;
        vault.confirm_saved(&saved)?;
        let open = Open {
            vault,
            revision: Some(revision),
        };
        self.open.insert(id, open);
        Ok(id)
    }

    /// Opens a saved vault.
    ///
    /// # Errors
    ///
    /// Those of [`Vault::unlock`] and of the database.
    pub fn unlock(&mut self, id: VaultId, typed: Typed<'_>) -> Result<(), Error> {
        let kept = self.store.read(id)?;
        let credential = match typed {
            Typed::Password(password) => Credential::Password {
                password,
                secret: &kept.secret,
            },
            Typed::Kit(code) => Credential::Recovery(code),
        };
        let open = opened(&self.env, id, &kept, credential)?;
        self.open.insert(id, open);
        Ok(())
    }

    pub fn is_open(&self, id: VaultId) -> bool {
        self.open.contains_key(&id)
    }

    /// Wipes an open vault from memory.
    pub fn lock(&mut self, id: VaultId) {
        self.open.remove(&id);
    }

    pub fn lock_all(&mut self) {
        self.open.clear();
    }

    /// Reads something in an open vault, as it is saved now.
    ///
    /// # Errors
    ///
    /// What `look` gives, `NotOpen`, and those of the database.
    pub fn read<T>(
        &mut self,
        id: VaultId,
        look: impl FnOnce(&Vault, &E) -> Result<T, y3p_core::Error>,
    ) -> Result<T, Error> {
        let open = self.open.get_mut(&id).ok_or(Error::NotOpen)?;
        if open.revision != Some(self.store.revision(id)?) {
            open.follow(&self.env, id, &self.store.read(id)?)?;
        }
        Ok(look(&open.vault, &self.env)?)
    }

    /// Changes an open vault, and saves it: all of it, or nothing. `work` gets what is saved now,
    /// and nobody else can change that before it is over, so it must be quick and never wait for
    /// the user or a network.
    ///
    /// `draft`: the form that this saves. It goes in the same step. So if nobody knows whether a
    /// change was saved, for example because the process died, the draft says it: it is still
    /// there if not, and otherwise a second try gives `NoDraft`. Without one, the app looks at what
    /// is saved after `MaybeSaved`.
    ///
    /// # Errors
    ///
    /// What `work` gives, `NotOpen`, and those of the core and the database. Then nothing of it
    /// stays, also not in memory.
    pub fn change<T>(
        &mut self,
        id: VaultId,
        draft: Option<DraftId>,
        work: impl FnOnce(&mut Vault, &mut E) -> Result<T, y3p_core::Error>,
    ) -> Result<T, Error> {
        let open = self.open.get_mut(&id).ok_or(Error::NotOpen)?;
        let change = self.store.change()?;
        let kept = change.read(id)?;
        if open.revision != Some(kept.revision) {
            open.follow(&self.env, id, &kept)?;
        }
        // Until the end of this.
        open.revision = None;
        if let Some(draft) = draft {
            change.drop_draft(id, draft)?;
        }
        let given = work(&mut open.vault, &mut self.env)?;
        if open.vault.needs_saving() {
            let sealed = open.vault.seal(&mut self.env, Some(&kept.saved))?;
            let revision = change.save(id, &sealed)?;
            change.commit()?;
            open.vault.confirm_saved(&sealed)?;
            open.revision = Some(revision);
        } else {
            change.commit()?;
            open.revision = Some(kept.revision);
        }
        Ok(given)
    }

    /// Keeps what is in a new form. The app does this before it shows something that was generated
    /// or scanned, or saves the form.
    ///
    /// # Errors
    ///
    /// `NotOpen`, and those of the core and the database.
    pub fn add_draft(&mut self, id: VaultId, contents: &[u8]) -> Result<DraftId, Error> {
        let mut draft = [0; 16];
        self.env.fill_random(&mut draft)?;
        let draft = DraftId(draft);
        let (device, sealed) = self.seal_draft(id, contents)?;
        let change = self.store.change()?;
        change.add_draft(id, draft, device, &sealed)?;
        change.commit()?;
        Ok(draft)
    }

    /// Keeps what is in a form now, in place of what was there before.
    ///
    /// # Errors
    ///
    /// `NoDraft` once the form is saved or dropped: one that comes late must not bring it back, or
    /// the user saves it twice. `NotOpen`, and those of the core and the database.
    pub fn save_draft(
        &mut self,
        id: VaultId,
        draft: DraftId,
        contents: &[u8],
    ) -> Result<(), Error> {
        let (device, sealed) = self.seal_draft(id, contents)?;
        let change = self.store.change()?;
        change.save_draft(id, draft, device, &sealed)?;
        change.commit()
    }

    fn seal_draft(&mut self, id: VaultId, contents: &[u8]) -> Result<(DeviceId, Vec<u8>), Error> {
        let vault = &self.open.get(&id).ok_or(Error::NotOpen)?.vault;
        let (device, purpose) = (vault.device(), LocalPurpose::Draft);
        let sealed = seal_local(&mut self.env, vault.key(), id, device, purpose, contents)?;
        Ok((device, sealed))
    }

    /// The forms of an open vault that are not saved.
    ///
    /// # Errors
    ///
    /// `NotOpen`, and those of the database.
    pub fn drafts(&self, id: VaultId) -> Result<Vec<Draft>, Error> {
        let key = self.open.get(&id).ok_or(Error::NotOpen)?.vault.key();
        let drafts = self.store.drafts(id)?;
        let read =
            |device, sealed: &[u8]| open_local(key, id, device, LocalPurpose::Draft, sealed).ok();
        Ok(drafts
            .iter()
            .map(|(draft, device, sealed)| Draft {
                id: *draft,
                contents: read(*device, sealed),
            })
            .collect())
    }

    /// The user does not want it any more.
    ///
    /// # Errors
    ///
    /// `NoDraft`, and those of the database.
    pub fn drop_draft(&mut self, id: VaultId, draft: DraftId) -> Result<(), Error> {
        let change = self.store.change()?;
        change.drop_draft(id, draft)?;
        change.commit()
    }
}

impl Open {
    /// Another process was faster, or a change failed.
    fn follow(&mut self, env: &impl Env, id: VaultId, kept: &Kept) -> Result<(), Error> {
        *self = opened(env, id, kept, Credential::Key(self.vault.key()))?;
        Ok(())
    }
}

fn opened(
    env: &impl Env,
    id: VaultId,
    kept: &Kept,
    credential: Credential<'_>,
) -> Result<Open, Error> {
    let place = (id, kept.device);
    let vault = Vault::unlock(env, &kept.saved, place, credential, ClockReport::default())?;
    Ok(Open {
        vault,
        revision: Some(kept.revision),
    })
}
