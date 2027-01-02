//! Synced vaults for the y3p apps outside of a browser. It keeps the rules of `spec/sync.md` and of
//! `spec/merging.md`, sections 7 to 10 and 14. What is merged and what a file is, only the core says.
//!
//! Everything here waits for the network, so it runs on a thread of its own. The app gives three
//! things: its open vaults ([`Vaults`]), a way to send a request ([`Http`]), and the logins of Google
//! and Microsoft ([`Logins`]). The vaults are never held while anything waits. If one is locked
//! meanwhile, the call ends with `NotOpen`, and everything that was saved stays right.
//!
//! [`Syncing`] has what can be done with a saved vault, [`Joining`] brings one to this device, and
//! [`Timing`] says when the next sync is due.

mod cloud;
mod devices;
mod drive;
mod error;
mod http;
mod join;
mod lock;
mod merge;
mod moving;
mod names;
mod notes;
mod old;
mod onedrive;
mod place;
mod run;
mod s3;
mod server;
mod sign;
mod storage;
mod time;
mod timing;
mod xml;

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use y3p_client::{Client, Place, Problem, S3Settings, Saving, SyncState, Typed, new_secret};
use y3p_core::{Approval, DeviceId, Env, VaultId, write_pairing};
use zeroize::Zeroizing;

pub use devices::{Device, LostAdder, Removed, StoppedAll};
pub use error::Error;
pub use http::{Account, Answer, Cloud, Http, Logins, NoAnswer, NoLogins, Request, Stop};
pub use join::{JoinFrom, Joined, Joining, Preview};
pub use moving::{Left, Login, Move, Update};
pub use names::read_address;
pub use notes::NoteKind;
pub use run::{Question, Synced, Wish};
pub use s3::{S3Setting, wrong_setting};
pub use timing::{Offline, Pause, Status, Timing};

use devices::done;
use http::{Net, Result};
use lock::{Lock, What};
use merge::Start;
use place::{address_of, cloud_place, is_same, s3_place, server_of, storage_of};

/// The open vaults of the app, which all of its parts share.
pub trait Vaults: Sync {
    type Env: Env;

    fn env(&self) -> Self::Env;

    /// Runs `work` with the client, and nobody else meanwhile. It is quick.
    ///
    /// # Errors
    ///
    /// Why there is no client now.
    fn with<T>(
        &self,
        work: impl FnOnce(&mut Client<Self::Env>) -> T,
    ) -> Result<T, y3p_client::Error>;
}

impl<E: Env + Clone + Send + Sync> Vaults for (Mutex<Client<E>>, E) {
    type Env = E;

    fn env(&self) -> E {
        self.1.clone()
    }

    fn with<T>(&self, work: impl FnOnce(&mut Client<E>) -> T) -> Result<T, y3p_client::Error> {
        let mut client = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        Ok(work(&mut client))
    }
}

/// What an app gives once.
pub struct App<'a, V> {
    pub vaults: &'a V,
    pub http: &'a dyn Http,
    pub logins: &'a dyn Logins,
}

impl<V> Clone for App<'_, V> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<V> Copy for App<'_, V> {}

/// Where a vault that is not synced yet, or moves, will be kept.
pub enum NewPlace<'a> {
    S3(S3Settings),
    /// With an invite, for a new person
    Server {
        address: String,
        invite: Zeroizing<String>,
    },
    /// On the server of another open vault, for the same person.
    Like(VaultId),
    /// Whoever is signed in. y3p makes a folder there, or takes the one of this vault.
    Cloud(&'a Account),
}

/// A code for another device, and the password for it. They are shown once and never saved.
pub struct Code {
    pub code: Zeroizing<String>,
    pub password: Zeroizing<String>,
    /// When it ends, by the clock of this device. Only on our server.
    pub ends_ms: Option<u64>,
}

/// Of a call that first syncs.
pub enum Made<T> {
    Done(T),
    /// The sync did not come to its end: the user has to answer, or it stopped.
    Not(Synced),
}

/// How a vault is synced, for the screens.
pub struct View {
    /// With notes, the last outcome and everything that is not secret.
    pub state: SyncState,
    /// Whose storage it is, where the user signs in.
    pub account: Option<(Cloud, Zeroizing<String>)>,
    /// This access was never asked for, or the answer got lost. The next sync asks.
    pub is_waiting_for_access: bool,
}

/// What can be done with one vault that is open here. Each call reads what is saved, and can be made
/// again after it was cut off at any moment.
///
/// What somebody at an open vault could use to get its next versions, or to end sync for everybody,
/// wants the password or the kit (`typed`). Checking it takes about a second.
pub struct Syncing<'a, V: Vaults> {
    app: App<'a, V>,
    stop: &'a Stop,
    env: V::Env,
    database: PathBuf,
    id: VaultId,
}

impl<'a, V: Vaults> Syncing<'a, V> {
    /// # Errors
    ///
    /// Why there is no client now.
    pub fn new(app: App<'a, V>, id: VaultId, stop: &'a Stop) -> Result<Self> {
        Ok(Self {
            env: app.vaults.env(),
            database: app.vaults.with(|client| client.path().to_owned())?,
            app,
            stop,
            id,
        })
    }

    fn net(&self) -> Net<'_> {
        Net {
            http: self.app.http,
            logins: self.app.logins,
            stop: self.stop,
            env: &self.env,
        }
    }

    /// One step on what is saved now: all of it is saved, or nothing.
    fn save<T>(&self, work: impl FnOnce(&mut Saving<'_, V::Env>) -> Result<T>) -> Result<T> {
        let vaults = self.app.vaults;
        vaults.with(|client| client.save_synced(self.id, work))?
    }

    fn lock(&self) -> Result<Lock> {
        lock::wait(&self.database, self.id, What::Upload, self.stop)
    }

    /// `NotSynced` if there is no storage, or if nobody has asked for the access yet.
    fn start(&self) -> Result<Start> {
        let start = self.save(merge::start)?;
        self.stop.check()?;
        let start = start.filter(|start| start.first().is_none());
        start.ok_or(Error::NotSynced)
    }

    /// Checks what the user typed, and nothing of it is held meanwhile.
    fn ask(&self, typed: Typed<'_>) -> Result<(y3p_client::Asked, Approval)> {
        let asked = self.app.vaults.with(|client| client.ask(self.id))??;
        let approval = asked.approve(typed)?;
        Ok((asked, approval))
    }

    /// `None` if this vault is not synced.
    ///
    /// # Errors
    ///
    /// Those of the client.
    pub fn view(&self) -> Result<Option<View>> {
        let start = self.save(merge::start)?;
        Ok(start.map(|start| View {
            is_waiting_for_access: start.first().is_some(),
            account: place::account_in(&start.place).map(|account| (account.cloud, account.name)),
            state: start.sync,
        }))
    }

    /// The user has read the notes of this kind. They are said again once they were over.
    ///
    /// # Errors
    ///
    /// Those of the client.
    pub fn dismiss(&self, kind: NoteKind) -> Result<()> {
        self.save(|saving| {
            if let Some(sync) = &mut saving.sync {
                notes::dismiss(&mut sync.notes, kind);
            }
            Ok(())
        })
    }

    /// Writes, reads and deletes a small object in a storage that the user typed.
    ///
    /// # Errors
    ///
    /// What is wrong with it.
    pub fn test_s3(&self, settings: &S3Settings) -> Result<()> {
        s3::test(settings, self.id, self.net()).map(drop)
    }

    fn place(&self, new: NewPlace<'_>) -> Result<Place> {
        let (address, first) = match new {
            NewPlace::S3(settings) => return s3_place(settings, self.id, self.net()),
            NewPlace::Cloud(account) => return cloud_place(account, self.id, self.net()),
            NewPlace::Server { address, invite } => {
                let address = read_address(&address).ok_or(Problem::NotStorage)?;
                let first = y3p_client::Access::Invite { code: invite };
                (Zeroizing::new(address), first)
            }
            NewPlace::Like(other) => {
                let like = Syncing::new(self.app, other, self.stop)?.start()?;
                let Place::Server { address, token, .. } = like.place else {
                    return Err(Error::NotSynced);
                };
                (address, y3p_client::Access::Vault { token })
            }
        };
        Ok(Place::Server {
            address,
            token: new_secret(&mut self.app.vaults.env())?,
            first: Some(first),
        })
    }

    /// Connects a vault that is not synced yet, uploads it, and reads that back. After an error that can
    /// pass, each sync goes on with it, until [`Syncing::give_up`].
    ///
    /// # Errors
    ///
    /// `Changed` if it is synced somewhere else already.
    pub fn connect(&self, new: NewPlace<'_>, typed: Typed<'_>) -> Result<Synced> {
        drop(self.ask(typed)?);
        self.connect_to(&self.place(new)?)
    }

    /// Connects a vault that was restored here to the place where its other devices sync, with the id
    /// that this device has already. So what was edited since is not left behind, as it would be if this
    /// device joined as a new one. `from` is what a new device needs too.
    ///
    /// # Errors
    ///
    /// `Gone` if there is no file of this vault, `WrongPlace` for the place of another vault. `Taken` if
    /// the server has used up the id of this device, because somebody removed it: then only joining as a
    /// new device helps, which keeps this vault as an earlier copy.
    pub fn connect_again(&self, from: JoinFrom<'_>, typed: Typed<'_>) -> Result<Synced> {
        drop(self.ask(typed)?);
        let place = join::place_for(self, from)?;
        self.connect_to(&place)
    }

    fn connect_to(&self, place: &Place) -> Result<Synced> {
        let lock = self.lock()?;
        self.save(|saving| {
            let vault = &*saving.vault;
            let new = SyncState::new(saving.env, vault, place, address_of(place))?;
            if let Some(sync) = &saving.sync {
                let before = sync.place.open(vault)?;
                if !is_same(&before, place) {
                    return Err(Error::Changed);
                }
                // An access that was asked for must stay the same one. And a storage that worked before keeps
                // its login.
                let is_asked = place::is_server(&before);
                if is_asked || !sync.is_new {
                    return Ok(());
                }
            }
            saving.sync = Some(SyncState {
                is_new: true,
                ..new
            });
            Ok(())
        })?;
        drop(lock);
        let synced = self.read_back();
        // A code that does not work would stay for ever. Anything else can pass.
        if let Err(Error::Storage {
            problem: Problem::Code | Problem::Taken,
            ..
        }) = synced
        {
            self.give_up()?;
        }
        synced
    }

    /// Takes back a try to connect. Nothing happens if it has worked.
    ///
    /// # Errors
    ///
    /// Those of the client.
    pub fn give_up(&self) -> Result<()> {
        let _lock = self.lock()?;
        self.save(|saving| {
            saving.sync.take_if(|sync| sync.is_new);
            Ok(())
        })
    }

    /// Ends sync on this device. The files stay in the storage.
    ///
    /// # Errors
    ///
    /// Those of the client.
    pub fn disconnect(&self) -> Result<()> {
        let _lock = self.lock()?;
        self.save(|saving| {
            saving.sync = None;
            Ok(())
        })
    }

    /// A code with which another device can join.
    ///
    /// # Errors
    ///
    /// Those of a sync, `StorageChanged` or `InvalidValue` of the core if something was saved meanwhile.
    pub fn pairing(&self, typed: Typed<'_>) -> Result<Made<Code>> {
        let (_, approval) = self.ask(typed)?;
        done!(self.whole(false));
        let lock = self.lock()?;
        let Start { place, device, .. } = self.start()?;
        let own = storage_of(&place, self.id, self.net())?.get(device)?;
        let own = own.ok_or(Problem::Conflict)?;
        let (storage, ends_ms) = self.way_to(&place, None)?;
        let pairing = self.save(|saving| {
            let vault = &*saving.vault;
            Ok(vault.pairing(saving.env, approval, &own.bytes, storage)?)
        })?;
        drop(lock);
        // Hashes its password.
        let (code, password) = write_pairing(&mut self.app.vaults.env(), &pairing)?;
        Ok(Made::Done(Code {
            code: Zeroizing::new(code),
            password,
            ends_ms,
        }))
    }

    /// What a code says about the storage, and when that ends. `device`: on our server, only for this one.
    fn way_to(
        &self,
        place: &Place,
        device: Option<DeviceId>,
    ) -> Result<(y3p_core::Storage, Option<u64>)> {
        use y3p_core::Storage;
        let storage = match place.clone() {
            Place::S3 { settings, .. } => Storage::S3 {
                address: settings.address,
                region: settings.region,
                bucket: settings.bucket,
                folder: settings.folder,
                key_id: settings.key_id,
                secret: settings.secret,
                path_style: settings.path_style,
            },
            Place::GoogleDrive { settings } => Storage::GoogleDrive {
                account_id: settings.account_id,
                account_name: settings.account_name,
                folder_id: settings.folder_id,
            },
            Place::OneDrive { settings } => Storage::OneDrive {
                account_id: settings.account_id,
                account_name: settings.account_name,
            },
            Place::Server { address, .. } => {
                let server = server_of(place, self.id, self.net())?;
                let device_code = new_secret(&mut self.app.vaults.env())?;
                let now = server.look()?.list.time_ms.unwrap_or_default();
                let ends = server.add_code(&device_code, device)?;
                let left = ends.saturating_sub(now);
                let storage = Storage::Server {
                    address,
                    device_code,
                };
                return Ok((storage, Some(self.env.now_ms().saturating_add(left))));
            }
        };
        Ok((storage, None))
    }

    /// On our server: gives a new cursor as soon as something changed, or the same one after 25 seconds.
    /// `None`: this storage cannot tell.
    ///
    /// # Errors
    ///
    /// Those of a request.
    pub fn changed(&self, cursor: Option<&str>) -> Result<Option<String>> {
        let Ok(start) = self.start() else {
            return Ok(None);
        };
        if start.is_removed || !place::is_server(&start.place) {
            return Ok(None);
        }
        let server = server_of(&start.place, self.id, self.net())?;
        Ok(Some(match cursor {
            Some(cursor) => server.wait(cursor)?,
            None => server.look()?.cursor,
        }))
    }

    /// Whether each device of the vault was removed.
    fn in_vault(&self) -> Result<std::collections::BTreeMap<DeviceId, bool>> {
        self.save(|saving| {
            let devices = saving.vault.devices().into_iter();
            Ok(devices.map(|one| (one.id, one.removed)).collect())
        })
    }
}

/// Ids as the files of the storage have them.
pub fn device_name(device: DeviceId) -> String {
    names::device_name(device)
}

type Devices = BTreeSet<DeviceId>;
