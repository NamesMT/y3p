use std::path::Path;
use std::{env, fs};

use base64ct::{Base64, Encoding};
use serde_json::{Value, json};
use y3p_core::crypto::HashSetting;
use y3p_core::test_tools::skip_argon2id;
use y3p_core::{
    Algorithm, ClockReport, Credential, Edit, EntryId, EntryType, Env, Error, Kit, KitKind,
    NewVault, OtpSettings, Restored, SitePasskey, SiteRecoveryCode, Vault, read_kit, write_kit,
};

use super::{MAX_MS, PlainExport, PlainFormat, date, day, encoded, quoted};
use crate::{Client, Store, System, Typed};

/// The day on which the files were written
struct Then;

impl Env for Then {
    fn now_ms(&self) -> u64 {
        1_798_821_659_662
    }

    fn fill_random(&mut self, out: &mut [u8]) -> Result<(), Error> {
        System.fill_random(out)
    }
}

const PASSWORD: &str = "invented words for a test";

/// A backup with its kit, as the user has them, in one file of this vault and in all formats.
fn exported(backup: &[u8], kit: &str, format: PlainFormat) -> PlainExport {
    let kit = read_kit(kit).unwrap();
    // A strict one needs the real key of the password.
    skip_argon2id(matches!(kit, Kit::Normal(_)));
    let (credential, typed) = match &kit {
        Kit::Normal(code) => (Credential::Recovery(code), Typed::Kit(code)),
        Kit::Strict(secret) => (
            Credential::Password {
                password: PASSWORD,
                secret,
            },
            Typed::StrictKit(secret, PASSWORD),
        ),
    };
    let clock = ClockReport::default();
    let restored = Vault::restore_backup(&mut System, backup, credential, "Phone", clock);
    let Restored::New(new) = restored.unwrap() else {
        panic!("needs a newer version");
    };
    let mut name = [0; 8];
    System.fill_random(&mut name).unwrap();
    let folder = env::temp_dir().join(format!("y3p-plain-{}", u64::from_le_bytes(name)));
    fs::create_dir(&folder).unwrap();
    let mut client = Client::new(Store::create(&folder.join("vaults.db")).unwrap(), System);
    let id = client.keep(new.vault).unwrap();
    let asked = client.ask(id).unwrap();
    let wrong = asked.export_plain(&Then, Typed::Password("another one"), format);
    assert_eq!(wrong.err(), Some(Error::WrongCredential.into()));
    let export = asked.export_plain(&Then, typed, format).unwrap();
    fs::remove_dir_all(&folder).unwrap();
    export
}

/// `locals/app/src/backup/plain.test.ts` writes these files with the code of the extension.
#[test]
fn the_files_are_those_of_the_extension() {
    let files = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/plain/files");
    let read = |name: &str| fs::read_to_string(files.join(name)).unwrap();
    let vault: Value = serde_json::from_str(&read("vault.json")).unwrap();
    let text = |name: &str| vault[name].as_str().unwrap();
    let backup = Base64::decode_vec(text("backup")).unwrap();
    for (format, name, said) in [
        (
            PlainFormat::Json,
            "everything.json.fixture",
            ([7, 1, 2, 3], [0, 0], 1),
        ),
        (PlainFormat::Csv, "passwords.csv", ([7, 1, 2, 3], [1, 1], 1)),
        (PlainFormat::Links, "codes.txt", ([7, 1, 2, 3], [1, 1], 0)),
    ] {
        let PlainExport { file, parts } = exported(&backup, text("kit"), format);
        assert_eq!(str::from_utf8(&file).unwrap(), read(name), "{name}");
        let counts = [parts.entries, parts.trash, parts.codes, parts.passwords];
        let left_out = [parts.omitted_passkeys, parts.omitted_recovery_codes];
        assert_eq!((counts, left_out, parts.locked), said, "{name}");
        assert!(parts.unreadable.is_empty() && parts.unreadable_passkeys.is_empty());
        assert!(parts.left_out.is_empty() && !parts.has_unknown);
    }
}

/// Also with entries that have the extra lock, as each release wrote them.
#[test]
fn everything_that_was_released_is_in_the_file() {
    let released = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../apps/extension/test/released");
    for file in fs::read_dir(released).unwrap() {
        let file = fs::read(file.unwrap().path()).unwrap();
        let all: Value = serde_json::from_slice(&file).unwrap();
        for vault in all["vaults"].as_array().unwrap() {
            let backup = Base64::decode_vec(vault["backup"].as_str().unwrap()).unwrap();
            let kit = vault["kit"]["code"].as_str().unwrap();
            let export = exported(&backup, kit, PlainFormat::Json);
            let mut now: Value = serde_json::from_slice(&export.file).unwrap();
            let mut then = vault["entries"].clone();
            for export in [&mut now, &mut then] {
                export["exportedAt"] = Value::Null;
                for entry in export["entries"].as_array_mut().unwrap() {
                    // Added later
                    let entry = entry.as_object_mut().unwrap();
                    entry.entry("recoveryCodes").or_insert(Value::Null);
                    entry.entry("earlierRecoveryCodes").or_insert(json!([]));
                    entry.entry("passkey").or_insert(Value::Null);
                }
            }
            assert_eq!(now, then);
        }
    }
}

/// Writes `vault.json`. Then the tests of `locals/app` write the other files: see there.
#[test]
#[ignore = "only to make another vault"]
fn makes_the_vault() {
    skip_argon2id(false);
    let new = NewVault {
        password: PASSWORD,
        setting: HashSetting::LowMemory,
        vault_name: "Home “ü”",
        device_name: "Phone",
        kit: Some(KitKind::Normal),
    };
    let (mut vault, kit) = Vault::create(&mut System, &new, ClockReport::default()).unwrap();
    let text = |text: &str| text.to_owned().into();
    let website = |address: &str, subdomains| Edit::AddWebsite {
        address: text(address),
        subdomains,
    };
    let otp = |algorithm, digits, period| {
        Edit::Otp(OtpSettings {
            secret: b"12345678901234567890".to_vec().into(),
            algorithm,
            digits,
            period,
        })
    };
    let codes = |texts: &[&str]| {
        let code = |(at, code): (usize, &&str)| SiteRecoveryCode {
            id: [u8::try_from(at).unwrap(); 16],
            text: text(code),
            used: at == 1,
        };
        Edit::SiteRecoveryCodes(texts.iter().enumerate().map(code).collect())
    };
    let passkey = SitePasskey {
        credential_id: vec![0, 255, 254],
        algorithm: 1,
        private_key: (1..=32).collect::<Vec<u8>>().into(),
        prf_secret: Some(vec![7; 32].into()),
        counts_by_time: true,
        rp_id: "forum.example".to_owned(),
        user_handle: vec![0, 255, 254],
        user_name: text("alex"),
        display_name: text("Alex “ü”"),
        created_ms: 1_709_251_198_123,
    };
    let mut add = |kind, name: &str, account: &str, more: Vec<Edit>| -> EntryId {
        let mut edits = vec![Edit::Name(text(name))];
        if !account.is_empty() {
            edits.push(Edit::Account(Some(text(account))));
        }
        edits.extend(more);
        vault.add_entry(&mut System, kind, edits).unwrap()
    };
    use EntryType::{Code, Password, Token};
    let forum = vec![
        Edit::Password(text(" a \"quoted\", one\u{2028}")),
        Edit::Notes(text("two\nlines\t\u{1}\u{7f}\\ / \u{feff}")),
        Edit::SitePasskey(passkey),
        codes(&["a1", "b2"]),
        website("https://a.example", false),
        website("https://xn--bcher-kva.example", true),
        Edit::Icon(Some(text("key"))),
        Edit::IconHue(Some(42)),
    ];
    let forum = add(Password, "Forum, “ü” 🔑", "alex", forum);
    add(Password, "", "", vec![Edit::Password(text("=1+1"))]);
    let locked = vec![Edit::Password(text("one")), Edit::Notes(text("secret"))];
    let locked = add(Password, "Locked", "alex", locked);
    let gone = add(Password, "Gone", "", vec![Edit::Password(text("gone"))]);
    add(Password, "No password", "", vec![]);
    let code = add(
        Code,
        "A: B & C",
        "alex@example.com",
        vec![otp(Algorithm::Sha256, 8, 60)],
    );
    add(Code, "", "alex", vec![otp(Algorithm::Sha512, 7, 300)]);
    let token = vec![Edit::Token(text("token")), Edit::TokenExpiry(Some(20_820))];
    let token = add(Token, "Registry", "", token);
    let edits = [
        (
            forum,
            vec![Edit::Password(text("two")), codes(&["c3", "d4"])],
        ),
        (
            forum,
            vec![Edit::Notes(text("")), Edit::Password(text("three, four"))],
        ),
        (code, vec![otp(Algorithm::Sha1, 6, 30)]),
        (token, vec![Edit::TokenExpiry(Some(99_999_999))]),
        (locked, vec![Edit::Password(text("two"))]),
    ];
    for (id, edits) in edits {
        vault.edit(&System, id, edits).unwrap();
    }
    vault.trash(&System, gone).unwrap();
    let secret = vault.secret();
    let credential = Credential::Password {
        password: PASSWORD,
        secret: &secret,
    };
    let lock = vault.open_lock(credential, None).unwrap();
    vault.lock_entry(&mut System, &lock.entry(locked)).unwrap();
    let saved = vault.seal(&mut System, None).unwrap();
    let made = json!({
        "password": PASSWORD,
        "kit": *write_kit(&kit.unwrap().kit),
        "backup": Base64::encode_string(&saved.file),
    });
    let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/plain/files/vault.json");
    fs::write(file, format!("{made:#}\n")).unwrap();
}

/// As Node.js writes them
#[test]
fn dates_are_those_of_javascript() {
    for (ms, text) in [
        (0, "1970-01-01T00:00:00.000Z"),
        (951_782_399_999, "2000-02-28T23:59:59.999Z"),
        (951_782_400_000, "2000-02-29T00:00:00.000Z"),
        (4_107_542_400_000, "2100-03-01T00:00:00.000Z"),
        (1_798_821_659_662, "2027-01-01T16:40:59.662Z"),
        (253_402_300_799_999, "9999-12-31T23:59:59.999Z"),
        (253_402_300_800_000, "+010000-01-01T00:00:00.000Z"),
        (MAX_MS, "+275760-09-13T00:00:00.000Z"),
    ] {
        assert_eq!(date(ms).as_deref(), Some(text));
    }
    assert_eq!(date(MAX_MS + 1), None);
    assert_eq!(date(u64::MAX), None);
    assert_eq!(day(20_820).as_deref(), Some("2027-01-02"));
    assert_eq!(day(u64::MAX), None);
}

#[test]
fn texts_are_written_as_javascript_does() {
    assert_eq!(encoded("a B:ü/'(!)*~_-."), "a%20B%3A%C3%BC%2F'(!)*~_-.");
    for (text, written) in [
        ("plain text", "plain text"),
        ("a,b", "\"a,b\""),
        ("a \"b\"", "\"a \"\"b\"\"\""),
        (" a", "\" a\""),
        ("a\u{a0}", "\"a\u{a0}\""),
        ("a\u{feff}", "\"a\u{feff}\""),
        ("a\u{85}", "a\u{85}"),
        ("", ""),
    ] {
        assert_eq!(quoted(text), written);
    }
}
