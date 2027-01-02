//! The open vaults, and everything that changes them.

use std::collections::BTreeMap;
use std::fmt;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use y3p_core::crypto::{HashSetting, RecoveryCode, SecretKey, VaultKey};
use y3p_core::{
    Approval, ClockReport, Credential, DeviceId, Env, KitKind, LocalPurpose, NewDevice, Saved,
    Vault, VaultId, open_local, seal_local,
};
use zeroize::Zeroizing;

use crate::access::{Known, OldFiles, Shown};
use crate::copies::{Note, Replacing, keep_damaged, keep_replaced};
use crate::store::{Change, Kept, SealedDraft, TwoStates};
use crate::{Error, Place, Saving, Sent, Store, SyncState};

/// What the user types to open a vault.
#[derive(Clone, Copy)]
pub enum Typed<'a> {
    Password(&'a str),
    Kit(&'a RecoveryCode),
    /// A strict kit, and the password
    StrictKit(&'a SecretKey, &'a str),
}

/// One form that is not saved.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct DraftId(pub [u8; 16]);

/// What is kept of a form. `form.rs` knows what the bytes mean.
pub struct Draft {
    pub id: DraftId,
    /// In milliseconds since 1970
    pub saved_at_ms: u64,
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

/// A vault that is saved here and locked. See [`Client::closed`].
pub struct Closed {
    id: VaultId,
    kept: Kept,
    old: OldFiles,
    since: Since,
}

/// For [`Client::enter`].
pub struct Opened {
    id: VaultId,
    open: Open,
    /// Nothing for an old password or kit, and for a fingerprint
    shown: Option<Shown>,
    since: Since,
}

/// An open vault whose user is asked for the password or the kit. See [`Client::ask`].
pub struct Asked {
    pub(crate) vault: Vault,
    pub(crate) secret: SecretKey,
    pub(crate) revision: i64,
    old: OldFiles,
    pub(crate) file: Vec<u8>,
}

/// A vault with a new password, for [`Client::take_password`].
pub struct Changed {
    vault: Vault,
    revision: i64,
}

pub(crate) struct Open {
    pub vault: Vault,
    /// Of what was saved when the vault was read or saved last. `None` while nobody knows whether
    /// that is what is in memory.
    pub revision: Option<i64>,
}

/// The vaults of this device. The app and its services share one in a process, so that locking
/// reaches all of them.
pub struct Client<E> {
    pub(crate) store: Store,
    env: E,
    pub(crate) open: BTreeMap<VaultId, Open>,
    since: Since,
}

/// The time since something was locked last. No two are the same, also not of two clients.
#[derive(Clone, Copy, PartialEq, Eq)]
struct Since(u64);

impl Since {
    fn now() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        Self(NEXT.fetch_add(1, Ordering::Relaxed))
    }
}

impl<E: Env> Client<E> {
    pub fn new(store: Store, env: E) -> Self {
        Self {
            store,
            env,
            open: BTreeMap::new(),
            since: Since::now(),
        }
    }

    pub(crate) fn env(&self) -> &E {
        &self.env
    }

    /// As it is in memory. Nothing may depend on what is saved.
    pub(crate) fn open_vault(&mut self, id: VaultId) -> Result<(&Vault, &mut E), Error> {
        let open = self.open.get(&id).ok_or(Error::NotOpen)?;
        Ok((&open.vault, &mut self.env))
    }

    /// Saves a vault that exists only in memory, from [`Vault::create`] or
    /// [`Vault::restore_backup`], and leaves it open. Its new kit opens it from now on.
    ///
    /// # Errors
    ///
    /// Those of the core and of the database. `HasVault` if the vault is here: a backup never
    /// replaces it. Then nothing is saved, except after `MaybeSaved`: a new vault that is there then
    /// needs a new kit, because nobody has seen this one.
    ///
    /// But it takes the place of a vault for which the user has to choose ([`Client::unsettled`]).
    /// What is replaced then becomes an earlier copy.
    ///
    /// If that one is synced, sync goes on with the new id of this device.
    pub fn keep(&mut self, vault: Vault) -> Result<VaultId, Error> {
        self.keep_with(vault, &[], None)
    }

    /// The same for one from a backup or another state. The user has to hear which devices count again:
    /// [`Client::came_back`].
    ///
    /// # Errors
    ///
    /// As [`Client::keep`].
    pub fn keep_restored(&mut self, new: NewDevice) -> Result<VaultId, Error> {
        self.keep_with(new.vault, &new.not_removed, None)
    }

    /// The same for a vault that was joined, with the place where it is synced. If another device removed
    /// this one, it takes the place of the vault that is here. That one becomes an earlier copy, because
    /// it can have something that is nowhere else.
    ///
    /// # Errors
    ///
    /// Those of [`Client::keep`].
    pub fn keep_joined(
        &mut self,
        vault: Vault,
        place: &Place,
        address: String,
    ) -> Result<VaultId, Error> {
        let sync = SyncState::new(&mut self.env, &vault, place, address)?;
        self.keep_with(vault, &[], Some(sync))
    }

    fn keep_with(
        &mut self,
        mut vault: Vault,
        not_removed: &[DeviceId],
        joined: Option<SyncState>,
    ) -> Result<VaultId, Error> {
        let id = vault.id();
        let change = self.store.change()?;
        // If nobody can read the second copy, that is no reason to refuse a good backup.
        let two = change.two_states(id).ok().flatten();
        let mut states = Vec::new();
        let has = change.has(id)?;
        if has && two.is_none() {
            if change.is_removed(id)? {
                return Err(Error::Removed);
            }
            let kept = change.read(id)?;
            let is_removed = kept.saved.state.removed
                || vault
                    .devices()
                    .iter()
                    .any(|device| device.removed && device.id == kept.device);
            if joined.is_none() || !is_removed {
                return Err(Error::HasVault(id));
            }
            states = change.state(id)?.into_iter().collect();
        }
        // Read before `put` replaces the device id. If it is damaged, the vault is worth more.
        let before = if has { change.read(id).ok() } else { None };
        let sync = match (joined, before) {
            (Some(joined), _) => Some(joined),
            (None, Some(Kept { device, sync, .. })) => {
                sync.and_then(|sync| sync.for_new_device(&mut self.env, &vault, device).ok())
            }
            (None, None) => None,
        };
        let saved = vault.seal(&mut self.env, None)?;
        let now = self.env.now_ms();
        let (device, secret) = (vault.device(), vault.secret());
        let revision = change.put(id, device, &secret, &saved, now)?;
        change.save_sync(id, sync.as_ref())?;
        change.follow_name(&vault)?;
        change.save_came_back(&vault, &mut self.env, not_removed)?;
        let mut is_new_access = false;
        if let Some(TwoStates { here, copy, .. }) = two {
            change.learn(id, &copy.digest)?;
            states = here;
            states.push(copy);
        }
        if !states.is_empty() {
            if vault.kit().is_some_and(|kit| kit.kind == KitKind::Strict) {
                // Nobody knows whether the last backup opens with the password of now.
                change.drop_backup(id)?;
            }
            // The newest last: it stays longest.
            states.sort_by_key(|state| state.saved_at);
            is_new_access = states.iter().any(|state| {
                let old = vault.old_slots(&state.file);
                old.is_err() || old.is_ok_and(|old| old.password || old.kit)
            });
            let old = change.read(id)?.old;
            keep_damaged(&change, &vault, &mut self.env, &states, old)?;
            // The second copy is known from now on, and the state of now is the last one.
            change.learn(id, &y3p_core::fingerprint(&saved.file))?;
        }
        change.commit()?;
        vault.confirm_saved(&saved)?;
        self.store.copy_out(id);
        if is_new_access {
            self.wipe(id);
        }
        let open = Open {
            vault,
            revision: Some(revision),
        };
        self.open.insert(id, open);
        Ok(id)
    }

    /// Begins to open a saved vault. The slow part is [`Closed::open`], and needs nothing from here,
    /// so that the others can go on meanwhile. Then it comes back with [`Client::enter`].
    ///
    /// # Errors
    ///
    /// `TwoStates` if the user has to choose first, and those of the database.
    pub fn closed(&self, id: VaultId) -> Result<Closed, Error> {
        if self.store.is_removed(id)? {
            return Err(Error::Removed);
        }
        match self.store.two_states(id) {
            Ok(Some(_)) => return Err(Error::TwoStates),
            Err(Error::Busy) => return Err(Error::Busy),
            // If nobody can read the second copy, the vault opens all the same.
            Ok(None) | Err(_) => {}
        }
        let kept = self.store.read(id)?;
        Ok(Closed {
            id,
            kept,
            old: OldFiles::read(&self.store, id),
            since: self.since,
        })
    }

    /// # Errors
    ///
    /// `NotOpen` if the user locked meanwhile: then it stays locked.
    pub fn enter(&mut self, opened: Opened) -> Result<(), Error> {
        if opened.since != self.since {
            return Err(Error::NotOpen);
        }
        self.open.insert(opened.id, opened.open);
        if let Some(shown) = opened.shown {
            // If this cannot be saved, the old one goes on working.
            let _ = self.confirm_access(opened.id, &shown);
        }
        Ok(())
    }

    pub fn has_open(&self) -> bool {
        !self.open.is_empty()
    }

    pub fn is_open(&self, id: VaultId) -> bool {
        self.open.contains_key(&id)
    }

    pub(crate) fn check_open(&self, id: VaultId) -> Result<(), Error> {
        if self.is_open(id) {
            Ok(())
        } else {
            Err(Error::NotOpen)
        }
    }

    /// Wipes an open vault from memory.
    pub fn lock(&mut self, id: VaultId) {
        self.since = Since::now();
        self.open.remove(&id);
    }

    pub fn lock_all(&mut self) {
        self.since = Since::now();
        self.open.clear();
    }

    /// Reads something in an open vault, as it is saved now.
    ///
    /// # Errors
    ///
    /// What `look` gives, `NotOpen`, `Removed` if another process took the vault away, and those of the
    /// database.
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
    /// A new password that comes in this way is one of another device: until the user has shown it, the old
    /// one works too. Their own goes through [`Client::take_password`].
    ///
    /// Not yet for `lock_entry` and edits with the key of an entry: earlier copies and drafts would keep
    /// the secret as it was (section 4 of the lock).
    ///
    /// # Errors
    ///
    /// What `work` gives, `NotOpen`, `Removed`, and those of the core and the database. Then nothing of it
    /// stays, also not in memory.
    pub fn change<T>(
        &mut self,
        id: VaultId,
        draft: Option<DraftId>,
        work: impl FnOnce(&mut Vault, &mut E) -> Result<T, y3p_core::Error>,
    ) -> Result<T, Error> {
        self.change_at(id, None, draft, &Replacing::default(), work)
    }

    /// The same for what a sync changes: also what is saved beside the vault. It can give errors of its
    /// own, and then nothing of it stays.
    ///
    /// # Errors
    ///
    /// As [`Client::change`].
    pub fn save_synced<T, X: From<Error>>(
        &mut self,
        id: VaultId,
        work: impl FnOnce(&mut Saving<'_, E>) -> Result<T, X>,
    ) -> Result<T, X> {
        self.save_with(id, None, None, &Replacing::default(), work)
    }

    /// Copies one entry with its history. Returns whether the original went to the trash
    /// and whether conflicts became earlier versions. Never trash a newer revision.
    ///
    /// # Errors
    ///
    /// Those of [Self::ask] and [Self::change]. After `MaybeSaved`, check both vaults.
    pub fn move_entry(
        &mut self,
        from: VaultId,
        entry: y3p_core::EntryId,
        to: VaultId,
    ) -> Result<(bool, bool), Error> {
        if from == to {
            return Err(y3p_core::Error::InvalidValue.into());
        }
        let source = self.ask(from)?;
        let conflicts = self.change(to, None, |target, env| {
            let copied = source.vault.copy_to(
                env,
                target,
                Some(&[entry]),
                false,
                false,
                y3p_core::Locks::default(),
            )?;
            if copied.entries.is_empty() {
                return Err(y3p_core::Error::NeedsNewerVersion);
            }
            Ok(!copied.conflicts.is_empty())
        })?;
        let trashed = self.change_at(
            from,
            Some(source.revision),
            None,
            &Replacing::default(),
            |vault, env| vault.trash(env, entry),
        );
        match trashed {
            Err(Error::MaybeSaved) => Err(Error::MaybeSaved),
            result => Ok((result.is_ok(), conflicts)),
        }
    }

    /// Saves a new password that the user has just chosen, which took its time. The old one opens nothing on
    /// this device any more. `SavedSince` if something else was saved meanwhile.
    ///
    /// # Errors
    ///
    /// Those of [`Client::change`].
    pub fn take_password(&mut self, changed: Changed) -> Result<(), Error> {
        let Changed { vault, revision } = changed;
        let how = Replacing {
            known: Known {
                password: true,
                kit: false,
            },
            ..Replacing::default()
        };
        self.change_at(vault.id(), Some(revision), None, &how, |open, _| {
            *open = vault;
            Ok(())
        })
    }

    /// `revision`: the one that has to be saved now.
    pub(crate) fn change_at<T>(
        &mut self,
        id: VaultId,
        revision: Option<i64>,
        draft: Option<DraftId>,
        how: &Replacing,
        work: impl FnOnce(&mut Vault, &mut E) -> Result<T, y3p_core::Error>,
    ) -> Result<T, Error> {
        self.save_with(id, revision, draft, how, |saving| {
            Ok(work(saving.vault, saving.env)?)
        })
    }

    fn save_with<T, X: From<Error>>(
        &mut self,
        id: VaultId,
        revision: Option<i64>,
        draft: Option<DraftId>,
        how: &Replacing,
        work: impl FnOnce(&mut Saving<'_, E>) -> Result<T, X>,
    ) -> Result<T, X> {
        let open = self.open.get_mut(&id).ok_or(Error::NotOpen)?;
        let change = self.store.change()?;
        let kept = change.read(id)?;
        if revision.is_some_and(|revision| revision != kept.revision) {
            return Err(Error::SavedSince.into());
        }
        if open.revision != Some(kept.revision) {
            open.follow(&self.env, id, &kept)?;
        }
        // Until the end of this.
        open.revision = None;
        if let Some(draft) = draft {
            change.drop_draft(id, draft)?;
        }
        let mut saving = Saving {
            env: &mut self.env,
            vault: &mut open.vault,
            saved: &kept.saved,
            sync: kept.sync.clone(),
            state: None,
            sealed: None,
            is_from_others: false,
        };
        let given = work(&mut saving)?;
        let Saving {
            mut sync,
            state,
            sealed,
            ..
        } = saving;
        let saved = match sealed.or_else(|| {
            // A new file of the vault has its own state.
            let state = state.filter(|_| !open.vault.needs_saving())?;
            Some(Saved {
                file: kept.saved.file.clone(),
                state,
            })
        }) {
            Some(saved) => Some(saved),
            None if open.vault.needs_saving() => Some(
                open.vault
                    .seal(&mut self.env, Some(&kept.saved))
                    .map_err(Error::from)?,
            ),
            None => None,
        };
        let mut revision = kept.revision;
        let (mut is_new_file, mut is_new_access) = (false, false);
        if let Some(saved) = &saved {
            let now = self.env.now_ms();
            revision = if open.vault.device() == kept.device {
                change.save(id, saved, now)?
            } else {
                // A copy of this device was found.
                sync = sync
                    .map(|sync| sync.for_new_device(&mut self.env, &open.vault, kept.device))
                    .transpose()?;
                change.put(id, open.vault.device(), &open.vault.secret(), saved, now)?
            };
            change.follow_name(&open.vault)?;
            if saved.file != kept.saved.file {
                is_new_file = true;
                let old = open
                    .vault
                    .old_slots(&kept.saved.file)
                    .map_err(Error::from)?;
                is_new_access = keep_replaced(&change, &open.vault, &mut self.env, &kept, how)?;
                if old.password {
                    change.drop_fingerprint(id)?;
                    if open
                        .vault
                        .kit()
                        .is_some_and(|kit| kit.kind == KitKind::Strict)
                    {
                        // This kit opens a file only with the password of its time.
                        change.drop_backup(id)?;
                        if let Some(sync) = &mut sync {
                            sync.copy = None;
                            sync.sent = sync.sent.take().map(|sent| Sent { kit: None, ..sent });
                        }
                    }
                }
            }
        }
        if sync != kept.sync {
            change.save_sync(id, sync.as_ref())?;
        }
        change.commit()?;
        if let Some(saved) = &saved {
            open.vault.confirm_saved(saved).map_err(Error::from)?;
        }
        open.revision = Some(revision);
        if is_new_file {
            self.store.copy_out(id);
        }
        if is_new_access {
            self.wipe(id);
        }
        if self.store.behind.get(&id) == Some(&Error::TwoStates) {
            // It could not be read before. This change is saved, and the user has to choose now.
            self.open.remove(&id);
        }
        Ok(given)
    }

    /// Where the database is. What else is kept beside it has a name that begins with this one.
    pub fn path(&self) -> &Path {
        self.store.path()
    }

    /// Nothing opens with the old password or kit any more but what is kept for it, or the user hears of it.
    pub(crate) fn wipe(&mut self, id: VaultId) {
        if !self.store.wipe() || self.store.behind.contains_key(&id) {
            self.store.note(Note::OldAccessLeft);
        }
    }

    /// Changes what is saved beside the contents of an open vault, in one step.
    pub(crate) fn edit<T>(
        &mut self,
        id: VaultId,
        work: impl FnOnce(&Change<'_>, &mut Open, &mut E, Kept) -> Result<T, Error>,
    ) -> Result<T, Error> {
        let open = self.open.get_mut(&id).ok_or(Error::NotOpen)?;
        let change = self.store.change()?;
        let kept = change.read(id)?;
        let revision = kept.revision;
        if open.revision != Some(revision) {
            open.follow(&self.env, id, &kept)?;
        }
        let given = work(&change, open, &mut self.env, kept);
        // If this fails, what is in memory may be ahead.
        let now = open.revision.take();
        let given = given?;
        change.commit()?;
        open.revision = now;
        Ok(given)
    }

    /// Begins to ask for the password or the kit, before a change that needs an [`Approval`]. The slow
    /// part is [`Asked::approve`], and needs nothing from here.
    ///
    /// # Errors
    ///
    /// `NotOpen`, and those of the core and the database.
    pub fn ask(&self, id: VaultId) -> Result<Asked, Error> {
        let open = self.open.get(&id).ok_or(Error::NotOpen)?;
        let kept = self.store.read(id)?;
        let now = opened(&self.env, id, &kept, Credential::Key(open.vault.key()))?;
        Ok(Asked {
            vault: now.vault,
            secret: kept.secret,
            revision: kept.revision,
            file: kept.saved.file,
            old: OldFiles::read(&self.store, id),
        })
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
        let sealed = self.seal_draft(id, draft, contents)?;
        let change = self.store.change()?;
        change.add_draft(id, &sealed)?;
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
        let sealed = self.seal_draft(id, draft, contents)?;
        let change = self.store.change()?;
        change.save_draft(id, &sealed)?;
        change.commit()
    }

    fn seal_draft(
        &mut self,
        id: VaultId,
        draft: DraftId,
        contents: &[u8],
    ) -> Result<SealedDraft, Error> {
        let vault = &self.open.get(&id).ok_or(Error::NotOpen)?.vault;
        let (device, purpose) = (vault.device(), LocalPurpose::Draft);
        let sealed = seal_local(&mut self.env, vault.key(), id, device, purpose, contents)?;
        Ok(SealedDraft {
            id: draft,
            device,
            saved_at: self.env.now_ms().cast_signed(),
            sealed,
        })
    }

    /// The forms of an open vault that are not saved, the newest first.
    ///
    /// # Errors
    ///
    /// `NotOpen`, and those of the database.
    pub fn drafts(&self, id: VaultId) -> Result<Vec<Draft>, Error> {
        let key = self.open.get(&id).ok_or(Error::NotOpen)?.vault.key();
        let drafts = self.store.drafts(id)?;
        let read = |draft: &SealedDraft| {
            open_local(key, id, draft.device, LocalPurpose::Draft, &draft.sealed).ok()
        };
        let draft = |draft: &SealedDraft| Draft {
            id: draft.id,
            saved_at_ms: draft.saved_at.cast_unsigned(),
            contents: read(draft),
        };
        Ok(drafts.iter().map(draft).collect())
    }

    /// The user does not want it any more.
    ///
    /// # Errors
    ///
    /// `NoDraft`, and those of the database.
    pub fn drop_draft(&mut self, id: VaultId, draft: DraftId) -> Result<(), Error> {
        self.check_open(id)?;
        let change = self.store.change()?;
        change.drop_draft(id, draft)?;
        change.commit()
    }
}

impl Typed<'_> {
    pub(crate) fn credential<'a>(&'a self, secret: &'a SecretKey) -> Credential<'a> {
        match self {
            Self::Password(password) => Credential::Password { password, secret },
            Self::Kit(code) => Credential::Recovery(code),
            Self::StrictKit(secret, password) => Credential::Password { password, secret },
        }
    }
}

impl Asked {
    /// Takes about a second for a password. An old one is enough as long as it still unlocks the vault here.
    ///
    /// # Errors
    ///
    /// `WrongCredential`, and the others of [`Vault::approve`].
    ///
    /// The password or kit from before another device changed it is enough as long as it still opens the
    /// vault here.
    pub fn approve(&self, typed: Typed<'_>) -> Result<Approval, Error> {
        let credential = typed.credential(&self.secret);
        let error = match self.vault.approve(credential, None) {
            Ok(approval) => return Ok(approval),
            Err(error) => error,
        };
        let old = self.old.of(typed, error).ok_or(error)?;
        // Of the wrong password, the user hears what the vault of now says.
        Ok({ self.vault.approve(credential, Some(old)) }.map_err(|_| error)?)
    }

    /// The vault with a new master password. Takes about two seconds.
    ///
    /// # Errors
    ///
    /// Those of [`Vault::change_password`].
    pub fn change_password(
        mut self,
        env: &mut impl Env,
        approval: Approval,
        password: &str,
    ) -> Result<Changed, Error> {
        let setting = HashSetting::Standard;
        self.vault
            .change_password(env, approval, password, setting)?;
        Ok(Changed {
            vault: self.vault,
            revision: self.revision,
        })
    }

    /// The vault as it is saved, for what is slow and only reads, such as a code with a password.
    pub fn vault(&self) -> &Vault {
        &self.vault
    }
}

impl Closed {
    /// Takes about a second: what the user types is hashed.
    ///
    /// # Errors
    ///
    /// Those of [`Vault::unlock`].
    pub fn open(&self, env: &mut impl Env, typed: Typed<'_>) -> Result<Opened, Error> {
        let credential = typed.credential(&self.kept.secret);
        let with = (typed, credential);
        let (open, is_old) = { &self.old }.open(env, self.id, with, |env, credential| {
            opened(env, self.id, &self.kept, credential)
        })?;
        let shown = (!is_old).then(|| Shown::new(&open.vault, self.kept.revision, typed));
        Ok(Opened {
            id: self.id,
            open,
            shown,
            since: self.since,
        })
    }

    pub(crate) fn open_with_key(&self, env: &impl Env, key: &VaultKey) -> Result<Opened, Error> {
        Ok(Opened {
            id: self.id,
            open: opened(env, self.id, &self.kept, Credential::Key(key))?,
            shown: None,
            since: self.since,
        })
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
    env: &dyn Env,
    id: VaultId,
    kept: &Kept,
    credential: Credential<'_>,
) -> Result<Open, y3p_core::Error> {
    let place = (id, kept.device);
    let ahead = kept.sync.as_ref().and_then(|sync| sync.ahead_ms);
    let clock = ClockReport {
        storage_ms: ahead.map(|ahead| env.now_ms().saturating_add_signed(ahead)),
        ..ClockReport::default()
    };
    let vault = Vault::unlock(env, &kept.saved, place, credential, clock)?;
    Ok(Open {
        vault,
        revision: Some(kept.revision),
    })
}
