//! Setup links, exports of Google Authenticator, and files of other apps.

use base64ct::{Base64UrlUnpadded, Encoding};
use y3p_import::{Error, Found, Secret, read_file, read_text};

use crate::{Add, Input};

/// The first byte says what the rest is: the text itself, or the message in an export of
/// Google Authenticator. Changes would nearly never get past its base64.
const TEXT: u8 = 0;
const EXPORT: u8 = 1;

/// Gives whether the text was read.
pub fn text(data: &[u8]) -> bool {
    let mut input = Input(data);
    let text = if input.byte() % 2 == TEXT {
        String::from_utf8_lossy(input.0).into_owned()
    } else {
        let data = Base64UrlUnpadded::encode_string(input.0);
        format!("otpauth-migration://offline?data={data}")
    };
    is_right(&read_text(&text))
}

/// The input starts with the length of a password and the password. A length of 0 is none.
pub fn file(data: &[u8]) -> bool {
    let mut input = Input(data);
    let length = input.byte().into();
    let password = String::from_utf8_lossy(input.bytes(length)).into_owned();
    let password = (length > 0).then_some(&*password);
    if is_slow(input.0) {
        return false;
    }
    is_right(&read_file(input.0, password))
}

/// A file of Bitwarden may ask for 1 GiB and 10 passes, which takes longer than the time limit of
/// the fuzzer and shows nothing new.
fn is_slow(file: &[u8]) -> bool {
    let file = String::from_utf8_lossy(file);
    let mut settings = file.split("\"kdfMemory\"").skip(1);
    settings.any(|rest| {
        let number = rest.trim_start_matches([' ', ':', '\t', '\r', '\n']);
        number.bytes().take_while(u8::is_ascii_digit).count() > 2
    })
}

/// Checks what the documentation of [`Found`] says. Gives whether something was read.
fn is_right(result: &Result<Found, Error>) -> bool {
    let Ok(found) = result else {
        return false;
    };
    let count = found.entries.len() + found.refused.len();
    assert!(count <= 2000);
    for item in &found.entries {
        let texts = [Some(&item.name), item.account.as_ref()];
        assert!(texts.into_iter().flatten().all(|text| text.len() <= 1024));
        assert!(item.websites.iter().all(|website| website.len() <= 2048));
        match &item.secret {
            Secret::Otp(otp) => {
                assert!((1..=128).contains(&otp.secret.len()));
                assert!((6..=8).contains(&otp.digits));
                assert!((1..=300).contains(&otp.period));
            }
            Secret::Password(password) => assert!((1..=4096).contains(&password.len())),
            Secret::Token(token) => assert!((1..=65_536).contains(&token.len())),
            Secret::Missing(_) => assert!(item.extra.is_some()),
        }
        if let Some(extra) = &item.extra {
            assert_eq!(extra.subdomains.len(), item.websites.len());
            if let Some(key) = &extra.passkey {
                assert_eq!(item.secret.kind(), y3p_import::EntryKind::Password);
                assert!((1..=1023).contains(&key.credential_id.len()));
                assert!((1..=253).contains(&key.rp_id.len()));
                assert!(key.user_handle.len() <= 64);
                assert_eq!(key.private_key.len(), 32);
                assert!(key.prf_secret.as_ref().is_none_or(|s| s.len() == 32));
            }
            let hue = extra.look.as_ref().and_then(|look| look.icon_hue);
            assert!(hue.is_none_or(|hue| hue < 360));
            assert!(extra.earlier.len() <= 20);
            assert!(extra.lacks.len() <= 3);
        }
    }
    let positions = found.refused.iter().map(|refused| refused.position);
    assert!(positions.clone().is_sorted_by(|a, b| a < b));
    assert!(positions.into_iter().all(|at| (1..=count).contains(&at)));
    assert!(found.part.is_none_or(|part| part.index < part.count));
    true
}

pub(crate) fn add_seeds(add: &mut Add<'_>) {
    let links = include_str!("../../tests/files/authenticator-8.0.2.txt");
    for (at, link) in links.lines().enumerate() {
        add("text", &format!("link_{at}"), &[&[TEXT], link.as_bytes()]);
    }
    let kit = b"2G008-20C20-A1G71-04GM2-RC1M7-0ZRRW";
    let steam = b"otpauth://totp/A%3Ab?secret=stm-GEZDGNBV&issuer=A&digits=5\n# mine";
    add("text", "lines", &[&[TEXT], links.as_bytes(), steam]);
    add("text", "bad_kit", &[&[TEXT], kit]);
    // Two accounts in the first of two parts, and once also a group, which is skipped.
    let accounts = b"\x0a\x19\x0a\x0512345\x12\x04alex\x1a\x04Shop\x20\x01\x28\x01\x30\x02\
        \x0a\x11\x0a\x05\xff\x00\x01\x02\x03\x12\x02ab\x20\x02\x28\x02\x30\x01";
    let part = b"\x10\x01\x18\x02\x20\x00\x28\x9a\x05";
    add("text", "export", &[&[EXPORT], accounts, part]);
    add(
        "text",
        "export_group",
        &[&[EXPORT], accounts, b"\x7b\x08\x01\x7c", part],
    );
    add("text", "bad_export", &[&[EXPORT], accounts]);

    let plain: [(&str, &[u8]); 11] = [
        (
            "bitwarden_passkey",
            include_bytes!("../../tests/files/bitwarden-passkey.json"),
        ),
        (
            "own_passkey",
            include_bytes!("../../tests/files/y3p-passkey.json"),
        ),
        (
            "twofas_1",
            include_bytes!("../../tests/files/twofas-schema-1.2fas"),
        ),
        (
            "twofas_2",
            include_bytes!("../../tests/files/twofas-schema-2.2fas"),
        ),
        (
            "twofas_3",
            include_bytes!("../../tests/files/twofas-schema-3.2fas"),
        ),
        (
            "twofas_4",
            include_bytes!("../../tests/files/twofas-schema-4.2fas"),
        ),
        (
            "authenticator",
            include_bytes!("../../tests/files/authenticator-8.0.2.json"),
        ),
        ("links", links.as_bytes()),
        (
            "bitwarden",
            include_bytes!("../../tests/files/bitwarden.json"),
        ),
        (
            "bitwarden_organisation",
            include_bytes!("../../tests/files/bitwarden-organisation.json"),
        ),
        (
            "bitwarden_csv",
            include_bytes!("../../tests/files/bitwarden.csv"),
        ),
    ];
    for (name, file) in plain {
        add("file", name, &[&[0], file]);
    }
    let passwords = b"name,url,username,password,note,otpauth\r\n\
        A,https://a.example,alex,\"o\"\"n,e\",\"x\ny\",otpauth://totp/A:b?secret=GEZDGNBV\r\n\
        B,https://b.example,alex,two,,\nB,https://c.example,alex,two,,\n,,,,,\nC,d\n";
    add("file", "passwords", &[&[0], passwords]);
    add("file", "bad_passwords", &[&[0], passwords, b"\""]);
    let own = br#"{"format":"y3p-export","version":1,"entries":[{"type":"password","name":"A",
        "account":"b","websites":[{"address":"https://a.example","subdomains":true}],
        "password":"one","notes":"x","icon":"star","iconHue":7,"inTrash":true,"code":
        {"secret":"GEZDGNBV","algorithm":"SHA1","digits":6,"period":30},"recoveryCodes":[
        {"code":"a1","used":true},{"code":"b 2"}],"earlierRecoveryCodes":[{"codes":[{"code":"c3","used":false}]}],"earlier":[
        {"field":"password","value":"two"},{"field":"notes","value":""},{"field":"token","value":"c"}]},
        {"type":"token","token":"d","expiresOn":"2027-01-31"},{"type":"unknown","name":"E"}]}"#;
    add("file", "own", &[&[0], own]);
    let account = include_bytes!("../../tests/files/bitwarden-account.json");
    add("file", "bad_bitwarden_account", &[&[0], account]);
    let cafe = "Caf\u{e9} au lait ";
    let locked: [(&str, &str, &[u8]); 8] = [
        (
            "twofas_android",
            cafe,
            include_bytes!("../../tests/files/twofas-android-password.2fas"),
        ),
        (
            "twofas_ios",
            "correct horse",
            include_bytes!("../../tests/files/twofas-ios-password.2fas"),
        ),
        (
            "authenticator_1",
            cafe,
            include_bytes!("../../tests/files/authenticator-5.3.2-password.json"),
        ),
        (
            "authenticator_2",
            cafe,
            include_bytes!("../../tests/files/authenticator-6.3.5-password.json"),
        ),
        (
            "authenticator_3",
            cafe,
            include_bytes!("../../tests/files/authenticator-8.0.2-password.json"),
        ),
        (
            "authenticator_two",
            "synthetic-password-a",
            include_bytes!("../../tests/files/authenticator-two-passwords.json"),
        ),
        (
            "bitwarden_pbkdf2",
            cafe,
            include_bytes!("../../tests/files/bitwarden-password.json"),
        ),
        (
            "bitwarden_argon2",
            cafe,
            include_bytes!("../../tests/files/bitwarden-password-argon2.json"),
        ),
    ];
    for (name, password, file) in locked {
        let length = u8::try_from(password.len()).unwrap();
        add("file", name, &[&[length], password.as_bytes(), file]);
        add("file", &format!("bad_{name}"), &[b"\x01x", file]);
    }
}
