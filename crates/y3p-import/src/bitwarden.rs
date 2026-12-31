//! Exports of Bitwarden as JSON: without encryption, or with a password of their own. The
//! format has no full document: this is what its clients write. The CSV is in `csv.rs`.

use aes::Aes256;
use argon2::{Algorithm::Argon2id, Argon2, Block, Params, Version};
use base64ct::{Base64, Encoding};
use cbc::Decryptor;
use cbc::cipher::block_padding::Pkcs7;
use cbc::cipher::{BlockModeDecrypt, KeyIvInit};
use hkdf::Hkdf;
use hmac::{Hmac, KeyInit, Mac};
use serde_json::Value;
use sha2::{Digest, Sha256};
use zeroize::Zeroizing;

use crate::found::{
    Algorithm, Earlier, EntryKind, Error, Extra, Found, Item, Lack, MAX_EARLIER, Otp, Reason,
    Refusal, Secret,
};
use crate::json::{self, Json, present, text};
use crate::{after_scheme, base32, csv, link};

// The most that Bitwarden lets a user set. The file says how much work its password takes, and
// nothing in it can be checked before that work.
const MAX_ROUNDS: u32 = 2_000_000;
const MAX_PASSES: u32 = 10;
const MAX_MEMORY_MIB: u32 = 1024;
const MAX_LANES: u32 = 16;

type Key = Zeroizing<[u8; 32]>;

pub(crate) fn is_export(file: &Value) -> bool {
    let has = |key| file.get(key).is_some();
    file.get("encrypted").is_some_and(Value::is_boolean)
        && (has("items") || has("data") || has("encKeyValidation_DO_NOT_EDIT"))
}

pub(crate) fn read(file: &Value, password: Option<&str>) -> Result<Found, Error> {
    let is = |key| file.get(key).and_then(Value::as_bool) == Some(true);
    if !is("encrypted") {
        return read_items(file);
    }
    if !is("passwordProtected") {
        return Err(Error::OnlyForAccount);
    }
    let sealed = Sealed::of(file)?;
    let vault = sealed.open(password.ok_or(Error::NeedsPassword)?)?;
    if vault.get("encrypted").and_then(Value::as_bool) == Some(true) {
        return Err(Error::Damaged);
    }
    read_items(&vault)
}

/// How the key is made from the password.
enum Hash {
    Pbkdf2(u32),
    Argon2id(Params),
}

impl Hash {
    fn of(file: &Value) -> Result<Self, Error> {
        let number = |key, max| {
            let number = file.get(key).and_then(Value::as_u64);
            let number = number.and_then(|number| u32::try_from(number).ok());
            number
                .filter(|number| (1..=max).contains(number))
                .ok_or(Error::Damaged)
        };
        match file.get("kdfType").and_then(Value::as_u64) {
            Some(0) => Ok(Self::Pbkdf2(number("kdfIterations", MAX_ROUNDS)?)),
            Some(1) => {
                let memory = number("kdfMemory", MAX_MEMORY_MIB)?.saturating_mul(1024);
                let passes = number("kdfIterations", MAX_PASSES)?;
                let lanes = number("kdfParallelism", MAX_LANES)?;
                let params = Params::new(memory, passes, lanes, Some(32));
                params.map(Self::Argon2id).map_err(|_| Error::Damaged)
            }
            Some(_) => Err(Error::NeedsNewerVersion),
            None => Err(Error::Damaged),
        }
    }

    /// `salt` is the text in the file, not the bytes that it stands for.
    fn key(&self, password: &str, salt: &str) -> Result<Key, Error> {
        let mut key = Zeroizing::new([0; 32]);
        match self {
            Self::Pbkdf2(rounds) => {
                let (password, salt) = (password.as_bytes(), salt.as_bytes());
                pbkdf2::pbkdf2_hmac::<Sha256>(password, salt, *rounds, &mut *key);
            }
            Self::Argon2id(params) => {
                let count = params.block_count();
                let mut blocks = Zeroizing::new(Vec::new());
                let reserved = blocks.try_reserve_exact(count);
                reserved.map_err(|_| Error::OutOfMemory)?;
                blocks.resize(count, Block::new());
                Argon2::new(Argon2id, Version::V0x13, params.clone())
                    .hash_password_into_with_memory(
                        password.as_bytes(),
                        &Sha256::digest(salt),
                        &mut *key,
                        &mut blocks[..],
                    )
                    .map_err(|_| Error::Damaged)?;
            }
        }
        Ok(key)
    }
}

/// `2.iv|data|mac`, each in base64: AES-256-CBC, and HMAC-SHA256 of the other two.
///
/// `encKeyValidation_DO_NOT_EDIT` in the file is only for finding out whether the password is
/// right. The MAC shows that too.
struct Sealed<'a> {
    hash: Hash,
    salt: &'a str,
    iv: [u8; 16],
    data: Zeroizing<Vec<u8>>,
    mac: [u8; 32],
}

impl<'a> Sealed<'a> {
    /// Finds all damage that shows without the password.
    fn of(file: &'a Value) -> Result<Self, Error> {
        let member = |key| file.get(key).and_then(Value::as_str).ok_or(Error::Damaged);
        let (kind, rest) = member("data")?.split_once('.').ok_or(Error::Damaged)?;
        match link::number::<u8>(kind) {
            Some(2) => {}
            // The others up to 6 are older, or for keys.
            Some(7..) => return Err(Error::NeedsNewerVersion),
            _ => return Err(Error::Damaged),
        }
        let mut parts = rest.split('|').map(Base64::decode_vec);
        let (Some(Ok(iv)), Some(Ok(data)), Some(Ok(mac)), None) =
            (parts.next(), parts.next(), parts.next(), parts.next())
        else {
            return Err(Error::Damaged);
        };
        // Whole blocks, and at least one.
        if data.is_empty() || !data.len().is_multiple_of(16) {
            return Err(Error::Damaged);
        }
        Ok(Self {
            hash: Hash::of(file)?,
            salt: member("salt")?,
            iv: iv.try_into().map_err(|_| Error::Damaged)?,
            data: data.into(),
            mac: mac.try_into().map_err(|_| Error::Damaged)?,
        })
    }

    fn open(mut self, password: &str) -> Result<Json, Error> {
        let key = self.hash.key(password, self.salt)?;
        let stretched = |purpose: &[u8]| {
            let mut key_of = Zeroizing::new([0; 32]);
            let hkdf = Hkdf::<Sha256>::from_prk(&*key).ok()?;
            hkdf.expand(purpose, &mut *key_of).ok()?;
            Some(key_of)
        };
        let (Some(data_key), Some(mac_key)) = (stretched(b"enc"), stretched(b"mac")) else {
            return Err(Error::Damaged);
        };
        let mut check = Hmac::<Sha256>::new_from_slice(&*mac_key).map_err(|_| Error::Damaged)?;
        check.update(&self.iv);
        check.update(&self.data);
        // The file can also be damaged: nothing shows which of the two it is.
        let is_right = check.verify_slice(&self.mac);
        is_right.map_err(|_| Error::WrongPassword)?;
        let cipher = Decryptor::<Aes256>::new((&*data_key).into(), &self.iv.into());
        let plain = cipher.decrypt_padded::<Pkcs7>(&mut self.data);
        json::read(plain.map_err(|_| Error::Damaged)?)
    }
}

fn read_items(vault: &Value) -> Result<Found, Error> {
    let items = vault.get("items").and_then(Value::as_array);
    let mut found = Found::default();
    let (mut has_folder, mut has_collection) = (false, false);
    for item in items.ok_or(Error::Damaged)? {
        has_folder |= present(item, "folderId").is_some();
        let collections = item.get("collectionIds").and_then(Value::as_array);
        has_collection |= collections.is_some_and(|ids| !ids.is_empty());
        for entry in read_item(item) {
            found.add(entry)?;
        }
    }
    let lists = [("folders", has_folder), ("collections", has_collection)];
    let unread = lists.into_iter().filter(|(_, has)| *has);
    found.unread = unread.map(|(name, _)| name.to_owned().into()).collect();
    Ok(found)
}

fn read_item(item: &Value) -> Vec<Result<Item, Refusal>> {
    let name = item.get("name").and_then(Value::as_str);
    let refusal = |reason| {
        let name = name.map(|name| name.trim().to_owned().into());
        vec![Err((name, reason))]
    };
    let reason = match item.get("type").and_then(Value::as_u64) {
        Some(1) => match login(item) {
            Some(Login {
                item,
                totp,
                more,
                missed,
            }) => {
                if !is_empty(&item.secret) || !totp.trim().is_empty() || !missed {
                    let mut entries = with_code(item, totp);
                    entries.extend(more.into_iter().map(Ok));
                    return entries;
                }
                Reason::Passkey
            }
            None => Reason::Unreadable,
        },
        Some(2) => Reason::Note,
        Some(3) => Reason::Card,
        Some(4) => Reason::Identity,
        Some(5) => Reason::SshKey,
        Some(6..=8) => Reason::Document,
        _ => Reason::UnknownType,
    };
    refusal(reason)
}

struct Login<'a> {
    /// With an empty password if there is none.
    item: Item,
    totp: &'a str,
    more: Vec<Item>,
    missed: bool,
}

/// `None` if something in it has another type than it should.
fn login(item: &Value) -> Option<Login<'_>> {
    let login = present(item, "login").unwrap_or(&Value::Null);
    let owned = |text: &str| Zeroizing::new(text.to_owned());
    let some = |text: &str| (!text.is_empty()).then(|| owned(text));

    let (mut websites, mut subdomains, mut lacks) = (vec![], vec![], vec![]);
    for website in list(login, "uris")? {
        let uri = text(website, "uri")?.trim();
        if uri.is_empty() {
            continue;
        }
        let with_subdomains = match present(website, "match").map(Value::as_u64) {
            // The same domain.
            Some(Some(0)) => true,
            // The same host, the start of the address, and the whole address. Without a rule, the
            // one in the settings of the user counts, which is not in the file.
            None | Some(Some(1..=3)) => false,
            _ => {
                if lacks.is_empty() {
                    lacks.push(Lack::WebsiteRules);
                }
                continue;
            }
        };
        websites.push(owned(uri));
        subdomains.push(with_subdomains);
    }
    let in_trash = present(item, "deletedDate").is_some();
    let archived = present(item, "archivedDate").is_some();
    let mut passkey = None;
    let mut more = vec![];
    let mut missed = false;
    for credential in list(login, "fido2Credentials")? {
        let Some(key) = crate::passkey::bitwarden(credential) else {
            missed = true;
            continue;
        };
        if passkey.is_none() {
            passkey = Some(key);
            continue;
        }
        // Each further one is for its own website and user. Never multiply the login's
        // unbounded lists and texts by the number of credentials in a foreign file.
        more.push(Item {
            name: key.rp_id.clone(),
            account: some(&key.user_name),
            notes: None,
            websites: vec![],
            secret: Secret::Missing(EntryKind::Password),
            extra: Some(Extra {
                passkey: Some(key),
                in_trash,
                archived,
                ..Extra::default()
            }),
        });
    }
    if missed {
        lacks.push(Lack::Passkeys);
    }
    if !list(item, "fields")?.is_empty() {
        lacks.push(Lack::Fields);
    }

    // Newest first. An earlier value of a hidden field is in there too.
    let mut earlier = vec![];
    for version in list(item, "passwordHistory")? {
        let password = text(version, "password")?;
        if !password.is_empty() {
            earlier.push(Earlier::Secret(Secret::Password(owned(password))));
        }
    }
    let left_out = earlier.len().saturating_sub(MAX_EARLIER);
    earlier.truncate(MAX_EARLIER);

    // As it stands there, like the password.
    let account = text(login, "username")?;
    let name = match text(item, "name")?.trim() {
        "" => websites.first().map_or("", |website| csv::host(website)),
        name => name,
    };
    Some(Login {
        item: Item {
            name: owned(if name.is_empty() {
                account.trim()
            } else {
                name
            }),
            account: some(account),
            notes: some(text(item, "notes")?),
            secret: match text(login, "password")? {
                "" if !earlier.is_empty() || passkey.is_some() => {
                    Secret::Missing(EntryKind::Password)
                }
                // As it stands there: a space can belong to it.
                password => Secret::Password(owned(password)),
            },
            websites,
            extra: Some(Extra {
                subdomains,
                passkey,
                in_trash,
                archived,
                earlier,
                left_out,
                lacks,
                ..Extra::default()
            }),
        },
        totp: text(login, "totp")?,
        more,
        missed,
    })
}

/// Nothing if it is missing. `None` if it is no list.
fn list<'a>(object: &'a Value, key: &str) -> Option<&'a [Value]> {
    match present(object, key) {
        None => Some(&[]),
        Some(list) => list.as_array().map(Vec::as_slice),
    }
}

/// Usually only `login`. Its code becomes an entry of its own, or takes the place of a password
/// that is missing. It has the name and the account of the login, not those in its link, because
/// that is what the user knows it by.
pub(crate) fn with_code(mut login: Item, totp: &str) -> Vec<Result<Item, Refusal>> {
    let totp = totp.trim();
    if totp.is_empty() {
        return vec![Ok(login)];
    }
    let code = code(totp);
    if !is_empty(&login.secret) {
        let code = match code {
            Ok(secret) => Ok(Item {
                name: login.name.clone(),
                account: login.account.clone(),
                notes: None,
                websites: login.websites.clone(),
                secret,
                extra: login.extra.as_ref().map(|extra| Extra {
                    subdomains: extra.subdomains.clone(),
                    in_trash: extra.in_trash,
                    archived: extra.archived,
                    ..Extra::default()
                }),
            }),
            Err(reason) => Err((Some(login.name.clone()), reason)),
        };
        return vec![Ok(login), code];
    }
    vec![match code {
        Ok(secret) => {
            login.secret = secret;
            Ok(login)
        }
        Err(reason) => Err((Some(login.name), reason)),
    }]
}

fn is_empty(secret: &Secret) -> bool {
    matches!(secret, Secret::Password(password) if password.is_empty())
}

/// A setup link, a link of Steam, or only the key.
fn code(totp: &str) -> Result<Secret, Reason> {
    if after_scheme(totp, "steam://").is_some() {
        return Err(Reason::Steam);
    }
    if let Some(link) = after_scheme(totp, "otpauth://") {
        return match link::read(link) {
            Ok(item) => Ok(item.secret),
            Err((_, reason)) => Err(reason),
        };
    }
    Ok(Secret::Otp(Otp {
        secret: base32::read(totp).ok_or(Reason::Secret)?,
        algorithm: Algorithm::Sha1,
        digits: 6,
        period: 30,
    }))
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use crate::Algorithm::{Sha1, Sha256};
    use crate::testing::{item, refused};
    use crate::{Earlier, EntryKind, Error, Extra, Found, Item, Lack, Reason, Secret, read_file};
    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    // `tests/files/README.md` says where they come from.
    const PERSONAL: &[u8] = include_bytes!("../tests/files/bitwarden.json");
    const ORGANISATION: &[u8] = include_bytes!("../tests/files/bitwarden-organisation.json");
    const ACCOUNT: &[u8] = include_bytes!("../tests/files/bitwarden-account.json");
    const PBKDF2: &[u8] = include_bytes!("../tests/files/bitwarden-password.json");
    const ARGON2: &[u8] = include_bytes!("../tests/files/bitwarden-password-argon2.json");
    const CSV: &[u8] = include_bytes!("../tests/files/bitwarden.csv");
    const PASSWORD: &str = "Caf\u{e9} au lait ";

    fn read(file: &Value, password: Option<&str>) -> Result<Found, Error> {
        read_file(file.to_string().as_bytes(), password)
    }

    fn password(text: &str) -> Secret {
        Secret::Password(text.to_owned().into())
    }

    fn login() -> Value {
        json!({
            "type": 1, "name": "Northwind", "notes": null, "folderId": null, "fields": [],
            "login": {"uris": [], "username": "alex", "password": "one", "totp": null},
        })
    }

    /// What becomes of one item, after this change of a usual login.
    fn one(change: impl FnOnce(&mut Value)) -> Found {
        let mut item = login();
        change(&mut item);
        read(&json!({"encrypted": false, "items": [item]}), None).unwrap()
    }

    fn extra(item: &Item) -> &Extra {
        item.extra.as_ref().unwrap()
    }

    fn websites(item: &Item) -> Vec<(&str, bool)> {
        let addresses = item.websites.iter().map(|website| website.as_str());
        addresses.zip(extra(item).subdomains.clone()).collect()
    }

    fn assert_is_personal(found: &Found) {
        let names = found.entries.iter().map(|item| item.name.as_str());
        assert_eq!(
            names.collect::<Vec<_>>(),
            [
                "Northwind",
                "Northwind",
                "Only a code",
                "Game Store",
                "forum.example",
                "Old shop"
            ]
        );
        assert_eq!(
            refused(found),
            [
                (5, Some("Game Store"), Reason::Steam),
                (6, Some("Passkey"), Reason::Passkey),
                (8, Some("Nothing"), Reason::NoPassword),
                (10, Some("Wi-Fi"), Reason::Note),
                (11, Some("Card"), Reason::Card),
                (12, Some("Me"), Reason::Identity),
                (13, Some("Server key"), Reason::SshKey),
                (14, Some("Bank account"), Reason::Document),
            ]
        );
        assert_eq!(found.unread.len(), 1);
        assert_eq!(found.unread[0].as_str(), "folders");
    }

    #[test]
    fn a_personal_vault() {
        let found = read_file(PERSONAL, None).unwrap();
        assert_is_personal(&found);
        let [login, code, only_code, _, _, trashed] = &found.entries[..] else {
            panic!("{found:?}")
        };

        assert_eq!(login.account.as_ref().unwrap().as_str(), "alex@example.com");
        assert_eq!(
            login.notes.as_ref().unwrap().as_str(),
            "Second line:\nask Alex"
        );
        assert_eq!(login.secret, password(" correct \"horse\", "));
        let taken = [
            ("https://northwind.example/login", false),
            ("https://mail.northwind.example", true),
            ("https://host.northwind.example:8443", false),
            ("https://northwind.example/start", false),
            ("https://exact.northwind.example/", false),
            ("androidapp://example.northwind.app", false),
        ];
        assert_eq!(websites(login), taken);
        assert_eq!(
            extra(login).earlier,
            [
                Earlier::Secret(password("the one before")),
                Earlier::Secret(password("the oldest")),
            ]
        );
        assert_eq!(
            extra(login).lacks,
            [Lack::WebsiteRules, Lack::Passkeys, Lack::Fields]
        );
        assert_eq!(extra(login).look, None);

        // Named after the login, not after its link. Nothing is said twice.
        let mut wanted = item(
            "Northwind",
            "alex@example.com",
            b"1234567890",
            Sha256,
            8,
            60,
        );
        wanted.websites.clone_from(&login.websites);
        wanted.extra = Some(Extra {
            subdomains: extra(login).subdomains.clone(),
            ..Extra::default()
        });
        assert_eq!(*code, wanted);

        assert_eq!(only_code.secret, item("", "", b"12345", Sha1, 6, 30).secret);
        assert_eq!(
            only_code.notes.as_ref().unwrap().as_str(),
            "Backup codes: 1111"
        );
        let in_trash = found.entries.iter().map(|item| extra(item).in_trash);
        assert_eq!(in_trash.filter(|is| *is).count(), 1);
        assert!(extra(trashed).in_trash);
    }

    #[test]
    fn an_organisation() {
        let found = read_file(ORGANISATION, None).unwrap();
        let kinds = found.entries.iter().map(|item| item.secret.kind());
        assert_eq!(
            kinds.collect::<Vec<_>>(),
            [EntryKind::Password, EntryKind::Password, EntryKind::Code]
        );
        assert_eq!(refused(&found), []);
        assert_eq!(found.unread[0].as_str(), "collections");
    }

    #[test]
    fn a_file_with_a_password() {
        for file in [PBKDF2, ARGON2] {
            let found = read_file(file, Some(PASSWORD)).unwrap();
            assert_is_personal(&found);
            assert_eq!(found, read_file(PERSONAL, None).unwrap());
            assert_eq!(read_file(file, None), Err(Error::NeedsPassword));
            for password in ["", "Caf\u{e9} au lait", "Cafe\u{301} au lait "] {
                let result = read_file(file, Some(password));
                assert_eq!(result, Err(Error::WrongPassword), "{password:?}");
            }
        }
    }

    #[test]
    fn a_file_for_one_account() {
        for password in [None, Some(PASSWORD)] {
            assert_eq!(read_file(ACCOUNT, password), Err(Error::OnlyForAccount));
        }
    }

    /// The same limits as in the settings of Bitwarden.
    #[test]
    fn a_file_cannot_ask_for_any_amount_of_work() {
        let with = |file: &[u8], key: &str, value: Value| {
            let mut file: Value = serde_json::from_slice(file).unwrap();
            file[key] = value;
            read(&file, None).unwrap_err()
        };
        for (file, key, most) in [
            (PBKDF2, "kdfIterations", 2_000_000_u64),
            (ARGON2, "kdfIterations", 10),
            (ARGON2, "kdfMemory", 1024),
            (ARGON2, "kdfParallelism", 16),
        ] {
            assert_eq!(with(file, key, most.into()), Error::NeedsPassword);
            for wrong in [
                json!(most + 1),
                json!(u64::MAX),
                json!(0),
                json!("3"),
                json!(1.5),
                Value::Null,
            ] {
                assert_eq!(with(file, key, wrong), Error::Damaged, "{key}");
            }
        }
        assert_eq!(with(PBKDF2, "kdfType", 2.into()), Error::NeedsNewerVersion);
        assert_eq!(with(PBKDF2, "kdfType", Value::Null), Error::Damaged);
    }

    #[test]
    fn a_changed_file_does_not_open() {
        let with = |key: &str, value: Value| {
            let mut file: Value = serde_json::from_slice(PBKDF2).unwrap();
            file["kdfIterations"] = 1.into();
            file[key] = value;
            read(&file, Some(PASSWORD)).unwrap_err()
        };
        let text = |text: &str| Value::from(text.to_owned());
        let block = "AAAAAAAAAAAAAAAAAAAAAA==";
        let mac = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=";
        for (data, error) in [
            (format!("2.{block}|{block}|{mac}"), Error::WrongPassword),
            (format!("2.{block}|{block}|{block}"), Error::Damaged),
            (format!("2.{mac}|{block}|{mac}"), Error::Damaged),
            (format!("2.{block}|AAAA|{mac}"), Error::Damaged),
            (format!("2.{block}||{mac}"), Error::Damaged),
            (format!("2.{block}|{block}"), Error::Damaged),
            (format!("2.{block}|{block}|{mac}|{mac}"), Error::Damaged),
            (format!("2.{block}|?|{mac}"), Error::Damaged),
            (format!("0.{block}|{block}"), Error::Damaged),
            (format!("{block}|{block}|{mac}"), Error::Damaged),
            (format!("7.{block}"), Error::NeedsNewerVersion),
            (String::new(), Error::Damaged),
        ] {
            assert_eq!(with("data", text(&data)), error, "{data}");
        }
        assert_eq!(with("data", 1.into()), Error::Damaged);
        assert_eq!(with("salt", Value::Null), Error::Damaged);
        // Nobody is asked for a password that cannot help.
        let mut file: Value = serde_json::from_slice(PBKDF2).unwrap();
        file["data"] = format!("2.{block}|{block}|{block}").into();
        assert_eq!(read(&file, None), Err(Error::Damaged));
        assert_eq!(with("salt", text("other")), Error::WrongPassword);
    }

    #[test]
    fn rules_of_websites() {
        let found = one(|item| {
            item["login"]["uris"] = json!([
                {"uri": "a.example"},
                {"uri": " https://b.example ", "match": null},
                {"uri": "https://e.example", "match": 0},
                {"uri": "", "match": 4},
                {"uri": null},
                {"uri": "https://c.example", "match": 5},
                {"uri": "https://d.example", "match": 9},
            ]);
        });
        let [item] = &found.entries[..] else {
            panic!("{found:?}")
        };
        assert_eq!(
            websites(item),
            [
                ("a.example", false),
                ("https://b.example", false),
                ("https://e.example", true)
            ]
        );
        assert_eq!(extra(item).lacks, [Lack::WebsiteRules]);
    }

    #[test]
    fn archived_logins_are_marked_with_their_codes() {
        let found = one(|item| {
            item["archivedDate"] = "2026-03-04T09:15:00.000Z".into();
            item["login"]["totp"] = "GEZDGNBV".into();
        });
        let archived = found.entries.iter().map(|item| extra(item).archived);
        assert_eq!(archived.collect::<Vec<_>>(), [true, true]);
        assert!(!extra(&one(|_| {}).entries[0]).archived);

        let csv = |date: &str| {
            let text = format!(
                "type,name,archivedDate,login_uri,login_password,login_totp\n\
                 login,Northwind,{date},\"a.example,b.example\",one,GEZDGNBV\n"
            );
            read_file(text.as_bytes(), None).unwrap()
        };
        for item in csv("2026-03-04T09:15:00.000Z").entries {
            assert!(extra(&item).archived);
            assert_eq!(extra(&item).subdomains, [false, false]);
        }
        assert_eq!(csv("").entries[0].extra, None);
    }

    /// Bitwarden fills them in too.
    #[test]
    fn spaces_around_a_user_name_stay() {
        let csv = "name,login_uri,login_username,login_password\n,, alex ,one\n";
        for found in [
            one(|item| {
                item["name"] = "".into();
                item["login"]["username"] = " alex ".into();
            }),
            read_file(csv.as_bytes(), None).unwrap(),
        ] {
            let item = &found.entries[0];
            assert_eq!(item.name.as_str(), "alex");
            assert_eq!(item.account.as_ref().unwrap().as_str(), " alex ");
        }
    }

    #[test]
    fn earlier_passwords_stay_without_one_in_use() {
        let history = |count: usize| {
            let versions = (0..count).map(|at| json!({"password": at.to_string()}));
            Value::from(versions.collect::<Vec<_>>())
        };
        let found = one(|item| {
            item["passwordHistory"] = history(12);
            item["login"]["password"] = Value::Null;
            item["login"]["totp"] = "GEZDGNBV".into();
        });
        let [login, code] = &found.entries[..] else {
            panic!("{found:?}")
        };
        assert_eq!(login.secret, Secret::Missing(EntryKind::Password));
        assert_eq!((extra(login).earlier.len(), extra(login).left_out), (10, 2));
        assert_eq!(code.secret.kind(), EntryKind::Code);
        assert_eq!(extra(code).earlier, []);
    }

    #[test]
    fn what_is_wrong_is_refused_by_name() {
        let name = Some("Northwind");
        for (key, value) in [
            ("uris", json!({})),
            ("uris", json!([{"uri": 1}])),
            ("username", json!(1)),
            ("password", json!(["one"])),
            ("totp", json!(1)),
            ("fido2Credentials", json!("x")),
        ] {
            let found = one(|item| item["login"][key] = value);
            assert_eq!(refused(&found), [(1, name, Reason::Unreadable)], "{key}");
        }
        for (key, value) in [
            ("notes", json!(1)),
            ("fields", json!({})),
            ("passwordHistory", json!([{"password": 1}])),
        ] {
            let found = one(|item| item[key] = value);
            assert_eq!(refused(&found), [(1, name, Reason::Unreadable)], "{key}");
        }
        for (kind, reason) in [
            (json!(9), Reason::UnknownType),
            (json!("1"), Reason::UnknownType),
            (Value::Null, Reason::UnknownType),
        ] {
            let found = one(|item| item["type"] = kind);
            assert_eq!(refused(&found), [(1, name, reason)]);
        }
        // The password of the same login stays.
        for (totp, reason) in [
            ("otpauth://hotp/A?secret=GEZDGNBV", Reason::Counter),
            ("otpauth://totp/A?secret=GEZDGNBV&digits=5", Reason::Digits),
            ("OTPAUTH://totp/A", Reason::Secret),
            ("Steam://GEZDGNBV", Reason::Steam),
            ("0189", Reason::Secret),
        ] {
            let found = one(|item| item["login"]["totp"] = totp.into());
            assert_eq!(found.entries.len(), 1);
            assert_eq!(refused(&found), [(2, name, reason)], "{totp}");
        }
        let found = read(&json!({"encrypted": false, "items": [1]}), None).unwrap();
        assert_eq!(refused(&found), [(1, None, Reason::UnknownType)]);
        for items in [json!({}), Value::Null] {
            let result = read(&json!({"encrypted": false, "items": items}), None);
            assert_eq!(result, Err(Error::Damaged));
        }
    }

    #[test]
    fn a_login_without_anything_in_it() {
        for change in [
            |item: &mut Value| item["login"] = json!({}),
            |item: &mut Value| item["login"] = Value::Null,
        ] {
            let found = one(change);
            assert_eq!(
                refused(&found),
                [(1, Some("Northwind"), Reason::NoPassword)]
            );
        }
    }

    #[test]
    fn a_csv_file() {
        let found = read_file(CSV, None).unwrap();
        let names = found.entries.iter().map(|item| item.name.as_str());
        assert_eq!(
            names.collect::<Vec<_>>(),
            [
                "Northwind",
                "Northwind",
                "Only a code",
                "Game Store",
                "forum.example"
            ]
        );
        assert_eq!(
            refused(&found),
            [
                (5, Some("Game Store"), Reason::Steam),
                (6, Some("Passkey"), Reason::NoPassword),
                (8, Some("Nothing"), Reason::NoPassword),
                (9, Some("Wi-Fi"), Reason::Note),
            ]
        );
        assert_eq!(found.entries[0].secret, password(" correct \"horse\", "));
        // It does not say which rule each of them has.
        assert_eq!(found.entries[0].websites.len(), 8);
        assert_eq!(found.entries[0].extra, None);
        assert_eq!(found.entries[1].secret.kind(), EntryKind::Code);
        let unread: Vec<_> = found.unread.iter().map(|name| name.as_str()).collect();
        assert_eq!(unread, ["folder", "fields"]);
    }
}
