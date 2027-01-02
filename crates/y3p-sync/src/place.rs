//! Where a vault is kept: `y3p_client::Place`.

use y3p_client::{Access, OneDriveSettings, Place, Problem, S3Settings};
use y3p_core::{DeviceId, VaultId};

use crate::Error;
use crate::drive::{self, Drive};
use crate::http::{Account, Cloud, Net, Result};
use crate::names::{GOOGLE, GRAPH};
use crate::onedrive::{self, OneDrive};
use crate::s3::{self, S3, bucket_address};
use crate::server::{self, Server};
use crate::storage::Storage;

/// For the user.
pub(crate) fn address_of(place: &Place) -> String {
    match place {
        Place::Server { address, .. } => String::clone(address),
        Place::S3 { settings, .. } => bucket_address(settings).unwrap_or_default(),
        Place::GoogleDrive { .. } => GOOGLE.to_owned(),
        Place::OneDrive { .. } => GRAPH.to_owned(),
    }
}

/// Whether the files are the same ones, also with another login.
pub(crate) fn is_same(a: &Place, b: &Place) -> bool {
    match (a, b) {
        (Place::Server { address: a, .. }, Place::Server { address: b, .. }) => a == b,
        (Place::S3 { settings: a, .. }, Place::S3 { settings: b, .. }) => {
            bucket_address(a) == bucket_address(b) && a.folder == b.folder
        }
        (Place::GoogleDrive { settings: a }, Place::GoogleDrive { settings: b }) => {
            a.account_id == b.account_id && a.folder_id == b.folder_id
        }
        (Place::OneDrive { settings: a }, Place::OneDrive { settings: b }) => {
            a.account_id == b.account_id
        }
        _ => false,
    }
}

/// Whose storage it is, where the user signs in.
pub(crate) fn account_in(place: &Place) -> Option<Account> {
    let (cloud, id, name) = match place {
        Place::GoogleDrive { settings } => (
            Cloud::GoogleDrive,
            &settings.account_id,
            &settings.account_name,
        ),
        Place::OneDrive { settings } => (
            Cloud::OneDrive,
            &settings.account_id,
            &settings.account_name,
        ),
        _ => return None,
    };
    Some(Account {
        cloud,
        id: id.clone(),
        name: name.clone(),
    })
}

pub(crate) fn storage_of<'a>(
    place: &'a Place,
    vault: VaultId,
    net: Net<'a>,
) -> Result<Box<dyn Storage + 'a>> {
    Ok(match place {
        Place::Server { .. } => Box::new(server_of(place, vault, net)?),
        Place::S3 {
            settings,
            conditions,
        } => Box::new(S3::new(settings, vault, *conditions, net)?),
        Place::GoogleDrive { settings } => Box::new(Drive::new(settings, net)?),
        Place::OneDrive { .. } => {
            let account = account_in(place).ok_or(Problem::NotStorage)?;
            Box::new(OneDrive::new(account, vault, net))
        }
    })
}

/// `NotSynced` if it is not on our server.
pub(crate) fn server_of<'a>(place: &'a Place, vault: VaultId, net: Net<'a>) -> Result<Server<'a>> {
    match place {
        Place::Server { address, token, .. } => Ok(Server {
            address,
            token,
            vault,
            net,
        }),
        _ => Err(Error::NotSynced),
    }
}

pub(crate) fn is_server(place: &Place) -> bool {
    matches!(place, Place::Server { .. })
}

pub(crate) fn s3_place(settings: S3Settings, vault: VaultId, net: Net<'_>) -> Result<Place> {
    Ok(Place::S3 {
        conditions: s3::test(&settings, vault, net)?,
        settings,
    })
}

/// Makes the folder of this vault, if there is none.
pub(crate) fn cloud_place(account: &Account, vault: VaultId, net: Net<'_>) -> Result<Place> {
    Ok(match account.cloud {
        Cloud::GoogleDrive => Place::GoogleDrive {
            settings: drive::new_folder(account, vault, net)?,
        },
        Cloud::OneDrive => {
            onedrive::new_folder(account, vault, net)?;
            Place::OneDrive {
                settings: OneDriveSettings {
                    account_id: account.id.clone(),
                    account_name: account.name.clone(),
                },
            }
        }
    })
}

/// Lets this device in at our server, with what `first` says.
pub(crate) fn ask_for_access(
    net: Net<'_>,
    address: &str,
    first: &Access,
    vault: VaultId,
    device: (DeviceId, &str),
) -> Result<()> {
    let login = |token| Server {
        address,
        token,
        vault,
        net,
    };
    match first {
        // Somebody typed the address, and the code is a secret.
        Access::Invite { code } => {
            server::find(&net, address)?;
            server::join(&net, address, code, device, Some(vault))?;
            Ok(())
        }
        Access::Code { code } => {
            if join_with_code(net, address, code, device)? == vault {
                Ok(())
            } else {
                Err(y3p_core::Error::WrongPlace.into())
            }
        }
        Access::Vault { token } => server::add_vault(&login(token), vault, device),
        Access::Copied { token } => server::add_device(&login(token), device),
    }
}

/// Gives the vault for which the code is. Somebody can have typed the address, and the code is a secret.
pub(crate) fn join_with_code(
    net: Net<'_>,
    address: &str,
    code: &str,
    device: (DeviceId, &str),
) -> Result<VaultId> {
    server::find(&net, address)?;
    server::join(&net, address, code, device, None)
}
