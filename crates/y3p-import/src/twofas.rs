//! Backups of 2FAS, schema 1 to 4. The format has no document: this is what its apps for
//! Android and iOS write.

use aes_gcm::{AeadInOut, Aes256Gcm, KeyInit};
use base64ct::{Base64, Encoding};
use serde_json::Value;
use sha2::Sha256;
use zeroize::Zeroizing;

use crate::base32;
use crate::found::{Algorithm, Error, Found, Item, Otp, Reason, Refusal, entry, names};
use crate::json::{self, Json, present, text};

const ROUNDS: u32 = 10_000;
const MAX_SALT_BYTES: usize = 1024;
const TAG_BYTES: usize = 16;

/// Whether this is a backup of 2FAS, of any version.
pub(crate) fn is_backup(file: &Value) -> bool {
    let has = |key| file.get(key).is_some();
    has("schemaVersion") && (has("services") || has("servicesEncrypted"))
}

/// Reads all versions the same way: the older ones differ only in icons and other things
/// that no entry has.
pub(crate) fn read(backup: &Value, password: Option<&str>) -> Result<Found, Error> {
    match backup.get("schemaVersion").and_then(Value::as_u64) {
        Some(1..=4) => {}
        Some(5..) => return Err(Error::NeedsNewerVersion),
        Some(0) | None => return Err(Error::Damaged),
    }
    let services = present(backup, "services");
    let encrypted = match present(backup, "servicesEncrypted") {
        Some(text) => Some(text.as_str().ok_or(Error::Damaged)?),
        None => None,
    };
    let encrypted = encrypted.filter(|text| !text.is_empty());
    if services.is_none() && encrypted.is_none() {
        return Err(Error::Damaged);
    }

    let mut found = Found::default();
    if let Some(services) = services {
        add_services(&mut found, services)?;
    }
    // Then the list above is empty in the files of 2FAS.
    if let Some(encrypted) = encrypted {
        let password = password.ok_or(Error::NeedsPassword)?;
        add_services(&mut found, &*decrypt(encrypted, password)?)?;
    }
    Ok(found)
}

/// Reads `data:salt:iv`, each in base64. The end of the data is the tag.
///
/// `reference` in the backup is only for finding out whether the password is right. The tag
/// shows that too.
fn decrypt(encrypted: &str, password: &str) -> Result<Json, Error> {
    let mut parts = encrypted.split(':').map(Base64::decode_vec);
    let (Some(Ok(data)), Some(Ok(salt)), Some(Ok(iv)), None) =
        (parts.next(), parts.next(), parts.next(), parts.next())
    else {
        return Err(Error::Damaged);
    };
    let mut data = Zeroizing::new(data);
    let (services, tag) = data
        .split_last_chunk_mut::<TAG_BYTES>()
        .ok_or(Error::Damaged)?;
    let iv = <[u8; 12]>::try_from(iv).map_err(|_| Error::Damaged)?;
    // 256 bytes from Android, 32 from iOS.
    if !(1..=MAX_SALT_BYTES).contains(&salt.len()) {
        return Err(Error::Damaged);
    }

    let mut key = Zeroizing::new([0; 32]);
    pbkdf2::pbkdf2_hmac::<Sha256>(password.as_bytes(), &salt, ROUNDS, &mut *key);
    Aes256Gcm::new((&*key).into())
        .decrypt_inout_detached(&iv.into(), &[], (&mut *services).into(), (&*tag).into())
        .map_err(|_| Error::WrongPassword)?;
    json::read(services)
}

fn add_services(found: &mut Found, services: &Value) -> Result<(), Error> {
    for service in services.as_array().ok_or(Error::Damaged)? {
        found.add(read_service(service))?;
    }
    Ok(())
}

fn read_service(service: &Value) -> Result<Item, Refusal> {
    let unreadable = |name: &str| (Some(name.trim().to_owned().into()), Reason::Unreadable);
    let name = text(service, "name").ok_or((None, Reason::Unreadable))?;
    let otp = present(service, "otp").filter(|otp| otp.is_object());
    let otp = otp.ok_or_else(|| unreadable(name))?;
    let [Some(issuer), Some(account), Some(label)] =
        ["issuer", "account", "label"].map(|key| text(otp, key))
    else {
        return Err(unreadable(name));
    };
    entry(
        names(not_blank(name, issuer), not_blank(account, label)),
        settings(present(service, "secret"), otp),
    )
}

/// Only what is missing gets its usual value. 2FAS itself also replaces what it does not
/// know, and then shows wrong codes.
fn settings(secret: Option<&Value>, otp: &Value) -> Result<Otp, Reason> {
    let upper = |value: &Value| value.as_str().unwrap_or_default().to_ascii_uppercase();
    match present(otp, "tokenType").map(upper).as_deref() {
        None | Some("TOTP") => {}
        Some("HOTP") => return Err(Reason::Counter),
        Some("STEAM") => return Err(Reason::Steam),
        Some(_) => return Err(Reason::UnknownType),
    }
    Ok(Otp {
        secret: secret
            .and_then(Value::as_str)
            .and_then(base32::read)
            .ok_or(Reason::Secret)?,
        algorithm: match present(otp, "algorithm") {
            None => Algorithm::Sha1,
            Some(name) => Algorithm::named(name.as_str().unwrap_or_default())?,
        },
        digits: match present(otp, "digits") {
            None => 6,
            Some(digits) => number(digits).ok_or(Reason::Digits)?,
        },
        period: match present(otp, "period") {
            None => 30,
            Some(period) => number(period).ok_or(Reason::Period)?,
        },
    })
}

fn not_blank<'a>(text: &'a str, other: &'a str) -> &'a str {
    if text.trim().is_empty() { other } else { text }
}

fn number<T: TryFrom<u64>>(value: &Value) -> Option<T> {
    T::try_from(value.as_u64()?).ok()
}

#[cfg(test)]
mod tests {
    use aes_gcm::{AeadInOut, Aes256Gcm, KeyInit};
    use base64ct::{Base64, Encoding};
    use serde_json::{Value, json};
    use sha2::Sha256;

    use crate::Algorithm::{Sha1, Sha256 as Sha2, Sha512};
    use crate::testing::{item, otp, refused};
    use crate::{Error, Found, Item, Reason, read_file};
    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    // `tests/files/README.md` says where they come from.
    const SCHEMA_1: &[u8] = include_bytes!("../tests/files/twofas-schema-1.2fas");
    const SCHEMA_2: &[u8] = include_bytes!("../tests/files/twofas-schema-2.2fas");
    const SCHEMA_3: &[u8] = include_bytes!("../tests/files/twofas-schema-3.2fas");
    const SCHEMA_4: &[u8] = include_bytes!("../tests/files/twofas-schema-4.2fas");
    const ANDROID: &[u8] = include_bytes!("../tests/files/twofas-android-password.2fas");
    const IOS: &[u8] = include_bytes!("../tests/files/twofas-ios-password.2fas");
    const ANDROID_PASSWORD: &str = "Caf\u{e9} au lait ";
    const IOS_PASSWORD: &str = "correct horse";

    /// `GEZDGNBVGY3TQOJQ`
    const TEN: &[u8] = b"1234567890";
    /// `GEZDGNBV`
    const FIVE: &[u8] = b"12345";

    fn read(backup: &Value, password: Option<&str>) -> Result<Found, Error> {
        read_file(backup.to_string().as_bytes(), password)
    }

    fn service() -> Value {
        json!({
            "name": "Northwind",
            "secret": "GEZDGNBV",
            "otp": {
                "account": "alex",
                "issuer": "Northwind Inc.",
                "digits": 6,
                "period": 30,
                "algorithm": "SHA1",
                "tokenType": "TOTP",
            },
        })
    }

    /// A backup with one service, after this change.
    fn one(change: impl FnOnce(&mut Value)) -> Found {
        let mut service = service();
        change(&mut service);
        let backup = json!({ "schemaVersion": 4, "services": [service] });
        let found = read(&backup, None).unwrap();
        assert_eq!(found.entries.len() + found.refused.len(), 1, "{backup}");
        found
    }

    fn entry(change: impl FnOnce(&mut Value)) -> Item {
        let mut found = one(change);
        assert_eq!(found.refused, []);
        found.entries.remove(0)
    }

    /// As 2FAS does it: `data:salt:iv`, each in base64.
    fn lock(services: &[u8], password: &str, salt: &[u8]) -> String {
        let mut key = [0; 32];
        pbkdf2::pbkdf2_hmac::<Sha256>(password.as_bytes(), salt, 10_000, &mut key);
        let iv = [7; 12];
        let mut data = services.to_vec();
        let tag = Aes256Gcm::new(&key.into())
            .encrypt_inout_detached(&iv.into(), &[], data.as_mut_slice().into())
            .unwrap();
        data.extend_from_slice(&tag);
        [&data, salt, &iv].map(Base64::encode_string).join(":")
    }

    /// The part without this many characters at its start.
    fn after(part: &str, count: usize) -> &str {
        part.get(count..).unwrap()
    }

    fn locked(encrypted: &str) -> Value {
        json!({ "schemaVersion": 4, "services": [], "servicesEncrypted": encrypted })
    }

    #[test]
    fn schema_1() {
        let found = read_file(SCHEMA_1, None).unwrap();
        assert_eq!(
            found.entries,
            [
                item("Northwind", "alex@example.com", TEN, Sha1, 6, 30),
                item("Contoso/EU", "minh", FIVE, Sha2, 8, 60),
            ]
        );
        assert_eq!((refused(&found), found.part), (vec![], None));
    }

    #[test]
    fn schema_2() {
        let found = read_file(SCHEMA_2, None).unwrap();
        assert_eq!(
            found.entries,
            [
                item("Northwind", "alex@example.com", TEN, Sha1, 6, 30),
                item("Contoso", "", FIVE, Sha512, 7, 30),
            ]
        );
        assert_eq!(refused(&found), []);
    }

    #[test]
    fn schema_3() {
        let found = read_file(SCHEMA_3, None).unwrap();
        assert_eq!(
            found.entries,
            [
                item("Northwind", "alex@example.com", TEN, Sha1, 6, 30),
                item("Tiệm bánh \"Sớm\"", "", FIVE, Sha1, 6, 10),
            ]
        );
        assert_eq!(refused(&found), []);
    }

    fn assert_is_schema_4(found: &Found) {
        assert_eq!(
            found.entries,
            [
                item("Northwind", "alex", TEN, Sha1, 6, 30),
                // Only `label` has the account.
                item("Contoso", "minh", FIVE, Sha512, 8, 90),
            ]
        );
        assert_eq!(
            refused(found),
            [
                (2, Some("Counter Shop"), Reason::Counter),
                (3, Some("Game Store"), Reason::Steam),
                (4, Some("Old Bank"), Reason::Algorithm),
                (5, Some("Five"), Reason::Digits),
            ]
        );
    }

    #[test]
    fn schema_4() {
        assert_is_schema_4(&read_file(SCHEMA_4, None).unwrap());
        // A password that nothing needs does no harm.
        assert_is_schema_4(&read_file(SCHEMA_4, Some("x")).unwrap());
    }

    #[test]
    fn a_backup_with_a_password() {
        assert_is_schema_4(&read_file(ANDROID, Some(ANDROID_PASSWORD)).unwrap());
        let found = read_file(IOS, Some(IOS_PASSWORD)).unwrap();
        assert_eq!(found.entries, [item("Northwind", "alex", TEN, Sha1, 6, 30)]);
        for file in [ANDROID, IOS] {
            assert_eq!(read_file(file, None), Err(Error::NeedsPassword));
        }
    }

    #[test]
    fn a_password_is_used_exactly_as_typed() {
        for password in [
            "",
            "Caf\u{e9} au lait",
            " Caf\u{e9} au lait ",
            "Caf\u{e9} au lait  ",
            "caf\u{e9} au lait ",
            // The same letter as two characters.
            "Cafe\u{301} au lait ",
        ] {
            let result = read_file(ANDROID, Some(password));
            assert_eq!(result, Err(Error::WrongPassword), "{password:?}");
        }
        let services = json!([service()]).to_string();
        let decomposed = locked(&lock(services.as_bytes(), "Cafe\u{301}", b"salt"));
        assert!(read(&decomposed, Some("Cafe\u{301}")).is_ok());
        assert_eq!(
            read(&decomposed, Some("Caf\u{e9}")),
            Err(Error::WrongPassword)
        );
    }

    #[test]
    fn missing_settings_are_the_usual_ones() {
        let usual = item("Northwind", "alex", FIVE, Sha1, 6, 30);
        assert_eq!(entry(|_| {}), usual);
        for key in ["digits", "period", "algorithm", "tokenType"] {
            assert_eq!(entry(|service| service["otp"][key] = Value::Null), usual);
            let remove = |service: &mut Value| {
                service["otp"].as_object_mut().unwrap().remove(key).unwrap();
            };
            assert_eq!(entry(remove), usual, "{key}");
        }
    }

    #[test]
    fn supported_settings() {
        for (key, value, wanted) in [
            ("digits", json!(7), (Sha1, 7, 30)),
            ("digits", json!(8), (Sha1, 8, 30)),
            ("period", json!(1), (Sha1, 6, 1)),
            ("period", json!(300), (Sha1, 6, 300)),
            ("algorithm", json!("sha256"), (Sha2, 6, 30)),
            ("algorithm", json!("SHA512"), (Sha512, 6, 30)),
            ("tokenType", json!("totp"), (Sha1, 6, 30)),
        ] {
            let mut item = entry(|service| service["otp"][key] = value);
            let otp = otp(&mut item);
            assert_eq!((otp.algorithm, otp.digits, otp.period), wanted, "{key}");
        }
    }

    #[test]
    fn unsupported_settings_are_never_replaced() {
        for (key, value, reason) in [
            ("tokenType", json!("HOTP"), Reason::Counter),
            ("tokenType", json!("STEAM"), Reason::Steam),
            ("tokenType", json!("MOTP"), Reason::UnknownType),
            ("tokenType", json!(""), Reason::UnknownType),
            ("tokenType", json!(1), Reason::UnknownType),
            ("algorithm", json!("MD5"), Reason::Algorithm),
            ("algorithm", json!("SHA224"), Reason::Algorithm),
            ("algorithm", json!("SHA384"), Reason::Algorithm),
            ("algorithm", json!(""), Reason::Algorithm),
            ("algorithm", json!(1), Reason::Algorithm),
            ("digits", json!(5), Reason::Digits),
            ("digits", json!(9), Reason::Digits),
            ("digits", json!(262), Reason::Digits),
            ("digits", json!(-6), Reason::Digits),
            ("digits", json!(6.5), Reason::Digits),
            ("digits", json!("6"), Reason::Digits),
            ("period", json!(0), Reason::Period),
            ("period", json!(301), Reason::Period),
            ("period", json!(65_566), Reason::Period),
            ("period", json!("30"), Reason::Period),
        ] {
            let found = one(|service| service["otp"][key] = value.clone());
            let wanted = [(1, Some("Northwind"), reason)];
            assert_eq!(refused(&found), wanted, "{key} {value}");
        }
    }

    #[test]
    fn unusable_secrets_are_refused() {
        for (secret, reason) in [
            (Value::Null, Reason::Secret),
            (json!(""), Reason::Secret),
            (json!(12), Reason::Secret),
            (json!("GEZDGNB1"), Reason::Secret),
            (json!("G"), Reason::Secret),
            (json!("GEZDGNBV".repeat(26)), Reason::TooLong),
        ] {
            let found = one(|service| service["secret"] = secret.clone());
            assert_eq!(refused(&found), [(1, Some("Northwind"), reason)]);
        }
    }

    #[test]
    fn names_and_accounts() {
        // name, issuer, account, label
        for (texts, name, account) in [
            (["A", "B", "c", "d"], "A", "c"),
            (["", "B", "", "d"], "B", "d"),
            ([" ", " B ", " ", " d "], "B", "d"),
            (["", "", "c", "d"], "c", ""),
            (["A", "", "", ""], "A", ""),
            (["", "", "", ""], "", ""),
        ] {
            let entry = entry(|service| {
                service["name"] = texts[0].into();
                for (key, text) in ["issuer", "account", "label"].iter().zip(&texts[1..]) {
                    service["otp"][key] = (*text).into();
                }
            });
            assert_eq!(entry, item(name, account, FIVE, Sha1, 6, 30));
        }
        let entry = entry(|service| {
            service["name"] = Value::Null;
            service["otp"]["account"] = Value::Null;
        });
        assert_eq!(entry, item("Northwind Inc.", "", FIVE, Sha1, 6, 30));
    }

    #[test]
    fn a_service_of_another_form_is_refused_alone() {
        let mut number_as_name = service();
        number_as_name["name"] = json!(1);
        let mut number_as_account = service();
        number_as_account["otp"]["account"] = json!(1);
        let mut no_otp = service();
        no_otp["otp"] = Value::Null;
        let services = json!([
            1,
            null,
            {},
            number_as_name,
            number_as_account,
            no_otp,
            service()
        ]);
        let found = read(&json!({ "schemaVersion": 4, "services": services }), None).unwrap();
        let unreadable = |position, name| (position, name, Reason::Unreadable);
        assert_eq!(
            refused(&found),
            [
                unreadable(1, None),
                unreadable(2, None),
                unreadable(3, None),
                unreadable(4, None),
                unreadable(5, Some("Northwind")),
                unreadable(6, Some("Northwind")),
            ]
        );
        assert_eq!(
            found.entries,
            [item("Northwind", "alex", FIVE, Sha1, 6, 30)]
        );
    }

    #[test]
    fn versions() {
        for (version, error) in [
            (json!(5), Error::NeedsNewerVersion),
            (json!(u64::MAX), Error::NeedsNewerVersion),
            (json!(0), Error::Damaged),
            (json!(-1), Error::Damaged),
            (json!(4.5), Error::Damaged),
            (json!("4"), Error::Damaged),
            (Value::Null, Error::Damaged),
        ] {
            // A newer one says so before it asks for a password.
            for encrypted in [Value::Null, json!("AAAA:AAAA:AAAA")] {
                let backup = json!({
                    "schemaVersion": version,
                    "services": [service()],
                    "servicesEncrypted": encrypted,
                });
                assert_eq!(read(&backup, None), Err(error), "{backup}");
            }
        }
    }

    #[test]
    fn services_in_any_place_are_found() {
        let empty = json!({ "schemaVersion": 4, "services": [] });
        assert_eq!(read(&empty, None), Ok(Found::default()));
        let blank = json!({ "schemaVersion": 4, "services": [service()], "servicesEncrypted": "" });
        assert_eq!(read(&blank, None).unwrap().entries.len(), 1);
        for encrypted in [json!(1), json!([])] {
            let backup = json!({ "schemaVersion": 4, "servicesEncrypted": encrypted });
            assert_eq!(read(&backup, Some("x")), Err(Error::Damaged));
        }
        for services in [Value::Null, json!({}), json!("x")] {
            let backup = json!({ "schemaVersion": 4, "services": services });
            assert_eq!(read(&backup, None), Err(Error::Damaged), "{backup}");
        }

        let services = json!([service(), {}]).to_string();
        let mut both = locked(&lock(services.as_bytes(), "x", b"salt"));
        both["services"] = json!([{}, service()]);
        // Never the open ones alone.
        assert_eq!(read(&both, None), Err(Error::NeedsPassword));
        assert_eq!(read(&both, Some("y")), Err(Error::WrongPassword));
        let found = read(&both, Some("x")).unwrap();
        let positions: Vec<_> = found.refused.iter().map(|entry| entry.position).collect();
        assert_eq!((found.entries.len(), positions), (2, vec![1, 4]));
        both.as_object_mut().unwrap().remove("services").unwrap();
        assert_eq!(read(&both, Some("x")).unwrap().entries.len(), 1);
    }

    #[test]
    fn salts_of_1_to_1024_bytes() {
        let services = json!([service()]).to_string();
        for (length, wanted) in [
            (0, Err(Error::Damaged)),
            (1, Ok(1)),
            (1024, Ok(1)),
            (1025, Err(Error::Damaged)),
        ] {
            let backup = locked(&lock(services.as_bytes(), "x", &vec![3; length]));
            let result = read(&backup, Some("x")).map(|found| found.entries.len());
            assert_eq!(result, wanted, "{length}");
        }
    }

    #[test]
    fn damaged_encryption() {
        let services = json!([service()]).to_string();
        let good = lock(services.as_bytes(), "x", b"salt");
        let parts: Vec<_> = good.split(':').collect();
        let [data, salt, iv] = parts[..] else {
            panic!()
        };
        let one_more = format!("{good}:");
        for encrypted in [
            data,
            &format!("{data}:{salt}"),
            &one_more,
            &format!("{}:{salt}:{iv}", after(data, 1)),
            &format!("*{}:{salt}:{iv}", after(data, 1)),
            &format!("{data}:*{}:{iv}", after(salt, 1)),
            &format!("{data}:{salt}:*{}", after(iv, 1)),
            // An IV of 9 and of 15 bytes.
            &format!("{data}:{salt}:{}", after(iv, 4)),
            &format!("{data}:{salt}:{iv}AAAA"),
            // Shorter than a tag.
            &format!(":{salt}:{iv}"),
            &format!("{}:{salt}:{iv}", Base64::encode_string(&[0; 15])),
        ] {
            let result = read(&locked(encrypted), Some("x"));
            assert_eq!(result, Err(Error::Damaged), "{encrypted}");
        }
        // Whether the password or the file is wrong cannot be told apart.
        for encrypted in [
            format!("{}:{salt}:{iv}", Base64::encode_string(&[0; 16])),
            format!("AAAA{}:{salt}:{iv}", after(data, 4)),
            format!("{data}:AAAA{}:{iv}", after(salt, 4)),
            format!("{data}:{salt}:AAAA{}", after(iv, 4)),
        ] {
            let result = read(&locked(&encrypted), Some("x"));
            assert_eq!(result, Err(Error::WrongPassword), "{encrypted}");
        }
    }

    #[test]
    fn what_was_encrypted_is_not_trusted() {
        let nested = "[".repeat(100_000);
        let many = format!("[{}0]", "0,".repeat(300_000));
        for (services, error) in [
            ("", Error::Damaged),
            ("[", Error::Damaged),
            ("{}", Error::Damaged),
            ("null", Error::Damaged),
            (&nested, Error::Damaged),
            (&many, Error::TooLarge),
        ] {
            let backup = locked(&lock(services.as_bytes(), "x", b"salt"));
            assert_eq!(read(&backup, Some("x")), Err(error));
        }
    }

    #[test]
    fn at_most_2000_services() {
        let backup = |count| json!({ "schemaVersion": 4, "services": vec![service(); count] });
        assert_eq!(read(&backup(2000), None).unwrap().entries.len(), 2000);
        assert_eq!(read(&backup(2001), None), Err(Error::TooLarge));
    }

    /// Never a part of the entries, and never a panic.
    #[test]
    fn a_backup_that_was_cut_off_is_damaged() {
        for file in [SCHEMA_1, SCHEMA_4, IOS] {
            for length in 1..file.len() {
                let result = read_file(&file[..length], Some(IOS_PASSWORD));
                assert_eq!(result, Err(Error::Damaged), "{length}");
            }
        }
    }
}
