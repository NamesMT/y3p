//! Sections 4, 5 and 7 of codes.md.

use std::cell::RefCell;
use std::collections::BTreeMap;

use base64ct::{Base64UrlUnpadded, Encoding};
use serde_json::{Value as Json, json};
use y3p_core::Error::{
    Damaged, InvalidContents, NeedsNewerVersion, NotFound, TooLarge, TypingMistake, UnknownFormat,
    WrongCodeKind, WrongCredential, WrongPlace,
};
use y3p_core::crypto::{derive, seal};

use crate::cases::{Cases, with};
use crate::codes::symbols;
use crate::contents::{encoded, remove, set};
const LOCK: &str = include_str!("../../../spec/lock.md");

use crate::example::{
    CODES, device, lock_key, secret_key, stated, stated_hex, up, vault, vault_key,
};
use crate::output::hex;
use crate::slots::{PREFIX, VERSION, changed, flipped, hash};

/// The most characters after the prefix.
const MOST: usize = 87_382;

/// The random bytes for the pairing password of the example, some of them over 31.
const RANDOM: [u8; 10] = [0x07, 0x33, 0x43, 0x77, 0xe9, 0x1d, 0x22, 0x34, 0x9c, 0x0d];
const PASSWORD: &str = "7K3Q9-X2MWD";

struct Code {
    /// 1 pairing, 2 storage update.
    purpose: u8,
    setting: u8,
    random: [u8; 10],
    nonce: [u8; 24],
    /// The vault key, only for a storage update.
    vault_key: Vec<u8>,
}

impl Code {
    fn new(purpose: u8) -> Self {
        Self {
            purpose,
            setting: 1,
            random: RANDOM,
            nonce: up(0x21),
            vault_key: if purpose == 1 {
                vec![]
            } else {
                vault_key().to_vec()
            },
        }
    }

    fn header(&self) -> Vec<u8> {
        let kinds = [self.purpose, self.setting];
        [&b"Y3PC"[..], &VERSION, &kinds, &up::<16>(1), &self.nonce].concat()
    }

    /// The salt is always the same, so there are few different hashes.
    fn hash(&self) -> Vec<u8> {
        thread_local! {
            static HASHES: RefCell<BTreeMap<(String, u8), Vec<u8>>> = RefCell::default();
        }
        let password = symbols(&self.random);
        HASHES.with_borrow_mut(|hashes| {
            let calculate = || hash(password.as_bytes(), &up(1), self.setting);
            let key = (password.clone(), self.setting);
            hashes.entry(key).or_insert_with(calculate).clone()
        })
    }

    fn key(&self) -> [u8; 32] {
        let label: &[u8] = if self.purpose == 1 {
            b"code/pairing"
        } else {
            b"code/storage"
        };
        let ikm = [&self.hash()[..], &self.vault_key];
        **derive(&ikm, &up::<16>(1), &[PREFIX, label])
    }

    fn sealed(&self, plain: &[u8]) -> Vec<u8> {
        let header = self.header();
        let sealed = seal(&self.key(), &self.nonce, &header, plain).unwrap();
        [header, sealed].concat()
    }

    /// A code that a client makes, and every value on the way there.
    fn gives(&self, contents: &Json) -> (Json, Json) {
        let cbor = encoded(contents);
        let password = symbols(&self.random);
        let input = json!({
            "password_random": hex(&self.random),
            "salt": hex(&up::<16>(1)),
            "nonce": hex(&self.nonce),
            "contents": contents,
        });
        let input = if self.purpose == 1 {
            input
        } else {
            with(input, json!({ "vault_key": hex(&self.vault_key) }))
        };
        let expect = json!({
            "password": format!("{}-{}", &password[..5], &password[5..]),
            "cbor": hex(&cbor),
            "header": hex(&self.header()),
            "hash": hex(&self.hash()),
            "key": hex(&self.key()),
            "code": text(self.purpose, &self.sealed(&cbor)),
        });
        (input, expect)
    }
}

fn prefix(purpose: u8) -> &'static str {
    if purpose == 1 {
        "y3p-pair:"
    } else {
        "y3p-store:"
    }
}

fn text(purpose: u8, bytes: &[u8]) -> String {
    prefix(purpose).to_owned() + &Base64UrlUnpadded::encode_string(bytes)
}

fn server() -> Json {
    json!(["1", { "1": "t:https://sync.example", "2": "t:code-1" }])
}

fn s3() -> Json {
    json!(["2", {
        "1": "t:https://s3.example",
        "2": "t:eu-west-1",
        "3": "t:vaults",
        "4": "t:",
        "5": "t:key-1",
        "6": "t:secret-1",
        "7": true,
    }])
}

fn google_drive() -> Json {
    json!(["3", { "1": "t:1234", "2": "t:ana@mail.example", "3": "t:folder-1" }])
}

fn one_drive() -> Json {
    json!(["4", { "1": "t:tenant.1234", "2": "t:alex@mail.example" }])
}

fn pairing_contents() -> Json {
    let slots = "5cb7a0ce995a4508983ddd1b9759b8bb4d0e2aaaaf70d9daa8fae651ce94444d";
    json!({
        "1": format!("h:{}", hex(&vault())),
        "2": format!("h:{}", hex(&secret_key(&vault()))),
        "3": server(),
        "4": format!("h:{slots}"),
        "5": [[format!("h:{}", hex(&device())), "1", "h:921ee3272c0e8c81"]],
    })
}

/// What is wrong with a storage, for both kinds of code.
fn wrong_storages() -> Vec<(String, Json, y3p_core::Error)> {
    let newer = [
        ("step 18: storage of kind 5", json!(["5", { "1": "t:a" }])),
        (
            "step 18 before 20: storage of kind 0, without settings",
            json!(["0", null]),
        ),
        (
            "step 19: unknown setting of our server",
            set(&server(), "/1/3", "t:a".into()),
        ),
        (
            "step 19: unknown setting of S3",
            set(&s3(), "/1/8", "t:a".into()),
        ),
        (
            "step 19: unknown setting of Google Drive",
            set(&google_drive(), "/1/4", "t:a".into()),
        ),
        (
            "step 19: unknown setting of OneDrive",
            set(&one_drive(), "/1/3", "t:a".into()),
        ),
        (
            "step 19 before 20: only an unknown setting",
            json!(["1", { "9": null }]),
        ),
    ];
    let wrong = [
        ("step 20: storage is not an array", json!("3")),
        (
            "step 20: storage of kind 5 with 3 parts",
            json!(["5", {}, null]),
        ),
        ("step 20: storage of kind 5 without settings", json!(["5"])),
        ("step 20: kind of storage as text", json!(["t:5", {}])),
        ("step 20: settings are not a map", json!(["1", null])),
        (
            "step 20: device code as bytes",
            set(&server(), "/1/2", "h:01".into()),
        ),
        (
            "step 20: path style as a number",
            set(&s3(), "/1/7", "1".into()),
        ),
    ];
    let newer = newer.map(|(name, storage)| (name.into(), storage, NeedsNewerVersion));
    let wrong = wrong.map(|(name, storage)| (name.into(), storage, InvalidContents));
    let mut all: Vec<_> = newer.into_iter().chain(wrong).collect();
    for (what, storage, settings) in [
        ("our server", server(), 2),
        ("S3", s3(), 7),
        ("Google Drive", google_drive(), 3),
        ("OneDrive", one_drive(), 2),
    ] {
        for number in 1..=settings {
            let place = format!("/1/{number}");
            let name = format!("step 20: {what} without setting {number}");
            all.push((name, remove(&storage, &place), InvalidContents));
            let name = format!("step 20: {what}, setting {number} is null");
            all.push((name, set(&storage, &place, Json::Null), InvalidContents));
        }
    }
    all
}

fn read(code: impl Into<Json>, password: &str) -> Json {
    json!({ "code": code.into(), "password": password })
}

/// Steps 15 to 20 alone, on the CBOR that was in a code. So they need no Argon2id.
fn refuse_contents(
    cases: &mut Cases,
    all: impl IntoIterator<Item = (impl Into<String>, Json, y3p_core::Error)>,
) {
    for (name, contents, error) in all {
        let input = json!({ "cbor": hex(&encoded(&contents)), "contents": contents });
        cases.refused(name, input, error);
    }
}

pub fn pairing() -> Cases {
    let mut cases = Cases::default();
    let contents = pairing_contents();
    let code = Code::new(1);
    let (input, expect) = code.gives(&contents);
    let good = expect["code"].as_str().unwrap().to_owned();
    stated(
        CODES,
        "Pairing password `",
        expect["password"].as_str().unwrap(),
    );
    stated(CODES, "first 48 bytes", expect["header"].as_str().unwrap());
    stated(CODES, "CBOR, 128 bytes", expect["cbor"].as_str().unwrap());
    stated(CODES, "Argon2id", expect["hash"].as_str().unwrap());
    stated(CODES, "key", expect["key"].as_str().unwrap());
    stated(CODES, "192 bytes before base64url:```text", &good);
    cases.gives("codes.md 4", input, expect);

    let file = |first: u8, sequence: &str| {
        json!([
            format!("h:{}", hex(&[first; 8])),
            sequence,
            format!("h:{}", hex(&[first; 8]))
        ])
    };
    let last = "18446744073709551615";
    let three = json!([file(1, "7"), file(2, "1"), file(0xff, last)]);
    let other = Code {
        random: [0xff, 0x20, 0x41, 0x62, 0x83, 0xa4, 0xc5, 0xe6, 0x18, 0x3b],
        nonce: up(0x61),
        ..Code::new(1)
    };
    let (input, expect) = other.gives(&set(&set(&contents, "/3", s3()), "/5", three));
    cases.gives("S3 without a folder, and three known files", input, expect);
    let drive = Code {
        nonce: up(0x81),
        ..Code::new(1)
    };
    let (input, expect) = drive.gives(&set(&contents, "/3", google_drive()));
    cases.gives("Google Drive", input, expect);
    let drive = Code {
        nonce: up(0xa1),
        ..Code::new(1)
    };
    let (input, expect) = drive.gives(&set(&contents, "/3", one_drive()));
    cases.gives("OneDrive", input, expect);

    let expect = json!({ "contents": contents });
    let typed = "7k3q9 x2mwd";
    let (start, end) = good.split_at(100);
    let spaced = format!(" {} {start}\r\n\t{end}\n", "");
    cases.gives(
        "step 1: white space, and a password in lower case",
        read(spaced, typed),
        expect.clone(),
    );
    let light = Code {
        setting: 2,
        nonce: up(0x41),
        ..Code::new(1)
    };
    let light = text(1, &light.sealed(&encoded(&contents)));
    cases.gives(
        "setting 2, which only readers know",
        read(light, PASSWORD),
        expect,
    );

    let body = &good[9..];
    let bytes = code.sealed(&encoded(&contents));
    let coded = |bytes: &[u8]| Json::from(text(1, bytes));
    let long = |end: &str, times: usize| json!(["y3p-pair:", { "repeat": end, "times": times }]);
    for (name, code, error) in [
        (
            "step 2: a storage update code",
            json!(format!("y3p-store:{body}")),
            WrongCodeKind,
        ),
        (
            "step 2 before 5: only the other prefix",
            json!("y3p-store:="),
            WrongCodeKind,
        ),
        ("step 3: empty", json!(""), UnknownFormat),
        ("step 3: without the prefix", json!(body), UnknownFormat),
        (
            "step 3: prefix in upper case",
            json!(format!("Y3P-PAIR:{body}")),
            UnknownFormat,
        ),
        (
            "step 3: the other prefix in upper case",
            json!(format!("Y3P-STORE:{body}")),
            UnknownFormat,
        ),
        (
            "step 3: starts with a no-break space",
            json!(format!("\u{a0}{good}")),
            UnknownFormat,
        ),
        (
            "step 4 before 5: 87,383 times =",
            long("=", MOST + 1),
            TooLarge,
        ),
        (
            "step 4 before 5: 87,383 code points of 2 bytes",
            long("\u{e9}", MOST + 1),
            TooLarge,
        ),
        (
            "step 5: 87,382 code points, which JavaScript counts twice",
            long("\u{1f600}", MOST),
            Damaged,
        ),
        // Zero bytes where the magic should be: without one of these checks, the next step gives
        // `UnknownFormat`.
        ("step 5: = at the end", json!("y3p-pair:AAAAAA=="), Damaged),
        (
            "step 5: base64 that is not base64url",
            json!("y3p-pair:WTN+"),
            Damaged,
        ),
        (
            "step 5: 1 more than a multiple of 4",
            json!("y3p-pair:AAAAA"),
            Damaged,
        ),
        (
            "step 5: unused bits of 1 byte",
            json!("y3p-pair:AB"),
            Damaged,
        ),
        (
            "step 5: unused bits of 2 bytes",
            json!("y3p-pair:AAB"),
            Damaged,
        ),
        (
            "step 5: vertical tab",
            json!(format!("y3p-pair:\u{b}{body}")),
            Damaged,
        ),
        ("step 6 before 7: 1 wrong byte", coded(b"X"), UnknownFormat),
        ("step 6: a vault file", coded(b"Y3PV\0\x01"), UnknownFormat),
        ("step 7: no bytes", coded(b""), Damaged),
        ("step 7: 3 bytes", coded(b"Y3P"), Damaged),
        ("step 7: 5 bytes", coded(b"Y3PC\x00"), Damaged),
        (
            "step 8 before 9: a trial version",
            coded(b"Y3PC\xff\x01"),
            UnknownFormat,
        ),
        ("step 9: 6 bytes", coded(&bytes[..6]), Damaged),
        (
            "step 9 before 10: 63 bytes",
            coded(&changed(&bytes, 6, &[2])[..63]),
            Damaged,
        ),
        (
            "step 10: purpose 0",
            coded(&changed(&bytes, 6, &[0])),
            WrongCodeKind,
        ),
        (
            "step 10: purpose 3",
            coded(&changed(&bytes, 6, &[3])),
            WrongCodeKind,
        ),
        (
            "step 10 before 11",
            coded(&changed(&bytes, 6, &[2, 0])),
            WrongCodeKind,
        ),
        (
            "step 11: setting 0",
            coded(&changed(&bytes, 7, &[0])),
            Damaged,
        ),
        (
            "step 11: setting 3",
            coded(&changed(&bytes, 7, &[3])),
            Damaged,
        ),
        (
            "step 11: setting 255",
            coded(&changed(&bytes, 7, &[255])),
            Damaged,
        ),
    ] {
        // The typed password is wrong too: that is step 12.
        cases.refused(name, read(code, "7K3Q9"), error);
    }
    let other_tag = coded(&flipped(&bytes, bytes.len() - 1));
    for (name, code, password, error) in [
        ("step 12: empty", json!(good), "", TypingMistake),
        (
            "step 12: 9 symbols",
            json!(good),
            "7K3Q9-X2MW",
            TypingMistake,
        ),
        (
            "step 12: 11 symbols",
            json!(good),
            "7K3Q9-X2MWD-0",
            TypingMistake,
        ),
        (
            "step 12 before 14: U is no symbol",
            other_tag.clone(),
            "7K3Q9-X2MWU",
            TypingMistake,
        ),
        (
            "step 14: wrong password",
            json!(good),
            "7K3Q9-X2MWE",
            WrongCredential,
        ),
        (
            "step 14: last byte of the tag",
            other_tag,
            PASSWORD,
            WrongCredential,
        ),
        (
            "step 14: other nonce",
            coded(&flipped(&bytes, 24)),
            PASSWORD,
            WrongCredential,
        ),
        (
            "step 14: other salt",
            coded(&flipped(&bytes, 8)),
            PASSWORD,
            WrongCredential,
        ),
        (
            "step 14: 64 bytes, but no contents",
            coded(&bytes[..64]),
            PASSWORD,
            WrongCredential,
        ),
    ] {
        cases.refused(name, read(code, password), error);
    }

    for (name, cbor) in [
        ("step 15: empty", ""),
        ("step 15 before 17: a byte left over", "a109f600"),
    ] {
        cases.refused(name, json!({ "cbor": cbor }), Damaged);
    }
    let unknown_key = Code {
        nonce: up(0x51),
        ..Code::new(1)
    };
    let sealed = unknown_key.sealed(&encoded(&set(&contents, "/6", Json::Null)));
    let name = "step 17: unknown key 6, in a whole code";
    cases.refused(name, read(text(1, &sealed), PASSWORD), NeedsNewerVersion);
    let but = |place: &str, new: Json| set(&contents, place, new);
    let files = |files: Json| but("/5", files);
    let wrong = [
        ("step 16: an array", json!([]), InvalidContents),
        (
            "step 17: unknown key 6",
            but("/6", Json::Null),
            NeedsNewerVersion,
        ),
        (
            "step 17: unknown key 0",
            but("/0", Json::Null),
            NeedsNewerVersion,
        ),
        (
            "step 17 before 20: only an unknown key",
            json!({ "9": null }),
            NeedsNewerVersion,
        ),
        (
            "step 18 before 20: only a storage of kind 5",
            json!({ "3": ["5", {}] }),
            NeedsNewerVersion,
        ),
        ("step 20: no keys", json!({}), InvalidContents),
        (
            "step 20: vault id of 15 bytes",
            but("/1", "h:000102030405060708090a0b0c0d0e".into()),
            InvalidContents,
        ),
        (
            "step 20: vault id of 17 bytes",
            but("/1", format!("h:{}", "01".repeat(17)).into()),
            InvalidContents,
        ),
        (
            "step 20: secret key of 17 bytes",
            but("/2", format!("h:{}", "01".repeat(17)).into()),
            InvalidContents,
        ),
        (
            "step 20: slots fingerprint of 33 bytes",
            but("/4", format!("h:{}", "01".repeat(33)).into()),
            InvalidContents,
        ),
        (
            "step 20: secret key as text",
            but("/2", "t:0123456789abcdef".into()),
            InvalidContents,
        ),
        (
            "step 20: slots fingerprint of 8 bytes",
            but("/4", "h:a17b83b2a622349d".into()),
            InvalidContents,
        ),
        ("step 20: no known files", files(json!([])), InvalidContents),
        (
            "step 20: known files not in order",
            files(json!([file(2, "1"), file(1, "1")])),
            InvalidContents,
        ),
        (
            "step 20: two files of one device",
            files(json!([file(1, "1"), file(1, "2")])),
            InvalidContents,
        ),
        (
            "step 20: sequence 0",
            files(json!([file(1, "0")])),
            InvalidContents,
        ),
        (
            "step 20: known file without a fingerprint",
            files(json!([["h:0101010101010101", "1"]])),
            InvalidContents,
        ),
        (
            "step 20: sequence null",
            files(json!([["h:0101010101010101", null, "h:0101010101010101"]])),
            InvalidContents,
        ),
        (
            "step 20: the second known file is empty",
            files(json!([file(1, "1"), []])),
            InvalidContents,
        ),
        (
            "step 20: device id of 7 bytes",
            files(json!([["h:01010101010101", "1", "h:0101010101010101"]])),
            InvalidContents,
        ),
        (
            "step 20: whole fingerprint",
            files(json!([[
                "h:0101010101010101",
                "1",
                format!("h:{}", "01".repeat(32))
            ]])),
            InvalidContents,
        ),
    ];
    refuse_contents(&mut cases, wrong);
    for key in ["1", "2", "3", "4", "5"] {
        let place = format!("/{key}");
        let without = remove(&contents, &place);
        let name = format!("step 20: without key {key}");
        let null = format!("step 20: key {key} is null");
        let wrong = [
            (name, without, InvalidContents),
            (null, but(&place, Json::Null), InvalidContents),
        ];
        refuse_contents(&mut cases, wrong);
    }
    let storages = wrong_storages().into_iter();
    let storages = storages.map(|(name, storage, error)| (name, but("/3", storage), error));
    refuse_contents(&mut cases, storages);
    limits(&mut cases);
    cases
}

/// The most bytes in a code, and one more: a long device code fills it. The contents are
/// given as CBOR, because only bytes can be in parts.
fn limits(cases: &mut Cases) {
    let contents = |length: usize| {
        let text = format!("t:{}", "x".repeat(length));
        set(&pairing_contents(), "/3/1/2", text.into())
    };
    // The header and the tag take 64 bytes of 65,536.
    let most = 65_536 - 64 - encoded(&contents(1000)).len() + 1000;
    let input = |length: usize| {
        let cbor = hex(&encoded(&contents(length)));
        let (start, end) = cbor.split_once(&"78".repeat(length)).unwrap();
        json!({
            "password_random": hex(&RANDOM),
            "salt": hex(&up::<16>(1)),
            "nonce": hex(&up::<24>(0xb1)),
            "cbor": [start, { "repeat": "78", "times": length }, end],
        })
    };
    cases.gives("writing, 65,536 bytes, the most", input(most), json!({}));
    let name = "writing, 1 byte over 65,536";
    cases.refused(name, input(most + 1), TooLarge);
}

pub fn storage_update() -> Cases {
    let mut cases = Cases::default();
    let id = format!("h:{}", hex(&vault()));
    let contents = json!({ "1": id, "3": server() });
    let code = Code {
        nonce: up(0x81),
        ..Code::new(2)
    };
    let (input, expect) = code.gives(&contents);
    let good = expect["code"].as_str().unwrap().to_owned();
    cases.gives("our server", input, expect);
    let other = Code {
        random: [0xff, 0x20, 0x41, 0x62, 0x83, 0xa4, 0xc5, 0xe6, 0x18, 0x3b],
        nonce: up(0xa1),
        ..Code::new(2)
    };
    let folder = set(
        &set(&contents, "/3", s3()),
        "/3/1/4",
        "t:my folder/\u{e9}".into(),
    );
    let (input, expect) = other.gives(&set(&folder, "/3/1/7", false.into()));
    cases.gives("S3 with a folder", input, expect);

    let this_key = || Json::from(hex(&vault_key()));
    let unlock = |input: Json, key: Json| with(input, json!({ "vault_key": key }));
    let body = &good[10..];
    let bytes = code.sealed(&encoded(&contents));
    let pairing = Code::new(1).sealed(&encoded(&pairing_contents()));
    for (name, code, error) in [
        ("step 2: a pairing code", text(1, &pairing), WrongCodeKind),
        ("step 3: without the prefix", body.to_owned(), UnknownFormat),
        (
            "step 10: a pairing code with the other prefix",
            text(2, &pairing),
            WrongCodeKind,
        ),
        (
            "step 14: a pairing code with the other prefix and purpose",
            text(2, &changed(&pairing, 6, &[2])),
            WrongCredential,
        ),
        (
            "step 14: first byte of the contents",
            text(2, &flipped(&bytes, 48)),
            WrongCredential,
        ),
    ] {
        cases.refused(name, unlock(read(code, PASSWORD), this_key()), error);
    }
    let other_key = || Json::from(hex(&up::<32>(0x21)));
    let without_key = Code {
        nonce: up(0x91),
        vault_key: vec![],
        ..Code::new(2)
    };
    let without_key = text(2, &without_key.sealed(&encoded(&contents)));
    for (name, code, password, key, error) in [
        (
            "step 12 before 13: 9 symbols, and no vault is unlocked",
            good.clone(),
            "7K3Q9-X2MW",
            Json::Null,
            TypingMistake,
        ),
        (
            "step 13: no vault is unlocked",
            good.clone(),
            PASSWORD,
            Json::Null,
            NotFound,
        ),
        (
            "step 13 before 14: no vault is unlocked, and a wrong password",
            good.clone(),
            "7K3Q9-X2MWE",
            Json::Null,
            NotFound,
        ),
        (
            "step 14: wrong password",
            good.clone(),
            "7K3Q9-X2MWE",
            this_key(),
            WrongCredential,
        ),
        (
            "step 14: made for another vault",
            good.clone(),
            PASSWORD,
            other_key(),
            WrongCredential,
        ),
        (
            "step 14: made without the vault key",
            without_key,
            PASSWORD,
            this_key(),
            WrongCredential,
        ),
    ] {
        cases.refused(name, unlock(read(code, password), key), error);
    }

    let name = "step 15: map keys not in order";
    cases.refused(name, json!({ "cbor": "a203000100" }), Damaged);
    let wrong = [
        ("step 16: null", Json::Null, InvalidContents),
        (
            "step 17: a secret key, which only a pairing code has",
            set(&contents, "/2", "h:404142434445464748494a4b4c4d4e4f".into()),
            NeedsNewerVersion,
        ),
        (
            "step 20: without key 1",
            remove(&contents, "/1"),
            InvalidContents,
        ),
        (
            "step 20: without key 3",
            remove(&contents, "/3"),
            InvalidContents,
        ),
        (
            "step 20: vault id as text",
            set(&contents, "/1", "t:0123456789abcdef".into()),
            InvalidContents,
        ),
    ];
    refuse_contents(&mut cases, wrong);
    let storages = wrong_storages().into_iter();
    let but = |storage| set(&contents, "/3", storage);
    refuse_contents(
        &mut cases,
        storages.map(|(name, storage, error)| (name, but(storage), error)),
    );

    let opened = json!({ "cbor": hex(&encoded(&contents)) });
    let unlocked = |vault: Json| with(opened.clone(), json!({ "unlocked_vault": vault }));
    let other_vault = || Json::from(hex(&up::<16>(1)));
    cases.refused(
        "step 21: another vault is unlocked",
        unlocked(other_vault()),
        WrongPlace,
    );
    let whole = unlock(read(good, PASSWORD), this_key());
    cases.refused(
        "step 21: the vault has this key, but another id",
        with(whole, json!({ "unlocked_vault": other_vault() })),
        WrongPlace,
    );
    let this_vault = hex(&vault()).into();
    let expect = json!({ "contents": contents });
    cases.gives(
        "step 21: this vault is unlocked",
        unlocked(this_vault),
        expect,
    );
    cases
}

pub fn local_secret() -> Cases {
    let mut cases = Cases::default();
    let key = hex(&vault_key());
    let place = |vault: &[u8; 16], device: &[u8; 8], purpose: &str| {
        json!({
            "vault_key": key,
            "vault_id": hex(vault),
            "device_id": hex(device),
            "purpose": purpose,
        })
    };
    let secret = |device: &[u8; 8], purpose: &str, nonce: &[u8; 24], plain: &[u8]| {
        let info = [PREFIX, b"local", &vault(), device, purpose.as_bytes()].concat();
        let key = derive(&[&vault_key()], &[], &[&info]);
        let sealed = seal(&key, nonce, &info, plain).unwrap();
        let input = json!({ "nonce": hex(nonce), "plain": hex(plain) });
        let secret = [&nonce[..], &sealed].concat();
        let expect =
            json!({ "info": hex(&info), "key": hex(&key[..]), "local_secret": hex(&secret) });
        (
            secret,
            with(place(&vault(), device, purpose), input),
            expect,
        )
    };
    let (good, input, expect) = secret(&device(), "storage", &up(1), b"login");
    stated_hex(
        CODES,
        "login`:```text info",
        &[PREFIX, b"local", &vault(), &device(), b"storage"].concat(),
    );
    stated(CODES, "73746f72616765 key", expect["key"].as_str().unwrap());
    stated(
        CODES,
        "local secret",
        expect["local_secret"].as_str().unwrap(),
    );
    cases.gives("codes.md 5", input, expect);
    let (empty, input, expect) = secret(&[0xf1; 8], "storage", &up(0x31), b"");
    cases.gives("nothing, in another device", input, expect);
    let plain = "{\"name\":\"é\"}".as_bytes();
    let (draft, input, expect) = secret(&device(), "draft", &up(1), plain);
    cases.gives("draft", input, expect);

    let read = |place: Json, secret: &[u8]| with(place, json!({ "local_secret": hex(secret) }));
    let here = || place(&vault(), &device(), "storage");
    let other_key = with(here(), json!({ "vault_key": hex(&up::<32>(0x21)) }));
    for (name, input) in [
        ("empty", read(here(), b"")),
        ("39 bytes", read(here(), &empty[..39])),
        ("cut short", read(here(), &good[..good.len() - 1])),
        ("other nonce", read(here(), &flipped(&good, 0))),
        ("other encrypted byte", read(here(), &flipped(&good, 24))),
        ("other tag", read(here(), &flipped(&good, good.len() - 1))),
        (
            "of another device",
            read(place(&vault(), &[0xf1; 8], "storage"), &good),
        ),
        (
            "of another vault",
            read(place(&up(1), &device(), "storage"), &good),
        ),
        ("draft opened as storage", read(here(), &draft)),
        (
            "storage opened as draft",
            read(place(&vault(), &device(), "draft"), &good),
        ),
        ("wrong vault key", read(other_key, &good)),
    ] {
        cases.refused(name, input, Damaged);
    }
    cases
}

pub fn passkey() -> Cases {
    let mut cases = Cases::default();
    let secret = |first: u8| hex(&up::<32>(first));
    let place = |vault: &[u8; 16]| json!({ "vault_id": hex(vault), "secret": secret(0x60) });
    for_locked_entries(&mut cases);
    let sealed = |nonce: &[u8; 24], plain: &[u8]| {
        let info = [PREFIX, b"passkey", &vault()].concat();
        let key = derive(&[&up::<32>(0x60)], &[], &[&info]);
        let sealed = [&nonce[..], &seal(&key, nonce, &info, plain).unwrap()].concat();
        let expect =
            json!({ "info": hex(&info), "key": hex(&key[..]), "sealed_key": hex(&sealed) });
        (sealed, expect)
    };
    let (good, expect) = sealed(&up(1), &vault_key());
    stated(
        CODES,
        "7f`, nonce `010203…18`:```text info",
        expect["info"].as_str().unwrap(),
    );
    stated(CODES, "0e0f key", expect["key"].as_str().unwrap());
    stated(CODES, "sealed key", expect["sealed_key"].as_str().unwrap());
    let write = json!({ "vault_key": hex(&vault_key()), "nonce": hex(&up::<24>(1)) });
    cases.gives("codes.md 7", with(place(&vault()), write), expect);

    let read = |place: Json, sealed: &[u8]| with(place, json!({ "sealed_key": hex(sealed) }));
    let here = || place(&vault());
    let other_secret = with(here(), json!({ "secret": secret(0x61) }));
    let long = [&good[..], &[0]].concat();
    let (short_key, _) = sealed(&up(1), &vault_key()[..31]);
    for (name, input, error) in [
        ("empty", read(here(), b""), Damaged),
        ("71 bytes", read(here(), &good[..71]), Damaged),
        ("73 bytes", read(here(), &long), Damaged),
        ("a key of 31 bytes", read(here(), &short_key), Damaged),
        (
            "other nonce",
            read(here(), &flipped(&good, 0)),
            WrongCredential,
        ),
        (
            "other encrypted byte",
            read(here(), &flipped(&good, 24)),
            WrongCredential,
        ),
        (
            "other tag",
            read(here(), &flipped(&good, 71)),
            WrongCredential,
        ),
        (
            "of another passkey",
            read(other_secret, &good),
            WrongCredential,
        ),
        (
            "of another vault",
            read(place(&up(1)), &good),
            WrongCredential,
        ),
    ] {
        cases.refused(name, input, error);
    }
    cases
}

/// The same for the lock key, with secret bytes of its own (lock.md, section 2).
fn for_locked_entries(cases: &mut Cases) {
    let info = [PREFIX, b"passkey/lock", &vault()].concat();
    let key = derive(&[&up::<32>(0x80)], &[], &[&info]);
    let nonce = up::<24>(0x19);
    let sealed = seal(&key, &nonce, &info, &lock_key()).unwrap();
    let sealed = [&nonce[..], &sealed].concat();
    stated_hex(LOCK, "sealed lock key", &sealed);
    let place = json!({ "vault_id": hex(&vault()), "secret": hex(&up::<32>(0x80)) });
    let write = json!({ "lock_key": hex(&lock_key()), "nonce": hex(&nonce) });
    let expect = json!({
        "info": hex(&info),
        "key": hex(&key[..]),
        "sealed_lock_key": hex(&sealed),
    });
    cases.gives("lock.md 10", with(place.clone(), write), expect);
    let read = |place: &Json, sealed: &[u8]| {
        with(place.clone(), json!({ "sealed_lock_key": hex(sealed) }))
    };
    let other = with(place.clone(), json!({ "secret": hex(&up::<32>(0x60)) }));
    for (name, input, error) in [
        ("lock key: 71 bytes", read(&place, &sealed[..71]), Damaged),
        (
            "lock key: the secret for unlocking",
            read(&other, &sealed),
            WrongCredential,
        ),
        (
            "lock key: other tag",
            read(&place, &flipped(&sealed, 71)),
            WrongCredential,
        ),
    ] {
        cases.refused(name, input, error);
    }
}
