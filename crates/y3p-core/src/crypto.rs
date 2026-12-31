//! Hashing, key derivation and encryption (section 2 of the format) and the
//! master password (section 1 of the codes). RustCrypto crates do all the
//! cryptography.

use argon2::{Algorithm, Argon2, Block, Params, Version};
use chacha20poly1305::{AeadInOut, KeyInit, XChaCha20Poly1305};
use hkdf::{Hkdf, HkdfExtract};
use sha2::Sha256;
use unicode_normalization::UnicodeNormalization;
use zeroize::{Zeroizing, zeroize_stack};

use crate::{Env, Error, VaultId};

pub(crate) const FORMAT_VERSION: u16 = 2;

/// `P` in the format: every label starts with it.
pub(crate) const LABEL_PREFIX: &[u8] = b"y3p/1/";

/// A derived key or hash. On the heap, because moving bytes on the stack leaves a
/// copy behind.
pub type Derived = Box<Zeroizing<[u8; 32]>>;

/// In code points, after normalising.
const MIN_PASSWORD_LENGTH: usize = 4;

pub(crate) const TAG_BYTES: usize = 16;

/// How much stack to overwrite after a calculation with secrets.
const STACK_BYTES: usize = 32 * 1024;

macro_rules! secret {
    ($(#[$doc:meta])* $name:ident, $len:literal) => {
        $(#[$doc])*
        #[derive(Debug)]
        // On the heap, because moving bytes on the stack leaves a copy behind.
        pub struct $name(Box<Zeroizing<[u8; $len]>>);

        impl $name {
            /// Any other length gives `InvalidValue`.
            pub fn from_bytes(bytes: &[u8]) -> Result<Self, Error> {
                let bytes: &[u8; $len] = bytes.try_into().map_err(|_| Error::InvalidValue)?;
                let mut secret = Self(Box::new(Zeroizing::new([0; $len])));
                **secret.0 = *bytes;
                Ok(secret)
            }

            pub fn as_bytes(&self) -> &[u8; $len] {
                &self.0
            }
        }
    };
}

secret!(
    /// Encrypts every file of the vault. Stored only in wrapped form, in slots.
    VaultKey,
    32
);
secret!(
    /// Opens the secrets of locked entries. An open vault never holds it.
    LockKey,
    32
);
secret!(
    /// Needed together with the master password. It belongs to the vault key.
    SecretKey,
    16
);
secret!(
    /// Opens the vault alone.
    RecoveryCode,
    16
);

macro_rules! random {
    ($($name:ident),*) => {
        $(impl $name {
            /// A new random one, filled in place.
            pub fn random(env: &mut dyn Env) -> Result<Self, Error> {
                let mut secret = Self(Box::default());
                env.fill_random(&mut secret.0[..])?;
                Ok(secret)
            }
        })*
    };
}

random!(VaultKey, LockKey, RecoveryCode);

impl SecretKey {
    /// The one that belongs to this vault key.
    pub fn of(vault: VaultId, key: &VaultKey) -> Self {
        let derived = derive(&[key.as_bytes()], &[], &[LABEL_PREFIX, b"secret", &vault.0]);
        let mut secret = Self(Box::default());
        let bytes = secret.0.iter_mut().zip(derived.iter());
        bytes.for_each(|(to, from)| *to = *from);
        secret
    }
}

/// The user's master password in the form that is hashed: NFKC, as UTF-8.
///
/// A long run of combining marks after one letter moves the normaliser's own
/// buffer to the heap. That copy is freed without being cleared.
#[derive(Debug)]
pub struct MasterPassword(Zeroizing<String>);

impl MasterPassword {
    /// Under 4 code points after normalising gives `PasswordTooShort`. More
    /// bytes than Argon2 takes, 2^32-1, gives `TooLarge`.
    pub fn new(text: &str) -> Result<Self, Error> {
        let mut password = Self(Zeroizing::new(String::new()));
        clear_stack_after(|| {
            // The length first: a buffer that grows would leave copies behind.
            let (mut chars, mut bytes) = (0_usize, Some(0_usize));
            for char in text.nfkc() {
                chars = chars.saturating_add(1);
                bytes = bytes.and_then(|bytes| bytes.checked_add(char.len_utf8()));
            }
            if chars < MIN_PASSWORD_LENGTH {
                return Err(Error::PasswordTooShort);
            }
            // In WebAssembly a longer length does not even fit in a `usize`.
            let bytes = bytes
                .filter(|bytes| u32::try_from(*bytes).is_ok())
                .ok_or(Error::TooLarge)?;
            password
                .0
                .try_reserve_exact(bytes)
                .map_err(|_| Error::OutOfMemory)?;
            text.nfkc().for_each(|char| password.0.push(char));
            Ok(())
        })?;
        Ok(password)
    }

    pub(crate) fn as_bytes(&self) -> &[u8] {
        self.0.as_bytes()
    }
}

/// The only two ways to run Argon2id.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HashSetting {
    /// 64 MiB of memory, 3 passes.
    Standard = 1,
    /// 32 MiB of memory, 6 passes.
    LowMemory = 2,
}

impl HashSetting {
    /// Any other byte than 1 or 2 gives `Damaged`.
    pub(crate) fn from_byte(byte: u8) -> Result<Self, Error> {
        match byte {
            1 => Ok(Self::Standard),
            2 => Ok(Self::LowMemory),
            _ => Err(Error::Damaged),
        }
    }

    pub(crate) fn byte(self) -> u8 {
        match self {
            Self::Standard => 1,
            Self::LowMemory => 2,
        }
    }
}

/// Argon2id, version 0x13, with 1 lane.
pub fn argon2id(password: &[u8], salt: &[u8; 16], setting: HashSetting) -> Result<Derived, Error> {
    #[cfg(feature = "test-tools")]
    if let Some(hash) = crate::test_tools::quick_hash(password, salt, setting) {
        return Ok(hash);
    }
    let (memory_kib, passes) = match setting {
        HashSetting::Standard => (65_536, 3),
        HashSetting::LowMemory => (32_768, 6),
    };
    let mut hash = Box::new(Zeroizing::new([0; 32]));
    let params = Params::new(memory_kib, passes, 1, Some(hash.len())).map_err(argon2_error)?;

    let mut blocks = Zeroizing::new(Vec::new());
    blocks
        .try_reserve_exact(params.block_count())
        .map_err(|_| Error::OutOfMemory)?;
    blocks.resize(params.block_count(), Block::new());

    #[cfg(feature = "test-tools")]
    crate::test_tools::count_argon2id();
    let argon2 = Argon2::new(Algorithm::Argon2id, Version::V0x13, params);
    clear_stack_after(|| {
        argon2.hash_password_into_with_memory(password, salt, &mut hash[..], &mut blocks[..])
    })
    .map_err(argon2_error)?;
    Ok(hash)
}

/// The settings, salt and output always fit, so what is left is a password of
/// 4 GiB or more.
fn argon2_error(_: argon2::Error) -> Error {
    Error::TooLarge
}

/// HKDF with SHA-256. The parts of `ikm` and of `info` are joined.
pub fn derive(ikm: &[&[u8]], salt: &[u8], info: &[&[u8]]) -> Derived {
    expand(&extract(salt, ikm), info)
}

/// The first half of HKDF.
pub(crate) fn extract(salt: &[u8], ikm: &[&[u8]]) -> Derived {
    let mut root = Box::new(Zeroizing::new([0; 32]));
    clear_stack_after(|| {
        let mut extract = HkdfExtract::<Sha256>::new(Some(salt));
        ikm.iter().for_each(|part| extract.input_ikm(part));
        **root = extract.finalize().0.into();
    });
    root
}

/// The second half of HKDF.
#[expect(clippy::expect_used, reason = "the lengths are fixed and allowed")]
pub(crate) fn expand(root: &[u8; 32], info: &[&[u8]]) -> Derived {
    let mut key = Box::new(Zeroizing::new([0; 32]));
    clear_stack_after(|| {
        Hkdf::<Sha256>::from_prk(root)
            .ok()
            .and_then(|hkdf| hkdf.expand_multi_info(info, &mut key[..]).ok())
    })
    .expect("HKDF takes a root of 32 bytes and gives up to 8,160");
    key
}

/// XChaCha20-Poly1305: the encrypted bytes, then the tag. Every call with the
/// same key needs a new random nonce.
pub fn seal(key: &[u8; 32], nonce: &[u8; 24], aad: &[u8], plain: &[u8]) -> Result<Vec<u8>, Error> {
    let length = plain.len().checked_add(TAG_BYTES).ok_or(Error::TooLarge)?;
    let mut sealed = Zeroizing::new(Vec::new());
    sealed
        .try_reserve_exact(length)
        .map_err(|_| Error::OutOfMemory)?;
    sealed.extend_from_slice(plain);
    let tag = seal_in_place(key, nonce, aad, &mut sealed)?;
    sealed.extend_from_slice(&tag);
    Ok(std::mem::take(&mut *sealed))
}

/// Like [`seal`], but replaces the plain bytes and gives only the tag. After an
/// error they can still be plain.
pub(crate) fn seal_in_place(
    key: &[u8; 32],
    nonce: &[u8; 24],
    aad: &[u8],
    bytes: &mut [u8],
) -> Result<[u8; TAG_BYTES], Error> {
    clear_stack_after(|| {
        XChaCha20Poly1305::new(key.into()).encrypt_inout_detached(nonce.into(), aad, bytes.into())
    })
    .map(Into::into)
    .map_err(|_| Error::TooLarge)
}

/// The reverse of [`seal`]. Any change gives `Damaged`.
pub fn open(
    key: &[u8; 32],
    nonce: &[u8; 24],
    aad: &[u8],
    sealed: &[u8],
) -> Result<Zeroizing<Vec<u8>>, Error> {
    let (encrypted, tag) = sealed
        .split_last_chunk::<TAG_BYTES>()
        .ok_or(Error::Damaged)?;
    let mut plain = Zeroizing::new(Vec::new());
    plain
        .try_reserve_exact(encrypted.len())
        .map_err(|_| Error::OutOfMemory)?;
    plain.extend_from_slice(encrypted);
    clear_stack_after(|| {
        XChaCha20Poly1305::new(key.into()).decrypt_inout_detached(
            nonce.into(),
            aad,
            plain.as_mut_slice().into(),
            tag.into(),
        )
    })
    .map_err(|_| Error::Damaged)?;
    Ok(plain)
}

/// Runs a calculation, then overwrites the stack that it used: the crates leave
/// copies of keys there. Its result must not hold a secret outside the heap,
/// because moving it can leave a copy too. Such secrets go out through a `&mut`.
pub(crate) fn clear_stack_after<T>(calculate: impl FnOnce() -> T) -> T {
    // In its own frame, below this one.
    #[inline(never)]
    fn run<T>(calculate: impl FnOnce() -> T) -> T {
        calculate()
    }
    let result = run(calculate);
    zeroize_stack::<STACK_BYTES>();
    result
}

#[cfg(test)]
mod tests {
    use super::{HashSetting, MasterPassword, RecoveryCode, SecretKey, VaultKey, open, seal};
    use crate::testing::{SECRET, hex, up};
    use crate::{Error, VaultId};
    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    fn password(text: &str) -> Result<Vec<u8>, Error> {
        MasterPassword::new(text).map(|password| password.as_bytes().to_vec())
    }

    /// Other data gives other password bytes, and the vault would not open.
    #[test]
    fn unicode_data_is_the_version_in_the_spec() {
        assert_eq!(unicode_normalization::UNICODE_VERSION, (18, 0, 0));
    }

    #[test]
    fn password_bytes_are_nfkc() {
        for (text, bytes) in [
            ("\u{e9}abc", &b"\xc3\xa9abc"[..]),
            ("e\u{301}abc", b"\xc3\xa9abc"),
            ("１２３４", b"1234"),
            ("1234 ", b"1234 "),
            (" 1234", b" 1234"),
            ("ABCd", b"ABCd"),
            ("\u{fb03}a", b"ffia"),
        ] {
            assert_eq!(password(text).as_deref(), Ok(bytes), "{text:?}");
        }
    }

    #[test]
    fn passwords_have_at_least_4_code_points() {
        for text in ["", "abc", "\u{e9}", "e\u{301}", "abe\u{301}", "😀😀😀"] {
            assert_eq!(password(text), Err(Error::PasswordTooShort), "{text:?}");
        }
        for text in ["1234", "    ", "😀😀😀😀"] {
            assert_eq!(password(text).as_deref(), Ok(text.as_bytes()), "{text:?}");
        }
        let long = "x".repeat(1_000_000);
        assert_eq!(password(&long).as_deref(), Ok(long.as_bytes()));
    }

    /// A buffer that grew would have left copies of the password behind.
    #[test]
    fn password_reserves_the_exact_length() {
        let password = MasterPassword::new(&"\u{fb03}é１".repeat(100)).unwrap();
        assert_eq!(password.0.len(), 600);
        assert_eq!(password.0.capacity(), 600);
    }

    #[test]
    fn keys_have_a_fixed_length() {
        assert_eq!(VaultKey::from_bytes(&[7; 32]).unwrap().as_bytes(), &[7; 32]);
        for length in [0, 16, 31, 33] {
            let key = VaultKey::from_bytes(&vec![7; length]);
            assert_eq!(key.err(), Some(Error::InvalidValue), "{length}");
        }
        for length in [0, 15, 17, 32] {
            let bytes = vec![7; length];
            let secret = SecretKey::from_bytes(&bytes).err();
            assert_eq!(secret, Some(Error::InvalidValue), "{length}");
            let code = RecoveryCode::from_bytes(&bytes).err();
            assert_eq!(code, Some(Error::InvalidValue), "{length}");
        }
    }

    /// The one in section 12 of the format. Both the vault key and the vault id count.
    #[test]
    fn secret_key_belongs_to_the_vault_key() {
        let secret = |vault, key| {
            let key = VaultKey::from_bytes(&up(key, 32)).unwrap();
            let vault = VaultId(up(vault, 16).try_into().unwrap());
            SecretKey::of(vault, &key).as_bytes().to_vec()
        };
        assert_eq!(secret(0, 0x20), hex(SECRET));
        assert_ne!(secret(1, 0x20), hex(SECRET));
        assert_ne!(secret(0, 0x21), hex(SECRET));
    }

    #[test]
    fn debug_shows_no_secrets() {
        let bytes = [77; 32];
        let text = format!(
            "{:?} {:?} {:?} {:?}",
            VaultKey::from_bytes(&bytes).unwrap(),
            SecretKey::from_bytes(&bytes[..16]).unwrap(),
            RecoveryCode::from_bytes(&bytes[..16]).unwrap(),
            MasterPassword::new("MMMM").unwrap(),
        );
        assert_eq!(
            text,
            "VaultKey(Zeroizing { .. }) SecretKey(Zeroizing { .. }) \
             RecoveryCode(Zeroizing { .. }) MasterPassword(Zeroizing { .. })"
        );
    }

    #[test]
    fn only_two_settings_exist() {
        for byte in 0..=u8::MAX {
            let setting = HashSetting::from_byte(byte);
            assert_eq!(
                setting.map(HashSetting::byte),
                match byte {
                    1 | 2 => Ok(byte),
                    _ => Err(Error::Damaged),
                }
            );
        }
        assert_eq!(HashSetting::from_byte(1), Ok(HashSetting::Standard));
    }

    #[test]
    fn open_refuses_every_change() {
        let (key, nonce, aad, plain) = ([1; 32], [2; 24], [3; 5], [4; 70]);
        let sealed = seal(&key, &nonce, &aad, &plain).unwrap();
        assert_eq!(sealed.len(), 86);
        assert_eq!(**open(&key, &nonce, &aad, &sealed).unwrap(), plain);

        let flip = |bytes: &[u8], at: usize| {
            let mut bytes = bytes.to_vec();
            bytes[at] ^= 1;
            bytes
        };
        let damaged = Err(Error::Damaged);
        for at in 0..sealed.len() {
            assert_eq!(open(&key, &nonce, &aad, &flip(&sealed, at)), damaged);
        }
        for at in 0..key.len() {
            let key = flip(&key, at).try_into().unwrap();
            assert_eq!(open(&key, &nonce, &aad, &sealed), damaged);
        }
        for at in 0..nonce.len() {
            let nonce = flip(&nonce, at).try_into().unwrap();
            assert_eq!(open(&key, &nonce, &aad, &sealed), damaged);
        }
        for at in 0..aad.len() {
            assert_eq!(open(&key, &nonce, &flip(&aad, at), &sealed), damaged);
        }
        for length in 0..sealed.len() {
            assert_eq!(open(&key, &nonce, &aad, &sealed[..length]), damaged);
        }
    }

    #[test]
    fn empty_contents_are_still_authenticated() {
        let sealed = seal(&[1; 32], &[2; 24], b"a", b"").unwrap();
        assert_eq!(sealed.len(), 16);
        let plain = open(&[1; 32], &[2; 24], b"a", &sealed);
        assert_eq!(plain, Ok(vec![].into()));
        let other = open(&[1; 32], &[2; 24], b"b", &sealed);
        assert_eq!(other, Err(Error::Damaged));
    }
}
