//! The open vaults, and everything that changes them.

use std::collections::BTreeMap;
use std::fmt;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};

use y3p_core::crypto::{RecoveryCode, SecretKey};
use y3p_core::{
    Approval, ClockReport, Credential, DeviceId, Env, KitKind, LocalPurpose, OldSlots, Saved,
    SavedState, Vault, VaultId, open_local, read_header, seal_local,
};
use zeroize::Zeroizing;

use crate::copies::{Notes, end_old_access, keep_damaged, keep_replaced};
use crate::store::{Change, Kept, OldAccess, TwoStates};
use crate::{CopyId, Error, Place, Saving, Sent, Store, SyncState};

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
    since: Since,
    /// The password of now was typed, and not one from before.
    shows_password: bool,
}

/// The user has just typed the password or kit that the vault has now. See [`Asked::show`].
pub struct Shown {
    /// The file that it opened
    file: Vec<u8>,
    is_kit: bool,
}

/// An open vault whose user is asked for the password or the kit. See [`Client::ask`].
pub struct Asked {
    vault: Vault,
    secret: SecretKey,
    /// What is saved
    file: Vec<u8>,
    old: OldFiles,
}

/// What still opens with the password or kit from before another device changed it.
struct OldFiles {
    password: Option<Vec<u8>>,
    kit: Option<Vec<u8>>,
}

impl OldFiles {
    fn for_typed(&self, typed: Typed<'_>) -> Option<&[u8]> {
        match typed {
            Typed::Password(_) => self.password.as_deref(),
            Typed::Kit(_) => self.kit.as_deref(),
        }
    }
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
    pub(crate) notes: Notes,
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
            notes: Notes::default(),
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
        self.take_in(vault, None)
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
        self.take_in(vault, Some(sync))
    }

    fn take_in(&mut self, mut vault: Vault, joined: Option<SyncState>) -> Result<VaultId, Error> {
        let id = vault.id();
        let change = self.store.change()?;
        // If nobody can read the second copy, that is no reason to refuse a good backup.
        let two = change.two_states(id).ok().flatten();
        let mut states = Vec::new();
        let has = change.has(id)?;
        if has && two.is_none() {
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
        // If it is damaged, the vault is worth more.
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
        let (mut deleted, mut is_new_access) = (0, false);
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
            deleted = keep_damaged(&change, &vault, &mut self.env, &states)?;
            // The second copy is known from now on, and the state of now is the last one.
            change.learn(id, &y3p_core::fingerprint(&saved.file))?;
        }
        change.commit()?;
        vault.confirm_saved(&saved)?;
        self.notes.deleted_copies = self.notes.deleted_copies.saturating_add(deleted);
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
        match self.store.two_states(id) {
            Ok(Some(_)) => return Err(Error::TwoStates),
            Err(Error::Busy) => return Err(Error::Busy),
            // If nobody can read the second copy, the vault opens all the same.
            Ok(None) | Err(_) => {}
        }
        let kept = self.store.read(id)?;
        Ok(Closed {
            id,
            old: self.old_files(id, &kept)?,
            kept,
            since: self.since,
        })
    }

    fn old_files(&self, id: VaultId, kept: &Kept) -> Result<OldFiles, Error> {
        let OldAccess { password, kit } = kept.old_access;
        let read = |copy: Option<CopyId>| copy.map(|copy| self.store.copy(id, copy)).transpose();
        Ok(OldFiles {
            password: read(password)?,
            kit: read(kit)?,
        })
    }

    /// # Errors
    ///
    /// `NotOpen` if the user locked meanwhile: then it stays locked.
    pub fn enter(&mut self, opened: Opened) -> Result<(), Error> {
        if opened.since != self.since {
            return Err(Error::NotOpen);
        }
        let id = opened.id;
        let revision = opened.open.revision;
        self.open.insert(id, opened.open);
        if opened.shows_password && revision == self.store.revision(id).ok() {
            // If this fails, the old one works on, and the next time ends it.
            let _ = self.end_old_access(id, |old| OldAccess {
                password: None,
                ..old
            });
        }
        Ok(())
    }

    /// Whether the password or the kit from before another device changed it still opens the vault here.
    /// The app says so, and asks for the new one ([`Client::confirm_access`]) or offers to set another.
    ///
    /// # Errors
    ///
    /// Those of the database.
    pub fn old_access(&self, id: VaultId) -> Result<OldSlots, Error> {
        let OldAccess { password, kit } = self.store.read(id)?.old_access;
        Ok(OldSlots {
            password: password.is_some(),
            kit: kit.is_some(),
        })
    }

    /// The user knows the new password or has the new kit, so the old one opens nothing here any more.
    /// `None`: they have read that the vault has no kit any more.
    ///
    /// # Errors
    ///
    /// `WrongCredential` of the core if it was changed once more meanwhile. `OtherKit` if there is a kit.
    /// `NotOpen`, and those of the core and the database.
    pub fn confirm_access(&mut self, id: VaultId, shown: Option<&Shown>) -> Result<(), Error> {
        let open = self.open.get(&id).ok_or(Error::NotOpen)?;
        let Some(Shown { file, is_kit }) = shown else {
            if open.vault.kit().is_some() {
                return Err(Error::OtherKit);
            }
            return self.end_old_access(id, |old| OldAccess { kit: None, ..old });
        };
        let changed = open.vault.old_slots(file)?;
        if if *is_kit {
            changed.kit
        } else {
            changed.password
        } {
            return Err(y3p_core::Error::WrongCredential.into());
        }
        if let (true, Some(kit)) = (is_kit, open.vault.kit()) {
            self.confirm_kit(id, &kit.id)?;
        }
        self.end_old_access(id, |old| OldAccess {
            password: None,
            // A kit opens the vault whatever the password is.
            kit: old.kit.filter(|_| !is_kit),
        })
    }

    fn end_old_access(
        &mut self,
        id: VaultId,
        left: impl FnOnce(OldAccess) -> OldAccess,
    ) -> Result<(), Error> {
        let deleted = self.edit(id, |change, open, env, kept| {
            let left = left(kept.old_access);
            if left == kept.old_access {
                return Ok(None);
            }
            end_old_access(change, &open.vault, env, left).map(Some)
        })?;
        if let Some(deleted) = deleted {
            self.notes.deleted_copies = self.notes.deleted_copies.saturating_add(deleted);
            self.wipe(id);
        }
        Ok(())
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
    /// Not yet for `lock_entry` and edits with the key of an entry: earlier copies and drafts would keep
    /// the secret as it was (section 4 of the lock).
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
        self.save(id, draft, |saving| Ok(work(saving.vault, saving.env)?))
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
        self.save(id, None, work)
    }

    fn save<T, X: From<Error>>(
        &mut self,
        id: VaultId,
        draft: Option<DraftId>,
        work: impl FnOnce(&mut Saving<'_, E>) -> Result<T, X>,
    ) -> Result<T, X> {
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
            sync,
            state,
            sealed,
            is_from_others,
            ..
        } = saving;
        let new = New {
            saved: sealed.or_else(|| {
                // A new file of the vault has its own state.
                let file = || kept.saved.file.clone();
                let state = state.filter(|_| !open.vault.needs_saving())?;
                Some(Saved {
                    file: file(),
                    state,
                })
            }),
            sync,
            is_from_others,
        };
        let Written {
            is_new_file,
            is_new_access,
            deleted,
        } = write(change, &mut self.env, open, id, &kept, new)?;
        self.notes.deleted_copies = self.notes.deleted_copies.saturating_add(deleted);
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

    /// Nothing opens with the old password or kit any more, or the user hears of it.
    fn wipe(&mut self, id: VaultId) {
        let is_wiped = self.store.wipe() && !self.store.behind.contains_key(&id);
        self.notes.old_access_left |= !is_wiped;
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
            old: self.old_files(id, &kept)?,
            secret: kept.secret,
            file: kept.saved.file,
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
        self.check_open(id)?;
        let change = self.store.change()?;
        change.drop_draft(id, draft)?;
        change.commit()
    }
}

/// What a change left behind, to be saved with the vault.
struct New {
    /// `None`: the vault is sealed if it needs that.
    saved: Option<Saved>,
    sync: Option<SyncState>,
    is_from_others: bool,
}

struct Written {
    is_new_file: bool,
    /// Nothing may open with the password or kit from before.
    is_new_access: bool,
    /// So many earlier copies are gone.
    deleted: usize,
}

/// The end of a change.
fn write(
    change: Change<'_>,
    env: &mut impl Env,
    open: &mut Open,
    id: VaultId,
    kept: &Kept,
    new: New,
) -> Result<Written, Error> {
    let New {
        mut saved,
        mut sync,
        is_from_others,
    } = new;
    if saved.is_none() && open.vault.needs_saving() {
        saved = Some(open.vault.seal(env, Some(&kept.saved))?);
    }
    let mut written = Written {
        is_new_file: false,
        is_new_access: false,
        deleted: 0,
    };
    let mut revision = kept.revision;
    if let Some(saved) = &saved {
        let vault = &open.vault;
        let now = env.now_ms();
        revision = if vault.device() == kept.device {
            change.save(id, saved, now)?
        } else {
            // A copy of this device was found.
            sync = match sync {
                Some(sync) => Some(sync.for_new_device(env, vault, kept.device)?),
                None => None,
            };
            change.put(id, vault.device(), &vault.secret(), saved, now)?
        };
        if saved.file != kept.saved.file {
            written.is_new_file = true;
            let old = vault.old_slots(&kept.saved.file)?;
            written.is_new_access = (old.password || old.kit) && !is_from_others;
            written.deleted = keep_replaced(&change, vault, env, kept, old, is_from_others)?;
            if old.password && vault.kit().is_some_and(|kit| kit.kind == KitKind::Strict) {
                // This kit opens a file only with the password of its time.
                change.drop_backup(id)?;
                if let Some(sync) = &mut sync {
                    sync.copy = None;
                    sync.sent = sync.sent.take().map(|sent| Sent { kit: None, ..sent });
                }
            }
        }
    }
    if sync != kept.sync {
        change.save_sync(id, sync.as_ref())?;
    }
    change.commit()?;
    if let Some(saved) = &saved {
        open.vault.confirm_saved(saved)?;
    }
    open.revision = Some(revision);
    Ok(written)
}

impl Typed<'_> {
    fn credential<'a>(&'a self, secret: &'a SecretKey) -> Credential<'a> {
        match self {
            Self::Password(password) => Credential::Password { password, secret },
            Self::Kit(code) => Credential::Recovery(code),
        }
    }
}

impl Asked {
    /// Takes about a second for a password.
    ///
    /// # Errors
    ///
    /// `WrongCredential`, and the others of [`Vault::approve`].
    ///
    /// The password or kit from before another device changed it is enough as long as it still opens the
    /// vault here.
    pub fn approve(&self, typed: Typed<'_>) -> Result<Approval, Error> {
        let credential = typed.credential(&self.secret);
        match (
            self.vault.approve(credential, None),
            self.old.for_typed(typed),
        ) {
            (Err(error), Some(old)) if can_be_old(error) => {
                Ok(self.vault.approve(credential, Some(old))?)
            }
            (approved, _) => Ok(approved?),
        }
    }

    /// For [`Client::confirm_access`]. Takes about a second for a password.
    ///
    /// # Errors
    ///
    /// Those of [`Vault::approve`]: what is from before is not enough.
    pub fn show(&self, typed: Typed<'_>) -> Result<Shown, Error> {
        drop(self.vault.approve(typed.credential(&self.secret), None)?);
        Ok(Shown {
            file: self.file.clone(),
            is_kit: matches!(typed, Typed::Kit(_)),
        })
    }

    /// The vault as it is saved, for what is slow and only reads, such as a code with a password.
    pub fn vault(&self) -> &Vault {
        &self.vault
    }
}

/// Another device can have changed what was typed, also a newer version.
fn can_be_old(error: y3p_core::Error) -> bool {
    use y3p_core::Error::{NeedsNewerVersion, WrongCredential};
    matches!(error, WrongCredential | NeedsNewerVersion)
}

impl Closed {
    /// Takes about a second: what the user types is hashed.
    ///
    /// # Errors
    ///
    /// Those of [`Vault::unlock`].
    pub fn open(&self, env: &impl Env, typed: Typed<'_>) -> Result<Opened, Error> {
        let credential = typed.credential(&self.kept.secret);
        let now = opened(env, self.id, &self.kept, credential);
        let (open, is_old) = match (now, self.old.for_typed(typed)) {
            (Err(Error::Core(error)), Some(file)) if can_be_old(error) => {
                // Every device can have made it.
                let place = (self.id, read_header(file)?.device);
                let saved = Saved {
                    file: file.to_vec(),
                    state: SavedState::default(),
                };
                let clock = ClockReport::default();
                let old = Vault::unlock(env, &saved, place, credential, clock)
                    // That says nothing about what was typed.
                    .map_err(|_| error)?;
                let open = opened(env, self.id, &self.kept, Credential::Key(old.key()))?;
                (open, true)
            }
            (now, _) => (now?, false),
        };
        Ok(Opened {
            id: self.id,
            open,
            since: self.since,
            shows_password: !is_old && matches!(typed, Typed::Password(_)),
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
    env: &impl Env,
    id: VaultId,
    kept: &Kept,
    credential: Credential<'_>,
) -> Result<Open, Error> {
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
