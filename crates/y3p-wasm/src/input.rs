//! What JavaScript gives to the core. Classes stand for structures and enums:
//! `packages/core` makes them from plain objects.

use std::mem::take;
use std::rc::Rc;

use js_sys::Uint8Array;
use wasm_bindgen::prelude::*;
use y3p_core::crypto::{MasterPassword, RecoveryCode, SecretKey, VaultKey};
use y3p_core::limits::{MAX_LOCAL_FILE_BYTES, MAX_UPLOAD_BYTES};
use y3p_core::{
    ClockReport, DeviceId, Edit, EntryId, Error, FinishedUpload, Kit, NewEntry, OtpSettings,
    SavedState, SitePasskey, SiteRecoveryCode, StoredFile, read_kit,
};
use zeroize::{Zeroize, Zeroizing};

use crate::{Pairing, Result};

/// Copies bytes that can be secret.
pub fn bytes(array: &Uint8Array) -> Result<Zeroizing<Vec<u8>>> {
    let length = usize::try_from(array.length()).map_err(|_| Error::OutOfMemory)?;
    let mut bytes = Zeroizing::new(Vec::new());
    bytes
        .try_reserve_exact(length)
        .map_err(|_| Error::OutOfMemory)?;
    bytes.resize(length, 0);
    array.copy_to(&mut bytes);
    Ok(bytes)
}

/// Copies UTF-8. The core has no other text.
pub fn text(array: &Uint8Array) -> Result<Zeroizing<String>> {
    match String::from_utf8(take(&mut *bytes(array)?)) {
        Ok(text) => Ok(text.into()),
        Err(error) => {
            error.into_bytes().zeroize();
            Err(Error::InvalidValue.into())
        }
    }
}

/// Copies something that is public, such as an id. Any other length gives `InvalidValue`.
pub fn fixed<const N: usize>(array: &Uint8Array) -> Result<[u8; N]> {
    let bytes = bytes(array)?;
    let fixed = bytes[..].try_into().map_err(|_| Error::InvalidValue)?;
    Ok(fixed)
}

/// Looks at a secret where it is: `fixed` would leave a copy on the stack.
pub fn passkey_secret(bytes: &[u8]) -> Result<&[u8; 32]> {
    Ok(bytes.try_into().map_err(|_| Error::InvalidValue)?)
}

/// Copies a file. Of one that is over the limit, the core only looks at the first bytes,
/// or refuses it. So the rest is left out: the memory of an instance never shrinks.
fn file(array: &Uint8Array, limit: usize) -> Result<Vec<u8>> {
    let end = u32::try_from(limit.saturating_add(1)).map_err(|_| Error::TooLarge)?;
    let mut bytes = if array.length() > end {
        bytes(&array.subarray(0, end))?
    } else {
        bytes(array)?
    };
    Ok(take(&mut *bytes))
}

/// Copies a file that was read from storage.
pub fn stored_file(array: &Uint8Array) -> Result<Vec<u8>> {
    file(array, MAX_UPLOAD_BYTES)
}

/// Copies a file that this device or its user kept.
pub fn local_file(array: &Uint8Array) -> Result<Vec<u8>> {
    file(array, MAX_LOCAL_FILE_BYTES)
}

/// Copies ids that are joined into one array.
fn ids<const N: usize>(array: &Uint8Array) -> Result<Vec<[u8; N]>> {
    let bytes = bytes(array)?;
    let (ids, rest) = bytes.as_chunks();
    if !rest.is_empty() {
        return Err(Error::InvalidValue.into());
    }
    Ok(ids.to_vec())
}

pub fn device_ids(array: &Uint8Array) -> Result<Vec<DeviceId>> {
    Ok(ids(array)?.into_iter().map(DeviceId).collect())
}

pub fn entry_ids(array: &Uint8Array) -> Result<Vec<EntryId>> {
    Ok(ids(array)?.into_iter().map(EntryId).collect())
}

/// An enum of the core whose variants have names in JavaScript.
macro_rules! names {
    ($($name:ident: $core:path { $($variant:ident = $text:tt,)* })*) => {
        $(
            #[wasm_bindgen]
            #[derive(Clone, Copy)]
            pub enum $name {
                $($variant = $text,)*
            }

            impl $name {
                /// JavaScript can give any string.
                #[allow(dead_code, reason = "some only go out")]
                pub fn read(self) -> Result<$core> {
                    type Core = $core;
                    match self {
                        $(Self::$variant => Ok(Core::$variant),)*
                        _ => Err(Error::InvalidValue.into()),
                    }
                }

                #[allow(dead_code, reason = "some only come in")]
                pub fn name(value: $core) -> JsValue {
                    type Core = $core;
                    match value {
                        $(Core::$variant => Self::$variant.into(),)*
                    }
                }
            }
        )*
    };
}

names! {
    Algorithm: y3p_core::Algorithm {
        Sha1 = "sha1",
        Sha256 = "sha256",
        Sha512 = "sha512",
    }
    Answer: y3p_core::Answer {
        Accept = "accept",
        Keep = "keep",
    }
    ClockCheck: y3p_core::ClockCheck {
        Fine = "fine",
        Wrong = "wrong",
    }
    EntryRemoval: y3p_core::EntryRemoval {
        Trashed = "trashed",
        Erased = "erased",
    }
    EntryType: y3p_core::EntryType {
        Code = "code",
        Password = "password",
        Token = "token",
    }
    HashSetting: y3p_core::crypto::HashSetting {
        Standard = "standard",
        LowMemory = "lowMemory",
    }
    HistoryField: y3p_core::HistoryField {
        Notes = "notes",
        Otp = "otp",
        Password = "password",
        Token = "token",
        SitePasskey = "sitePasskey",
        SiteRecoveryCodes = "siteRecoveryCodes",
    }
    KitKind: y3p_core::KitKind {
        Normal = "normal",
        Strict = "strict",
    }
    LocalPurpose: y3p_core::LocalPurpose {
        Storage = "storage",
        Draft = "draft",
    }
    Notice: y3p_core::Notice {
        StorageMoved = "storageMoved",
        FreshKeys = "freshKeys",
    }
    UploadMark: y3p_core::UploadMark {
        None = "none",
        Started = "started",
        Finished = "finished",
    }
}

#[wasm_bindgen]
pub struct Clock(ClockReport);

#[wasm_bindgen]
impl Clock {
    #[wasm_bindgen(constructor)]
    pub fn new(storage_ms: Option<u64>, jumped_ms: u64) -> Clock {
        Self(ClockReport {
            storage_ms,
            jumped_ms,
        })
    }
}

impl Clock {
    pub fn report(&self) -> ClockReport {
        self.0
    }
}

/// What a vault is opened with. It is cleared when it is dropped.
#[wasm_bindgen]
pub struct Credential(Held);

enum Held {
    Password(Zeroizing<String>, SecretKey),
    /// With the secret key in a pairing code.
    Paired(Zeroizing<String>, Rc<y3p_core::Pairing>),
    Recovery(RecoveryCode),
    Key(VaultKey),
}

#[wasm_bindgen]
impl Credential {
    pub fn password(password: &Uint8Array, secret: &Uint8Array) -> Result<Credential> {
        let password = text(password)?;
        let secret = SecretKey::from_bytes(&bytes(secret)?);
        // The core checks the password when it opens something. With a wrong secret key
        // it never gets that far, and the error of the password comes first.
        if secret.is_err() {
            MasterPassword::new(&password)?;
        }
        Ok(Self(Held::Password(password, secret?)))
    }

    pub fn paired(password: &Uint8Array, pairing: &Pairing) -> Result<Credential> {
        let pairing = Rc::clone(&pairing.0);
        Ok(Self(Held::Paired(text(password)?, pairing)))
    }

    /// Only a strict kit needs the password. Without it, that gives `InvalidValue`.
    pub fn kit(code: &Uint8Array, password: Option<Uint8Array>) -> Result<Credential> {
        Ok(Self(match read_kit(&text(code)?)? {
            Kit::Normal(code) => Held::Recovery(code),
            Kit::Strict(secret) => {
                let password = password.ok_or(Error::InvalidValue)?;
                Held::Password(text(&password)?, secret)
            }
        }))
    }

    pub fn key(key: &Uint8Array) -> Result<Credential> {
        Ok(Self(Held::Key(VaultKey::from_bytes(&bytes(key)?)?)))
    }
}

impl Credential {
    pub fn get(&self) -> y3p_core::Credential<'_> {
        match &self.0 {
            Held::Password(password, secret) => y3p_core::Credential::Password { password, secret },
            Held::Paired(password, pairing) => y3p_core::Credential::Password {
                password,
                secret: &pairing.secret,
            },
            Held::Recovery(code) => y3p_core::Credential::Recovery(code),
            Held::Key(key) => y3p_core::Credential::Key(key),
        }
    }
}

/// Edits of one entry.
#[wasm_bindgen]
#[derive(Default)]
pub struct Edits(Vec<Edit>);

#[wasm_bindgen]
impl Edits {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Edits {
        Self::default()
    }

    pub fn name(&mut self, value: &Uint8Array) -> Result<()> {
        self.add(Edit::Name(text(value)?))
    }

    pub fn account(&mut self, value: Option<Uint8Array>) -> Result<()> {
        self.add(Edit::Account(value.as_ref().map(text).transpose()?))
    }

    pub fn icon(&mut self, value: Option<Uint8Array>) -> Result<()> {
        self.add(Edit::Icon(value.as_ref().map(text).transpose()?))
    }

    #[wasm_bindgen(js_name = iconHue)]
    pub fn icon_hue(&mut self, value: Option<u16>) -> Result<()> {
        self.add(Edit::IconHue(value))
    }

    pub fn notes(&mut self, value: &Uint8Array) -> Result<()> {
        self.add(Edit::Notes(text(value)?))
    }

    pub fn otp(
        &mut self,
        secret: &Uint8Array,
        algorithm: Algorithm,
        digits: u8,
        period: u16,
    ) -> Result<()> {
        self.add(Edit::Otp(OtpSettings {
            secret: bytes(secret)?,
            algorithm: algorithm.read()?,
            digits,
            period,
        }))
    }

    pub fn password(&mut self, value: &Uint8Array) -> Result<()> {
        self.add(Edit::Password(text(value)?))
    }

    pub fn token(&mut self, value: &Uint8Array) -> Result<()> {
        self.add(Edit::Token(text(value)?))
    }

    #[wasm_bindgen(js_name = tokenExpiry)]
    pub fn token_expiry(&mut self, value: Option<u64>) -> Result<()> {
        self.add(Edit::TokenExpiry(value))
    }

    #[wasm_bindgen(js_name = addWebsite)]
    pub fn add_website(&mut self, address: &Uint8Array, subdomains: bool) -> Result<()> {
        self.add(Edit::AddWebsite {
            address: text(address)?,
            subdomains,
        })
    }

    #[wasm_bindgen(js_name = removeWebsite)]
    pub fn remove_website(&mut self, address: &Uint8Array) -> Result<()> {
        self.add(Edit::RemoveWebsite(text(address)?))
    }

    // Each is named in `input.ts`.
    #[allow(clippy::too_many_arguments)]
    #[wasm_bindgen(js_name = sitePasskey)]
    pub fn site_passkey(
        &mut self,
        credential_id: &Uint8Array,
        algorithm: u16,
        private_key: &Uint8Array,
        prf_secret: Option<Uint8Array>,
        counts_by_time: bool,
        rp_id: &Uint8Array,
        user_handle: &Uint8Array,
        user_name: &Uint8Array,
        display_name: &Uint8Array,
        created_ms: u64,
    ) -> Result<()> {
        self.add(Edit::SitePasskey(SitePasskey {
            credential_id: take(&mut *bytes(credential_id)?),
            algorithm,
            private_key: bytes(private_key)?,
            prf_secret: prf_secret.as_ref().map(bytes).transpose()?,
            counts_by_time,
            rp_id: take(&mut *text(rp_id)?),
            user_handle: take(&mut *bytes(user_handle)?),
            user_name: text(user_name)?,
            display_name: text(display_name)?,
            created_ms,
        }))
    }

    /// An empty list. [`Edits::site_recovery_code`] adds to it.
    #[wasm_bindgen(js_name = siteRecoveryCodes)]
    pub fn site_recovery_codes(&mut self) -> Result<()> {
        self.add(Edit::SiteRecoveryCodes(vec![]))
    }

    #[wasm_bindgen(js_name = siteRecoveryCode)]
    pub fn site_recovery_code(
        &mut self,
        id: &Uint8Array,
        value: &Uint8Array,
        used: bool,
    ) -> Result<()> {
        let Some(Edit::SiteRecoveryCodes(codes)) = self.0.last_mut() else {
            return Err(Error::InvalidValue.into());
        };
        codes.push(SiteRecoveryCode {
            id: fixed(id)?,
            text: text(value)?,
            used,
        });
        Ok(())
    }

    #[wasm_bindgen(js_name = siteRecoveryCodeUsed)]
    pub fn site_recovery_code_used(&mut self, id: &Uint8Array) -> Result<()> {
        self.add(Edit::SiteRecoveryCodeUsed(fixed(id)?))
    }
}

impl Edits {
    fn add(&mut self, edit: Edit) -> Result<()> {
        self.0.push(edit);
        Ok(())
    }

    pub fn all(self) -> Vec<Edit> {
        self.0
    }
}

/// Entries that are not in the vault yet.
#[wasm_bindgen]
#[derive(Default)]
pub struct NewEntries(pub(crate) Vec<NewEntry>);

#[wasm_bindgen]
impl NewEntries {
    #[wasm_bindgen(constructor)]
    pub fn new() -> NewEntries {
        Self::default()
    }

    pub fn add(&mut self, kind: EntryType, edits: Edits) -> Result<()> {
        self.0.push(NewEntry {
            kind: kind.read()?,
            edits: edits.all(),
        });
        Ok(())
    }
}

/// Files that were read from storage.
#[wasm_bindgen]
#[derive(Default)]
pub struct Files(Vec<(DeviceId, Vec<u8>)>);

#[wasm_bindgen]
impl Files {
    #[wasm_bindgen(constructor)]
    pub fn new() -> Files {
        Self::default()
    }

    pub fn add(&mut self, device: &Uint8Array, bytes: &Uint8Array) -> Result<()> {
        self.0.push((DeviceId(fixed(device)?), stored_file(bytes)?));
        Ok(())
    }
}

impl Files {
    pub fn stored(&self) -> Vec<StoredFile<'_>> {
        let files = self.0.iter();
        let stored = files.map(|(device, bytes)| StoredFile {
            device: *device,
            bytes,
        });
        stored.collect()
    }
}

/// What a device has saved.
#[wasm_bindgen]
pub struct Saved(pub(crate) y3p_core::Saved);

#[wasm_bindgen]
impl Saved {
    #[wasm_bindgen(constructor)]
    pub fn new(
        bytes: &Uint8Array,
        file: &Uint8Array,
        mark: UploadMark,
        removed: bool,
    ) -> Result<Saved> {
        let state = SavedState {
            file: fixed(file)?,
            mark: mark.read()?,
            removed,
            last_finished: None,
        };
        let file = local_file(bytes)?;
        Ok(Self(y3p_core::Saved { file, state }))
    }

    #[wasm_bindgen(js_name = lastFinished)]
    pub fn last_finished(
        &mut self,
        content_digest: &Uint8Array,
        at_ms: u64,
        repeats: u32,
    ) -> Result<()> {
        self.0.state.last_finished = Some(FinishedUpload {
            content_digest: fixed(content_digest)?,
            at_ms,
            repeats,
        });
        Ok(())
    }
}

/// Where a vault is stored, with the login for it.
#[wasm_bindgen]
pub struct Storage(pub(crate) y3p_core::Storage);

#[wasm_bindgen]
impl Storage {
    pub fn server(address: &Uint8Array, device_code: &Uint8Array) -> Result<Storage> {
        Ok(Self(y3p_core::Storage::Server {
            address: text(address)?,
            device_code: text(device_code)?,
        }))
    }

    pub fn s3(
        address: &Uint8Array,
        region: &Uint8Array,
        bucket: &Uint8Array,
        folder: &Uint8Array,
        key_id: &Uint8Array,
        secret: &Uint8Array,
        path_style: bool,
    ) -> Result<Storage> {
        Ok(Self(y3p_core::Storage::S3 {
            address: text(address)?,
            region: text(region)?,
            bucket: text(bucket)?,
            folder: text(folder)?,
            key_id: text(key_id)?,
            secret: text(secret)?,
            path_style,
        }))
    }

    #[wasm_bindgen(js_name = googleDrive)]
    pub fn google_drive(
        account_id: &Uint8Array,
        account_name: &Uint8Array,
        folder_id: &Uint8Array,
    ) -> Result<Storage> {
        Ok(Self(y3p_core::Storage::GoogleDrive {
            account_id: text(account_id)?,
            account_name: text(account_name)?,
            folder_id: text(folder_id)?,
        }))
    }

    #[wasm_bindgen(js_name = oneDrive)]
    pub fn one_drive(account_id: &Uint8Array, account_name: &Uint8Array) -> Result<Storage> {
        Ok(Self(y3p_core::Storage::OneDrive {
            account_id: text(account_id)?,
            account_name: text(account_name)?,
        }))
    }
}
