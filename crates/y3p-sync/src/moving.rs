//! Moving a vault to another storage, and new logins for the same one: `spec/merging.md`, section 14.
//! Each step is saved, and the user can ask for it again after it was cut off.

use y3p_client::{
    NextPlace, OldPlace, Place, Problem, S3Settings, SealedPlace, Stopped, StorageKind, SyncState,
    Typed,
};
use y3p_core::{DeviceId, write_storage_update};
use zeroize::Zeroizing;

use crate::devices::{NEWER, done, has_more};
use crate::http::{Account, Result};
use crate::join::place_in;
use crate::merge::{set_login, sync_now};
use crate::place::{
    account_in, address_of, ask_for_access, is_same, is_server, s3_place, server_of, storage_of,
};
use crate::s3::is_same_bucket;
use crate::{Code, Error, Made, NewPlace, Synced, Syncing, Vaults, read_address, server};

/// A new login for the same storage.
pub enum Login {
    S3 {
        key_id: Zeroizing<String>,
        secret: Zeroizing<String>,
    },
    /// The same server has another address.
    Server { address: String },
}

/// What moving came to.
#[derive(Debug)]
pub enum Move {
    /// Its last sync. The vault is in the new place, also if that stopped.
    Moved(Synced),
    /// A sync in the old place did not come to its end, so nothing has moved.
    Not(Synced),
    /// That is where the vault is already.
    Same,
    /// Files of this vault are there already.
    NotEmpty,
    /// The place where it is now does not answer as it should.
    Here(Problem),
}

/// Where a code from another device leads.
pub struct Update {
    pub kind: StorageKind,
    pub address: String,
    /// Who has to be signed in first.
    pub account: Option<Account>,
    /// Only the login is new.
    pub is_same: bool,
    from: [u8; 16],
    place: Place,
}

/// What leaving the old place came to.
#[derive(Debug)]
pub enum Left {
    /// The vault has left it. So many files are still there, or nobody has looked.
    Left(Option<usize>),
    /// These devices could still have something there.
    Waiting,
    /// The place did not answer a last time, or not for every file. Whoever is sure leaves that behind.
    Unread,
    /// A sync did not come to its end.
    Not(Synced),
}

/// As [`done`], for what [`Syncing::leave_old`] gives.
macro_rules! left {
    ($made:expr) => {
        match $made? {
            Made::Done(done) => done,
            Made::Not(synced) => return Ok(Left::Not(synced)),
        }
    };
}

impl<V: Vaults> Syncing<'_, V> {
    /// To another storage. The other devices follow with codes from [`Syncing::update_code`].
    ///
    /// # Errors
    ///
    /// Those of the new storage and of the client. `Changed` while there is another old place: only one is
    /// read.
    pub fn move_to(&self, new: NewPlace<'_>, typed: Typed<'_>) -> Result<Move> {
        drop(self.ask(typed)?);
        let before = self.start()?;
        if before.sync.old.is_some() {
            return Err(Error::Changed);
        }
        // Before the test writes there.
        if let NewPlace::S3(settings) = &new {
            let settings = settings.clone();
            let conditions = false;
            if is_same(
                &before.place,
                &Place::S3 {
                    settings,
                    conditions,
                },
            ) {
                return Ok(Move::Same);
            }
        }
        let place = self.place(new)?;
        if is_same(&before.place, &place) {
            return Ok(Move::Same);
        }
        match self.whole(false) {
            Ok(Made::Done(last)) if last.unread.is_empty() => {}
            Ok(Made::Done(_)) => return Ok(Move::Here(Problem::Busy)),
            Ok(Made::Not(synced)) => return Ok(Move::Not(synced)),
            Err(Error::Storage { problem, .. }) => return Ok(Move::Here(problem)),
            Err(error) => return Err(error),
        }
        let id = before.sync.id;
        if let (Place::S3 { settings: now, .. }, Place::S3 { settings, .. }) =
            (&before.place, &place)
            && is_same_bucket(settings, now, self.id, self.net())?
        {
            return self.same_files(id, &place).map(Move::Moved);
        }
        // An old notice there would say to whoever follows that the vault has moved, and an old file that its
        // device is there. On our server, the vault is new, or it does not let this device in.
        if !is_server(&place) {
            let storage = storage_of(&place, self.id, self.net())?;
            if !storage.list()?.files.is_empty() {
                return Ok(Move::NotEmpty);
            }
        }
        self.enter(id, &place, true)?;
        let mut synced = self.read_back()?;
        // Now that all of it is there, this one leaves the notice in the old place, after what is new there
        // came along.
        for _ in 0..4 {
            let old = self.start()?.sync.old;
            let is_due = old.is_some_and(|old| old.notice_due_ms == Some(0));
            if !is_due || !matches!(synced, Synced::Synced { .. }) {
                break;
            }
            synced = self.sync_now(false)?;
        }
        Ok(Move::Moved(synced))
    }

    /// From here on, the new place counts. `is_first`: this device takes the vault there, and still reads
    /// the old place.
    fn enter(&self, id: [u8; 16], place: &Place, is_first: bool) -> Result<()> {
        let _lock = self.lock()?;
        let entered = self.let_in(id, place)?;
        self.stop.check()?;
        self.save(|saving| {
            let vault = &*saving.vault;
            let own = vault.device();
            let new = SyncState::new(saving.env, vault, &entered, address_of(&entered))?;
            let others = vault.devices().into_iter();
            let others = others.filter(|one| !one.removed && one.id != own);
            let waiting = others.map(|one| one.id).collect();
            let before = sync_now(saving, id)?.clone();
            let old = if is_first {
                Some(OldPlace {
                    kind: before.kind,
                    address: before.address,
                    place: before.place,
                    known: before.known,
                    notice_due_ms: Some(0),
                    ended: [].into(),
                    end_due_ms: 0,
                    strangers: [].into(),
                    readers: [].into(),
                })
            } else {
                match before.old {
                    // Back in the place before.
                    Some(old) if is_same(&old.place.open(saving.vault)?, &entered) => None,
                    old => old,
                }
            };
            saving.sync = Some(SyncState {
                old,
                waiting,
                notes: before.notes,
                ..new
            });
            Ok(())
        })
    }

    /// What is asked for is saved before: if the answer gets lost, the server knows only this token.
    fn let_in(&self, id: [u8; 16], place: &Place) -> Result<Place> {
        let Place::Server {
            address,
            token,
            first: Some(first),
        } = place
        else {
            return Ok(place.clone());
        };
        let (token, is_again, device) = self.save(|saving| {
            let (vault, device) = (&*saving.vault, saving.vault.device());
            let next = saving.sync.as_ref().and_then(|sync| sync.next.as_ref());
            let before = match next {
                Some(next) if next.address == **address => match next.place.open(vault)? {
                    Place::Server { token, .. } => Some(token),
                    _ => None,
                },
                _ => None,
            };
            let is_again = before.is_some();
            let token = before.unwrap_or_else(|| token.clone());
            let asked = Place::Server {
                address: address.clone(),
                token: token.clone(),
                first: Some(first.clone()),
            };
            let sealed = SealedPlace::seal(saving.env, vault, &asked)?;
            sync_now(saving, id)?.next = Some(NextPlace {
                address: String::clone(address),
                place: sealed,
            });
            Ok((token, is_again, device))
        })?;
        let entered = Place::Server {
            address: address.clone(),
            token: token.clone(),
            first: None,
        };
        if is_again {
            match server_of(&entered, self.id, self.net())?.look() {
                Ok(_) => return Ok(entered),
                Err(error) if error.is(Problem::Refused) || error.is(Problem::Gone) => {}
                Err(error) => return Err(error),
            }
        }
        let asked = ask_for_access(self.net(), address, first, self.id, (device, &token));
        if let Err(error) = asked {
            let is_final = error.is(Problem::Code)
                || error.is(Problem::Taken)
                || matches!(error, Error::Client(_));
            if is_final {
                self.save(|saving| {
                    if let Some(sync) = &mut saving.sync {
                        sync.next = None;
                    }
                    Ok(())
                })?;
            }
            return Err(error);
        }
        Ok(entered)
    }

    /// The same files with another key, or at another address of the same server.
    ///
    /// # Errors
    ///
    /// What is wrong with the new login. `Changed` if it is for another kind of storage.
    pub fn change_login(&self, login: Login, typed: Typed<'_>) -> Result<Synced> {
        drop(self.ask(typed)?);
        let now = self.start()?;
        let changed = match (login, now.place) {
            (Login::S3 { key_id, secret }, Place::S3 { settings, .. }) => {
                let settings = S3Settings {
                    key_id,
                    secret,
                    ..settings
                };
                s3_place(settings, self.id, self.net())?
            }
            (Login::Server { address }, Place::Server { token, .. }) => {
                let address = read_address(&address).ok_or(Problem::NotStorage)?;
                server::find(&self.net(), &address)?;
                let place = Place::Server {
                    address: Zeroizing::new(address),
                    token,
                    first: None,
                };
                // Nobody but the same server knows the token.
                server_of(&place, self.id, self.net())?.look()?;
                place
            }
            _ => return Err(Error::Changed),
        };
        self.same_files(now.sync.id, &changed)
    }

    fn same_files(&self, id: [u8; 16], place: &Place) -> Result<Synced> {
        let lock = self.lock()?;
        self.save(|saving| set_login(saving, id, place))?;
        drop(lock);
        self.sync_now(false)
    }

    /// For the devices that are not in the new place yet, or have the old key. On our server, for this
    /// device alone.
    ///
    /// # Errors
    ///
    /// Those of a sync. `NotFound` of the core on our server without a device.
    pub fn update_code(&self, device: Option<DeviceId>, typed: Typed<'_>) -> Result<Made<Code>> {
        let (asked, _) = self.ask(typed)?;
        // The others find there what this device has.
        done!(self.whole(false));
        let now = self.start()?;
        if is_server(&now.place) && device.is_none() {
            return Err(y3p_core::Error::NotFound.into());
        }
        let (storage, ends_ms) = self.way_to(&now.place, device)?;
        let (vault, env) = (asked.vault(), &mut self.app.vaults.env());
        // Hashes its password.
        let (code, password) = write_storage_update(env, self.id, vault.key(), &storage)?;
        Ok(Made::Done(Code {
            code: Zeroizing::new(code),
            password,
            ends_ms,
        }))
    }

    /// Reads a code of a device that has moved the vault. Takes about a second.
    ///
    /// # Errors
    ///
    /// `WrongCredential` of the core also for a code of another vault.
    pub fn read_update(&self, code: &str, password: &str) -> Result<Update> {
        let now = self.start()?;
        let asked = self.app.vaults.with(|client| client.ask(self.id))??;
        let storage = asked.vault().read_storage_update(code, password)?;
        let place = place_in(&storage, &mut self.app.vaults.env())?;
        Ok(Update {
            kind: place.kind(),
            address: address_of(&place),
            account: account_in(&place),
            is_same: is_same(&now.place, &place),
            from: now.sync.id,
            place,
        })
    }

    /// To where another device has moved the vault.
    ///
    /// # Errors
    ///
    /// Those of the new storage, and of a sync there.
    pub fn follow(&self, update: &Update) -> Result<Synced> {
        let now = self.start()?;
        if now.sync.id != update.from {
            return Err(Error::Changed);
        }
        let place = match &update.place {
            Place::S3 { settings, .. } => s3_place(settings.clone(), self.id, self.net())?,
            place => place.clone(),
        };
        if is_same(&now.place, &place) {
            // This device has its own login on the server.
            return if is_server(&place) {
                self.sync_now(false)
            } else {
                self.same_files(now.sync.id, &place)
            };
        }
        // What the others left in the old place, and what this one has not uploaded there. The device that
        // moved reads it too.
        match self.sync_now(false) {
            // The user decides first, or this device can't go on at all.
            Ok(synced @ Synced::Ask { .. }) => return Ok(synced),
            Ok(synced @ Synced::Stopped { why, .. }) if why != Stopped::Moved => {
                return Ok(synced);
            }
            Ok(_) | Err(Error::Storage { .. }) => {}
            Err(error) => return Err(error),
        }
        self.enter(update.from, &place, false)?;
        self.read_back()
    }

    /// Ends reading the old place. `files`: deletes what is there, but only once all devices are in the
    /// new place, with all that they had. On S3, a file that could not be merged stays: a removed device
    /// can still write there.
    ///
    /// # Errors
    ///
    /// Those of a sync, and of the old place.
    pub fn leave_old(&self, files: bool, is_sure: bool) -> Result<Left> {
        let now = self.start()?;
        let Some(old) = &now.old else {
            return Ok(Left::Left(None));
        };
        let id = now.sync.id;
        let forget = |left| {
            self.save(|saving| {
                sync_now(saving, id)?.old = None;
                Ok(Left::Left(left))
            })
        };
        let is_waiting = || {
            self.save(|saving| {
                let devices = saving.vault.devices().into_iter();
                let waiting = saving.sync.as_ref().map(|sync| &sync.waiting);
                let mut active = devices.filter(|one| !one.removed);
                Ok(waiting.is_some_and(|waiting| active.any(|one| waiting.contains(&one.id))))
            })
        };
        let first = match self.sync_now(true) {
            Err(error @ Error::Storage { .. }) => Err(error),
            first => Ok(first?),
        };
        if !files {
            return match first {
                Ok(Synced::Synced { .. }) => {
                    let _lock = self.lock()?;
                    forget(None)
                }
                Ok(synced) => Ok(Left::Not(synced)),
                Err(_) if is_sure => {
                    let _lock = self.lock()?;
                    forget(None)
                }
                Err(_) => Ok(Left::Unread),
            };
        }
        if is_waiting()? {
            return Ok(Left::Waiting);
        }
        let on_server = if is_server(old) {
            Some(server_of(old, self.id, self.net())?)
        } else {
            None
        };
        let storage = storage_of(old, self.id, self.net())?;
        if on_server.is_some() {
            match storage.unknown() {
                Ok(0) => {}
                Ok(_) => return Ok(Left::Not(NEWER)),
                // Everything was deleted before, and only the answer to that did not arrive. Or nobody lets this
                // device in any more.
                Err(error) if error.is(Problem::Refused) => {
                    let _lock = self.lock()?;
                    return forget(None);
                }
                Err(error) => return Err(error),
            }
        }
        // Before others lose their access: later, nobody could say any more who somebody is that has joined
        // there since.
        let reports = match first? {
            Synced::Synced { reports, .. } => reports,
            synced => return Ok(Left::Not(synced)),
        };
        if let Some(server) = &on_server {
            if reports.iter().any(has_more) {
                return Err(Problem::Conflict.into());
            }
            // Now, because the answer to the request can get lost, and then once more for whoever joined in
            // between.
            let members = server.look()?.members.into_iter();
            self.still_read(id, members.map(|one| one.device))?;
            self.still_read(id, server.end_access(None)?)?;
        }
        let last = left!(self.whole(true));
        if is_waiting()? {
            return Ok(Left::Waiting);
        }
        // Our server deletes everything at once.
        if on_server.is_some() && last.reports.iter().any(has_more) {
            return Err(Problem::Conflict.into());
        }
        match self.read_back()? {
            Synced::Synced { .. } => {}
            synced => return Ok(Left::Not(synced)),
        }
        let _lock = self.lock()?;
        let now = self.start()?;
        // Somebody else can have moved on.
        let known = match now.sync.old {
            Some(old) if now.sync.id == id => old.known,
            _ => return Err(Problem::Conflict.into()),
        };
        if let Some(server) = &on_server {
            if storage.unknown()? > 0 {
                return Ok(Left::Not(NEWER));
            }
            server.delete_vault()?;
            return forget(Some(0));
        }
        forget(Some(self.emptied(&*storage, now.device, &known, false)?))
    }
}
