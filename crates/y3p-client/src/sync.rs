//! What a device saves about the storage of a synced vault. The crate `y3p-sync` has everything that
//! talks to one.

use std::collections::{BTreeMap, BTreeSet};

use base64ct::{Base64UrlUnpadded, Encoding};
use serde::{Deserialize, Serialize};
use y3p_core::crypto::VaultKey;
use y3p_core::{
    DeviceId, EntryId, Env, LocalPurpose, Report, Saved, SavedState, Vault, VaultId, open_local,
    seal_local,
};
use zeroize::Zeroizing;

use crate::Error;

type Text = Zeroizing<String>;

/// Where a vault is kept, with the login. As JSON, it is what the extension saves too.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
pub enum Place {
    /// `first`: the server does not know this token yet.
    Server {
        address: Text,
        token: Text,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        first: Option<Access>,
    },
    /// `conditions`: whether the service obeyed them when it was tested.
    S3 {
        settings: S3Settings,
        conditions: bool,
    },
    /// Without a login: each device signs in by itself.
    GoogleDrive {
        settings: DriveSettings,
    },
    OneDrive {
        settings: OneDriveSettings,
    },
}

/// How this device gets access to our server. It is saved before it is asked for, so that it can be
/// asked for again.
#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum Access {
    /// For a new person.
    Invite { code: Text },
    /// Another vault of the person with this token.
    Vault { token: Text },
    /// A code for this device, from another one or from the owner of the server.
    Code { code: Text },
    /// This device has a new id. The token is that of the old one.
    Copied { token: Text },
}

#[derive(Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct S3Settings {
    pub address: Text,
    pub region: Text,
    pub bucket: Text,
    /// Empty without a folder.
    pub folder: Text,
    pub key_id: Text,
    pub secret: Text,
    pub path_style: bool,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DriveSettings {
    pub account_id: Text,
    /// For people.
    pub account_name: Text,
    /// Of the folder of the vault.
    pub folder_id: Text,
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct OneDriveSettings {
    pub account_id: Text,
    /// For people.
    pub account_name: Text,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum StorageKind {
    Server,
    S3,
    GoogleDrive,
    OneDrive,
}

impl Place {
    pub fn kind(&self) -> StorageKind {
        match self {
            Self::Server { .. } => StorageKind::Server,
            Self::S3 { .. } => StorageKind::S3,
            Self::GoogleDrive { .. } => StorageKind::GoogleDrive,
            Self::OneDrive { .. } => StorageKind::OneDrive,
        }
    }
}

/// A place, encrypted for this vault and device id.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SealedPlace(String);

impl SealedPlace {
    /// # Errors
    ///
    /// Those of the core.
    pub fn seal(env: &mut impl Env, vault: &Vault, place: &Place) -> Result<Self, Error> {
        seal(env, vault.key(), vault.id(), vault.device(), place)
    }

    /// # Errors
    ///
    /// `Damaged` if it is not for this vault and device id.
    pub fn open(&self, vault: &Vault) -> Result<Place, Error> {
        self.open_for(vault.key(), vault.id(), vault.device())
    }

    fn open_for(&self, key: &VaultKey, vault: VaultId, device: DeviceId) -> Result<Place, Error> {
        let sealed = Base64UrlUnpadded::decode_vec(&self.0).map_err(|_| Error::DamagedDatabase)?;
        let plain = open_local(key, vault, device, LocalPurpose::Storage, &sealed)?;
        serde_json::from_slice(&plain).map_err(|_| Error::DamagedDatabase)
    }
}

fn seal(
    env: &mut impl Env,
    key: &VaultKey,
    vault: VaultId,
    device: DeviceId,
    place: &Place,
) -> Result<SealedPlace, Error> {
    let plain = Zeroizing::new(serde_json::to_vec(place).map_err(|_| Error::Unavailable)?);
    let sealed = seal_local(env, key, vault, device, LocalPurpose::Storage, &plain)?;
    Ok(SealedPlace(Base64UrlUnpadded::encode_string(&sealed)))
}

/// The file of a device that was merged last.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct KnownFile {
    pub tag: String,
    /// When it was read.
    pub at_ms: u64,
}

/// An upload that began.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sent {
    pub file: [u8; 32],
    /// The kit that opens it. `None` also if the password of its time is needed and is another one now.
    pub kit: Option<String>,
}

/// An upload that this device has read back, so the kit opens it if this device is gone.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadBack {
    #[serde(flatten)]
    pub sent: Sent,
    pub at_ms: u64,
    /// What is in it, sealed: see [`Vault::mark_of`].
    pub mark: Vec<u8>,
}

/// The place that a vault has left. It is only read, apart from the notice that the vault has moved.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OldPlace {
    pub kind: StorageKind,
    pub address: String,
    pub place: SealedPlace,
    #[serde(with = "by_device")]
    pub known: BTreeMap<DeviceId, KnownFile>,
    /// When to read it once more, and leave the notice. `None`: it is there, or nobody can leave it any
    /// more.
    pub notice_due_ms: Option<u64>,
    /// The removed devices whose access there is over. Only on our server.
    #[serde(with = "devices")]
    pub ended: BTreeSet<DeviceId>,
    /// When to try that again.
    pub end_due_ms: u64,
    /// Whom a removed device let in there. Nobody reads what they saved.
    #[serde(with = "devices")]
    pub strangers: BTreeSet<DeviceId>,
    /// Who had access there until this device ended it for all. What they saved is still read.
    #[serde(with = "devices")]
    pub readers: BTreeSet<DeviceId>,
}

/// The place to which a vault moves, until that has let this device in.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct NextPlace {
    pub address: String,
    pub place: SealedPlace,
}

/// Why the storage cannot be used.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Problem {
    /// Nobody could be reached.
    Offline,
    /// The answer did not come in time, or stopped.
    Slow,
    /// The login is not valid (any more).
    Refused,
    /// There is no such vault, folder or bucket.
    Gone,
    /// Another file is there than expected.
    Conflict,
    Full,
    TooLarge,
    Busy,
    /// The answer is not from such a service, or was cut off.
    NotStorage,
    /// The clock of this device is wrong, and the service refuses it.
    Clock,
    /// The service has another region than the settings.
    Region,
    /// The user has to sign in again.
    SignIn,
    /// The user is signed in to another account than that of the vault.
    Account,
    /// This code of our server is not valid (any more).
    Code,
    /// Our server knows this vault already, or the id of this device is used up.
    Taken,
}

/// Why a sync ended, for good or until the user does something.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Stopped {
    /// This device was removed by another one.
    Removed,
    /// With what the others have, the vault would be over a limit.
    TooLargeTogether,
    /// The vault is over 4 MiB.
    TooLarge,
    /// A file of this device is from a newer version.
    NewerVersion,
    /// Another device says that the storage is another one now.
    Moved,
    /// Another device says that there is a new vault, with new keys.
    FreshKeys,
}

/// What the last sync came to.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Outcome {
    /// The storage has all that is here.
    Synced,
    /// All but the files of these devices.
    Partly(#[serde(with = "devices")] BTreeSet<DeviceId>),
    /// Something here is not in the storage, and a later sync brings it.
    Waiting,
    /// The user has to say which entries stay.
    Asks,
    Stopped(Stopped),
    Failed(Problem),
}

/// What the user should know about one device or entry, until they dismiss it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Note {
    /// The storage lost its file.
    Missing(#[serde(with = "device")] DeviceId),
    /// The storage gave an older file than somebody has seen, or another one.
    Older(#[serde(with = "device")] DeviceId),
    Unreadable(#[serde(with = "device")] DeviceId),
    /// Only a newer version can read its file.
    Newer(#[serde(with = "device")] DeviceId),
    /// It was removed, and saved something since.
    RemovedChanged(#[serde(with = "device")] DeviceId),
    /// The storage lost the file of this device, or gave an old one. It gets it again.
    Lost,
    /// This entry was erased, and is back because somebody had changed it.
    Back(#[serde(with = "entry")] EntryId),
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncNotes {
    pub shown: BTreeSet<Note>,
    /// Dismissed, but still so. They are said again after it was over once.
    pub hidden: BTreeSet<Note>,
}

/// Where a vault is kept, and what this device knows of that place. Only the places in it are secret.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SyncState {
    /// Random, and new whenever the place, the login or the id of this device changes.
    pub id: [u8; 16],
    pub kind: StorageKind,
    /// For the user.
    pub address: String,
    pub place: SealedPlace,
    /// The files that were merged.
    #[serde(with = "by_device")]
    pub known: BTreeMap<DeviceId, KnownFile>,
    /// It has never worked yet, so the user can take it back.
    pub is_new: bool,
    /// The user wants everything on the server deleted, and all of it is here. The answer to that can get
    /// lost.
    pub is_deleting: bool,
    pub sent: Option<Sent>,
    pub copy: Option<ReadBack>,
    pub old: Option<OldPlace>,
    /// The other devices of the vault that have saved nothing here since it moved.
    #[serde(with = "devices")]
    pub waiting: BTreeSet<DeviceId>,
    pub next: Option<NextPlace>,
    /// By how many milliseconds the clock of the storage is ahead of this one. Only if that is more than
    /// a day.
    pub ahead_ms: Option<i64>,
    pub notes: SyncNotes,
    pub last: Option<Outcome>,
    /// When everything here and there was the same.
    pub synced_at_ms: Option<u64>,
}

impl SyncState {
    /// For a place of which nothing is known yet.
    ///
    /// # Errors
    ///
    /// Those of the core.
    pub fn new(
        env: &mut impl Env,
        vault: &Vault,
        place: &Place,
        address: String,
    ) -> Result<Self, Error> {
        Ok(Self {
            id: new_id(env)?,
            kind: place.kind(),
            address,
            place: SealedPlace::seal(env, vault, place)?,
            known: BTreeMap::new(),
            is_new: false,
            is_deleting: false,
            sent: None,
            copy: None,
            old: None,
            waiting: BTreeSet::new(),
            next: None,
            ahead_ms: None,
            notes: SyncNotes::default(),
            last: None,
            synced_at_ms: None,
        })
    }

    /// Whether the storage gave back the last upload as it was sent.
    pub fn is_read_back(&self) -> bool {
        let sent = self.sent.as_ref().map(|sent| sent.file);
        sent.is_some() && self.copy.as_ref().map(|copy| copy.sent.file) == sent
    }

    /// After this device got a new id. On our server a token is for one id, so it needs another one.
    pub(crate) fn for_new_device(
        self,
        env: &mut impl Env,
        vault: &Vault,
        old: DeviceId,
    ) -> Result<Self, Error> {
        let open = |sealed: &SealedPlace| sealed.open_for(vault.key(), vault.id(), old);
        let mut place = open(&self.place)?;
        if let Place::Server { token, first, .. } = &mut place {
            let before = std::mem::replace(token, new_secret(env)?);
            // One that nobody has yet is asked for with the new id.
            first.get_or_insert(Access::Copied { token: before });
        }
        let left = match self.old {
            Some(left) => Some(OldPlace {
                place: SealedPlace::seal(env, vault, &open(&left.place)?)?,
                // Our server lets this device read there with the old login, but knows no file of the
                // new id.
                notice_due_ms: left
                    .notice_due_ms
                    .filter(|_| left.kind != StorageKind::Server),
                ..left
            }),
            None => None,
        };
        Ok(Self {
            id: new_id(env)?,
            place: SealedPlace::seal(env, vault, &place)?,
            is_deleting: false,
            sent: None,
            copy: None,
            next: None,
            old: left,
            ..self
        })
    }
}

fn new_id(env: &mut impl Env) -> Result<[u8; 16], Error> {
    let mut id = [0; 16];
    env.fill_random(&mut id)?;
    Ok(id)
}

/// A token or code for our server: 32 random bytes in base64url.
///
/// # Errors
///
/// `RandomFailed`.
pub fn new_secret(env: &mut impl Env) -> Result<Zeroizing<String>, Error> {
    let mut bytes = Zeroizing::new([0; 32]);
    env.fill_random(&mut *bytes)?;
    Ok(Zeroizing::new(Base64UrlUnpadded::encode_string(&*bytes)))
}

/// What a sync changes in one step: see [`Client::save_synced`](crate::Client::save_synced).
pub struct Saving<'a, E> {
    pub env: &'a mut E,
    pub vault: &'a mut Vault,
    /// What is saved now.
    pub saved: &'a Saved,
    /// `None` if the vault is not synced. What is here in the end is saved.
    pub sync: Option<SyncState>,
    /// A new state for the saved file.
    pub state: Option<SavedState>,
    /// This file in place of one that is sealed in the end, and only if it was made here.
    pub sealed: Option<Saved>,
    /// What changed came from other devices. So the user may not know a new password or kit: the old
    /// one still opens the vault here, until [`Client::confirm_access`](crate::Client::confirm_access).
    pub is_from_others: bool,
}

/// What each report of a round is called, for the user.
impl Note {
    pub fn of(report: &Report) -> Option<Self> {
        Some(match *report {
            Report::Missing(device) => Self::Missing(device),
            Report::OlderThanKnown(device) | Report::DifferentThanKnown(device) => {
                Self::Older(device)
            }
            Report::Unreadable(device) => Self::Unreadable(device),
            Report::NotRecognised(device) | Report::NeedsNewerVersion(device) => {
                Self::Newer(device)
            }
            Report::RemovedDeviceChanged(device) => Self::RemovedChanged(device),
            Report::StorageWentBack => Self::Lost,
            Report::EntryCameBack(entry) => Self::Back(entry),
            _ => return None,
        })
    }
}

/// Ids as hex.
macro_rules! hex {
    ($module:ident, $id:ident, $number:ty, $length:literal) => {
        mod $module {
            use serde::{Deserialize, Deserializer, Serializer, de::Error};
            use y3p_core::$id;

            pub fn serialize<S: Serializer>(id: &$id, to: S) -> Result<S::Ok, S::Error> {
                let number = <$number>::from_be_bytes(id.0);
                to.serialize_str(&format!(concat!("{:0", $length, "x}"), number))
            }

            pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<$id, D::Error> {
                let text = String::deserialize(from)?;
                <$number>::from_str_radix(&text, 16)
                    .map(|number| $id(number.to_be_bytes()))
                    .map_err(D::Error::custom)
            }
        }
    };
}
hex!(device, DeviceId, u64, "16");
hex!(entry, EntryId, u128, "32");

#[derive(PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
struct Hex(#[serde(with = "device")] DeviceId);

mod by_device {
    use std::collections::BTreeMap;

    use serde::{Deserialize, Deserializer, Serialize, Serializer};
    use y3p_core::DeviceId;

    use super::{Hex, KnownFile};

    pub fn serialize<S: Serializer>(
        files: &BTreeMap<DeviceId, KnownFile>,
        to: S,
    ) -> Result<S::Ok, S::Error> {
        let files = files.iter().map(|(device, file)| (Hex(*device), file));
        files.collect::<BTreeMap<_, _>>().serialize(to)
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(
        from: D,
    ) -> Result<BTreeMap<DeviceId, KnownFile>, D::Error> {
        let files = BTreeMap::<Hex, KnownFile>::deserialize(from)?;
        Ok(files.into_iter().map(|(hex, file)| (hex.0, file)).collect())
    }
}

mod devices {
    use std::collections::BTreeSet;

    use serde::{Deserialize, Deserializer, Serializer};
    use y3p_core::DeviceId;

    use super::Hex;

    pub fn serialize<S: Serializer>(ids: &BTreeSet<DeviceId>, to: S) -> Result<S::Ok, S::Error> {
        to.collect_seq(ids.iter().map(|id| Hex(*id)))
    }

    pub fn deserialize<'de, D: Deserializer<'de>>(from: D) -> Result<BTreeSet<DeviceId>, D::Error> {
        Ok(Vec::<Hex>::deserialize(from)?
            .into_iter()
            .map(|hex| hex.0)
            .collect())
    }
}

#[cfg(test)]
mod tests {
    use y3p_core::crypto::HashSetting;
    use y3p_core::{
        Answers, ClockReport, Credential, DeviceId, Join, Saved, StoredFile, Vault, VaultId,
    };
    use zeroize::Zeroizing;

    use super::{Access, KnownFile, Outcome, Place, S3Settings, SealedPlace, SyncState};
    use crate::tests::{
        NEW, OTHER, PASSWORD, add, change_password, device, login, names, names_in_copies,
        take_copy, two_states, unlock,
    };
    use crate::{Client, Error, System, Typed};

    const WRONG: Error = Error::Core(y3p_core::Error::WrongCredential);

    fn text(text: &str) -> Zeroizing<String> {
        Zeroizing::new(text.to_owned())
    }

    fn server(token: &str) -> Place {
        Place::Server {
            address: text("https://sync.example"),
            token: text(token),
            first: None,
        }
    }

    fn connect(client: &mut Client<System>, id: VaultId, place: &Place) {
        client
            .save_synced(id, |saving| {
                let address = "https://sync.example".to_owned();
                let sync = SyncState::new(saving.env, saving.vault, place, address)?;
                saving.sync = Some(sync);
                Ok::<_, Error>(())
            })
            .unwrap();
    }

    fn sync_of(client: &mut Client<System>, id: VaultId) -> Option<(SyncState, Place)> {
        client
            .save_synced(id, |saving| {
                let Some(sync) = saving.sync.clone() else {
                    return Ok::<_, Error>(None);
                };
                let place = sync.place.open(saving.vault)?;
                Ok(Some((sync, place)))
            })
            .unwrap()
    }

    fn saved(client: &mut Client<System>, id: VaultId) -> Saved {
        let saved = client.save_synced(id, |saving| Ok::<_, Error>(saving.saved.clone()));
        saved.unwrap()
    }

    /// Another device that has joined from this file.
    fn join(client: &mut Client<System>, id: VaultId) -> Vault {
        let file = saved(client, id).file;
        let (this, secret) = client
            .read(id, |vault, _| Ok((vault.device(), vault.secret())))
            .unwrap();
        let files = [StoredFile {
            device: this,
            bytes: &file,
        }];
        let join = Join {
            vault: id,
            device: None,
            files: &files,
            listed: None,
            credential: Credential::Password {
                password: PASSWORD,
                secret: &secret,
            },
            device_name: "Laptop",
            pairing: None,
        };
        let joined = Vault::join(&mut System, &join, ClockReport::default());
        joined.unwrap().vault
    }

    fn merge(client: &mut Client<System>, id: VaultId, other: &mut Vault) {
        let file = other.seal(&mut System, None).unwrap().file;
        let files = [StoredFile {
            device: other.device(),
            bytes: &file,
        }];
        client
            .save_synced(id, |saving| {
                saving.is_from_others = true;
                let vault = &mut *saving.vault;
                let mut round =
                    vault.prepare_round(saving.env, &files, None, Answers::default())?;
                vault.finish_round(&mut round, Some(saving.saved))?;
                Ok::<_, Error>(())
            })
            .unwrap();
    }

    #[test]
    fn a_password_that_another_device_changed_works_until_the_user_has_the_new_one() {
        for shows in [false, true] {
            let (folder, mut client, id) = device();
            add(&mut client, id, "first").unwrap();
            add(&mut client, id, "second").unwrap();
            let mut other = join(&mut client, id);
            let secret = other.secret();
            let old = Credential::Password {
                password: PASSWORD,
                secret: &secret,
            };
            let approval = other.approve(old, None).unwrap();
            other
                .change_password(&mut System, approval, OTHER, HashSetting::LowMemory)
                .unwrap();
            merge(&mut client, id, &mut other);
            // Otherwise these push it out of the earlier copies.
            for number in 0..8 {
                add(&mut client, id, &format!("{number:02}")).unwrap();
            }
            assert!(client.old_access(id).unwrap().password);
            // Also for what needs the password.
            let asked = client.ask(id).unwrap();
            drop(asked.approve(Typed::Password(PASSWORD)).unwrap());
            drop(client);

            let mut client = folder.open();
            unlock(&mut client, id, Typed::Password(PASSWORD)).unwrap();
            assert_eq!(names(&mut client, id).len(), 10);
            assert!(client.old_access(id).unwrap().password);
            if shows {
                let asked = client.ask(id).unwrap();
                assert!(
                    matches!(asked.show(Typed::Password(PASSWORD)), Err(error) if error == WRONG)
                );
                let shown = asked.show(Typed::Password(OTHER)).unwrap();
                client.confirm_access(id, Some(&shown)).unwrap();
            } else {
                client.lock(id);
                unlock(&mut client, id, Typed::Password(OTHER)).unwrap();
            }
            assert!(!client.old_access(id).unwrap().password);
            client.lock(id);
            assert_eq!(
                unlock(&mut client, id, Typed::Password(PASSWORD)),
                Err(WRONG)
            );
            unlock(&mut client, id, Typed::Password(OTHER)).unwrap();
        }
    }

    #[test]
    fn a_new_password_of_this_device_ends_the_old_ones() {
        let (_folder, mut client, id) = device();
        let mut other = join(&mut client, id);
        let secret = other.secret();
        let old = Credential::Password {
            password: PASSWORD,
            secret: &secret,
        };
        let approval = other.approve(old, None).unwrap();
        other
            .change_password(&mut System, approval, "a third one", HashSetting::LowMemory)
            .unwrap();
        merge(&mut client, id, &mut other);
        let asked = client.ask(id).unwrap();
        let approval = asked.approve(Typed::Password(PASSWORD)).unwrap();
        client
            .change(id, None, |vault, env| {
                vault.change_password(env, approval, OTHER, HashSetting::LowMemory)
            })
            .unwrap();
        assert!(!client.old_access(id).unwrap().password);
        client.lock(id);
        for typed in [PASSWORD, "a third one"] {
            let opened = unlock(&mut client, id, Typed::Password(typed));
            assert_eq!(opened, Err(WRONG));
        }
    }

    #[test]
    fn a_sync_that_fails_leaves_nothing() {
        let (folder, mut client, id) = device();
        connect(&mut client, id, &server("token"));
        let before = sync_of(&mut client, id).unwrap();
        let failed = client.save_synced(id, |saving| {
            saving
                .vault
                .add_entry(saving.env, y3p_core::EntryType::Password, login("a", "b"))?;
            saving.sync = None;
            Err::<(), _>(Error::Unavailable)
        });
        assert_eq!(failed, Err(Error::Unavailable));
        assert!(names(&mut client, id).is_empty());
        assert!(sync_of(&mut client, id).unwrap() == before);
        // And what worked is saved.
        client
            .save_synced(id, |saving| {
                let sync = saving.sync.as_mut().unwrap();
                sync.last = Some(Outcome::Synced);
                let known = KnownFile {
                    tag: "tag".to_owned(),
                    at_ms: 5,
                };
                sync.known.insert(DeviceId([0xab; 8]), known);
                Ok::<_, Error>(())
            })
            .unwrap();
        let now = sync_of(&mut client, id).unwrap();
        drop(client);
        let mut client = folder.open();
        unlock(&mut client, id, Typed::Password(PASSWORD)).unwrap();
        assert!(sync_of(&mut client, id).unwrap() == now);
        assert_eq!(now.0.last, Some(Outcome::Synced));
        client.lock(id);
        let locked = client.save_synced(id, |_| Ok::<_, Error>(()));
        assert_eq!(locked, Err(Error::NotOpen));
    }

    /// Sync goes on, but the server knows neither the new id nor its login.
    #[test]
    fn a_device_with_a_new_id_asks_for_access_of_its_own() {
        for has_asked in [true, false] {
            let (folder, id, _) = two_states(&NEW);
            let mut client = folder.open();
            // As it was before the two states: nobody can change a vault that has two.
            let old = client.store.read(id).unwrap().device;
            let first = (!has_asked).then(|| Access::Invite { code: text("code") });
            let place = Place::Server {
                address: text("https://sync.example"),
                token: text("before"),
                first,
            };
            let secret = client.store.read(id).unwrap().secret;
            let credential = Credential::Password {
                password: PASSWORD,
                secret: &secret,
            };
            let kept = client.store.read(id).unwrap();
            let clock = ClockReport::default();
            let vault = Vault::unlock(&System, &kept.saved, (id, old), credential, clock);
            let mut sync =
                SyncState::new(&mut System, &vault.unwrap(), &place, String::new()).unwrap();
            sync.sent = Some(super::Sent {
                file: [1; 32],
                kit: None,
            });
            let change = client.store.change().unwrap();
            change.save_sync(id, Some(&sync)).unwrap();
            change.commit().unwrap();

            take_copy(&mut client).unwrap();
            let (now, place) = sync_of(&mut client, id).unwrap();
            assert_ne!(now.id, sync.id);
            assert_eq!(now.sent, None);
            let Place::Server { token, first, .. } = place else {
                panic!();
            };
            assert_ne!(*token, "before");
            let expected = if has_asked {
                Access::Copied {
                    token: text("before"),
                }
            } else {
                Access::Invite { code: text("code") }
            };
            assert!(first == Some(expected));
        }
    }

    #[test]
    fn a_joined_vault_only_takes_the_place_of_a_removed_device() {
        let (_folder, mut client, id) = device();
        let file = saved(&mut client, id).file;
        let this = client.read(id, |vault, _| Ok(vault.device())).unwrap();
        let place = server("token");
        let joined = join(&mut client, id);
        let kept = client.keep_joined(joined, &place, String::new());
        assert_eq!(kept, Err(Error::HasVault(id)));

        let mut joined = join(&mut client, id);
        add(&mut client, id, "only here").unwrap();
        joined.remove_device(&System, this, Some(&file)).unwrap();
        let new = joined.device();
        client
            .keep_joined(joined, &place, "where".to_owned())
            .unwrap();
        let (sync, found) = sync_of(&mut client, id).unwrap();
        assert!(found == place);
        assert_eq!(sync.address, "where");
        let now = client.read(id, |vault, _| Ok(vault.device())).unwrap();
        assert_eq!(now, new);
        assert!(names(&mut client, id).is_empty());
        let copies = names_in_copies(&mut client, id);
        assert!(copies.contains(&vec!["only here".to_owned()]));
        // Its old state is no reason to lock anybody out.
        change_password(&mut client, id);
    }

    #[test]
    fn a_place_is_saved_as_in_the_extension_and_only_for_this_device() {
        let (_folder, mut client, id) = device();
        let place = Place::S3 {
            settings: S3Settings {
                address: text("https://s3.example"),
                region: text("eu-1"),
                bucket: text("vaults"),
                folder: text("y3p"),
                key_id: text("key"),
                secret: text("s3cret"),
                path_style: true,
            },
            conditions: false,
        };
        assert_eq!(
            serde_json::to_string(&place).unwrap(),
            "{\"type\":\"s3\",\"settings\":{\"address\":\"https://s3.example\",\"region\":\"eu-1\",\
             \"bucket\":\"vaults\",\"folder\":\"y3p\",\"keyId\":\"key\",\"secret\":\"s3cret\",\
             \"pathStyle\":true},\"conditions\":false}"
        );
        let code = text("code");
        let first = Some(Access::Code { code });
        let asked = Place::Server {
            address: text("https://a.example"),
            token: text("t"),
            first,
        };
        assert_eq!(
            serde_json::to_string(&asked).unwrap(),
            "{\"type\":\"server\",\"address\":\"https://a.example\",\"token\":\"t\",\
             \"first\":{\"type\":\"code\",\"code\":\"code\"}}"
        );
        connect(&mut client, id, &place);
        let (sync, _) = sync_of(&mut client, id).unwrap();
        let text = serde_json::to_string(&sync).unwrap() + &format!("{sync:?}");
        assert!(!text.contains("s3cret") && !text.contains("vaults"));
        let other = join(&mut client, id);
        assert!(sync.place.open(&other).is_err());
        let damaged = SealedPlace("*".to_owned());
        assert!(damaged.open(&other).is_err());
    }
}
