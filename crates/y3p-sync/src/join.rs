//! Joining a synced vault: `spec/merging.md`, section 10. All of it stays in memory until the vault is
//! saved, so that a wrong master password can be typed again without a new code.

use y3p_client::{
    Access, OneDriveSettings, Place, Problem, S3Settings, StorageKind, Typed, new_secret,
};
use y3p_core::{
    ClockReport, Credential, DeviceId, Env, Join, Pairing, Report, StoredFile, Vault, VaultId,
    read_pairing,
};
use zeroize::Zeroizing;

use crate::http::{Account, Cloud, MAX_FILE, Net, Result};
use crate::merge::ReadFile;
use crate::place::{account_in, address_of, join_with_code, s3_place, storage_of};
use crate::{App, Error, Stop, Syncing, Vaults, drive, onedrive, read_address, s3};

const MOST_FILES: usize = 64;
const MOST_BYTES: usize = 64 * 1024 * 1024;

/// Where the other devices sync. Everywhere but on our server, there can be more than one vault.
#[derive(Clone, Copy)]
pub enum JoinFrom<'a> {
    Pairing {
        code: &'a str,
        password: &'a str,
    },
    /// With only the kit. The code comes from the command line of the server.
    Server {
        address: &'a str,
        code: &'a str,
    },
    S3(&'a S3Settings),
    Cloud(&'a Account),
}

/// What the app shows before it asks for the master password.
#[derive(Clone)]
pub struct Preview {
    pub kind: StorageKind,
    pub address: String,
    /// Who has to be signed in first.
    pub account: Option<Account>,
    /// Not known yet if somebody has only the kit. If it is here already, joining only helps after this
    /// device was removed.
    pub vault: Option<VaultId>,
}

/// A vault that this device has joined, only in memory: see [`Joining::keep`].
pub struct Joined {
    pub vault: Vault,
    pub reports: Vec<Report>,
    place: Place,
}

/// What a code or a person says about a storage.
pub(crate) fn place_in(storage: &y3p_core::Storage, env: &mut impl Env) -> Result<Place> {
    use y3p_core::Storage;
    Ok(match storage {
        Storage::Server {
            address,
            device_code,
        } => Place::Server {
            address: address.clone(),
            token: new_secret(env)?,
            first: Some(Access::Code {
                code: device_code.clone(),
            }),
        },
        Storage::S3 {
            address,
            region,
            bucket,
            folder,
            key_id,
            secret,
            path_style,
        } => Place::S3 {
            settings: S3Settings {
                address: address.clone(),
                region: region.clone(),
                bucket: bucket.clone(),
                folder: folder.clone(),
                key_id: key_id.clone(),
                secret: secret.clone(),
                path_style: *path_style,
            },
            conditions: false,
        },
        Storage::GoogleDrive {
            account_id,
            account_name,
            folder_id,
        } => Place::GoogleDrive {
            settings: y3p_client::DriveSettings {
                account_id: account_id.clone(),
                account_name: account_name.clone(),
                folder_id: folder_id.clone(),
            },
        },
        Storage::OneDrive {
            account_id,
            account_name,
        } => Place::OneDrive {
            settings: OneDriveSettings {
                account_id: account_id.clone(),
                account_name: account_name.clone(),
            },
        },
    })
}

/// The place, without the folder of the vault if nobody knows that yet.
fn read_from(from: JoinFrom<'_>, env: &mut impl Env) -> Result<(Place, Option<Pairing>)> {
    let place = match from {
        JoinFrom::Pairing { code, password } => {
            let pairing = read_pairing(code, password)?;
            return Ok((place_in(&pairing.storage, env)?, Some(pairing)));
        }
        JoinFrom::Server { address, code } => Place::Server {
            address: Zeroizing::new(read_address(address).ok_or(Problem::NotStorage)?),
            token: new_secret(env)?,
            first: Some(Access::Code {
                code: Zeroizing::new(code.to_owned()),
            }),
        },
        JoinFrom::S3(settings) => Place::S3 {
            settings: settings.clone(),
            conditions: false,
        },
        JoinFrom::Cloud(account) => {
            let (account_id, account_name) = (account.id.clone(), account.name.clone());
            match account.cloud {
                Cloud::GoogleDrive => Place::GoogleDrive {
                    settings: y3p_client::DriveSettings {
                        account_id,
                        account_name,
                        folder_id: Zeroizing::default(),
                    },
                },
                Cloud::OneDrive => Place::OneDrive {
                    settings: OneDriveSettings {
                        account_id,
                        account_name,
                    },
                },
            }
        }
    };
    Ok((place, None))
}

/// The vaults there, with their places. Not for our server, which says it when it lets a device in.
fn vaults_in(place: &Place, net: Net<'_>) -> Result<Vec<(VaultId, Place)>> {
    let same = |vaults: Vec<VaultId>| vaults.into_iter().map(|id| (id, place.clone())).collect();
    let account = || account_in(place).ok_or(Problem::NotStorage);
    Ok(match place {
        Place::Server { .. } => vec![],
        Place::S3 { settings, .. } => same(s3::vaults(settings, net)?),
        Place::OneDrive { .. } => same(onedrive::vaults(&account()?, net)?),
        Place::GoogleDrive { settings } => {
            let vaults = drive::vaults(&account()?, net)?.into_iter();
            let with_folder = vaults.map(|(id, folder)| {
                let settings = y3p_client::DriveSettings {
                    folder_id: Zeroizing::new(folder),
                    ..settings.clone()
                };
                (id, Place::GoogleDrive { settings })
            });
            with_folder.collect()
        }
    })
}

/// For a vault that is here already. `Gone` if it is not there.
pub(crate) fn place_for<V: Vaults>(syncing: &Syncing<'_, V>, from: JoinFrom<'_>) -> Result<Place> {
    let (place, pairing) = read_from(from, &mut syncing.app.vaults.env())?;
    let (id, net) = (syncing.id, syncing.net());
    let place = match pairing {
        Some(pairing) if pairing.vault != id => return Err(y3p_core::Error::WrongPlace.into()),
        Some(_) => place,
        None if matches!(place, Place::Server { .. }) => return Ok(place),
        None => {
            let mut vaults = vaults_in(&place, net)?.into_iter();
            vaults
                .find(|(vault, _)| *vault == id)
                .ok_or(Problem::Gone)?
                .1
        }
    };
    let place = match place {
        Place::Server { .. } => return Ok(place),
        Place::S3 { settings, .. } => s3_place(settings, id, net)?,
        place => place,
    };
    // This must not make a second place for the vault.
    if storage_of(&place, id, net)?.list()?.files.is_empty() {
        return Err(Problem::Gone.into());
    }
    Ok(place)
}

/// What can be wrong with one vault and not with the others in the same place. What says the least comes
/// first. `None`: it is the same for all.
fn rank(error: Error) -> Option<u8> {
    use y3p_core::Error::{
        ClockExhausted, Damaged, NeedsNewerVersion, NotFound, TooLarge, WrongCredential,
    };
    match error {
        Error::Storage {
            problem: Problem::Gone,
            ..
        } => Some(0),
        Error::Client(y3p_client::Error::Core(NotFound)) => Some(1),
        Error::Client(y3p_client::Error::Core(WrongCredential)) => Some(2),
        // From here on, the vault can be the one that somebody looks for.
        Error::Client(y3p_client::Error::Core(
            NeedsNewerVersion | Damaged | TooLarge | ClockExhausted,
        ))
        | Error::Storage {
            problem: Problem::TooLarge | Problem::NotStorage,
            ..
        }
        | Error::Unread(_) => Some(3),
        _ => None,
    }
}

/// A device that joins a vault which others sync. Nothing is saved before [`Joining::keep`].
pub struct Joining<'a, V: Vaults> {
    app: App<'a, V>,
    /// The id that this device will have. The server has to know it first.
    device: DeviceId,
    pairing: Option<Pairing>,
    place: Place,
    vaults: Vec<(VaultId, Place)>,
}

impl<'a, V: Vaults> Joining<'a, V> {
    /// Takes about a second for a pairing code.
    ///
    /// # Errors
    ///
    /// Those of [`read_pairing`]. `NotStorage` if that is no address.
    pub fn new(app: App<'a, V>, from: JoinFrom<'_>) -> Result<Self> {
        let mut env = app.vaults.env();
        let (place, pairing) = read_from(from, &mut env)?;
        Ok(Self {
            app,
            device: DeviceId::random(&mut env)?,
            pairing,
            place,
            vaults: vec![],
        })
    }

    pub fn preview(&self) -> Preview {
        Preview {
            kind: self.place.kind(),
            address: address_of(&self.place),
            account: account_in(&self.place),
            vault: self.pairing.as_ref().map(|pairing| pairing.vault),
        }
    }

    /// Reads the vault. After an error, this can be called again with something else typed. A password
    /// only works with a pairing code.
    ///
    /// # Errors
    ///
    /// `WrongCredential` of the core, `Unread` if a file is missing, and those of the storage.
    pub fn join(&mut self, typed: Typed<'_>, device_name: &str, stop: &Stop) -> Result<Joined> {
        if self.pairing.is_none() && matches!(typed, Typed::Password(_)) {
            return Err(y3p_core::Error::NotFound.into());
        }
        let env = self.app.vaults.env();
        let net = Net {
            http: self.app.http,
            logins: self.app.logins,
            stop,
            env: &env,
        };
        if self.vaults.is_empty() {
            self.vaults = self.connect(net)?;
        }
        let mut last = Problem::Gone.into();
        // Only somebody with the kit alone can have to try more than one.
        for (vault, place) in &self.vaults {
            let joined = read_all(place, *vault, net)
                .and_then(|files| self.open(*vault, place, &files, typed, device_name));
            match joined {
                Ok(joined) => return Ok(joined),
                Err(error) if rank(error).is_none() => return Err(error),
                Err(error) if rank(error) > rank(last) => last = error,
                Err(_) => {}
            }
        }
        Err(last)
    }

    /// Lets this device in, or tests the storage.
    fn connect(&self, net: Net<'_>) -> Result<Vec<(VaultId, Place)>> {
        let known = self.pairing.as_ref().map(|pairing| pairing.vault);
        if let Place::Server {
            address,
            token,
            first: Some(Access::Code { code }),
        } = &self.place
        {
            let vault = join_with_code(net, address, code, (self.device, token))?;
            if known.is_some_and(|known| known != vault) {
                return Err(y3p_core::Error::WrongPlace.into());
            }
            let place = Place::Server {
                address: address.clone(),
                token: token.clone(),
                first: None,
            };
            return Ok(vec![(vault, place)]);
        }
        let mut vaults = match known {
            Some(vault) => vec![(vault, self.place.clone())],
            None => vaults_in(&self.place, net)?,
        };
        let Some((first, _)) = vaults.first() else {
            return Err(Problem::Gone.into());
        };
        if let Place::S3 { settings, .. } = &self.place {
            let tested = s3_place(settings.clone(), *first, net)?;
            for (_, place) in &mut vaults {
                place.clone_from(&tested);
            }
        }
        Ok(vaults)
    }

    fn open(
        &self,
        vault: VaultId,
        place: &Place,
        found: &Found,
        typed: Typed<'_>,
        device_name: &str,
    ) -> Result<Joined> {
        let credential = match (typed, &self.pairing) {
            (Typed::Kit(code), _) => Credential::Recovery(code),
            (Typed::StrictKit(secret, password), _) => Credential::Password { password, secret },
            (Typed::Password(password), Some(pairing)) => Credential::Password {
                password,
                secret: &pairing.secret,
            },
            (Typed::Password(_), None) => return Err(y3p_core::Error::NotFound.into()),
        };
        let files: Vec<_> = found.files.iter().map(stored).collect();
        let listed: Vec<_> = found.files.iter().map(|file| file.device).collect();
        let join = Join {
            vault,
            device: Some(self.device),
            files: &files,
            listed: Some(&listed),
            credential,
            device_name,
            pairing: self.pairing.as_ref(),
        };
        let clock = ClockReport {
            storage_ms: found.time_ms,
            ..ClockReport::default()
        };
        let joined = Vault::join(&mut self.app.vaults.env(), &join, clock)?;
        Ok(Joined {
            vault: joined.vault,
            reports: joined.reports,
            place: place.clone(),
        })
    }

    /// Saves the vault, and it is open. Its first sync is an ordinary one. If this device had it and
    /// was removed, this one takes its place, and what was there becomes an earlier copy.
    ///
    /// Saves the joined vault inside the caller's open client transaction/lock.
    ///
    /// # Errors
    ///
    /// Those of [`y3p_client::Client::keep_joined`]: `HasVault` if it is here already.
    pub fn keep_with(
        self,
        joined: Joined,
        client: &mut y3p_client::Client<V::Env>,
    ) -> Result<VaultId> {
        let address = address_of(&joined.place);
        Ok(client.keep_joined(joined.vault, &joined.place, address)?)
    }

    /// # Errors
    ///
    /// Those of [`y3p_client::Client::keep_joined`]: `HasVault` if it is here already.
    pub fn keep(self, joined: Joined) -> Result<VaultId> {
        let vaults = self.app.vaults;
        vaults.with(|client| self.keep_with(joined, client))?
    }
}

fn stored(file: &ReadFile) -> StoredFile<'_> {
    StoredFile {
        device: file.device,
        bytes: &file.bytes,
    }
}

struct Found {
    files: Vec<ReadFile>,
    /// The clock of the storage
    time_ms: Option<u64>,
}

/// Every file, or none: what one of them has could be missing for good.
fn read_all(place: &Place, vault: VaultId, net: Net<'_>) -> Result<Found> {
    let storage = storage_of(place, vault, net)?;
    let list = storage.list()?;
    if list.files.is_empty() {
        return Err(Problem::Gone.into());
    }
    if list.files.len() > MOST_FILES {
        return Err(Problem::TooLarge.into());
    }
    let asked = net.now_ms();
    let mut files = vec![];
    let mut size = 0_usize;
    for file in list.files {
        let device = file.device;
        let file = storage.get(device)?.ok_or(Error::Unread(device))?;
        if file.bytes.len() > MAX_FILE {
            // A later version may allow more: see section 7 of `spec/merging.md`.
            return Err(if file.bytes.starts_with(b"Y3PV") {
                y3p_core::Error::NeedsNewerVersion.into()
            } else {
                Error::Unread(device)
            });
        }
        size = size.saturating_add(file.bytes.len());
        if size > MOST_BYTES {
            return Err(Problem::TooLarge.into());
        }
        files.push(ReadFile {
            device,
            bytes: file.bytes,
            tag: file.tag,
        });
    }
    let passed = net.now_ms().saturating_sub(asked);
    Ok(Found {
        files,
        time_ms: list.time_ms.map(|time| time.saturating_add(passed)),
    })
}
