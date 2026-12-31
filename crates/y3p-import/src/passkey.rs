//! Passkeys of websites in our JSON and in Bitwarden's.

use base64ct::{Base64UrlUnpadded, Encoding};
use serde_json::Value;
use zeroize::Zeroizing;

use crate::export::day;
use crate::json::{present, text};
use crate::link::number;

/// ES256 on P-256. Even the names and ids are wiped.
#[derive(Debug, PartialEq, Eq)]
pub struct Passkey {
    pub credential_id: Zeroizing<Vec<u8>>,
    /// The 32-byte number, most significant byte first.
    pub private_key: Zeroizing<Vec<u8>>,
    pub prf_secret: Option<Zeroizing<Vec<u8>>>,
    pub counts_by_time: bool,
    pub rp_id: Zeroizing<String>,
    pub user_handle: Zeroizing<Vec<u8>>,
    pub user_name: Zeroizing<String>,
    pub display_name: Zeroizing<String>,
    pub created_ms: u64,
}

pub(crate) fn own(value: &Value) -> Option<Passkey> {
    if text(value, "algorithm")? != "ES256" {
        return None;
    }
    let prf = match value.get("prfSecret")? {
        Value::Null => None,
        secret => Some(decode(secret.as_str()?).filter(|bytes| bytes.len() == 32)?),
    };
    let counter = match text(value, "counter")? {
        "zero" => false,
        "time" => true,
        _ => return None,
    };
    let created = match value.get("createdAt")? {
        Value::Null => 0,
        date => milliseconds(date.as_str()?)?,
    };
    read(
        value,
        decode(text(value, "credentialId")?)?,
        "privateKey",
        prf,
        counter,
        created,
    )
}

pub(crate) fn bitwarden(value: &Value) -> Option<Passkey> {
    if text(value, "keyType")? != "public-key"
        || text(value, "keyAlgorithm")? != "ECDSA"
        || text(value, "keyCurve")? != "P-256"
    {
        return None;
    }
    let id = text(value, "credentialId")?;
    let id = match id.strip_prefix("b64.") {
        Some(encoded) => decode(encoded)?,
        None => uuid(id)?,
    };
    let counter = match value.get("counter")? {
        Value::String(s) => number::<u32>(s)?,
        n => u32::try_from(n.as_u64()?).ok()?,
    };
    let created = match present(value, "creationDate") {
        Some(date) => milliseconds(date.as_str()?)?,
        None => 0,
    };
    read(value, id, "keyValue", None, counter > 0, created)
}

fn read(
    value: &Value,
    credential_id: Zeroizing<Vec<u8>>,
    key: &str,
    prf_secret: Option<Zeroizing<Vec<u8>>>,
    counts_by_time: bool,
    created_ms: u64,
) -> Option<Passkey> {
    let rp_id = text(value, "rpId")?;
    let user_handle = decode(text(value, "userHandle")?)?;
    let user_name = text(value, "userName")?;
    let display_name = text(value, "userDisplayName")?;
    if !(1..=1023).contains(&credential_id.len())
        || !(1..=253).contains(&rp_id.len())
        || user_handle.len() > 64
        || user_name.len() > 1024
        || display_name.len() > 1024
    {
        return None;
    }
    Some(Passkey {
        credential_id,
        private_key: private_key(text(value, key)?)?,
        prf_secret,
        counts_by_time,
        rp_id: rp_id.to_owned().into(),
        user_handle,
        user_name: user_name.to_owned().into(),
        display_name: display_name.to_owned().into(),
        created_ms,
    })
}

fn decode(text: &str) -> Option<Zeroizing<Vec<u8>>> {
    Base64UrlUnpadded::decode_vec(text).ok().map(Into::into)
}

/// The bytes in order, also in the first three groups.
fn uuid(id: &str) -> Option<Zeroizing<Vec<u8>>> {
    let mut bytes = Zeroizing::new(Vec::with_capacity(16));
    let mut groups = id.split('-');
    for length in [8, 4, 4, 4, 12] {
        let group = groups.next()?;
        if group.len() != length || !group.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        for pair in group.as_bytes().as_chunks::<2>().0 {
            bytes.push(u8::from_str_radix(str::from_utf8(pair).ok()?, 16).ok()?);
        }
    }
    groups.next().is_none().then_some(bytes)
}

/// PKCS#8 PrivateKeyInfo for id-ecPublicKey and prime256v1, containing an ECPrivateKey.
/// WebCrypto includes the uncompressed public point. Some exports leave it out.
fn private_key(encoded: &str) -> Option<Zeroizing<Vec<u8>>> {
    const ALGORITHM: &[u8] = b"\x02\x01\x00\x30\x13\x06\x07\x2a\x86\x48\xce\x3d\x02\x01\x06\x08\x2a\x86\x48\xce\x3d\x03\x01\x07";
    let der = decode(encoded)?;
    let (outer, inner): (&[u8], &[u8]) = match der.len() {
        67 => (b"\x30\x41", b"\x04\x27\x30\x25"),
        138 => (b"\x30\x81\x87", b"\x04\x6d\x30\x6b"),
        _ => return None,
    };
    let (key, rest) = der
        .strip_prefix(outer)?
        .strip_prefix(ALGORITHM)?
        .strip_prefix(inner)?
        .strip_prefix(b"\x02\x01\x01\x04\x20")?
        .split_at_checked(32)?;
    if !rest.is_empty() && !rest.starts_with(b"\xa1\x44\x03\x42\x00\x04") {
        return None;
    }
    Some(key.to_vec().into())
}

/// UTC, with or without fractions of a second.
fn milliseconds(date: &str) -> Option<u64> {
    let (date, time) = date.strip_suffix('Z')?.split_once('T')?;
    let (time, fraction) = time
        .split_once('.')
        .map_or((time, "000"), |(time, part)| (time, part));
    let mut parts = time.split(':');
    let mut component = |last| {
        let two = parts.next()?;
        number::<u64>(two).filter(|n| two.len() == 2 && *n <= last)
    };
    let hour = component(23)?;
    let minute = component(59)?;
    let second = component(59)?;
    if parts.next().is_some() || fraction.len() != 3 {
        return None;
    }
    u64::from(day(date)?)
        .checked_mul(86_400_000)?
        .checked_add(hour.checked_mul(3_600_000)?)?
        .checked_add(minute.checked_mul(60_000)?)?
        .checked_add(second.checked_mul(1000)?)?
        .checked_add(number(fraction)?)
}

#[cfg(test)]
mod tests {
    use crate::{EntryKind, Lack, Reason, Secret, read_file};
    use serde_json::{Value, json};
    #[cfg(target_arch = "wasm32")]
    use wasm_bindgen_test::wasm_bindgen_test as test;

    const OWN: &[u8] = include_bytes!("../tests/files/y3p-passkey.json");
    const PLAIN: &[u8] = include_bytes!("../tests/files/bitwarden-passkey.json");
    const SEALED: &[u8] = include_bytes!("../tests/files/bitwarden-passkey-password.json");

    #[test]
    fn both_encodings_of_the_same_private_key() {
        let own = read_file(OWN, None).unwrap();
        let bw = read_file(PLAIN, None).unwrap();
        assert_eq!(bw, read_file(SEALED, Some("invented")).unwrap());
        for found in [&own, &bw] {
            assert!(found.refused.is_empty());
            let [login] = &found.entries[..] else {
                panic!()
            };
            assert_eq!(login.secret, Secret::Missing(EntryKind::Password));
            let extra = login.extra.as_ref().unwrap();
            assert!(extra.lacks.is_empty());
            let key = extra.passkey.as_ref().unwrap();
            assert_eq!(**key.private_key, (1..=32).collect::<Vec<_>>());
            assert_eq!(key.rp_id.as_str(), "forum.example");
            assert_eq!(key.user_name.as_str(), "alex");
            assert_eq!(key.display_name.as_str(), "Alex");
            assert_eq!(**key.user_handle, [0, 255, 254]);
            assert_eq!(key.created_ms, 1_709_251_198_123);
            assert!(!format!("{found:?}").contains("forum.example"));
        }
        let key = own.entries[0]
            .extra
            .as_ref()
            .unwrap()
            .passkey
            .as_ref()
            .unwrap();
        assert_eq!(**key.credential_id, [0, 255, 254]);
        assert_eq!(***key.prf_secret.as_ref().unwrap(), [7; 32]);
        assert!(!key.counts_by_time);
        let key = bw.entries[0]
            .extra
            .as_ref()
            .unwrap()
            .passkey
            .as_ref()
            .unwrap();
        assert_eq!(
            **key.credential_id,
            [0, 1, 2, 3, 4, 5, 70, 7, 136, 9, 10, 11, 12, 13, 14, 15]
        );
        assert!(key.prf_secret.is_none());
        assert!(key.counts_by_time);
    }

    #[test]
    fn one_login_two_passkeys_a_code_and_one_unsupported_key() {
        let mut file: Value = serde_json::from_slice(PLAIN).unwrap();
        let item = &mut file["items"][0];
        item["archivedDate"] = true.into();
        let login = &mut item["login"];
        login["totp"] = "GEZDGNBV".into();
        let keys = &mut login["fido2Credentials"];
        let mut other = keys[0].clone();
        other["credentialId"] = "b64._w".into();
        other["counter"] = 0.into();
        other["userHandle"] = Value::Null;
        other["userName"] = Value::Null;
        *keys = json!([{}, keys[0], other, {}]);
        for password in [Value::Null, "one".into()] {
            file["items"][0]["login"]["password"] = password.clone();
            let found = read_file(file.to_string().as_bytes(), None).unwrap();
            assert!(found.refused.is_empty());
            let [login, code, more] = &found.entries[..] else {
                panic!()
            };
            assert_eq!(
                matches!(login.secret, Secret::Password(_)),
                !password.is_null()
            );
            let extra = login.extra.as_ref().unwrap();
            assert_eq!(extra.lacks, [Lack::Passkeys]);
            assert!(extra.passkey.as_ref().unwrap().counts_by_time);
            assert!(matches!(code.secret, Secret::Otp(_)));
            assert!(code.extra.as_ref().unwrap().passkey.is_none());
            assert_eq!(more.secret, Secret::Missing(EntryKind::Password));
            let extra = more.extra.as_ref().unwrap();
            assert!(extra.archived);
            let key = extra.passkey.as_ref().unwrap();
            assert_eq!(**key.credential_id, [255]);
            assert!(key.user_handle.is_empty());
            assert!(!key.counts_by_time);
        }
    }

    #[test]
    fn unreadable_or_unsupported_is_reported() {
        for (field, wrong) in [
            ("keyAlgorithm", "RSA"),
            ("keyCurve", "P-384"),
            ("credentialId", "b64."),
            ("credentialId", "00010203-0405-4607-8809-0a0b0c0d0e0g"),
            ("counter", "-1"),
            ("userHandle", "+/"),
            ("creationDate", "2025-02-29T00:00:00Z"),
        ] {
            let mut file: Value = serde_json::from_slice(PLAIN).unwrap();
            file["items"][0]["login"]["fido2Credentials"][0][field] = wrong.into();
            let found = read_file(file.to_string().as_bytes(), None).unwrap();
            assert_eq!(found.refused[0].reason, Reason::Passkey);
        }
        for (field, wrong) in [
            ("counter", "count"),
            ("algorithm", "ES384"),
            ("privateKey", "AQ"),
            ("rpId", ""),
            ("prfSecret", "AQ"),
        ] {
            let mut file: Value = serde_json::from_slice(OWN).unwrap();
            file["entries"][0]["passkey"][field] = wrong.into();
            let found = read_file(file.to_string().as_bytes(), None).unwrap();
            assert_eq!(found.refused[0].reason, Reason::Unreadable);
        }
    }
}
