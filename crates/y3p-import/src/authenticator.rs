//! Backups of authenticator.cc: plain ones, and the three ways in which its releases have used
//! a password. The format has no document: this is what the app writes.

use std::collections::BTreeMap;

use argon2::{Algorithm::Argon2id, Argon2, Block, Params, Version};
use base64ct::{Base64Unpadded, Encoding};
use serde_json::Value;
use zeroize::Zeroizing;

use crate::found::{Algorithm, Error, Found, Item, Otp, Reason, Refusal, entry, names};
use crate::json::{self, Json, present, text};
use crate::{base32, link, openssl};

/// Each key costs a run of Argon2id. The app makes one when the password changes, and
/// removes those that nothing needs any more.
const MAX_KEYS: usize = 100;
/// For version 2, before it becomes text. The app makes 120 bytes. Every account costs a hash
/// of all of it.
const MAX_KEY_BYTES: usize = 1024;
// Never from the file: a file could demand any amount.
const HASH_MEMORY_KIB: u32 = 19_456;
const HASH_PASSES: u32 = 2;

type Passphrase = Zeroizing<String>;

/// Whether this is an object of accounts, each under its id.
pub(crate) fn is_backup(file: &Value) -> bool {
    let mut values = file.as_object().into_iter().flat_map(|file| file.values());
    values.any(is_account)
}

fn is_account(value: &Value) -> bool {
    is_locked(value) || value.get("secret").is_some()
}

/// Whether version 3 encrypted the whole account.
fn is_locked(account: &Value) -> bool {
    has_data_type(account, "EncOTPStorage")
}

/// Whether version 1 or 2 encrypted the secret of this account.
fn has_locked_secret(account: &Value) -> bool {
    let is_marked = present(account, "encrypted").is_some_and(|value| value != false);
    is_marked && account.get("secret").is_some()
}

fn has_data_type(value: &Value, name: &str) -> bool {
    value.get("dataType").is_some_and(|kind| kind == name)
}

pub(crate) fn read(backup: &Value, password: Option<&str>) -> Result<Found, Error> {
    let members = backup.as_object().ok_or(Error::Damaged)?;
    let (keys, mut accounts): (Vec<_>, Vec<_>) = members
        .iter()
        // Without the key of version 2. An account may have any id.
        .filter(|(id, value)| is_account(value) || !matches!(id.as_str(), "key" | "enc" | "hash"))
        .map(|(_, value)| value)
        .partition(|value| has_data_type(value, "Key"));
    if keys.len() > MAX_KEYS {
        return Err(Error::TooLarge);
    }
    let mut versions = keys.iter().filter_map(|key| present(key, "version"));
    if versions.any(|version| *version != 3) {
        return Err(Error::NeedsNewerVersion);
    }

    // As the app sorts them. Those with the same index stay in the order of their ids. With
    // `sort_by_key`, the WebAssembly module is much larger.
    accounts.sort_by_cached_key(|account| {
        let index = account.get("index").and_then(Value::as_u64);
        index.unwrap_or(u64::MAX)
    });
    let needs_password = |account: &&Value| is_locked(account) || has_locked_secret(account);
    let mut lock = if accounts.iter().any(needs_password) {
        Some(Lock::new(backup, password.ok_or(Error::NeedsPassword)?))
    } else {
        None
    };

    let mut found = Found::default();
    for account in accounts {
        found.add(match &mut lock {
            _ if !is_account(account) => Err((None, Reason::Unreadable)),
            Some(lock) if is_locked(account) => match lock.open_account(account)? {
                Some(account) => read_account(&account, secret_of(&account)),
                None => Err((None, Reason::Unreadable)),
            },
            Some(lock) if has_locked_secret(account) => match lock.open_secret(account) {
                Some(secret) => read_account(account, Ok(&secret)),
                None => read_account(account, Err(Reason::Unreadable)),
            },
            _ => read_account(account, secret_of(account)),
        })?;
    }
    if lock.is_some_and(|lock| !lock.has_opened) {
        return Err(Error::WrongPassword);
    }
    Ok(found)
}

/// Opens what is encrypted. Different accounts can need different passwords.
///
/// The app also keeps a hash to find out whether a password is right. It brings its own
/// settings, so what comes out of the envelope has to show that instead.
struct Lock<'a> {
    backup: &'a Value,
    password: &'a str,
    /// For versions 1 and 2. `None` if the password is wrong, or the key too long.
    passphrase: Option<Passphrase>,
    /// For version 3, by the id of the key. `None` for a key that cannot be used.
    passphrases: BTreeMap<&'a str, Option<Passphrase>>,
    /// The memory of Argon2id, the same for all keys. New memory for each would add up: once
    /// it is free, WebAssembly may not find a place in it for the next.
    blocks: Zeroizing<Vec<Block>>,
    has_opened: bool,
}

impl<'a> Lock<'a> {
    fn new(backup: &'a Value, password: &'a str) -> Self {
        // Some backups in the cloud have it outside, because of a mistake in the app.
        let place = present(backup, "key").unwrap_or(backup);
        let passphrase = match present(place, "enc").and_then(Value::as_str) {
            // Version 2: a random key, which is used as text.
            Some(key) => openssl::decrypt(key, password.as_bytes())
                .filter(|key| key.len() <= MAX_KEY_BYTES)
                .map(|key| to_hex(&key)),
            None => Some(password.to_owned().into()),
        };
        Self {
            backup,
            password,
            passphrase,
            passphrases: BTreeMap::new(),
            blocks: Vec::new().into(),
            has_opened: false,
        }
    }

    /// The secret of an account of version 1 or 2.
    fn open_secret(&mut self, account: &Value) -> Option<Zeroizing<String>> {
        let passphrase = self.passphrase.as_ref()?;
        let secret = account.get("secret")?.as_str()?;
        let secret = openssl::decrypt(secret, passphrase.as_bytes())?;
        let secret = str::from_utf8(&secret).ok()?;
        // Of the characters of base32, hexadecimal and the prefixes, and white space. That a
        // wrong password gives only such ones is as good as impossible.
        let is_usual = |char: char| {
            char.is_ascii_alphanumeric() || char.is_ascii_whitespace() || "-=".contains(char)
        };
        if !secret.chars().all(is_usual) {
            return None;
        }
        self.has_opened = true;
        Some(secret.to_owned().into())
    }

    /// An account of version 3.
    fn open_account(&mut self, account: &'a Value) -> Result<Option<Json>, Error> {
        let texts = ["keyId", "data"].map(|key| account.get(key).and_then(Value::as_str));
        let [Some(id), Some(data)] = texts else {
            return Ok(None);
        };
        if !self.passphrases.contains_key(id) {
            let key = self.backup.get(id).filter(|key| has_data_type(key, "Key"));
            let salt = key.and_then(|key| key.get("salt")?.as_str());
            let passphrase = match salt {
                Some(salt) => hash_password(self.password, salt, &mut self.blocks)?,
                None => None,
            };
            self.passphrases.insert(id, passphrase);
        }
        let passphrase = self.passphrases.get(id).and_then(Option::as_ref);
        let opened = passphrase.and_then(|passphrase| open_account(data, passphrase));
        self.has_opened |= opened.is_some();
        Ok(opened)
    }
}

fn open_account(data: &str, passphrase: &str) -> Option<Json> {
    let account = openssl::decrypt(data, passphrase.as_bytes())?;
    let account = json::read(&account).ok()?;
    account.is_object().then_some(account)
}

/// The passphrase of version 3: the hash as base64, not its bytes. `None` if the salt is
/// too short.
fn hash_password(
    password: &str,
    salt: &str,
    blocks: &mut Vec<Block>,
) -> Result<Option<Passphrase>, Error> {
    let mut hash = Zeroizing::new([0; 32]);
    let Ok(params) = Params::new(HASH_MEMORY_KIB, HASH_PASSES, 1, Some(hash.len())) else {
        return Ok(None);
    };
    blocks.clear();
    blocks
        .try_reserve_exact(params.block_count())
        .map_err(|_| Error::OutOfMemory)?;
    blocks.resize(params.block_count(), Block::new());
    let result = Argon2::new(Argon2id, Version::V0x13, params).hash_password_into_with_memory(
        password.as_bytes(),
        salt.as_bytes(),
        &mut *hash,
        &mut blocks[..],
    );
    Ok(result
        .is_ok()
        .then(|| Base64Unpadded::encode_string(&*hash).into()))
}

fn secret_of(account: &Value) -> Result<&str, Reason> {
    let secret = account.get("secret").and_then(Value::as_str);
    secret.ok_or(Reason::Secret)
}

fn read_account(account: &Value, secret: Result<&str, Reason>) -> Result<Item, Refusal> {
    let [Some(issuer), Some(user)] = ["issuer", "account"].map(|key| text(account, key)) else {
        return Err((None, Reason::Unreadable));
    };
    // `Name::website`. The app fills in codes there.
    let mut parts = issuer.split("::").map(str::trim);
    let name = parts.next().unwrap_or_default();
    let website = parts.next().filter(|website| !website.is_empty());
    let otp = secret.and_then(|secret| settings(account, secret));
    let mut item = entry(names(name, user), otp)?;
    item.websites
        .extend(website.map(|website| website.to_owned().into()));
    Ok(item)
}

/// Only what is missing gets its usual value. The app itself also replaces what it does not
/// know, and then shows wrong codes.
fn settings(account: &Value, secret: &str) -> Result<Otp, Reason> {
    let battle_net = without_prefix(secret)?;
    let kind = word(account, "type");
    let (is_battle_net, is_hex) = match kind.as_deref() {
        _ if battle_net.is_some() => (true, false),
        // Release 8 also calls imported accounts of type `hex` so. No base32 has these digits.
        None | Some("totp" | "1") => (false, secret.contains(['0', '1', '8', '9'])),
        Some("hotp" | "2" | "hhex" | "6") => return Err(Reason::Counter),
        Some("battle" | "3") => (true, false),
        Some("steam" | "4") => return Err(Reason::Steam),
        Some("hex" | "5") => (false, true),
        Some(_) => return Err(Reason::UnknownType),
    };
    let secret = battle_net.unwrap_or(secret);
    let secret = if is_hex {
        from_hex(secret)
    } else {
        base32::read(secret)
    };
    Ok(Otp {
        secret: secret.ok_or(Reason::Secret)?,
        algorithm: match word(account, "algorithm").as_deref() {
            None | Some("1") => Algorithm::Sha1,
            Some("2") => Algorithm::Sha256,
            Some("3") => Algorithm::Sha512,
            Some(name) => Algorithm::named(name)?,
        },
        digits: match word(account, "digits") {
            // The app ignores the number here.
            _ if is_battle_net => 8,
            None => 6,
            Some(digits) => link::number(&digits).ok_or(Reason::Digits)?,
        },
        period: match word(account, "period") {
            None => 30,
            Some(period) => link::number(&period).ok_or(Reason::Period)?,
        },
    })
}

/// The rest of a secret whose prefix makes it one of Battle.net: a code by time with 8
/// digits. `None` without a prefix. In the app it counts more than the type.
pub(crate) fn without_prefix(secret: &str) -> Result<Option<&str>, Reason> {
    // Hyphens may stand anywhere in base32, and all these letters could be part of it.
    let after = |prefix: &str| {
        let (start, rest) = secret.trim_start().split_at_checked(prefix.len())?;
        start.eq_ignore_ascii_case(prefix).then_some(rest)
    };
    if after("stm-").is_some() {
        return Err(Reason::Steam);
    }
    Ok(after("blz-").or_else(|| after("bliz-")))
}

/// In lower case. The app writes the same thing as a name, a number, or a number in quotes.
fn word(account: &Value, key: &str) -> Option<String> {
    present(account, key).map(|value| match value {
        Value::String(text) => text.to_ascii_lowercase(),
        Value::Number(number) => number.to_string(),
        // Not a word that anything knows.
        _ => String::new(),
    })
}

fn from_hex(text: &str) -> Option<Zeroizing<Vec<u8>>> {
    // Never more bytes than characters, so it does not grow and leave a copy.
    let mut bytes = Zeroizing::new(Vec::with_capacity(text.len()));
    let mut digits = text.bytes().filter(|byte| !byte.is_ascii_whitespace());
    while let Some(first) = digits.next() {
        bytes.push(link::hex(first)? << 4 | link::hex(digits.next()?)?);
    }
    Some(bytes)
}

/// In lower case.
fn to_hex(bytes: &[u8]) -> Zeroizing<String> {
    let mut text = Zeroizing::new(String::with_capacity(bytes.len().saturating_mul(2)));
    let digits = bytes.iter().flat_map(|byte| [byte >> 4, byte & 15]);
    text.extend(digits.filter_map(|digit| char::from_digit(digit.into(), 16)));
    text
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::{hash_password, open_account};
    use crate::Algorithm::{Sha1, Sha256, Sha512};
    use crate::openssl::{self, tests::encrypt};
    use crate::testing::{item, otp, refused};
    use crate::{Algorithm, Error, Found, Item, Reason, read_file, read_text};
    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    // `tests/files/README.md` says where they come from.
    const TEXT: &[u8] = include_bytes!("../tests/files/authenticator-8.0.2.txt");
    const PLAIN: &[u8] = include_bytes!("../tests/files/authenticator-8.0.2.json");
    const VERSION_1: &[u8] = include_bytes!("../tests/files/authenticator-5.3.2-password.json");
    const VERSION_2: &[u8] = include_bytes!("../tests/files/authenticator-6.3.5-password.json");
    const VERSION_3: &[u8] = include_bytes!("../tests/files/authenticator-8.0.2-password.json");
    const TWO_PASSWORDS: &[u8] = include_bytes!("../tests/files/authenticator-two-passwords.json");
    const PASSWORD: &str = "Caf\u{e9} au lait ";

    /// `0123456789abcdef0123`
    const HEX: &[u8] = b"\x01\x23\x45\x67\x89\xab\xcd\xef\x01\x23";
    /// `GEZDGNBV`
    const FIVE: &[u8] = b"12345";

    fn parsed(file: &[u8]) -> Value {
        serde_json::from_slice(file).unwrap()
    }

    fn read(backup: &Value, password: Option<&str>) -> Result<Found, Error> {
        read_file(backup.to_string().as_bytes(), password)
    }

    fn with_website(mut item: Item, website: &str) -> Item {
        item.websites = vec![website.to_owned().into()];
        item
    }

    fn account() -> Value {
        json!({
            "account": "alex",
            "encrypted": false,
            "hash": "a",
            "index": 0,
            "issuer": "Northwind",
            "secret": "GEZDGNBV",
            "type": "totp",
        })
    }

    /// A backup with one account, after this change.
    fn one(change: impl FnOnce(&mut Value)) -> Found {
        let mut account = account();
        change(&mut account);
        let backup = json!({ "a": account });
        let found = read(&backup, None).unwrap();
        assert_eq!(found.entries.len() + found.refused.len(), 1, "{backup}");
        found
    }

    fn entry(change: impl FnOnce(&mut Value)) -> Item {
        let mut found = one(change);
        assert_eq!(found.refused, []);
        found.entries.remove(0)
    }

    fn reason(change: impl FnOnce(&mut Value)) -> Reason {
        let found = one(change);
        assert_eq!(found.entries, []);
        assert_eq!(refused(&found)[0].1, Some("Northwind"));
        found.refused[0].reason
    }

    /// The account as version 1 encrypts it.
    fn locked(mut account: Value, password: &str) -> Value {
        let secret = account["secret"].as_str().unwrap();
        account["secret"] = encrypt(secret.as_bytes(), password.as_bytes()).into();
        account["encrypted"] = true.into();
        account
    }

    const SALT: &str = "3f3a3635d0ed77a1";

    fn key(id: &str) -> Value {
        json!({ "dataType": "Key", "hash": "", "id": id, "salt": SALT, "version": 3 })
    }

    /// The account as version 3 encrypts it, with the key `id`.
    fn locked_with_key(account: &str, password: &str, id: &str) -> Value {
        let passphrase = hash_password(password, SALT, &mut Vec::new())
            .unwrap()
            .unwrap();
        let data = encrypt(account.as_bytes(), passphrase.as_bytes());
        json!({ "dataType": "EncOTPStorage", "data": data, "keyId": id, "index": 0 })
    }

    #[test]
    fn text_of_links() {
        let found = read_file(TEXT, None).unwrap();
        assert_eq!(
            found.entries,
            [
                item("Tiệm bánh", "minh", b"1234567891", Sha512, 8, 60),
                item("Northwind", "alex@example.com", b"1234567890", Sha1, 6, 30),
            ]
        );
        assert_eq!(
            refused(&found),
            [
                // Hexadecimal: in a link it could also be a mistyped one.
                (2, Some("Hex Works"), Reason::Secret),
                (4, Some("Counter Shop"), Reason::Counter),
            ]
        );
    }

    #[test]
    fn a_plain_backup() {
        let found = read_file(PLAIN, None).unwrap();
        assert_eq!(
            found.entries,
            [
                item("Battle Shop", "an", b"1234567893", Sha1, 8, 30),
                item("Hex Works", "", HEX, Sha1, 6, 30),
                item("Northwind", "alex@example.com", b"1234567890", Sha1, 6, 30),
                with_website(
                    item("Tiệm bánh", "minh", b"1234567891", Sha512, 8, 60),
                    "banh.example"
                ),
            ]
        );
        assert_eq!(
            refused(&found),
            [
                (2, Some("Game Store"), Reason::Steam),
                (5, Some("Counter Shop"), Reason::Counter),
                (6, Some("Old Bank"), Reason::Algorithm),
            ]
        );
        // A password that nothing needs does no harm.
        assert_eq!(read_file(PLAIN, Some("x")), Ok(found));
    }

    /// That release encoded the names when a password was set, and showed them like this.
    #[test]
    fn version_1() {
        let found = read_file(VERSION_1, Some(PASSWORD)).unwrap();
        assert_eq!(
            found.entries,
            [
                item(
                    "Northwind",
                    "alex%40example.com",
                    b"1234567890",
                    Sha1,
                    6,
                    30
                ),
                item("Ti%E1%BB%87m%20b%C3%A1nh", "minh", FIVE, Sha1, 6, 60),
                item("Hex%20Works", "lan", HEX, Sha1, 6, 30),
                item("Battle%20Shop", "an", b"1234567890", Sha1, 8, 30),
            ]
        );
        assert_eq!(
            refused(&found),
            [
                (5, Some("Game%20Store"), Reason::Steam),
                (6, Some("Counter%20Shop"), Reason::Counter),
            ]
        );
    }

    fn assert_is_version_2(found: &Found) {
        assert_eq!(
            found.entries,
            [
                item("Northwind", "alex@example.com", b"1234567890", Sha1, 6, 30),
                item("Hex Works", "", HEX, Sha1, 6, 30),
                item("Battle Shop", "an", b"1234567893", Sha1, 8, 30),
                with_website(
                    item("Tiệm bánh", "minh", b"1234567891", Sha512, 8, 60),
                    "banh.example"
                ),
            ]
        );
        assert_eq!(
            refused(found),
            [
                (1, Some("Old Bank"), Reason::Algorithm),
                (2, Some("Counter Shop"), Reason::Counter),
                (7, Some("Game Store"), Reason::Steam),
            ]
        );
    }

    #[test]
    fn version_2() {
        assert_is_version_2(&read_file(VERSION_2, Some(PASSWORD)).unwrap());
        // Some backups in the cloud have the two parts of the key outside.
        let mut backup = parsed(VERSION_2);
        let key = backup.as_object_mut().unwrap().remove("key").unwrap();
        backup["enc"] = key["enc"].clone();
        backup["hash"] = key["hash"].clone();
        assert_is_version_2(&read(&backup, Some(PASSWORD)).unwrap());
    }

    /// The file chooses the key, and every account costs a hash of it.
    #[test]
    fn keys_of_version_2_have_at_most_1024_bytes() {
        for (length, wanted) in [(1024, Ok(1)), (1025, Err(Error::WrongPassword))] {
            let key = vec![0xab; length];
            let mut backup = json!({ "a": locked(account(), &"ab".repeat(length)) });
            backup["key"] = json!({ "enc": encrypt(&key, b"x"), "hash": "" });
            let found = read(&backup, Some("x"));
            assert_eq!(found.map(|found| found.entries.len()), wanted, "{length}");
        }
    }

    #[test]
    fn version_3() {
        let found = read_file(VERSION_3, Some(PASSWORD)).unwrap();
        // The same accounts as in the plain backup of the same app.
        assert_eq!(Ok(found), read_file(PLAIN, None));
    }

    #[test]
    fn accounts_with_another_password_are_named() {
        let defaults = item(
            "Synthetic",
            "defaults",
            b"Hello!\xde\xad\xbe\xef",
            Sha1,
            6,
            30,
        );
        let digits = b"12345678901234567890";
        let first = item(
            "Sintético & <teste>",
            "alice@example.test",
            digits,
            Sha256,
            8,
            45,
        );
        let found = read_file(TWO_PASSWORDS, Some("synthetic-password-a")).unwrap();
        assert_eq!(found.entries, [first, defaults]);
        // Its name is encrypted too.
        assert_eq!(refused(&found), [(1, None, Reason::Unreadable)]);

        let found = read_file(TWO_PASSWORDS, Some("synthetic-password-b")).unwrap();
        assert_eq!(found.entries, []);
        assert_eq!(
            refused(&found),
            [
                (1, Some("Synthetic"), Reason::Counter),
                (2, None, Reason::Unreadable),
                (3, None, Reason::Unreadable),
            ]
        );

        // In versions 1 and 2 the name can be read.
        let backup = json!({ "a": locked(account(), "x"), "b": locked(account(), "y") });
        let found = read(&backup, Some("y")).unwrap();
        assert_eq!(found.entries.len(), 1);
        assert_eq!(
            refused(&found),
            [(1, Some("Northwind"), Reason::Unreadable)]
        );
    }

    #[test]
    fn one_encrypted_account_must_open() {
        for file in [VERSION_1, VERSION_2, VERSION_3, TWO_PASSWORDS] {
            assert_eq!(read_file(file, None), Err(Error::NeedsPassword));
            assert_eq!(read_file(file, Some("x")), Err(Error::WrongPassword));
            assert_eq!(read_file(file, Some("")), Err(Error::WrongPassword));
        }
        // Accounts that are not encrypted don't make a password right.
        let backup = json!({ "a": account(), "b": locked(account(), "x") });
        assert_eq!(read(&backup, None), Err(Error::NeedsPassword));
        assert_eq!(read(&backup, Some("y")), Err(Error::WrongPassword));
        assert_eq!(read(&backup, Some("x")).unwrap().entries.len(), 2);
        // White space in a secret, as in a plain backup.
        let mut spaced = account();
        spaced["secret"] = " GE\tZD\r\nGNBV\n".into();
        for account in [spaced.clone(), locked(spaced, "x")] {
            let found = read(&json!({ "a": account }), Some("x")).unwrap();
            assert_eq!(found.entries.len(), 1, "{account}");
        }
        // A text that is no secret.
        let mut other = account();
        other["secret"] = "GEZD+GNBV".into();
        let backup = json!({ "a": locked(other, "x") });
        assert_eq!(read(&backup, Some("x")), Err(Error::WrongPassword));
    }

    #[test]
    fn a_password_is_used_exactly_as_typed() {
        for file in [VERSION_1, VERSION_2, VERSION_3] {
            for password in [
                "Caf\u{e9} au lait",
                " Caf\u{e9} au lait ",
                "caf\u{e9} au lait ",
                // The same letter as two characters.
                "Cafe\u{301} au lait ",
            ] {
                let result = read_file(file, Some(password));
                assert_eq!(result, Err(Error::WrongPassword), "{password:?}");
            }
        }
    }

    /// The format has no check, so some wrong passwords do give a result.
    #[test]
    fn a_thousand_wrong_passwords() {
        let of_version_3 = parsed(VERSION_3);
        let accounts = of_version_3.as_object().unwrap().values();
        let accounts: Vec<_> = accounts
            .filter_map(|value| value["data"].as_str())
            .collect();
        let of_version_1 = parsed(VERSION_1);
        let secrets = of_version_1.as_object().unwrap().values();
        let secrets: Vec<_> = secrets
            .map(|value| value["secret"].as_str().unwrap())
            .collect();
        assert_eq!((secrets.len(), accounts.len()), (6, 7));

        let mut results = [0, 0];
        for number in 0..1000 {
            let password = format!("wrong {number}");
            for file in [VERSION_1, VERSION_2] {
                let result = read_file(file, Some(&password));
                assert_eq!(result, Err(Error::WrongPassword), "{password}");
            }
            // Without the time that Argon2id takes.
            for data in &accounts {
                assert!(open_account(data, &password).is_none(), "{password}");
            }
            for (count, texts) in results.iter_mut().zip([&secrets, &accounts]) {
                let texts = texts.iter();
                *count += texts
                    .filter(|text| openssl::decrypt(text, password.as_bytes()).is_some())
                    .count();
            }
        }
        assert!(results.iter().all(|count| *count > 5), "{results:?}");
    }

    #[test]
    fn a_prefix_decides_the_type() {
        let battle = item("Northwind", "alex", FIVE, Sha1, 8, 30);
        for kind in ["totp", "hotp", "battle", "steam", "hex", "hhex", "unknown"] {
            for prefix in ["blz-", "bliz-", " BLIZ-"] {
                let change = |account: &mut Value| {
                    account["type"] = kind.into();
                    account["secret"] = format!("{prefix}GEZD-GNBV").into();
                };
                assert_eq!(entry(change), battle, "{kind} {prefix}");
                let link = format!("{kind}/Northwind:alex?secret={prefix}GEZD-GNBV&digits=6");
                let found = read_text(&format!("otpauth://{link}")).unwrap();
                assert_eq!(found.entries, std::slice::from_ref(&battle), "{link}");
            }
            for prefix in ["stm-", "%20STM-"] {
                let link = format!("otpauth://{kind}/Northwind?secret={prefix}GEZDGNBV");
                let found = read_text(&link).unwrap();
                assert_eq!(refused(&found), [(1, Some("Northwind"), Reason::Steam)]);
            }
            let steam = |account: &mut Value| {
                account["type"] = kind.into();
                account["secret"] = "stm-GEZDGNBV".into();
            };
            assert_eq!(reason(steam), Reason::Steam);
        }
        // Also where it only shows after decrypting.
        let mut old = account();
        old["secret"] = "blz-GEZDGNBV".into();
        let mut steam = account();
        steam["secret"] = "stm-GEZDGNBV".into();
        let backup = json!({ "a": locked(old, "x"), "b": locked(steam, "x") });
        let found = read(&backup, Some("x")).unwrap();
        assert_eq!(found.entries, [battle]);
        assert_eq!(refused(&found), [(2, Some("Northwind"), Reason::Steam)]);
        // An algorithm that no vault takes is refused all the same.
        let sha224 = |account: &mut Value| {
            account["secret"] = "blz-GEZDGNBV".into();
            account["algorithm"] = "SHA224".into();
        };
        assert_eq!(reason(sha224), Reason::Algorithm);
        // Without the hyphen it is base32.
        let secret = |account: &mut Value| account["secret"] = "stmaaaaa".into();
        assert_eq!(otp(&mut entry(secret)).digits, 6);
    }

    #[test]
    fn types_by_name_or_number() {
        for (kinds, secret, bytes, digits) in [
            ([json!("totp"), json!(1), json!("1")], "GEZDGNBV", FIVE, 6),
            ([json!("battle"), json!(3), json!("3")], "GEZDGNBV", FIVE, 8),
            (
                [json!("hex"), json!(5), json!("HEX")],
                "0123456789ABCDEF 0123",
                HEX,
                6,
            ),
            // All of its letters could be base32 too.
            (
                [json!("hex"), json!(5), json!("5")],
                "abcd2345",
                b"\xab\xcd\x23\x45",
                6,
            ),
            // Release 8 calls what it imports `totp`. No base32 has these digits.
            (
                [json!("totp"), json!(1), Value::Null],
                "0123456789abcdef0123",
                HEX,
                6,
            ),
        ] {
            for kind in kinds {
                let entry = entry(|account| {
                    account["type"] = kind.clone();
                    account["secret"] = secret.into();
                });
                let wanted = item("Northwind", "alex", bytes, Sha1, digits, 30);
                assert_eq!(entry, wanted, "{kind} {secret}");
            }
        }
        for (kind, wanted) in [
            (json!("hotp"), Reason::Counter),
            (json!(2), Reason::Counter),
            (json!("hhex"), Reason::Counter),
            (json!(6), Reason::Counter),
            (json!("steam"), Reason::Steam),
            (json!(4), Reason::Steam),
            (json!("motp"), Reason::UnknownType),
            (json!(""), Reason::UnknownType),
            (json!(0), Reason::UnknownType),
            (json!(7), Reason::UnknownType),
            (json!(1.5), Reason::UnknownType),
            (json!(true), Reason::UnknownType),
        ] {
            assert_eq!(reason(|account| account["type"] = kind.clone()), wanted);
        }
    }

    #[test]
    fn settings() {
        for (key, values, wanted) in [
            ("algorithm", [json!("SHA1"), json!(1)], (Sha1, 6, 30)),
            ("algorithm", [json!("SHA256"), json!(2)], (Sha256, 6, 30)),
            ("algorithm", [json!("sha512"), json!("3")], (Sha512, 6, 30)),
            ("algorithm", [Value::Null, json!(1)], (Sha1, 6, 30)),
            ("digits", [json!(8), json!("8")], (Sha1, 8, 30)),
            ("digits", [json!(6), Value::Null], (Sha1, 6, 30)),
            ("period", [json!(60), json!("60")], (Sha1, 6, 60)),
            ("period", [json!(30), Value::Null], (Sha1, 6, 30)),
        ] {
            for value in values {
                let mut item = entry(|account| account[key] = value.clone());
                let otp = otp(&mut item);
                let found: (Algorithm, u8, u16) = (otp.algorithm, otp.digits, otp.period);
                assert_eq!(found, wanted, "{key} {value}");
            }
        }
        for (key, value, wanted) in [
            ("algorithm", json!("GOST3411_2012_256"), Reason::Algorithm),
            ("algorithm", json!(4), Reason::Algorithm),
            ("algorithm", json!(5), Reason::Algorithm),
            ("algorithm", json!(0), Reason::Algorithm),
            ("algorithm", json!("MD5"), Reason::Algorithm),
            ("algorithm", json!(""), Reason::Algorithm),
            ("digits", json!(5), Reason::Digits),
            ("digits", json!(10), Reason::Digits),
            ("digits", json!(0), Reason::Digits),
            ("digits", json!(262), Reason::Digits), // 256 + 6
            ("digits", json!(6.5), Reason::Digits),
            ("digits", json!(""), Reason::Digits),
            ("digits", json!("+6"), Reason::Digits),
            ("period", json!(0), Reason::Period),
            ("period", json!(-30), Reason::Period),
            ("period", json!(301), Reason::Period),
            ("period", json!([30]), Reason::Period),
        ] {
            let found = reason(|account| account[key] = value.clone());
            assert_eq!(found, wanted, "{key} {value}");
        }
    }

    #[test]
    fn unusable_secrets_are_refused() {
        for (kind, secret, wanted) in [
            ("totp", Value::Null, Reason::Secret),
            ("totp", json!(""), Reason::Secret),
            ("totp", json!(12), Reason::Secret),
            ("totp", json!("GEZDGNB1"), Reason::Secret),
            ("totp", json!("GEZDGNBVG"), Reason::Secret),
            // Letters of both kinds, and an impossible length for base32.
            ("totp", json!("abcdef"), Reason::Secret),
            ("totp", json!("012"), Reason::Secret),
            ("hex", json!("abc"), Reason::Secret),
            ("hex", json!("+1"), Reason::Secret),
            ("hex", json!("GEZDGNBV"), Reason::Secret),
            ("hex", json!(""), Reason::Secret),
            ("battle", json!("01234567"), Reason::Secret),
            ("hex", json!("ab".repeat(129)), Reason::TooLong),
        ] {
            let found = reason(|account| {
                account["type"] = kind.into();
                account["secret"] = secret.clone();
            });
            assert_eq!(found, wanted, "{kind} {secret}");
        }
        // The password is right, although the secret cannot be used.
        let mut short = account();
        short["secret"] = "GEZDGNBVG".into();
        let found = read(&json!({ "a": locked(short, "x") }), Some("x")).unwrap();
        assert_eq!(refused(&found), [(1, Some("Northwind"), Reason::Secret)]);
    }

    #[test]
    fn names_and_websites() {
        for (issuer, account, name, rest, website) in [
            ("GitHub::github.com", "alex", "GitHub", "alex", "github.com"),
            (
                " GitHub :: github.com ",
                " alex ",
                "GitHub",
                "alex",
                "github.com",
            ),
            (
                "GitHub::github.com::x",
                "alex",
                "GitHub",
                "alex",
                "github.com",
            ),
            ("::github.com", "alex", "alex", "", "github.com"),
            ("GitHub::", "alex", "GitHub", "alex", ""),
            ("GitHub:github.com", "", "GitHub:github.com", "", ""),
            ("", "alex", "alex", "", ""),
            ("", "", "", "", ""),
        ] {
            let entry = entry(|value| {
                value["issuer"] = issuer.into();
                value["account"] = account.into();
            });
            let mut wanted = item(name, rest, FIVE, Sha1, 6, 30);
            if !website.is_empty() {
                wanted = with_website(wanted, website);
            }
            assert_eq!(entry, wanted, "{issuer}");
        }
        let missing = |account: &mut Value| {
            let account = account.as_object_mut().unwrap();
            account.remove("issuer").unwrap();
            account.remove("account").unwrap();
        };
        assert_eq!(entry(missing), item("", "", FIVE, Sha1, 6, 30));
        for key in ["issuer", "account"] {
            let found = one(|account| account[key] = json!(1));
            assert_eq!(refused(&found), [(1, None, Reason::Unreadable)]);
        }
    }

    /// Not in that of their ids, which mean nothing.
    #[test]
    fn accounts_are_in_the_order_of_their_index() {
        let numbered = |name: &str, index: Value| {
            let mut account = account();
            account["issuer"] = name.into();
            account["index"] = index;
            account
        };
        let backup = json!({
            "a": numbered("last", Value::Null),
            "b": numbered("third", json!(20)),
            "c": numbered("first", json!(3)),
            "d": numbered("second", json!(3)),
        });
        let found = read(&backup, None).unwrap();
        let names: Vec<_> = found
            .entries
            .iter()
            .map(|entry| entry.name.as_str())
            .collect();
        assert_eq!(names, ["first", "second", "third", "last"]);
    }

    #[test]
    fn what_is_no_account_is_unreadable() {
        let backup = json!({ "a": account(), "b": 1, "c": {}, "d": null, "e": ["secret"], "f": { "encrypted": true } });
        let found = read(&backup, None).unwrap();
        assert_eq!(found.entries.len(), 1);
        let unreadable = |position| (position, None, Reason::Unreadable);
        assert_eq!(refused(&found), [2, 3, 4, 5, 6].map(unreadable));
    }

    /// Version 2 has other things under these ids.
    #[test]
    fn an_account_may_have_any_id() {
        for id in ["key", "enc", "hash", "other"] {
            for account in [account(), locked(account(), "x")] {
                let found = read(&json!({ id: account }), Some("x")).unwrap();
                assert_eq!(found.entries.len(), 1, "{id}");
            }
        }
    }

    #[test]
    fn damaged_accounts_of_version_3() {
        let good = account().to_string();
        let good = locked_with_key(&good, "x", "k");
        let change = |key: &str, value: Value| {
            let mut account = good.clone();
            account[key] = value;
            account
        };
        let mut short_salt = key("short");
        short_salt["salt"] = "1234567".into();
        let mut no_salt = key("none");
        no_salt["salt"] = Value::Null;
        let backup = json!({
            "a": change("salt", json!(SALT)),
            "b": change("data", json!("U2FsdGVkX18=")),
            "c": change("data", Value::Null),
            "d": change("keyId", json!("other")),
            "e": change("keyId", Value::Null),
            // It has a salt, but is no key.
            "f": change("keyId", json!("a")),
            "g": change("keyId", json!("short")),
            "h": change("keyId", json!("none")),
            "i": locked_with_key("[]", "x", "k"),
            "j": locked_with_key("{", "x", "k"),
            "k": key("k"),
            "none": no_salt,
            "short": short_salt,
        });
        let found = read(&backup, Some("x")).unwrap();
        assert_eq!(
            found.entries,
            [item("Northwind", "alex", FIVE, Sha1, 6, 30)]
        );
        let unreadable = |position| (position, None, Reason::Unreadable);
        assert_eq!(
            refused(&found),
            [2, 3, 4, 5, 6, 7, 8, 9, 10].map(unreadable)
        );
    }

    #[test]
    fn versions_of_keys() {
        for (version, wanted) in [
            (json!(3), Err(Error::NeedsPassword)),
            (Value::Null, Err(Error::NeedsPassword)),
            (json!(4), Err(Error::NeedsNewerVersion)),
            (json!("4"), Err(Error::NeedsNewerVersion)),
        ] {
            let mut backup = parsed(VERSION_3);
            let mut keys = backup.as_object_mut().unwrap().values_mut();
            let key = keys.find(|value| value["dataType"] == "Key").unwrap();
            key["version"] = version;
            assert_eq!(read(&backup, None), wanted);
        }
    }

    /// Each of them costs time, and a real backup has one or two.
    #[test]
    fn at_most_100_keys() {
        for (count, wanted) in [
            (100, Err(Error::NeedsPassword)),
            (101, Err(Error::TooLarge)),
        ] {
            let mut backup = parsed(VERSION_3);
            for number in 1..count {
                backup[format!("key {number}")] = key("");
            }
            assert_eq!(read(&backup, None), wanted);
        }
    }

    #[test]
    fn at_most_2000_accounts() {
        let backup = |count| {
            let accounts = (0..count).map(|number| (number.to_string(), account()));
            Value::Object(accounts.collect())
        };
        assert_eq!(read(&backup(2000), None).unwrap().entries.len(), 2000);
        assert_eq!(read(&backup(2001), None), Err(Error::TooLarge));
    }

    /// Never a part of the accounts, and never a panic.
    #[test]
    fn a_backup_that_was_cut_off_is_damaged() {
        for file in [PLAIN, VERSION_1, VERSION_2, VERSION_3] {
            let end = file.iter().rposition(|byte| *byte == b'}').unwrap();
            for length in 1..=end {
                let result = read_file(&file[..length], Some(PASSWORD));
                assert_eq!(result, Err(Error::Damaged), "{length}");
            }
        }
    }
}
