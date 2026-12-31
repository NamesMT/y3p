//! Codes and passwords that people type (all of the codes).

use base64ct::{Base64UrlUnpadded, Encoding};
use y3p_core::crypto::{
    HashSetting, LockKey, MasterPassword, RecoveryCode, SecretKey, VaultKey, argon2id, derive, seal,
};
use y3p_core::test_tools::{password_bytes, skip_argon2id};
use y3p_core::{
    DeviceId, Error, KeysToWrap, Kit, Slots, Stamp, VaultId, draw_kit, read_kit, read_pairing,
    read_setup_key, read_storage_update, unwrap_password, write_kit, write_pairing,
    write_storage_update,
};

use crate::files::key;
use crate::world::KEY;
use crate::{Input, Machine};

/// The random bytes that give [`CODE_PASSWORD`].
const CODE_SYMBOLS: [u8; 10] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9];
const CODE_PASSWORD: &str = "01234-56789";

/// Any text, also as a setup key, and a kit with any key. Gives whether the text is a
/// kit code.
pub fn kit(data: &[u8]) -> bool {
    let parts = |kit: &Kit| match kit {
        Kit::Normal(code) => (true, *code.as_bytes()),
        Kit::Strict(secret) => (false, *secret.as_bytes()),
    };
    let check = |kit: &Kit| {
        let again = read_kit(&write_kit(kit)).unwrap();
        assert_eq!(parts(&again), parts(kit));
        assert_eq!(draw_kit(kit).unwrap().size, 25);
    };

    let mut input = Input(data);
    let is_normal = input.byte() & 1 == 1;
    let key = input.bytes(16);
    if key.len() == 16 {
        check(&if is_normal {
            Kit::Normal(RecoveryCode::from_bytes(key).unwrap())
        } else {
            Kit::Strict(SecretKey::from_bytes(key).unwrap())
        });
    }
    let text = String::from_utf8_lossy(data);
    if let Ok(secret) = read_setup_key(&text) {
        assert!((1..=128).contains(&secret.len()));
    }
    let kit = read_kit(&text);
    kit.inspect(check).is_ok()
}

/// Any text as a master password. Gives whether it is long enough.
pub fn password(data: &[u8]) -> bool {
    skip_argon2id(true);
    let typed = match MasterPassword::new(&String::from_utf8_lossy(data)) {
        Ok(typed) => typed,
        Err(error) => {
            assert_eq!(error, Error::PasswordTooShort);
            return false;
        }
    };
    let bytes = password_bytes(&typed);
    let normal = str::from_utf8(&bytes).unwrap();
    let again = MasterPassword::new(normal).unwrap();
    assert_eq!(password_bytes(&again), normal.as_bytes());

    // So both forms open the same vault.
    let vault = VaultId([1; 16]);
    let stamp = Stamp {
        tick: 1,
        device: DeviceId([2; 8]),
    };
    let secret = SecretKey::from_bytes(&[3; 16]).unwrap();
    let key = VaultKey::from_bytes(&[4; 32]).unwrap();
    let lock = LockKey::from_bytes(&[5; 32]).unwrap();
    let keys = KeysToWrap {
        vault: &key,
        lock: &lock,
    };
    let mut slots = Slots::default();
    let (env, setting) = (&mut Machine::new(&[]), HashSetting::Standard);
    let set = slots.set_password(env, vault, stamp, &typed, &secret, keys, setting);
    set.unwrap();
    let found = unwrap_password(vault, slots.password().unwrap(), &again, &secret);
    assert_eq!(found.unwrap().as_bytes(), key.as_bytes());
    true
}

/// How `pairing` starts: any text as a code, or contents that are sealed first.
#[derive(Clone, Copy)]
pub(crate) struct Code {
    pub is_sealed: bool,
    pub is_update: bool,
    pub setting: HashSetting,
}

impl Code {
    fn read(byte: u8) -> Self {
        Self {
            is_sealed: byte & 1 == 1,
            is_update: byte & 2 == 2,
            setting: if byte & 4 == 4 {
                HashSetting::LowMemory
            } else {
                HashSetting::Standard
            },
        }
    }

    pub fn byte(self) -> u8 {
        let low = matches!(self.setting, HashSetting::LowMemory);
        u8::from(self.is_sealed) | u8::from(self.is_update) << 1 | u8::from(low) << 2
    }

    fn prefix(self) -> &'static str {
        if self.is_update {
            "y3p-store:"
        } else {
            "y3p-pair:"
        }
    }

    /// Writes a code with any contents, by section 4 of the codes.
    pub fn seal(
        self,
        setting: HashSetting,
        salt: &[u8; 16],
        nonce: &[u8; 24],
        contents: &[u8],
    ) -> String {
        let (purpose, label) = if self.is_update {
            (2, &b"code/storage"[..])
        } else {
            (1, &b"code/pairing"[..])
        };
        let setting_byte = match setting {
            HashSetting::Standard => 1,
            HashSetting::LowMemory => 2,
        };
        let header = [&b"Y3PC\0\x02"[..], &[purpose, setting_byte], salt, nonce].concat();
        let hash = argon2id(b"0123456789", salt, setting).unwrap();
        let vault_key = if self.is_update { &KEY[..] } else { &[] };
        let key = derive(&[&hash[..], vault_key], salt, &[b"y3p/1/", label]);
        let sealed = seal(&key, nonce, &header, contents).unwrap();
        let text = Base64UrlUnpadded::encode_string(&[header, sealed].concat());
        format!("{}{text}", self.prefix())
    }

    /// Reads a code, and writes what is in it again.
    fn rewrite(self, code: &str, salt: &[u8], nonce: &[u8]) -> Result<String, Error> {
        let env = &mut Machine::giving(&[&CODE_SYMBOLS, salt, nonce].concat());
        let written = if self.is_update {
            let key = key();
            let (vault, storage) = read_storage_update(code, CODE_PASSWORD, Some(&key))?;
            write_storage_update(env, vault, &key, &storage)
        } else {
            write_pairing(env, &read_pairing(code, CODE_PASSWORD)?)
        };
        let (code, password) = written.expect("what can be read can be written");
        assert_eq!(*password, CODE_PASSWORD);
        Ok(code)
    }
}

/// A pairing or storage update code. Gives whether it was accepted.
pub fn pairing(data: &[u8]) -> bool {
    skip_argon2id(true);
    let mut input = Input(data);
    let code = Code::read(input.byte());
    let (salt, nonce) = ([5; 16], [6; 24]);
    if code.is_sealed {
        let text = code.seal(code.setting, &salt, &nonce, input.0);
        return match code.rewrite(&text, &salt, &nonce) {
            Ok(again) => {
                // The core writes only this setting.
                let standard = code.seal(HashSetting::Standard, &salt, &nonce, input.0);
                assert_eq!(again, standard);
                true
            }
            Err(error) => {
                assert_ne!(error, Error::WrongCredential, "the code did not open");
                false
            }
        };
    }

    let text = String::from_utf8_lossy(input.0);
    let plain: String = text.split(['\t', '\n', '\r', ' ']).collect();
    let bytes = plain
        .strip_prefix(code.prefix())
        .map(Base64UrlUnpadded::decode_vec);
    let Some(Ok(bytes)) = bytes else {
        assert!(code.rewrite(&text, &salt, &nonce).is_err());
        return false;
    };
    let mut input = Input(&bytes);
    let (start, salt, nonce) = (input.bytes(8), input.bytes(16), input.bytes(24));
    let again = code.rewrite(&text, salt, nonce);
    if let Ok(again) = &again
        && start.ends_with(&[1])
    {
        assert_eq!(*again, plain);
    }
    again.is_ok()
}
