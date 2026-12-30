//! What a device gets from outside the vault file (sections 4 and 5 of the
//! codes): pairing codes, storage update codes, and its own local secrets.

use base64ct::{Base64UrlUnpadded, Encoding};
use zeroize::Zeroizing;

use crate::cbor::{Value, bytes, decode, encode, items};
use crate::codes::{grouped, is_space, random_symbols, read_symbols};
use crate::crypto::{
    Derived, FORMAT_VERSION, HashSetting, LABEL_PREFIX, SecretKey, VaultKey, argon2id, derive,
    open, seal,
};
use crate::limits::MAX_CARRIED_CODE_BYTES;
use crate::slots::take;
use crate::{DeviceId, Env, Error, VaultId};

const MAGIC: &[u8; 4] = b"Y3PC";

/// A code with empty contents: everything before them, and the tag.
const MIN_CODE_BYTES: usize = 48 + 16;

/// What the largest code gives in base64url, without the prefix.
const MAX_CODE_CHARS: usize = 87_382;

const PASSWORD_SYMBOLS: usize = 10;

// Keys of the contents. A storage update has only the vault and the storage.
const VAULT: u64 = 1;
const SECRET: u64 = 2;
const STORAGE: u64 = 3;
const SLOTS: u64 = 4;
const FILES: u64 = 5;

// Kinds of storage.
const SERVER: u64 = 1;
const S3: u64 = 2;
const GOOGLE_DRIVE: u64 = 3;
const ONE_DRIVE: u64 = 4;

/// Where a vault is stored, with the login for it. All of it is cleared when
/// dropped, and `Debug` hides it.
#[derive(Debug, PartialEq, Eq)]
pub enum Storage {
    /// Our server.
    Server {
        address: Zeroizing<String>,
        device_code: Zeroizing<String>,
    },
    /// Storage that works like S3.
    S3 {
        address: Zeroizing<String>,
        region: Zeroizing<String>,
        bucket: Zeroizing<String>,
        /// Empty without a folder.
        folder: Zeroizing<String>,
        key_id: Zeroizing<String>,
        secret: Zeroizing<String>,
        path_style: bool,
    },
    /// A folder in Google Drive. Has no login: each device signs in by itself.
    GoogleDrive {
        account_id: Zeroizing<String>,
        /// For people, to know which account it is.
        account_name: Zeroizing<String>,
        /// Of the folder of the vault.
        folder_id: Zeroizing<String>,
    },
    /// The folder of y3p in OneDrive. Has no login either.
    OneDrive {
        account_id: Zeroizing<String>,
        /// For people, to know which account it is.
        account_name: Zeroizing<String>,
    },
}

/// A device id, and the sequence and short fingerprint of a file of that device.
pub(crate) type KnownFile = (DeviceId, u64, [u8; 8]);

/// What a new device needs to join a vault, except the master password.
#[derive(Debug)]
pub struct Pairing {
    pub vault: VaultId,
    pub secret: SecretKey,
    pub storage: Storage,
    /// The slots fingerprint of the writer's own file in storage.
    pub slots: [u8; 32],
    /// The writer's own file, and the newest known one of every other device.
    /// At least one, in ascending order of device id, without repeats.
    pub devices: Vec<KnownFile>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Purpose {
    Pairing,
    StorageUpdate,
}

impl Purpose {
    fn byte(self) -> u8 {
        match self {
            Self::Pairing => 1,
            Self::StorageUpdate => 2,
        }
    }

    fn prefix(self) -> &'static str {
        match self {
            Self::Pairing => "y3p-pair:",
            Self::StorageUpdate => "y3p-store:",
        }
    }

    fn label(self) -> &'static [u8] {
        match self {
            Self::Pairing => b"code/pairing",
            Self::StorageUpdate => b"code/storage",
        }
    }

    fn other(self) -> Self {
        match self {
            Self::Pairing => Self::StorageUpdate,
            Self::StorageUpdate => Self::Pairing,
        }
    }
}

/// The first 48 bytes of a code.
struct Header {
    purpose: Purpose,
    setting: HashSetting,
    salt: [u8; 16],
    nonce: [u8; 24],
}

/// A code that passed every check that needs no password.
struct Code {
    header: Header,
    sealed: Vec<u8>,
}

impl Header {
    fn to_bytes(&self) -> Vec<u8> {
        [
            &MAGIC[..],
            &FORMAT_VERSION.to_be_bytes(),
            &[self.purpose.byte(), self.setting.byte()],
            &self.salt,
            &self.nonce,
        ]
        .concat()
    }

    /// `hash` is the pairing password after Argon2id. The vault key is in the key of a
    /// storage update code only.
    fn key(&self, hash: &[u8; 32], vault_key: Option<&VaultKey>) -> Derived {
        let vault_key = vault_key.map_or(&[][..], |key| key.as_bytes());
        let info = [LABEL_PREFIX, self.purpose.label()];
        derive(&[hash, vault_key], &self.salt, &info)
    }
}

impl Code {
    /// Steps 1 to 11 of reading. The order of the checks is part of the format.
    fn read(wanted: Purpose, text: &str) -> Result<Self, Error> {
        let chars = text.chars().filter(|char| !is_space(*char));
        let starts_with = |purpose: Purpose| {
            let prefix = purpose.prefix();
            chars.clone().take(prefix.len()).eq(prefix.chars())
        };
        if starts_with(wanted.other()) {
            return Err(Error::WrongCodeKind);
        }
        if !starts_with(wanted) {
            return Err(Error::UnknownFormat);
        }
        let chars = chars.skip(wanted.prefix().len());
        // Counted before they are copied.
        if chars.clone().count() > MAX_CODE_CHARS {
            return Err(Error::TooLarge);
        }
        let bytes = Base64UrlUnpadded::decode_vec(&chars.collect::<String>())
            .map_err(|_| Error::Damaged)?;

        // Compares only the bytes that are there.
        if bytes.iter().zip(MAGIC).any(|(byte, magic)| byte != magic) {
            return Err(Error::UnknownFormat);
        }
        let mut rest = bytes.get(MAGIC.len()..).ok_or(Error::Damaged)?;
        if u16::from_be_bytes(*take(&mut rest)?) != FORMAT_VERSION {
            return Err(Error::UnknownFormat);
        }
        if bytes.len() < MIN_CODE_BYTES {
            return Err(Error::Damaged);
        }
        let [purpose, setting] = *take(&mut rest)?;
        if purpose != wanted.byte() {
            return Err(Error::WrongCodeKind);
        }
        Ok(Self {
            header: Header {
                purpose: wanted,
                setting: HashSetting::from_byte(setting)?,
                salt: *take(&mut rest)?,
                nonce: *take(&mut rest)?,
            },
            sealed: rest.to_vec(),
        })
    }

    /// Step 14. A wrong password, a changed code and one for another vault look the same.
    fn open(
        &self,
        hash: &[u8; 32],
        vault_key: Option<&VaultKey>,
    ) -> Result<Zeroizing<Vec<u8>>, Error> {
        let Header { nonce, .. } = &self.header;
        let aad = self.header.to_bytes();
        let key = self.header.key(hash, vault_key);
        open(&key, nonce, &aad, &self.sealed).map_err(|error| match error {
            Error::Damaged => Error::WrongCredential,
            other => other,
        })
    }
}

/// Steps 1 to 14 of reading. Runs Argon2id once, after every other check.
fn open_code(
    purpose: Purpose,
    text: &str,
    password: &str,
    vault_key: Option<&VaultKey>,
) -> Result<Zeroizing<Vec<u8>>, Error> {
    let code = Code::read(purpose, text)?;
    let password = read_symbols(password, PASSWORD_SYMBOLS)?;
    if purpose == Purpose::StorageUpdate && vault_key.is_none() {
        return Err(Error::NotFound);
    }
    let Header { salt, setting, .. } = &code.header;
    let hash = argon2id(password.as_bytes(), salt, *setting)?;
    code.open(&hash, vault_key)
}

fn write_code(
    env: &mut dyn Env,
    purpose: Purpose,
    vault_key: Option<&VaultKey>,
    contents: &Value,
) -> Result<(String, Zeroizing<String>), Error> {
    let contents = encode(contents)?;
    if contents.len() > MAX_CARRIED_CODE_BYTES - MIN_CODE_BYTES {
        return Err(Error::TooLarge);
    }
    let password = random_symbols::<PASSWORD_SYMBOLS>(env)?;
    let mut header = Header {
        purpose,
        setting: HashSetting::Standard,
        salt: [0; 16],
        nonce: [0; 24],
    };
    env.fill_random(&mut header.salt)?;
    env.fill_random(&mut header.nonce)?;

    let hash = argon2id(password.as_bytes(), &header.salt, header.setting)?;
    let aad = header.to_bytes();
    let key = header.key(&hash, vault_key);
    let sealed = seal(&key, &header.nonce, &aad, &contents)?;
    let text = Base64UrlUnpadded::encode_string(&[aad, sealed].concat());
    Ok((format!("{}{text}", purpose.prefix()), grouped(&password)))
}

/// Makes a pairing code and its password, which is shown as `XXXXX-XXXXX`.
///
/// No files, or files that are not in ascending order of device id, repeat one,
/// or have sequence 0 give `InvalidContents`, and a code over 64 KiB gives
/// `TooLarge`. Whether the code describes the file in storage is up to the
/// caller (section 4 of the codes, "Contents").
///
/// Takes random bytes in this order: password (10), salt (16), nonce (24).
pub fn write_pairing(
    env: &mut dyn Env,
    pairing: &Pairing,
) -> Result<(String, Zeroizing<String>), Error> {
    check_files(&pairing.devices)?;
    let files = pairing
        .devices
        .iter()
        .map(|(device, sequence, fingerprint)| {
            Value::Array(vec![
                Value::Bytes(device.0.to_vec()),
                Value::Uint(*sequence),
                Value::Bytes(fingerprint.to_vec()),
            ])
        });
    let contents = Value::Map(vec![
        (VAULT, Value::Bytes(pairing.vault.0.to_vec())),
        (SECRET, Value::Bytes(pairing.secret.as_bytes().to_vec())),
        (STORAGE, storage_value(&pairing.storage)),
        (SLOTS, Value::Bytes(pairing.slots.to_vec())),
        (FILES, Value::Array(files.collect())),
    ]);
    write_code(env, Purpose::Pairing, None, &contents)
}

/// Reads a pairing code. Section 4 of the codes lists the errors, in order.
pub fn read_pairing(code: &str, password: &str) -> Result<Pairing, Error> {
    read_pairing_contents(&open_code(Purpose::Pairing, code, password, None)?)
}

/// Makes a storage update code and its password, like [`write_pairing`] and with
/// the same random bytes. It opens only with the key of this vault.
pub fn write_storage_update(
    env: &mut dyn Env,
    vault: VaultId,
    key: &VaultKey,
    storage: &Storage,
) -> Result<(String, Zeroizing<String>), Error> {
    let contents = Value::Map(vec![
        (VAULT, Value::Bytes(vault.0.to_vec())),
        (STORAGE, storage_value(storage)),
    ]);
    write_code(env, Purpose::StorageUpdate, Some(key), &contents)
}

/// Reads a storage update code. Section 4 of the codes lists the errors, in
/// order.
///
/// `key` is that of the unlocked vault, or `None` if there is none: that gives
/// `NotFound`. A code for another vault gives `WrongCredential`.
///
/// The last step is up to the caller: `WrongPlace` if the id of that vault is not the
/// one that this returns.
pub fn read_storage_update(
    code: &str,
    password: &str,
    key: Option<&VaultKey>,
) -> Result<(VaultId, Storage), Error> {
    read_update_contents(&open_code(Purpose::StorageUpdate, code, password, key)?)
}

/// Steps 15 to 20 of reading.
pub(crate) fn read_pairing_contents(plain: &[u8]) -> Result<Pairing, Error> {
    let keys = [VAULT, SECRET, STORAGE, SLOTS, FILES];
    let [vault, secret, storage, slots, files] = read_contents(plain, keys)?;
    let secret = secret.into_bytes().ok_or(Error::InvalidContents)?;
    let files = files.into_array().ok_or(Error::InvalidContents)?;
    let pairing = Pairing {
        vault: VaultId(bytes(vault)?),
        secret: SecretKey::from_bytes(&secret).map_err(|_| Error::InvalidContents)?,
        storage: read_storage(storage)?,
        slots: bytes(slots)?,
        devices: files.into_iter().map(read_file).collect::<Result<_, _>>()?,
    };
    check_files(&pairing.devices)?;
    Ok(pairing)
}

/// Steps 15 to 20 of reading.
pub(crate) fn read_update_contents(plain: &[u8]) -> Result<(VaultId, Storage), Error> {
    let [vault, storage] = read_contents(plain, [VAULT, STORAGE])?;
    Ok((VaultId(bytes(vault)?), read_storage(storage)?))
}

/// The values of these keys, all required, in ascending order. First looks for
/// everything that a newer version could have added.
fn read_contents<const N: usize>(plain: &[u8], keys: [u64; N]) -> Result<[Value; N], Error> {
    let pairs = decode(plain)?.into_map().ok_or(Error::InvalidContents)?;
    only_keys(&pairs, &keys)?;
    let storage = pairs.iter().find(|(key, _)| *key == STORAGE);
    if let Some((_, Value::Array(items))) = storage
        && let [Value::Uint(kind), settings] = &items[..]
    {
        let keys: &[u64] = match *kind {
            SERVER => &[1, 2],
            S3 => &[1, 2, 3, 4, 5, 6, 7],
            GOOGLE_DRIVE => &[1, 2, 3],
            ONE_DRIVE => &[1, 2],
            _ => return Err(Error::NeedsNewerVersion),
        };
        if let Value::Map(settings) = settings {
            only_keys(settings, keys)?;
        }
    }
    values(pairs)
}

fn only_keys(pairs: &[(u64, Value)], known: &[u64]) -> Result<(), Error> {
    if pairs.iter().all(|(key, _)| known.contains(key)) {
        Ok(())
    } else {
        Err(Error::NeedsNewerVersion)
    }
}

/// The values of a map that has only known keys, `N` of them. They do not repeat,
/// so if there are `N` pairs then no key is missing.
fn values<const N: usize>(pairs: Vec<(u64, Value)>) -> Result<[Value; N], Error> {
    let pairs: [_; N] = pairs.try_into().map_err(|_| Error::InvalidContents)?;
    Ok(pairs.map(|(_, value)| value))
}

fn storage_value(storage: &Storage) -> Value {
    let text = |text: &Zeroizing<String>| Value::Text(String::clone(text));
    let (kind, settings) = match storage {
        Storage::Server {
            address,
            device_code,
        } => (SERVER, vec![text(address), text(device_code)]),
        Storage::S3 {
            address,
            region,
            bucket,
            folder,
            key_id,
            secret,
            path_style,
        } => {
            let texts = [address, region, bucket, folder, key_id, secret];
            let mut settings: Vec<_> = texts.map(text).into();
            settings.push(Value::Bool(*path_style));
            (S3, settings)
        }
        Storage::GoogleDrive {
            account_id,
            account_name,
            folder_id,
        } => (
            GOOGLE_DRIVE,
            [account_id, account_name, folder_id].map(text).into(),
        ),
        Storage::OneDrive {
            account_id,
            account_name,
        } => (ONE_DRIVE, [account_id, account_name].map(text).into()),
    };
    let settings = (1..).zip(settings).collect();
    Value::Array(vec![Value::Uint(kind), Value::Map(settings)])
}

/// After [`read_contents`], which refuses unknown keys in the settings.
fn read_storage(value: Value) -> Result<Storage, Error> {
    let [kind, settings] = items(value)?;
    let settings = settings.into_map().ok_or(Error::InvalidContents)?;
    match kind {
        Value::Uint(SERVER) => {
            let [address, device_code] = values(settings)?;
            Ok(Storage::Server {
                address: text(address)?,
                device_code: text(device_code)?,
            })
        }
        Value::Uint(S3) => {
            let [address, region, bucket, folder, key_id, secret, path_style] = values(settings)?;
            let Value::Bool(path_style) = path_style else {
                return Err(Error::InvalidContents);
            };
            Ok(Storage::S3 {
                address: text(address)?,
                region: text(region)?,
                bucket: text(bucket)?,
                folder: text(folder)?,
                key_id: text(key_id)?,
                secret: text(secret)?,
                path_style,
            })
        }
        Value::Uint(GOOGLE_DRIVE) => {
            let [account_id, account_name, folder_id] = values(settings)?;
            Ok(Storage::GoogleDrive {
                account_id: text(account_id)?,
                account_name: text(account_name)?,
                folder_id: text(folder_id)?,
            })
        }
        Value::Uint(ONE_DRIVE) => {
            let [account_id, account_name] = values(settings)?;
            Ok(Storage::OneDrive {
                account_id: text(account_id)?,
                account_name: text(account_name)?,
            })
        }
        _ => Err(Error::InvalidContents),
    }
}

fn read_file(value: Value) -> Result<KnownFile, Error> {
    let [device, sequence, fingerprint] = items(value)?;
    let Value::Uint(sequence) = sequence else {
        return Err(Error::InvalidContents);
    };
    Ok((DeviceId(bytes(device)?), sequence, bytes(fingerprint)?))
}

/// The rules for the list of known files, for writers and readers.
fn check_files(files: &[KnownFile]) -> Result<(), Error> {
    let ascending = files.is_sorted_by(|(a, ..), (b, ..)| a < b);
    let sequences = files.iter().all(|(_, sequence, _)| *sequence >= 1);
    if !files.is_empty() && ascending && sequences {
        Ok(())
    } else {
        Err(Error::InvalidContents)
    }
}

fn text(value: Value) -> Result<Zeroizing<String>, Error> {
    value.into_text().ok_or(Error::InvalidContents)
}

/// What a local secret is for. It opens only for the same purpose.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LocalPurpose {
    /// The login for the storage.
    Storage,
    /// What the user typed into a form and has not saved.
    Draft,
}

impl LocalPurpose {
    fn label(self) -> &'static [u8] {
        match self {
            Self::Storage => b"storage",
            Self::Draft => b"draft",
        }
    }
}

/// Encrypts something that only this device may keep, to store beside the vault.
///
/// Takes 24 random bytes, the nonce.
pub fn seal_local(
    env: &mut dyn Env,
    key: &VaultKey,
    vault: VaultId,
    device: DeviceId,
    purpose: LocalPurpose,
    plain: &[u8],
) -> Result<Vec<u8>, Error> {
    let mut nonce = [0; 24];
    env.fill_random(&mut nonce)?;
    let info = local_info(vault, device, purpose);
    let sealed = seal(&local_key(key, &info), &nonce, &info, plain)?;
    Ok([&nonce[..], &sealed].concat())
}

/// The reverse of [`seal_local`]. Anything else, and any other vault, device or
/// purpose, gives `Damaged`.
pub fn open_local(
    key: &VaultKey,
    vault: VaultId,
    device: DeviceId,
    purpose: LocalPurpose,
    mut sealed: &[u8],
) -> Result<Zeroizing<Vec<u8>>, Error> {
    let nonce = take(&mut sealed)?;
    let info = local_info(vault, device, purpose);
    open(&local_key(key, &info), nonce, &info, sealed)
}

fn local_info(vault: VaultId, device: DeviceId, purpose: LocalPurpose) -> Vec<u8> {
    [LABEL_PREFIX, b"local", &vault.0, &device.0, purpose.label()].concat()
}

fn local_key(key: &VaultKey, info: &[u8]) -> Derived {
    derive(&[key.as_bytes()], &[], &[info])
}

#[cfg(test)]
#[allow(clippy::string_slice)]
mod tests {
    use base64ct::{Base64UrlUnpadded, Encoding};

    use super::{
        Code, Header, LocalPurpose, Pairing, Purpose, Storage, open_local, read_pairing,
        read_storage_update, seal_local, write_pairing, write_storage_update,
    };
    use crate::crypto::{HashSetting, SecretKey, VaultKey, argon2id, seal};
    use crate::testing::{Bytes, SECRET, hex, up};
    use crate::{DeviceId, Error, VaultId};
    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    // The example in section 4 of the codes.
    const PASSWORD: &str = "7K3Q9-X2MWD";
    const HASH: &str = "209c0b0a454f697a88bfb3cc5b64ec7da6d20587a0bd44485bece88ae6fb3c80";
    const HEADER: &str = "
        59335043000101010102030405060708090a0b0c0d0e0f102122232425262728
        292a2b2c2d2e2f303132333435363738";
    const CONTENTS: &str = "
        a50150000102030405060708090a0b0c0d0e0f0250c8d83d248ca2ef3f927e81
        fdb9890780038201a2017468747470733a2f2f73796e632e6578616d706c6502
        66636f64652d3104582078d6430e2aecff5d353e4baaf7e8c7bf113ee59a5a06
        b1012fe7c325376022d205818348a1a2a3a4a5a6a7a80148a264cd2d7f89a453";
    const PAIRING_CODE: &str = "y3p-pair:WTNQQwABAQEBAgMEBQYHCAkKCwwNDg8QISIjJCUmJygpKissLS4vMDEyMzQ1Njc4yDJTRmyQnkNL7VvWCVGx_ZMugAXySfnNfAsOi_QbiWSixcBBA9Ebj-VnOfZLr5Q7_JSiBpO_47T1-vGtSCj4BcnaBYwbBzpHMxokrMpA64NMmKlanyXIz7bu_0TerKVzBnG_Be3QfJr1EFUmJr_yHs6dgwCXyQuTNToYuOG7OWFhMHFtbVjLh8LBoeV-bTGW";

    /// From another program: setting 2, and otherwise the password, salt, nonce
    /// and vault of the example. Its storage is `s3()`.
    const STORAGE_CODE: &str = "y3p-store:WTNQQwABAgIBAgMEBQYHCAkKCwwNDg8QISIjJCUmJygpKissLS4vMDEyMzQ1Njc4Wbza0pYdroCtlDFAva2lCe4dFuHuRp6oDdekkSp982IQEItntdjF8i7ZgJFQq-b1ss_Xhm4jnuEldDi21XKhz94YBMzLl8S3-t7rPMC0hHvLWSXDB4SQ-5wEoZjdLw";
    /// The same without the vault key.
    const STORAGE_CODE_WITHOUT_KEY: &str = "y3p-store:WTNQQwABAgIBAgMEBQYHCAkKCwwNDg8QISIjJCUmJygpKissLS4vMDEyMzQ1Njc4WQK1FLOsFD06OL5GFDQoObFsuUiTYfWIL9PD4NZ6Zzx31EFWJ0JnohLmtGTpQUhMq0Rw2nt-cm13aDECnELHYXMNw1frM2mswneLPXp_ZUignNSeBxlK6jaZ3To5Vw";

    fn vault() -> VaultId {
        VaultId(up(0, 16).try_into().unwrap())
    }

    fn vault_key() -> VaultKey {
        VaultKey::from_bytes(&up(0x20, 32)).unwrap()
    }

    fn device(first: u8) -> DeviceId {
        DeviceId(up(first, 8).try_into().unwrap())
    }

    fn server() -> Storage {
        Storage::Server {
            address: "https://sync.example".to_owned().into(),
            device_code: "code-1".to_owned().into(),
        }
    }

    fn s3() -> Storage {
        Storage::S3 {
            address: "https://s3.example".to_owned().into(),
            region: "eu-1".to_owned().into(),
            bucket: "vaults".to_owned().into(),
            folder: String::new().into(),
            key_id: "key-1".to_owned().into(),
            secret: "secret-1".to_owned().into(),
            path_style: true,
        }
    }

    fn google_drive() -> Storage {
        Storage::GoogleDrive {
            account_id: "1234".to_owned().into(),
            account_name: "ana@mail.example".to_owned().into(),
            folder_id: "folder-1".to_owned().into(),
        }
    }

    fn one_drive() -> Storage {
        Storage::OneDrive {
            account_id: "tenant.1234".to_owned().into(),
            account_name: "alex@mail.example".to_owned().into(),
        }
    }

    /// The pairing of the example.
    fn example() -> Pairing {
        Pairing {
            vault: vault(),
            secret: SecretKey::from_bytes(&hex(SECRET)).unwrap(),
            storage: server(),
            slots: hex("78d6430e2aecff5d353e4baaf7e8c7bf113ee59a5a06b1012fe7c325376022d2")
                .try_into()
                .unwrap(),
            devices: vec![(device(0xa1), 1, *b"\xa2\x64\xcd\x2d\x7f\x89\xa4\x53")],
        }
    }

    fn assert_same(left: &Pairing, right: &Pairing) {
        assert_eq!(left.vault, right.vault);
        assert_eq!(left.secret.as_bytes(), right.secret.as_bytes());
        assert_eq!(left.storage, right.storage);
        assert_eq!(left.slots, right.slots);
        assert_eq!(left.devices, right.devices);
    }

    /// The random bytes of the example: password, salt, nonce.
    fn example_random() -> Bytes {
        let password = [7, 19, 3, 23, 9, 29, 2, 20, 28, 13];
        Bytes([&password[..], &up(1, 16), &up(0x21, 24)].concat())
    }

    fn hash() -> [u8; 32] {
        hex(HASH).try_into().unwrap()
    }

    fn header() -> Header {
        Header {
            purpose: Purpose::Pairing,
            setting: HashSetting::Standard,
            salt: up(1, 16).try_into().unwrap(),
            nonce: up(0x21, 24).try_into().unwrap(),
        }
    }

    /// The bytes of the example's code.
    fn code_bytes() -> Vec<u8> {
        Base64UrlUnpadded::decode_vec(&PAIRING_CODE[9..]).unwrap()
    }

    fn pair_text(bytes: &[u8]) -> String {
        format!("y3p-pair:{}", Base64UrlUnpadded::encode_string(bytes))
    }

    /// Steps 1 to 14 of a pairing code with the example's password, without the time that
    /// Argon2id takes.
    fn open_hashed(purpose: Purpose, text: &str) -> Result<Vec<u8>, Error> {
        Code::read(purpose, text)?
            .open(&hash(), None)
            .map(|plain| plain.to_vec())
    }

    #[test]
    fn worked_example_writes_the_same_code() {
        let env = &mut example_random();
        let (code, password) = write_pairing(env, &example()).unwrap();
        assert!(env.0.is_empty());
        assert_eq!(code, PAIRING_CODE);
        assert_eq!(*password, PASSWORD);
    }

    #[test]
    fn worked_example_has_the_same_steps() {
        let hash = argon2id(b"7K3Q9X2MWD", &header().salt, HashSetting::Standard).unwrap();
        assert_eq!(hash[..], hex(HASH));
        assert_eq!(
            header().key(&hash, None)[..],
            hex("9c176de2f823303e1074eba0d118d83e832130d7ae4381fc0a5b5929c1b02c8b")
        );
        assert_eq!(header().to_bytes(), hex(HEADER));
        let plain = open_hashed(Purpose::Pairing, PAIRING_CODE);
        assert_eq!(plain, Ok(hex(CONTENTS)));
    }

    /// The password and the code as people may type and paste them.
    #[test]
    fn worked_example_reads_back() {
        let pasted = format!(" y3p-\r\npair:\t{} \n", &PAIRING_CODE[9..]);
        let pasted = pasted.replace("WTNQQ", "WTN QQ\n");
        let pairing = read_pairing(&pasted, "7k3q9x2 mwd").unwrap();
        assert_same(&pairing, &example());
    }

    #[test]
    fn storage_update_of_another_program_reads() {
        let read = read_storage_update(STORAGE_CODE, PASSWORD, Some(&vault_key()));
        assert_eq!(read, Ok((vault(), s3())));
    }

    /// Steps 12 to 14. A vault id is no secret, and it alone makes no code.
    #[test]
    fn storage_update_needs_the_key_of_its_vault() {
        let (key, other) = (vault_key(), VaultKey::from_bytes(&up(0x21, 32)).unwrap());
        for (what, code, password, key, error) in [
            ("no vault", STORAGE_CODE, PASSWORD, None, Error::NotFound),
            (
                "no vault, wrong password",
                STORAGE_CODE,
                "7K3Q9-X2MWE",
                None,
                Error::NotFound,
            ),
            (
                "no vault, no password",
                STORAGE_CODE,
                "7K3Q9",
                None,
                Error::TypingMistake,
            ),
            (
                "another vault",
                STORAGE_CODE,
                PASSWORD,
                Some(&other),
                Error::WrongCredential,
            ),
            (
                "made without the key",
                STORAGE_CODE_WITHOUT_KEY,
                PASSWORD,
                Some(&key),
                Error::WrongCredential,
            ),
        ] {
            let read = read_storage_update(code, password, key);
            assert_eq!(read, Err(error), "{what}");
        }
    }

    #[test]
    fn storage_updates_round_trip() {
        let env = &mut Bytes(up(50, 50));
        let key = vault_key();
        let (code, password) = write_storage_update(env, vault(), &key, &server()).unwrap();
        assert!(env.0.is_empty());
        assert!(code.starts_with("y3p-store:WTNQQwABAgE"));
        let read = read_storage_update(&code, &password, Some(&key));
        assert_eq!(read, Ok((vault(), server())));

        for storage in [google_drive(), one_drive()] {
            let env = &mut Bytes(up(50, 50));
            let (code, password) = write_storage_update(env, vault(), &key, &storage).unwrap();
            let read = read_storage_update(&code, &password, Some(&key));
            assert_eq!(read, Ok((vault(), storage)));
        }
    }

    /// Also the round trip of a pairing with the other storage and more files.
    #[test]
    fn writing_a_code_again_changes_everything_random() {
        let mut pairing = example();
        pairing.storage = s3();
        pairing.devices = vec![
            (device(0), u64::MAX, [0; 8]),
            (device(1), 1, [1; 8]),
            (device(0xa1), 1 << 40, [0xff; 8]),
        ];
        let env = &mut Bytes(up(100, 100));
        let (first, first_password) = write_pairing(env, &pairing).unwrap();
        let (second, second_password) = write_pairing(env, &pairing).unwrap();
        assert!(env.0.is_empty());
        assert_ne!(first_password, second_password);
        let first = Code::read(Purpose::Pairing, &first).unwrap();
        let parts = Code::read(Purpose::Pairing, &second).unwrap();
        assert_ne!(first.header.salt, parts.header.salt);
        assert_ne!(first.header.nonce, parts.header.nonce);
        assert_ne!(first.sealed, parts.sealed);

        assert_same(&read_pairing(&second, &second_password).unwrap(), &pairing);
    }

    /// Step 14, with Argon2id.
    #[test]
    fn wrong_password_or_changed_code_does_not_open() {
        // One symbol differs.
        let error = read_pairing(PAIRING_CODE, "7K3Q9-X2MWE").err();
        assert_eq!(error, Some(Error::WrongCredential));

        // A pairing code made to look like a storage update.
        let mut bytes = code_bytes();
        bytes[6] = 2;
        let text = format!("y3p-store:{}", Base64UrlUnpadded::encode_string(&bytes));
        let error = read_storage_update(&text, PASSWORD, Some(&vault_key())).err();
        assert_eq!(error, Some(Error::WrongCredential));
    }

    /// Both ways that the purpose is bound, each without the other.
    #[test]
    fn purpose_is_authenticated_and_changes_the_key() {
        let pairing = header();
        let update = Header {
            purpose: Purpose::StorageUpdate,
            ..header()
        };
        // The same vault key, so that only the purpose differs.
        assert_ne!(
            pairing.key(&hash(), None)[..],
            update.key(&hash(), None)[..]
        );
        assert_ne!(pairing.to_bytes(), update.to_bytes());

        // Sealed with the right key, and with the other header.
        let sealed = seal(
            &update.key(&hash(), None),
            &update.nonce,
            &pairing.to_bytes(),
            b"",
        );
        let code = Code {
            header: update,
            sealed: sealed.unwrap(),
        };
        let opened = code.open(&hash(), None);
        assert_eq!(opened.err(), Some(Error::WrongCredential));
    }

    #[test]
    fn every_flipped_bit_is_found() {
        let good = code_bytes();
        for at in 0..good.len() {
            for bit in 0..8 {
                let mut bytes = good.clone();
                bytes[at] ^= 1 << bit;
                let expected = match (at, bytes[at]) {
                    (0..6, _) => Error::UnknownFormat,
                    (6, _) => Error::WrongCodeKind,
                    (7, 0 | 3..) => Error::Damaged,
                    _ => Error::WrongCredential,
                };
                let plain = open_hashed(Purpose::Pairing, &pair_text(&bytes));
                assert_eq!(plain, Err(expected), "byte {at}, bit {bit}");
            }
        }
    }

    #[test]
    fn every_cut_code_is_refused() {
        for length in 0..PAIRING_CODE.len() {
            let cut = &PAIRING_CODE[..length];
            let bytes = cut.get(9..).map(Base64UrlUnpadded::decode_vec);
            let expected = match bytes {
                None => Error::UnknownFormat,
                Some(Ok(bytes)) if bytes.len() >= 64 => Error::WrongCredential,
                Some(_) => Error::Damaged,
            };
            let plain = open_hashed(Purpose::Pairing, cut);
            assert_eq!(plain, Err(expected), "{length} characters");
        }
        let longer = pair_text(&[&code_bytes()[..], &[0]].concat());
        let plain = open_hashed(Purpose::Pairing, &longer);
        assert_eq!(plain, Err(Error::WrongCredential));
    }

    #[test]
    fn base64url_is_strict() {
        // 65 bytes take 87 characters, and the last has 2 unused bits. 64 take
        // 86, and the last has 4.
        for (length, step) in [(65, 4), (64, 16)] {
            let text = pair_text(&code_bytes()[..length]);
            let read = |text: &str| Code::read(Purpose::Pairing, text).err();
            assert_eq!(read(&text), None);

            let row = "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
            let (start, last) = text.split_at_checked(text.len() - 1).unwrap();
            assert_eq!(row.find(last).unwrap() % step, 0);
            for (value, char) in row.chars().enumerate() {
                let error = (value % step != 0).then_some(Error::Damaged);
                assert_eq!(read(&format!("{start}{char}")), error, "{char}");
            }
            for end in ["=", "==", "A=", "+", "/", "AAA+", "AAA/", ".", "é"] {
                let text = format!("{text}{end}");
                assert_eq!(read(&text), Some(Error::Damaged), "{end}");
            }
        }
        // 1 more than a multiple of 4.
        let text = pair_text(&code_bytes()[..66]);
        let error = Code::read(Purpose::Pairing, &format!("{text}A")).err();
        assert_eq!(error, Some(Error::Damaged));
    }

    #[test]
    fn code_shows_none_of_its_secrets() {
        let (code, _) = write_pairing(&mut example_random(), &example()).unwrap();
        let bytes = Base64UrlUnpadded::decode_vec(&code[9..]).unwrap();
        let secrets = [&up(0x40, 16)[..], b"code-1", b"sync.example", b"7K3Q9"];
        for secret in secrets {
            assert!(!bytes.windows(secret.len()).any(|part| part == secret));
        }
        for secret in ["code-1", "sync.example", "7K3Q9", "QEFCQ0RFRkdISUpLTE1OTw"] {
            assert!(!code.contains(secret));
        }
    }

    #[test]
    fn debug_shows_no_secrets() {
        let mut pairing = example();
        assert_eq!(
            format!("{:?}", pairing.storage),
            "Server { address: Zeroizing { .. }, device_code: Zeroizing { .. } }"
        );
        pairing.storage = s3();
        let text = format!("{pairing:?}");
        for secret in ["example", "eu-1", "vaults", "key-1", "secret-1", "64, 65"] {
            assert!(!text.contains(secret), "{secret}");
        }
    }

    /// Without random bytes, so this comes before taking any.
    #[test]
    fn writing_refuses_what_reading_would() {
        let file = |first, sequence| (device(first), sequence, [0; 8]);
        for files in [
            vec![],
            vec![file(2, 1), file(1, 1)],
            vec![file(1, 1), file(1, 1)],
            vec![file(1, 0)],
            vec![file(1, 1), file(2, 0)],
        ] {
            let mut pairing = example();
            pairing.devices = files;
            let error = write_pairing(&mut Bytes(vec![]), &pairing).err();
            assert_eq!(error, Some(Error::InvalidContents), "{:?}", pairing.devices);
        }
    }

    /// 65,536 bytes in all: 64 around the contents, and 87,382 characters.
    #[test]
    fn a_code_has_a_largest_size() {
        let storage = |length| Storage::Server {
            address: "a".repeat(length).into(),
            device_code: String::new().into(),
        };
        // The contents without the address: a map, key 1 and the vault id, key 3,
        // an array, the kind, a map, key 1 and a length of 3 bytes, key 2 and an
        // empty text.
        let room = 65_536 - 64 - (1 + (1 + 17) + 1 + 1 + 1 + 1 + (1 + 3) + (1 + 1));
        let (env, key) = (&mut Bytes(vec![7; 50]), vault_key());
        let (code, password) = write_storage_update(env, vault(), &key, &storage(room)).unwrap();
        assert_eq!(code.len(), 10 + 87_382);
        let read = read_storage_update(&code, &password, Some(&key));
        assert_eq!(read.unwrap().1, storage(room));

        let env = &mut Bytes(vec![]);
        let error = write_storage_update(env, vault(), &key, &storage(room + 1)).err();
        assert_eq!(error, Some(Error::TooLarge));
        let mut pairing = example();
        pairing.storage = storage(65_536);
        assert_eq!(write_pairing(env, &pairing).err(), Some(Error::TooLarge));
    }

    #[test]
    fn failed_random_source_gives_no_code() {
        for available in [0, 9, 10, 25, 26, 49] {
            let env = &mut Bytes(vec![0; available]);
            let error = write_pairing(env, &example()).err();
            assert_eq!(error, Some(Error::RandomFailed), "{available}");
        }
    }

    // The example in section 5 of the codes.
    const LOCAL_SECRET: &str = "0102030405060708090a0b0c0d0e0f101112131415161718a1888b681e1d32cc18b80e1f6c723afdd3c20cb5f7";

    #[test]
    fn local_secret_example() {
        let env = &mut Bytes(up(1, 24));
        let (key, id) = (vault_key(), device(0xa1));
        let sealed = seal_local(env, &key, vault(), id, LocalPurpose::Storage, b"login").unwrap();
        assert!(env.0.is_empty());
        assert_eq!(sealed, hex(LOCAL_SECRET));
        let plain = open_local(&key, vault(), id, LocalPurpose::Storage, &sealed).unwrap();
        assert_eq!(**plain, *b"login");
    }

    #[test]
    fn local_secrets_belong_to_one_place_and_purpose() {
        use LocalPurpose::{Draft, Storage};
        let sealed = hex(LOCAL_SECRET);
        let other_key = VaultKey::from_bytes(&[7; 32]).unwrap();
        for (key, vault, device, purpose) in [
            (other_key, vault(), device(0xa1), Storage),
            (vault_key(), VaultId([7; 16]), device(0xa1), Storage),
            (vault_key(), vault(), device(0xa2), Storage),
            (vault_key(), vault(), device(0xa1), Draft),
        ] {
            let plain = open_local(&key, vault, device, purpose, &sealed);
            assert_eq!(plain, Err(Error::Damaged));
        }

        let (env, key, id) = (&mut Bytes(up(1, 24)), vault_key(), device(0xa1));
        let draft = seal_local(env, &key, vault(), id, Draft, b"login").unwrap();
        assert_ne!(draft, sealed);
        let open = |purpose| open_local(&key, vault(), id, purpose, &draft);
        assert_eq!(open(Draft), Ok(b"login".to_vec().into()));
        assert_eq!(open(Storage), Err(Error::Damaged));
    }

    #[test]
    fn damaged_local_secrets_are_refused() {
        let open = |sealed: &[u8]| {
            open_local(
                &vault_key(),
                vault(),
                device(0xa1),
                LocalPurpose::Storage,
                sealed,
            )
        };
        let good = hex(LOCAL_SECRET);
        for at in 0..good.len() {
            let mut changed = good.clone();
            changed[at] ^= 1;
            assert_eq!(open(&changed), Err(Error::Damaged), "byte {at}");
            assert_eq!(open(&good[..at]), Err(Error::Damaged), "{at} bytes");
        }
    }

    #[test]
    fn writing_a_local_secret_again_changes_the_nonce() {
        let env = &mut Bytes(up(0, 48));
        let mut write = |plain: &[u8]| {
            seal_local(
                env,
                &vault_key(),
                vault(),
                device(0xa1),
                LocalPurpose::Storage,
                plain,
            )
            .unwrap()
        };
        let (first, second) = (write(b""), write(b""));
        assert_eq!(first.len(), 40);
        assert_ne!(first[..24], second[..24]);
        assert_ne!(first[24..], second[24..]);
        let empty = open_local(
            &vault_key(),
            vault(),
            device(0xa1),
            LocalPurpose::Storage,
            &first,
        );
        assert_eq!(empty, Ok(vec![].into()));

        let env = &mut Bytes(vec![0; 23]);
        let failed = seal_local(
            env,
            &vault_key(),
            vault(),
            device(0xa1),
            LocalPurpose::Storage,
            b"",
        );
        assert_eq!(failed, Err(Error::RandomFailed));
    }
}
